use std::collections::BTreeMap;

use rheo_layout::{Layout, Rect};

use crate::WindowId;

/// Workspaces that always exist, numbered from 1.
pub const WORKSPACES: u8 = 9;

/// What the user's configuration says about a workspace.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Preset {
    /// Name to show next to the number.
    pub name: String,
    /// Symbol to show with the name, or empty.
    pub icon: String,
    /// Its own layout.
    pub layout: Option<Layout>,
    /// Monitor where it opens, by device name, while connected.
    pub monitor: Option<String>,
    /// Executables whose windows open here. Case-insensitive.
    pub apps: Vec<String>,
}

/// A workspace as seen from outside.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceInfo {
    /// Number, from 1.
    pub number: u8,
    /// Name from the configuration, or empty.
    pub name: String,
    /// Symbol to show with the name, or empty.
    pub icon: String,
    /// Monitor that shows it, or that last did.
    pub monitor: Option<String>,
    /// Some monitor is showing it.
    pub visible: bool,
    /// It is the one in use.
    pub current: bool,
    /// Windows in it.
    pub windows: usize,
    /// Its layout.
    pub layout: Layout,
}

/// What is worth remembering between runs. Layouts are not: their place is the
/// configuration, which an old choice would silently override.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkspaceState {
    /// Workspace shown on each monitor, by device name.
    pub shown: BTreeMap<String, u8>,
    /// Windows with their process and workspace.
    pub windows: Vec<(WindowId, u32, u8)>,
}

/// Windows to show and to hide after a change of workspace.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Veil {
    /// Windows that must become visible.
    pub show: Vec<WindowId>,
    /// Windows that must disappear.
    pub hide: Vec<WindowId>,
}

/// Who should receive the focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusWish {
    /// This window.
    Window(WindowId),
    /// Nobody: the workspace is empty.
    Desktop,
}

/// A window that is not tiled and has to follow its workspace to a monitor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Relocation {
    /// Window to move.
    pub id: WindowId,
    /// Visible bounds on the new monitor.
    pub frame: Rect,
    /// Maximize it again there.
    pub maximized: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Space {
    pub(crate) preset: Preset,
    /// Monitor that shows it, or that last did.
    pub(crate) monitor: Option<String>,
    /// Layout chosen while running.
    pub(crate) layout: Option<Layout>,
    pub(crate) last_focus: Option<WindowId>,
}
