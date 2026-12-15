use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use rheo_config::{Action, Binding, Config, Paths};
use rheo_core::{Axis, Disposition, Engine, Layout, Mode, PlatformEvent, Rules, Tiling};
use rheo_input::Chord;
use rheo_ipc::{Direction, Monitor, Rect, Request, Resize, Response, Status, Window};
use rheo_recovery::{LoadedConfig, WindowJournal, reload_config};
use rheo_windows::{Desktop, Keyboard, close, default_browser, focus, launch, toggle_maximized};
use tracing::{debug, error, info, warn};

use crate::mover::Mover;

/// How often to make sure that Windows has not removed the keyboard hook, which
/// it does in silence. Only checked when the user changes window.
const HOOK_RENEWAL: Duration = Duration::from_secs(60);

/// The engine plus what is needed to answer clients about it.
pub(crate) struct Service {
    engine: Engine<Desktop>,
    mover: Mover,
    /// What the configuration says, which the user may have overridden since.
    configured: Tiling,
    keyboard: Keyboard,
    keys_enabled: bool,
    keys_configured: bool,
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
        // Before the first look at the desktop, so that it sees windows in place.
        let mover = Mover::new(journal);
        let configured = tiling(&loaded.config);
        let engine = Engine::new(Desktop, rules(&loaded.config), configured.clone(), mode);
        let startup_ms = started.elapsed().as_millis() as u64;
        let mut service = Self {
            engine,
            mover,
            configured,
            keyboard,
            keys_enabled: loaded.config.keyboard.enabled,
            keys_configured: loaded.config.keyboard.enabled,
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
        service
    }

    pub(crate) fn handle(&mut self, event: PlatformEvent) {
        self.engine.handle(event);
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
            .listen(self.bindings.keys().copied().collect())
        {
            Ok(()) => {
                self.listening_since = Some(Instant::now());
                None
            }
            Err(error) => {
                error!(%error, "cannot use the shortcuts");
                Some(format!("Windows did not allow the shortcuts: {error}"))
            }
        }
    }

    /// Returns every window to its original place.
    pub(crate) fn shut_down(&mut self) {
        self.engine.set_mode(Mode::Paused);
        self.sync_keyboard();
        self.settle();
    }

    /// Returns windows that the user no longer wants arranged.
    fn release_loose(&mut self) {
        let loose = self.engine.loose();
        self.mover.restore(&loose);
    }

    fn layout_in_use(&self) -> Layout {
        let monitor = self.engine.current_monitor();
        monitor.map_or(self.engine.tiling().layout, |monitor| {
            self.engine.layout_of(monitor)
        })
    }

    /// Brings the desktop in line with the engine.
    fn settle(&mut self) {
        if !self.engine.is_tiling() {
            if self.mover.has_moved_windows() {
                self.mover.restore_all();
                self.engine.forget_placements();
            }
            return;
        }
        // Each window that refuses to move changes the plan for the others.
        loop {
            let plan = self.engine.plan();
            if plan.is_empty() {
                return;
            }
            match self.mover.apply(&plan) {
                Ok(refused) if refused.is_empty() => return,
                Ok(refused) => refused.into_iter().for_each(|id| self.engine.reject(id)),
                Err(error) => {
                    error!(%error, "cannot record window positions; tiling is now off");
                    self.engine.set_enabled(false);
                    self.mover.restore_all();
                    self.engine.forget_placements();
                    return;
                }
            }
        }
    }

    pub(crate) fn answer(&mut self, request: &Request) -> Response {
        let response = self.carry_out(request);
        self.settle();
        response
    }

    fn carry_out(&mut self, request: &Request) -> Response {
        let failure = |message: &str| Response::Error {
            message: message.into(),
        };
        match request {
            Request::Status => Response::Status(self.status()),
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
                    self.release_loose();
                    Response::Done
                }
                None => failure("unknown layout; see `rheoctl layout list`"),
            },
            Request::NextLayout => {
                let current = self.layout_in_use();
                let index = Layout::ALL.iter().position(|layout| *layout == current);
                let next = index.map_or(0, |index| (index + 1) % Layout::ALL.len());
                self.engine.set_layout(Layout::ALL[next], false);
                self.release_loose();
                Response::Done
            }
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
                    Some(_) => {
                        self.release_loose();
                        Response::Done
                    }
                    None => failure("the focused window cannot be tiled"),
                }
            }
            Request::Stop => Response::Done,
        }
    }

    fn reload(&mut self) -> Response {
        match reload_config(&self.paths) {
            Ok(loaded) => {
                self.engine.set_rules(rules(&loaded.config));
                // An unrelated edit must not undo `tiling on` or `layout set`.
                let configured = tiling(&loaded.config);
                if configured != self.configured {
                    self.configured = configured.clone();
                    self.engine.set_tiling(configured);
                    self.release_loose();
                }
                let enabled = loaded.config.keyboard.enabled;
                if enabled != self.keys_configured {
                    self.keys_configured = enabled;
                    self.keys_enabled = enabled;
                }
                self.bindings = bindings(&loaded.config);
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
            keyboard: self.listening_since.is_some(),
            safe_mode: self.safe_mode,
            uptime_seconds: self.started.elapsed().as_secs(),
            startup_ms: self.startup_ms,
            tiled: count(|d| d == Disposition::Tile),
            floating: count(|d| matches!(d, Disposition::Float(_))),
            ignored: count(|d| matches!(d, Disposition::Ignore(_))),
            monitors: self.engine.monitors().len(),
            config_problem: self.config_problem.clone(),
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
            .map(|(window, disposition)| Window {
                id: window.id.0 as i64,
                process: window.process.clone(),
                class: window.class.clone(),
                frame: rect(window.frame),
                monitor: monitor_name(window.monitor),
                disposition: disposition.as_str().into(),
                focused: self.engine.focused() == Some(window.id),
            })
            .collect()
    }

    fn monitors(&self) -> Vec<Monitor> {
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
