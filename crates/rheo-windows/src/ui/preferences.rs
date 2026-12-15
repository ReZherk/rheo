use std::mem::size_of;
use std::ptr::{null, null_mut};

use rheo_core::WindowId;
use rheo_render::{Color, SystemColors};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Globalization::{
    GetDateFormatEx, GetTimeFormatEx, GetUserDefaultUILanguage, TIME_NOSECONDS,
};
use windows_sys::Win32::Graphics::Gdi::{
    COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_WINDOW, COLOR_WINDOWTEXT, GetSysColor,
};
use windows_sys::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetWindowThreadProcessId, SPI_GETHIGHCONTRAST, SystemParametersInfoW,
};

use crate::desktop::process_path;
use crate::{from_wide, wide};

/// How the user wants Windows to look.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Preferences {
    /// Dark taskbar and Start menu.
    pub dark: bool,
    /// Translucent surfaces.
    pub transparency: bool,
    /// Colors of the high contrast mode, if it is on.
    pub high_contrast: Option<SystemColors>,
    /// Size of the text, 1 being the usual one.
    pub text_scale: f32,
}

/// Reads the current preferences; the usual ones if Windows does not tell.
pub fn preferences() -> Preferences {
    let personalize = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
    let scale = setting(r"Software\Microsoft\Accessibility", "TextScaleFactor");
    Preferences {
        dark: setting(personalize, "SystemUsesLightTheme") != Some(1),
        transparency: setting(personalize, "EnableTransparency") != Some(0),
        high_contrast: high_contrast(),
        text_scale: scale.unwrap_or(100).clamp(100, 225) as f32 / 100.0,
    }
}

/// Number written by the Settings application.
fn setting(key: &str, name: &str) -> Option<u32> {
    let (key, name) = (wide(key), wide(name));
    let (mut value, mut size) = (0u32, size_of::<u32>() as u32);
    // SAFETY: the strings end in null, and `size` announces the size of
    // `value`. Reading changes nothing.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut value).cast(),
            &mut size,
        )
    };
    (result == 0).then_some(value)
}

fn high_contrast() -> Option<SystemColors> {
    let mut state = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    // SAFETY: the structure is live and announces its own size.
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            state.cbSize,
            (&raw mut state).cast(),
            0,
        )
    };
    if read == 0 || state.dwFlags & HCF_HIGHCONTRASTON == 0 {
        return None;
    }
    let color = |index| {
        // SAFETY: plain value.
        let [red, green, blue, _] = unsafe { GetSysColor(index) }.to_le_bytes();
        Color::rgb(u32::from_be_bytes([0, red, green, blue]))
    };
    Some(SystemColors {
        window: color(COLOR_WINDOW),
        text: color(COLOR_WINDOWTEXT),
        highlight: color(COLOR_HIGHLIGHT),
        highlight_text: color(COLOR_HIGHLIGHTTEXT),
    })
}

/// Language of Windows, among those that Rheo speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum Language {
    English,
    Spanish,
}

/// Language that the user chose for Windows.
pub fn language() -> Language {
    const SPANISH: u16 = 0x0A;
    // SAFETY: no arguments. The low ten bits are the language, without region.
    if unsafe { GetUserDefaultUILanguage() } & 0x3FF == SPANISH {
        Language::Spanish
    } else {
        Language::English
    }
}

/// Date, in the language of Windows, and time, as the user prefers it.
pub fn clock() -> String {
    let (mut date, mut time) = ([0u16; 80], [0u16; 80]);
    let pattern = wide("ddd d MMM");
    let names = wide(match language() {
        Language::English => "en",
        Language::Spanish => "es",
    });
    // SAFETY: the strings end in null and the sizes match the buffers. Null stands for the preferences of
    // the user, the current time and the default calendar and format.
    unsafe {
        GetDateFormatEx(
            names.as_ptr(),
            0,
            null(),
            pattern.as_ptr(),
            date.as_mut_ptr(),
            date.len() as i32,
            null(),
        );
        GetTimeFormatEx(
            null(),
            TIME_NOSECONDS,
            null(),
            null(),
            time.as_mut_ptr(),
            time.len() as i32,
        );
    }
    format!("{}  {}", from_wide(&date), from_wide(&time))
}

/// Charge of the battery.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Power {
    /// From 0 to 100.
    pub percent: u8,
    /// Connected to the mains.
    pub plugged: bool,
}

/// `None` without a battery, or if Windows does not know its charge.
pub fn power() -> Option<Power> {
    const NO_BATTERY: u8 = 128;
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: `status` is a live local.
    let read = unsafe { GetSystemPowerStatus(&mut status) } != 0;
    let known = read && status.BatteryFlag & NO_BATTERY == 0 && status.BatteryLifePercent <= 100;
    known.then_some(Power {
        percent: status.BatteryLifePercent,
        plugged: status.ACLineStatus == 1,
    })
}

/// Name of the application that owns a window, such as "Microsoft Edge". It
/// comes from its file, so it says nothing about what the user is doing.
pub fn app_name(id: WindowId) -> Option<String> {
    let mut pid = 0;
    // SAFETY: any handle value is accepted; `pid` is a live local.
    unsafe { GetWindowThreadProcessId(id.0 as HWND, &mut pid) };
    let path = process_path(pid)?;
    let described = description(&path).filter(|name| !name.trim().is_empty());
    described.or_else(|| {
        let file = path.rsplit('\\').next()?;
        Some(file.strip_suffix(".exe").unwrap_or(file).to_owned())
    })
}

/// Description in the version data of an executable.
fn description(path: &str) -> Option<String> {
    let path = wide(path);
    // SAFETY: `path` ends in null; the other pointer is optional.
    let size = unsafe { GetFileVersionInfoSizeW(path.as_ptr(), null_mut()) };
    if size == 0 {
        return None;
    }
    let mut data = vec![0u8; size as usize];
    // SAFETY: `size` is the size of `data`.
    if unsafe { GetFileVersionInfoW(path.as_ptr(), 0, size, data.as_mut_ptr().cast()) } == 0 {
        return None;
    }
    let query = |name: &str| {
        let (name, mut value, mut length) = (wide(name), null_mut(), 0);
        // SAFETY: `data` holds version data and outlives the result, which
        // points into it.
        let found =
            unsafe { VerQueryValueW(data.as_ptr().cast(), name.as_ptr(), &mut value, &mut length) };
        (found != 0 && length > 0 && !value.is_null()).then_some((value.cast::<u16>(), length))
    };
    let (translation, length) = query(r"\VarFileInfo\Translation")?;
    // Here the length is in bytes, and each entry has two numbers.
    if length < 4 {
        return None;
    }
    // SAFETY: at least four bytes, checked above; they may not be aligned.
    let (language, page) = unsafe {
        (
            translation.read_unaligned(),
            translation.add(1).read_unaligned(),
        )
    };
    let key = format!(r"\StringFileInfo\{language:04x}{page:04x}\FileDescription");
    // Here the length is in characters.
    let (text, length) = query(&key)?;
    let unit = |index: usize| {
        // SAFETY: inside the text that VerQueryValueW found in `data`.
        unsafe { text.add(index).read_unaligned() }
    };
    Some(from_wide(
        &(0..length as usize).map(unit).collect::<Vec<u16>>(),
    ))
}
