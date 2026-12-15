use std::ffi::c_void;
use std::ptr::null_mut;

use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, CoSetProxyBlanket, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL,
    RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemLocator, IWbemServices, WBEM_FLAG_FORWARD_ONLY,
    WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_GENERIC_FLAG_TYPE, WbemLocator,
};
use windows::core::{BSTR, PCWSTR, Result, w};
use windows_sys::Win32::System::Power::{
    DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, HPOWERNOTIFY, PowerSettingRegisterNotification,
    PowerSettingUnregisterNotification,
};
use windows_sys::Win32::System::SystemServices::GUID_VIDEO_CURRENT_MONITOR_BRIGHTNESS;
use windows_sys::Win32::UI::WindowsAndMessaging::DEVICE_NOTIFY_CALLBACK;

/// Longest wait for an answer, in milliseconds.
const PATIENCE: i32 = 2_000;
/// Both values of `RPC_C_AUTHN_WINNT` and `RPC_C_AUTHZ_NONE`.
const WINDOWS_LOGON: u32 = 10;
const NO_AUTHORIZATION: u32 = 0;

/// The brightness of the screen built into the computer. Windows offers no
/// such thing for the others.
pub(crate) struct Backlight(IWbemServices);

impl Backlight {
    /// Needs COM on this thread.
    pub(crate) fn open() -> Result<Self> {
        let none = BSTR::new();
        // SAFETY: COM calls with live arguments. Empty strings stand for the
        // current user and the usual protocol.
        unsafe {
            let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
            let place = BSTR::from(r"ROOT\WMI");
            let services = locator.ConnectServer(&place, &none, &none, &none, 0, &none, None)?;
            CoSetProxyBlanket(
                &services,
                WINDOWS_LOGON,
                NO_AUTHORIZATION,
                PCWSTR::null(),
                RPC_C_AUTHN_LEVEL_CALL,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                None,
                EOAC_NONE,
            )?;
            Ok(Self(services))
        }
    }

    /// From 0 to 100. It fails without a screen that allows it.
    pub(crate) fn read(&self) -> Result<u8> {
        let screen =
            self.first("SELECT CurrentBrightness FROM WmiMonitorBrightness WHERE Active=TRUE")?;
        let percent = u32::try_from(&property(&screen, w!("CurrentBrightness"))?)?;
        Ok(percent.min(100) as u8)
    }

    /// Changes it at once. Windows remembers it by itself.
    pub(crate) fn set(&self, percent: u8) -> Result<()> {
        let (class, method) = (
            BSTR::from("WmiMonitorBrightnessMethods"),
            BSTR::from("WmiSetBrightness"),
        );
        let screen = self.first("SELECT * FROM WmiMonitorBrightnessMethods WHERE Active=TRUE")?;
        let path = BSTR::try_from(&property(&screen, w!("__RELPATH"))?)?;
        let any = WBEM_GENERIC_FLAG_TYPE(0);
        // SAFETY: COM calls with live arguments; the results are live locals.
        unsafe {
            let (mut definition, mut inputs) = (None, None);
            self.0
                .GetObject(&class, any, None, Some(&mut definition), None)?;
            let definition: IWbemClassObject = definition.ok_or_else(missing)?;
            definition.GetMethod(w!("WmiSetBrightness"), 0, &mut inputs, null_mut())?;
            let inputs: IWbemClassObject = inputs.ok_or_else(missing)?.SpawnInstance(0)?;
            // In seconds. WMI takes its numbers of 32 bits with a sign.
            inputs.Put(w!("Timeout"), 0, &VARIANT::from(0i32), 0)?;
            let percent = VARIANT::from(percent.min(100));
            inputs.Put(w!("Brightness"), 0, &percent, 0)?;
            self.0
                .ExecMethod(&path, &method, any, None, &inputs, None, None)
        }
    }

    fn first(&self, query: &str) -> Result<IWbemClassObject> {
        let flags = WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY;
        let mut found = [None];
        let mut count = 0;
        // SAFETY: COM calls with live arguments.
        unsafe {
            let all = self
                .0
                .ExecQuery(&BSTR::from("WQL"), &BSTR::from(query), flags, None)?;
            all.Next(PATIENCE, &mut found, &mut count).ok()?;
        }
        let [found] = found;
        found.ok_or_else(missing)
    }
}

fn property(object: &IWbemClassObject, name: PCWSTR) -> Result<VARIANT> {
    let mut value = VARIANT::default();
    // SAFETY: `value` is a live local, and the name ends in null.
    unsafe { object.Get(name, 0, &mut value, None, None)? };
    Ok(value)
}

fn missing() -> windows::core::Error {
    windows::core::Error::empty()
}

type Work = Box<dyn Fn() + Send + Sync>;

/// Says when the brightness changes, also from the keys of the keyboard.
pub(crate) struct BrightnessNotice {
    registration: HPOWERNOTIFY,
    /// Windows keeps its address, so it goes after the registration.
    work: *mut Work,
}

impl BrightnessNotice {
    /// Calls `changed` from a thread of Windows, also once right away.
    pub(crate) fn start(changed: impl Fn() + Send + Sync + 'static) -> Option<Self> {
        let work: Work = Box::new(changed);
        let work = Box::into_raw(Box::new(work));
        let recipient = DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
            Callback: Some(brightness_changed),
            Context: work.cast(),
        };
        let mut registration = null_mut();
        // SAFETY: Windows copies `recipient` before it returns, and `work`
        // lives until `drop` ends the registration.
        let outcome = unsafe {
            PowerSettingRegisterNotification(
                &GUID_VIDEO_CURRENT_MONITOR_BRIGHTNESS,
                DEVICE_NOTIFY_CALLBACK,
                (&raw const recipient).cast_mut().cast(),
                &mut registration,
            )
        };
        let notice = Self {
            registration: registration as HPOWERNOTIFY,
            work,
        };
        // Dropping it frees the work.
        (outcome == 0).then_some(notice)
    }
}

impl Drop for BrightnessNotice {
    fn drop(&mut self) {
        // SAFETY: registered once, and this waits for the calls in progress, so
        // nobody uses `work` afterwards. It came from `Box::into_raw`.
        unsafe {
            if self.registration != HPOWERNOTIFY::default() {
                PowerSettingUnregisterNotification(self.registration);
            }
            drop(Box::from_raw(self.work));
        }
    }
}

unsafe extern "system" fn brightness_changed(
    context: *const c_void,
    _: u32,
    _: *const c_void,
) -> u32 {
    // SAFETY: the address given in `start`, alive until the registration ends.
    let work = unsafe { &*context.cast::<Work>() };
    work();
    0
}

#[cfg(test)]
mod tests {
    use windows_sys::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

    use super::*;

    /// Asks for the brightness that there already is, so nothing changes. On a
    /// computer without such a screen there is nothing to check.
    #[test]
    fn the_brightness_can_be_read_and_set() {
        // SAFETY: the reserved argument is null.
        unsafe { CoInitializeEx(std::ptr::null(), COINIT_MULTITHREADED as u32) };
        let backlight = Backlight::open().unwrap();
        let Ok(percent) = backlight.read() else {
            return;
        };
        backlight.set(percent).unwrap();
        assert_eq!(backlight.read().unwrap(), percent);
    }
}
