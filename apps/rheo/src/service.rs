use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use rheo_config::{Action, Binding, Config, Paths};
use rheo_core::{
    Axis, Disposition, Engine, FocusWish, IgnoreReason, Layout, Mode, PlatformEvent, Preset, Rules,
    Tiling, WindowId, WindowSnapshot, WorkspaceState,
};
use rheo_input::Chord;
use rheo_ipc::{
    BarModule, Direction, Monitor, Rect, Request, Resize, Response, Status, Window, WindowOrder,
    Workspace,
};
use rheo_recovery::{
    LoadedConfig, WindowJournal, change_config, load_workspaces, reload_config, save_workspaces,
};
use rheo_windows::{
    Desktop, Keyboard, close, default_browser, focus, focus_desktop, launch, set_minimized,
    toggle_maximized,
};
use tracing::{debug, error, info, warn};

use crate::mover::Mover;
use crate::ui::Ui;

/// How often to make sure that Windows has not removed the keyboard hook, which
/// it does in silence. Only checked when the user changes window.
const HOOK_RENEWAL: Duration = Duration::from_secs(60);

/// The engine plus what is needed to answer clients about it.
pub(crate) struct Service {
    engine: Engine<Desktop>,
    mover: Mover,
    /// What the configuration says, which the user may have overridden since.
    configured: Tiling,
    presets: BTreeMap<u8, Preset>,
    /// Workspaces as last saved. `None` until the user goes to another one.
    remembered: Option<WorkspaceState>,
    /// Why the last change of workspace could not hide windows.
    hiding_problem: Option<String>,
    ui: Ui,
    bar_configured: bool,
    bar_modules: Vec<BarModule>,
    dock: rheo_config::Dock,
    appearance: rheo_config::Appearance,
    /// How many times the configuration has been read again.
    revision: u64,
    launcher: rheo_config::Launcher,
    keyboard: Keyboard,
    keys_enabled: bool,
    keys_configured: bool,
    /// How long to hold SUPER to see the shortcuts, if ever.
    guide_after: Option<Duration>,
    bindings: BTreeMap<Chord, Binding>,
    /// When the shortcuts were last requested from Windows, if in use.
    listening_since: Option<Instant>,
    paths: Paths,
    config_problem: Option<String>,
    safe_mode: bool,
    started: Instant,
    startup_ms: u64,
}

impl Service {
    pub(crate) fn new(
        paths: Paths,
        loaded: LoadedConfig,
        journal: WindowJournal,
        keyboard: Keyboard,
        safe_mode: bool,
        started: Instant,
    ) -> Self {
        let mode = if safe_mode {
            Mode::Paused
        } else {
            Mode::Compatible
        };
        let ui = Ui::new(paths.isolated_home.clone());
        // Before the first look at the desktop, so that it sees windows in place.
        let mover = Mover::new(journal, paths.isolated_home.clone());
        let configured = tiling(&loaded.config);
        let presets = presets(&loaded.config);
        let mut engine = Engine::new(
            Desktop,
            rules(&loaded.config),
            configured.clone(),
            presets.clone(),
            mode,
        );
        let remembered = load_workspaces(&paths.workspaces).unwrap_or_else(|error| {
            warn!(%error, "cannot read the workspaces of the last run");
            None
        });
        if let Some(state) = &remembered {
            engine.restore_workspaces(state);
        }
        let startup_ms = started.elapsed().as_millis() as u64;
        let mut service = Self {
            engine,
            mover,
            configured,
            presets,
            remembered,
            hiding_problem: None,
            ui,
            bar_configured: loaded.config.bar.enabled,
            bar_modules: loaded.config.bar.modules.clone(),
            dock: loaded.config.dock.clone(),
            appearance: loaded.config.appearance.clone(),
            revision: 0,
            launcher: loaded.config.launcher.clone(),
            keyboard,
            keys_enabled: loaded.config.keyboard.enabled,
            keys_configured: loaded.config.keyboard.enabled,
            guide_after: guide_after(&loaded.config),
            bindings: bindings(&loaded.config),
            listening_since: None,
            paths,
            config_problem: loaded.problem,
            safe_mode,
            started,
            startup_ms,
        };
        service.settle();
        service.sync_keyboard();
        service.sync_bar();
        if service.dock.enabled {
            service.sync_dock();
        }
        service.tell_bar();
        service
    }

    pub(crate) fn handle(&mut self, event: PlatformEvent) {
        if !self.engine.handle(event) {
            return;
        }
        self.settle();
        // Windows removes a hook that answers late, e.g. after a suspension.
        let renew = match event {
            PlatformEvent::DesktopChanged => true,
            PlatformEvent::ForegroundChanged => self
                .listening_since
                .is_some_and(|since| since.elapsed() > HOOK_RENEWAL),
            _ => false,
        };
        if renew {
            self.sync_keyboard();
        }
        self.tell_bar();
    }

    /// Shows or hides the bar, as the configuration says.
    fn sync_bar(&mut self) {
        if !self.bar_configured {
            self.ui.hide_bar();
        } else if let Err(error) = self.ui.show_bar() {
            error!(%error, "cannot show the bar");
        }
    }

    /// Shows or hides the dock, as the configuration says.
    fn sync_dock(&mut self) {
        if !self.dock.enabled {
            self.ui.hide_dock();
        } else if let Err(error) = self.ui.show_dock() {
            error!(%error, "cannot show the dock");
        }
    }

    /// What the dock shows, if it is in sight.
    fn dock(&self) -> Option<rheo_ipc::Dock> {
        self.ui.has_dock().then(|| rheo_ipc::Dock {
            apps: self.dock.apps.clone(),
            windows: self
                .engine
                .windows()
                .filter(|(window, disposition)| is_program(window, *disposition))
                .map(|(window, _)| window.id.0 as i64)
                .collect(),
        })
    }

    /// Wakes the bar if what it shows has changed.
    fn tell_bar(&mut self) {
        if self.ui.has_bar() || self.ui.has_dock() {
            let status = Status {
                // It changes all the time, and the bar does not show it.
                uptime_seconds: 0,
                ..self.status()
            };
            let focused = self.engine.focused();
            let workspaces = self.workspaces();
            self.ui.update((status, workspaces, focused));
        }
    }

    /// The emergency shortcut. Keys are already free when this runs.
    pub(crate) fn toggle_pause(&mut self) {
        info!("emergency shortcut");
        self.answer(if self.engine.mode() == Mode::Paused {
            &Request::Resume
        } else {
            &Request::Pause
        });
    }

    /// Shows the shortcuts while SUPER is held, or hides them.
    pub(crate) fn guide(&mut self, shown: bool) {
        if let Err(error) = self.ui.guide(shown) {
            warn!(%error, "cannot show the guide of shortcuts");
        }
    }

    /// Does what a shortcut says. Returns the command, if it was one.
    pub(crate) fn run_shortcut(&mut self, chord: Chord) -> Option<Request> {
        // Pressed just before a pause, or before the shortcuts changed.
        self.listening_since?;
        let binding = self.bindings.get(&chord)?;
        let (program, arguments) = match binding.action.clone() {
            Action::Command(request) => {
                if let Response::Error { message } = self.answer(&request) {
                    debug!(%message, "shortcut without effect");
                }
                return Some(request);
            }
            Action::Run { program, arguments } => (program, arguments),
            Action::Browser => match default_browser() {
                Some(program) => (program, String::new()),
                None => {
                    warn!("Windows has no default browser");
                    return None;
                }
            },
        };
        let report = |outcome: std::io::Result<()>| {
            if let Err(error) = outcome {
                warn!(%error, "cannot open the program of a shortcut");
            }
        };
        if let Err(error) = launch(program, arguments, report) {
            warn!(%error, "cannot open the program of a shortcut");
        }
        None
    }

    /// Takes or gives back the keyboard, according to the current state.
    fn sync_keyboard(&mut self) -> Option<String> {
        self.listening_since = None;
        if !self.keys_enabled || self.engine.mode() == Mode::Paused {
            self.keyboard.control().release();
            return None;
        }
        match self
            .keyboard
            .listen(self.bindings.keys().copied().collect(), self.guide_after)
        {
            Ok(()) => {
                self.listening_since = Some(Instant::now());
                let opens =
                    |binding: &Binding| binding.action == Action::Command(Request::Launcher);
                if self.bindings.values().any(opens)
                    && let Err(error) = self.ui.prepare_launcher()
                {
                    warn!(%error, "the launcher will take longer to open");
                }
                None
            }
            Err(error) => {
                error!(%error, "cannot use the shortcuts");
                Some(format!("Windows did not allow the shortcuts: {error}"))
            }
        }
    }

    /// Shows every window and returns it to its original place.
    pub(crate) fn shut_down(&mut self) {
        self.remember(false);
        self.engine.set_mode(Mode::Paused);
        self.sync_keyboard();
        self.settle();
    }

    fn layout_in_use(&self) -> Layout {
        let monitor = self.engine.current_monitor();
        monitor.map_or(self.engine.tiling().layout, |monitor| {
            self.engine.layout_of(monitor)
        })
    }

    /// Brings the desktop in line with the engine.
    fn settle(&mut self) {
        let veil = self.engine.veil();
        let mut hide = veil.hide;
        if let Err(error) = self.mover.prepare_to_hide(&hide) {
            error!(%error, "cannot hide windows safely, so none was hidden");
            self.hiding_problem = Some(format!(
                "the windows of the other workspace stay in sight: {error}"
            ));
            for id in hide.drain(..) {
                self.engine.reject_hiding(id);
            }
        }
        // In this order nothing is seen out of place: windows arrive at their
        // place before they appear, and cover those that leave.
        self.arrange();
        for order in self.engine.relocations() {
            self.mover.relocate(order);
        }
        self.mover.show(&veil.show);
        if self.engine.is_tiling() {
            let settled = self.engine.take_settled();
            self.mover.forget(&settled);
            let loose = self.engine.loose().into_iter();
            let loose: Vec<_> = loose.map(|id| (id, self.engine.area_of(id))).collect();
            self.mover.restore(&loose);
        } else if self.mover.restore_all() {
            self.engine.forget_placements();
        }
        // Before hiding, or Windows would choose a window by itself.
        let focused = match self.engine.take_focus_wish() {
            Some(FocusWish::Window(id)) => focus(id),
            Some(FocusWish::Desktop) => focus_desktop(),
            None => Ok(()),
        };
        if let Err(error) = focused {
            debug!(%error, "the focus did not follow the workspace");
        }
        for refused in self.mover.hide(&hide) {
            if refused.for_good {
                self.engine.give_up(refused.id);
            } else {
                self.engine.reject_hiding(refused.id);
            }
        }
    }

    /// Puts every window in the place that its layout says.
    fn arrange(&mut self) {
        // Each window that refuses to move changes the plan for the others.
        loop {
            let plan = self.engine.plan();
            if plan.is_empty() {
                return;
            }
            match self.mover.apply(&plan) {
                Ok(refused) if refused.is_empty() => return,
                Ok(refused) => {
                    for refused in refused {
                        if refused.for_good {
                            self.engine.give_up(refused.id);
                        } else {
                            self.engine.reject(refused.id);
                        }
                    }
                }
                Err(error) => {
                    error!(%error, "cannot record window positions; tiling is now off");
                    self.engine.set_enabled(false);
                    return;
                }
            }
        }
    }

    /// Saves the workspaces for the next run, if the user uses them.
    fn remember(&mut self, used: bool) {
        if self.remembered.is_none() && !used {
            return;
        }
        let state = self.engine.workspace_state();
        // Between two configurations of monitors there is nothing to learn.
        if state.shown.is_empty() || self.remembered.as_ref() == Some(&state) {
            return;
        }
        if let Err(error) = save_workspaces(&self.paths.workspaces, &state) {
            warn!(%error, "cannot save the workspaces");
        }
        self.remembered = Some(state);
    }

    pub(crate) fn answer(&mut self, request: &Request) -> Response {
        // Only what this request causes is told to whoever made it.
        self.hiding_problem = None;
        let response = self.carry_out(request);
        self.settle();
        let asked = match request {
            Request::OnMonitor { request, .. } => request,
            other => other,
        };
        let used = matches!(
            asked,
            Request::ShowWorkspace { .. }
                | Request::CycleWorkspace { .. }
                | Request::MoveToWorkspace { .. }
                | Request::Window {
                    order: WindowOrder::Show,
                    ..
                }
        );
        self.remember(used);
        self.tell_bar();
        match self.hiding_problem.take() {
            Some(message) if used && response == Response::Done => Response::Error { message },
            _ => response,
        }
    }

    /// Changes workspace, unless Rheo is paused.
    fn change_workspace(
        &mut self,
        change: impl FnOnce(&mut Engine<Desktop>) -> bool,
        otherwise: &str,
    ) -> Response {
        let message = if self.engine.mode() == Mode::Paused {
            "Rheo is paused: workspaces will work after `rheoctl resume`"
        } else if change(&mut self.engine) {
            return Response::Done;
        } else {
            otherwise
        };
        Response::Error {
            message: message.into(),
        }
    }

    fn carry_out(&mut self, request: &Request) -> Response {
        let failure = |message: &str| Response::Error {
            message: message.into(),
        };
        match request {
            Request::Status => Response::Status(Box::new(self.status())),
            Request::Windows => {
                // Some changes, such as maximizing, raise no event we listen to.
                self.engine.resync();
                Response::Windows {
                    windows: self.windows(),
                }
            }
            Request::Monitors => Response::Monitors {
                monitors: self.monitors(),
            },
            Request::Pause => {
                self.engine.set_mode(Mode::Paused);
                self.sync_keyboard();
                Response::Done
            }
            Request::Resume => {
                self.engine.set_mode(Mode::Compatible);
                match self.sync_keyboard() {
                    Some(problem) => failure(&problem),
                    None => Response::Done,
                }
            }
            Request::Reload => self.reload(),
            Request::Tiling { enabled } => {
                self.engine.set_enabled(*enabled);
                if *enabled && self.engine.mode() == Mode::Paused {
                    return failure("Rheo is paused: tiling will start with `rheoctl resume`");
                }
                Response::Done
            }
            Request::Layouts => Response::Layouts {
                current: self.layout_in_use().name().into(),
                available: Layout::ALL
                    .iter()
                    .map(|layout| layout.name().into())
                    .collect(),
            },
            Request::SetLayout { name, everywhere } => match Layout::from_name(name) {
                Some(layout) => {
                    self.engine.set_layout(layout, *everywhere);
                    Response::Done
                }
                None => failure("unknown layout; see `rheoctl layout list`"),
            },
            Request::NextLayout => {
                let current = self.layout_in_use();
                let index = Layout::ALL.iter().position(|layout| *layout == current);
                let next = index.map_or(0, |index| (index + 1) % Layout::ALL.len());
                self.engine.set_layout(Layout::ALL[next], false);
                Response::Done
            }
            Request::Workspaces => Response::Workspaces {
                workspaces: self.workspaces(),
            },
            Request::ShowWorkspace { number } => self.change_workspace(
                |engine| engine.show_workspace(*number),
                "workspaces go from 1 to 9",
            ),
            Request::CycleWorkspace { forward } => self.change_workspace(
                |engine| engine.show_next_workspace(*forward),
                "no other workspace has windows",
            ),
            Request::MoveToWorkspace { number } => self.change_workspace(
                |engine| engine.send_focused(*number),
                "Rheo does not manage the focused window",
            ),
            Request::Close => match self.engine.managed_focus().map(|window| window.id) {
                Some(id) => done(close(id)),
                None => failure("Rheo does not manage the focused window"),
            },
            Request::ToggleMaximized => {
                let focused = self.engine.managed_focus();
                match focused.map(|window| (window.id, window.maximized)) {
                    // Back to its tile, if it has one.
                    Some((id, true)) if self.engine.retile(id) => Response::Done,
                    Some((id, _)) => done(toggle_maximized(id)),
                    None => failure("Rheo does not manage the focused window"),
                }
            }
            Request::Keyboard { enabled } => {
                self.keys_enabled = *enabled;
                if *enabled && self.engine.mode() == Mode::Paused {
                    return failure("Rheo is paused: shortcuts will work after `rheoctl resume`");
                }
                match self.sync_keyboard() {
                    Some(problem) => failure(&problem),
                    None => Response::Done,
                }
            }
            Request::Keys => Response::Keys {
                enabled: self.listening_since.is_some(),
                bindings: self
                    .bindings
                    .iter()
                    .map(|(chord, binding)| (chord.to_string(), binding.text.clone()))
                    .collect(),
                slowest_us: self.keyboard.slowest_us(),
            },
            Request::Focus { direction } => match self.engine.focus_target(side(*direction)) {
                Some(id) => match focus(id) {
                    Ok(()) => Response::Done,
                    Err(error) => failure(&error.to_string()),
                },
                None => failure("there is no window in that direction"),
            },
            Request::Move { direction } => {
                if !self.engine.is_tiling() {
                    failure("tiling is off")
                } else if self.engine.move_focused(side(*direction)) {
                    Response::Done
                } else {
                    failure("the focused window cannot move in that direction")
                }
            }
            Request::Resize { change } => {
                let (axis, grow) = match change {
                    Resize::Wider => (Axis::Horizontal, true),
                    Resize::Narrower => (Axis::Horizontal, false),
                    Resize::Taller => (Axis::Vertical, true),
                    Resize::Shorter => (Axis::Vertical, false),
                };
                if !self.engine.is_tiling() {
                    failure("tiling is off")
                } else if self.engine.resize_focused(axis, grow) {
                    Response::Done
                } else {
                    failure("the focused window cannot change that size")
                }
            }
            Request::ResetSizes => {
                self.engine.reset_sizes();
                Response::Done
            }
            Request::ToggleFloating => {
                if !self.engine.is_tiling() {
                    return failure("tiling is off");
                }
                match self.engine.toggle_floating() {
                    Some(_) => Response::Done,
                    None => failure("the focused window cannot be tiled"),
                }
            }
            Request::Bar { enabled: true } => match self.ui.show_bar() {
                Ok(()) => Response::Done,
                Err(error) => failure(&format!("cannot show the bar: {error}")),
            },
            Request::Bar { enabled: false } => {
                self.ui.hide_bar();
                Response::Done
            }
            Request::Dock { enabled: true } => match self.ui.show_dock() {
                Ok(()) => Response::Done,
                Err(error) => failure(&format!("cannot show the dock: {error}")),
            },
            Request::Dock { enabled: false } => {
                self.ui.hide_dock();
                Response::Done
            }
            Request::Window { id, order } => {
                let id = WindowId(*id as isize);
                // Only what is really a window of an application.
                let known = self
                    .engine
                    .windows()
                    .any(|(window, kind)| window.id == id && is_program(window, kind));
                if !known {
                    return failure("that window is no longer there");
                }
                match order {
                    WindowOrder::Show => {
                        // Windows refuses with those of administrator, and they
                        // still get the focus.
                        let _ = set_minimized(id, false);
                        self.engine.go_to(id);
                        Response::Done
                    }
                    WindowOrder::Minimize => done(set_minimized(id, true)),
                    WindowOrder::Close => done(close(id)),
                }
            }
            Request::FocusBar => {
                let monitor = self.engine.current_monitor().map(|monitor| monitor.id);
                match self.ui.bar_window(monitor) {
                    Some(id) => done(focus(id)),
                    None => failure("the bar is not in sight; see `rheoctl bar on`"),
                }
            }
            Request::Launcher => match self.ui.toggle_launcher() {
                Ok(()) => Response::Done,
                Err(error) => failure(&format!("cannot open the launcher: {error}")),
            },
            Request::Control => match self.ui.toggle_control() {
                Ok(()) => Response::Done,
                Err(error) => failure(&format!("cannot open the control center: {error}")),
            },
            Request::Settings => match self.ui.open_settings() {
                Ok(()) => Response::Done,
                Err(error) => failure(&format!("cannot open the settings: {error}")),
            },
            Request::Configure { key, value } => {
                match change_config(&self.paths, key, value.as_deref()) {
                    Ok(()) => self.reload(),
                    Err(message) => failure(&format!("configuration unchanged: {message}")),
                }
            }
            Request::OnMonitor { monitor, request } => {
                if self.engine.use_monitor(monitor) {
                    self.carry_out(request)
                } else {
                    failure("that monitor is not connected")
                }
            }
            Request::Stop => Response::Done,
        }
    }

    fn reload(&mut self) -> Response {
        let response = self.read_again();
        self.revision += 1;
        self.ui.announce();
        response
    }

    fn read_again(&mut self) -> Response {
        match reload_config(&self.paths) {
            Ok(loaded) => {
                self.engine.set_rules(rules(&loaded.config));
                // An unrelated edit must not undo `tiling on` or `layout set`.
                let configured = tiling(&loaded.config);
                let presets = presets(&loaded.config);
                if configured != self.configured || presets != self.presets {
                    self.presets = presets.clone();
                    self.engine.set_presets(presets);
                    self.engine
                        .reconfigure(&self.configured, configured.clone());
                    self.configured = configured;
                }
                let enabled = loaded.config.keyboard.enabled;
                if enabled != self.keys_configured {
                    self.keys_configured = enabled;
                    self.keys_enabled = enabled;
                }
                if loaded.config.bar.enabled != self.bar_configured {
                    self.bar_configured = !self.bar_configured;
                    self.sync_bar();
                }
                let dock = std::mem::replace(&mut self.dock, loaded.config.dock.clone());
                if dock.enabled != self.dock.enabled {
                    self.sync_dock();
                }
                self.launcher = loaded.config.launcher.clone();
                self.bar_modules = loaded.config.bar.modules.clone();
                self.appearance = loaded.config.appearance.clone();
                self.bindings = bindings(&loaded.config);
                self.guide_after = guide_after(&loaded.config);
                let problem = self.sync_keyboard();
                self.config_problem = None;
                if let Some(message) = problem {
                    return Response::Error { message };
                }
                Response::Done
            }
            Err(message) => {
                self.config_problem = Some(message.clone());
                Response::Error {
                    message: format!("configuration unchanged: {message}"),
                }
            }
        }
    }

    fn status(&self) -> Status {
        let count = |wanted: fn(Disposition) -> bool| {
            self.engine
                .windows()
                .filter(|(_, disposition)| wanted(*disposition))
                .count()
        };
        Status {
            version: env!("CARGO_PKG_VERSION").into(),
            pid: std::process::id(),
            mode: self.engine.mode().as_str().into(),
            tiling: self.engine.is_tiling(),
            layout: self.layout_in_use().name().into(),
            workspace: self
                .engine
                .workspaces()
                .iter()
                .find(|workspace| workspace.current)
                .map_or(1, |workspace| workspace.number),
            keyboard: self.listening_since.is_some(),
            safe_mode: self.safe_mode,
            uptime_seconds: self.started.elapsed().as_secs(),
            startup_ms: self.startup_ms,
            tiled: count(|d| d == Disposition::Tile),
            floating: count(|d| matches!(d, Disposition::Float(_))),
            ignored: count(|d| matches!(d, Disposition::Ignore(_))),
            monitors: self.engine.monitors().len(),
            out_of_reach: self.engine.out_of_reach(),
            config_problem: self.config_problem.clone(),
            bar: self.ui.has_bar(),
            dock: self.dock(),
            bar_modules: self.bar_modules.clone(),
            launcher: self.ui.has_launcher(),
            launcher_history: self.launcher.history,
            launcher_files: self.launcher.files,
            theme: self.appearance.theme,
            accent: self.appearance.accent(),
            config_revision: self.revision,
        }
    }

    fn windows(&self) -> Vec<Window> {
        let monitor_name = |id| {
            let monitor = self
                .engine
                .monitors()
                .iter()
                .find(|monitor| monitor.id == id);
            monitor
                .map(|monitor| monitor.name.clone())
                .unwrap_or_default()
        };
        self.engine
            .windows()
            .map(|(window, disposition)| {
                let place = self.engine.workspace_of(window.id);
                Window {
                    id: window.id.0 as i64,
                    process: window.process.clone(),
                    class: window.class.clone(),
                    frame: rect(window.frame),
                    monitor: monitor_name(window.monitor),
                    disposition: disposition.as_str().into(),
                    workspace: place.map(|(number, _)| number),
                    hidden: place.is_some_and(|(_, hidden)| hidden),
                    focused: self.engine.focused() == Some(window.id),
                }
            })
            .collect()
    }

    fn workspaces(&self) -> Vec<Workspace> {
        let all = self.engine.workspaces().into_iter();
        all.map(|workspace| Workspace {
            number: workspace.number,
            name: workspace.name,
            icon: workspace.icon,
            monitor: workspace.monitor,
            visible: workspace.visible,
            current: workspace.current,
            windows: workspace.windows,
            layout: workspace.layout.name().into(),
        })
        .collect()
    }

    fn monitors(&self) -> Vec<Monitor> {
        let workspaces = self.engine.workspaces();
        let workspace_on = |name: &String| {
            let mut shown = workspaces.iter().filter(|workspace| workspace.visible);
            shown.find(|workspace| workspace.monitor.as_ref() == Some(name))
        };
        self.engine
            .monitors()
            .iter()
            .map(|monitor| Monitor {
                name: monitor.name.clone(),
                bounds: rect(monitor.bounds),
                work_area: rect(monitor.work_area),
                dpi: monitor.dpi,
                primary: monitor.primary,
                layout: self.engine.layout_of(monitor).name().into(),
                workspace: workspace_on(&monitor.name).map(|workspace| workspace.number),
            })
            .collect()
    }
}

fn rules(config: &Config) -> Rules {
    Rules {
        only_processes: config.windows.only_processes.clone(),
        ignore_processes: config.windows.ignore_processes.clone(),
        ignore_classes: config.windows.ignore_classes.clone(),
    }
}

fn presets(config: &Config) -> BTreeMap<u8, Preset> {
    let all = config.workspaces().into_iter();
    all.map(|(number, workspace)| {
        let layout = workspace.layout();
        let preset = Preset {
            name: workspace.name,
            icon: workspace.icon,
            layout,
            monitor: workspace.monitor,
            apps: workspace.apps,
        };
        (number, preset)
    })
    .collect()
}

fn guide_after(config: &Config) -> Option<Duration> {
    let time = u64::from(config.keyboard.guide_ms);
    (time > 0).then(|| Duration::from_millis(time))
}

/// Validation guarantees that they can be read.
fn bindings(config: &Config) -> BTreeMap<Chord, Binding> {
    config.keyboard.bindings().unwrap_or_default()
}

fn done(outcome: std::io::Result<()>) -> Response {
    match outcome {
        Ok(()) => Response::Done,
        Err(error) => Response::Error {
            message: format!("Windows did not allow it: {error}"),
        },
    }
}

fn tiling(config: &Config) -> Tiling {
    let tiling = &config.tiling;
    Tiling {
        enabled: tiling.enabled,
        layout: tiling.layout(),
        layouts: tiling.layouts(),
        gap: tiling.gap,
        master_percent: tiling.master_percent,
    }
}

fn side(direction: Direction) -> rheo_core::Direction {
    match direction {
        Direction::Left => rheo_core::Direction::Left,
        Direction::Right => rheo_core::Direction::Right,
        Direction::Up => rheo_core::Direction::Up,
        Direction::Down => rheo_core::Direction::Down,
    }
}

fn rect(rect: rheo_core::Rect) -> Rect {
    Rect {
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
    }
}

/// Whether the taskbar would show a window. Those that the user excluded count:
/// they are excluded only from being moved.
fn is_program(window: &WindowSnapshot, disposition: Disposition) -> bool {
    let known = match disposition {
        Disposition::Ignore(reason) => {
            matches!(reason, IgnoreReason::AccessDenied | IgnoreReason::UserRule)
        }
        _ => true,
    };
    let secondary = window.owner.is_some() || window.tool_window || window.no_activate;
    let empty = window.frame.is_empty() && !window.minimized;
    known && !empty && (window.app_window || !secondary)
}
