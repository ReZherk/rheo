use std::collections::BTreeMap;

use rheo_layout::{Direction, Layout, Rect, neighbor};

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
}

/// A hint that something changed on the desktop.
///
/// Events carry no state: by the time one is handled its data could be stale,
/// so the engine always asks the [`Platform`] for the current truth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatformEvent {
    /// A window was created, shown, hidden, moved, minimized or destroyed.
    WindowChanged(WindowId),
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
            PlatformEvent::ForegroundChanged => self.refresh_focus(),
            PlatformEvent::DesktopChanged => {
                self.placed.clear();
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
    pub fn tiling(&self) -> Tiling {
        self.tiling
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
        self.mode == Mode::Compatible
            && self.tiling.enabled
            && self.tiling.layout != Layout::Floating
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
        let arrangement = self.arrangement();
        // Windows that leave the layout, e.g. minimized, must be placed again
        // when they return.
        self.placed
            .retain(|id, _| arrangement.iter().any(|(tile, _)| tile.id == *id));
        let mut plan = Vec::new();
        for (tile, frame) in arrangement {
            if self.placed.insert(tile.id, frame) == Some(frame) {
                continue;
            }
            let in_place = self
                .windows
                .get(&tile.id)
                .is_some_and(|(window, _)| window.frame == frame && !window.maximized);
            if !in_place {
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
            self.arrangement()
                .into_iter()
                .map(|(tile, frame)| (tile.id, frame))
                .collect()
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
        neighbor(origin, stops.iter().map(|(_, frame)| *frame), direction)
            .map(|index| stops[index].0)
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
                !arrangement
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
            self.tiles[from].monitor = empty[target - arrangement.len()].id;
        }
        true
    }

    /// Exchanges two windows; each takes the other's monitor and position.
    fn swap(&mut self, a: usize, b: usize) {
        let (first, second) = (self.tiles[a].monitor, self.tiles[b].monitor);
        self.tiles[a].monitor = second;
        self.tiles[b].monitor = first;
        self.tiles.swap(a, b);
    }

    /// In monocle every window has the same frame, so directions follow the
    /// order instead. Returns an index into `tiles`.
    fn beside_in_stack(&self, direction: Direction) -> Option<usize> {
        if !self.is_tiling() || self.tiling.layout != Layout::Monocle {
            return None;
        }
        let monitor = self
            .tiles
            .iter()
            .find(|tile| Some(tile.id) == self.focused)?
            .monitor;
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
        let Tiling {
            layout,
            gap,
            master_percent,
            ..
        } = self.tiling;
        self.monitors
            .iter()
            .flat_map(|monitor| {
                let tiles = self.members(monitor.id);
                let gap = (i64::from(gap) * i64::from(monitor.dpi) / 96) as i32;
                let frames = layout.arrange(monitor.work_area, tiles.len(), gap, master_percent);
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
            self.tiles.push(Tile {
                id,
                pid,
                monitor,
                floating: false,
                denied: false,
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
        gap: 0,
        master_percent: 50,
    };

    #[derive(Default)]
    struct Desktop {
        windows: Vec<WindowSnapshot>,
        monitors: Vec<Monitor>,
        foreground: Option<WindowId>,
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
                let (id, name) = (MonitorId(id), String::new());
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
        engine.set_tiling(Tiling {
            enabled: false,
            ..engine.tiling()
        });
        assert!(engine.plan().is_empty());
        engine.set_tiling(Tiling {
            enabled: true,
            layout: Layout::Floating,
            ..engine.tiling()
        });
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
            [(2, 500, 500)],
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
        assert_eq!(settle(&fake, &mut engine), [(2, 500, 500)]);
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
            ..engine.tiling()
        });
        engine.handle(PlatformEvent::DesktopChanged);
        assert_eq!(settle(&fake, &mut engine), [(1, 16, 968)]);
    }
}
