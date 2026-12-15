//! Contents of the launcher and what each result does.
//!
//! It knows nothing about Windows: it receives the installed applications and
//! what the user has typed, and returns a [`Scene`] and a [`Choice`].

mod calculator;

use std::collections::BTreeMap;
use std::sync::Arc;

use rheo_ipc::Request;
use rheo_render::{Area, Attention, Element, Image, Language, Role, Scene, Theme};
use rheo_search::{Entry, SETTINGS, commands, search, search_surely};

/// Width of the launcher, in logical units.
pub const WIDTH: f32 = 640.0;

/// Place of the text field, in logical units.
pub const FIELD: Area = Area {
    left: 48.0,
    top: 14.0,
    width: WIDTH - 48.0 - 16.0,
    height: 28.0,
};

/// More results than these are not read; it is faster to type another letter.
const LIMIT: usize = 8;
/// Of them, how many may be files.
const FILES: usize = 3;
/// With fewer letters, the files found would be there by chance.
const FILE_LETTERS: usize = 3;

const MARGIN: f32 = 8.0;
const HEADER: f32 = 56.0;
const ROW: f32 = 38.0;

/// Icons kept in memory.
const ICONS: usize = 300;

/// Days without use after which an application is forgotten.
const MEMORY: u32 = 180;

// Symbols of the font "Segoe Fluent Icons", part of Windows 11.
const MAGNIFIER: char = '\u{E721}';
const APP: char = '\u{E71D}';
const COMMAND: char = '\u{E756}';
const SETTING: char = '\u{E713}';
const FILE: char = '\u{E7C3}';
const SUM: char = '\u{E8EF}';
const RUN: char = '\u{E768}';

// Results use their position, from 1, as identifier.
const LABEL: u32 = 100;
const MESSAGE: u32 = 101;

/// What the user chose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    /// Open this application.
    Open(String),
    /// Open this file or folder.
    File(String),
    /// Open this page of Settings.
    Settings(&'static str),
    /// Copy this result.
    Copy(String),
    /// Run this program, with these arguments.
    Run(String, String),
    /// Ask this of the engine.
    Ask(Request),
}

/// How many times each result was chosen, and the day of the last one, counted
/// from any fixed date.
pub type Usage = BTreeMap<String, (u32, u32)>;

/// State of the launcher.
pub struct Launcher {
    language: Language,
    layouts: Vec<String>,
    /// Names and targets. `None` until they are known.
    apps: Option<Vec<(String, String)>>,
    files: Vec<Entry<String>>,
    /// By application or file.
    icons: BTreeMap<String, Arc<Image>>,
    history: bool,
    usage: Usage,
    entries: Vec<Entry<Choice>>,
    typed: String,
    /// Titles and what they do, best first.
    found: Vec<(String, Choice)>,
    problem: Option<String>,
}

impl Launcher {
    /// A launcher that does not know the installed applications yet.
    pub fn new(language: Language, layouts: &[&str], usage: Usage, today: u32) -> Self {
        let mut launcher = Self {
            language,
            layouts: layouts.iter().map(|&name| name.to_owned()).collect(),
            apps: None,
            files: Vec::new(),
            icons: BTreeMap::new(),
            history: true,
            usage,
            entries: Vec::new(),
            typed: String::new(),
            found: Vec::new(),
            problem: None,
        };
        launcher.prepare(today);
        launcher
    }

    /// Says which applications there are, by name and target.
    pub fn set_apps(&mut self, apps: Vec<(String, String)>, today: u32) {
        if self.apps.as_ref() != Some(&apps) {
            self.apps = Some(apps);
            self.prepare(today);
        }
    }

    /// Says which files there are, by name, folder and path.
    pub fn set_files(&mut self, files: Vec<(String, String, String)>) {
        let entry = |(name, folder, path): (String, String, String)| {
            Entry::new(&format!("{name}  ·  {folder}"), path)
                .found_only_by(&name)
                .without_initials()
        };
        self.files = files.into_iter().map(entry).collect();
        self.find();
    }

    /// Says whether to remember what is chosen. Without it, all is forgotten.
    pub fn set_history(&mut self, history: bool, today: u32) {
        if history != self.history {
            self.history = history;
            self.usage.clear();
            self.prepare(today);
        }
    }

    /// Applications and files in sight whose icon is not known.
    pub fn missing_icons(&self) -> Vec<String> {
        let targets = self.found.iter().filter_map(|(_, choice)| match choice {
            Choice::Open(target) | Choice::File(target) => Some(target),
            _ => None,
        });
        let missing = targets.filter(|target| !self.icons.contains_key(*target));
        missing.cloned().collect()
    }

    /// Says how an application or a file looks.
    pub fn set_icon(&mut self, target: String, icon: Image) {
        // Files come and go: their icons must not be kept forever.
        if self.icons.len() >= ICONS {
            self.icons.clear();
        }
        self.icons.insert(target, Arc::new(icon));
    }

    /// Says what the user has typed so far.
    pub fn set_typed(&mut self, typed: &str) {
        typed.clone_into(&mut self.typed);
        self.problem = None;
        self.find();
    }

    /// Shows why the last choice did not work, until the user types.
    pub fn set_problem(&mut self, problem: String) {
        self.problem = Some(problem);
    }

    /// What a result does. Counts as a use of it, unless it is a file, a sum or
    /// a program by name: those would say too much about the user.
    pub fn choose(&mut self, id: u32, today: u32) -> Option<Choice> {
        let index = usize::try_from(id).ok()?.checked_sub(1)?;
        let (_, choice) = self.found.get(index)?.clone();
        let Some(key) = key(&choice).filter(|_| self.history) else {
            return Some(choice);
        };
        let (uses, day) = self.usage.entry(key).or_default();
        *uses = uses.saturating_add(1);
        *day = today;
        self.usage
            .retain(|_, (_, day)| today.saturating_sub(*day) <= MEMORY);
        self.prepare(today);
        Some(choice)
    }

    /// What has been chosen so far, to remember it.
    pub fn usage(&self) -> &Usage {
        &self.usage
    }

    /// What to show. The focused element is the selected result.
    pub fn scene(&self, theme: Theme, attention: Attention) -> Scene {
        // The text field takes the opaque color of the surface.
        let theme = theme.opaque();
        let plain = |id, area, text: &str, icon| Element {
            id,
            area,
            role: Role::Text,
            name: text.into(),
            text: text.into(),
            icon,
            image: None,
            centered: false,
            ink: theme.muted,
            fill: None,
            border: None,
        };
        let row = |index: usize| Area {
            left: MARGIN,
            top: HEADER + ROW * index as f32,
            width: WIDTH - 2.0 * MARGIN,
            height: ROW - 2.0,
        };
        let header = Area {
            left: MARGIN * 2.0,
            top: MARGIN,
            width: FIELD.left - MARGIN * 2.0,
            height: HEADER - 2.0 * MARGIN,
        };
        let mut label = plain(LABEL, header, "", Some(MAGNIFIER));
        label.name = self.prompt().into();
        let mut elements = vec![label];

        let message = match &self.problem {
            Some(problem) => Some(problem.clone()),
            None if !self.found.is_empty() => None,
            None if self.apps.is_none() => Some(self.say("Loading…", "Cargando…").into()),
            None => Some(self.say("Nothing found", "Sin resultados").into()),
        };
        if let Some(message) = message {
            elements.push(plain(MESSAGE, row(0), &message, None));
            return Scene {
                background: theme.surface,
                elements,
            };
        }
        for (index, (title, choice)) in self.found.iter().enumerate() {
            let id = index as u32 + 1;
            let (icon, kind) = match choice {
                Choice::Open(_) => (APP, self.say("application", "aplicación")),
                Choice::File(_) => (FILE, self.say("file", "archivo")),
                Choice::Settings(_) => (SETTING, self.say("Windows setting", "ajuste de Windows")),
                Choice::Copy(_) => (SUM, self.say("Enter copies it", "Enter lo copia")),
                Choice::Run(..) => (RUN, self.say("program", "programa")),
                Choice::Ask(_) => (COMMAND, self.say("Rheo action", "acción de Rheo")),
            };
            let mut element = plain(id, row(index), title, Some(icon));
            element.role = Role::Button;
            if let Choice::Open(target) | Choice::File(target) = choice {
                element.image = self.icons.get(target).cloned();
            }
            element.name = format!("{title}, {kind}");
            element.ink = theme.text;
            if attention.focused == Some(id) {
                element.ink = theme.on_accent;
                element.fill = Some(theme.accent);
            } else if attention.hovered == Some(id) {
                element.fill = Some(theme.raised);
                // In high contrast the background is the usual one.
                element.border = (theme.raised == theme.surface).then_some(theme.text);
            }
            elements.push(element);
        }
        Scene {
            background: theme.surface,
            elements,
        }
    }

    /// What the text field is for.
    pub fn prompt(&self) -> &'static str {
        self.say(
            "Search for an application, a file or an action",
            "Busca una aplicación, un archivo o una acción",
        )
    }

    /// Rebuilds the entries after any change in what can be found.
    fn prepare(&mut self, today: u32) {
        let used = |entry: Entry<Choice>| {
            let usage = key(&entry.value).and_then(|key| self.usage.get(&key));
            match usage {
                Some((uses, day)) => entry.with_usage(*uses, today.saturating_sub(*day)),
                None => entry,
            }
        };
        let mut entries = Vec::new();
        for (name, target) in self.apps.iter().flatten() {
            entries.push(used(Entry::new(name, Choice::Open(target.clone()))));
        }
        for command in commands(&self.layouts) {
            let (title, other) = match self.language {
                Language::English => (&command.english, &command.spanish),
                Language::Spanish => (&command.spanish, &command.english),
            };
            let aliases = command.keywords.iter().copied().chain([other.as_str()]);
            let entry = Entry::new(title, Choice::Ask(command.request)).with_aliases(aliases);
            entries.push(used(entry));
        }
        for page in SETTINGS {
            let (title, other) = match self.language {
                Language::English => (page.english, page.spanish),
                Language::Spanish => (page.spanish, page.english),
            };
            let aliases = page.keywords.iter().copied().chain([other]);
            let entry = Entry::new(title, Choice::Settings(page.page)).with_aliases(aliases);
            entries.push(used(entry.without_initials()));
        }
        self.entries = entries;
        self.find();
    }

    fn find(&mut self) {
        self.found.clear();
        if let Some(command) = self.typed.trim_start().strip_prefix('>') {
            if let Some((program, arguments)) = split(command) {
                let title = format!("{} {}", self.say("Run", "Ejecutar"), command.trim());
                self.found.push((title, Choice::Run(program, arguments)));
            }
            return;
        }
        if let Some(result) = calculator::calculate(&self.typed, self.language) {
            self.found
                .push((format!("= {result}"), Choice::Copy(result)));
        }
        let letters = self.typed.chars().filter(|c| c.is_alphanumeric()).count();
        let files = if letters >= FILE_LETTERS {
            search_surely(&self.files, &self.typed, FILES)
        } else {
            Vec::new()
        };
        let files = files.into_iter().map(|entry| {
            let path = entry.value.clone();
            (entry.title().to_owned(), Choice::File(path))
        });
        let room = LIMIT - self.found.len() - files.len();
        let mut rest = search(&self.entries, &self.typed, room);
        // A file that is found for sure goes before what is only a guess.
        let guesses = letters > 0 && search_surely(&self.entries, &self.typed, 1).is_empty();
        let rest = rest
            .drain(..)
            .map(|entry| (entry.title().to_owned(), entry.value.clone()));
        if guesses {
            self.found.extend(files.chain(rest));
        } else {
            self.found.extend(rest.chain(files));
        }
    }

    fn say(&self, english: &'static str, spanish: &'static str) -> &'static str {
        match self.language {
            Language::English => english,
            Language::Spanish => spanish,
        }
    }
}

/// Identifies a result between runs, whatever the language. `None` for those
/// that are not remembered.
fn key(choice: &Choice) -> Option<String> {
    match choice {
        Choice::Open(target) => Some(target.clone()),
        Choice::Ask(request) => Some(format!("{request:?}")),
        Choice::Settings(page) => Some(format!("ms-settings:{page}")),
        Choice::File(_) | Choice::Copy(_) | Choice::Run(..) => None,
    }
}

/// Program and arguments of a command. The program may be between quotes.
fn split(command: &str) -> Option<(String, String)> {
    let command = command.trim();
    let (program, arguments) = match command.strip_prefix('"') {
        Some(quoted) => quoted.split_once('"').unwrap_or((quoted, "")),
        None => command.split_once(' ').unwrap_or((command, "")),
    };
    (!program.is_empty()).then(|| (program.into(), arguments.trim().into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn launcher(usage: Usage) -> Launcher {
        let mut launcher = Launcher::new(Language::Spanish, &["columns", "grid"], usage, 100);
        let apps = ["Excel", "Exchange", "Zoom"].map(|name| (name.into(), format!("app:{name}")));
        launcher.set_apps(apps.to_vec(), 100);
        launcher
    }

    fn texts(launcher: &Launcher) -> Vec<String> {
        let scene = launcher.scene(Theme::DARK, Attention::default());
        let rows = scene.elements.into_iter().skip(1);
        rows.map(|element| element.text).collect()
    }

    #[test]
    fn applications_and_actions_are_found_together() {
        let mut launcher = launcher(Usage::new());
        launcher.set_typed("exel");
        assert_eq!(texts(&launcher), ["Excel"]);
        let open = Choice::Open("app:Excel".into());
        assert_eq!(launcher.choose(1, 100), Some(open.clone()));
        assert_eq!(launcher.missing_icons(), ["app:Excel"]);
        let image = Image {
            size: 1,
            pixels: vec![0; 4],
        };
        launcher.set_icon("app:Excel".into(), image);
        assert!(launcher.missing_icons().is_empty());
        let scene = launcher.scene(Theme::DARK, Attention::default());
        assert!(scene.elements[1].image.is_some());
        launcher.set_typed("pausar");
        assert_eq!(launcher.choose(1, 100), Some(Choice::Ask(Request::Pause)));
        for id in [0, 2, 50, LABEL] {
            assert_eq!(launcher.choose(id, 100), None, "{id}");
        }
    }

    #[test]
    fn what_is_used_goes_first() {
        let mut launcher = launcher(Usage::new());
        launcher.set_typed("ex");
        assert_eq!(texts(&launcher)[..2], ["Excel", "Exchange"]);
        launcher.choose(2, 100);
        assert_eq!(texts(&launcher)[..2], ["Exchange", "Excel"]);
        launcher.set_typed("");
        assert_eq!(texts(&launcher)[0], "Exchange");
        assert_eq!(launcher.usage()["app:Exchange"], (1, 100));
        // What is not used for long is forgotten.
        launcher.set_typed("zoom");
        launcher.choose(1, 101 + MEMORY);
        assert_eq!(launcher.usage().len(), 1);
    }

    #[test]
    fn files_settings_sums_and_programs_are_found_too() {
        let mut launcher = launcher(Usage::new());
        let file = |name: &str| (name.into(), "Documentos".into(), format!("c:\\{name}"));
        launcher.set_files(vec![file("Excelente.txt"), file("informe final.pdf")]);
        launcher.set_typed("excel");
        assert_eq!(texts(&launcher), ["Excel", "Excelente.txt  ·  Documentos"]);
        // The folder is shown, but it is not what is looked for.
        launcher.set_typed("documentos");
        assert!(
            !texts(&launcher)
                .iter()
                .any(|text| text.contains("Excelente"))
        );
        // Two letters are too few.
        launcher.set_typed("in");
        assert!(!texts(&launcher).iter().any(|text| text.contains("informe")));
        launcher.set_typed("informe");
        assert_eq!(texts(&launcher)[0], "informe final.pdf  ·  Documentos");
        let path = Choice::File("c:\\informe final.pdf".into());
        assert_eq!(launcher.choose(1, 100), Some(path));
        launcher.set_typed("2 + 2,5");
        assert_eq!(texts(&launcher)[0], "= 4,5");
        assert_eq!(launcher.choose(1, 100), Some(Choice::Copy("4,5".into())));
        launcher.set_typed("> ping localhost -n 1");
        let run = Choice::Run("ping".into(), "localhost -n 1".into());
        assert_eq!(launcher.choose(1, 100), Some(run));
        assert!(launcher.usage().is_empty());
        launcher.set_typed("fondo de pantalla");
        let page = Choice::Settings("personalization-background");
        assert_eq!(launcher.choose(1, 100), Some(page));
        assert_eq!(launcher.usage().len(), 1);
        launcher.set_history(false, 100);
        assert!(launcher.usage().is_empty());
        launcher.choose(1, 100);
        assert!(launcher.usage().is_empty());
    }

    #[test]
    fn programs_may_have_spaces() {
        let both = |program: &str, rest: &str| Some((program.to_owned(), rest.to_owned()));
        assert_eq!(split(r#" "c:\a b.exe"  -x "#), both(r"c:\a b.exe", "-x"));
        assert_eq!(split("cmd"), both("cmd", ""));
        assert_eq!(split(" "), None);
        assert_eq!(split(r#""""#), None);
    }

    #[test]
    fn it_says_why_there_is_nothing() {
        let mut empty = Launcher::new(Language::Spanish, &[], Usage::new(), 0);
        empty.set_typed("qqqqqqqq");
        assert_eq!(texts(&empty), ["Cargando…"]);
        empty.set_apps(Vec::new(), 0);
        assert_eq!(texts(&empty), ["Sin resultados"]);
        empty.set_problem("no".into());
        assert_eq!(texts(&empty), ["no"]);
        empty.set_typed("pausar");
        assert_ne!(texts(&empty), ["no"]);
    }

    #[test]
    fn rows_do_not_overlap_and_say_what_they_are() {
        let launcher = launcher(Usage::new());
        let attention = Attention {
            focused: Some(1),
            hovered: Some(2),
        };
        let scene = launcher.scene(Theme::DARK, attention);
        assert_eq!(scene.elements.len(), LIMIT + 1);
        for pair in scene.elements.windows(2) {
            assert!(pair[0].area.bottom() <= pair[1].area.top);
        }
        assert!(scene.elements[0].area.right() <= FIELD.left);
        assert!(FIELD.bottom() <= scene.elements[1].area.top);
        let names = scene.elements.iter().map(|element| &element.name);
        assert!(names.skip(1).all(|name| name.contains(", ")));
        assert_eq!(scene.elements[1].fill, Some(Theme::DARK.accent));
        assert_eq!(scene.elements[2].fill, Some(Theme::DARK.raised));
    }
}
