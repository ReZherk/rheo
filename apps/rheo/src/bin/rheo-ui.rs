//! Draws the bar and the launcher. The engine starts it, and it ends with the engine.

use std::io;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rheo_bar::{Battery, Content, HEIGHT};
use rheo_config::Paths;
use rheo_core::{Layout, Platform, Rect};
use rheo_ipc::{Request, Response, decode, encode};
use rheo_launcher::{Choice, FIELD, Launcher, WIDTH};
use rheo_recovery::{load_usage, save_usage};
use rheo_render::{Attention, Language, Scene, Theme};
use rheo_windows::{
    Desktop, FieldColors, PaletteApp, PaletteShape, Process, Signal, Signals, Strip, StripApp,
    Wanted, allow_focus_change, app_name, call, clock, enable_dpi_awareness, installed_apps,
    language, launch, pipe_name, power, preferences, run_ui,
};

const TIMEOUT: Duration = Duration::from_secs(2);

/// Applications are listed again if the launcher opens later than this.
const FRESH: Duration = Duration::from_secs(60);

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
    let paths = Paths::from_env()?;
    let pipe = pipe_name(paths.isolated_home.as_deref());
    let engine = Process::open(pid).map_err(say)?;
    let signals = Signals {
        changed: Signal::open(&pipe, "changed").map_err(say)?,
        launcher: Signal::open(&pipe, "launcher").map_err(say)?,
    };
    // Without it everything would be blurred, but still useful.
    let _ = enable_dpi_awareness();
    // Without it the order of the results is less useful, and nothing else.
    let usage = load_usage(&paths.launcher).unwrap_or_default();
    let layouts = Layout::ALL.map(Layout::name);
    let mut app = App {
        pipe,
        wanted: Wanted::Launcher,
        content: None,
        app: (0, String::new()),
        launcher: Launcher::new(language(), &layouts, usage, today()),
        monitor: None,
        usage: paths.launcher,
        listed: None,
        apps: Arc::default(),
    };
    let shape = PaletteShape {
        width: WIDTH,
        field: FIELD,
    };
    run_ui(&mut app, HEIGHT, shape, &signals, &engine).map_err(say)
}

/// Days since a fixed date.
fn today() -> u32 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    (since.unwrap_or_default().as_secs() / 86_400) as u32
}

/// Names and targets of the installed applications.
type Apps = Vec<(String, String)>;

struct App {
    pipe: String,
    wanted: Wanted,
    content: Option<Content>,
    /// Last window in use, and the name of its application.
    app: (isize, String),
    launcher: Launcher,
    /// Monitor of the launcher.
    monitor: Option<String>,
    /// File with what was chosen in the launcher.
    usage: PathBuf,
    /// When the installed applications were last asked for.
    listed: Option<Instant>,
    /// The applications, as soon as they are known.
    apps: Arc<Mutex<Option<Apps>>>,
}

impl App {
    fn ask(&self, request: &Request) -> Result<Response, String> {
        let line = encode(request)?;
        let answer = call(&self.pipe, &line, TIMEOUT).map_err(|error| error.to_string())?;
        decode(&answer)
    }

    /// Lists the installed applications again, unless it was done just now. It
    /// takes a while, so it happens on another thread.
    fn list_apps(&mut self) {
        if self.listed.is_some_and(|at| at.elapsed() < FRESH) {
            return;
        }
        let (pipe, inbox) = (self.pipe.clone(), Arc::clone(&self.apps));
        let list = move || {
            let Ok(apps) = installed_apps() else { return };
            let apps = apps.into_iter().map(|app| (app.name, app.target)).collect();
            *inbox.lock().unwrap_or_else(PoisonError::into_inner) = Some(apps);
            // Wakes the window, which then looks for them.
            if let Ok(changed) = Signal::open(&pipe, "changed") {
                changed.raise();
            }
        };
        let started = thread::Builder::new().name("rheo-apps".into()).spawn(list);
        if started.is_ok() {
            self.listed = Some(Instant::now());
        }
    }

    /// Makes what is about a monitor happen on the one of the launcher. The rest
    /// is about the window that was in use, wherever it is.
    fn here(&self, request: Request) -> Request {
        let about_monitor = matches!(
            request,
            Request::ShowWorkspace { .. }
                | Request::CycleWorkspace { .. }
                | Request::SetLayout {
                    everywhere: false,
                    ..
                }
                | Request::NextLayout
        );
        match &self.monitor {
            Some(monitor) if about_monitor => Request::OnMonitor {
                monitor: monitor.clone(),
                request: Box::new(request),
            },
            _ => request,
        }
    }

    fn theme(&self) -> Theme {
        self.content
            .as_ref()
            .map_or(Theme::DARK, |content| content.theme)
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
    fn refresh(&mut self) -> Wanted {
        let apps = self
            .apps
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(apps) = apps {
            self.launcher.set_apps(apps, today());
        }
        let state = (self.ask(&Request::Status), self.ask(&Request::Workspaces));
        let (Ok(Response::Status(status)), Ok(Response::Workspaces { workspaces })) = state else {
            // Busy or ending. If it ends, whoever waits for it will know.
            return self.wanted;
        };
        self.wanted = match (status.bar, status.launcher) {
            (true, _) => Wanted::Bars,
            (_, true) => Wanted::Launcher,
            _ => return Wanted::Nothing,
        };
        if status.launcher {
            self.list_apps();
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
            language: language(),
        });
        self.wanted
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

impl PaletteApp for App {
    fn opening(&mut self) -> Option<String> {
        // Without bars nobody says when something changes.
        self.refresh();
        self.list_apps();
        // Where the user is looking, whatever window was last in use.
        self.monitor = Desktop.cursor().and_then(|(x, y)| {
            let mut all = Desktop.monitors().into_iter();
            let here = all.find(|monitor| {
                let Rect {
                    x: left, y: top, ..
                } = monitor.bounds;
                let (right, bottom) = (monitor.bounds.right(), monitor.bounds.bottom());
                (left..right).contains(&x) && (top..bottom).contains(&y)
            });
            here.map(|monitor| monitor.name)
        });
        self.monitor.clone()
    }

    fn typed(&mut self, text: &str) {
        self.launcher.set_typed(text);
    }

    fn palette(&self, attention: Attention) -> Scene {
        self.launcher.scene(self.theme(), attention)
    }

    fn field_colors(&self) -> FieldColors {
        let theme = self.theme();
        FieldColors {
            ink: theme.text,
            muted: theme.muted,
            surface: theme.surface,
        }
    }

    fn prompt(&self) -> &'static str {
        self.launcher.prompt()
    }

    fn choose(&mut self, id: u32) -> bool {
        let Some(choice) = self.launcher.choose(id, today()) else {
            return false;
        };
        // Without it the order of the results is less useful, and nothing else.
        let _ = save_usage(&self.usage, self.launcher.usage());
        let outcome = match choice {
            // Windows itself tells the user if it cannot be opened.
            Choice::Open(target) => {
                launch(target, String::new(), drop).map_err(|error| error.to_string())
            }
            Choice::Ask(request) => {
                let request = self.here(request);
                if request.moves_focus() {
                    allow_focus_change();
                }
                match self.ask(&request) {
                    Ok(Response::Error { message }) => Err(message),
                    Ok(_) => Ok(()),
                    Err(message) => Err(message),
                }
            }
        };
        let Err(message) = outcome else {
            return false;
        };
        let said = match language() {
            Language::English => "It did not work",
            Language::Spanish => "No se pudo",
        };
        self.launcher.set_problem(format!("{said}: {message}"));
        true
    }
}
