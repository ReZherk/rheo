use std::io;
use std::mem::size_of;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use rheo_core::{Bluetooth, Computer, Link, Load, Media, Network, Order, Volume};
use windows::Devices::Bluetooth::{BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice};
use windows::Devices::Enumeration::DeviceInformation;
use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState};
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Sessions,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Playback,
};
use windows::Networking::Connectivity::{
    NetworkConnectivityLevel, NetworkInformation, NetworkStatusChangedEventHandler,
};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
};
use windows::Win32::Media::Audio::{
    AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE, EDataFlow, ERole, IMMDeviceEnumerator,
    IMMNotificationClient, IMMNotificationClient_Impl, MMDeviceEnumerator, eMultimedia, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::core::{PCWSTR, Result, implement};
use windows_sys::Win32::Foundation::FILETIME;
use windows_sys::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::GetSystemTimes;

/// Changes come in bursts, and one look is enough for all of them.
const GATHER: Duration = Duration::from_millis(30);
/// The work of the computer is the only thing that Windows does not announce.
const LOAD_EVERY: Duration = Duration::from_secs(3);

/// Parts of the computer to follow.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[allow(missing_docs)]
pub struct Parts {
    pub volume: bool,
    pub network: bool,
    pub bluetooth: bool,
    pub media: bool,
    /// Has to be measured every few seconds.
    pub load: bool,
}

enum Message {
    /// The default device for sound is another one.
    Device,
    Volume,
    Network,
    Bluetooth,
    /// Another application is the one that plays.
    Session,
    Media,
    /// Somebody is looking: read what is not announced.
    Look,
    Do(Order),
    Stop,
}

/// Follows the state of the computer, on a thread of its own. Except for
/// [`Parts::load`], it sleeps until Windows announces a change.
pub struct ComputerWatch {
    state: Arc<Mutex<Computer>>,
    messages: Sender<Message>,
}

impl ComputerWatch {
    /// Starts to follow some parts. Calls `changed` from that thread each time
    /// that [`Self::state`] is different.
    pub fn start(parts: Parts, changed: impl Fn() + Send + 'static) -> io::Result<Self> {
        let state = Arc::new(Mutex::new(Computer::default()));
        let (messages, inbox) = channel();
        let (shared, sender) = (Arc::clone(&state), messages.clone());
        thread::Builder::new()
            .name("rheo-computer".into())
            .spawn(move || {
                let mode = COINIT_MULTITHREADED as u32;
                // SAFETY: the reserved argument is null. This thread is ours.
                let ready = unsafe { CoInitializeEx(std::ptr::null(), mode) } >= 0;
                Watcher::new(parts, sender).follow(&inbox, &|computer| {
                    *shared.lock().unwrap_or_else(PoisonError::into_inner) = computer;
                    changed();
                });
                if ready {
                    // SAFETY: balances the call above, and the interfaces are
                    // gone with the watcher.
                    unsafe { CoUninitialize() };
                }
            })?;
        Ok(Self { state, messages })
    }

    /// The last known state.
    pub fn state(&self) -> Computer {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.clone()
    }

    /// Asks for something. If it works, the state will say so.
    pub fn order(&self, order: Order) {
        let _ = self.messages.send(Message::Do(order));
    }

    /// Reads again what Windows does not announce: the strength of the signal
    /// and the devices connected by Bluetooth.
    pub fn look(&self) {
        let _ = self.messages.send(Message::Look);
    }
}

impl Drop for ComputerWatch {
    fn drop(&mut self) {
        // Nobody waits for it: a device may take seconds to answer.
        let _ = self.messages.send(Message::Stop);
    }
}

#[implement(IAudioEndpointVolumeCallback)]
struct VolumeChanged(Sender<Message>);

impl IAudioEndpointVolumeCallback_Impl for VolumeChanged_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        let _ = self.0.send(Message::Volume);
        Ok(())
    }
}

#[implement(IMMNotificationClient)]
struct DeviceChanged(Sender<Message>);

impl IMMNotificationClient_Impl for DeviceChanged_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eRender && role == eMultimedia {
            let _ = self.0.send(Message::Device);
        }
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

/// Everything here lives in the thread of the watch.
struct Watcher {
    parts: Parts,
    messages: Sender<Message>,
    computer: Computer,
    devices: Option<(IMMDeviceEnumerator, IMMNotificationClient)>,
    speakers: Option<(IAudioEndpointVolume, IAudioEndpointVolumeCallback)>,
    network: Option<i64>,
    radio: Option<(Radio, i64)>,
    sessions: Option<(Sessions, i64)>,
    session: Option<(Session, [i64; 2])>,
    /// Idle and total time of the processor when it was last measured.
    times: Option<(u64, u64)>,
}

impl Watcher {
    fn new(parts: Parts, messages: Sender<Message>) -> Self {
        Self {
            parts,
            messages,
            computer: Computer::default(),
            devices: None,
            speakers: None,
            network: None,
            radio: None,
            sessions: None,
            session: None,
            times: None,
        }
    }

    fn follow(mut self, inbox: &Receiver<Message>, publish: &dyn Fn(Computer)) {
        // What cannot be followed is not shown, and the rest still works.
        if self.parts.volume {
            self.devices = self.follow_devices().ok();
            self.handle(Message::Device);
        }
        if self.parts.network {
            let sender = self.messages.clone();
            let handler = NetworkStatusChangedEventHandler::new(move |_| {
                let _ = sender.send(Message::Network);
                Ok(())
            });
            self.network = NetworkInformation::NetworkStatusChanged(&handler).ok();
            self.handle(Message::Network);
        }
        if self.parts.media {
            self.sessions = self.follow_sessions().ok();
            self.handle(Message::Session);
        }
        if self.parts.load {
            self.measure();
        }
        publish(self.computer.clone());
        // The slowest, and the least urgent.
        if self.parts.bluetooth {
            self.radio = self.follow_radio().ok();
            self.handle(Message::Bluetooth);
        }
        let mut published = None;
        loop {
            if published.as_ref() != Some(&self.computer) {
                published = Some(self.computer.clone());
                publish(self.computer.clone());
            }
            let first = if self.parts.load {
                inbox.recv_timeout(LOAD_EVERY)
            } else {
                inbox.recv().map_err(|_| RecvTimeoutError::Disconnected)
            };
            let first = match first {
                Ok(message) => message,
                Err(RecvTimeoutError::Timeout) => {
                    self.measure();
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => return,
            };
            if !matches!(first, Message::Do(_) | Message::Stop) {
                thread::sleep(GATHER);
            }
            let mut all = vec![first];
            all.extend(inbox.try_iter());
            for message in gather(all) {
                if matches!(message, Message::Stop) {
                    return;
                }
                self.handle(message);
            }
        }
    }

    fn follow_devices(&self) -> Result<(IMMDeviceEnumerator, IMMNotificationClient)> {
        let client: IMMNotificationClient = DeviceChanged(self.messages.clone()).into();
        // SAFETY: COM calls with live arguments; `drop` ends the registration.
        unsafe {
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            devices.RegisterEndpointNotificationCallback(&client)?;
            Ok((devices, client))
        }
    }

    fn follow_speakers(&self) -> Result<(IAudioEndpointVolume, IAudioEndpointVolumeCallback)> {
        let (devices, _) = self.devices.as_ref().ok_or_else(missing)?;
        let callback: IAudioEndpointVolumeCallback = VolumeChanged(self.messages.clone()).into();
        // SAFETY: as above; `leave_speakers` ends the registration.
        unsafe {
            let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
            let speakers: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
            speakers.RegisterControlChangeNotify(&callback)?;
            Ok((speakers, callback))
        }
    }

    fn leave_speakers(&mut self) {
        if let Some((speakers, callback)) = self.speakers.take() {
            // SAFETY: registered by `follow_speakers`, and only once.
            let _ = unsafe { speakers.UnregisterControlChangeNotify(&callback) };
        }
    }

    fn follow_radio(&self) -> Result<(Radio, i64)> {
        // Without this permission, the state can be read but not changed.
        let _ = Radio::RequestAccessAsync()?.join()?;
        for radio in Radio::GetRadiosAsync()?.join()? {
            if radio.Kind()? == RadioKind::Bluetooth {
                let sender = self.messages.clone();
                let token = radio.StateChanged(&TypedEventHandler::new(move |_, _| {
                    let _ = sender.send(Message::Bluetooth);
                    Ok(())
                }))?;
                return Ok((radio, token));
            }
        }
        Err(missing())
    }

    fn follow_sessions(&self) -> Result<(Sessions, i64)> {
        let sessions = Sessions::RequestAsync()?.join()?;
        let sender = self.messages.clone();
        let token = sessions.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
            let _ = sender.send(Message::Session);
            Ok(())
        }))?;
        Ok((sessions, token))
    }

    fn follow_session(&self) -> Result<(Session, [i64; 2])> {
        let (sessions, _) = self.sessions.as_ref().ok_or_else(missing)?;
        let session = sessions.GetCurrentSession()?;
        let sender = self.messages.clone();
        let playback = session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
            let _ = sender.send(Message::Media);
            Ok(())
        }))?;
        let sender = self.messages.clone();
        let properties = session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
            let _ = sender.send(Message::Media);
            Ok(())
        }))?;
        Ok((session, [playback, properties]))
    }

    fn leave_session(&mut self) {
        if let Some((session, [playback, properties])) = self.session.take() {
            let _ = session.RemovePlaybackInfoChanged(playback);
            let _ = session.RemoveMediaPropertiesChanged(properties);
        }
    }

    fn handle(&mut self, message: Message) {
        match message {
            Message::Device => {
                self.leave_speakers();
                self.speakers = self.follow_speakers().ok();
                self.handle(Message::Volume);
            }
            Message::Volume => {
                let speakers = self.speakers.as_ref();
                self.computer.volume = speakers.and_then(|(it, _)| volume(it).ok());
            }
            Message::Network => {
                // It fails if there is no connection at all.
                self.computer.network = Some(network().unwrap_or(Network {
                    name: String::new(),
                    link: Link::None,
                    internet: false,
                }));
            }
            Message::Bluetooth => {
                let radio = self.radio.as_ref();
                self.computer.bluetooth = radio.and_then(|(it, _)| bluetooth(it).ok());
            }
            Message::Session => {
                self.leave_session();
                self.session = self.follow_session().ok();
                self.handle(Message::Media);
            }
            Message::Media => {
                let session = self.session.as_ref();
                self.computer.media = session.and_then(|(it, _)| media(it).ok());
            }
            Message::Look => {
                if self.parts.network {
                    self.handle(Message::Network);
                }
                if self.parts.bluetooth {
                    self.handle(Message::Bluetooth);
                }
            }
            // If Windows refuses, the state does not change, and that is what
            // the user sees.
            Message::Do(order) => drop(self.obey(order)),
            Message::Stop => {}
        }
    }

    fn obey(&mut self, order: Order) -> Result<()> {
        let speakers = self.speakers.as_ref().map(|(speakers, _)| speakers);
        let session = self.session.as_ref().map(|(session, _)| session);
        let nobody = std::ptr::null();
        // Null says that nobody in particular asks for the change.
        match order {
            // SAFETY: COM calls with live arguments.
            Order::Volume(percent) => unsafe {
                let speakers = speakers.ok_or_else(missing)?;
                let level = f32::from(percent.min(100)) / 100.0;
                speakers.SetMasterVolumeLevelScalar(level, nobody)?;
                if percent > 0 {
                    // Whoever turns it up wants to hear it.
                    speakers.SetMute(false, nobody)?;
                }
            },
            // SAFETY: as above.
            Order::Mute(muted) => unsafe {
                speakers.ok_or_else(missing)?.SetMute(muted, nobody)?;
            },
            Order::Bluetooth(on) => {
                let (radio, _) = self.radio.as_ref().ok_or_else(missing)?;
                let state = if on { RadioState::On } else { RadioState::Off };
                if radio.SetStateAsync(state)?.join()? != RadioAccessStatus::Allowed {
                    return Err(missing());
                }
            }
            Order::PlayPause => {
                let session = session.ok_or_else(missing)?;
                session.TryTogglePlayPauseAsync()?.join()?;
            }
            Order::Previous => {
                let session = session.ok_or_else(missing)?;
                session.TrySkipPreviousAsync()?.join()?;
            }
            Order::Next => {
                session.ok_or_else(missing)?.TrySkipNextAsync()?.join()?;
            }
        }
        Ok(())
    }

    fn measure(&mut self) {
        let Some((idle, total)) = processor_times() else {
            return;
        };
        let (idle_before, total_before) = self.times.replace((idle, total)).unwrap_or_default();
        let processor = busy(
            idle.saturating_sub(idle_before),
            total.saturating_sub(total_before),
        );
        self.computer.load = memory().map(|memory| Load { processor, memory });
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.leave_speakers();
        self.leave_session();
        if let Some((devices, client)) = self.devices.take() {
            // SAFETY: registered by `follow_devices`, and only once.
            let _ = unsafe { devices.UnregisterEndpointNotificationCallback(&client) };
        }
        if let Some(token) = self.network.take() {
            let _ = NetworkInformation::RemoveNetworkStatusChanged(token);
        }
        if let Some((radio, token)) = self.radio.take() {
            let _ = radio.RemoveStateChanged(token);
        }
        if let Some((sessions, token)) = self.sessions.take() {
            let _ = sessions.RemoveCurrentSessionChanged(token);
        }
    }
}

/// Leaves out what a later message makes pointless: of several volumes, as
/// when dragging, only the last one counts.
fn gather(messages: Vec<Message>) -> Vec<Message> {
    let mut kept: Vec<Message> = Vec::new();
    for message in messages {
        let same = |other: &Message| match (other, &message) {
            (Message::Do(a), Message::Do(b)) => {
                matches!((a, b), (Order::Volume(_), Order::Volume(_)))
            }
            (a, b) => std::mem::discriminant(a) == std::mem::discriminant(b),
        };
        // Only if it was the last one, so that the order is kept.
        if kept.last().is_some_and(same) {
            kept.pop();
        }
        kept.push(message);
    }
    kept
}

fn missing() -> windows::core::Error {
    windows::core::Error::empty()
}

fn volume(speakers: &IAudioEndpointVolume) -> Result<Volume> {
    // SAFETY: COM calls without arguments.
    let (level, muted) = unsafe { (speakers.GetMasterVolumeLevelScalar()?, speakers.GetMute()?) };
    Ok(Volume {
        percent: (level * 100.0).round().clamp(0.0, 100.0) as u8,
        muted: muted.as_bool(),
    })
}

fn network() -> Result<Network> {
    let profile = NetworkInformation::GetInternetConnectionProfile()?;
    let link = if profile.IsWlanConnectionProfile()? {
        let bars = profile.GetSignalBars().and_then(|bars| bars.Value());
        Link::Wifi {
            bars: bars.unwrap_or(0).min(5),
        }
    } else {
        Link::Wired
    };
    Ok(Network {
        name: profile.ProfileName()?.to_string_lossy(),
        link,
        internet: profile.GetNetworkConnectivityLevel()?
            == NetworkConnectivityLevel::InternetAccess,
    })
}

fn bluetooth(radio: &Radio) -> Result<Bluetooth> {
    let on = radio.State()? == RadioState::On;
    let mut devices = Vec::new();
    if on {
        let connected = BluetoothConnectionStatus::Connected;
        for filter in [
            BluetoothDevice::GetDeviceSelectorFromConnectionStatus(connected)?,
            BluetoothLEDevice::GetDeviceSelectorFromConnectionStatus(connected)?,
        ] {
            for device in DeviceInformation::FindAllAsyncAqsFilter(&filter)?.join()? {
                devices.push(device.Name()?.to_string_lossy());
            }
        }
        devices.retain(|name| !name.is_empty());
        devices.sort();
        // Some are connected in both ways.
        devices.dedup();
    }
    Ok(Bluetooth { on, devices })
}

fn media(session: &Session) -> Result<Media> {
    let playback = session.GetPlaybackInfo()?;
    let controls = playback.Controls()?;
    let properties = session.TryGetMediaPropertiesAsync()?.join()?;
    Ok(Media {
        title: properties.Title()?.to_string_lossy(),
        artist: properties.Artist()?.to_string_lossy(),
        playing: playback.PlaybackStatus()? == Playback::Playing,
        previous: controls.IsPreviousEnabled()?,
        next: controls.IsNextEnabled()?,
    })
}

/// Idle and total time of all the processors since Windows started.
fn processor_times() -> Option<(u64, u64)> {
    let mut times = [FILETIME::default(); 3];
    let [idle, kernel, user] = &mut times;
    // SAFETY: three live locals.
    if unsafe { GetSystemTimes(idle, kernel, user) } == 0 {
        return None;
    }
    let [idle, kernel, user] =
        times.map(|time| u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime));
    // The time of the kernel includes the idle one.
    Some((idle, kernel + user))
}

fn busy(idle: u64, total: u64) -> u8 {
    let working = total.saturating_sub(idle) * 100;
    working.checked_div(total).unwrap_or(0) as u8
}

fn memory() -> Option<u8> {
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: the structure is live and announces its own size.
    let read = unsafe { GlobalMemoryStatusEx(&mut status) } != 0;
    read.then_some(status.dwMemoryLoad.min(100) as u8)
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use super::*;

    #[test]
    fn only_the_last_volume_of_a_drag_counts() {
        let all = vec![
            Message::Do(Order::Volume(10)),
            Message::Do(Order::Volume(20)),
            Message::Do(Order::Next),
            Message::Do(Order::Next),
            Message::Volume,
            Message::Volume,
            Message::Do(Order::Volume(30)),
        ];
        let kept: Vec<_> = gather(all)
            .into_iter()
            .map(|message| match message {
                Message::Do(order) => Some(order),
                _ => None,
            })
            .collect();
        let (twenty, thirty) = (Order::Volume(20), Order::Volume(30));
        let next = Some(Order::Next);
        assert_eq!(kept, [Some(twenty), next, next, None, Some(thirty)]);
    }

    #[test]
    fn the_processor_is_never_beyond_its_limits() {
        assert_eq!([busy(0, 0), busy(25, 100), busy(200, 100)], [0, 75, 0]);
    }

    /// Only reads: nothing of the user changes, and nothing is printed.
    #[test]
    fn the_state_arrives_and_the_watch_ends() {
        let (sender, inbox) = channel();
        let parts = Parts {
            volume: true,
            network: true,
            bluetooth: true,
            media: true,
            load: true,
        };
        let watch = ComputerWatch::start(parts, move || {
            let _ = sender.send(());
        })
        .unwrap();
        inbox.recv_timeout(Duration::from_secs(20)).unwrap();
        let state = watch.state();
        assert!(state.load.is_some_and(|load| load.memory > 0));
        // Also without a connection.
        assert!(state.network.is_some());
        drop(watch);
        // The sender is gone with the thread.
        while inbox.recv_timeout(Duration::from_secs(20)).is_ok() {}
    }

    #[test]
    fn without_parts_there_is_nothing() {
        let (sender, inbox) = channel();
        let watch = ComputerWatch::start(Parts::default(), move || {
            let _ = sender.send(());
        })
        .unwrap();
        inbox.recv_timeout(Duration::from_secs(20)).unwrap();
        assert_eq!(watch.state(), Computer::default());
    }
}
