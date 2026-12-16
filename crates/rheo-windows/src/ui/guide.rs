use std::io;
use std::mem::size_of_val;
use std::ptr::{null, null_mut};
use std::sync::{Arc, Mutex};

use rheo_core::{Monitor, Rect};
use rheo_render::Scene;
use windows::Win32::UI::Accessibility::UIA_PaneControlTypeId;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, SW_SHOWNOACTIVATE, ShowWindow, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use super::automation::{self, View};
use super::paint::{Canvas, Painter};
use super::preferences::preferences;
use super::strip::{VIEWS, describe, register_class};
use crate::wide;

/// Class of the window of the guide of shortcuts.
pub const GUIDE_CLASS: &str = "RheoGuide";

/// Free space that the guide leaves around it, as a part of the monitor.
const ROOM: f32 = 0.9;

/// What to read at a glance, with its size in logical units.
#[derive(Debug, Clone, PartialEq)]
pub struct Glance {
    /// Its contents.
    pub scene: Scene,
    /// Width of the surface.
    pub width: f32,
    /// Height of the surface.
    pub height: f32,
}

pub(super) fn register() -> io::Result<()> {
    register_class(GUIDE_CLASS, window_proc)
}

/// A picture in the middle of a monitor. It exists only while it is in sight,
/// and neither the mouse nor the keyboard notice it.
pub(super) struct OpenGuide {
    window: HWND,
    /// The image has to live as long as the window that shows it.
    _canvas: Canvas,
}

impl OpenGuide {
    pub(super) fn open(glance: &Glance, monitor: &Monitor, painter: &Painter) -> io::Result<Self> {
        let Rect {
            x,
            y,
            width: wide_room,
            height: high_room,
        } = monitor.work_area;
        let scale = (monitor.dpi as f32 / 96.0 * preferences().text_scale)
            .min(wide_room as f32 * ROOM / glance.width)
            .min(high_room as f32 * ROOM / glance.height);
        let pixels = |units: f32| (units * scale).round() as i32;
        let size = (pixels(glance.width), pixels(glance.height));
        let origin = (x + (wide_room - size.0) / 2, y + (high_room - size.1) / 2);
        let canvas = Canvas::new(size.0, size.1)?;
        painter
            .draw(&canvas, &glance.scene, scale)
            .map_err(io::Error::other)?;
        let (class, title) = (wide(GUIDE_CLASS), wide("Rheo"));
        // SAFETY: the strings end in null and outlive the call; null asks for
        // this executable.
        let window = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOOLWINDOW
                    | WS_EX_TOPMOST,
                class.as_ptr(),
                title.as_ptr(),
                WS_POPUP,
                origin.0,
                origin.1,
                size.0,
                size.1,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            )
        };
        if window.is_null() {
            return Err(io::Error::last_os_error());
        }
        let view = Arc::new(Mutex::new(View {
            window: window as isize,
            origin,
            size,
            scale,
            name: "Rheo",
            kind: UIA_PaneControlTypeId,
            elements: Vec::new(),
            focused: None,
        }));
        automation::publish(&view, &glance.scene.elements, None);
        VIEWS.with_borrow_mut(|views| views.insert(window as isize, view));
        // From here on, dropping it destroys the window.
        let guide = Self {
            window,
            _canvas: canvas,
        };
        let corners = DWMWCP_ROUND;
        // SAFETY: a window of this thread, and a live value with its size.
        unsafe {
            DwmSetWindowAttribute(
                window,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                (&raw const corners).cast(),
                size_of_val(&corners) as u32,
            );
        }
        guide._canvas.show(window)?;
        // SAFETY: as above.
        unsafe { ShowWindow(window, SW_SHOWNOACTIVATE) };
        Ok(guide)
    }
}

impl Drop for OpenGuide {
    fn drop(&mut self) {
        VIEWS.with_borrow_mut(|views| views.remove(&(self.window as isize)));
        // SAFETY: created by this thread and destroyed once.
        unsafe { DestroyWindow(self.window) };
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if let Some(answer) = describe(hwnd, message, wparam, lparam) {
        return answer;
    }
    // SAFETY: forwards the arguments received from Windows unchanged.
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}
