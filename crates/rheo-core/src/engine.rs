use std::collections::BTreeMap;

use rheo_layout::{Axis, DEFAULT_WEIGHT, Direction, Layout, Rect, Slot, neighbor};

use crate::tiling::Tile;
use crate::{
    Disposition, FloatReason, IgnoreReason, Monitor, MonitorId, Placement, Rules, Tiling, WindowId,
    WindowSnapshot,
};

/// Read access to the desktop. Implemented by `rheo-windows` and by test fakes.
pub trait Platform {
    /// Every visible top-level window, in any order.
    fn windows(&self) -> Vec<WindowSnapshot>;
    /// Current state of one window, or `None` if it is gone, hidden or a child.
    fn inspect(&self, id: WindowId) -> Option<WindowSnapshot>;
    /// Connected monitors.
    fn monitors(&self) -> Vec<Monitor>;
    /// Window that currently has the foreground.
    fn foreground(&self) -> Option<WindowId>;
    /// Smallest visible width and height the window accepts; zero if unknown.
    fn min_size(&self, id: WindowId) -> (i32, i32);
}

/// A hint that something changed on the desktop.
///
/// Events carry no state: by the time one is handled its data could be stale,
/// so the engine always asks the [`Platform`] for the current truth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatformEvent {
    /// A window was created, shown, hidden, moved, minimized or destroyed.
    WindowChanged(WindowId),
    /// The user finished moving or resizing a window with the mouse.
    WindowDragged(WindowId),
    /// The foreground window changed.
    ForegroundChanged,
    /// Displays, work areas or scaling changed, or the system resumed.
    DesktopChanged,
}

/// Whether Rheo is allowed to act on the desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Coexists with Explorer.
    Compatible,
    /// Observes, but never acts.
    Paused,
}

impl Mode {
    /// Stable machine-readable name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Compatible => "compatible",
            Self::Paused => "paused",
        }
    }
}

/// Single owner of Rheo's view of the desktop.
///
/// It never moves a window: [`Engine::plan`] says what should move and the
/// caller does it, after writing down how to undo it.
#[derive(Debug)]
pub struct Engine<P> {
    platform: P,
    rules: Rules,
    tiling: Tiling,
    mode: Mode,
    windows: BTreeMap<WindowId, (WindowSnapshot, Disposition)>,
    monitors: Vec<Monitor>,
    focused: Option<WindowId>,
    tiles: Vec<Tile>,
    /// Frames already requested. A window is only moved again if its place
    /// changes or something happens to it, so a user who maximizes a tiled
    /// window is not contradicted at once.
    placed: BTreeMap<WindowId, Rect>,
}

impl<P: Platform> Engine<P> {
    /// Creates the engine and takes a first full picture of the desktop.
    pub fn new(platform: P, rules: Rules, tiling: Tiling, mode: Mode) -> Self {
        let mut engine = Self {
            platform,
            rules,
            tiling,
            mode,
            windows: BTreeMap::new(),
            monitors: Vec::new(),
            focused: None,
            tiles: Vec::new(),
            placed: BTreeMap::new(),
        };
        engine.resync();
        engine
    }

    /// Updates the state in response to a platform hint.
    pub fn handle(&mut self, event: PlatformEvent) {
        match event {
            PlatformEvent::WindowChanged(id) => {
                self.refresh(id);
                self.placed.remove(&id);
                // The user may have dragged it to another monitor.
                if let Some((window, _)) = self.windows.get(&id)
                    && let Some(tile) = self.tiles.iter_mut().find(|tile| tile.id == id)
                {
                    tile.monitor = window.monitor;
                }
            }
            PlatformEvent::WindowDragged(id) => self.drop_window(id),
            PlatformEvent::ForegroundChanged => self.refresh_focus(),
            PlatformEvent::DesktopChanged => {
                self.placed.clear();
                // Minimums depend on the scale of the monitor.
                self.tiles.iter_mut().for_each(|tile| tile.measured = false);
                self.resync();
            }
        }
    }

    /// Rebuilds the picture from the platform. The order of the tiles and the
    /// windows floated by the user are kept.
    pub fn resync(&mut self) {
        self.windows.clear();
        self.monitors = self.platform.monitors();
        for window in self.platform.windows() {
            self.track(window);
        }
        for tile in &mut self.tiles {
            if let Some((window, _)) = self.windows.get(&tile.id)
                && !self
                    .monitors
                    .iter()
                    .any(|monitor| monitor.id == tile.monitor)
            {
                tile.monitor = window.monitor;
            }
        }
        self.tiles
            .retain(|tile| self.windows.contains_key(&tile.id));
        self.refresh_focus();
    }

    /// Replaces the user rules and reclassifies every window.
    pub fn set_rules(&mut self, rules: Rules) {
        self.rules = rules;
        self.resync();
    }

    /// Changes how windows are arranged.
    pub fn set_tiling(&mut self, tiling: Tiling) {
        self.tiling = tiling;
    }

    /// How windows are arranged.
    pub fn tiling(&self) -> &Tiling {
        &self.tiling
    }

    /// Starts or stops arranging windows.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.tiling.enabled = enabled;
    }

    /// Changes the layout of the monitor in use, or of all of them.
    pub fn set_layout(&mut self, layout: Layout, everywhere: bool) {
        if everywhere {
            self.tiling.layout = layout;
            self.tiling.layouts.clear();
        } else if let Some(monitor) = self.current_monitor() {
            let name = monitor.name.clone();
            self.tiling.layouts.insert(name, layout);
        }
    }

    /// Layout in use on `monitor`.
    pub fn layout_of(&self, monitor: &Monitor) -> Layout {
        self.tiling
            .layouts
            .get(&monitor.name)
            .copied()
            .unwrap_or(self.tiling.layout)
    }

    /// Monitor of the focused window, or else the primary one.
    pub fn current_monitor(&self) -> Option<&Monitor> {
        let focused = self.focused.and_then(|id| self.windows.get(&id));
        focused
            .and_then(|(window, _)| self.monitors.iter().find(|m| m.id == window.monitor))
            .or_else(|| self.monitors.iter().find(|monitor| monitor.primary))
    }

    /// Changes the operating mode.
    pub fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
    }

    /// Current operating mode.
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Whether windows are being arranged right now.
    pub fn is_tiling(&self) -> bool {
        self.mode == Mode::Compatible && self.tiling.enabled
    }

    /// Visible windows and what Rheo decided about each one.
    pub fn windows(&self) -> impl Iterator<Item = (&WindowSnapshot, Disposition)> {
        self.windows.values().map(|(window, disposition)| {
            let tile = self.tiles.iter().find(|tile| tile.id == window.id);
            let disposition = match tile {
                Some(tile) if *disposition == Disposition::Tile && tile.denied => {
                    Disposition::Ignore(IgnoreReason::AccessDenied)
                }
                Some(tile) if *disposition == Disposition::Tile && tile.floating => {
                    Disposition::Float(FloatReason::User)
                }
                _ => *disposition,
            };
            (window, disposition)
        })
    }

    /// Connected monitors.
    pub fn monitors(&self) -> &[Monitor] {
        &self.monitors
    }

    /// Window with the foreground, managed or not.
    pub fn focused(&self) -> Option<WindowId> {
        self.focused
    }

    /// Windows that must move now. Each one is reported once: the caller must
    /// move it or call [`Engine::reject`].
    pub fn plan(&mut self) -> Vec<Placement> {
        if !self.is_tiling() {
            return Vec::new();
        }
        // Going full screen raises no event, and moving such a window would
        // ruin a game or a video. Checking first is cheap.
        for id in self.tiles.iter().map(|tile| tile.id).collect::<Vec<_>>() {
            self.refresh(id);
        }
        for monitor in self
            .monitors
            .iter()
            .map(|monitor| monitor.id)
            .collect::<Vec<_>>()
        {
            for tile in self.members(monitor).iter().filter(|tile| !tile.measured) {
                let (width, height) = self.platform.min_size(tile.id);
                if let Some(tile) = self.tiles.iter_mut().find(|other| other.id == tile.id) {
                    tile.slot.min_width = width;
                    tile.slot.min_height = height;
                    tile.measured = true;
                }
            }
        }
        let arrangement = self.arrangement();
        // Windows that leave the layout, e.g. minimized, must be placed again
        // when they return.
        self.placed
            .retain(|id, _| arrangement.iter().any(|(tile, _)| tile.id == *id));
        let mut plan = Vec::new();
        for (tile, frame) in arrangement {
            // A window that looks in place may have an earlier move on its way,
            // so only what was last requested counts, not where it is.
            if self.placed.insert(tile.id, frame) != Some(frame) {
                plan.push(Placement { id: tile.id, frame });
            }
        }
        plan
    }

    /// Windows refused to move this one: leave it out from now on.
    pub fn reject(&mut self, id: WindowId) {
        self.placed.remove(&id);
        if let Some(tile) = self.tiles.iter_mut().find(|tile| tile.id == id) {
            tile.denied = true;
        }
    }

    /// The caller returned every window to its original place.
    pub fn forget_placements(&mut self) {
        self.placed.clear();
    }

    /// The focused window as it is now, if Rheo may act on it.
    pub fn managed_focus(&mut self) -> Option<&WindowSnapshot> {
        self.refresh_focus();
        let (window, disposition) = self.windows.get(&self.focused?)?;
        (!matches!(disposition, Disposition::Ignore(_))).then_some(window)
    }

    /// Puts a window back in its tile, wherever the user took it. Returns
    /// whether it has one.
    pub fn retile(&mut self, id: WindowId) -> bool {
        self.placed.remove(&id);
        self.is_tiling() && self.arrangement().iter().any(|(tile, _)| tile.id == id)
    }

    /// Windows that could be tiled but that the user wants loose, one by one or
    /// with the floating layout.
    pub fn loose(&self) -> Vec<WindowId> {
        let free: Vec<MonitorId> = self.floating_monitors().collect();
        let loose = self
            .tiles
            .iter()
            .filter(|tile| tile.floating || free.contains(&tile.monitor));
        loose.map(|tile| tile.id).collect()
    }

    /// Makes the focused window larger or smaller along `axis`. Returns whether
    /// anything changed.
    pub fn resize_focused(&mut self, axis: Axis, grow: bool) -> bool {
        let Some((tile, frame)) = self
            .arrangement()
            .into_iter()
            .find(|(tile, _)| Some(tile.id) == self.focused)
        else {
            return false;
        };
        let Some(monitor) = self
            .monitors
            .iter()
            .find(|monitor| monitor.id == tile.monitor)
        else {
            return false;
        };
        let step = axis.length(monitor.work_area) / 20;
        let size = axis.length(frame) + if grow { step } else { -step };
        self.resize(tile.id, axis, size);
        self.arrangement()
            .iter()
            .any(|(other, new)| other.id == tile.id && *new != frame)
    }

    /// Gives every window of the monitor in use its default share.
    pub fn reset_sizes(&mut self) {
        let Some(monitor) = self.current_monitor().map(|monitor| monitor.id) else {
            return;
        };
        for tile in self.tiles.iter_mut().filter(|tile| tile.monitor == monitor) {
            tile.slot.weight_x = DEFAULT_WEIGHT;
            tile.slot.weight_y = DEFAULT_WEIGHT;
        }
    }

    /// Takes the focused window out of the layout, or puts it back. Returns
    /// the window and whether it floats now; `None` if it cannot be tiled.
    pub fn toggle_floating(&mut self) -> Option<(WindowId, bool)> {
        let id = self.focused?;
        let (_, disposition) = self.windows.get(&id)?;
        if *disposition != Disposition::Tile {
            return None;
        }
        let tile = self
            .tiles
            .iter_mut()
            .find(|tile| tile.id == id && !tile.denied)?;
        tile.floating = !tile.floating;
        self.placed.remove(&id);
        Some((id, tile.floating))
    }

    /// Window that should receive the focus when moving in `direction`.
    pub fn focus_target(&self, direction: Direction) -> Option<WindowId> {
        let stops: Vec<(WindowId, Rect)> = if self.is_tiling() {
            let free: Vec<MonitorId> = self.floating_monitors().collect();
            let loose = free.into_iter().flat_map(|monitor| self.members(monitor));
            let loose =
                loose.filter_map(|tile| Some((tile.id, self.windows.get(&tile.id)?.0.frame)));
            let arranged = self
                .arrangement()
                .into_iter()
                .map(|(tile, frame)| (tile.id, frame));
            arranged.chain(loose).collect()
        } else {
            self.windows()
                .filter(|(window, disposition)| {
                    !matches!(disposition, Disposition::Ignore(_)) && !window.minimized
                })
                .map(|(window, _)| (window.id, window.frame))
                .collect()
        };
        let Some(origin) = self.focused.and_then(|id| self.frame_of(id, &stops)) else {
            return stops.first().map(|(id, _)| *id);
        };
        if let Some(index) = self.beside_in_stack(direction) {
            return Some(self.tiles[index].id);
        }
        let next = neighbor(origin, stops.iter().map(|(_, frame)| *frame), direction);
        if let Some(index) = next {
            return Some(stops[index].0);
        }
        // From the desktop, or a window that Rheo ignores, there may be nothing
        // beside, only on top. Any arrow leads back to the windows.
        let outside = !stops.iter().any(|(id, _)| Some(*id) == self.focused);
        let here = self.current_monitor().map(|monitor| monitor.id);
        let near = stops
            .iter()
            .find(|(id, _)| self.windows.get(id).map(|(window, _)| window.monitor) == here);
        near.or(stops.first())
            .filter(|_| outside)
            .map(|(id, _)| *id)
    }

    /// Swaps the focused window with the one in `direction`, or sends it to an
    /// empty monitor there. Returns whether anything changed.
    pub fn move_focused(&mut self, direction: Direction) -> bool {
        if !self.is_tiling() {
            return false;
        }
        let arrangement = self.arrangement();
        let Some((tile, origin)) = arrangement
            .iter()
            .copied()
            .find(|(tile, _)| Some(tile.id) == self.focused)
        else {
            return false;
        };
        let Some(from) = self.tiles.iter().position(|other| other.id == tile.id) else {
            return false;
        };
        if let Some(to) = self.beside_in_stack(direction) {
            self.swap(from, to);
            return true;
        }
        let empty: Vec<&Monitor> = self
            .monitors
            .iter()
            .filter(|monitor| {
                self.layout_of(monitor) != Layout::Floating
                    && !arrangement
                        .iter()
                        .any(|(tile, _)| tile.monitor == monitor.id)
            })
            .collect();
        let places = arrangement
            .iter()
            .map(|(_, frame)| *frame)
            .chain(empty.iter().map(|monitor| monitor.work_area));
        let Some(target) = neighbor(origin, places, direction) else {
            return false;
        };
        if let Some((other, _)) = arrangement.get(target) {
            if let Some(to) = self.tiles.iter().position(|tile| tile.id == other.id) {
                self.swap(from, to);
            }
        } else {
            let monitor = empty[target - arrangement.len()].id;
            self.tiles[from].monitor = monitor;
        }
        true
    }

    /// Exchanges two windows; each takes the other's monitor, position and
    /// share of the space.
    fn swap(&mut self, a: usize, b: usize) {
        self.tiles.swap(a, b);
        let (first, second) = (self.tiles[a], self.tiles[b]);
        for (index, place) in [(a, second), (b, first)] {
            let tile = &mut self.tiles[index];
            tile.monitor = place.monitor;
            tile.slot.weight_x = place.slot.weight_x;
            tile.slot.weight_y = place.slot.weight_y;
        }
    }

    /// The user finished dragging a window or one of its edges.
    fn drop_window(&mut self, id: WindowId) {
        let before = self.placed.get(&id).copied();
        self.refresh(id);
        let Some((window, _)) = self.windows.get(&id) else {
            return;
        };
        let (frame, monitor) = (window.frame, window.monitor);
        // Dragging to the top edge maximizes: that is what the user wants.
        if window.maximized {
            return;
        }
        self.placed.remove(&id);
        let Some(index) = self.tiles.iter().position(|tile| tile.id == id) else {
            return;
        };
        if self.tiles[index].monitor != monitor {
            self.tiles[index].monitor = monitor;
            return;
        }
        let Some(before) = before.filter(|_| self.is_tiling()) else {
            return;
        };
        let mut resized = false;
        for axis in [Axis::Horizontal, Axis::Vertical] {
            // Rounding to the scale of the monitor is not a resize.
            if (axis.length(frame) - axis.length(before)).abs() > 2 {
                self.resize(id, axis, axis.length(frame));
                resized = true;
            }
        }
        if resized {
            return;
        }
        let (x, y) = (frame.x + frame.width / 2, frame.y + frame.height / 2);
        let under = self.arrangement().into_iter().find(|(tile, place)| {
            tile.id != id
                && (place.x..place.right()).contains(&x)
                && (place.y..place.bottom()).contains(&y)
        });
        // In monocle every window is under every other one.
        if let Some((other, place)) = under
            && place != before
            && let Some(other) = self.tiles.iter().position(|tile| tile.id == other.id)
        {
            self.swap(index, other);
        }
    }

    /// Changes shares so that a tile measures `size` along `axis`.
    fn resize(&mut self, id: WindowId, axis: Axis, size: i32) {
        let Some(home) = self
            .tiles
            .iter()
            .find(|tile| tile.id == id)
            .map(|tile| tile.monitor)
        else {
            return;
        };
        let Some(monitor) = self.monitors.iter().find(|monitor| monitor.id == home) else {
            return;
        };
        let tiles = self.members(home);
        let Some(index) = tiles.iter().position(|tile| tile.id == id) else {
            return;
        };
        let mut slots: Vec<Slot> = tiles.iter().map(|tile| tile.slot).collect();
        self.layout_of(monitor).resize(
            monitor.work_area,
            &mut slots,
            index,
            (axis, size),
            self.gap_on(monitor),
            self.tiling.master_percent,
        );
        for (changed, slot) in tiles.iter().zip(slots) {
            if let Some(tile) = self.tiles.iter_mut().find(|tile| tile.id == changed.id) {
                tile.slot = slot;
            }
        }
    }

    fn floating_monitors(&self) -> impl Iterator<Item = MonitorId> {
        let floating = self
            .monitors
            .iter()
            .filter(|m| self.layout_of(m) == Layout::Floating);
        floating.map(|monitor| monitor.id)
    }

    fn gap_on(&self, monitor: &Monitor) -> i32 {
        (i64::from(self.tiling.gap) * i64::from(monitor.dpi) / 96) as i32
    }

    /// In monocle every window has the same frame, so directions follow the
    /// order instead. Returns an index into `tiles`.
    fn beside_in_stack(&self, direction: Direction) -> Option<usize> {
        let monitor = self
            .tiles
            .iter()
            .find(|tile| Some(tile.id) == self.focused)?
            .monitor;
        let layout = self.layout_of(self.monitors.iter().find(|other| other.id == monitor)?);
        if !self.is_tiling() || layout != Layout::Monocle {
            return None;
        }
        let stack = self.members(monitor);
        let current = stack
            .iter()
            .position(|tile| Some(tile.id) == self.focused)?;
        let next = match direction {
            Direction::Left | Direction::Up => current.checked_sub(1)?,
            Direction::Right | Direction::Down => current + 1,
        };
        let id = stack.get(next)?.id;
        self.tiles.iter().position(|tile| tile.id == id)
    }

    fn frame_of(&self, id: WindowId, stops: &[(WindowId, Rect)]) -> Option<Rect> {
        let stop = stops
            .iter()
            .find(|(stop, _)| *stop == id)
            .map(|(_, frame)| *frame);
        stop.or_else(|| self.windows.get(&id).map(|(window, _)| window.frame))
    }

    /// Tiles that take up room on `monitor`, in order.
    fn members(&self, monitor: MonitorId) -> Vec<Tile> {
        let present = |tile: &&Tile| {
            tile.monitor == monitor
                && !tile.floating
                && !tile.denied
                && self
                    .windows
                    .get(&tile.id)
                    .is_some_and(|(window, disposition)| {
                        *disposition == Disposition::Tile && !window.minimized
                    })
        };
        self.tiles.iter().filter(present).copied().collect()
    }

    /// Every tile with the frame it should have.
    fn arrangement(&self) -> Vec<(Tile, Rect)> {
        self.monitors
            .iter()
            .flat_map(|monitor| {
                let tiles = self.members(monitor.id);
                let slots: Vec<Slot> = tiles.iter().map(|tile| tile.slot).collect();
                let frames = self.layout_of(monitor).arrange(
                    monitor.work_area,
                    &slots,
                    self.gap_on(monitor),
                    self.tiling.master_percent,
                );
                tiles.into_iter().zip(frames)
            })
            .collect()
    }

    fn refresh(&mut self, id: WindowId) {
        match self.platform.inspect(id) {
            Some(window) => self.track(window),
            None => {
                self.windows.remove(&id);
                self.tiles.retain(|tile| tile.id != id);
            }
        }
    }

    fn refresh_focus(&mut self) {
        self.focused = self.platform.foreground();
        // Some windows become eligible without any other event, so the focused
        // one is always re-inspected.
        if let Some(id) = self.focused {
            self.refresh(id);
        }
    }

    fn track(&mut self, window: WindowSnapshot) {
        let disposition = self.rules.classify(&window);
        let (id, pid, monitor) = (window.id, window.pid, window.monitor);
        self.tiles.retain(|tile| tile.id != id || tile.pid == pid);
        if disposition == Disposition::Tile && !self.tiles.iter().any(|tile| tile.id == id) {
            let (slot, measured) = (Slot::default(), false);
            let (floating, denied) = (false, false);
            self.tiles.push(Tile {
                id,
                pid,
                monitor,
                floating,
                denied,
                slot,
                measured,
            });
        }
        self.windows.insert(id, (window, disposition));
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    const TILING: Tiling = Tiling {
        enabled: false,
        layout: Layout::Columns,
        layouts: BTreeMap::new(),
        gap: 0,
        master_percent: 50,
    };

    #[derive(Default)]
    struct Desktop {
        windows: Vec<WindowSnapshot>,
        monitors: Vec<Monitor>,
        foreground: Option<WindowId>,
        min_sizes: BTreeMap<WindowId, (i32, i32)>,
    }

    #[derive(Clone, Default)]
    struct Fake(Rc<RefCell<Desktop>>);

    impl Platform for Fake {
        fn windows(&self) -> Vec<WindowSnapshot> {
            self.0.borrow().windows.clone()
        }
        fn inspect(&self, id: WindowId) -> Option<WindowSnapshot> {
            self.0.borrow().windows.iter().find(|w| w.id == id).cloned()
        }
        fn monitors(&self) -> Vec<Monitor> {
            self.0.borrow().monitors.clone()
        }
        fn foreground(&self) -> Option<WindowId> {
            self.0.borrow().foreground
        }
        fn min_size(&self, id: WindowId) -> (i32, i32) {
            self.0
                .borrow()
                .min_sizes
                .get(&id)
                .copied()
                .unwrap_or_default()
        }
    }

    fn start(windows: Vec<WindowSnapshot>) -> (Fake, Engine<Fake>) {
        let fake = Fake::default();
        fake.0.borrow_mut().windows = windows;
        let engine = Engine::new(fake.clone(), Rules::default(), TILING, Mode::Compatible);
        (fake, engine)
    }

    fn ids(engine: &Engine<Fake>) -> Vec<isize> {
        engine.windows().map(|(w, _)| w.id.0).collect()
    }

    #[test]
    fn startup_sees_existing_windows() {
        let (_, engine) = start(vec![WindowSnapshot::sample(2), WindowSnapshot::sample(1)]);
        assert_eq!(ids(&engine), [1, 2]);
    }

    #[test]
    fn windows_appear_and_disappear() {
        let (fake, mut engine) = start(vec![]);
        fake.0.borrow_mut().windows.push(WindowSnapshot::sample(7));
        engine.handle(PlatformEvent::WindowChanged(WindowId(7)));
        assert_eq!(ids(&engine), [7]);

        fake.0.borrow_mut().windows.clear();
        engine.handle(PlatformEvent::WindowChanged(WindowId(7)));
        assert!(ids(&engine).is_empty());
    }

    #[test]
    fn events_for_unknown_windows_are_harmless() {
        let (_, mut engine) = start(vec![WindowSnapshot::sample(1)]);
        engine.handle(PlatformEvent::WindowChanged(WindowId(999)));
        assert_eq!(ids(&engine), [1]);
    }

    #[test]
    fn recycled_identifiers_take_the_new_windows_data() {
        let (fake, mut engine) = start(vec![WindowSnapshot::sample(1)]);
        fake.0.borrow_mut().windows[0].process = "other.exe".into();
        fake.0.borrow_mut().windows[0].owned = true;
        engine.handle(PlatformEvent::WindowChanged(WindowId(1)));
        let (window, disposition) = engine.windows().next().unwrap();
        assert_eq!(window.process, "other.exe");
        assert_eq!(disposition.as_str(), "float:owned");
    }

    #[test]
    fn focus_follows_the_platform_and_may_be_absent() {
        let (fake, mut engine) = start(vec![WindowSnapshot::sample(1)]);
        assert_eq!(engine.focused(), None);
        fake.0.borrow_mut().foreground = Some(WindowId(1));
        engine.handle(PlatformEvent::ForegroundChanged);
        assert_eq!(engine.focused(), Some(WindowId(1)));
        fake.0.borrow_mut().foreground = None;
        engine.handle(PlatformEvent::ForegroundChanged);
        assert_eq!(engine.focused(), None);
    }

    #[test]
    fn display_changes_refresh_monitors_and_drop_missed_closures() {
        let (fake, mut engine) = start(vec![WindowSnapshot::sample(1), WindowSnapshot::sample(2)]);
        {
            let mut desktop = fake.0.borrow_mut();
            desktop.windows.remove(0);
            desktop.monitors.push(Monitor {
                id: MonitorId(5),
                name: "new".into(),
                bounds: Rect::from_edges(-1920, 0, 0, 1080),
                work_area: Rect::from_edges(-1920, 0, 0, 1032),
                dpi: 144,
                primary: false,
            });
        }
        engine.handle(PlatformEvent::DesktopChanged);
        assert_eq!(ids(&engine), [2]);
        assert_eq!(engine.monitors().len(), 1);
    }

    #[test]
    fn new_rules_reclassify_existing_windows() {
        let (_, mut engine) = start(vec![WindowSnapshot::sample(1)]);
        engine.set_rules(Rules {
            ignore_classes: vec!["App".into()],
            ..Rules::default()
        });
        assert_eq!(
            engine.windows().next().unwrap().1.as_str(),
            "ignore:user-rule"
        );
        engine.set_rules(Rules::default());
        assert_eq!(engine.windows().next().unwrap().1, Disposition::Tile);
    }

    #[test]
    fn pausing_keeps_the_picture_current() {
        let (fake, mut engine) = start(vec![]);
        engine.set_mode(Mode::Paused);
        fake.0.borrow_mut().windows.push(WindowSnapshot::sample(3));
        engine.handle(PlatformEvent::WindowChanged(WindowId(3)));
        engine.set_mode(Mode::Compatible);
        assert_eq!(ids(&engine), [3]);
    }

    /// Two 1000x600 monitors side by side: 1 on the left, 2 on the right.
    fn tiled(layout: Layout, windows: &[(isize, isize)]) -> (Fake, Engine<Fake>) {
        let fake = Fake::default();
        {
            let mut desktop = fake.0.borrow_mut();
            for (id, x) in [(1, 0), (2, 1000)] {
                let area = Rect::from_edges(x, 0, x + 1000, 600);
                let (id, name) = (MonitorId(id), format!("monitor {id}"));
                let monitor = Monitor {
                    id,
                    name,
                    bounds: area,
                    work_area: area,
                    dpi: 96,
                    primary: x == 0,
                };
                desktop.monitors.push(monitor);
            }
            for (id, monitor) in windows {
                let mut window = WindowSnapshot::sample(*id);
                window.monitor = MonitorId(*monitor);
                desktop.windows.push(window);
            }
            desktop.foreground = windows.first().map(|(id, _)| WindowId(*id));
        }
        let tiling = Tiling {
            enabled: true,
            layout,
            ..TILING
        };
        let engine = Engine::new(fake.clone(), Rules::default(), tiling, Mode::Compatible);
        (fake, engine)
    }

    /// Carries out the plan on the fake desktop and returns it.
    fn settle(fake: &Fake, engine: &mut Engine<Fake>) -> Vec<(isize, i32, i32)> {
        let plan = engine.plan();
        for placement in &plan {
            change(fake, placement.id.0, |window| {
                window.frame = placement.frame;
                window.maximized = false;
            });
        }
        plan.iter()
            .map(|p| (p.id.0, p.frame.x, p.frame.width))
            .collect()
    }

    fn change(fake: &Fake, id: isize, edit: impl FnOnce(&mut WindowSnapshot)) {
        edit(
            fake.0
                .borrow_mut()
                .windows
                .iter_mut()
                .find(|w| w.id.0 == id)
                .unwrap(),
        );
    }

    fn focus(fake: &Fake, engine: &mut Engine<Fake>, id: isize) {
        fake.0.borrow_mut().foreground = Some(WindowId(id));
        engine.handle(PlatformEvent::ForegroundChanged);
    }

    #[test]
    fn nothing_moves_unless_tiling_is_on_and_not_paused() {
        let (_, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 1)]);
        engine.set_mode(Mode::Paused);
        assert!(engine.plan().is_empty());
        engine.set_mode(Mode::Compatible);
        engine.set_enabled(false);
        assert!(engine.plan().is_empty());
        engine.set_enabled(true);
        engine.set_layout(Layout::Floating, true);
        assert!(engine.plan().is_empty());
    }

    #[test]
    fn each_monitor_is_arranged_on_its_own_and_only_once() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 1), (3, 2)]);
        assert_eq!(
            settle(&fake, &mut engine),
            [(1, 0, 500), (2, 500, 500), (3, 1000, 1000)]
        );
        assert!(settle(&fake, &mut engine).is_empty());
    }

    #[test]
    fn neighbours_make_room_and_fill_the_gap() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1)]);
        settle(&fake, &mut engine);
        fake.0.borrow_mut().windows.push(WindowSnapshot::sample(2));
        engine.handle(PlatformEvent::WindowChanged(WindowId(2)));
        assert_eq!(settle(&fake, &mut engine), [(1, 0, 500), (2, 500, 500)]);

        change(&fake, 1, |w| w.minimized = true);
        engine.handle(PlatformEvent::WindowChanged(WindowId(1)));
        assert_eq!(settle(&fake, &mut engine), [(2, 0, 1000)]);

        change(&fake, 1, |w| w.minimized = false);
        engine.handle(PlatformEvent::WindowChanged(WindowId(1)));
        assert_eq!(
            settle(&fake, &mut engine),
            [(1, 0, 500), (2, 500, 500)],
            "window 1 kept its place"
        );

        fake.0.borrow_mut().windows.remove(0);
        engine.handle(PlatformEvent::WindowChanged(WindowId(1)));
        assert_eq!(settle(&fake, &mut engine), [(2, 0, 1000)]);
    }

    #[test]
    fn a_dragged_window_returns_or_joins_the_other_monitor() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 1)]);
        settle(&fake, &mut engine);
        change(&fake, 1, |w| w.frame.x = 77);
        engine.handle(PlatformEvent::WindowChanged(WindowId(1)));
        assert_eq!(settle(&fake, &mut engine), [(1, 0, 500)]);

        change(&fake, 1, |w| w.monitor = MonitorId(2));
        engine.handle(PlatformEvent::WindowChanged(WindowId(1)));
        assert_eq!(settle(&fake, &mut engine), [(2, 0, 1000), (1, 1000, 1000)]);
    }

    #[test]
    fn maximizing_and_full_screen_are_respected() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 1)]);
        settle(&fake, &mut engine);
        change(&fake, 1, |w| w.maximized = true);
        focus(&fake, &mut engine, 2);
        assert!(settle(&fake, &mut engine).is_empty());

        // Full screen raises no event, yet the window must not be touched.
        change(&fake, 1, |w| w.fullscreen = true);
        assert_eq!(settle(&fake, &mut engine), [(2, 0, 1000)]);
    }

    #[test]
    fn windows_that_cannot_be_moved_leave_no_hole() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 1)]);
        engine.plan();
        engine.reject(WindowId(1));
        assert_eq!(settle(&fake, &mut engine), [(2, 0, 1000)]);
        assert_eq!(
            engine.windows().next().unwrap().1.as_str(),
            "ignore:access-denied"
        );
    }

    #[test]
    fn floating_is_a_toggle_that_survives_a_resync() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 1)]);
        settle(&fake, &mut engine);
        assert_eq!(engine.toggle_floating(), Some((WindowId(1), true)));
        engine.resync();
        assert_eq!(engine.windows().next().unwrap().1.as_str(), "float:user");
        assert_eq!(settle(&fake, &mut engine), [(2, 0, 1000)]);
        assert_eq!(engine.toggle_floating(), Some((WindowId(1), false)));
        assert_eq!(settle(&fake, &mut engine), [(1, 0, 500), (2, 500, 500)]);
        // A dialog cannot be forced into the layout.
        change(&fake, 1, |w| w.owned = true);
        focus(&fake, &mut engine, 1);
        assert_eq!(engine.toggle_floating(), None);
    }

    #[test]
    fn focus_moves_across_windows_and_monitors() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 1), (3, 2)]);
        assert_eq!(engine.focus_target(Direction::Right), Some(WindowId(2)));
        assert_eq!(engine.focus_target(Direction::Left), None);
        focus(&fake, &mut engine, 2);
        assert_eq!(engine.focus_target(Direction::Right), Some(WindowId(3)));
        fake.0.borrow_mut().foreground = None;
        engine.handle(PlatformEvent::ForegroundChanged);
        assert_eq!(engine.focus_target(Direction::Up), Some(WindowId(1)));
    }

    #[test]
    fn monocle_directions_follow_the_order_before_leaving_the_monitor() {
        let (fake, mut engine) = tiled(Layout::Monocle, &[(1, 1), (2, 1), (3, 2)]);
        assert_eq!(engine.focus_target(Direction::Right), Some(WindowId(2)));
        focus(&fake, &mut engine, 2);
        assert_eq!(engine.focus_target(Direction::Left), Some(WindowId(1)));
        assert_eq!(engine.focus_target(Direction::Right), Some(WindowId(3)));
    }

    #[test]
    fn moving_swaps_windows_and_reaches_empty_monitors() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 1)]);
        settle(&fake, &mut engine);
        assert!(!engine.move_focused(Direction::Left));
        assert!(engine.move_focused(Direction::Right));
        assert_eq!(settle(&fake, &mut engine), [(2, 0, 500), (1, 500, 500)]);
        assert!(engine.move_focused(Direction::Right));
        assert_eq!(settle(&fake, &mut engine), [(2, 0, 1000), (1, 1000, 1000)]);
    }

    #[test]
    fn swapping_across_monitors_exchanges_places() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 2)]);
        settle(&fake, &mut engine);
        assert!(engine.move_focused(Direction::Right));
        assert_eq!(settle(&fake, &mut engine), [(2, 0, 1000), (1, 1000, 1000)]);
    }

    #[test]
    fn losing_a_monitor_moves_its_windows_to_the_remaining_one() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 2)]);
        settle(&fake, &mut engine);
        fake.0.borrow_mut().monitors.pop();
        change(&fake, 2, |w| w.monitor = MonitorId(1));
        engine.handle(PlatformEvent::DesktopChanged);
        assert_eq!(settle(&fake, &mut engine), [(1, 0, 500), (2, 500, 500)]);
    }

    #[test]
    fn a_recycled_identifier_does_not_inherit_the_floating_state() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1)]);
        engine.toggle_floating();
        change(&fake, 1, |w| w.pid = 99);
        engine.handle(PlatformEvent::WindowChanged(WindowId(1)));
        assert_eq!(engine.windows().next().unwrap().1, Disposition::Tile);
    }

    #[test]
    fn gaps_grow_with_the_monitor_scale() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1)]);
        fake.0.borrow_mut().monitors[0].dpi = 192;
        engine.set_tiling(Tiling {
            gap: 8,
            ..engine.tiling().clone()
        });
        engine.handle(PlatformEvent::DesktopChanged);
        assert_eq!(settle(&fake, &mut engine), [(1, 16, 968)]);
    }

    /// Simulates the end of a mouse drag.
    fn drag(fake: &Fake, engine: &mut Engine<Fake>, id: isize, frame: Rect) {
        change(fake, id, |window| window.frame = frame);
        engine.handle(PlatformEvent::WindowDragged(WindowId(id)));
    }

    #[test]
    fn each_monitor_can_have_its_own_layout() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 1), (3, 2), (4, 2)]);
        settle(&fake, &mut engine);
        focus(&fake, &mut engine, 3);
        engine.set_layout(Layout::Rows, false);
        assert_eq!(
            settle(&fake, &mut engine),
            [(3, 1000, 1000), (4, 1000, 1000)]
        );
        assert_eq!(engine.layout_of(&engine.monitors()[0]), Layout::Columns);
        engine.set_layout(Layout::Monocle, true);
        assert_eq!(settle(&fake, &mut engine).len(), 4);
    }

    #[test]
    fn a_floating_monitor_is_left_alone_but_can_be_reached() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 2)]);
        settle(&fake, &mut engine);
        focus(&fake, &mut engine, 2);
        engine.set_layout(Layout::Floating, false);
        assert_eq!(engine.loose(), [WindowId(2)]);
        assert!(settle(&fake, &mut engine).is_empty());
        assert_eq!(engine.focus_target(Direction::Left), Some(WindowId(1)));
        focus(&fake, &mut engine, 1);
        assert_eq!(engine.focus_target(Direction::Right), Some(WindowId(2)));
        assert!(!engine.move_focused(Direction::Right));
    }

    #[test]
    fn windows_get_at_least_their_minimum() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 1)]);
        fake.0.borrow_mut().min_sizes.insert(WindowId(2), (700, 0));
        assert_eq!(settle(&fake, &mut engine), [(1, 0, 300), (2, 300, 700)]);
    }

    #[test]
    fn resizing_by_command_moves_the_neighbours_and_can_be_reset() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 1)]);
        settle(&fake, &mut engine);
        assert!(engine.resize_focused(Axis::Horizontal, true));
        assert_eq!(settle(&fake, &mut engine), [(1, 0, 550), (2, 550, 450)]);
        assert!(!engine.resize_focused(Axis::Vertical, true));
        engine.reset_sizes();
        assert_eq!(settle(&fake, &mut engine), [(1, 0, 500), (2, 500, 500)]);
    }

    #[test]
    fn dragging_an_edge_resizes_and_shares_belong_to_the_place() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 1)]);
        settle(&fake, &mut engine);
        drag(&fake, &mut engine, 1, Rect::from_edges(0, 0, 700, 600));
        assert_eq!(settle(&fake, &mut engine), [(1, 0, 700), (2, 700, 300)]);
        assert!(engine.move_focused(Direction::Right));
        assert_eq!(settle(&fake, &mut engine), [(2, 0, 700), (1, 700, 300)]);
    }

    #[test]
    fn dropping_a_window_on_another_swaps_them() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 1)]);
        settle(&fake, &mut engine);
        drag(&fake, &mut engine, 1, Rect::from_edges(400, 30, 900, 630));
        assert_eq!(settle(&fake, &mut engine), [(2, 0, 500), (1, 500, 500)]);
        // A short drag changes nothing: the window returns.
        drag(&fake, &mut engine, 1, Rect::from_edges(480, 10, 980, 610));
        assert_eq!(settle(&fake, &mut engine), [(1, 500, 500)]);
    }

    #[test]
    fn dragging_to_maximize_is_respected() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 1)]);
        settle(&fake, &mut engine);
        change(&fake, 1, |w| w.maximized = true);
        engine.handle(PlatformEvent::WindowDragged(WindowId(1)));
        assert!(settle(&fake, &mut engine).is_empty());
    }

    #[test]
    fn a_move_still_on_its_way_is_corrected() {
        let (fake, mut engine) = tiled(Layout::Monocle, &[(1, 1), (2, 1)]);
        settle(&fake, &mut engine);
        engine.set_layout(Layout::Columns, true);
        // Requested, but the application has not obeyed yet.
        assert_eq!(engine.plan().len(), 2);
        fake.0
            .borrow_mut()
            .windows
            .retain(|window| window.id != WindowId(2));
        engine.handle(PlatformEvent::WindowChanged(WindowId(2)));
        // It looks in place, and would stop being so a moment later.
        assert_eq!(engine.plan().len(), 1);
    }

    #[test]
    fn a_maximized_window_can_be_sent_back_to_its_tile() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 1)]);
        settle(&fake, &mut engine);
        change(&fake, 1, |w| w.maximized = true);
        assert!(engine.managed_focus().unwrap().maximized);
        assert!(settle(&fake, &mut engine).is_empty());
        assert!(engine.retile(WindowId(1)));
        assert_eq!(settle(&fake, &mut engine), [(1, 0, 500)]);
        engine.set_enabled(false);
        assert!(!engine.retile(WindowId(1)));
    }

    #[test]
    fn shortcuts_do_not_act_on_windows_rheo_ignores() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1)]);
        assert!(engine.managed_focus().is_some());
        change(&fake, 1, |w| w.system_surface = true);
        assert_eq!(engine.managed_focus(), None);
    }

    #[test]
    fn arrows_lead_from_the_desktop_to_the_windows() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 2), (9, 2)]);
        change(&fake, 9, |w| {
            w.system_surface = true;
            w.frame = Rect::from_edges(0, 0, 2000, 1000);
        });
        engine.resync();
        settle(&fake, &mut engine);
        focus(&fake, &mut engine, 9);
        for direction in [Direction::Left, Direction::Up] {
            assert_eq!(engine.focus_target(direction), Some(WindowId(2)));
        }
        // Among windows, the edge of the screen is still the end.
        focus(&fake, &mut engine, 1);
        assert_eq!(engine.focus_target(Direction::Left), None);
    }
}
