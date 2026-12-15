//! Pure geometry: how to divide an area among windows, and which window lies
//! in a given direction. Knows nothing about windows themselves.

mod rect;

pub use rect::Rect;

/// Way of dividing an area.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Layout {
    /// One or a few large windows on the left, the rest stacked on the right.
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
    /// Returns one rectangle per slot, all inside `area`. Two of them are either
    /// apart or identical, never partly on top of each other.
    /// [`Layout::Floating`] returns nothing, as does an area with no room for
    /// a pixel per window. `gap` separates windows from each other and from the
    /// edges; it is dropped when there is no room for it. `main` only matters
    /// in [`Layout::MasterStack`].
    ///
    /// Applications refuse to be smaller than their minimum and would cover
    /// their neighbours. So, when a line of windows does not fit, it wraps into
    /// several; if that is not enough, the last windows share one place. Only
    /// when not even one window fits is the shortage shared instead.
    pub fn arrange(self, area: Rect, slots: &[Slot], gap: i32, main: Main) -> Vec<Rect> {
        if slots.is_empty() || self == Self::Floating {
            return Vec::new();
        }
        let gap = gap.max(0);
        let inner = area.shrink(gap);
        for places in (1..=slots.len()).rev() {
            let (alone, together) = slots.split_at(places - 1);
            let mut kept = alone.to_vec();
            kept.push(together.iter().skip(1).fold(together[0], Slot::shared));
            // Saves trying every way of laying what cannot fit in any.
            let needed: i64 = kept.iter().map(Slot::smallest_surface).sum();
            if self != Self::Monocle && needed > surface(inner) {
                continue;
            }
            for (count, lines) in self.options(places, main.count) {
                let main = Main { count, ..main };
                if let Some(mut rects) = self.divide(inner, &kept, gap, main, lines)
                    && rects.iter().zip(&kept).all(|(rect, slot)| slot.fits(*rect))
                {
                    rects.resize(slots.len(), rects[places - 1]);
                    return rects;
                }
            }
        }
        let best = self.options(slots.len(), main.count).next();
        let (count, lines) = best.unwrap_or((1, 1));
        let main = Main { count, ..main };
        self.divide(inner, slots, gap, main, lines)
            .or_else(|| self.divide(area, slots, 0, main, lines))
            .unwrap_or_default()
    }

    /// Ways in which `count` windows can be laid, best first: how many on the
    /// main side, if there is one, and how many lines for the others.
    fn options(self, count: usize, wanted: usize) -> impl Iterator<Item = (usize, usize)> {
        let mains = match self {
            Self::MasterStack => wanted.clamp(1, count.saturating_sub(1).max(1)),
            _ => 1,
        };
        (1..=mains).rev().flat_map(move |main| {
            let (first, most) = match self {
                Self::Floating | Self::Monocle | Self::Bsp => (1, 1),
                Self::Columns | Self::Rows => (1, count),
                Self::MasterStack => (1, count.saturating_sub(main).max(1)),
                Self::Grid => {
                    let square = (1..=count).find(|n| n * n >= count).unwrap_or(count);
                    (square, count)
                }
            };
            let others = (1..=most).filter(move |lines| *lines != first);
            std::iter::once(first)
                .chain(others)
                .map(move |lines| (main, lines))
        })
    }

    /// `None` when some window would be left without pixels.
    fn divide(
        self,
        area: Rect,
        slots: &[Slot],
        gap: i32,
        main: Main,
        lines: usize,
    ) -> Option<Vec<Rect>> {
        let rects = match self {
            Self::Floating => Vec::new(),
            Self::Monocle => vec![area; slots.len()],
            Self::Columns => wrap(area, slots, gap, Axis::Horizontal, lines),
            Self::Rows | Self::Grid => wrap(area, slots, gap, Axis::Vertical, lines),
            Self::MasterStack => match slots {
                [_] => vec![area],
                [first, ..] => {
                    let (mains, stack) = slots.split_at(main.count);
                    let percent = u32::from(main.percent.clamp(1, 99));
                    let widths = groups(stack, lines).into_iter();
                    let widths = widths.map(|group| widest(group, Axis::Horizontal));
                    let sides = [
                        Part {
                            weight: percent * first.weight_x,
                            min: widest(mains, Axis::Horizontal),
                        },
                        Part {
                            weight: (100 - percent) * DEFAULT_WEIGHT,
                            min: widths.sum::<i32>() + gap * (lines as i32 - 1),
                        },
                    ];
                    let sides = columns(area, &sides, gap);
                    let mut rects = rows(sides[0], &parts(mains, Axis::Vertical), gap);
                    rects.extend(wrap(sides[1], stack, gap, Axis::Vertical, lines));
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
        main: Main,
    ) -> bool {
        let measure = |slots: &[Slot]| {
            let rects = self.arrange(area, slots, gap, main);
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

/// Main side of [`Layout::MasterStack`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Main {
    /// Windows in it: the first ones. At least one, and never all of them.
    pub count: usize,
    /// Its share of the width.
    pub percent: u8,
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
    /// What two windows need to share one place.
    fn shared(self, other: &Self) -> Self {
        Self {
            min_width: self.min_width.max(other.min_width),
            min_height: self.min_height.max(other.min_height),
            ..self
        }
    }

    fn smallest_surface(&self) -> i64 {
        i64::from(self.min_width.max(1)) * i64::from(self.min_height.max(1))
    }

    fn fits(&self, rect: Rect) -> bool {
        rect.width >= self.min_width && rect.height >= self.min_height
    }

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

fn surface(rect: Rect) -> i64 {
    i64::from(rect.width.max(0)) * i64::from(rect.height.max(0))
}

/// Consecutive slots in `lines` groups. The first ones may hold one fewer, so
/// that nothing is empty.
fn groups(slots: &[Slot], lines: usize) -> Vec<&[Slot]> {
    let (count, mut rest) = (slots.len(), slots);
    (0..lines)
        .map(|index| {
            let (group, others) = rest.split_at((count + index) / lines);
            rest = others;
            group
        })
        .collect()
}

/// Lays windows in parallel lines that run along `axis`.
fn wrap(area: Rect, slots: &[Slot], gap: i32, axis: Axis, lines: usize) -> Vec<Rect> {
    let groups = groups(slots, lines);
    let across: Vec<Part> = groups
        .iter()
        .map(|group| Part {
            min: widest(group, axis.other()),
            ..group[0].part(axis.other())
        })
        .collect();
    let divide = |area, parts: &[Part], axis| match axis {
        Axis::Horizontal => columns(area, parts, gap),
        Axis::Vertical => rows(area, parts, gap),
    };
    divide(area, &across, axis.other())
        .into_iter()
        .zip(groups)
        .flat_map(|(line, group)| divide(line, &parts(group, axis), axis))
        .collect()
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

    fn main(count: usize, percent: u8) -> Main {
        Main { count, percent }
    }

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
                    for count in (0..=12).chain([25, 40]) {
                        for percent in [10, 50, 73, 90] {
                            let rects = layout.arrange(
                                area,
                                &uneven(count),
                                gap,
                                main(usize::from(percent) % 4, percent),
                            );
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
                {
                    let clash = rects[index + 1..]
                        .iter()
                        .find(|other| *other != rect && overlap(*rect, **other));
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
                    layout
                        .arrange(AREAS[0], &equal(count), 8, main(1, 50))
                        .len(),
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
                let mut places = rects.clone();
                places.dedup();
                let used: i64 = places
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
        let rects =
            Layout::Columns.arrange(Rect::from_edges(0, 0, 110, 50), &equal(2), 10, main(1, 50));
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
        let master = Layout::MasterStack.arrange(area, &equal(3), 0, main(1, 60));
        assert_eq!(master[0], Rect::from_edges(0, 0, 600, 600));
        assert_eq!(master[2], Rect::from_edges(600, 300, 1000, 600));
        let two = Layout::MasterStack.arrange(area, &equal(4), 0, main(2, 60));
        assert_eq!(two[1], Rect::from_edges(0, 300, 600, 600));
        assert_eq!(two[3], Rect::from_edges(600, 300, 1000, 600));
        let all = Layout::MasterStack.arrange(area, &equal(2), 0, main(2, 60));
        assert_eq!(
            all,
            Layout::MasterStack.arrange(area, &equal(2), 0, main(1, 60))
        );
        let bsp = Layout::Bsp.arrange(area, &equal(3), 0, main(1, 50));
        assert_eq!(bsp[1], Rect::from_edges(500, 0, 1000, 300));
        let grid = Layout::Grid.arrange(area, &equal(4), 0, main(1, 50));
        assert_eq!(grid[3], Rect::from_edges(500, 300, 1000, 600));
        assert_eq!(
            Layout::Monocle.arrange(area, &equal(2), 0, main(1, 50)),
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
        let rects = Layout::MasterStack.arrange(AREAS[0], &equal(3), 8, main(1, 50));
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
            if let Some(rect) = layout.arrange(area, &slots, 8, main(1, 50)).get(2) {
                assert!(
                    rect.width >= 1100 || layout == Layout::Rows,
                    "{layout:?} {rect:?}"
                );
                assert!(rect.height >= 690, "{layout:?} {rect:?}");
            }
        }
    }

    /// Edge, ChatGPT, two Explorers and Orca, measured on a real desktop.
    #[test]
    fn a_stack_that_does_not_fit_wraps() {
        let slots: Vec<Slot> = [(500, 82), (480, 600), (147, 236), (147, 236), (602, 401)]
            .into_iter()
            .map(|(min_width, min_height)| Slot {
                min_width,
                min_height,
                ..Slot::default()
            })
            .collect();
        for layout in Layout::ALL {
            let rects = layout.arrange(AREAS[0], &slots, 8, main(1, 50));
            for (rect, slot) in rects.iter().zip(&slots) {
                assert!(slot.fits(*rect), "{layout:?} {rect:?} {slot:?}");
            }
            let mut places = rects.clone();
            places.dedup();
            if !matches!(layout, Layout::Floating | Layout::Monocle) {
                assert_eq!(places.len(), 5, "{layout:?}: there is room for all");
            }
        }
        let master = Layout::MasterStack.arrange(AREAS[0], &slots, 8, main(1, 50));
        assert_eq!(master[0].width, 1268, "the main window keeps its share");
        assert_eq!((master[1].x, master[2].x), (1284, 1284));
        assert!(master[3].x > master[1].right() && master[3].x == master[4].x);
    }

    #[test]
    fn windows_without_room_share_the_last_place() {
        let slots = [Slot {
            min_width: 400,
            min_height: 400,
            ..Slot::default()
        }; 5];
        let area = Rect::from_edges(0, 0, 1000, 600);
        for layout in [
            Layout::MasterStack,
            Layout::Columns,
            Layout::Rows,
            Layout::Grid,
        ] {
            let rects = layout.arrange(area, &slots, 0, main(1, 50));
            assert_eq!(rects[0], Rect::from_edges(0, 0, 500, 600), "{layout:?}");
            let shared = Rect::from_edges(500, 0, 1000, 600);
            assert_eq!(rects[1..], [shared; 4], "{layout:?}");
        }
    }

    #[test]
    fn one_large_minimum_only_takes_what_it_needs() {
        let mut slots = equal(3);
        slots[0].min_width = 500;
        let rects =
            Layout::Columns.arrange(Rect::from_edges(0, 0, 900, 100), &slots, 0, main(1, 50));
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
        let rects =
            Layout::Columns.arrange(Rect::from_edges(0, 0, 800, 100), &slots, 0, main(1, 50));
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
                    let before = layout.arrange(area, &slots, 8, main(1, 50));
                    let changed =
                        layout.resize(area, &mut slots, index, (axis, size), 8, main(1, 50));
                    let after = layout.arrange(area, &slots, 8, main(1, 50));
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
            layout.resize(area, &mut equal(3), index, (axis, 600), 0, main(1, 50))
        };
        assert!(resizes(Layout::MasterStack, 2, Axis::Horizontal));
        assert!(resizes(Layout::MasterStack, 2, Axis::Vertical));
        assert!(!resizes(Layout::MasterStack, 0, Axis::Vertical));
        assert!(!resizes(Layout::Columns, 1, Axis::Vertical));
        assert!(!resizes(Layout::Monocle, 1, Axis::Horizontal));
    }
}
