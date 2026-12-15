use rheo_core::{AppVolume, Volume};
use windows::Win32::Foundation::S_OK;
use windows::Win32::Media::Audio::{
    AudioSessionDisconnectReason, AudioSessionState, AudioSessionStateExpired,
    IAudioSessionControl, IAudioSessionControl2, IAudioSessionEvents, IAudioSessionEvents_Impl,
    IAudioSessionManager2, IAudioSessionNotification, IAudioSessionNotification_Impl, IMMDevice,
    ISimpleAudioVolume,
};
use windows::Win32::System::Com::CLSCTX_ALL;
use windows::core::{BOOL, GUID, Interface, PCWSTR, Ref, Result, implement};

use crate::desktop::process_path;
use crate::ui::program_name;

/// What each application that uses the speakers has chosen for itself.
pub(crate) struct Mixer {
    manager: IAudioSessionManager2,
    notice: IAudioSessionNotification,
    events: IAudioSessionEvents,
    apps: Vec<App>,
}

/// An application. A browser, for example, may use several processes.
struct App {
    /// Its first process, or 0 for Windows itself.
    id: u32,
    /// Path of its executable, without capitals. Empty for Windows.
    path: String,
    name: String,
    sessions: Vec<(IAudioSessionControl2, ISimpleAudioVolume)>,
}

impl Mixer {
    /// Follows the applications of a device. Calls `changed` from threads of
    /// Windows, with whether the list itself is another one.
    pub(crate) fn open(
        device: &IMMDevice,
        changed: impl Fn(bool) + Clone + Send + Sync + 'static,
    ) -> Result<Self> {
        let notice: IAudioSessionNotification = Created(Box::new(changed.clone())).into();
        let events: IAudioSessionEvents = Events(Box::new(changed)).into();
        // SAFETY: COM calls with live arguments; `drop` ends the registration.
        let manager = unsafe {
            let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
            manager.RegisterSessionNotification(&notice)?;
            manager
        };
        let mut mixer = Self {
            manager,
            notice,
            events,
            apps: Vec::new(),
        };
        // Windows only announces new ones after the first list.
        mixer.list()?;
        Ok(mixer)
    }

    /// Looks again at who uses the speakers.
    pub(crate) fn list(&mut self) -> Result<()> {
        self.forget();
        // SAFETY: a COM call without arguments, as is the next one.
        let all = unsafe { self.manager.GetSessionEnumerator()? };
        // SAFETY: as above.
        let count = unsafe { all.GetCount()? };
        for index in 0..count {
            // SAFETY: a COM call with a plain argument.
            let session = unsafe { all.GetSession(index) };
            // It may have ended in the meantime.
            let _ = session.and_then(|session| self.add(&session));
        }
        self.apps
            .sort_by_cached_key(|app| (app.id == 0, app.name.to_lowercase()));
        Ok(())
    }

    fn add(&mut self, session: &IAudioSessionControl) -> Result<()> {
        let control: IAudioSessionControl2 = session.cast()?;
        let volume: ISimpleAudioVolume = session.cast()?;
        // SAFETY: COM calls without arguments.
        let (state, system) = unsafe { (control.GetState()?, control.IsSystemSoundsSession()) };
        if state == AudioSessionStateExpired {
            return Ok(());
        }
        let (id, path) = if system == S_OK {
            (0, String::new())
        } else {
            // SAFETY: as above.
            let id = unsafe { control.GetProcessId()? };
            match process_path(id) {
                Some(path) => (id, path),
                None => return Ok(()),
            }
        };
        // SAFETY: `forget` ends the registration.
        unsafe { control.RegisterAudioSessionNotification(&self.events)? };
        let key = path.to_lowercase();
        let session = (control, volume);
        match self.apps.iter_mut().find(|app| app.path == key) {
            Some(app) => {
                app.sessions.push(session);
                app.id = app.id.min(id);
            }
            None => self.apps.push(App {
                id,
                name: if id == 0 {
                    String::new()
                } else {
                    program_name(&path)
                },
                path: key,
                sessions: vec![session],
            }),
        }
        Ok(())
    }

    fn forget(&mut self) {
        for (control, _) in self.apps.drain(..).flat_map(|app| app.sessions) {
            // SAFETY: registered by `add`, and only once.
            let _ = unsafe { control.UnregisterAudioSessionNotification(&self.events) };
        }
    }

    /// The volume of each application.
    pub(crate) fn state(&self) -> Vec<AppVolume> {
        let state = |app: &App| {
            let (_, first) = app.sessions.first()?;
            // SAFETY: COM calls without arguments.
            let (level, muted) = unsafe {
                (
                    first.GetMasterVolume().ok()?,
                    first.GetMute().ok()?.as_bool(),
                )
            };
            let percent = (level * 100.0).round().clamp(0.0, 100.0) as u8;
            Some(AppVolume {
                id: app.id,
                name: app.name.clone(),
                volume: Volume { percent, muted },
            })
        };
        self.apps.iter().filter_map(state).collect()
    }

    /// Does something to every session of an application.
    fn each(&self, id: u32, act: impl Fn(&ISimpleAudioVolume) -> Result<()>) -> Result<()> {
        let app = self.apps.iter().find(|app| app.id == id);
        for (_, volume) in app.iter().flat_map(|app| &app.sessions) {
            act(volume)?;
        }
        Ok(())
    }

    /// Sets the volume of an application, from 0 to 100.
    pub(crate) fn set(&self, id: u32, percent: u8) -> Result<()> {
        let level = f32::from(percent.min(100)) / 100.0;
        self.each(id, |volume| {
            // SAFETY: null says that nobody in particular asks for it.
            unsafe { volume.SetMasterVolume(level, std::ptr::null())? };
            if percent > 0 {
                // Whoever turns it up wants to hear it.
                // SAFETY: as above.
                unsafe { volume.SetMute(false, std::ptr::null())? };
            }
            Ok(())
        })
    }

    /// Silences an application, or stops doing so.
    pub(crate) fn mute(&self, id: u32, muted: bool) -> Result<()> {
        // SAFETY: null says that nobody in particular asks for it.
        self.each(id, |volume| unsafe {
            volume.SetMute(muted, std::ptr::null())
        })
    }
}

impl Drop for Mixer {
    fn drop(&mut self) {
        self.forget();
        // SAFETY: registered by `open`, and only once.
        let _ = unsafe { self.manager.UnregisterSessionNotification(&self.notice) };
    }
}

type Work = Box<dyn Fn(bool) + Send + Sync>;

#[implement(IAudioSessionNotification)]
struct Created(Work);

impl IAudioSessionNotification_Impl for Created_Impl {
    fn OnSessionCreated(&self, _: Ref<IAudioSessionControl>) -> Result<()> {
        (self.0)(true);
        Ok(())
    }
}

#[implement(IAudioSessionEvents)]
struct Events(Work);

impl IAudioSessionEvents_Impl for Events_Impl {
    fn OnDisplayNameChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnIconPathChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnSimpleVolumeChanged(&self, _: f32, _: BOOL, _: *const GUID) -> Result<()> {
        (self.0)(false);
        Ok(())
    }
    fn OnChannelVolumeChanged(&self, _: u32, _: *const f32, _: u32, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnGroupingParamChanged(&self, _: *const GUID, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnStateChanged(&self, state: AudioSessionState) -> Result<()> {
        if state == AudioSessionStateExpired {
            (self.0)(true);
        }
        Ok(())
    }
    fn OnSessionDisconnected(&self, _: AudioSessionDisconnectReason) -> Result<()> {
        (self.0)(true);
        Ok(())
    }
}
