//! Draws the bar and the launcher. The engine starts it, and it ends with the engine.

use std::collections::BTreeSet;
use std::io;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rheo_bar::{Action, Battery, CONTROL, Content, HEIGHT, PANEL_WIDTH, Panel};
use rheo_config::{Binding, Config, Paths};
use rheo_core::{Computer, Layout, Platform, Rect, WindowId};
use rheo_ipc::{BarModule, Request, Response, Status, ThemeName, decode, encode};
use rheo_launcher::{Choice, FIELD, Launcher, WIDTH};
use rheo_recovery::{load_usage, save_usage};
use rheo_render::{Attention, Color, Image, Language, Scene, Theme};
use rheo_settings::Settings;
use rheo_shortcuts::{Around, guide};
use rheo_windows::{
    ComputerWatch, Desktop, FieldColors, Glance, PaletteApp, PaletteShape, PanelApp, Parts,
    Process, Signal, Signals, Strip, StripApp, Wanted, WindowApp, WindowShape, allow_focus_change,
    app_name, call, clock, copy_text, enable_dpi_awareness, icon, installed_apps, language, launch,
    pipe_name, power, preferences, run_ui, user_files,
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
        settings: Signal::open(&pipe, "settings").map_err(say)?,
        control: Signal::open(&pipe, "control").map_err(say)?,
        guide: Signal::open(&pipe, "guide").map_err(say)?,
        guide_end: Signal::open(&pipe, "guide-end").map_err(say)?,
    };
    // Without it everything would be blurred, but still useful.
    let _ = enable_dpi_awareness();
    // Without it the order of the results is less useful, and nothing else.
    let usage = load_usage(&paths.launcher).unwrap_or_default();
    let layouts = Layout::ALL.map(Layout::name);
    let mut app = App {
        adjust: Adjust {
            pipe: pipe.clone(),
            file: paths.config,
            settings: Settings::new(language()),
            revision: None,
        },
        pipe,
        wanted: Wanted::Launcher,
        content: None,
        app: (0, String::new()),
        computer: None,
        details: None,
        panel: None,
        from_control: false,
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
    let window = WindowShape {
        width: rheo_settings::WIDTH,
        height: rheo_settings::HEIGHT,
    };
    run_ui(
        &mut app,
        HEIGHT,
        PANEL_WIDTH,
        shape,
        window,
        &signals,
        &engine,
    )
    .map_err(say)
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

/// Asks the engine for something.
fn ask(pipe: &str, request: &Request) -> Result<Response, String> {
    let line = encode(request)?;
    let answer = call(pipe, &line, TIMEOUT).map_err(|error| error.to_string())?;
    decode(&answer)
}

/// The colors that the user chose, in Windows and in Rheo.
fn theme(status: &Status) -> Theme {
    let preferences = preferences();
    if let Some(colors) = preferences.high_contrast {
        return Theme::high_contrast(colors);
    }
    let theme = match (status.theme, preferences.dark) {
        (ThemeName::Dark, _) | (ThemeName::System, true) => Theme::DARK,
        (ThemeName::Light, _) | (ThemeName::System, false) => Theme::LIGHT,
        (ThemeName::Amoled, _) => Theme::AMOLED,
    };
    let theme = match status.accent {
        Some(accent) => theme.with_accent(Color::rgb(accent)),
        None => theme,
    };
    if preferences.transparency {
        theme
    } else {
        theme.opaque()
    }
}

/// Follows some parts of the computer, unless it already does.
fn follow(pipe: &str, watch: &mut Option<(Parts, ComputerWatch)>, parts: Parts) {
    if watch.as_ref().is_some_and(|(now, _)| *now == parts) {
        return;
    }
    *watch = None;
    if parts == Parts::default() {
        return;
    }
    let Ok(changed) = Signal::open(pipe, "changed") else {
        return;
    };
    // Without it those parts are missing, and the rest works.
    let started = ComputerWatch::start(parts, move || changed.raise());
    *watch = started.ok().map(|started| (parts, started));
}

struct App {
    /// The window of the settings.
    adjust: Adjust,
    pipe: String,
    wanted: Wanted,
    content: Option<Content>,
    /// Last window in use, and the name of its application.
    app: (isize, String),
    /// Follows the parts of the computer that the bar shows.
    computer: Option<(Parts, ComputerWatch)>,
    /// Follows the rest of what the control center shows, while it is open.
    details: Option<(Parts, ComputerWatch)>,
    /// Panel under a bar, and the monitor of that bar.
    panel: Option<(Panel, String)>,
    /// The panel is the control center, or comes from it.
    from_control: bool,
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
        ask(&self.pipe, request)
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

    /// Follows what is in sight, and nothing else.
    fn follow_computer(&mut self, bar: bool, modules: &[BarModule]) {
        let shown = |module| bar && modules.contains(&module);
        let parts = Parts {
            volume: shown(BarModule::Volume),
            network: shown(BarModule::Network),
            bluetooth: shown(BarModule::Bluetooth),
            media: shown(BarModule::Media),
            load: shown(BarModule::Performance),
            ..Parts::default()
        };
        // Apart, so that the bar does not blink when the panel opens.
        let details = if self.from_control {
            Parts {
                volume: true,
                network: true,
                bluetooth: true,
                media: true,
                load: true,
                brightness: true,
                apps: true,
            }
            .without(parts)
        } else {
            Parts::default()
        };
        follow(&self.pipe, &mut self.computer, parts);
        follow(&self.pipe, &mut self.details, details);
    }

    /// What is known about the computer.
    fn computer(&self) -> Computer {
        let state = |watch: &Option<(Parts, ComputerWatch)>| {
            let watch = watch.as_ref();
            watch.map(|(_, watch)| watch.state()).unwrap_or_default()
        };
        state(&self.computer).or(state(&self.details))
    }

    /// Changes the panel that fills the window of the panels.
    fn show(&mut self, panel: Panel, monitor: String, from_control: bool) {
        self.panel = Some((panel, monitor));
        self.from_control = from_control;
        if let Some(status) = self.content.as_ref().map(|content| &content.status) {
            let (bar, modules) = (status.bar, status.bar_modules.clone());
            self.follow_computer(bar, &modules);
        }
        let (apps, computer) = (self.apps_in_panel(), self.computer());
        if let Some(content) = &mut self.content {
            content.apps = apps;
            content.computer = computer;
            content.from_control = from_control;
        }
        for (_, watch) in self.watches() {
            watch.look();
        }
    }

    fn watches(&self) -> impl Iterator<Item = &(Parts, ComputerWatch)> {
        self.computer.iter().chain(&self.details)
    }

    /// Names of the applications in the workspace whose panel is open.
    fn apps_in_panel(&self) -> Vec<String> {
        let Some((Panel::Workspace(number), _)) = self.panel else {
            return Vec::new();
        };
        let Ok(Response::Windows { windows }) = self.ask(&Request::Windows) else {
            return Vec::new();
        };
        let mut apps: Vec<String> = windows
            .into_iter()
            .filter(|window| window.workspace == Some(number))
            .map(|window| {
                let name = isize::try_from(window.id).ok();
                let name = name.and_then(|id| app_name(WindowId(id)));
                name.unwrap_or(window.process)
            })
            .collect();
        apps.sort();
        apps.dedup();
        apps
    }

    /// Does what a button of the bar or of a panel is for.
    fn perform(&self, action: Action) {
        match action {
            Action::Ask(request) | Action::Adjust(request) => {
                if request.moves_focus() {
                    allow_focus_change();
                }
                // The bar shows what the engine says, so a refusal changes
                // nothing.
                let _ = self.ask(&request);
            }
            Action::Order(order) => {
                // Only the one that follows that part obeys.
                for (_, watch) in self.watches() {
                    watch.order(order);
                }
            }
            Action::Open(address) => {
                allow_focus_change();
                // Windows itself tells the user if it cannot be opened.
                let _ = launch(address.into(), String::new(), drop);
            }
            Action::Show(_) => {}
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
        self.follow_computer(status.bar, &status.bar_modules);
        let theme = theme(&status);
        self.adjust.follow(theme, status.config_revision);
        self.content = Some(Content {
            status,
            workspaces,
            app: self.app_in_use(),
            layouts: Layout::ALL.map(|layout| layout.name().to_owned()).into(),
            apps: self.apps_in_panel(),
            computer: self.computer(),
            from_control: self.from_control,
            battery: power().map(|power| Battery {
                percent: power.percent,
                charging: power.plugged,
            }),
            clock: clock(),
            theme,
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

    fn activate(&mut self, strip: &Strip, id: u32, menu: bool) -> bool {
        let Some(content) = &self.content else {
            return false;
        };
        let action = match menu {
            true => content.menu(&strip.monitor, id),
            false => content.action(&strip.monitor, id),
        };
        self.panel = None;
        match action {
            Some(Action::Show(panel)) => {
                self.show(panel, strip.monitor.clone(), panel == Panel::Control);
                true
            }
            Some(action) => {
                self.perform(action);
                false
            }
            None => false,
        }
    }

    fn wheel(&mut self, _: &Strip, id: u32, steps: i32) {
        let content = self.content.as_ref();
        if let Some(action) = content.and_then(|content| content.wheel(id, steps)) {
            self.perform(action);
        }
    }

    fn control(&mut self, monitor: &str) -> u32 {
        self.show(Panel::Control, monitor.into(), true);
        CONTROL
    }

    fn guide(&mut self) -> Option<Glance> {
        // Without bars nobody says when something changes.
        self.refresh();
        let Response::Keys { bindings, .. } = self.ask(&Request::Keys).ok()? else {
            return None;
        };
        let bindings = bindings.into_iter().filter_map(|(chord, text)| {
            let action = rheo_config::Action::parse(&text).ok()?;
            Some((chord.parse().ok()?, Binding { action, text }))
        });
        let status = self.content.as_ref().map(|content| &content.status);
        let around = Around {
            tiling: status.is_some_and(|status| status.tiling),
            bar: status.is_some_and(|status| status.bar),
        };
        let guide = guide(&bindings.collect(), around, self.theme(), language());
        (!guide.scene.elements.is_empty()).then_some(Glance {
            scene: guide.scene,
            width: guide.width,
            height: guide.height,
        })
    }

    fn panel_closed(&mut self) {
        self.panel = None;
        self.from_control = false;
        // Nobody looks at it any more.
        self.details = None;
    }
}

impl App {
    fn panel_action(&self, id: u32) -> Option<Action> {
        let (panel, monitor) = self.panel.as_ref()?;
        self.content.as_ref()?.panel_action(*panel, monitor, id)
    }
}

impl PanelApp for App {
    fn panel(&self, attention: Attention) -> Option<Scene> {
        let (panel, monitor) = self.panel.as_ref()?;
        self.content.as_ref()?.panel(*panel, monitor, attention)
    }

    fn panel_name(&self) -> &'static str {
        match (&self.content, &self.panel) {
            (Some(content), Some((panel, _))) => content.panel_name(*panel),
            _ => "Rheo",
        }
    }

    fn keeps_panel(&self, id: u32) -> bool {
        let action = self.panel_action(id);
        action.is_none_or(|action| action.keeps_panel())
    }

    fn press(&mut self, id: u32) {
        match self.panel_action(id) {
            Some(Action::Show(panel)) => {
                if let Some((_, monitor)) = self.panel.take() {
                    self.show(panel, monitor, self.from_control);
                }
            }
            Some(action) => self.perform(action),
            None => {}
        }
    }

    fn slide(&mut self, id: u32, amount: u8, _: bool) {
        let Some((panel, monitor)) = &self.panel else {
            return;
        };
        let content = self.content.as_ref();
        let action = content.and_then(|content| content.panel_amount(*panel, monitor, id, amount));
        if let Some(action) = action {
            self.perform(action);
        }
    }
}

/// Fills the window of the settings.
struct Adjust {
    pipe: String,
    /// The configuration of the user.
    file: PathBuf,
    settings: Settings,
    /// Configuration of the engine when the file was last read. `None` until
    /// the window opens for the first time.
    revision: Option<u64>,
}

impl Adjust {
    fn follow(&mut self, theme: Theme, revision: u64) {
        self.settings.theme = theme;
        if self.revision.is_some_and(|known| known != revision) {
            self.revision = Some(revision);
            self.read();
        }
    }

    /// Looks at the file, which is what the window shows.
    fn read(&mut self) {
        let text = match std::fs::read_to_string(&self.file) {
            Ok(text) => Ok(text),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
            Err(error) => Err(error.to_string()),
        };
        self.settings.has_file = self.file.exists();
        let config = text.and_then(|text| Config::parse(&text).map_err(|e| e.to_string()));
        match config {
            Ok(config) => self.settings.set_config(config),
            Err(_) => {
                let text = match self.settings.language {
                    Language::English => "The configuration file has a mistake. Open it to fix it.",
                    Language::Spanish => "El archivo de configuración tiene un error. Ábrelo.",
                };
                self.settings.problem = Some(text.into());
            }
        }
    }

    fn perform(&mut self, action: Option<rheo_settings::Action>) {
        match action {
            None => {}
            Some(rheo_settings::Action::OpenFile) => {
                allow_focus_change();
                // Windows itself tells the user if it cannot be opened.
                let file = format!("\"{}\"", self.file.display());
                let _ = launch("notepad.exe".into(), file, drop);
            }
            Some(rheo_settings::Action::Change(changes)) => {
                // Each one is valid by itself, so it can stop at any of them.
                let outcome = changes.into_iter().try_for_each(|(key, value)| {
                    match ask(&self.pipe, &Request::Configure { key, value }) {
                        Ok(Response::Error { message }) | Err(message) => Err(message),
                        Ok(_) => Ok(()),
                    }
                });
                self.read();
                if let Err(message) = outcome {
                    let said = match self.settings.language {
                        Language::English => "It did not work",
                        Language::Spanish => "No se pudo",
                    };
                    let reason = message.lines().next().unwrap_or_default();
                    self.settings.problem = Some(format!("{said}: {reason}"));
                }
            }
        }
    }
}

impl PanelApp for Adjust {
    fn panel(&self, attention: Attention) -> Option<Scene> {
        Some(self.settings.scene(attention))
    }

    fn panel_name(&self) -> &'static str {
        self.settings.title()
    }

    fn keeps_panel(&self, _: u32) -> bool {
        true
    }

    fn press(&mut self, id: u32) {
        let action = self.settings.press(id);
        self.perform(action);
    }

    fn slide(&mut self, id: u32, amount: u8, done: bool) {
        let action = self.settings.slide(id, amount, done);
        self.perform(action);
    }

    fn key(&mut self, code: u16) -> bool {
        self.settings.key(code)
    }
}

impl WindowApp for App {
    fn window_opening(&mut self) {
        let status = self.content.as_ref().map(|content| &content.status);
        self.adjust.revision = Some(status.map_or(0, |status| status.config_revision));
        self.adjust.settings.problem = None;
        self.adjust.read();
    }

    fn window(&mut self) -> &mut impl PanelApp {
        &mut self.adjust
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
