use std::mem::size_of;
use std::ptr::null;

use rheo_core::{Monitor, MonitorId, Platform, Rect, WindowId, WindowSnapshot};
use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO,
    MONITORINFOEXW, MonitorFromWindow,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GA_ROOT, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetAncestor, GetClassNameW,
    GetCursorPos, GetForegroundWindow, GetWindow, GetWindowLongPtrW, GetWindowRect,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, IsZoomed, MONITORINFOF_PRIMARY,
    WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_THICKFRAME,
};

use crate::from_wide;

/// Window classes that make up the Explorer desktop.
const SHELL_CLASSES: [&str; 4] = [
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
];

/// The real Windows desktop of the current session.
///
/// Call [`crate::enable_dpi_awareness`] first; otherwise Windows reports
/// scaled coordinates.
#[derive(Debug, Clone, Copy, Default)]
pub struct Desktop;

impl Platform for Desktop {
    fn windows(&self) -> Vec<WindowSnapshot> {
        let mut handles: Vec<HWND> = Vec::new();
        // SAFETY: the callback receives a pointer to `handles`, which outlives
        // this synchronous call and is not used elsewhere while it runs.
        unsafe { EnumWindows(Some(collect_window), &raw mut handles as LPARAM) };
        handles
            .into_iter()
            .filter_map(|hwnd| self.inspect(WindowId(hwnd as isize)))
            .collect()
    }

    fn inspect(&self, id: WindowId) -> Option<WindowSnapshot> {
        let hwnd = id.0 as HWND;
        // SAFETY: in this whole function, the calls accept any handle value and fail
        // cleanly when the window is gone. Output pointers are to live locals.
        if unsafe { IsWindowVisible(hwnd) } == 0 {
            return None;
        }
        // SAFETY: see above.
        if unsafe { GetAncestor(hwnd, GA_ROOT) } != hwnd {
            return None;
        }
        let mut pid = 0;
        // SAFETY: see above.
        if unsafe { GetWindowThreadProcessId(hwnd, &mut pid) } == 0 {
            return None;
        }
        // SAFETY: see above.
        let (style, ex_style) = unsafe {
            (
                GetWindowLongPtrW(hwnd, GWL_STYLE) as u32,
                GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32,
            )
        };
        let class = class_name(hwnd);
        // SAFETY: see above.
        let (monitor, owner, minimized, maximized) = unsafe {
            (
                MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST),
                GetWindow(hwnd, GW_OWNER),
                IsIconic(hwnd) != 0,
                IsZoomed(hwnd) != 0,
            )
        };
        let frame = frame(hwnd)?;
        Some(WindowSnapshot {
            id,
            pid,
            process: process_name(pid),
            frame,
            monitor: MonitorId(monitor as isize),
            cloaked: is_cloaked(hwnd),
            system_surface: SHELL_CLASSES.contains(&class.as_str()),
            class,
            owner: (!owner.is_null()).then_some(WindowId(owner as isize)),
            tool_window: ex_style & WS_EX_TOOLWINDOW != 0,
            no_activate: ex_style & WS_EX_NOACTIVATE != 0,
            app_window: ex_style & WS_EX_APPWINDOW != 0,
            resizable: style & WS_THICKFRAME != 0,
            minimized,
            maximized,
            fullscreen: !maximized && !minimized && monitor_bounds(monitor) == Some(frame),
        })
    }

    fn monitors(&self) -> Vec<Monitor> {
        let mut handles: Vec<HMONITOR> = Vec::new();
        // SAFETY: same contract as `EnumWindows` above.
        unsafe {
            EnumDisplayMonitors(
                std::ptr::null_mut(),
                null(),
                Some(collect_monitor),
                &raw mut handles as LPARAM,
            )
        };
        handles.into_iter().filter_map(monitor).collect()
    }

    fn exists(&self, id: WindowId, pid: u32) -> bool {
        let mut owner = 0;
        // SAFETY: any handle value is accepted; `owner` is a live local.
        unsafe { GetWindowThreadProcessId(id.0 as HWND, &mut owner) };
        owner != 0 && owner == pid
    }

    fn min_size(&self, id: WindowId) -> Option<(i32, i32)> {
        crate::placement::min_size(id)
    }

    fn cursor(&self) -> Option<(i32, i32)> {
        let mut point = POINT::default();
        // SAFETY: `point` is a live local.
        (unsafe { GetCursorPos(&mut point) } != 0).then_some((point.x, point.y))
    }

    fn foreground(&self) -> Option<WindowId> {
        // SAFETY: no arguments; null means there is no foreground window.
        let hwnd = unsafe { GetForegroundWindow() };
        (!hwnd.is_null()).then_some(WindowId(hwnd as isize))
    }
}

unsafe extern "system" fn collect_window(hwnd: HWND, list: LPARAM) -> i32 {
    // SAFETY: `list` is the exclusive `Vec<HWND>` passed by `windows`.
    unsafe { (*(list as *mut Vec<HWND>)).push(hwnd) };
    1
}

unsafe extern "system" fn collect_monitor(
    handle: HMONITOR,
    _: HDC,
    _: *mut RECT,
    list: LPARAM,
) -> i32 {
    // SAFETY: `list` is the exclusive `Vec<HMONITOR>` passed by `monitors`.
    unsafe { (*(list as *mut Vec<HMONITOR>)).push(handle) };
    1
}

pub(crate) fn rect(r: RECT) -> Rect {
    Rect::from_edges(r.left, r.top, r.right, r.bottom)
}

fn class_name(hwnd: HWND) -> String {
    // 256 is the documented maximum length of a class name.
    let mut buffer = [0u16; 257];
    // SAFETY: the length passed matches the buffer.
    unsafe { GetClassNameW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    from_wide(&buffer)
}

/// Reads a plain-data DWM attribute.
pub(crate) fn dwm_attribute<T: Copy>(hwnd: HWND, attribute: i32, mut value: T) -> Option<T> {
    // SAFETY: pointer and size describe `value`; callers pass the type that the
    // attribute is documented to have.
    let result = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            attribute as u32,
            (&raw mut value).cast(),
            size_of::<T>() as u32,
        )
    };
    (result >= 0).then_some(value)
}

fn is_cloaked(hwnd: HWND) -> bool {
    dwm_attribute(hwnd, DWMWA_CLOAKED, 0u32).is_some_and(|reason| reason != 0)
}

fn frame(hwnd: HWND) -> Option<Rect> {
    // Windows 10+ windows have invisible resize borders that `GetWindowRect`
    // includes; DWM knows the part that is actually drawn.
    if let Some(bounds) = dwm_attribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, RECT::default()) {
        return Some(rect(bounds));
    }
    let mut bounds = RECT::default();
    // SAFETY: `bounds` is a live local.
    (unsafe { GetWindowRect(hwnd, &mut bounds) } != 0).then(|| rect(bounds))
}

/// Executable file name, or empty if the process is protected or gone.
fn process_name(pid: u32) -> String {
    let path = process_path(pid).unwrap_or_default();
    path.rsplit('\\').next().unwrap_or_default().to_owned()
}

/// Path of the executable of a process.
pub(crate) fn process_path(pid: u32) -> Option<String> {
    // SAFETY: plain values; returns null on failure.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return None;
    }
    let mut buffer = [0u16; 1024];
    let mut length = buffer.len() as u32;
    // SAFETY: `process` is open and `length` matches the buffer.
    let found =
        unsafe { QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut length) } != 0;
    // SAFETY: opened above and not used afterwards.
    unsafe { CloseHandle(process) };
    found.then(|| from_wide(&buffer))
}

fn monitor_bounds(handle: HMONITOR) -> Option<Rect> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` is live and announces its own size.
    (unsafe { GetMonitorInfoW(handle, &mut info) } != 0).then(|| rect(info.rcMonitor))
}

fn monitor(handle: HMONITOR) -> Option<Monitor> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: `cbSize` announces the extended structure, whose first field is
    // the `MONITORINFO` the function expects.
    if unsafe { GetMonitorInfoW(handle, (&raw mut info).cast()) } == 0 {
        return None;
    }
    let (mut dpi, mut dpi_y) = (96, 96);
    // SAFETY: output pointers are live locals; on failure 96 is kept.
    unsafe { GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y) };
    Some(Monitor {
        id: MonitorId(handle as isize),
        name: from_wide(&info.szDevice),
        bounds: rect(info.monitorInfo.rcMonitor),
        work_area: rect(info.monitorInfo.rcWork),
        dpi,
        primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
    })
}
