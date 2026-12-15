//! Draws the bar. The engine starts it, and it ends with the engine.

use std::io;
use std::process::ExitCode;
use std::time::Duration;

use rheo_bar::{Battery, Content, HEIGHT};
use rheo_config::Paths;
use rheo_core::Platform;
use rheo_ipc::{Request, Response, decode, encode};
use rheo_render::{Attention, Scene, Theme};
use rheo_windows::{
    Desktop, Language, Process, Signal, Strip, StripApp, allow_focus_change, app_name, call, clock,
    enable_dpi_awareness, language, pipe_name, power, preferences, run_strips,
};

const TIMEOUT: Duration = Duration::from_secs(2);

fn main() -> ExitCode {
    let pid = std::env::args().nth(1).and_then(|pid| pid.parse().ok());
    let Some(pid) = pid else {
        eprintln!("rheo-ui is started by the Rheo engine");
        return ExitCode::from(2);
    };
    match run(pid) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("rheo-ui: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run(pid: u32) -> Result<(), String> {
    let say = |error: io::Error| error.to_string();
    let pipe = pipe_name(Paths::from_env()?.isolated_home.as_deref());
    let engine = Process::open(pid).map_err(say)?;
    let changed = Signal::open(&pipe).map_err(say)?;
    // Without it the bar would be blurred, but still useful.
    let _ = enable_dpi_awareness();
    let mut app = App {
        pipe,
        content: None,
        app: (0, String::new()),
    };
    run_strips(&mut app, HEIGHT, &changed, &engine).map_err(say)
}

struct App {
    pipe: String,
    content: Option<Content>,
    /// Last window in use, and the name of its application.
    app: (isize, String),
}

impl App {
    fn ask(&self, request: &Request) -> Result<Response, String> {
        let line = encode(request)?;
        let answer = call(&self.pipe, &line, TIMEOUT).map_err(|error| error.to_string())?;
        decode(&answer)
    }

    /// Name of the application in use. The bar itself does not count.
    fn app_in_use(&mut self) -> String {
        let window = Desktop.foreground().and_then(|id| Desktop.inspect(id));
        match window {
            Some(window) if window.pid == std::process::id() => {}
            Some(window) if !window.system_surface => {
                if self.app.0 != window.id.0 {
                    self.app = (window.id.0, app_name(window.id).unwrap_or_default());
                }
            }
            _ => self.app = (0, String::new()),
        }
        self.app.1.clone()
    }
}

impl StripApp for App {
    fn refresh(&mut self) -> bool {
        let state = (self.ask(&Request::Status), self.ask(&Request::Workspaces));
        let (Ok(Response::Status(status)), Ok(Response::Workspaces { workspaces })) = state else {
            // Busy or ending. If it ends, whoever waits for it will know.
            return true;
        };
        if !status.bar {
            return false;
        }
        let preferences = preferences();
        let theme = match (preferences.high_contrast, preferences.dark) {
            (Some(colors), _) => Theme::high_contrast(colors),
            (None, true) => Theme::DARK,
            (None, false) => Theme::LIGHT,
        };
        self.content = Some(Content {
            status,
            workspaces,
            app: self.app_in_use(),
            battery: power().map(|power| Battery {
                percent: power.percent,
                charging: power.plugged,
            }),
            clock: clock(),
            theme: if preferences.transparency {
                theme
            } else {
                theme.opaque()
            },
            language: match language() {
                Language::English => rheo_bar::Language::English,
                Language::Spanish => rheo_bar::Language::Spanish,
            },
        });
        true
    }

    fn scene(&self, strip: &Strip, attention: Attention, measure: &dyn Fn(&str) -> f32) -> Scene {
        match &self.content {
            Some(content) => content.scene(&strip.monitor, strip.width, attention, measure),
            None => Scene {
                background: Theme::DARK.surface,
                elements: Vec::new(),
            },
        }
    }

    fn activate(&mut self, strip: &Strip, id: u32) {
        let content = self.content.as_ref();
        let Some(request) = content.and_then(|content| content.request(&strip.monitor, id)) else {
            return;
        };
        if request.moves_focus() {
            allow_focus_change();
        }
        // The bar shows what the engine says, so a refusal changes nothing.
        let _ = self.ask(&request);
    }
}
