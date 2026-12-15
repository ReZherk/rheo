use std::time::Instant;

use rheo_config::{Config, Paths};
use rheo_core::{Disposition, Engine, Mode, PlatformEvent, Rules};
use rheo_ipc::{Monitor, Rect, Request, Response, Status, Window};
use rheo_recovery::{LoadedConfig, reload_config};
use rheo_windows::Desktop;

/// The engine plus what is needed to answer clients about it.
pub(crate) struct Service {
    engine: Engine<Desktop>,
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
        safe_mode: bool,
        started: Instant,
    ) -> Self {
        let mode = if safe_mode {
            Mode::Paused
        } else {
            Mode::Compatible
        };
        let engine = Engine::new(Desktop, rules(&loaded.config), mode);
        let startup_ms = started.elapsed().as_millis() as u64;
        Self {
            engine,
            paths,
            config_problem: loaded.problem,
            safe_mode,
            started,
            startup_ms,
        }
    }

    pub(crate) fn handle(&mut self, event: PlatformEvent) {
        self.engine.handle(event);
    }

    pub(crate) fn answer(&mut self, request: &Request) -> Response {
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
            Request::Stop => Response::Done,
        }
    }

    fn reload(&mut self) -> Response {
        match reload_config(&self.paths) {
            Ok(loaded) => {
                self.engine.set_rules(rules(&loaded.config));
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
        ignore_processes: config.windows.ignore_processes.clone(),
        ignore_classes: config.windows.ignore_classes.clone(),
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
