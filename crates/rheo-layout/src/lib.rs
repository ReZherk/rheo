//! Pure geometry: how to divide an area among windows, and which window lies
//! in a given direction. Knows nothing about windows themselves.

mod rect;

pub use rect::Rect;

/// Way of dividing an area.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Layout {
    /// One large window on the left, the rest stacked on the right.
    #[default]
    MasterStack,
    /// Each window takes half of what is left, alternating direction.
    Bsp,
    /// Side by side.
    Columns,
    /// On top of each other, without overlapping.
    Rows,
    /// As square as possible.
    Grid,
    /// Every window fills the area; only the front one is seen.
    Monocle,
    /// Windows stay where the user puts them.
    Floating,
}

impl Layout {
    /// Every layout, in the order in which they are offered.
    pub const ALL: [Self; 7] = [
        Self::MasterStack,
        Self::Bsp,
        Self::Columns,
        Self::Rows,
        Self::Grid,
        Self::Monocle,
        Self::Floating,
    ];

    /// Stable name used in the configuration and the CLI.
    pub fn name(self) -> &'static str {
        match self {
            Self::MasterStack => "master-stack",
            Self::Bsp => "bsp",
            Self::Columns => "columns",
            Self::Rows => "rows",
            Self::Grid => "grid",
            Self::Monocle => "monocle",
            Self::Floating => "floating",
        }
    }

    /// Finds a layout by its [`name`](Self::name).
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|layout| layout.name() == name)
    }

    /// Divides `area` among `count` windows.
    ///
    /// Returns one rectangle per window, all inside `area` and, except for
    /// [`Layout::Monocle`], without overlaps. [`Layout::Floating`] returns
    /// nothing, as does an area with no room for a pixel per window.
    /// `gap` separates windows from each other and from the edges; it is
    /// dropped when there is no room for it. `master_percent` is the share of
    /// the main window in [`Layout::MasterStack`].
    pub fn arrange(self, area: Rect, count: usize, gap: i32, master_percent: u8) -> Vec<Rect> {
        if count == 0 || self == Self::Floating {
            return Vec::new();
        }
        let gap = gap.max(0);
        self.divide(area.shrink(gap), count, gap, master_percent)
            .or_else(|| self.divide(area, count, 0, master_percent))
            .unwrap_or_default()
    }

    /// `None` when some window would be left without pixels.
    fn divide(self, area: Rect, count: usize, gap: i32, master_percent: u8) -> Option<Vec<Rect>> {
        let rects = match self {
            Self::Floating => Vec::new(),
            Self::Monocle => vec![area; count],
            Self::Columns => columns(area, count, gap),
            Self::Rows => rows(area, count, gap),
            Self::MasterStack if count == 1 => vec![area],
            Self::MasterStack => {
                let percent = i64::from(master_percent.clamp(1, 99));
                let master = (i64::from(area.width - gap) * percent / 100) as i32;
                let (left, right) = cut_width(area, master, gap);
                let mut rects = vec![left];
                rects.extend(rows(right, count - 1, gap));
                rects
            }
            Self::Bsp => {
                let mut rects = Vec::with_capacity(count);
                let mut rest = area;
                for _ in 1..count {
                    let (first, second) = if rest.width >= rest.height {
                        cut_width(rest, (rest.width - gap) / 2, gap)
                    } else {
                        cut_height(rest, (rest.height - gap) / 2, gap)
                    };
                    rects.push(first);
                    rest = second;
                }
                rects.push(rest);
                rects
            }
            Self::Grid => {
                let across = (1..=count).find(|n| n * n >= count).unwrap_or(count);
                let mut rects = Vec::with_capacity(count);
                // Some columns hold one window fewer, so that nothing is empty.
                for (index, column) in columns(area, across, gap).into_iter().enumerate() {
                    let windows = (count + index) / across;
                    rects.extend(rows(column, windows, gap));
                }
                rects
            }
        };
        rects.iter().all(|rect| !rect.is_empty()).then_some(rects)
    }
}

/// Splits `length` into `count` parts separated by `gap`, as `(offset, size)`.
/// Sizes differ by one pixel at most and add up exactly.
fn split(length: i32, count: usize, gap: i32) -> impl Iterator<Item = (i32, i32)> {
    let count = count as i64;
    let gap = i64::from(gap);
    let usable = i64::from(length) - gap * (count - 1);
    (0..count).map(move |index| {
        let start = usable * index / count;
        let end = usable * (index + 1) / count;
        ((start + gap * index) as i32, (end - start) as i32)
    })
}

fn columns(area: Rect, count: usize, gap: i32) -> Vec<Rect> {
    split(area.width, count, gap)
        .map(|(offset, width)| Rect {
            x: area.x + offset,
            width,
            ..area
        })
        .collect()
}

fn rows(area: Rect, count: usize, gap: i32) -> Vec<Rect> {
    split(area.height, count, gap)
        .map(|(offset, height)| Rect {
            y: area.y + offset,
            height,
            ..area
        })
        .collect()
}

fn cut_width(area: Rect, width: i32, gap: i32) -> (Rect, Rect) {
    let x = area.x + width + gap;
    (
        Rect { width, ..area },
        Rect {
            x,
            width: area.width - width - gap,
            ..area
        },
    )
}

fn cut_height(area: Rect, height: i32, gap: i32) -> (Rect, Rect) {
    let y = area.y + height + gap;
    (
        Rect { height, ..area },
        Rect {
            y,
            height: area.height - height - gap,
            ..area
        },
    )
}

/// Direction on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Towards smaller x.
    Left,
    /// Towards larger x.
    Right,
    /// Towards smaller y.
    Up,
    /// Towards larger y.
    Down,
}

/// Index of the closest rectangle in `direction` from `origin`.
///
/// Rectangles that share part of the edge being crossed win over those that
/// are only reachable diagonally; then the nearest wins, then the first.
pub fn neighbor(
    origin: Rect,
    candidates: impl IntoIterator<Item = Rect>,
    direction: Direction,
) -> Option<usize> {
    // Turned so that "forward" is always the direction of travel.
    let turn = |rect: Rect| match direction {
        Direction::Right => (rect.x, rect.right(), rect.y, rect.bottom()),
        Direction::Left => (-rect.right(), -rect.x, rect.y, rect.bottom()),
        Direction::Down => (rect.y, rect.bottom(), rect.x, rect.right()),
        Direction::Up => (-rect.bottom(), -rect.y, rect.x, rect.right()),
    };
    let (from_near, from_far, from_low, from_high) = turn(origin);
    candidates
        .into_iter()
        .enumerate()
        .filter_map(|(index, rect)| {
            let (near, far, low, high) = turn(rect);
            // It must advance on both edges: overlapping windows are not "next".
            if near <= from_near || far <= from_far {
                return None;
            }
            let forward = i64::from(near) - i64::from(from_far);
            let shared = i64::from(high.min(from_high)) - i64::from(low.max(from_low));
            let center = |a: i32, b: i32| i64::from(a) + i64::from(b);
            let sideways = (center(low, high) - center(from_low, from_high)).abs();
            Some((shared <= 0, forward.max(0), sideways, index))
        })
        .min()
        .map(|(.., index)| index)
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREAS: [Rect; 4] = [
        Rect {
            x: 0,
            y: 0,
            width: 2560,
            height: 1392,
        },
        Rect {
            x: -1920,
            y: 596,
            width: 1920,
            height: 1032,
        },
        Rect {
            x: 13,
            y: -777,
            width: 1081,
            height: 1919,
        },
        Rect {
            x: 0,
            y: 0,
            width: 97,
            height: 61,
        },
    ];

    fn overlap(a: Rect, b: Rect) -> bool {
        a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom()
    }

    fn every_case(mut check: impl FnMut(Layout, Rect, usize, i32, Vec<Rect>)) {
        for layout in Layout::ALL {
            for area in AREAS {
                for gap in [0, 1, 8, 40] {
                    for count in 0..=40 {
                        for percent in [10, 50, 73, 90] {
                            let rects = layout.arrange(area, count, gap, percent);
                            check(layout, area, count, gap, rects);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn windows_never_leave_the_area_or_overlap() {
        every_case(|layout, area, count, gap, rects| {
            let case = format!("{layout:?} {area:?} count={count} gap={gap}");
            for (index, rect) in rects.iter().enumerate() {
                assert!(!rect.is_empty(), "{case}: {rect:?}");
                assert!(
                    rect.x >= area.x && rect.right() <= area.right(),
                    "{case}: {rect:?}"
                );
                assert!(
                    rect.y >= area.y && rect.bottom() <= area.bottom(),
                    "{case}: {rect:?}"
                );
                if layout != Layout::Monocle {
                    let clash = rects[index + 1..]
                        .iter()
                        .find(|other| overlap(*rect, **other));
                    assert_eq!(clash, None, "{case}: {rect:?}");
                }
            }
        });
    }

    #[test]
    fn every_window_gets_a_place_on_a_real_monitor() {
        for layout in Layout::ALL {
            for count in 0..=12 {
                let expected = if layout == Layout::Floating { 0 } else { count };
                assert_eq!(
                    layout.arrange(AREAS[0], count, 8, 50).len(),
                    expected,
                    "{layout:?}"
                );
            }
        }
    }

    #[test]
    fn without_gaps_no_pixel_is_wasted() {
        every_case(|layout, area, count, gap, rects| {
            if gap == 0 && !rects.is_empty() && layout != Layout::Monocle {
                let used: i64 = rects
                    .iter()
                    .map(|r| i64::from(r.width) * i64::from(r.height))
                    .sum();
                let total = i64::from(area.width) * i64::from(area.height);
                assert_eq!(used, total, "{layout:?} {area:?} count={count}");
            }
        });
    }

    #[test]
    fn gaps_separate_windows_from_the_edges_and_each_other() {
        let rects = Layout::Columns.arrange(Rect::from_edges(0, 0, 110, 50), 2, 10, 50);
        assert_eq!(
            rects,
            [
                Rect::from_edges(10, 10, 50, 40),
                Rect::from_edges(60, 10, 100, 40)
            ]
        );
    }

    #[test]
    fn layouts_have_their_characteristic_shape() {
        let area = Rect::from_edges(0, 0, 1000, 600);
        let master = Layout::MasterStack.arrange(area, 3, 0, 60);
        assert_eq!(master[0], Rect::from_edges(0, 0, 600, 600));
        assert_eq!(master[2], Rect::from_edges(600, 300, 1000, 600));
        let bsp = Layout::Bsp.arrange(area, 3, 0, 50);
        assert_eq!(bsp[1], Rect::from_edges(500, 0, 1000, 300));
        let grid = Layout::Grid.arrange(area, 4, 0, 50);
        assert_eq!(grid[3], Rect::from_edges(500, 300, 1000, 600));
        assert_eq!(Layout::Monocle.arrange(area, 2, 0, 50), [area, area]);
    }

    #[test]
    fn names_are_unique_and_reversible() {
        for layout in Layout::ALL {
            assert_eq!(Layout::from_name(layout.name()), Some(layout));
        }
        assert_eq!(Layout::from_name("spiral"), None);
    }

    #[test]
    fn neighbors_follow_the_screen() {
        // 0 | 1
        //   | 2
        let rects = Layout::MasterStack.arrange(AREAS[0], 3, 8, 50);
        let next = |from: usize, direction| neighbor(rects[from], rects.clone(), direction);
        assert_eq!(next(0, Direction::Right), Some(1));
        assert_eq!(next(1, Direction::Down), Some(2));
        assert_eq!(next(2, Direction::Up), Some(1));
        assert_eq!(next(2, Direction::Left), Some(0));
        assert_eq!(next(0, Direction::Left), None);
        assert_eq!(next(0, Direction::Down), None);
    }

    #[test]
    fn neighbors_reach_other_monitors_even_diagonally() {
        let origin = AREAS[0];
        assert_eq!(neighbor(origin, [AREAS[1]], Direction::Left), Some(0));
        let corner = Rect::from_edges(-100, -100, -50, -50);
        assert_eq!(neighbor(origin, [corner], Direction::Left), Some(0));
        // A window sharing the edge beats a closer diagonal one.
        let beside = Rect::from_edges(-900, 0, -800, 100);
        assert_eq!(neighbor(origin, [corner, beside], Direction::Left), Some(1));
    }
}
