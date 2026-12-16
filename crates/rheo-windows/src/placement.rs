//! Moving windows of other applications, and undoing it.
//!
//! Requests are posted to the owner of each window instead of waiting for it,
//! so an application that stopped responding cannot stop Rheo.

use std::io;
use std::mem::size_of;
use std::ptr::null_mut;
use std::thread;
use std::time::{Duration, Instant};

use rheo_core::{OriginalWindow, Rect, WindowId, WindowIdentity};
use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::DWMWA_EXTENDED_FRAME_BOUNDS;
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromRect,
    MonitorFromWindow,
};
use windows_sys::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, GetForegroundWindow, GetShellWindow, GetWindowPlacement,
    GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible, IsZoomed, MINMAXINFO,
    PostMessageW, SMTO_ABORTIFHUNG, SW_HIDE, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE,
    SW_SHOWMAXIMIZED, SW_SHOWMINNOACTIVE, SW_SHOWNA, SW_SHOWNOACTIVATE, SWP_ASYNCWINDOWPOS,
    SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_NOZORDER, SendMessageTimeoutW, SetForegroundWindow,
    SetWindowPlacement, SetWindowPos, ShowWindowAsync, WINDOWPLACEMENT, WM_CLOSE, WM_GETMINMAXINFO,
    WPF_ASYNCWINDOWPLACEMENT, WPF_RESTORETOMAXIMIZED,
};

use crate::desktop::{dwm_attribute, rect};

/// How long to wait for a window to leave the maximized state. Its borders
/// cannot be measured before.
const UNMAXIMIZE_WAIT: Duration = Duration::from_millis(150);

/// How long to wait for a window that is moving, to measure its borders.
const SETTLE_WAIT: Duration = Duration::from_millis(50);

/// No border is wider, even on the largest scale.
const WIDEST_BORDER: i32 = 64;

/// How long to wait for a window that is about to appear, to focus it.
const APPEAR_WAIT: Duration = Duration::from_millis(150);

/// How long an application may take to tell its minimum size.
const ANSWER_WAIT_MS: u32 = 50;

/// Records where a window is. `None` if it is gone or cannot be identified,
/// in which case it must not be moved.
pub fn capture(id: WindowId) -> Option<OriginalWindow> {
    let hwnd = id.0 as HWND;
    let window = identify(id)?;
    let placement = window_placement(hwnd)?;
    Some(OriginalWindow {
        window,
        bounds: bounds(hwnd)?,
        normal: rect(placement.rcNormalPosition),
        maximized: is_maximized(hwnd),
    })
}

/// Tells a window apart from any other, now or later. `None` if it is gone or
/// its process cannot be read.
pub fn identify(id: WindowId) -> Option<WindowIdentity> {
    let (pid, process_started) = identity(id.0 as HWND)?;
    Some(WindowIdentity {
        id,
        pid,
        process_started,
    })
}

/// Whether the recorded window still exists and is the same one.
pub fn still_exists(window: &WindowIdentity) -> bool {
    identify(window.id) == Some(*window)
}

/// Makes a window disappear, also from the taskbar and Alt+Tab, keeping its
/// position and state. Record it first: hidden windows outlive this process.
pub fn hide(id: WindowId) -> io::Result<()> {
    // SAFETY: any handle value is accepted.
    check(unsafe { ShowWindowAsync(id.0 as HWND, SW_HIDE) })
}

/// Shows a hidden window as it was, without activating it, and within reach
/// even if its monitor is gone. Does nothing if the window no longer exists.
pub fn show(window: &WindowIdentity) -> io::Result<()> {
    if !still_exists(window) {
        return Ok(());
    }
    let hwnd = window.id.0 as HWND;
    // Windows does not bring hidden windows back from a lost monitor.
    // SAFETY: any handle value is accepted.
    let (minimized, reachable) = unsafe {
        (
            IsIconic(hwnd) != 0,
            !MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL).is_null(),
        )
    };
    let moved = if minimized || reachable {
        Ok(())
    } else {
        bring_near(hwnd)
    };
    // SAFETY: as above.
    check(unsafe { ShowWindowAsync(hwnd, SW_SHOWNA) }).and(moved)
}

/// Moves a window to the monitor closest to it.
fn bring_near(hwnd: HWND) -> io::Result<()> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` is live and announces its own size.
    check(unsafe {
        GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info)
    })?;
    let area = rect(info.rcWork);
    let old = bounds(hwnd).ok_or_else(io::Error::last_os_error)?;
    let (width, height) = (old.width.min(area.width), old.height.min(area.height));
    let target = Rect {
        x: old.x.clamp(area.x, area.right() - width),
        y: old.y.clamp(area.y, area.bottom() - height),
        width,
        height,
    };
    set_bounds(hwnd, target)
}

/// Moves a window to another place because the user asked, keeping it
/// maximized if it was.
pub fn relocate(id: WindowId, frame: Rect, maximized: bool) -> io::Result<()> {
    if !maximized {
        return place(id, frame);
    }
    let window = identify(id).ok_or_else(io::Error::last_os_error)?;
    // Its size when it stops being maximized.
    let old = window_placement(id.0 as HWND).map_or(frame, |known| rect(known.rcNormalPosition));
    let normal = Rect {
        width: old.width.min(frame.width),
        height: old.height.min(frame.height),
        ..frame
    };
    // A maximized window ignores orders to go to another monitor.
    place(id, normal)?;
    let (x, y) = reserved(normal);
    let original = OriginalWindow {
        window,
        bounds: normal,
        normal: Rect {
            x: normal.x - x,
            y: normal.y - y,
            ..normal
        },
        maximized,
    };
    restore(&original, true)
}

/// What the taskbar and the bars take at the left and at the top of the monitor
/// where an area is. Windows discounts it from the normal position of windows.
fn reserved(area: Rect) -> (i32, i32) {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: the rectangle is live and `info` announces its size.
    let known = unsafe {
        let monitor = MonitorFromRect(&to_rect(area), MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(monitor, &mut info)
    };
    if known == 0 {
        return (0, 0);
    }
    (
        info.rcWork.left - info.rcMonitor.left,
        info.rcWork.top - info.rcMonitor.top,
    )
}

/// Moves a window so that what is *seen* of it fills `frame`. Leaves the
/// maximized state if needed. Does not activate it or change its depth.
pub fn place(id: WindowId, frame: Rect) -> io::Result<()> {
    let hwnd = id.0 as HWND;
    if is_maximized(hwnd) {
        // SAFETY: any handle value is accepted.
        unsafe { ShowWindowAsync(hwnd, SW_SHOWNOACTIVATE) };
        let deadline = Instant::now() + UNMAXIMIZE_WAIT;
        while is_maximized(hwnd) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(2));
        }
    }
    let borders = borders(hwnd).ok_or_else(io::Error::last_os_error)?;
    let target = Rect::from_edges(
        frame.x - borders.left,
        frame.y - borders.top,
        frame.right() + borders.right,
        frame.bottom() + borders.bottom,
    );
    set_bounds(hwnd, target)
}

/// Smallest visible size the application accepts. `None` if it did not answer.
/// This is the only question that waits for the application, and not for long.
pub(crate) fn min_size(id: WindowId) -> Option<(i32, i32)> {
    let hwnd = id.0 as HWND;
    let mut info = MINMAXINFO::default();
    let mut result = 0;
    // SAFETY: the system carries the structure to the other process and back
    // before returning; every pointer is to a live local.
    let answered = unsafe {
        SendMessageTimeoutW(
            hwnd,
            WM_GETMINMAXINFO,
            0,
            &raw mut info as isize,
            SMTO_ABORTIFHUNG,
            ANSWER_WAIT_MS,
            &mut result,
        )
    };
    if answered == 0 {
        return None;
    }
    let (borders_x, borders_y) = borders(hwnd).map_or((0, 0), |borders| {
        (borders.left + borders.right, borders.top + borders.bottom)
    });
    let POINT { x, y } = info.ptMinTrackSize;
    Some(((x - borders_x).max(0), (y - borders_y).max(0)))
}

/// Returns a window to its recorded place and state. Does nothing if the
/// window no longer exists. `appearing` says that Rheo has just shown it: any
/// other hidden window was hidden by its application, and stays so.
pub fn restore(window: &OriginalWindow, appearing: bool) -> io::Result<()> {
    if !still_exists(&window.window) {
        return Ok(());
    }
    let hwnd = window.window.id.0 as HWND;
    // SAFETY: any handle value is accepted.
    if !appearing && unsafe { IsWindowVisible(hwnd) } == 0 {
        // Typically closed to the notification area.
        let placement = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            flags: WPF_ASYNCWINDOWPLACEMENT,
            showCmd: SW_HIDE as u32,
            rcNormalPosition: to_rect(window.normal),
            ..Default::default()
        };
        // SAFETY: `placement` is live and announces its own size.
        return check(unsafe { SetWindowPlacement(hwnd, &placement) });
    }
    // SAFETY: any handle value is accepted.
    let minimized = unsafe { IsIconic(hwnd) } != 0;
    let bounds = to_rect(window.bounds);
    // SAFETY: `bounds` is a live local.
    let on_screen = !unsafe { MonitorFromRect(&bounds, MONITOR_DEFAULTTONULL) }.is_null();
    if !minimized && !window.maximized && on_screen {
        if is_maximized(hwnd) {
            // SAFETY: as above.
            unsafe { ShowWindowAsync(hwnd, SW_SHOWNOACTIVATE) };
        }
        // Exact, also for windows snapped to a side of the screen, whose
        // "normal" position is a different one.
        return set_bounds(hwnd, window.bounds);
    }
    // SAFETY: no arguments.
    let focused = unsafe { GetForegroundWindow() } == hwnd;
    // Maximizing activates a window, which would take the focus from the user.
    // Coming back from the minimized state does not.
    let through_minimized = !minimized && window.maximized && !focused;
    // Windows corrects positions that are no longer visible.
    let mut flags = WPF_ASYNCWINDOWPLACEMENT;
    if through_minimized || (minimized && window.maximized) {
        flags |= WPF_RESTORETOMAXIMIZED;
    }
    let state = match (minimized || through_minimized, window.maximized) {
        (true, _) => SW_SHOWMINNOACTIVE,
        (false, true) => SW_SHOWMAXIMIZED,
        (false, false) => SW_SHOWNOACTIVATE,
    };
    let placement = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        flags,
        showCmd: state as u32,
        rcNormalPosition: to_rect(window.normal),
        ..Default::default()
    };
    // SAFETY: `placement` is live and announces its own size.
    check(unsafe { SetWindowPlacement(hwnd, &placement) })?;
    if through_minimized {
        // SAFETY: any handle value is accepted.
        unsafe { ShowWindowAsync(hwnd, SW_SHOWNOACTIVATE) };
    }
    Ok(())
}

/// Gives a window the foreground. Windows may refuse, e.g. while the user is
/// typing elsewhere.
pub fn focus(id: WindowId) -> io::Result<()> {
    let hwnd = id.0 as HWND;
    // It may have been shown a moment ago, and hidden windows cannot have it.
    let deadline = Instant::now() + APPEAR_WAIT;
    // SAFETY: any handle value is accepted.
    while unsafe { IsWindowVisible(hwnd) } == 0 && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(1));
    }
    activate(hwnd)
}

/// Takes the focus away from every window.
pub fn focus_desktop() -> io::Result<()> {
    // SAFETY: no arguments. Null if Explorer is not running.
    let hwnd = unsafe { GetShellWindow() };
    if hwnd.is_null() {
        return Err(io::ErrorKind::NotFound.into());
    }
    activate(hwnd)
}

fn activate(hwnd: HWND) -> io::Result<()> {
    // SAFETY: any handle value is accepted.
    let accepted = unsafe { SetForegroundWindow(hwnd) } != 0;
    // SAFETY: no arguments.
    if accepted || unsafe { GetForegroundWindow() } == hwnd {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Windows did not allow changing the focus",
        ))
    }
}

/// Asks a window to close, as its close button does. The application may ask
/// the user first.
pub fn close(id: WindowId) -> io::Result<()> {
    // SAFETY: any handle value is accepted.
    check(unsafe { PostMessageW(id.0 as HWND, WM_CLOSE, 0, 0) })
}

/// Maximizes a window, or returns it to its normal size.
pub fn toggle_maximized(id: WindowId) -> io::Result<()> {
    let hwnd = id.0 as HWND;
    let command = if is_maximized(hwnd) {
        SW_RESTORE
    } else {
        SW_MAXIMIZE
    };
    // SAFETY: any handle value is accepted.
    check(unsafe { ShowWindowAsync(hwnd, command) })
}

/// Puts a window away, or brings it back if it was.
pub fn set_minimized(id: WindowId, minimized: bool) -> io::Result<()> {
    let hwnd = id.0 as HWND;
    // SAFETY: any handle value is accepted.
    if (unsafe { IsIconic(hwnd) } != 0) == minimized {
        return Ok(());
    }
    let command = if minimized { SW_MINIMIZE } else { SW_RESTORE };
    // SAFETY: any handle value is accepted.
    check(unsafe { ShowWindowAsync(hwnd, command) })
}

/// Lets the engine change the focus on behalf of this process, if this process
/// may do it itself.
pub fn allow_focus_change() {
    // SAFETY: plain value. Failing only means that `focus` may be refused.
    unsafe { AllowSetForegroundWindow(ASFW_ANY) };
}

fn set_bounds(hwnd: HWND, target: Rect) -> io::Result<()> {
    let area = to_rect(target);
    // SAFETY: any handle value is accepted; `area` is a live local.
    let changes_monitor = unsafe {
        MonitorFromRect(&area, MONITOR_DEFAULTTONEAREST)
            != MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST)
    };
    // Entering a monitor with another scale makes the application resize
    // itself, so the second request has the last word.
    for _ in 0..if changes_monitor { 2 } else { 1 } {
        // SAFETY: as above.
        check(unsafe {
            SetWindowPos(
                hwnd,
                null_mut(),
                target.x,
                target.y,
                target.width,
                target.height,
                SWP_ASYNCWINDOWPOS | SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER,
            )
        })?;
    }
    Ok(())
}

fn check(succeeded: i32) -> io::Result<()> {
    if succeeded == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn to_rect(rect: Rect) -> RECT {
    RECT {
        left: rect.x,
        top: rect.y,
        right: rect.right(),
        bottom: rect.bottom(),
    }
}

fn is_maximized(hwnd: HWND) -> bool {
    // SAFETY: any handle value is accepted.
    unsafe { IsZoomed(hwnd) != 0 }
}

fn bounds(hwnd: HWND) -> Option<Rect> {
    let mut bounds = RECT::default();
    // SAFETY: `bounds` is a live local.
    (unsafe { GetWindowRect(hwnd, &mut bounds) } != 0).then(|| rect(bounds))
}

/// Invisible resize borders of a window, different in every application.
///
/// They come from two questions to Windows, and the window may move between
/// them, or the second answer may lag behind. Mixing the old position with the
/// new one would give absurd borders, so the measure is repeated until it
/// holds still.
fn borders(hwnd: HWND) -> Option<RECT> {
    let measure = || {
        let outer = bounds(hwnd)?;
        let seen = visible_bounds(hwnd).unwrap_or(outer);
        let borders = RECT {
            left: seen.x - outer.x,
            top: seen.y - outer.y,
            right: outer.right() - seen.right(),
            bottom: outer.bottom() - seen.bottom(),
        };
        Some((outer, borders))
    };
    let sides = |b: &RECT| [b.left, b.top, b.right, b.bottom];
    let deadline = Instant::now() + SETTLE_WAIT;
    let mut last = measure()?;
    loop {
        thread::sleep(Duration::from_millis(1));
        let next = measure()?;
        let still = next.0 == last.0 && sides(&next.1) == sides(&last.1);
        let plausible = sides(&next.1)
            .iter()
            .all(|side| (0..=WIDEST_BORDER).contains(side));
        if still && plausible {
            return Some(next.1);
        }
        if Instant::now() > deadline {
            // Better a few pixels off than an absurd size.
            return Some(if plausible { next.1 } else { RECT::default() });
        }
        last = next;
    }
}

fn visible_bounds(hwnd: HWND) -> Option<Rect> {
    let seen = dwm_attribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, RECT::default()).map(rect);
    seen.filter(|seen| !seen.is_empty())
}

fn window_placement(hwnd: HWND) -> Option<WINDOWPLACEMENT> {
    let mut placement = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    // SAFETY: `placement` is live and announces its own size.
    (unsafe { GetWindowPlacement(hwnd, &mut placement) } != 0).then_some(placement)
}

/// Process id and start time of the owner of a window.
fn identity(hwnd: HWND) -> Option<(u32, u64)> {
    let mut pid = 0;
    // SAFETY: any handle value is accepted; `pid` is a live local.
    if unsafe { GetWindowThreadProcessId(hwnd, &mut pid) } == 0 {
        return None;
    }
    // SAFETY: plain values; returns null on failure.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return None;
    }
    let mut started = FILETIME::default();
    let (mut a, mut b, mut c) = (started, started, started);
    // SAFETY: `process` is open and the outputs are live locals.
    let read = unsafe { GetProcessTimes(process, &mut started, &mut a, &mut b, &mut c) };
    // SAFETY: opened above and not used afterwards.
    unsafe { CloseHandle(process) };
    let time = u64::from(started.dwHighDateTime) << 32 | u64::from(started.dwLowDateTime);
    (read != 0).then_some((pid, time))
}
