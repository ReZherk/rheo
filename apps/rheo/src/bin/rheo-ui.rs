//! Draws the bar and the launcher. The engine starts it, and it ends with the engine.

use std::collections::BTreeSet;
use std::io;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rheo_bar::{Battery, Content, HEIGHT};
use rheo_config::Paths;
use rheo_core::{Layout, Platform, Rect};
use rheo_ipc::{Request, Response, decode, encode};
use rheo_launcher::{Choice, FIELD, Launcher, WIDTH};
use rheo_recovery::{load_usage, save_usage};
use rheo_render::{Attention, Image, Language, Scene, Theme};
use rheo_windows::{
    Desktop, FieldColors, PaletteApp, PaletteShape, Process, Signal, Signals, Strip, StripApp,
    Wanted, allow_focus_change, app_name, call, clock, copy_text, enable_dpi_awareness, icon,
    installed_apps, language, launch, pipe_name, power, preferences, run_ui, user_files,
};

const TIMEOUT: Duration = Duration::from_secs(2);

/// Pixels on each side of an icon: enough up to a scale of 160 %, and beyond
/// that only a little blurred.
const ICON: u32 = 32;

/// Applications and files are listed again if the launcher opens later than this.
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
        opened: false,
        listed: None,
        files_listed: None,
        asked: BTreeSet::new(),
        news: Arc::default(),
    };
    let shape = PaletteShape {
        width: WIDTH,
        field: FIELD,
    };
    run_ui(&mut app, HEIGHT, shape, &signals, &engine).map_err(say)
}

fn lock(news: &Mutex<News>) -> MutexGuard<'_, News> {
    news.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Days since a fixed date.
fn today() -> u32 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    (since.unwrap_or_default().as_secs() / 86_400) as u32
}

/// What other threads find out, until the window looks at it.
#[derive(Default)]
struct News {
    /// Names and targets of the installed applications.
    apps: Option<Vec<(String, String)>>,
    /// Names, folders and paths of the files of the user.
    files: Option<Vec<(String, String, String)>>,
    /// Icons, by application or file.
    icons: Vec<(String, Image)>,
}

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
    /// The launcher has been opened at least once.
    opened: bool,
    /// When the installed applications were last asked for.
    listed: Option<Instant>,
    /// When the files were last asked for.
    files_listed: Option<Instant>,
    /// Icons asked for and not received. Some do not exist.
    asked: BTreeSet<String>,
    news: Arc<Mutex<News>>,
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
        let started = self.find_out("rheo-apps", |news| {
            let Ok(apps) = installed_apps() else { return };
            let apps = apps.into_iter().map(|app| (app.name, app.target)).collect();
            lock(news).apps = Some(apps);
        });
        if started {
            self.listed = Some(Instant::now());
        }
    }

    /// The same with the files of the user, only when the launcher opens.
    fn list_files(&mut self) {
        let wanted = self.content.as_ref();
        if !wanted.is_some_and(|content| content.status.launcher_files)
            || self.files_listed.is_some_and(|at| at.elapsed() < FRESH)
        {
            return;
        }
        let started = self.find_out("rheo-files", |news| {
            let files = user_files().into_iter();
            let files = files.map(|file| (file.name, file.folder, file.path));
            let files = files.collect();
            lock(news).files = Some(files);
        });
        if started {
            self.files_listed = Some(Instant::now());
        }
    }

    /// Asks for the icons of the results in sight.
    fn find_icons(&mut self) {
        let mut missing = self.launcher.missing_icons();
        missing.retain(|target| !self.asked.contains(target));
        if missing.is_empty() {
            return;
        }
        let targets = missing.clone();
        let started = self.find_out("rheo-icons", move |news| {
            for target in targets {
                // Without an icon there is a symbol.
                if let Ok(image) = icon(&target, ICON) {
                    lock(news).icons.push((target, image));
                }
            }
        });
        if started {
            self.asked.extend(missing);
        }
    }

    /// Does something slow on another thread and then wakes the window.
    fn find_out(&self, name: &str, work: impl FnOnce(&Mutex<News>) + Send + 'static) -> bool {
        let (pipe, news) = (self.pipe.clone(), Arc::clone(&self.news));
        let work = move || {
            work(&news);
            if let Ok(changed) = Signal::open(&pipe, "changed") {
                changed.raise();
            }
        };
        thread::Builder::new().name(name.into()).spawn(work).is_ok()
    }

    /// Takes what other threads have found out.
    fn read_news(&mut self) {
        let news = std::mem::take(&mut *lock(&self.news));
        if let Some(apps) = news.apps {
            self.launcher.set_apps(apps, today());
        }
        let wanted = self.content.as_ref();
        if let Some(files) = news.files
            && wanted.is_some_and(|content| content.status.launcher_files)
        {
            self.launcher.set_files(files);
        }
        for (target, image) in news.icons {
            self.asked.remove(&target);
            self.launcher.set_icon(target, image);
        }
    }

    /// Does what the configuration says about the launcher.
    fn obey(&mut self, history: bool, files: bool) {
        self.launcher.set_history(history, today());
        if !history && self.usage.exists() {
            // The next time will try again.
            let _ = std::fs::remove_file(&self.usage);
        }
        if !files && self.files_listed.take().is_some() {
            self.launcher.set_files(Vec::new());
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
        self.obey(status.launcher_history, status.launcher_files);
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
        self.read_news();
        // Nothing is asked for until the launcher has been opened.
        if self.opened {
            self.find_icons();
        }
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
        self.opened = true;
        self.asked.clear();
        // Without bars nobody says when something changes.
        self.refresh();
        self.list_apps();
        self.list_files();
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
        self.find_icons();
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
        let history = self.content.as_ref();
        if history.is_some_and(|content| content.status.launcher_history) {
            // Without it the order of the results is less useful, and nothing else.
            let _ = save_usage(&self.usage, self.launcher.usage());
        }
        let open = |program, arguments| {
            launch(program, arguments, drop).map_err(|error| error.to_string())
        };
        let outcome = match choice {
            // Windows itself tells the user if it cannot be opened.
            Choice::Open(target) | Choice::File(target) => open(target, String::new()),
            Choice::Settings(page) => open(format!("ms-settings:{page}"), String::new()),
            Choice::Run(program, arguments) => open(program, arguments),
            Choice::Copy(text) => copy_text(&text).map_err(|error| error.to_string()),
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
