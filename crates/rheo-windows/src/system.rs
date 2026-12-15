use std::io;
use std::mem::size_of;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::null_mut;
use std::sync::OnceLock;
use std::thread;
use std::time::Duration;

use windows_sys::Wdk::System::SystemServices::RtlGetVersion;
use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::Security::{
    GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
};
use windows_sys::Win32::System::Console::{CTRL_BREAK_EVENT, CTRL_C_EVENT, SetConsoleCtrlHandler};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW;
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};

use crate::from_wide;

/// Makes Windows report physical pixels on every monitor. Call it before any
/// other function that deals with windows.
pub fn enable_dpi_awareness() -> io::Result<()> {
    // SAFETY: the argument is one of the documented constants.
    match unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) } {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}

/// Windows build number, such as 22631.
pub fn os_build() -> u32 {
    let mut info = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    // SAFETY: the structure is live and announces its own size. Unlike
    // GetVersionEx, this function does not depend on the manifest.
    unsafe { RtlGetVersion(&mut info) };
    info.dwBuildNumber
}

/// Opens the access token of this process for reading.
pub(crate) fn process_token() -> io::Result<OwnedHandle> {
    let mut token = null_mut();
    // SAFETY: the pseudo-handle is always valid; `token` is a live local.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: just opened, with no other owner.
    Ok(unsafe { OwnedHandle::from_raw_handle(token) })
}

/// Whether this process has administrator privileges.
pub fn is_elevated() -> io::Result<bool> {
    let token = process_token()?;
    let mut elevation = TOKEN_ELEVATION::default();
    let mut length = 0;
    // SAFETY: pointer and size describe `elevation`, the type documented for
    // this information class.
    let read = unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenElevation,
            (&raw mut elevation).cast(),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut length,
        )
    };
    if read == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(elevation.TokenIsElevated != 0)
    }
}

/// Executable names of all running processes.
pub fn running_processes() -> io::Result<Vec<String>> {
    // SAFETY: plain values.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: just created, with no other owner.
    let snapshot = unsafe { OwnedHandle::from_raw_handle(snapshot) };
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut names = Vec::new();
    // SAFETY: the snapshot is open and `entry` announces its own size.
    let mut more = unsafe { Process32FirstW(snapshot.as_raw_handle(), &mut entry) };
    while more != 0 {
        names.push(from_wide(&entry.szExeFile));
        // SAFETY: as above.
        more = unsafe { Process32NextW(snapshot.as_raw_handle(), &mut entry) };
    }
    Ok(names)
}

type Callback = Box<dyn Fn() + Send + Sync>;
static ON_CLOSE: OnceLock<Callback> = OnceLock::new();

/// Runs `callback` on Ctrl+C or when the console closes, instead of ending the
/// process abruptly. Can be set once per process.
pub fn on_console_close(callback: impl Fn() + Send + Sync + 'static) -> io::Result<()> {
    if ON_CLOSE.set(Box::new(callback)).is_err() {
        return Err(io::Error::from(io::ErrorKind::AlreadyExists));
    }
    // SAFETY: the handler has the required signature and is never unloaded.
    match unsafe { SetConsoleCtrlHandler(Some(console_handler), 1) } {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}

unsafe extern "system" fn console_handler(event: u32) -> i32 {
    if let Some(callback) = ON_CLOSE.get() {
        callback();
    }
    if !matches!(event, CTRL_C_EVENT | CTRL_BREAK_EVENT) {
        // The console is going away: Windows ends the process when this
        // returns, so leave time for a clean exit.
        thread::sleep(Duration::from_secs(3));
    }
    1
}
