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

    /// Right edge, exclusive.
    pub fn right(&self) -> i32 {
        self.x.saturating_add(self.width)
    }

    /// Bottom edge, exclusive.
    pub fn bottom(&self) -> i32 {
        self.y.saturating_add(self.height)
    }

    /// Whether the rectangle covers no pixels.
    pub fn is_empty(&self) -> bool {
        self.width <= 0 || self.height <= 0
    }

    /// Removes `margin` pixels from every side.
    pub fn shrink(&self, margin: i32) -> Self {
        Self::from_edges(
            self.x + margin,
            self.y + margin,
            self.right() - margin,
            self.bottom() - margin,
        )
    }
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
        assert_eq!((rect.right(), rect.bottom()), (0, 1676));
        assert!(!rect.is_empty());
    }

    #[test]
    fn inverted_and_extreme_edges_do_not_overflow() {
        assert!(Rect::from_edges(10, 0, 0, 10).is_empty());
        assert_eq!(Rect::from_edges(i32::MIN, 0, i32::MAX, 1).width, i32::MAX);
    }
}
