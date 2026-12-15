use rheo_layout::Rect;

use crate::MonitorId;

/// Opaque window identifier (an `HWND` on Windows).
///
/// The system recycles these values, so a `WindowId` is only a key for
/// re-inspecting a window, never proof that the window still exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WindowId(pub isize);

/// Everything the engine needs to know about a visible top-level window.
///
/// The title is deliberately absent: titles carry personal data (documents,
/// chats, URLs) and nothing in the engine needs them yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowSnapshot {
    /// Window identifier.
    pub id: WindowId,
    /// Owning process id.
    pub pid: u32,
    /// Executable file name, or empty when it could not be read.
    pub process: String,
    /// Window class name.
    pub class: String,
    /// Visible bounds, excluding invisible resize borders where known.
    pub frame: Rect,
    /// Monitor holding most of the window.
    pub monitor: MonitorId,
    /// Hidden by the compositor, e.g. on another virtual desktop.
    pub cloaked: bool,
    /// Belongs to the desktop shell (taskbar, wallpaper...).
    pub system_surface: bool,
    /// Window it depends on; typical of dialogs.
    pub owner: Option<WindowId>,
    /// Tool window: excluded from Alt+Tab.
    pub tool_window: bool,
    /// Refuses activation; typical of overlays.
    pub no_activate: bool,
    /// Explicitly asks to appear on the taskbar.
    pub app_window: bool,
    /// Can be resized by the user.
    pub resizable: bool,
    /// Minimized.
    pub minimized: bool,
    /// Maximized.
    pub maximized: bool,
    /// Covers its whole monitor, taskbar included, without being maximized.
    pub fullscreen: bool,
}

/// Recognizes a window later, even if its identifier has been reused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowIdentity {
    /// Window identifier.
    pub id: WindowId,
    /// Owning process.
    pub pid: u32,
    /// Start time of that process, in system units. Together with `pid` it
    /// identifies the process for good.
    pub process_started: u64,
}

/// Where a window was before Rheo moved it, and how to recognize it later.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OriginalWindow {
    /// Which window.
    pub window: WindowIdentity,
    /// Full bounds, invisible borders included.
    pub bounds: Rect,
    /// Bounds to return to when leaving the maximized state.
    pub normal: Rect,
    /// Was maximized.
    pub maximized: bool,
}

#[cfg(test)]
impl WindowSnapshot {
    /// An ordinary application window, for tests to tweak.
    pub(crate) fn sample(id: isize) -> Self {
        Self {
            id: WindowId(id),
            pid: 1,
            process: "app.exe".into(),
            class: "App".into(),
            frame: Rect::from_edges(0, 0, 800, 600),
            monitor: MonitorId(1),
            cloaked: false,
            system_surface: false,
            owner: None,
            tool_window: false,
            no_activate: false,
            app_window: false,
            resizable: true,
            minimized: false,
            maximized: false,
            fullscreen: false,
        }
    }
}
