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

    /// Divides `area` among windows, one per slot.
    ///
    /// Returns one rectangle per slot, all inside `area` and, except for
    /// [`Layout::Monocle`], without overlaps. [`Layout::Floating`] returns
    /// nothing, as does an area with no room for a pixel per window.
    /// `gap` separates windows from each other and from the edges; it is
    /// dropped when there is no room for it. `master_percent` is the share of
    /// the main window in [`Layout::MasterStack`].
    ///
    /// Minimum sizes are honoured as long as they all fit along each division;
    /// otherwise the shortage is shared in proportion to them.
    pub fn arrange(self, area: Rect, slots: &[Slot], gap: i32, master_percent: u8) -> Vec<Rect> {
        if slots.is_empty() || self == Self::Floating {
            return Vec::new();
        }
        let gap = gap.max(0);
        self.divide(area.shrink(gap), slots, gap, master_percent)
            .or_else(|| self.divide(area, slots, 0, master_percent))
            .unwrap_or_default()
    }

    /// `None` when some window would be left without pixels.
    fn divide(self, area: Rect, slots: &[Slot], gap: i32, master_percent: u8) -> Option<Vec<Rect>> {
        let rects = match self {
            Self::Floating => Vec::new(),
            Self::Monocle => vec![area; slots.len()],
            Self::Columns => columns(area, &parts(slots, Axis::Horizontal), gap),
            Self::Rows => rows(area, &parts(slots, Axis::Vertical), gap),
            Self::MasterStack => match slots {
                [_] => vec![area],
                [main, stack @ ..] => {
                    let percent = u32::from(master_percent.clamp(1, 99));
                    let sides = [
                        Part {
                            weight: percent * main.weight_x,
                            min: main.min_width,
                        },
                        Part {
                            weight: (100 - percent) * DEFAULT_WEIGHT,
                            min: widest(stack, Axis::Horizontal),
                        },
                    ];
                    let sides = columns(area, &sides, gap);
                    let mut rects = vec![sides[0]];
                    rects.extend(rows(sides[1], &parts(stack, Axis::Vertical), gap));
                    rects
                }
                [] => Vec::new(),
            },
            Self::Bsp => {
                let mut rects = Vec::with_capacity(slots.len());
                let mut rest = area;
                for (index, slot) in slots.iter().enumerate().take(slots.len() - 1) {
                    let others = &slots[index + 1..];
                    let axis = if rest.width >= rest.height {
                        Axis::Horizontal
                    } else {
                        Axis::Vertical
                    };
                    let needed = room_for(others, axis, axis.other(), gap);
                    let halves = [
                        slot.part(axis),
                        Part {
                            weight: DEFAULT_WEIGHT,
                            min: needed,
                        },
                    ];
                    let halves = match axis {
                        Axis::Horizontal => columns(rest, &halves, gap),
                        Axis::Vertical => rows(rest, &halves, gap),
                    };
                    rects.push(halves[0]);
                    rest = halves[1];
                }
                rects.push(rest);
                rects
            }
            Self::Grid => {
                let count = slots.len();
                let across = (1..=count).find(|n| n * n >= count).unwrap_or(count);
                // Some columns hold one window fewer, so that nothing is empty.
                let mut rest = slots;
                let groups: Vec<&[Slot]> = (0..across)
                    .map(|index| {
                        let (group, others) = rest.split_at((count + index) / across);
                        rest = others;
                        group
                    })
                    .collect();
                let widths: Vec<Part> = groups
                    .iter()
                    .map(|group| Part {
                        weight: group[0].weight_x,
                        min: widest(group, Axis::Horizontal),
                    })
                    .collect();
                columns(area, &widths, gap)
                    .into_iter()
                    .zip(groups)
                    .flat_map(|(column, group)| rows(column, &parts(group, Axis::Vertical), gap))
                    .collect()
            }
        };
        rects.iter().all(|rect| !rect.is_empty()).then_some(rects)
    }

    /// Changes the weights so that the slot at `index` gets as close as
    /// possible to `size` pixels along `axis`. Returns whether it could change
    /// at all: in some layouts a window fills the area in that direction.
    pub fn resize(
        self,
        area: Rect,
        slots: &mut [Slot],
        index: usize,
        (axis, size): (Axis, i32),
        gap: i32,
        master_percent: u8,
    ) -> bool {
        let measure = |slots: &[Slot]| {
            let rects = self.arrange(area, slots, gap, master_percent);
            rects.get(index).map_or(0, |rect| axis.length(*rect))
        };
        // The division that limits a window belongs to itself or to an earlier
        // one: the main window, the top of its column, or a previous cut.
        for owner in (0..=index.min(slots.len().saturating_sub(1))).rev() {
            let original = *slots[owner].weight(axis);
            let mut at = |weight: u32| {
                *slots[owner].weight(axis) = weight;
                measure(slots)
            };
            let (smallest, largest) = (at(MIN_WEIGHT), at(MAX_WEIGHT));
            if smallest == largest {
                at(original);
                continue;
            }
            // Giving more to an earlier window takes it away from this one.
            let grows = largest > smallest;
            let (mut low, mut high) = (MIN_WEIGHT, MAX_WEIGHT);
            while low < high {
                let middle = (low + high) / 2;
                let reached = at(middle);
                if if grows {
                    reached >= size
                } else {
                    reached <= size
                } {
                    high = middle;
                } else {
                    low = middle + 1;
                }
            }
            at(low);
            return true;
        }
        false
    }
}

/// Weight of a slot that has not been resized.
pub const DEFAULT_WEIGHT: u32 = 1000;
const MIN_WEIGHT: u32 = 50;
const MAX_WEIGHT: u32 = 20_000;

/// What a window asks of the layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    /// Share of the width, relative to its neighbours.
    pub weight_x: u32,
    /// Share of the height, relative to its neighbours.
    pub weight_y: u32,
    /// Smallest useful width, in pixels.
    pub min_width: i32,
    /// Smallest useful height, in pixels.
    pub min_height: i32,
}

impl Default for Slot {
    fn default() -> Self {
        Self {
            weight_x: DEFAULT_WEIGHT,
            weight_y: DEFAULT_WEIGHT,
            min_width: 0,
            min_height: 0,
        }
    }
}

impl Slot {
    fn part(&self, axis: Axis) -> Part {
        match axis {
            Axis::Horizontal => Part {
                weight: self.weight_x,
                min: self.min_width,
            },
            Axis::Vertical => Part {
                weight: self.weight_y,
                min: self.min_height,
            },
        }
    }

    fn weight(&mut self, axis: Axis) -> &mut u32 {
        match axis {
            Axis::Horizontal => &mut self.weight_x,
            Axis::Vertical => &mut self.weight_y,
        }
    }
}

/// Dimension of a rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    /// Width.
    Horizontal,
    /// Height.
    Vertical,
}

impl Axis {
    /// Size of `rect` along this axis.
    pub fn length(self, rect: Rect) -> i32 {
        match self {
            Self::Horizontal => rect.width,
            Self::Vertical => rect.height,
        }
    }

    fn other(self) -> Self {
        match self {
            Self::Horizontal => Self::Vertical,
            Self::Vertical => Self::Horizontal,
        }
    }
}

/// One piece of a division.
#[derive(Clone, Copy)]
struct Part {
    weight: u32,
    min: i32,
}

fn parts(slots: &[Slot], axis: Axis) -> Vec<Part> {
    slots.iter().map(|slot| slot.part(axis)).collect()
}

fn widest(slots: &[Slot], axis: Axis) -> i32 {
    slots
        .iter()
        .map(|slot| slot.part(axis).min)
        .max()
        .unwrap_or(0)
}

/// Space that a binary partition of `slots` needs along `axis`, if its first
/// cut follows `cut` and the rest alternate.
fn room_for(slots: &[Slot], axis: Axis, cut: Axis, gap: i32) -> i32 {
    match slots {
        [] => 0,
        [slot] => slot.part(axis).min,
        [slot, rest @ ..] => {
            let first = slot.part(axis).min;
            let rest = room_for(rest, axis, cut.other(), gap);
            if cut == axis {
                first + gap + rest
            } else {
                first.max(rest)
            }
        }
    }
}

/// Splits `length` into parts separated by `gap`, as `(offset, size)`. Sizes
/// follow the weights, respect the minimums when possible and add up exactly.
fn split(length: i32, parts: &[Part], gap: i32) -> Vec<(i32, i32)> {
    let usable = i64::from(length) - i64::from(gap) * (parts.len() as i64 - 1);
    let mut wanted: Vec<(i64, i64)> = parts
        .iter()
        .map(|part| (i64::from(part.weight), i64::from(part.min.max(0))))
        .collect();
    if wanted.iter().map(|(_, min)| min).sum::<i64>() > usable {
        // They do not fit. Nobody gets their minimum, but in fair proportion.
        wanted = wanted.into_iter().map(|(_, min)| (min.max(1), 0)).collect();
    }
    // Parts whose share would be too small get their minimum, which leaves
    // less for the others; repeat until every share is enough.
    let mut pinned = vec![false; wanted.len()];
    let (free, weights) = loop {
        let of = |pin: bool| wanted.iter().zip(&pinned).filter(move |(_, p)| **p == pin);
        let free = usable - of(true).map(|((_, min), _)| min).sum::<i64>();
        let weights: i64 = of(false).map(|((weight, _), _)| weight).sum();
        let short: Vec<usize> = (0..wanted.len())
            .filter(|&i| !pinned[i] && free * wanted[i].0 < wanted[i].1 * weights)
            .collect();
        if short.is_empty() {
            break (free, weights);
        }
        short.into_iter().for_each(|i| pinned[i] = true);
    };
    let (mut offset, mut before) = (0, 0);
    wanted
        .iter()
        .zip(pinned)
        .map(|((weight, min), pinned)| {
            let size = if pinned {
                *min
            } else {
                // Rounding the running total, not each size, loses no pixel.
                let start = free * before / weights;
                before += weight;
                free * before / weights - start
            };
            let part = (offset as i32, size as i32);
            offset += size + i64::from(gap);
            part
        })
        .collect()
}

fn columns(area: Rect, parts: &[Part], gap: i32) -> Vec<Rect> {
    split(area.width, parts, gap)
        .into_iter()
        .map(|(offset, width)| Rect {
            x: area.x + offset,
            width,
            ..area
        })
        .collect()
}

fn rows(area: Rect, parts: &[Part], gap: i32) -> Vec<Rect> {
    split(area.height, parts, gap)
        .into_iter()
        .map(|(offset, height)| Rect {
            y: area.y + offset,
            height,
            ..area
        })
        .collect()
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

    fn equal(count: usize) -> Vec<Slot> {
        vec![Slot::default(); count]
    }

    /// Slots with all sorts of weights and minimums, some impossible.
    fn uneven(count: usize) -> Vec<Slot> {
        (0..count as u32)
            .map(|i| Slot {
                weight_x: MIN_WEIGHT + i * 7919 % 5000,
                weight_y: MIN_WEIGHT + i * 104_729 % 5000,
                min_width: (i * 613 % 700) as i32,
                min_height: (i * 271 % 400) as i32,
            })
            .collect()
    }

    fn overlap(a: Rect, b: Rect) -> bool {
        a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom()
    }

    fn every_case(mut check: impl FnMut(Layout, Rect, usize, i32, Vec<Rect>)) {
        for layout in Layout::ALL {
            for area in AREAS {
                for gap in [0, 1, 8, 40] {
                    for count in 0..=40 {
                        for percent in [10, 50, 73, 90] {
                            let rects = layout.arrange(area, &uneven(count), gap, percent);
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
                    layout.arrange(AREAS[0], &equal(count), 8, 50).len(),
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
        let rects = Layout::Columns.arrange(Rect::from_edges(0, 0, 110, 50), &equal(2), 10, 50);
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
        let master = Layout::MasterStack.arrange(area, &equal(3), 0, 60);
        assert_eq!(master[0], Rect::from_edges(0, 0, 600, 600));
        assert_eq!(master[2], Rect::from_edges(600, 300, 1000, 600));
        let bsp = Layout::Bsp.arrange(area, &equal(3), 0, 50);
        assert_eq!(bsp[1], Rect::from_edges(500, 0, 1000, 300));
        let grid = Layout::Grid.arrange(area, &equal(4), 0, 50);
        assert_eq!(grid[3], Rect::from_edges(500, 300, 1000, 600));
        assert_eq!(
            Layout::Monocle.arrange(area, &equal(2), 0, 50),
            [area, area]
        );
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
        let rects = Layout::MasterStack.arrange(AREAS[0], &equal(3), 8, 50);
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

    #[test]
    fn minimum_sizes_are_respected_when_they_fit() {
        let area = AREAS[0];
        let mut slots = equal(4);
        slots[2] = Slot {
            min_width: 1100,
            min_height: 700,
            ..Slot::default()
        };
        for layout in Layout::ALL {
            if let Some(rect) = layout.arrange(area, &slots, 8, 50).get(2) {
                assert!(
                    rect.width >= 1100 || layout == Layout::Rows,
                    "{layout:?} {rect:?}"
                );
                assert!(rect.height >= 690, "{layout:?} {rect:?}");
            }
        }
    }

    #[test]
    fn one_large_minimum_only_takes_what_it_needs() {
        let mut slots = equal(3);
        slots[0].min_width = 500;
        let rects = Layout::Columns.arrange(Rect::from_edges(0, 0, 900, 100), &slots, 0, 50);
        assert_eq!(
            rects.iter().map(|r| r.width).collect::<Vec<_>>(),
            [500, 200, 200]
        );
    }

    #[test]
    fn impossible_minimums_share_the_shortage() {
        let mut slots = equal(2);
        slots[0].min_width = 900;
        slots[1].min_width = 300;
        let rects = Layout::Columns.arrange(Rect::from_edges(0, 0, 800, 100), &slots, 0, 50);
        assert_eq!(
            rects.iter().map(|r| r.width).collect::<Vec<_>>(),
            [600, 200]
        );
    }

    #[test]
    fn windows_can_be_resized_wherever_they_have_a_neighbour() {
        let area = AREAS[0];
        for layout in Layout::ALL {
            for index in 0..4 {
                for (axis, size) in [(Axis::Horizontal, 900), (Axis::Vertical, 500)] {
                    let mut slots = equal(4);
                    let before = layout.arrange(area, &slots, 8, 50);
                    let changed = layout.resize(area, &mut slots, index, (axis, size), 8, 50);
                    let after = layout.arrange(area, &slots, 8, 50);
                    let case = format!("{layout:?} {index} {axis:?}");
                    if changed {
                        assert!(
                            (axis.length(after[index]) - size).abs() <= 2,
                            "{case} {after:?}"
                        );
                    } else {
                        assert_eq!(before, after, "{case}");
                    }
                }
            }
        }
        let resizes = |layout: Layout, index, axis| {
            layout.resize(area, &mut equal(3), index, (axis, 600), 0, 50)
        };
        assert!(resizes(Layout::MasterStack, 2, Axis::Horizontal));
        assert!(resizes(Layout::MasterStack, 2, Axis::Vertical));
        assert!(!resizes(Layout::MasterStack, 0, Axis::Vertical));
        assert!(!resizes(Layout::Columns, 1, Axis::Vertical));
        assert!(!resizes(Layout::Monocle, 1, Axis::Horizontal));
    }
}
