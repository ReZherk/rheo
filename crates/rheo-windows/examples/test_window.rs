//! An ordinary window for the integration tests, controlled through stdin.
//!
//! `test_window [min_width min_height]` prints its handle and obeys one
//! command per line: `show`, `hide`, `maximize`, `minimize`, `restore`, `fullscreen`,
//! `grab`, `slide x y width height`, `drag x y width height`, `close`, or `hang`, which stops responding.

#![allow(unsafe_code, clippy::unwrap_used, clippy::panic)]

use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use std::thread;
use std::time::Duration;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows_sys::Win32::UI::Accessibility::NotifyWinEvent;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, EVENT_SYSTEM_MOVESIZEEND,
    EVENT_SYSTEM_MOVESIZESTART, GWL_STYLE, GetMessageW, HWND_BOTTOM, MINMAXINFO, MSG, OBJID_WINDOW,
    PostMessageW, RegisterClassExW, SW_HIDE, SW_MAXIMIZE, SW_RESTORE, SW_SHOWMINNOACTIVE,
    SW_SHOWNOACTIVATE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    SetWindowLongPtrW, SetWindowPos, ShowWindowAsync, WM_APP, WM_CLOSE, WM_GETMINMAXINFO,
    WNDCLASSEXW, WS_OVERLAPPEDWINDOW, WS_POPUP, WS_VISIBLE,
};

static MINIMUM: OnceLock<(i32, i32)> = OnceLock::new();

fn main() {
    rheo_windows::enable_dpi_awareness().unwrap();
    let numbers: Vec<i32> = std::env::args()
        .skip(1)
        .map(|text| text.parse().unwrap())
        .collect();
    if let [width, height] = numbers[..] {
        MINIMUM.set((width, height)).unwrap();
    }
    let class: Vec<u16> = "RheoTestWindow\0".encode_utf16().collect();
    let description = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(window_proc),
        lpszClassName: class.as_ptr(),
        ..Default::default()
    };
    // SAFETY: the class name and its description outlive the calls.
    let window = unsafe {
        RegisterClassExW(&description);
        CreateWindowExW(
            0,
            class.as_ptr(),
            null(),
            WS_OVERLAPPEDWINDOW,
            140,
            90,
            620,
            510,
            null_mut(),
            null_mut(),
            null_mut(),
            null(),
        )
    };
    // At the bottom, the window does not disturb whoever runs the tests.
    let flags = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE;
    // SAFETY: the window belongs to this thread.
    unsafe { SetWindowPos(window, HWND_BOTTOM, 0, 0, 0, 0, flags) };
    println!("{}", window as isize);

    let handle = window as isize;
    thread::spawn(move || {
        for line in std::io::stdin().lines() {
            obey(handle as HWND, &line.unwrap());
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

fn obey(window: HWND, command: &str) {
    let words: Vec<&str> = command.split(' ').collect();
    // SAFETY (all blocks): the functions accept any handle.
    match words[..] {
        // SAFETY: see above.
        ["show"] => unsafe { ShowWindowAsync(window, SW_SHOWNOACTIVATE) },
        // SAFETY: see above.
        ["hide"] => unsafe { ShowWindowAsync(window, SW_HIDE) },
        // SAFETY: see above.
        ["maximize"] => unsafe { ShowWindowAsync(window, SW_MAXIMIZE) },
        // SAFETY: see above.
        ["minimize"] => unsafe { ShowWindowAsync(window, SW_SHOWMINNOACTIVE) },
        // SAFETY: see above.
        ["restore"] => unsafe { ShowWindowAsync(window, SW_RESTORE) },
        // SAFETY: see above.
        ["hang"] => unsafe { PostMessageW(window, WM_APP, 0, 0) },
        // SAFETY: see above.
        ["close"] => unsafe { PostMessageW(window, WM_CLOSE, 0, 0) },
        ["fullscreen"] => {
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            // SAFETY: `info` is live and announces its own size.
            unsafe {
                let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
                GetMonitorInfoW(monitor, &mut info);
                SetWindowLongPtrW(window, GWL_STYLE, (WS_POPUP | WS_VISIBLE) as isize);
            }
            let area = info.rcMonitor;
            let (width, height) = (area.right - area.left, area.bottom - area.top);
            let flags = SWP_NOACTIVATE | SWP_NOZORDER | SWP_FRAMECHANGED;
            // SAFETY: see above.
            unsafe {
                SetWindowPos(
                    window,
                    null_mut(),
                    area.left,
                    area.top,
                    width,
                    height,
                    flags,
                )
            }
        }
        // SAFETY: see above. What Windows raises when the user starts a drag.
        ["grab"] => unsafe {
            NotifyWinEvent(EVENT_SYSTEM_MOVESIZESTART, window, OBJID_WINDOW, 0);
            1
        },
        [action @ ("drag" | "slide"), x, y, width, height] => {
            let [x, y, width, height] = [x, y, width, height].map(|text| text.parse().unwrap());
            // SAFETY: see above. The event is the one Windows raises when the
            // user releases the mouse.
            unsafe {
                SetWindowPos(
                    window,
                    null_mut(),
                    x,
                    y,
                    width,
                    height,
                    SWP_NOACTIVATE | SWP_NOZORDER,
                );
                if action == "drag" {
                    NotifyWinEvent(EVENT_SYSTEM_MOVESIZEEND, window, OBJID_WINDOW, 0);
                }
            }
            1
        }
        _ => panic!("unknown command: {command}"),
    };
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_GETMINMAXINFO
        && let Some((width, height)) = MINIMUM.get()
    {
        // SAFETY: with this message, `lparam` points to a MINMAXINFO.
        let info = unsafe { &mut *(lparam as *mut MINMAXINFO) };
        info.ptMinTrackSize.x = *width;
        info.ptMinTrackSize.y = *height;
        return 0;
    }
    // SAFETY: forwards the arguments received from Windows unchanged.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}
