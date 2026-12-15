use rheo_layout::Rect;

/// Opaque monitor identifier. Valid only until the next display change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MonitorId(pub isize);

/// A connected display.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Monitor {
    /// Runtime identifier.
    pub id: MonitorId,
    /// Device name, such as `\\.\DISPLAY1`.
    pub name: String,
    /// Full bounds.
    pub bounds: Rect,
    /// Bounds minus the taskbar and other app bars.
    pub work_area: Rect,
    /// Effective DPI (96 = 100 %).
    pub dpi: u32,
    /// Whether this is the primary monitor.
    pub primary: bool,
}
