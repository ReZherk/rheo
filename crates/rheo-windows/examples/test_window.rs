//! An ordinary window for the integration tests, controlled through stdin.
//!
//! Prints its handle and obeys one command per line: `show`, `maximize`,
//! `minimize`, `restore`, `close`, or `hang`, which stops responding.

#![allow(unsafe_code, clippy::unwrap_used, clippy::panic)]

use std::ptr::{null, null_mut};
use std::thread;
use std::time::Duration;

use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DispatchMessageW, GetMessageW, HWND_BOTTOM, MSG, PostMessageW, SW_MAXIMIZE,
    SW_RESTORE, SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SetWindowPos, ShowWindowAsync, WM_APP, WM_CLOSE, WS_OVERLAPPEDWINDOW,
};

fn main() {
    rheo_windows::enable_dpi_awareness().unwrap();
    let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
    // SAFETY: the class name is null-terminated and is a system class. At the
    // bottom of the stack, the window does not disturb whoever runs the tests.
    let window = unsafe {
        let window = CreateWindowExW(
            0,
            class.as_ptr(),
            null(),
            WS_OVERLAPPEDWINDOW,
            140,
            90,
            420,
            310,
            null_mut(),
            null_mut(),
            null_mut(),
            null(),
        );
        let flags = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE;
        SetWindowPos(window, HWND_BOTTOM, 0, 0, 0, 0, flags);
        window
    };
    println!("{}", window as isize);

    let handle = window as isize;
    thread::spawn(move || {
        let window = handle as *mut _;
        for line in std::io::stdin().lines() {
            // SAFETY: both functions accept any handle and post their request.
            unsafe {
                match line.unwrap().as_str() {
                    "show" => ShowWindowAsync(window, SW_SHOWNOACTIVATE),
                    "maximize" => ShowWindowAsync(window, SW_MAXIMIZE),
                    "minimize" => ShowWindowAsync(window, SW_SHOWMINNOACTIVE),
                    "restore" => ShowWindowAsync(window, SW_RESTORE),
                    "hang" => PostMessageW(window, WM_APP, 0, 0),
                    "close" => PostMessageW(window, WM_CLOSE, 0, 0),
                    other => panic!("unknown command: {other}"),
                };
            }
        }
        // The test is gone, whatever the reason.
        std::process::exit(0);
    });

    let mut message = MSG::default();
    // SAFETY: `message` is a live local.
    while unsafe { GetMessageW(&mut message, null_mut(), 0, 0) } > 0 {
        if message.message == WM_APP {
            thread::sleep(Duration::from_secs(60));
        }
        // SAFETY: filled in by GetMessageW.
        unsafe { DispatchMessageW(&message) };
    }
}
