use std::io;
use std::ptr::{null, null_mut};
use std::thread;

use windows_sys::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
};
use windows_sys::Win32::UI::Shell::{
    ASSOCF_NONE, ASSOCSTR_EXECUTABLE, AssocQueryStringW, ShellExecuteW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::{from_wide, wide};

/// Opens a program as the Start menu would: by path, by name or by address
/// such as `ms-settings:`. It may take a while, so it happens on a thread of
/// its own, which reports the outcome to `done`.
pub fn launch(
    program: String,
    arguments: String,
    done: impl FnOnce(io::Result<()>) + Send + 'static,
) -> io::Result<()> {
    thread::Builder::new()
        .name("rheo-launch".into())
        .spawn(move || done(open(&program, &arguments)))
        .map(drop)
}

fn open(program: &str, arguments: &str) -> io::Result<()> {
    let (program, arguments) = (wide(program), wide(arguments));
    // Some programs are opened through shell extensions that need COM.
    let mode = COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE;
    // SAFETY: the reserved argument is null. This thread is ours.
    let initialized = unsafe { CoInitializeEx(null(), mode as u32) } >= 0;
    // SAFETY: the strings end in null and outlive the call; the remaining
    // pointers are optional.
    let outcome = unsafe {
        ShellExecuteW(
            null_mut(),
            null(),
            program.as_ptr(),
            arguments.as_ptr(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    let error = io::Error::last_os_error();
    if initialized {
        // SAFETY: balances the call above.
        unsafe { CoUninitialize() };
    }
    // By contract, values above 32 mean success.
    if outcome as isize > 32 {
        Ok(())
    } else {
        Err(error)
    }
}

/// Executable of the default web browser.
pub fn default_browser() -> Option<String> {
    let (protocol, verb) = (wide("https"), wide("open"));
    let mut path = [0u16; 1024];
    let mut length = path.len() as u32;
    // SAFETY: the strings end in null; `length` announces the size of `path`.
    let result = unsafe {
        AssocQueryStringW(
            ASSOCF_NONE,
            ASSOCSTR_EXECUTABLE,
            protocol.as_ptr(),
            verb.as_ptr(),
            path.as_mut_ptr(),
            &mut length,
        )
    };
    (result == 0).then(|| from_wide(&path))
}
