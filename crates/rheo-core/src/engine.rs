use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use rheo_layout::{Axis, DEFAULT_WEIGHT, Direction, Layout, Main, Rect, Slot, neighbor};

use crate::tiling::Tile;
use crate::workspace::Space;
use crate::{
    Disposition, FloatReason, FocusWish, IgnoreReason, Monitor, MonitorId, Placement, Preset,
    Relocation, Rules, Tiling, Veil, WORKSPACES, WindowId, WindowSnapshot, WorkspaceInfo,
    WorkspaceState,
};

/// How long a window may take to obey an order to hide or to show. Until then,
/// what it does is not taken for a decision of the user.
const OBEY_WAIT: Duration = Duration::from_millis(500);

/// Read access to the desktop. Implemented by `rheo-windows` and by test fakes.
pub trait Platform {
    /// Every visible top-level window, in any order.
    fn windows(&self) -> Vec<WindowSnapshot>;
    /// Current state of one window, or `None` if it is gone, hidden or a child.
    fn inspect(&self, id: WindowId) -> Option<WindowSnapshot>;
    /// Whether the window still exists and belongs to that process, visible or
    /// not.
    fn exists(&self, id: WindowId, pid: u32) -> bool;
    /// Connected monitors.
    fn monitors(&self) -> Vec<Monitor>;
    /// Window that currently has the foreground.
    fn foreground(&self) -> Option<WindowId>;
    /// Where the mouse is.
    fn cursor(&self) -> Option<(i32, i32)>;
    /// Smallest visible width and height the window accepts. `None` if its
    /// application did not answer.
    fn min_size(&self, id: WindowId) -> Option<(i32, i32)>;
}

/// A hint that something changed on the desktop.
///
/// Events carry no state: by the time one is handled its data could be stale,
/// so the engine always asks the [`Platform`] for the current truth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatformEvent {
    /// A window was created, shown, hidden, moved, minimized or destroyed.
    WindowChanged(WindowId),
    /// The user started moving or resizing a window with the mouse.
    WindowGrabbed(WindowId),
    /// That window moved or changed size, and is still held.
    WindowDragging(WindowId),
    /// The user finished moving or resizing a window with the mouse.
    WindowDragged(WindowId),
    /// The foreground window changed.
    ForegroundChanged,
    /// Displays, work areas or scaling changed, or the system resumed.
    DesktopChanged,
}

/// Height of the part of a window used to drag it, in logical units.
const HANDLE_HEIGHT: i32 = 64;

/// Times that an application may leave the question of its smallest size
/// without an answer.
const MAX_SILENCES: u8 = 3;

/// A window in the hands of the user.
#[derive(Debug, Clone, Copy)]
struct Drag {
    id: WindowId,
    start: Rect,
    /// It is being moved, not resized.
    moving: bool,
    /// The mouse holds it, so the mouse tells where it goes.
    by_mouse: bool,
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
    spaces: Vec<Space>,
    /// Workspace on each monitor, by device name.
    shown: BTreeMap<String, usize>,
    /// Monitor in use, by device name.
    in_use: Option<String>,
    /// Windows hidden by Rheo, and since when.
    veiled: BTreeMap<WindowId, Instant>,
    /// Windows told to show that may not be visible yet.
    arriving: BTreeMap<WindowId, Instant>,
    wish: Option<FocusWish>,
    /// Windows whose workspace may have changed monitor.
    followers: Vec<WindowId>,
    /// Windows that the user has just left where no layout decides.
    settled: Vec<WindowId>,
    /// Workspace where a new window opened because of its application.
    opened: Option<usize>,
    drag: Option<Drag>,
}

impl<P: Platform> Engine<P> {
    /// Creates the engine and takes a first full picture of the desktop.
    pub fn new(
        platform: P,
        rules: Rules,
        tiling: Tiling,
        presets: BTreeMap<u8, Preset>,
        mode: Mode,
    ) -> Self {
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
            spaces: (0..WORKSPACES).map(|_| Space::default()).collect(),
            shown: BTreeMap::new(),
            in_use: None,
            veiled: BTreeMap::new(),
            arriving: BTreeMap::new(),
            wish: None,
            followers: Vec::new(),
            settled: Vec::new(),
            opened: None,
            drag: None,
        };
        engine.set_presets(presets);
        engine.resync();
        engine
    }

    /// Updates the state in response to a platform hint. Returns whether there
    /// may be something to do about it.
    pub fn handle(&mut self, event: PlatformEvent) -> bool {
        match event {
            PlatformEvent::WindowChanged(id) => {
                let seen = self.refresh(id);
                self.placed.remove(&id);
                if seen && self.veiled.contains_key(&id) {
                    self.summon(id);
                } else if seen {
                    self.adopt_position(id);
                }
            }
            PlatformEvent::WindowGrabbed(id) => {
                self.grab(id);
                return false;
            }
            PlatformEvent::WindowDragging(id) => return self.drag_over(id),
            PlatformEvent::WindowDragged(id) => self.drop_window(id),
            PlatformEvent::ForegroundChanged => {
                self.refresh_focus();
                if let Some(id) = self.focused {
                    self.summon(id);
                }
            }
            PlatformEvent::DesktopChanged => {
                self.placed.clear();
                // Minimums depend on the scale of the monitor.
                for tile in &mut self.tiles {
                    tile.measured = false;
                    tile.silences = 0;
                }
                self.resync();
            }
        }
        // The user opened an application that has its own workspace.
        if let Some(space) = self.opened.take() {
            self.show_space(space);
        }
        true
    }

    /// Rebuilds the picture from the platform. The order of the tiles and the
    /// windows floated by the user are kept.
    pub fn resync(&mut self) {
        let before = std::mem::take(&mut self.windows);
        self.monitors = self.platform.monitors();
        let lost = self.assign_monitors();
        for window in self.platform.windows() {
            self.arriving.remove(&window.id);
            self.track(window);
        }
        // Windows that Rheo hid are not listed, but still there.
        for (id, (window, _)) in before {
            if !self.windows.contains_key(&id) && self.is_unseen(id, window.pid) {
                self.track(window);
            }
        }
        self.tiles
            .retain(|tile| self.windows.contains_key(&tile.id));
        self.veiled.retain(|id, _| self.windows.contains_key(id));
        // What was in sight on a lost monitor stays in sight, where Windows
        // put it.
        for index in 0..self.tiles.len() {
            let Tile { id, space, .. } = self.tiles[index];
            if lost.contains(&space)
                && let Some((window, _)) = self.windows.get(&id)
            {
                self.tiles[index].space = self.shown_at(window.monitor);
            }
        }
        // Looking again is not opening a window.
        self.opened = None;
        self.refresh_focus();
    }

    /// Gives a workspace to each monitor that has none. Returns those that were
    /// on monitors that are gone and that nobody shows now.
    fn assign_monitors(&mut self) -> Vec<usize> {
        if self.monitors.is_empty() {
            return Vec::new();
        }
        let mut monitors: Vec<&Monitor> = self.monitors.iter().collect();
        monitors.sort_by_key(|monitor| (!monitor.primary, monitor.bounds.x));
        let names: Vec<String> = monitors.iter().map(|m| m.name.clone()).collect();
        let mut lost: Vec<usize> = Vec::new();
        self.shown.retain(|name, space| {
            let stays = names.contains(name);
            if !stays {
                lost.push(*space);
            }
            stays
        });
        for name in &names {
            if self.shown.contains_key(name) {
                continue;
            }
            let free: Vec<usize> = (0..self.spaces.len())
                .filter(|space| !self.is_shown(*space))
                .collect();
            let used = |space: usize| self.tiles.iter().any(|tile| tile.space == space);
            let preset = |space: usize| self.spaces[space].preset.monitor.as_ref();
            let find = |wanted: &dyn Fn(usize) -> bool| free.iter().copied().find(|s| wanted(*s));
            let found = find(&|space| preset(space) == Some(name))
                // The same screen may return under another name.
                .or_else(|| find(&|space| lost.contains(&space)))
                .or_else(|| {
                    find(&|space| used(space) && self.spaces[space].monitor.as_ref() == Some(name))
                })
                .or_else(|| {
                    let reserved = |space| preset(space).is_some_and(|other| names.contains(other));
                    find(&|space| !used(space) && !reserved(space))
                })
                .or_else(|| free.first().copied());
            let space = found.unwrap_or_else(|| {
                self.spaces.push(Space::default());
                self.spaces.len() - 1
            });
            self.shown.insert(name.clone(), space);
            self.spaces[space].monitor = Some(name.clone());
        }
        lost.retain(|space| !self.is_shown(*space));
        lost
    }

    /// Replaces the user rules and reclassifies every window.
    pub fn set_rules(&mut self, rules: Rules) {
        self.rules = rules;
        self.resync();
    }

    /// Applies what is different between two configurations, and nothing else:
    /// what the user has turned on or chosen in the meantime remains.
    pub fn reconfigure(&mut self, before: &Tiling, after: Tiling) {
        if before.enabled != after.enabled {
            self.tiling.enabled = after.enabled;
        }
        if before.layout != after.layout || before.layouts != after.layouts {
            self.spaces.iter_mut().for_each(|space| space.layout = None);
            self.tiling.layout = after.layout;
            self.tiling.layouts = after.layouts;
        }
        self.tiling.gap = after.gap;
        self.tiling.master_percent = after.master_percent;
    }

    /// How windows are arranged.
    pub fn tiling(&self) -> &Tiling {
        &self.tiling
    }

    /// Starts or stops arranging windows.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.tiling.enabled = enabled;
    }

    /// Changes the layout of the workspace in use, or of all of them.
    pub fn set_layout(&mut self, layout: Layout, everywhere: bool) {
        if everywhere {
            self.tiling.layout = layout;
            self.spaces
                .iter_mut()
                .for_each(|space| space.layout = Some(layout));
        } else {
            let space = self.current_space();
            self.spaces[space].layout = Some(layout);
        }
    }

    /// Layout in use on `monitor`.
    pub fn layout_of(&self, monitor: &Monitor) -> Layout {
        match self.shown.get(&monitor.name) {
            Some(space) => self.layout_in(*space, Some(&monitor.name)),
            None => self.tiling.layout,
        }
    }

    fn layout_in(&self, space: usize, monitor: Option<&String>) -> Layout {
        let Space { preset, layout, .. } = &self.spaces[space];
        layout
            .or(preset.layout)
            .or_else(|| self.tiling.layouts.get(monitor?).copied())
            .unwrap_or(self.tiling.layout)
    }

    /// Monitor of the last window in use, or else the primary one.
    pub fn current_monitor(&self) -> Option<&Monitor> {
        self.monitors
            .iter()
            .find(|monitor| Some(&monitor.name) == self.in_use.as_ref())
            .or_else(|| self.monitors.iter().find(|monitor| monitor.primary))
    }

    /// Makes a monitor the one in use. Returns whether it exists.
    pub fn use_monitor(&mut self, name: &str) -> bool {
        let known = self.monitors.iter().any(|monitor| monitor.name == name);
        if known {
            self.in_use = Some(name.to_owned());
        }
        known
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

    /// Workspace of a managed window, and whether Rheo is hiding the window.
    pub fn workspace_of(&self, id: WindowId) -> Option<(u8, bool)> {
        let tile = self.tiles.iter().find(|tile| tile.id == id)?;
        Some((number(tile.space), self.veiled.contains_key(&id)))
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
                let size = self.platform.min_size(tile.id);
                if let Some(tile) = self.tiles.iter_mut().find(|other| other.id == tile.id) {
                    let (width, height) = size.unwrap_or_default();
                    tile.slot.min_width = width;
                    tile.slot.min_height = height;
                    // It may be busy, for instance because it is starting. One
                    // that never answers is not asked forever.
                    tile.silences += u8::from(size.is_none());
                    tile.measured = size.is_some() || tile.silences >= MAX_SILENCES;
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
            if self.drag.is_some_and(|drag| drag.id == tile.id) {
                // In the hands of the user. Its place waits for it, empty.
                continue;
            }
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

    /// Replaces what the configuration says about each workspace.
    pub fn set_presets(&mut self, mut presets: BTreeMap<u8, Preset>) {
        for (index, space) in self.spaces.iter_mut().enumerate() {
            let preset = presets.remove(&number(index)).unwrap_or_default();
            if preset.layout != space.preset.layout {
                space.layout = None;
            }
            space.preset = preset;
        }
    }

    /// Every workspace that has a number the user can type.
    pub fn workspaces(&self) -> Vec<WorkspaceInfo> {
        let current = self.current_space();
        let numbered = self.spaces.iter().enumerate().take(WORKSPACES.into());
        numbered
            .map(|(index, space)| WorkspaceInfo {
                number: number(index),
                name: space.preset.name.clone(),
                icon: space.preset.icon.clone(),
                monitor: space.monitor.clone(),
                visible: self.is_shown(index),
                current: index == current,
                windows: self.tiles.iter().filter(|tile| tile.space == index).count(),
                layout: self.layout_in(index, space.monitor.as_ref()),
            })
            .collect()
    }

    /// Goes to a workspace, wherever it is. Returns whether it exists.
    pub fn show_workspace(&mut self, number: u8) -> bool {
        let Some(space) = self.space(number) else {
            return false;
        };
        self.show_space(space);
        true
    }

    /// Goes to a window, wherever it is. Returns whether it is still there.
    pub fn go_to(&mut self, id: WindowId) -> bool {
        if !self.windows.contains_key(&id) {
            return false;
        }
        // Those that Rheo did not hide are already in sight.
        if self.veiled.contains_key(&id)
            && let Some(tile) = self.tiles.iter().find(|tile| tile.id == id)
        {
            self.show_space(tile.space);
        }
        self.wish = Some(FocusWish::Window(id));
        true
    }

    /// Goes to the next workspace with windows that no other monitor shows.
    /// Returns whether there is one.
    pub fn show_next_workspace(&mut self, forward: bool) -> bool {
        let (current, count) = (self.current_space(), self.spaces.len());
        let next = (1..count)
            .map(|step| (current + if forward { step } else { count - step }) % count)
            .find(|space| {
                !self.is_shown(*space) && self.tiles.iter().any(|tile| tile.space == *space)
            });
        if let Some(space) = next {
            self.show_space(space);
        }
        next.is_some()
    }

    /// Sends the focused window, with its dialogs, to a workspace. Returns
    /// whether it could.
    pub fn send_focused(&mut self, number: u8) -> bool {
        self.refresh_focus();
        let (Some(space), Some(id)) = (self.space(number), self.focused) else {
            return false;
        };
        self.settle_positions();
        let Some(from) = self.tiles.iter().find(|tile| tile.id == id) else {
            return false;
        };
        let from = from.space;
        if from == space {
            return true;
        }
        self.send(id, space);
        if !self.is_shown(space) {
            self.spaces[space].last_focus = Some(id);
            self.wish = Some(self.focus_in(from));
        }
        true
    }

    /// Windows to show and to hide now. Each one is reported once.
    pub fn veil(&mut self) -> Veil {
        let mut veil = Veil::default();
        // Between two configurations of monitors there may be none.
        if self.monitors.is_empty() {
            return veil;
        }
        let now = Instant::now();
        for tile in &self.tiles {
            let managed = self
                .windows
                .get(&tile.id)
                .is_some_and(|(_, disposition)| !matches!(disposition, Disposition::Ignore(_)));
            let away = self.mode == Mode::Compatible
                && managed
                && !tile.stuck
                && !tile.unreachable
                && !self.is_shown(tile.space);
            let veiled = self.veiled.contains_key(&tile.id);
            if away && !veiled {
                self.veiled.insert(tile.id, now);
                self.arriving.remove(&tile.id);
                veil.hide.push(tile.id);
            } else if !away && veiled {
                self.veiled.remove(&tile.id);
                self.arriving.insert(tile.id, now);
                self.placed.remove(&tile.id);
                veil.show.push(tile.id);
            }
        }
        veil
    }

    /// This window could not be hidden: it stays in sight everywhere.
    pub fn reject_hiding(&mut self, id: WindowId) {
        self.veiled.remove(&id);
        if let Some(tile) = self.tiles.iter_mut().find(|tile| tile.id == id) {
            tile.stuck = true;
        }
    }

    /// Windows does not let Rheo touch this one, and never will: it stays in
    /// sight everywhere, and nobody tries again.
    pub fn give_up(&mut self, id: WindowId) {
        self.placed.remove(&id);
        self.reject_hiding(id);
        if let Some(tile) = self.tiles.iter_mut().find(|tile| tile.id == id) {
            tile.unreachable = true;
            tile.denied = true;
        }
    }

    /// Executables of the windows that Windows does not let Rheo touch.
    pub fn out_of_reach(&self) -> Vec<String> {
        let unreachable = self.tiles.iter().filter(|tile| tile.unreachable);
        let names = unreachable.filter_map(|tile| {
            let (window, _) = self.windows.get(&tile.id)?;
            Some(window.process.clone())
        });
        let mut names: Vec<String> = names.collect();
        names.sort();
        names.dedup();
        names
    }

    /// Who should receive the focus after the last change, asked once.
    pub fn take_focus_wish(&mut self) -> Option<FocusWish> {
        self.wish.take()
    }

    /// Untiled windows that have to move to another monitor, asked once. It is
    /// an order of the user, so nobody undoes it later.
    pub fn relocations(&mut self) -> Vec<Relocation> {
        let arranged = self.arranged();
        let mut moves = Vec::new();
        for id in std::mem::take(&mut self.followers) {
            let Some(tile) = self.tiles.iter().find(|tile| tile.id == id) else {
                continue;
            };
            let Some(target) = self.monitor_showing(tile.space).cloned() else {
                continue;
            };
            let Some((window, _)) = self.windows.get_mut(&id) else {
                continue;
            };
            let Some(source) = self.monitors.iter().find(|m| m.id == window.monitor) else {
                continue;
            };
            let settled = source.id == target.id || window.minimized || window.fullscreen;
            if settled || arranged.contains(&id) {
                continue;
            }
            let (from, to, old) = (source.work_area, target.work_area, window.frame);
            let (width, height) = (old.width.min(to.width), old.height.min(to.height));
            let frame = Rect {
                x: to.x + (old.x - from.x).clamp(0, to.width - width),
                y: to.y + (old.y - from.y).clamp(0, to.height - height),
                width,
                height,
            };
            window.monitor = target.id;
            window.frame = frame;
            moves.push(Relocation {
                id,
                frame,
                maximized: window.maximized,
            });
        }
        moves
    }

    /// What to remember for the next run.
    pub fn workspace_state(&self) -> WorkspaceState {
        let shown = self.shown.iter();
        let tiles = self.tiles.iter();
        WorkspaceState {
            shown: shown
                .map(|(name, space)| (name.clone(), number(*space)))
                .collect(),
            windows: tiles
                .map(|tile| (tile.id, tile.pid, number(tile.space)))
                .collect(),
        }
    }

    /// Continues where an earlier run left off, as far as it still applies.
    pub fn restore_workspaces(&mut self, state: &WorkspaceState) {
        // Workspaces that were in sight on a monitor that is not here now.
        let mut lost = Vec::new();
        let mut shown = BTreeMap::new();
        for (name, number) in &state.shown {
            let Some(space) = self.space(*number) else {
                continue;
            };
            let connected = self.monitors.iter().any(|monitor| monitor.name == *name);
            if connected && !shown.values().any(|other| *other == space) {
                self.spaces[space].monitor = Some(name.clone());
                shown.insert(name.clone(), space);
            } else {
                lost.push(space);
            }
        }
        // Monitors that were not there then get whatever is left.
        self.shown = shown;
        self.assign_monitors();
        for index in 0..self.tiles.len() {
            let Tile { id, pid, .. } = self.tiles[index];
            let mut known = state.windows.iter();
            let space = known
                .find(|(other, process, _)| (*other, *process) == (id, pid))
                .and_then(|(_, _, number)| self.space(*number))
                .filter(|space| !lost.contains(space) || self.is_shown(*space));
            let window = self.windows.get(&id).map(|(window, _)| window);
            // Windows opened since then stay in sight.
            let space = space
                .or_else(|| self.assigned_to(window?))
                .or_else(|| Some(self.shown_at(window?.monitor)));
            if let Some(space) = space {
                self.tiles[index].space = space;
            }
        }
        self.refresh_focus();
    }

    fn space(&self, number: u8) -> Option<usize> {
        (1..=WORKSPACES)
            .contains(&number)
            .then(|| usize::from(number) - 1)
    }

    fn is_shown(&self, space: usize) -> bool {
        self.shown.values().any(|shown| *shown == space)
    }

    /// Workspace on a monitor, or the one in use if the monitor is unknown.
    fn shown_at(&self, monitor: MonitorId) -> usize {
        self.monitors
            .iter()
            .find(|other| other.id == monitor)
            .and_then(|monitor| self.shown.get(&monitor.name).copied())
            .unwrap_or_else(|| self.current_space())
    }

    fn current_space(&self) -> usize {
        self.current_monitor()
            .and_then(|monitor| self.shown.get(&monitor.name).copied())
            .unwrap_or(0)
    }

    fn monitor_showing(&self, space: usize) -> Option<&Monitor> {
        self.monitors
            .iter()
            .find(|monitor| self.shown.get(&monitor.name) == Some(&space))
    }

    fn show_space(&mut self, space: usize) {
        self.settle_positions();
        // Another chance: the reason may be gone.
        self.tiles.iter_mut().for_each(|tile| tile.stuck = false);
        let connected = |name: &Option<String>| {
            let mut monitors = self.monitors.iter();
            name.clone()
                .filter(|name| monitors.any(|monitor| monitor.name == *name))
        };
        let used = self.tiles.iter().any(|tile| tile.space == space);
        let Space {
            preset, monitor, ..
        } = &self.spaces[space];
        let target = self
            .monitor_showing(space)
            .map(|monitor| monitor.name.clone())
            .or_else(|| connected(&preset.monitor))
            .or_else(|| connected(monitor).filter(|_| used))
            .or_else(|| self.current_monitor().map(|monitor| monitor.name.clone()));
        let Some(target) = target else { return };
        self.shown.insert(target.clone(), space);
        self.spaces[space].monitor = Some(target.clone());
        self.in_use = Some(target);
        let members = self.tiles.iter().filter(|tile| tile.space == space);
        self.followers.extend(members.map(|tile| tile.id));
        let wish = self.focus_in(space);
        if self.focused.map(FocusWish::Window) != Some(wish) {
            self.wish = Some(wish);
        }
    }

    fn focus_in(&self, space: usize) -> FocusWish {
        let able = |id: WindowId| {
            let present = |tile: &Tile| tile.id == id && tile.space == space;
            self.tiles.iter().any(present)
                && self
                    .windows
                    .get(&id)
                    .is_some_and(|(window, _)| !window.minimized)
        };
        let last = self.spaces[space].last_focus.filter(|id| able(*id));
        last.or_else(|| self.tiles.iter().map(|tile| tile.id).find(|id| able(*id)))
            .map_or(FocusWish::Desktop, FocusWish::Window)
    }

    /// Moves a window to a workspace, with the windows that depend on it.
    fn send(&mut self, id: WindowId, space: usize) {
        let root = |mut id: WindowId| {
            // Bounded: nothing forbids a loop of owners.
            for _ in 0..8 {
                match self.windows.get(&id).and_then(|(window, _)| window.owner) {
                    Some(owner) if self.tiles.iter().any(|tile| tile.id == owner) => id = owner,
                    _ => break,
                }
            }
            id
        };
        let family = root(id);
        let (mut sent, mut rest): (Vec<Tile>, Vec<Tile>) =
            self.tiles.iter().partition(|tile| root(tile.id) == family);
        for tile in &mut sent {
            tile.space = space;
            tile.main = false;
            self.followers.push(tile.id);
        }
        // New in its workspace, so last in its layout.
        rest.extend(sent);
        self.tiles = rest;
    }

    /// A window that Rheo was hiding came back by itself: the application or
    /// the user wants it, so it stays where the user is.
    fn summon(&mut self, id: WindowId) {
        let since = self.veiled.get(&id);
        if since.is_some_and(|since| since.elapsed() >= OBEY_WAIT) {
            self.send(id, self.current_space());
        }
    }

    /// A window moved to another monitor joins the workspace there.
    fn adopt_position(&mut self, id: WindowId) {
        let Some((window, _)) = self.windows.get(&id) else {
            return;
        };
        let known = self.monitors.iter().any(|m| m.id == window.monitor);
        let space = self.shown_at(window.monitor);
        let minimized = window.minimized;
        let Some(tile) = self.tiles.iter().position(|tile| tile.id == id) else {
            return;
        };
        if known && !minimized && self.is_shown(self.tiles[tile].space) {
            self.tiles[tile].space = space;
        }
    }

    /// Untiled windows go where they please, and not every way of moving them
    /// raises an event. Their position counts before a change of workspace.
    fn settle_positions(&mut self) {
        let arranged = self.arranged();
        for id in self.tiles.iter().map(|tile| tile.id).collect::<Vec<_>>() {
            if !arranged.contains(&id) && !self.veiled.contains_key(&id) && self.refresh(id) {
                self.adopt_position(id);
            }
        }
    }

    /// Windows whose place is decided by a layout now.
    fn arranged(&self) -> Vec<WindowId> {
        if !self.is_tiling() {
            return Vec::new();
        }
        let arrangement = self.arrangement().into_iter();
        arrangement.map(|(tile, _)| tile.id).collect()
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
        let free = self.floating_monitors();
        let free: Vec<usize> = free.map(|monitor| self.shown_at(monitor)).collect();
        let loose = self
            .tiles
            .iter()
            .filter(|tile| tile.floating || free.contains(&tile.space))
            .filter(|tile| self.drag.is_none_or(|drag| drag.id != tile.id));
        loose.map(|tile| tile.id).collect()
    }

    /// Windows that the user has just left somewhere that no layout decides, so
    /// there is nothing to return them to.
    pub fn take_settled(&mut self) -> Vec<WindowId> {
        std::mem::take(&mut self.settled)
    }

    /// Space of the monitor that shows the workspace of a window.
    pub fn area_of(&self, id: WindowId) -> Option<Rect> {
        let tile = self.tiles.iter().find(|tile| tile.id == id)?;
        self.monitor_showing(tile.space)
            .map(|monitor| monitor.work_area)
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
        let Some(monitor) = self.monitor_showing(tile.space) else {
            return false;
        };
        let step = axis.length(monitor.work_area) / 20;
        let size = axis.length(frame) + if grow { step } else { -step };
        self.resize(tile.id, axis, size);
        self.arrangement()
            .iter()
            .any(|(other, new)| other.id == tile.id && *new != frame)
    }

    /// Gives every window of the workspace in use its default share.
    pub fn reset_sizes(&mut self) {
        let space = self.current_space();
        for tile in self.tiles.iter_mut().filter(|tile| tile.space == space) {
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
                    !matches!(disposition, Disposition::Ignore(_))
                        && !window.minimized
                        && !self.veiled.contains_key(&window.id)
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
                        .any(|(tile, _)| tile.space == self.shown_at(monitor.id))
            })
            .collect();
        let places = arrangement
            .iter()
            .map(|(_, frame)| *frame)
            .chain(empty.iter().map(|monitor| monitor.work_area));
        let Some(target) = neighbor(origin, places, direction) else {
            return false;
        };
        if target < arrangement.len() {
            let (other, place) = arrangement[target];
            let crosses =
                other.space == tile.space && self.main_side(other.id) != self.main_side(tile.id);
            if crosses {
                let middle = |rect: Rect| rect.y + rect.height / 2;
                self.join(tile.id, other.id, middle(origin) > middle(place));
            } else if let Some(to) = self.tiles.iter().position(|tile| tile.id == other.id) {
                self.swap(from, to);
            }
        } else {
            let monitor = empty[target - arrangement.len()].id;
            self.tiles[from].space = self.shown_at(monitor);
        }
        true
    }

    /// Exchanges two windows; each takes the other's workspace, position and
    /// share of the space.
    fn swap(&mut self, a: usize, b: usize) {
        self.tiles.swap(a, b);
        let (first, second) = (self.tiles[a], self.tiles[b]);
        for (index, place) in [(a, second), (b, first)] {
            let tile = &mut self.tiles[index];
            tile.space = place.space;
            tile.main = place.main;
            tile.slot.weight_x = place.slot.weight_x;
            tile.slot.weight_y = place.slot.weight_y;
        }
    }

    /// Whether a window is in the main side of the master-stack layout. `None`
    /// in the other layouts, which have no sides.
    fn main_side(&self, id: WindowId) -> Option<bool> {
        let arrangement = self.arrangement();
        let (tile, place) = arrangement.iter().find(|(tile, _)| tile.id == id)?;
        let monitor = self.monitor_showing(tile.space)?;
        if self.layout_of(monitor) != Layout::MasterStack {
            return None;
        }
        let first = arrangement
            .iter()
            .find(|(other, _)| other.space == tile.space);
        first.map(|(_, main)| main.x == place.x)
    }

    /// Puts a window next to another one, on the same side, and the rest make
    /// room. If that would leave a side empty, or the layout has no sides, they
    /// exchange places. Returns whether anything changed.
    fn join(&mut self, id: WindowId, other: WindowId, after: bool) -> bool {
        let find = |tiles: &[Tile], id| tiles.iter().position(|tile| tile.id == id);
        let (Some(from), Some(to)) = (find(&self.tiles, id), find(&self.tiles, other)) else {
            return false;
        };
        let space = self.tiles[to].space;
        let before: Vec<(WindowId, u32, Option<bool>)> = self
            .arrangement()
            .iter()
            .filter(|(tile, _)| tile.space == space)
            .map(|(tile, _)| (tile.id, tile.slot.weight_x, self.main_side(tile.id)))
            .collect();
        let side = |id| before.iter().find(|entry| entry.0 == id).and_then(|e| e.2);
        let (Some(own), Some(theirs)) = (side(id), side(other)) else {
            self.swap(from, to);
            return true;
        };
        let alone = before.iter().filter(|entry| entry.2 == Some(own)).count() == 1;
        if own != theirs && alone {
            self.swap(from, to);
            return true;
        }
        for (id, _, main) in &before {
            if let Some(tile) = self.tiles.iter_mut().find(|tile| tile.id == *id) {
                tile.main = *main == Some(true);
            }
        }
        let mut tile = self.tiles.remove(from);
        tile.main = theirs;
        let to = find(&self.tiles, other).unwrap_or(0);
        self.tiles.insert(to + usize::from(after), tile);
        // The width belongs to the place and the height to whoever arrives.
        let order = self.monitor_showing(space).map(|monitor| monitor.id);
        let order = order.map(|id| self.members(id)).unwrap_or_default();
        if own == theirs
            && order
                .iter()
                .zip(&before)
                .all(|(tile, old)| tile.id == old.0)
        {
            return false;
        }
        for (member, (_, weight, _)) in order.iter().zip(&before) {
            if let Some(tile) = self.tiles.iter_mut().find(|tile| tile.id == member.id) {
                tile.slot.weight_x = *weight;
                if tile.id == id {
                    tile.slot.weight_y = DEFAULT_WEIGHT;
                }
            }
        }
        true
    }

    /// The user took hold of a window or one of its edges.
    fn grab(&mut self, id: WindowId) {
        self.refresh(id);
        self.drag = self.windows.get(&id).map(|(window, _)| Drag {
            id,
            start: window.frame,
            // It leaves that state, and that size, as soon as it moves.
            moving: window.maximized,
            by_mouse: false,
        });
    }

    /// The rest make room for the window that the user is holding. Returns
    /// whether any of them has to move.
    fn drag_over(&mut self, id: WindowId) -> bool {
        self.refresh(id);
        let Some((window, _)) = self.windows.get(&id) else {
            return false;
        };
        let (frame, dpi) = (window.frame, self.scale_at(window.monitor));
        let cursor = self.platform.cursor();
        let Some(drag) = self.drag.as_mut().filter(|drag| drag.id == id) else {
            return false;
        };
        let same = |a: i32, b: i32| (a - b).abs() <= 2;
        drag.moving |= same(frame.width, drag.start.width)
            && same(frame.height, drag.start.height)
            && (frame.x, frame.y) != (drag.start.x, drag.start.y);
        if !drag.moving {
            return false;
        }
        let held = |(x, y): &(i32, i32)| {
            (frame.x..frame.right()).contains(x)
                && (frame.y..frame.y + HANDLE_HEIGHT * dpi / 96).contains(y)
        };
        drag.by_mouse |= cursor.as_ref().is_some_and(held);
        let point = cursor.filter(|_| drag.by_mouse);
        self.put_under(id, point.unwrap_or_else(|| center(frame)), true)
    }

    /// The user let go of a window or one of its edges.
    fn drop_window(&mut self, id: WindowId) {
        let drag = self.drag.take().filter(|drag| drag.id == id);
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
        let Some(tile) = self.tiles.iter().find(|tile| tile.id == id) else {
            return;
        };
        let arranged = self.arranged().contains(&id);
        if !arranged {
            self.adopt_position(id);
            // It stays where the user left it.
            self.settled.push(id);
            return;
        }
        // Dropped at an edge of the screen, Windows also changes its size.
        let moving = drag.is_some_and(|drag| drag.moving);
        if !moving && tile.space == self.shown_at(monitor) {
            let Some(before) = before else { return };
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
        }
        let cursor = self.platform.cursor();
        let point = cursor.filter(|_| drag.is_some_and(|drag| drag.by_mouse));
        self.put_under(id, point.unwrap_or_else(|| center(frame)), false);
        if !self.arranged().contains(&id) {
            self.settled.push(id);
        }
    }

    /// Gives a tiled window the place at `point`. While the user still holds
    /// it, only if that place ends up under `point`: otherwise the next move of
    /// the mouse would undo it, over and over.
    fn put_under(&mut self, id: WindowId, point: (i32, i32), held: bool) -> bool {
        let (x, y) = point;
        let inside = |rect: Rect| {
            (rect.x..rect.right()).contains(&x) && (rect.y..rect.bottom()).contains(&y)
        };
        let Some(index) = self.tiles.iter().position(|tile| tile.id == id) else {
            return false;
        };
        let arrangement = self.arrangement();
        let Some((_, own)) = arrangement.iter().find(|(tile, _)| tile.id == id) else {
            return false;
        };
        if inside(*own) {
            return false;
        }
        let Some(monitor) = self.monitors.iter().find(|m| inside(m.bounds)) else {
            return false;
        };
        let space = self.shown_at(monitor.id);
        let saved = self.tiles.clone();
        let mut changed = self.tiles[index].space != space;
        if changed {
            self.tiles[index].space = space;
            self.tiles[index].main = false;
        }
        let under = arrangement
            .iter()
            .find(|(tile, place)| tile.id != id && inside(*place) && place != own);
        if let Some((other, place)) = under {
            changed |= self.join(id, other.id, y > center(*place).1);
        }
        if held && changed {
            let arrangement = self.arrangement();
            let own = arrangement.iter().find(|(tile, _)| tile.id == id);
            // In a monitor that Rheo does not arrange there is no place.
            if own.is_some_and(|(_, place)| !inside(*place)) {
                self.tiles = saved;
                return false;
            }
        }
        changed
    }

    fn scale_at(&self, monitor: MonitorId) -> i32 {
        let found = self.monitors.iter().find(|other| other.id == monitor);
        found.map_or(96, |monitor| monitor.dpi as i32)
    }

    /// Changes shares so that a tile measures `size` along `axis`.
    fn resize(&mut self, id: WindowId, axis: Axis, size: i32) {
        let Some(tile) = self.tiles.iter().find(|tile| tile.id == id) else {
            return;
        };
        let Some(monitor) = self.monitor_showing(tile.space) else {
            return;
        };
        let tiles = self.members(monitor.id);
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
            self.main_of(&tiles),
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

    /// Windows that share one place, as in monocle or when they do not all fit,
    /// have the same frame, so directions follow the order instead. Returns an
    /// index into `tiles`.
    fn beside_in_stack(&self, direction: Direction) -> Option<usize> {
        if !self.is_tiling() {
            return None;
        }
        let arrangement = self.arrangement();
        let (_, place) = arrangement
            .iter()
            .find(|(tile, _)| Some(tile.id) == self.focused)?;
        let here = arrangement.iter().filter(|(_, frame)| frame == place);
        let stack: Vec<Tile> = here.map(|(tile, _)| *tile).collect();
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
        let space = self.shown_at(monitor);
        let present = |tile: &&Tile| {
            tile.space == space
                && !tile.floating
                && !tile.denied
                && self
                    .windows
                    .get(&tile.id)
                    .is_some_and(|(window, disposition)| {
                        *disposition == Disposition::Tile && !window.minimized
                    })
        };
        let mut members: Vec<Tile> = self.tiles.iter().filter(present).copied().collect();
        let layout = self.monitors.iter().find(|other| other.id == monitor);
        if layout.is_some_and(|monitor| self.layout_of(monitor) == Layout::MasterStack) {
            members.sort_by_key(|tile| !tile.main);
        }
        members
    }

    fn main_of(&self, members: &[Tile]) -> Main {
        Main {
            count: members.iter().filter(|tile| tile.main).count().max(1),
            percent: self.tiling.master_percent,
        }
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
                    self.main_of(&tiles),
                );
                tiles.into_iter().zip(frames)
            })
            .collect()
    }

    /// Looks at a window again. Returns whether it can be seen.
    fn refresh(&mut self, id: WindowId) -> bool {
        if let Some(window) = self.platform.inspect(id) {
            self.arriving.remove(&id);
            self.track(window);
            return true;
        }
        let pid = self.windows.get(&id).map(|(window, _)| window.pid);
        if !pid.is_some_and(|pid| self.is_unseen(id, pid)) {
            self.windows.remove(&id);
            self.veiled.remove(&id);
            self.arriving.remove(&id);
            self.tiles.retain(|tile| tile.id != id);
            self.drag = self.drag.filter(|drag| drag.id != id);
        }
        false
    }

    /// Whether a window that cannot be seen is out of sight because of Rheo.
    fn is_unseen(&self, id: WindowId, pid: u32) -> bool {
        let on_its_way = |since: &Instant| since.elapsed() < OBEY_WAIT * 4;
        (self.veiled.contains_key(&id) || self.arriving.get(&id).is_some_and(on_its_way))
            && self.platform.exists(id, pid)
    }

    fn refresh_focus(&mut self) {
        self.focused = self.platform.foreground();
        // Some windows become eligible without any other event, so the focused
        // one is always re-inspected.
        let Some(id) = self.focused else { return };
        self.refresh(id);
        if let Some(space) = self.tiles.iter().find(|t| t.id == id).map(|t| t.space) {
            if let Some(name) = self.monitor_showing(space).map(|m| m.name.clone()) {
                self.in_use = Some(name);
                self.spaces[space].last_focus = Some(id);
            }
        } else if let Some((window, _)) = self.windows.get(&id)
            // The wallpaper covers every monitor and belongs to none.
            && !window.system_surface
            && let Some(monitor) = self.monitors.iter().find(|m| m.id == window.monitor)
        {
            self.in_use = Some(monitor.name.clone());
        }
    }

    fn track(&mut self, window: WindowSnapshot) {
        let disposition = self.rules.classify(&window);
        let (id, pid) = (window.id, window.pid);
        if self.tiles.iter().any(|t| t.id == id && t.pid != pid) {
            self.tiles.retain(|tile| tile.id != id);
            self.veiled.remove(&id);
        }
        let managed = !matches!(disposition, Disposition::Ignore(_));
        if managed && !self.tiles.iter().any(|tile| tile.id == id) {
            let space = self.home_for(&window);
            // If only windows of the main side are left, the last one fills the
            // other, and stays there when somebody arrives.
            let mut present: Vec<&mut Tile> = self
                .tiles
                .iter_mut()
                .filter(|tile| tile.space == space)
                .collect();
            if present.len() > 1
                && present.iter().all(|tile| tile.main)
                && let Some(last) = present.last_mut()
            {
                last.main = false;
            }
            self.tiles.push(Tile {
                id,
                pid,
                space,
                stuck: false,
                unreachable: false,
                main: false,
                floating: false,
                denied: false,
                slot: Slot::default(),
                measured: false,
                silences: 0,
            });
        }
        self.windows.insert(id, (window, disposition));
    }

    /// Workspace where a new window belongs.
    fn home_for(&mut self, window: &WindowSnapshot) -> usize {
        let mut tiles = self.tiles.iter();
        if let Some(owner) = window
            .owner
            .and_then(|owner| tiles.find(|tile| tile.id == owner))
            && self.is_shown(owner.space)
        {
            return owner.space;
        }
        match self.assigned_to(window) {
            Some(space) if self.mode == Mode::Compatible => {
                if !self.is_shown(space) {
                    self.opened = Some(space);
                    self.spaces[space].last_focus = Some(window.id);
                }
                space
            }
            _ => self.shown_at(window.monitor),
        }
    }

    /// Workspace that the configuration gives to an application.
    fn assigned_to(&self, window: &WindowSnapshot) -> Option<usize> {
        // Dialogs stay where they appear: hidden, nobody would answer them.
        if window.owner.is_some() {
            return None;
        }
        let process = window.process.to_lowercase();
        self.spaces.iter().position(|space| {
            let mut apps = space.preset.apps.iter();
            apps.any(|app| app.to_lowercase() == process)
        })
    }
}

fn center(rect: Rect) -> (i32, i32) {
    (rect.x + rect.width / 2, rect.y + rect.height / 2)
}

/// Workspaces are numbered from 1 outside of the engine.
fn number(space: usize) -> u8 {
    u8::try_from(space + 1).unwrap_or(u8::MAX)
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
        hidden: Vec<WindowSnapshot>,
        monitors: Vec<Monitor>,
        foreground: Option<WindowId>,
        cursor: Option<(i32, i32)>,
        min_sizes: BTreeMap<WindowId, (i32, i32)>,
        /// Windows whose application does not answer, and times it was asked.
        busy: Vec<WindowId>,
        questions: u32,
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
        fn exists(&self, id: WindowId, pid: u32) -> bool {
            let desktop = self.0.borrow();
            let mut all = desktop.windows.iter().chain(&desktop.hidden);
            all.any(|window| window.id == id && window.pid == pid)
        }
        fn monitors(&self) -> Vec<Monitor> {
            self.0.borrow().monitors.clone()
        }
        fn foreground(&self) -> Option<WindowId> {
            self.0.borrow().foreground
        }
        fn cursor(&self) -> Option<(i32, i32)> {
            self.0.borrow().cursor
        }
        fn min_size(&self, id: WindowId) -> Option<(i32, i32)> {
            let mut desktop = self.0.borrow_mut();
            if desktop.busy.contains(&id) {
                desktop.questions += 1;
                return None;
            }
            Some(desktop.min_sizes.get(&id).copied().unwrap_or_default())
        }
    }

    fn start(windows: Vec<WindowSnapshot>) -> (Fake, Engine<Fake>) {
        let fake = Fake::default();
        fake.0.borrow_mut().windows = windows;
        let engine = Engine::new(
            fake.clone(),
            Rules::default(),
            TILING,
            BTreeMap::new(),
            Mode::Compatible,
        );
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
        fake.0.borrow_mut().windows[0].owner = Some(WindowId(99));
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
        let engine = Engine::new(
            fake.clone(),
            Rules::default(),
            tiling,
            BTreeMap::new(),
            Mode::Compatible,
        );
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
    fn nobody_insists_on_a_window_out_of_reach() {
        let (_, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 1)]);
        assert!(engine.out_of_reach().is_empty());
        engine.show_workspace(3);
        assert_eq!(engine.veil().hide.len(), 2);
        engine.give_up(WindowId(1));
        assert_eq!(engine.out_of_reach().len(), 1);
        engine.show_workspace(1);
        assert_eq!(engine.veil().show, [WindowId(2)]);
        // Unlike one that could not be hidden for another reason.
        engine.show_workspace(3);
        assert_eq!(engine.veil().hide, [WindowId(2)]);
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
        change(&fake, 1, |w| w.owner = Some(WindowId(99)));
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
    fn arrows_visit_every_window_that_shares_a_place() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 1), (3, 1), (4, 2)]);
        for id in [1, 2, 3] {
            let mut desktop = fake.0.borrow_mut();
            desktop.min_sizes.insert(WindowId(id), (400, 400));
        }
        assert_eq!(
            settle(&fake, &mut engine),
            [(1, 0, 500), (2, 500, 500), (3, 500, 500), (4, 1000, 1000)]
        );
        for next in [2, 3, 4] {
            assert_eq!(engine.focus_target(Direction::Right), Some(WindowId(next)));
            focus(&fake, &mut engine, next);
        }
        focus(&fake, &mut engine, 3);
        assert_eq!(engine.focus_target(Direction::Left), Some(WindowId(2)));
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
        let before = engine.tiling().clone();
        let after = Tiling {
            gap: 8,
            ..before.clone()
        };
        engine.reconfigure(&before, after);
        engine.handle(PlatformEvent::DesktopChanged);
        assert_eq!(settle(&fake, &mut engine), [(1, 16, 968)]);
    }

    #[test]
    fn a_new_configuration_keeps_what_the_user_chose_since() {
        let (_, mut engine) = tiled(Layout::Columns, &[(1, 1)]);
        let before = engine.tiling().clone();
        engine.set_enabled(false);
        engine.set_layout(Layout::Grid, false);
        let monitor = engine.monitors()[0].clone();
        let wider = Tiling {
            gap: 20,
            ..before.clone()
        };
        engine.reconfigure(&before, wider.clone());
        assert_eq!((engine.tiling().enabled, engine.tiling().gap), (false, 20));
        assert_eq!(engine.layout_of(&monitor), Layout::Grid);
        let rows = Tiling {
            layout: Layout::Rows,
            ..wider.clone()
        };
        engine.reconfigure(&wider, rows);
        assert_eq!(engine.layout_of(&monitor), Layout::Rows);
        assert!(!engine.tiling().enabled);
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
    fn a_busy_application_is_asked_again_but_not_forever() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 1)]);
        fake.0.borrow_mut().min_sizes.insert(WindowId(2), (700, 0));
        fake.0.borrow_mut().busy = vec![WindowId(1), WindowId(2)];
        assert_eq!(settle(&fake, &mut engine), [(1, 0, 500), (2, 500, 500)]);
        fake.0.borrow_mut().busy = vec![WindowId(1)];
        assert_eq!(settle(&fake, &mut engine), [(1, 0, 300), (2, 300, 700)]);
        for _ in 0..10 {
            settle(&fake, &mut engine);
        }
        assert!(fake.0.borrow().questions <= 2 * u32::from(MAX_SILENCES));
    }

    #[test]
    fn a_window_dropped_where_no_layout_decides_stays_there() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 1), (3, 2)]);
        settle(&fake, &mut engine);
        focus(&fake, &mut engine, 3);
        engine.set_layout(Layout::Floating, false);
        assert!(engine.take_settled().is_empty());
        let there = Rect {
            x: 1200,
            y: 100,
            width: 500,
            height: 800,
        };
        change(&fake, 1, |window| window.monitor = MonitorId(2));
        drag(&fake, &mut engine, 1, there);
        assert_eq!(engine.take_settled(), [WindowId(1)]);
        assert_eq!(engine.area_of(WindowId(1)), engine.area_of(WindowId(3)));
        assert_ne!(engine.area_of(WindowId(1)), engine.area_of(WindowId(2)));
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

    /// Places as `(id, x, y, height)` on the first monitor.
    fn places(engine: &Engine<Fake>) -> Vec<(isize, i32, i32, i32)> {
        let mut all: Vec<_> = engine
            .arrangement()
            .iter()
            .filter(|(_, frame)| frame.x < 1000)
            .map(|(tile, frame)| (tile.id.0, frame.x, frame.y, frame.height))
            .collect();
        all.sort_by_key(|(_, x, y, _)| (*x, *y));
        all
    }

    /// Holds a window by the middle of its title and takes it to a point.
    fn hold(fake: &Fake, engine: &mut Engine<Fake>, id: isize, (x, y): (i32, i32)) -> bool {
        fake.0.borrow_mut().cursor = Some((x, y));
        change(fake, id, |window| {
            window.frame.x = x - window.frame.width / 2;
            window.frame.y = y - 10;
        });
        engine.handle(PlatformEvent::WindowDragging(WindowId(id)))
    }

    #[test]
    fn a_window_taken_to_the_other_side_joins_it_while_it_is_held() {
        let windows = [(1, 1), (2, 1), (3, 1), (4, 1)];
        let (fake, mut engine) = tiled(Layout::MasterStack, &windows);
        settle(&fake, &mut engine);
        engine.handle(PlatformEvent::WindowGrabbed(WindowId(4)));
        assert!(!hold(&fake, &mut engine, 4, (700, 500)), "its own place");
        assert!(hold(&fake, &mut engine, 4, (200, 450)));
        let two_and_two = [
            (1, 0, 0, 300),
            (4, 0, 300, 300),
            (2, 500, 0, 300),
            (3, 500, 300, 300),
        ];
        assert_eq!(places(&engine), two_and_two);
        // The others move at once; the one in the hand, when it is dropped.
        let moved: Vec<isize> = settle(&fake, &mut engine).iter().map(|w| w.0).collect();
        assert_eq!(moved, [1, 2, 3]);
        assert!(!hold(&fake, &mut engine, 4, (210, 440)), "already there");
        engine.handle(PlatformEvent::WindowDragged(WindowId(4)));
        assert_eq!(settle(&fake, &mut engine), [(4, 0, 500)]);

        // Above the other one, and back to the right.
        engine.handle(PlatformEvent::WindowGrabbed(WindowId(4)));
        assert!(hold(&fake, &mut engine, 4, (200, 100)));
        assert_eq!(places(&engine)[..2], [(4, 0, 0, 300), (1, 0, 300, 300)]);
        assert!(hold(&fake, &mut engine, 4, (700, 590)));
        engine.handle(PlatformEvent::WindowDragged(WindowId(4)));
        let one_and_three = [
            (1, 0, 0, 600),
            (2, 500, 0, 200),
            (3, 500, 200, 200),
            (4, 500, 400, 200),
        ];
        assert_eq!(places(&engine), one_and_three);
    }

    #[test]
    fn no_side_is_ever_left_empty() {
        let (fake, mut engine) = tiled(Layout::MasterStack, &[(1, 1), (2, 1), (3, 1)]);
        settle(&fake, &mut engine);
        engine.handle(PlatformEvent::WindowGrabbed(WindowId(1)));
        assert!(hold(&fake, &mut engine, 1, (700, 100)));
        engine.handle(PlatformEvent::WindowDragged(WindowId(1)));
        let swapped = [(2, 0, 0, 600), (1, 500, 0, 300), (3, 500, 300, 300)];
        assert_eq!(places(&engine), swapped);
    }

    #[test]
    fn a_window_snapped_by_windows_when_dropped_was_moved_not_resized() {
        let (fake, mut engine) = tiled(Layout::MasterStack, &[(1, 1), (2, 1), (3, 1)]);
        settle(&fake, &mut engine);
        engine.handle(PlatformEvent::WindowGrabbed(WindowId(3)));
        hold(&fake, &mut engine, 3, (1, 500));
        drag(&fake, &mut engine, 3, Rect::from_edges(0, 0, 480, 590));
        let joined = [(1, 0, 0, 300), (3, 0, 300, 300), (2, 500, 0, 600)];
        assert_eq!(places(&engine), joined);
        // The width of each side has not changed.
        assert_eq!(engine.arrangement()[0].1.width, 500);
    }

    #[test]
    fn sides_survive_windows_that_come_and_go() {
        let windows = [(1, 1), (2, 1), (3, 1), (4, 1)];
        let (fake, mut engine) = tiled(Layout::MasterStack, &windows);
        settle(&fake, &mut engine);
        focus(&fake, &mut engine, 4);
        assert!(engine.move_focused(Direction::Left));
        assert_eq!(places(&engine)[..2], [(1, 0, 0, 300), (4, 0, 300, 300)]);
        for id in [2, 3] {
            fake.0.borrow_mut().windows.retain(|w| w.id.0 != id);
            engine.handle(PlatformEvent::WindowChanged(WindowId(id)));
        }
        assert_eq!(places(&engine), [(1, 0, 0, 600), (4, 500, 0, 600)]);
        fake.0.borrow_mut().windows.push(WindowSnapshot::sample(5));
        engine.handle(PlatformEvent::WindowChanged(WindowId(5)));
        let after = [(1, 0, 0, 600), (4, 500, 0, 300), (5, 500, 300, 300)];
        assert_eq!(places(&engine), after);
    }

    #[test]
    fn a_window_held_over_another_monitor_joins_it() {
        let (fake, mut engine) = tiled(Layout::MasterStack, &[(1, 1), (2, 1), (3, 2)]);
        settle(&fake, &mut engine);
        engine.handle(PlatformEvent::WindowGrabbed(WindowId(2)));
        assert!(hold(&fake, &mut engine, 2, (1700, 100)));
        change(&fake, 2, |w| w.monitor = MonitorId(2));
        engine.handle(PlatformEvent::WindowDragged(WindowId(2)));
        assert_eq!(places(&engine), [(1, 0, 0, 600)]);
        assert_eq!(engine.workspace_of(WindowId(2)), Some((2, false)));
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

    /// Carries out hiding and showing on the fake desktop, as Windows would.
    fn unveil(fake: &Fake, engine: &mut Engine<Fake>) -> (Vec<isize>, Vec<isize>) {
        let Veil { show, hide } = engine.veil();
        let mut desktop = fake.0.borrow_mut();
        let Desktop {
            windows, hidden, ..
        } = &mut *desktop;
        windows.extend(hidden.extract_if(.., |w| show.contains(&w.id)));
        hidden.extend(windows.extract_if(.., |w| hide.contains(&w.id)));
        drop(desktop);
        let ids = |list: Vec<WindowId>| list.iter().map(|id| id.0).collect();
        for id in show.iter().chain(&hide) {
            engine.handle(PlatformEvent::WindowChanged(*id));
        }
        (ids(show), ids(hide))
    }

    /// As if the last orders to hide had been given long ago.
    fn wait(engine: &mut Engine<Fake>) {
        for since in engine.veiled.values_mut() {
            *since = since.checked_sub(OBEY_WAIT).unwrap();
        }
    }

    fn spaces(engine: &Engine<Fake>) -> Vec<(isize, u8)> {
        let mut all: Vec<_> = engine
            .tiles
            .iter()
            .map(|tile| (tile.id.0, number(tile.space)))
            .collect();
        all.sort_unstable();
        all
    }

    fn with_presets(
        windows: &[(isize, isize)],
        presets: impl IntoIterator<Item = (u8, Preset)>,
    ) -> (Fake, Engine<Fake>) {
        let (fake, _) = tiled(Layout::Columns, windows);
        let tiling = Tiling {
            enabled: true,
            layout: Layout::Columns,
            ..TILING
        };
        let engine = Engine::new(
            fake.clone(),
            Rules::default(),
            tiling,
            presets.into_iter().collect(),
            Mode::Compatible,
        );
        (fake, engine)
    }

    #[test]
    fn switching_hides_one_workspace_and_shows_the_other() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 1), (3, 2)]);
        settle(&fake, &mut engine);
        assert_eq!(unveil(&fake, &mut engine), (vec![], vec![]));
        // Each monitor has its own: 1 and 2. The third takes the one in use.
        assert!(engine.show_workspace(3));
        assert_eq!(engine.take_focus_wish(), Some(FocusWish::Desktop));
        assert_eq!(unveil(&fake, &mut engine), (vec![], vec![1, 2]));
        assert_eq!(unveil(&fake, &mut engine), (vec![], vec![]));
        assert!(settle(&fake, &mut engine).is_empty());

        assert!(engine.show_workspace(1));
        assert_eq!(
            engine.take_focus_wish(),
            None,
            "window 1 never lost the focus here"
        );
        assert_eq!(unveil(&fake, &mut engine), (vec![1, 2], vec![]));
        assert_eq!(settle(&fake, &mut engine), [(1, 0, 500), (2, 500, 500)]);
        assert!(!engine.show_workspace(0) && !engine.show_workspace(10));
    }

    #[test]
    fn going_to_a_window_shows_its_workspace() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 1)]);
        settle(&fake, &mut engine);
        let wish = |engine: &mut Engine<_>| engine.take_focus_wish();
        let second = Some(FocusWish::Window(WindowId(2)));
        // In sight, only the focus changes.
        assert!(engine.go_to(WindowId(2)));
        assert_eq!(wish(&mut engine), second);
        assert_eq!(unveil(&fake, &mut engine), (vec![], vec![]));
        engine.show_workspace(3);
        unveil(&fake, &mut engine);
        // The one asked for, and not the last one used there.
        assert!(engine.go_to(WindowId(2)));
        assert_eq!(wish(&mut engine), second);
        assert_eq!(unveil(&fake, &mut engine), (vec![1, 2], vec![]));
        assert!(!engine.go_to(WindowId(9)));
        assert_eq!(wish(&mut engine), None);
    }

    #[test]
    fn a_workspace_in_sight_is_visited_where_it_is() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 2)]);
        engine.show_workspace(2);
        assert_eq!(
            engine.take_focus_wish(),
            Some(FocusWish::Window(WindowId(2)))
        );
        assert_eq!(unveil(&fake, &mut engine), (vec![], vec![]));
        assert!(engine.workspaces()[1].current);
    }

    #[test]
    fn hidden_windows_survive_a_resync_and_their_end_is_noticed() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 1)]);
        engine.show_workspace(3);
        unveil(&fake, &mut engine);
        engine.resync();
        assert_eq!(spaces(&engine), [(1, 1), (2, 1)]);
        fake.0.borrow_mut().hidden.remove(0);
        engine.handle(PlatformEvent::WindowChanged(WindowId(1)));
        assert_eq!(spaces(&engine), [(2, 1)]);
        fake.0.borrow_mut().hidden.clear();
        engine.resync();
        assert!(spaces(&engine).is_empty());
    }

    #[test]
    fn pausing_shows_everything() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 1)]);
        engine.show_workspace(3);
        unveil(&fake, &mut engine);
        engine.set_mode(Mode::Paused);
        assert_eq!(unveil(&fake, &mut engine), (vec![1, 2], vec![]));
        engine.set_mode(Mode::Compatible);
        assert_eq!(unveil(&fake, &mut engine), (vec![], vec![1, 2]));
    }

    #[test]
    fn workspaces_work_without_tiling() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 1)]);
        engine.set_enabled(false);
        assert!(engine.send_focused(3));
        assert_eq!(unveil(&fake, &mut engine), (vec![], vec![1]));
        engine.show_workspace(3);
        assert_eq!(unveil(&fake, &mut engine), (vec![1], vec![2]));
    }

    #[test]
    fn a_sent_window_takes_its_dialogs_along() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 1), (3, 1)]);
        change(&fake, 2, |w| w.owner = Some(WindowId(1)));
        engine.handle(PlatformEvent::WindowChanged(WindowId(2)));
        // Also when it is the dialog that has the focus.
        focus(&fake, &mut engine, 2);
        assert!(engine.send_focused(5));
        assert_eq!(
            engine.take_focus_wish(),
            Some(FocusWish::Window(WindowId(3)))
        );
        assert_eq!(unveil(&fake, &mut engine), (vec![], vec![1, 2]));
        assert_eq!(settle(&fake, &mut engine), [(3, 0, 1000)]);
    }

    #[test]
    fn next_visits_only_workspaces_with_hidden_windows() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 1), (3, 2)]);
        assert!(!engine.show_next_workspace(true));
        engine.send_focused(7);
        unveil(&fake, &mut engine);
        focus(&fake, &mut engine, 2);
        assert!(engine.show_next_workspace(true));
        assert_eq!(unveil(&fake, &mut engine), (vec![1], vec![2]));
        assert!(engine.show_next_workspace(true));
        assert_eq!(unveil(&fake, &mut engine), (vec![2], vec![1]));
        assert!(engine.show_next_workspace(false));
        assert_eq!(unveil(&fake, &mut engine), (vec![1], vec![2]));
    }

    #[test]
    fn a_window_that_comes_back_by_itself_stays_with_the_user() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 1)]);
        engine.show_workspace(3);
        unveil(&fake, &mut engine);
        let mut window = fake.0.borrow_mut().hidden.remove(0);
        window.frame.x = 0;
        fake.0.borrow_mut().windows.push(window);
        // At first it may only be slow to hide.
        engine.handle(PlatformEvent::WindowChanged(WindowId(1)));
        assert_eq!(spaces(&engine), [(1, 1), (2, 1)]);
        wait(&mut engine);
        engine.handle(PlatformEvent::WindowChanged(WindowId(1)));
        assert_eq!(spaces(&engine), [(1, 3), (2, 1)]);
        assert_eq!(engine.veil().show, [WindowId(1)]);
        assert_eq!(settle(&fake, &mut engine), [(1, 0, 1000)]);
    }

    #[test]
    fn a_window_that_cannot_be_hidden_stays_known() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 1)]);
        engine.show_workspace(3);
        assert_eq!(engine.veil().hide, [WindowId(1), WindowId(2)]);
        engine.reject_hiding(WindowId(1));
        assert_eq!(engine.veil(), Veil::default());
        assert_eq!(engine.workspace_of(WindowId(1)), Some((1, false)));
        assert_eq!(engine.workspace_of(WindowId(2)), Some((1, true)));
        drop(fake);
    }

    #[test]
    fn losing_a_monitor_leaves_nothing_out_of_reach() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 2), (3, 2)]);
        focus(&fake, &mut engine, 3);
        engine.send_focused(6);
        unveil(&fake, &mut engine);
        let gone = fake.0.borrow_mut().monitors.pop().unwrap();
        change(&fake, 2, |w| w.monitor = MonitorId(1));
        engine.handle(PlatformEvent::DesktopChanged);
        // What was in sight stays in sight; the hidden one waits for a visit.
        assert_eq!(unveil(&fake, &mut engine), (vec![], vec![]));
        assert_eq!(spaces(&engine), [(1, 1), (2, 1), (3, 6)]);
        assert_eq!(settle(&fake, &mut engine), [(1, 0, 500), (2, 500, 500)]);
        engine.show_workspace(6);
        assert_eq!(unveil(&fake, &mut engine), (vec![3], vec![1, 2]));
        assert_eq!(settle(&fake, &mut engine), [(3, 0, 1000)]);

        // It returns with a workspace of its own and nothing is duplicated.
        fake.0.borrow_mut().monitors.push(gone);
        engine.handle(PlatformEvent::DesktopChanged);
        let state = engine.workspace_state();
        assert_eq!(state.shown.len(), 2);
        assert_ne!(
            state.shown.values().next(),
            state.shown.values().next_back()
        );
    }

    #[test]
    fn with_no_monitor_at_all_nothing_is_hidden_or_forgotten() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 2)]);
        let monitors = std::mem::take(&mut fake.0.borrow_mut().monitors);
        engine.handle(PlatformEvent::DesktopChanged);
        assert_eq!(unveil(&fake, &mut engine), (vec![], vec![]));
        fake.0.borrow_mut().monitors = monitors;
        engine.handle(PlatformEvent::DesktopChanged);
        assert_eq!(unveil(&fake, &mut engine), (vec![], vec![]));
        assert_eq!(spaces(&engine), [(1, 1), (2, 2)]);
    }

    #[test]
    fn applications_open_in_their_workspace_and_it_is_shown() {
        let sample = WindowSnapshot::sample(1).process.to_uppercase();
        let preset = Preset {
            apps: vec![sample],
            layout: Some(Layout::Rows),
            ..Preset::default()
        };
        let (fake, mut engine) = with_presets(&[(1, 1), (2, 2)], [(4, preset)]);
        // Those already open go to their place without taking the user along.
        assert_eq!(unveil(&fake, &mut engine), (vec![], vec![1, 2]));
        assert!(engine.workspaces()[0].current);
        fake.0.borrow_mut().windows.push(WindowSnapshot::sample(3));
        engine.handle(PlatformEvent::WindowChanged(WindowId(3)));
        assert_eq!(unveil(&fake, &mut engine), (vec![1, 2], vec![]));
        let current = engine.current_monitor().unwrap();
        assert_eq!(engine.layout_of(current), Layout::Rows);

        // Dialogs stay in sight.
        engine.show_workspace(1);
        unveil(&fake, &mut engine);
        let mut dialog = WindowSnapshot::sample(5);
        dialog.owner = Some(WindowId(77));
        fake.0.borrow_mut().windows.push(dialog);
        engine.handle(PlatformEvent::WindowChanged(WindowId(5)));
        assert_eq!(unveil(&fake, &mut engine), (vec![], vec![]));
    }

    #[test]
    fn a_workspace_can_belong_to_a_monitor() {
        let name = |engine: &Engine<Fake>| engine.monitors()[1].name.clone();
        let (_, engine) = with_presets(&[], []);
        let preset = Preset {
            monitor: Some(name(&engine)),
            ..Preset::default()
        };
        let (_, mut engine) = with_presets(&[(1, 1)], [(8, preset)]);
        assert_eq!(engine.workspace_state().shown[&name(&engine)], 8);
        engine.show_workspace(2);
        engine.show_workspace(8);
        let current = engine.current_monitor().unwrap().name.clone();
        assert_eq!(current, name(&engine));
    }

    #[test]
    fn floating_windows_follow_their_workspace_to_another_monitor() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 2)]);
        engine.set_enabled(false);
        change(&fake, 1, |w| {
            w.frame = Rect::from_edges(700, 100, 1100, 300)
        });
        assert!(engine.send_focused(2));
        let moved = engine.relocations();
        assert_eq!(moved.len(), 1);
        let work = engine.monitors()[1].work_area;
        let frame = moved[0].frame;
        assert!(frame.x >= work.x && frame.right() <= work.right());
        assert_eq!((frame.y, frame.width, frame.height), (100, 400, 200));
        assert!(engine.relocations().is_empty());
    }

    #[test]
    fn the_next_run_continues_where_this_one_ended() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 1), (3, 2)]);
        engine.send_focused(5);
        engine.show_workspace(3);
        unveil(&fake, &mut engine);
        let state = engine.workspace_state();
        // A clean exit shows everything; a window opens in the meantime.
        engine.set_mode(Mode::Paused);
        unveil(&fake, &mut engine);
        fake.0.borrow_mut().windows.push(WindowSnapshot::sample(4));
        let (_, mut engine) = {
            let engine = Engine::new(
                fake.clone(),
                Rules::default(),
                TILING,
                BTreeMap::new(),
                Mode::Compatible,
            );
            (fake.clone(), engine)
        };
        engine.restore_workspaces(&state);
        assert_eq!(spaces(&engine), [(1, 5), (2, 1), (3, 2), (4, 3)]);
        assert_eq!(unveil(&fake, &mut engine), (vec![], vec![1, 2]));
    }

    #[test]
    fn a_saved_workspace_on_a_missing_monitor_is_not_hidden() {
        let (fake, mut engine) = tiled(Layout::Columns, &[(1, 1), (2, 2)]);
        let state = engine.workspace_state();
        fake.0.borrow_mut().monitors.pop();
        change(&fake, 2, |w| w.monitor = MonitorId(1));
        engine.resync();
        engine.restore_workspaces(&state);
        assert_eq!(unveil(&fake, &mut engine), (vec![], vec![]));
    }
}
