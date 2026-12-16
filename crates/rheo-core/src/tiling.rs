use std::collections::BTreeMap;

use rheo_layout::{Layout, Rect, Slot};

use crate::WindowId;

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

/// What Rheo remembers about a window it manages, tiled or not. The position in
/// the list decides the position in the layout.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Tile {
    pub(crate) id: WindowId,
    /// Tells a window from another one that reuses its identifier.
    pub(crate) pid: u32,
    /// Workspace it belongs to, from 0, which also decides the monitor. The
    /// actual position does not count: a window too large for its place could
    /// spill onto another monitor and would jump back and forth.
    pub(crate) space: usize,
    /// Windows did not let Rheo hide it.
    pub(crate) stuck: bool,
    /// The user put it in the main side of the master-stack layout. If nobody is
    /// there, the first window is.
    pub(crate) main: bool,
    /// The user took the window out of the layout.
    pub(crate) floating: bool,
    /// Windows did not let Rheo move it.
    pub(crate) denied: bool,
    /// Nothing can be done with it, typically because it has more privileges.
    pub(crate) unreachable: bool,
    /// Share of the space, chosen by the user, and smallest size.
    pub(crate) slot: Slot,
    /// Whether the smallest size in `slot` is known.
    pub(crate) measured: bool,
    /// Times that the application did not say its smallest size.
    pub(crate) silences: u8,
}
