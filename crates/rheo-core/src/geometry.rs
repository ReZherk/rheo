/// Rectangle in physical pixels, in virtual-desktop coordinates.
///
/// Coordinates may be negative: monitors left of or above the primary one
/// start below zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    /// Left edge.
    pub x: i32,
    /// Top edge.
    pub y: i32,
    /// Width; zero or negative means empty.
    pub width: i32,
    /// Height; zero or negative means empty.
    pub height: i32,
}

impl Rect {
    /// Builds a rectangle from its edges.
    pub fn from_edges(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            x: left,
            y: top,
            width: right.saturating_sub(left),
            height: bottom.saturating_sub(top),
        }
    }

    /// Whether the rectangle covers no pixels.
    pub fn is_empty(&self) -> bool {
        self.width <= 0 || self.height <= 0
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_support_negative_coordinates() {
        let rect = Rect::from_edges(-1920, 596, 0, 1676);
        assert_eq!(
            (rect.x, rect.y, rect.width, rect.height),
            (-1920, 596, 1920, 1080)
        );
        assert!(!rect.is_empty());
    }

    #[test]
    fn inverted_and_extreme_edges_do_not_overflow() {
        assert!(Rect::from_edges(10, 0, 0, 10).is_empty());
        assert_eq!(Rect::from_edges(i32::MIN, 0, i32::MAX, 1).width, i32::MAX);
    }
}
