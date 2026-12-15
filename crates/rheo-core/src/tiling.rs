use std::collections::BTreeMap;

use rheo_layout::{Layout, Rect, Slot};

use crate::{MonitorId, WindowId};

/// How to arrange windows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tiling {
    /// Whether Rheo moves windows at all.
    pub enabled: bool,
    /// Layout of the monitors that do not have one of their own.
    pub layout: Layout,
    /// Layouts by monitor name.
    pub layouts: BTreeMap<String, Layout>,
    /// Separation between windows, in logical units (1/96 inch).
    pub gap: i32,
    /// Share of the main window in the master-stack layout.
    pub master_percent: u8,
}

/// A window and the visible bounds it should have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    /// Window to move.
    pub id: WindowId,
    /// Bounds without invisible borders.
    pub frame: Rect,
}

/// What Rheo remembers about a window that can be tiled. The position in the
/// list decides the position in the layout.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Tile {
    pub(crate) id: WindowId,
    /// Tells a window from another one that reuses its identifier.
    pub(crate) pid: u32,
    /// Monitor the window belongs to. It does not follow the actual position:
    /// a window too large for its place could spill onto another monitor and
    /// would jump back and forth.
    pub(crate) monitor: MonitorId,
    /// The user took the window out of the layout.
    pub(crate) floating: bool,
    /// Windows did not let Rheo move it.
    pub(crate) denied: bool,
    /// Share of the space, chosen by the user, and smallest size.
    pub(crate) slot: Slot,
    /// Whether the smallest size in `slot` is known.
    pub(crate) measured: bool,
}
