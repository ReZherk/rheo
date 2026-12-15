//! Contents of the launcher and what each result does.
//!
//! It knows nothing about Windows: it receives the installed applications and
//! what the user has typed, and returns a [`Scene`] and a [`Choice`].

use std::collections::BTreeMap;

use rheo_ipc::Request;
use rheo_render::{Area, Attention, Element, Language, Role, Scene, Theme};
use rheo_search::{Entry, commands, search};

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

const MARGIN: f32 = 8.0;
const HEADER: f32 = 56.0;
const ROW: f32 = 38.0;

/// Days without use after which an application is forgotten.
const MEMORY: u32 = 180;

// Symbols of the font "Segoe Fluent Icons", part of Windows 11.
const MAGNIFIER: char = '\u{E721}';
const APP: char = '\u{E71D}';
const COMMAND: char = '\u{E756}';

// Results use their position, from 1, as identifier.
const LABEL: u32 = 100;
const MESSAGE: u32 = 101;

/// What the user chose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    /// Open this target.
    Open(String),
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

    /// What a result does. Counts as a use of it.
    pub fn choose(&mut self, id: u32, today: u32) -> Option<Choice> {
        let index = usize::try_from(id).ok()?.checked_sub(1)?;
        let (_, choice) = self.found.get(index)?.clone();
        let (uses, day) = self.usage.entry(key(&choice)).or_default();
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
                Choice::Ask(_) => (COMMAND, self.say("Rheo action", "acción de Rheo")),
            };
            let mut element = plain(id, row(index), title, Some(icon));
            element.role = Role::Button;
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
            "Search for an application or an action",
            "Busca una aplicación o una acción",
        )
    }

    /// Rebuilds the entries after any change in what can be found.
    fn prepare(&mut self, today: u32) {
        let used = |entry: Entry<Choice>| match self.usage.get(&key(&entry.value)) {
            Some((uses, day)) => entry.with_usage(*uses, today.saturating_sub(*day)),
            None => entry,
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
        self.entries = entries;
        self.find();
    }

    fn find(&mut self) {
        let found = search(&self.entries, &self.typed, LIMIT).into_iter();
        self.found = found
            .map(|entry| (entry.title().to_owned(), entry.value.clone()))
            .collect();
    }

    fn say(&self, english: &'static str, spanish: &'static str) -> &'static str {
        match self.language {
            Language::English => english,
            Language::Spanish => spanish,
        }
    }
}

/// Identifies a result between runs, whatever the language.
fn key(choice: &Choice) -> String {
    match choice {
        Choice::Open(target) => target.clone(),
        Choice::Ask(request) => format!("{request:?}"),
    }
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
        assert_eq!(launcher.choose(1, 100), Some(open));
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
