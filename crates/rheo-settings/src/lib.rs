//! What the settings window shows and what each part of it does.
//!
//! It shows the configuration file and asks to change it, one setting at a
//! time, so the file and the window cannot say different things.

mod shortcuts;

use rheo_config::{Change, Config, Keyboard};
use rheo_ipc::{BarModule, ThemeName};
use rheo_layout::Layout;
use rheo_render::{Area, Attention, Color, Element, Language, NOTICE, Role, Scene, Theme};

/// Width of the window, in logical units.
pub const WIDTH: f32 = 640.0;
/// Height of the window, in logical units.
pub const HEIGHT: f32 = 470.0;

const MARGIN: f32 = 14.0;
const SIDE: f32 = 160.0;
const GAP: f32 = 6.0;
const ROW: f32 = 34.0;
/// Identifier of the button that opens the file, after those of the pages.
const OPEN_FILE: u32 = 50;
const LINE: f32 = 24.0;

const CHECK: char = '\u{E73E}';
const FILE: char = '\u{E8A5}';

/// Colors offered for what is active. Any other can be written in the file.
const ACCENTS: [(&str, &str, u32); 7] = [
    ("Teal", "Turquesa", 0x2FA598),
    ("Blue", "Azul", 0x4C8DF6),
    ("Purple", "Morado", 0x9A72E8),
    ("Pink", "Rosa", 0xDB5FA0),
    ("Red", "Rojo", 0xDE5A55),
    ("Orange", "Naranja", 0xD67D28),
    ("Green", "Verde", 0x4F9E56),
];

/// A part of the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Start,
    Appearance,
    Tiling,
    Bar,
    Launcher,
    Shortcuts,
}

const PAGES: [(Page, char, &str, &str); 6] = [
    (Page::Start, '\u{E7E8}', "At startup", "Al iniciar"),
    (Page::Appearance, '\u{E790}', "Appearance", "Apariencia"),
    (Page::Tiling, '\u{E80A}', "Windows", "Ventanas"),
    (Page::Bar, '\u{E90E}', "Bar", "Barra"),
    (Page::Launcher, '\u{E721}', "Launcher", "Lanzador"),
    (Page::Shortcuts, '\u{E765}', "Shortcuts", "Atajos"),
];

/// What the user wants after using the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Change the configuration file, in this order.
    Change(Vec<Change>),
    /// Open the configuration file.
    OpenFile,
    /// Open Rheo when the user signs in, or stop doing it.
    Autostart(bool),
}

/// What a button does.
enum Press {
    Go(Page),
    Shortcuts(shortcuts::Step),
    Do(Action),
}

/// The contents of the window.
#[derive(Debug, Clone)]
pub struct Settings {
    /// Colors.
    pub theme: Theme,
    /// Language of the texts.
    pub language: Language,
    /// Something that went wrong.
    pub problem: Option<String>,
    /// The file cannot be understood, so what is shown may not be true.
    pub broken: bool,
    /// There is a configuration file, which can be opened.
    pub has_file: bool,
    /// Whether Rheo opens when the user signs in.
    pub autostart: bool,
    page: Page,
    config: Config,
    /// Slider that the user is moving, and where it is.
    moving: Option<(&'static str, u8)>,
    shortcuts: shortcuts::Page,
}

impl Settings {
    /// Shows the first page.
    pub fn new(language: Language) -> Self {
        Self {
            theme: Theme::DARK,
            language,
            problem: None,
            broken: false,
            has_file: false,
            autostart: false,
            page: Page::Start,
            config: Config::default(),
            moving: None,
            shortcuts: shortcuts::Page::default(),
        }
    }

    /// The configuration file says this now.
    pub fn set_config(&mut self, config: Config) {
        self.config = config;
        self.broken = false;
        self.moving = None;
    }

    /// What the window shows.
    pub fn scene(&self, attention: Attention) -> Scene {
        Scene {
            background: self.theme.opaque().surface,
            elements: self.sheet(attention).elements,
        }
        .with_clear_focus(self.theme.focus)
    }

    /// Name of the window.
    pub fn title(&self) -> &'static str {
        self.say("Rheo Settings", "Ajustes de Rheo")
    }

    /// The user pressed a button.
    pub fn press(&mut self, id: u32) -> Option<Action> {
        let mut sheet = self.sheet(Attention::default());
        let index = sheet.elements.iter().position(|e| e.id == id)?;
        self.problem = None;
        match sheet.presses.swap_remove(index)? {
            Press::Go(page) => {
                self.page = page;
                self.shortcuts.editing = None;
                None
            }
            Press::Shortcuts(step) => {
                self.shortcuts.follow(step);
                None
            }
            Press::Do(action) => {
                if matches!(action, Action::Change(_)) {
                    self.shortcuts.editing = None;
                }
                Some(action)
            }
        }
    }

    /// The user pressed a key. Returns whether it was for a shortcut.
    pub fn key(&mut self, code: u16) -> bool {
        self.shortcuts.key(code)
    }

    /// The user moved a slider. Nothing changes until they are `done`.
    pub fn slide(&mut self, id: u32, amount: u8, done: bool) -> Option<Action> {
        let sheet = self.sheet(Attention::default());
        let index = sheet.elements.iter().position(|e| e.id == id)?;
        let (key, least, most) = sheet.sliders.into_iter().nth(index)??;
        let amount = amount.clamp(least, most);
        self.problem = None;
        self.moving = Some((key, amount));
        done.then(|| Action::Change(vec![(key.into(), Some(amount.to_string()))]))
    }

    fn say(&self, english: &'static str, spanish: &'static str) -> &'static str {
        match self.language {
            Language::English => english,
            Language::Spanish => spanish,
        }
    }

    /// Amount of a slider, also while the user is moving it.
    fn amount(&self, key: &str, saved: u8) -> u8 {
        let moving = self.moving.filter(|(moving, _)| *moving == key);
        moving.map_or(saved, |(_, amount)| amount)
    }

    fn sheet(&self, attention: Attention) -> Sheet {
        let mut sheet = Sheet {
            theme: self.theme,
            attention,
            on: self.say("on", "encendido"),
            off: self.say("off", "apagado"),
            left: MARGIN,
            width: SIDE,
            top: MARGIN,
            next: 1,
            elements: Vec::new(),
            presses: Vec::new(),
            sliders: Vec::new(),
        };
        for (page, icon, english, spanish) in PAGES {
            let text = self.say(english, spanish);
            let on = page == self.page;
            sheet.choice(text, on, Press::Go(page)).icon = Some(icon);
            sheet.next_row(ROW);
        }
        if self.has_file {
            sheet.top = HEIGHT - MARGIN - ROW;
            sheet.next = OPEN_FILE;
            let text = self.say("Open the file", "Abrir el archivo");
            let press = Press::Do(Action::OpenFile);
            sheet.push(ROW, Role::Button, text, Some(press)).icon = Some(FILE);
        }
        sheet.left = MARGIN + SIDE + MARGIN;
        sheet.width = WIDTH - MARGIN - sheet.left;
        let broken = self.say(
            "The configuration file has a mistake. Open it to fix it.",
            "El archivo de configuración tiene un error. Ábrelo.",
        );
        let broken = self.broken.then_some(broken);
        if let Some(problem) = self.problem.as_deref().or(broken) {
            sheet.top = HEIGHT - MARGIN - LINE;
            sheet.next = NOTICE;
            sheet.push(LINE, Role::Text, problem, None);
        }
        sheet.top = MARGIN;
        // The same place in another page is another thing.
        sheet.next = 100 * (self.page as u32 + 1);
        match self.page {
            Page::Start => self.start(&mut sheet),
            Page::Appearance => self.appearance(&mut sheet),
            Page::Tiling => self.tiling(&mut sheet),
            Page::Bar => self.bar(&mut sheet),
            Page::Launcher => self.launcher(&mut sheet),
            Page::Shortcuts => self.shortcuts(&mut sheet),
        }
        sheet
    }

    fn start(&self, sheet: &mut Sheet) {
        let config = &self.config;
        let text = self.say("Open Rheo with Windows", "Abrir Rheo con Windows");
        let press = Press::Do(Action::Autostart(!self.autostart));
        sheet.choice(text, self.autostart, press);
        sheet.next_row(ROW);
        sheet.title(self.say("When Rheo starts", "Cuando Rheo empieza"));
        for (text, key, on) in [
            (
                self.say(
                    "Arrange the windows (tiling)",
                    "Ordenar las ventanas (tiling)",
                ),
                "tiling.enabled",
                config.tiling.enabled,
            ),
            (
                self.say("Use the shortcuts", "Usar los atajos de teclado"),
                "keyboard.enabled",
                config.keyboard.enabled,
            ),
            (
                self.say("Show the bar", "Mostrar la barra"),
                "bar.enabled",
                config.bar.enabled,
            ),
            (
                self.say(
                    "Show the dock with the applications",
                    "Mostrar el dock con los programas",
                ),
                "dock.enabled",
                config.dock.enabled,
            ),
        ] {
            sheet.switch(text, key, on);
        }
        sheet.line(self.say(
            "What you change here also happens now.",
            "Lo que cambies aquí también ocurre ahora.",
        ));
        sheet.title(self.say("While using the shortcuts", "Con los atajos encendidos"));
        let on = config.keyboard.guide_ms > 0;
        let text = self.say(
            "Show them while SUPER is held",
            "Mostrarlos al mantener SUPER",
        );
        let time = if on { 0 } else { Keyboard::default().guide_ms };
        sheet.choice(text, on, set("keyboard.guide_ms", time.to_string()));
        sheet.next_row(ROW);
    }

    fn appearance(&self, sheet: &mut Sheet) {
        let chosen = &self.config.appearance;
        sheet.title(self.say("Theme", "Tema"));
        let themes = ThemeName::ALL.map(|theme| {
            let text = match theme {
                ThemeName::System => self.say("As Windows", "Como Windows"),
                ThemeName::Dark => self.say("Dark", "Oscuro"),
                ThemeName::Light => self.say("Light", "Claro"),
                ThemeName::Amoled => self.say("Pure black", "Negro puro"),
            };
            let press = set("appearance.theme", quoted(theme.name()));
            (text, theme == chosen.theme, press)
        });
        sheet.choices(2, themes);
        sheet.title(self.say("Color of what is active", "Color de lo que está activo"));
        let current = chosen.accent();
        let mut all = [None; ACCENTS.len() + 1];
        for (place, accent) in all.iter_mut().skip(1).zip(ACCENTS) {
            *place = Some(accent);
        }
        sheet.grid(2, all, |sheet, accent| {
            let Some((english, spanish, rgb)) = accent else {
                let automatic = self.say("Of the theme", "Del tema");
                let press = set("appearance.accent", quoted(""));
                sheet.choice(automatic, current.is_none(), press);
                return;
            };
            let text = self.say(english, spanish);
            let on = current == Some(rgb);
            let press = set("appearance.accent", quoted(&format!("#{rgb:06X}")));
            let theme = sheet.theme.with_accent(Color::rgb(rgb));
            let element = sheet.choice(text, on, press);
            element.fill = Some(theme.accent);
            element.ink = theme.on_accent;
        });
    }

    fn tiling(&self, sheet: &mut Sheet) {
        let tiling = &self.config.tiling;
        sheet.title(self.say("Usual layout", "Distribución habitual"));
        let layouts = Layout::ALL.map(|layout| {
            let press = set("tiling.layout", quoted(layout.name()));
            (layout.name(), layout == tiling.layout(), press)
        });
        sheet.choices(2, layouts);
        let saved = u8::try_from(tiling.gap).unwrap_or(u8::MAX);
        let name = self.say("Space between windows", "Separación entre ventanas");
        let gap = self.amount("tiling.gap", saved);
        sheet.slider(name, "", "tiling.gap", gap, (0, 100));
        let name = self.say("Width of the main window", "Ancho de la ventana principal");
        let share = self.amount("tiling.master_percent", tiling.master_percent);
        sheet.slider(name, " %", "tiling.master_percent", share, (10, 90));
        sheet.line(self.say(
            "The main window is the one of master-stack.",
            "La ventana principal es la de master-stack.",
        ));
    }

    fn bar(&self, sheet: &mut Sheet) {
        let shown = &self.config.bar.modules;
        sheet.title(self.say("On the right side", "En el lado derecho"));
        let modules = BarModule::ALL.map(|module| {
            let press = set("bar.modules", list(&toggled(shown, module)));
            (self.module(module), shown.contains(&module), press)
        });
        sheet.choices(2, modules);
        sheet.line(self.say(
            "The order can be changed in the file.",
            "El orden se puede cambiar en el archivo.",
        ));
    }

    fn launcher(&self, sheet: &mut Sheet) {
        let launcher = &self.config.launcher;
        sheet.title(self.say("When searching", "Al buscar"));
        let files = self.say("Look for files too", "Buscar también archivos");
        sheet.switch(files, "launcher.files", launcher.files);
        sheet.line(self.say(
            "Only their names, and only in your folders.",
            "Solo sus nombres, y solo en tus carpetas.",
        ));
        let history = self.say(
            "Offer first what I choose most",
            "Ofrecer primero lo que más elijo",
        );
        sheet.switch(history, "launcher.history", launcher.history);
        sheet.line(self.say(
            "The count stays here. Turning it off deletes it.",
            "La cuenta no sale de aquí. Al apagarlo se borra.",
        ));
    }

    fn module(&self, module: BarModule) -> &'static str {
        match module {
            BarModule::Media => self.say("Media", "Multimedia"),
            BarModule::Performance => self.say("Performance", "Rendimiento"),
            BarModule::Layout => self.say("Layout", "Distribución"),
            BarModule::Tiling => "Tiling",
            BarModule::Shortcuts => self.say("Shortcuts", "Atajos"),
            BarModule::Network => self.say("Network", "Red"),
            BarModule::Bluetooth => "Bluetooth",
            BarModule::Volume => self.say("Volume", "Volumen"),
            BarModule::Battery => self.say("Battery", "Batería"),
            BarModule::Control => self.say("Control center", "Centro de control"),
            BarModule::Clock => self.say("Clock", "Reloj"),
        }
    }
}

fn set(key: &'static str, value: String) -> Press {
    Press::Do(Action::Change(vec![(key.into(), Some(value))]))
}

/// None of the texts written here needs to be escaped.
fn quoted(text: &str) -> String {
    format!("\"{text}\"")
}

fn list(modules: &[BarModule]) -> String {
    let names: Vec<String> = modules.iter().map(|module| quoted(module.name())).collect();
    format!("[{}]", names.join(", "))
}

/// Takes a module out, or puts it before those that usually follow it.
fn toggled(shown: &[BarModule], module: BarModule) -> Vec<BarModule> {
    let mut modules = shown.to_vec();
    if modules.contains(&module) {
        modules.retain(|other| *other != module);
        return modules;
    }
    let place = |module| BarModule::ALL.iter().position(|other| *other == module);
    let next = modules
        .iter()
        .position(|other| place(*other) > place(module));
    modules.insert(next.unwrap_or(modules.len()), module);
    modules
}

/// The parts of the window, in order, with what each one does.
struct Sheet {
    theme: Theme,
    attention: Attention,
    on: &'static str,
    off: &'static str,
    /// Place of the next element.
    left: f32,
    width: f32,
    top: f32,
    /// Identifier of the next element. The focus stays with it, so it cannot
    /// depend on what comes and goes before it.
    next: u32,
    elements: Vec<Element>,
    presses: Vec<Option<Press>>,
    /// Setting of each slider, with its least and its most.
    sliders: Vec<Option<(&'static str, u8, u8)>>,
}

impl Sheet {
    fn push(&mut self, height: f32, role: Role, text: &str, press: Option<Press>) -> &mut Element {
        let id = self.next;
        self.next += 1;
        let hovered = self.attention.hovered == Some(id);
        let border = if self.attention.focused == Some(id) {
            Some(self.theme.focus)
        } else {
            (hovered && role == Role::Button).then_some(self.theme.muted)
        };
        self.elements.push(Element {
            id,
            area: Area {
                left: self.left,
                top: self.top,
                width: self.width,
                height,
            },
            role,
            name: text.into(),
            text: text.into(),
            icon: None,
            image: None,
            centered: false,
            ink: self.theme.text,
            fill: None,
            border,
        });
        self.presses.push(press);
        self.sliders.push(None);
        let last = self.elements.len() - 1;
        &mut self.elements[last]
    }

    fn next_row(&mut self, height: f32) {
        self.top += height + GAP;
    }

    fn title(&mut self, text: &str) {
        self.push(LINE, Role::Text, text, None);
        self.next_row(LINE);
    }

    fn line(&mut self, text: &str) {
        let muted = self.theme.muted;
        self.push(LINE, Role::Text, text, None).ink = muted;
        self.next_row(LINE);
    }

    /// A button for something that can be on.
    fn choice(&mut self, text: &str, on: bool, press: Press) -> &mut Element {
        let theme = self.theme;
        let state = if on { self.on } else { self.off };
        let element = self.push(ROW, Role::Button, text, Some(press));
        element.name = format!("{text}: {state}");
        // Without the mark, its place is kept, so that texts are aligned.
        element.icon = Some(if on { CHECK } else { ' ' });
        element.fill = Some(if on { theme.accent } else { theme.raised });
        if on {
            element.ink = theme.on_accent;
        }
        element
    }

    fn switch(&mut self, text: &str, key: &'static str, on: bool) {
        self.choice(text, on, set(key, (!on).to_string()));
        self.next_row(ROW);
    }

    fn choices<const N: usize>(&mut self, columns: usize, all: [(&str, bool, Press); N]) {
        self.grid(columns, all, |sheet, (text, on, press)| {
            sheet.choice(text, on, press);
        });
    }

    /// Two things in a row, the first one with this part of the width.
    fn pair(&mut self, part: f32, first: impl FnOnce(&mut Self), second: impl FnOnce(&mut Self)) {
        let (left, width) = (self.left, self.width);
        self.width = width * part;
        first(self);
        self.left = left + self.width + GAP;
        self.width = width - self.width - GAP;
        second(self);
        self.next_row(ROW);
        (self.left, self.width) = (left, width);
    }

    /// Up to two ordinary buttons in a row.
    fn buttons(&mut self, all: Vec<(&str, Press)>) {
        let (left, width) = (self.left, self.width);
        self.width = (width - GAP) / 2.0;
        for (text, press) in all {
            let raised = self.theme.raised;
            let button = self.push(ROW, Role::Button, text, Some(press));
            button.fill = Some(raised);
            button.centered = true;
            self.left += self.width + GAP;
        }
        self.next_row(ROW);
        (self.left, self.width) = (left, width);
    }

    /// Puts things side by side, in as many rows as needed.
    fn grid<T, const N: usize>(
        &mut self,
        columns: usize,
        all: [T; N],
        mut add: impl FnMut(&mut Self, T),
    ) {
        let (left, width) = (self.left, self.width);
        let count = columns as f32;
        self.width = (width - GAP * (count - 1.0)) / count;
        for (index, what) in all.into_iter().enumerate() {
            let column = index % columns;
            if index > 0 && column == 0 {
                self.next_row(ROW);
            }
            self.left = left + (self.width + GAP) * column as f32;
            add(self, what);
        }
        self.next_row(ROW);
        (self.left, self.width) = (left, width);
    }

    fn slider(
        &mut self,
        name: &str,
        unit: &str,
        key: &'static str,
        amount: u8,
        (least, most): (u8, u8),
    ) {
        let theme = self.theme;
        self.title(&format!("{name}: {amount}{unit}"));
        let element = self.push(ROW, Role::Slider(amount.min(100)), "", None);
        element.name = name.into();
        element.ink = theme.accent;
        element.fill = Some(theme.muted);
        if let Some(slider) = self.sliders.last_mut() {
            *slider = Some((key, least, most));
        }
        self.next_row(ROW);
    }
}

#[cfg(test)]
mod tests {
    use rheo_config::{EXAMPLE, edit};

    use super::*;

    fn settings() -> Settings {
        let mut settings = Settings::new(Language::Spanish);
        settings.has_file = true;
        settings
    }

    /// Goes to a page as the user does.
    fn go(settings: &mut Settings, page: Page) {
        let index = PAGES.iter().position(|(other, ..)| *other == page);
        assert_eq!(settings.press(index.unwrap() as u32 + 1), None);
        assert_eq!(settings.page, page);
    }

    fn id(settings: &Settings, name: &str) -> u32 {
        let scene = settings.scene(Attention::default());
        let mut all = scene.elements.iter();
        let found = all.find(|element| element.role.is_control() && element.name.starts_with(name));
        found.unwrap_or_else(|| panic!("no {name}")).id
    }

    /// Does what the engine would do.
    fn apply(settings: &mut Settings, action: Action) {
        let Action::Change(changes) = action else {
            panic!("{action:?}");
        };
        let mut text = EXAMPLE.to_owned();
        for (key, value) in changes {
            text = edit(&text, &key, value.as_deref()).unwrap();
        }
        settings.set_config(Config::parse(&text).unwrap());
    }

    #[test]
    fn everything_fits_and_nothing_overlaps() {
        for language in [Language::English, Language::Spanish] {
            for (page, ..) in PAGES {
                let mut settings = settings();
                settings.language = language;
                go(&mut settings, page);
                settings.problem = Some("No se pudo".into());
                let elements = settings.scene(Attention::default()).elements;
                for (index, a) in elements.iter().enumerate() {
                    assert!(!a.name.is_empty());
                    assert!(a.area.right() <= WIDTH - MARGIN + 0.1, "{a:?}");
                    assert!(a.area.bottom() <= HEIGHT - MARGIN + 0.1, "{a:?}");
                    for b in &elements[index + 1..] {
                        assert_ne!(a.id, b.id);
                        let apart = a.area.right() <= b.area.left
                            || b.area.right() <= a.area.left
                            || a.area.bottom() <= b.area.top
                            || b.area.bottom() <= a.area.top;
                        assert!(apart, "{a:?} {b:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn every_button_asks_for_something_that_the_file_accepts() {
        for (page, ..) in PAGES {
            let mut settings = settings();
            go(&mut settings, page);
            for element in settings.scene(Attention::default()).elements {
                let action = match element.role {
                    Role::Text => continue,
                    Role::Button => settings.clone().press(element.id),
                    Role::Slider(_) => settings.clone().slide(element.id, 33, true),
                };
                match action {
                    // Those of the side, and those that only change the page.
                    None => assert!(element.id <= PAGES.len() as u32 || page == Page::Shortcuts),
                    Some(Action::OpenFile) => {}
                    Some(Action::Autostart(on)) => assert!(on && page == Page::Start),
                    Some(Action::Change(changes)) => {
                        for (key, value) in changes {
                            edit(EXAMPLE, &key, value.as_deref()).unwrap();
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_switch_turns_on_and_off() {
        let mut settings = settings();
        let button = id(&settings, "Mostrar la barra: apagado");
        let action = settings.press(button).unwrap();
        apply(&mut settings, action);
        assert!(settings.config.bar.enabled);
        assert_eq!(id(&settings, "Mostrar la barra: encendido"), button);
    }

    #[test]
    fn opening_with_windows_is_not_in_the_file() {
        let mut settings = settings();
        settings.autostart = true;
        let button = id(&settings, "Abrir Rheo con Windows: encendido");
        assert_eq!(settings.press(button), Some(Action::Autostart(false)));
    }

    #[test]
    fn what_comes_and_goes_does_not_move_the_focus() {
        let mut settings = settings();
        let names = |settings: &Settings| {
            let elements = settings.scene(Attention::default()).elements;
            let buttons = elements.into_iter().filter(|e| e.role == Role::Button);
            buttons.map(|e| (e.id, e.name)).collect::<Vec<_>>()
        };
        for (page, ..) in PAGES {
            go(&mut settings, page);
            settings.has_file = false;
            let before = names(&settings);
            settings.has_file = true;
            settings.problem = Some("No se pudo".into());
            let after = names(&settings);
            assert!(before.iter().all(|button| after.contains(button)));
        }
        // It is another thing, even in the same place.
        go(&mut settings, Page::Shortcuts);
        let list = names(&settings);
        let (row, _) = list
            .iter()
            .find(|(_, name)| name.contains("SUPER"))
            .unwrap();
        settings.press(*row);
        let shared = names(&settings);
        let shared = shared.iter().filter(|(id, _)| *id >= 100);
        assert!(
            shared
                .clone()
                .all(|(id, _)| list.iter().all(|(other, _)| other != id))
        );
    }

    #[test]
    fn a_broken_file_is_said_until_it_is_fixed() {
        let mut settings = settings();
        settings.broken = true;
        go(&mut settings, Page::Bar);
        let scene = settings.scene(Attention::default());
        assert!(scene.element(NOTICE).unwrap().name.contains("error"));
        settings.set_config(Config::default());
        let scene = settings.scene(Attention::default());
        assert!(scene.element(NOTICE).is_none());
    }

    #[test]
    fn a_slider_changes_the_file_only_at_the_end() {
        let mut settings = settings();
        go(&mut settings, Page::Tiling);
        let slider = id(&settings, "Ancho");
        assert_eq!(settings.slide(slider, 2, false), None);
        let shown = |settings: &Settings| {
            let scene = settings.scene(Attention::default());
            scene.element(slider).unwrap().role
        };
        // Not less than what the file accepts.
        assert_eq!(shown(&settings), Role::Slider(10));
        let action = settings.slide(slider, 70, true).unwrap();
        apply(&mut settings, action);
        assert_eq!(shown(&settings), Role::Slider(70));
        assert_eq!(settings.slide(1, 5, true), None);
    }

    #[test]
    fn modules_return_to_their_usual_place() {
        use BarModule::{Clock, Media, Tiling, Volume};
        assert_eq!(toggled(&[Media, Volume, Clock], Volume), [Media, Clock]);
        assert_eq!(toggled(&[Media, Clock], Volume), [Media, Volume, Clock]);
        assert_eq!(toggled(&[Clock, Media], Tiling), [Tiling, Clock, Media]);
        assert_eq!(toggled(&[], Clock), [Clock]);
    }
}
