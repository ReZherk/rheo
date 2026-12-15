use std::time::Instant;

use rheo_config::{Config, Paths};
use rheo_core::{Disposition, Engine, Layout, Mode, PlatformEvent, Rules, Tiling};
use rheo_ipc::{Direction, Monitor, Rect, Request, Response, Status, Window};
use rheo_recovery::{LoadedConfig, WindowJournal, reload_config};
use rheo_windows::{Desktop, focus};
use tracing::error;

use crate::mover::Mover;

/// The engine plus what is needed to answer clients about it.
pub(crate) struct Service {
    engine: Engine<Desktop>,
    mover: Mover,
    /// What the configuration says, which the user may have overridden since.
    configured: Tiling,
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
        let engine = Engine::new(Desktop, rules(&loaded.config), configured, mode);
        let startup_ms = started.elapsed().as_millis() as u64;
        let mut service = Self {
            engine,
            mover,
            configured,
            paths,
            config_problem: loaded.problem,
            safe_mode,
            started,
            startup_ms,
        };
        service.settle();
        service
    }

    pub(crate) fn handle(&mut self, event: PlatformEvent) {
        self.engine.handle(event);
        self.settle();
    }

    /// Returns every window to its original place.
    pub(crate) fn shut_down(&mut self) {
        self.engine.set_mode(Mode::Paused);
        self.settle();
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
                    self.engine.set_tiling(Tiling {
                        enabled: false,
                        ..self.engine.tiling()
                    });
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
                Response::Done
            }
            Request::Resume => {
                self.engine.set_mode(Mode::Compatible);
                Response::Done
            }
            Request::Reload => self.reload(),
            Request::Tiling { enabled } => {
                self.engine.set_tiling(Tiling {
                    enabled: *enabled,
                    ..self.engine.tiling()
                });
                if *enabled && self.engine.mode() == Mode::Paused {
                    return failure("Rheo is paused: tiling will start with `rheoctl resume`");
                }
                Response::Done
            }
            Request::Layouts => Response::Layouts {
                current: self.engine.tiling().layout.name().into(),
                available: Layout::ALL
                    .iter()
                    .map(|layout| layout.name().into())
                    .collect(),
            },
            Request::SetLayout { name } => match Layout::from_name(name) {
                Some(layout) => {
                    self.engine.set_tiling(Tiling {
                        layout,
                        ..self.engine.tiling()
                    });
                    Response::Done
                }
                None => failure("unknown layout; see `rheoctl layout list`"),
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
            Request::ToggleFloating => {
                if !self.engine.is_tiling() {
                    return failure("tiling is off");
                }
                match self.engine.toggle_floating() {
                    Some((id, floating)) => {
                        if floating {
                            self.mover.restore(id);
                        }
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
                    self.configured = configured;
                    self.engine.set_tiling(configured);
                }
                self.config_problem = None;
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
            layout: self.engine.tiling().layout.name().into(),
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

fn tiling(config: &Config) -> Tiling {
    let tiling = &config.tiling;
    Tiling {
        enabled: tiling.enabled,
        layout: tiling.layout(),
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
