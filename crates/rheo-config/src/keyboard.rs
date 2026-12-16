use std::collections::BTreeMap;

use rheo_input::Chord;
use rheo_ipc::Request;
use serde::Deserialize;

/// Shortcuts that exist unless the configuration says otherwise.
const DEFAULTS: [(&str, &str); 37] = [
    ("super+space", "launcher"),
    ("super+a", "control"),
    ("super+enter", "run wt.exe"),
    ("super+e", "run explorer.exe"),
    ("super+b", "browser"),
    ("super+shift+b", "bar focus"),
    ("super+q", "close"),
    ("super+f", "maximize"),
    ("super+v", "float"),
    ("super+t", "layout next"),
    ("super+left", "focus left"),
    ("super+right", "focus right"),
    ("super+up", "focus up"),
    ("super+down", "focus down"),
    ("super+shift+left", "move left"),
    ("super+shift+right", "move right"),
    ("super+shift+up", "move up"),
    ("super+shift+down", "move down"),
    ("super+shift+r", "reload"),
    ("super+1", "workspace 1"),
    ("super+2", "workspace 2"),
    ("super+3", "workspace 3"),
    ("super+4", "workspace 4"),
    ("super+5", "workspace 5"),
    ("super+6", "workspace 6"),
    ("super+7", "workspace 7"),
    ("super+8", "workspace 8"),
    ("super+9", "workspace 9"),
    ("super+shift+1", "workspace move 1"),
    ("super+shift+2", "workspace move 2"),
    ("super+shift+3", "workspace move 3"),
    ("super+shift+4", "workspace move 4"),
    ("super+shift+5", "workspace move 5"),
    ("super+shift+6", "workspace move 6"),
    ("super+shift+7", "workspace move 7"),
    ("super+shift+8", "workspace move 8"),
    ("super+shift+9", "workspace move 9"),
];
/// Separate so that its meaning stands out: it also releases the keyboard.
const PAUSE: (&str, &str) = ("super+shift+p", "pause");

/// `[keyboard]` section.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Keyboard {
    /// Use the shortcuts as soon as Rheo starts.
    pub enabled: bool,
    /// Show the guide of shortcuts after holding SUPER alone for this time, in
    /// milliseconds. 0 never shows it.
    pub guide_ms: u16,
    /// Changes to the default shortcuts, as written by the user.
    pub bindings: BTreeMap<String, String>,
}

impl Default for Keyboard {
    fn default() -> Self {
        Self {
            enabled: false,
            guide_ms: 800,
            bindings: BTreeMap::new(),
        }
    }
}

/// A change to the configuration file: a setting, and its value. Without one,
/// the default returns.
pub type Change = (String, Option<String>);

/// What a shortcut does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// The same as a `rheoctl` command.
    Command(Request),
    /// Open a program.
    Run {
        /// Path, name or address.
        program: String,
        /// Its arguments, untouched.
        arguments: String,
    },
    /// Open the default web browser.
    Browser,
}

/// A shortcut, its action and the text that describes the action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    /// What to do.
    pub action: Action,
    /// The action as written.
    pub text: String,
}

impl Action {
    /// Reads an action as it is written in the file.
    pub fn parse(text: &str) -> Result<Self, String> {
        let text = text.trim();
        if text == "browser" {
            return Ok(Self::Browser);
        }
        if let Some(line) = text.strip_prefix("run ") {
            let line = line.trim_start();
            let (program, arguments) = match line.strip_prefix('"') {
                Some(quoted) => quoted.split_once('"').unwrap_or((quoted, "")),
                None => line.split_once(' ').unwrap_or((line, "")),
            };
            if !program.is_empty() {
                return Ok(Self::Run {
                    program: program.into(),
                    arguments: arguments.trim().into(),
                });
            }
        }
        let words: Vec<&str> = text.split_whitespace().collect();
        match Request::from_words(&words) {
            Some(request) if request.is_action() => Ok(Self::Command(request)),
            _ => Err(format!("{text:?} is not something a shortcut can do")),
        }
    }
}

impl Keyboard {
    /// Shortcuts that exist unless the user says otherwise, with their action.
    pub fn usual() -> impl Iterator<Item = (&'static str, &'static str)> {
        DEFAULTS.into_iter().chain([PAUSE])
    }

    /// What to change so that `to` does what `text` says, and `from` does not
    /// any more. In this order, the action always has one of them.
    pub fn reassign(&self, text: &str, from: Option<Chord>, to: Option<Chord>) -> Vec<Change> {
        let mut changes = Vec::new();
        if let Some(to) = to {
            let usual = usual_text(to) == Some(text);
            changes.push((self.setting(to), (!usual).then(|| text.to_owned())));
        }
        if let Some(from) = from.filter(|from| Some(*from) != to) {
            let usual = usual_text(from).is_some();
            changes.push((self.setting(from), usual.then(String::new)));
        }
        changes
    }

    /// What to change so that an action has only its usual shortcuts.
    pub fn restore(&self, text: &str) -> Vec<Change> {
        let mut changes = Vec::new();
        for (name, written) in &self.bindings {
            let usual = name.parse().ok().and_then(usual_text);
            if usual == Some(text) || written.trim() == text {
                // If that shortcut usually does another thing, it remains free.
                let free = usual.is_some_and(|usual| usual != text);
                changes.push((setting(name), free.then(String::new)));
            }
        }
        changes
    }

    /// Where a shortcut is in the file, written as the user did.
    fn setting(&self, chord: Chord) -> String {
        let mut names = self.bindings.keys();
        match names.find(|name| name.parse() == Ok(chord)) {
            Some(name) => setting(name),
            None => setting(&chord.to_string()),
        }
    }

    /// Shortcuts in use: the defaults with the changes of the user.
    pub fn bindings(&self) -> Result<BTreeMap<Chord, Binding>, String> {
        let mut bindings = BTreeMap::new();
        let mut written = BTreeMap::new();
        for (chord, text) in DEFAULTS.into_iter().chain([PAUSE]) {
            bindings.insert(
                chord.parse()?,
                Binding {
                    action: Action::parse(text)?,
                    text: text.into(),
                },
            );
        }
        for (name, text) in &self.bindings {
            let chord: Chord = name.parse()?;
            if let Some(other) = written.insert(chord, name) {
                return Err(format!("{other:?} and {name:?} are the same shortcut"));
            }
            if text.trim().is_empty() {
                bindings.remove(&chord);
                continue;
            }
            let action = Action::parse(text).map_err(|problem| format!("{name}: {problem}"))?;
            bindings.insert(
                chord,
                Binding {
                    action,
                    text: text.trim().into(),
                },
            );
        }
        Ok(bindings)
    }
}

fn setting(name: &str) -> String {
    format!("keyboard.bindings.\"{name}\"")
}

/// What a shortcut does unless the user says otherwise.
fn usual_text(chord: Chord) -> Option<&'static str> {
    let mut all = Keyboard::usual();
    all.find(|(name, _)| name.parse() == Ok(chord))
        .map(|(_, text)| text)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::Config;

    fn bindings(text: &str) -> Result<BTreeMap<Chord, Binding>, String> {
        let config = Config::parse(&format!("[keyboard.bindings]\n{text}"));
        config.map_err(|e| e.to_string())?.keyboard.bindings()
    }

    #[test]
    fn the_user_changes_adds_and_removes() {
        let all = bindings(
            "'Shift+Super+Left' = 'resize narrower'\n\
             'super+n' = 'run \"C:\\Program Files\\a.exe\"  -x \"b c\"'\n\
             'super+e' = ''",
        )
        .unwrap();
        let get = |name: &str| all.get(&name.parse().unwrap());
        assert_eq!(get("super+shift+left").unwrap().text, "resize narrower");
        assert_eq!(
            get("super+n").unwrap().action,
            Action::Run {
                program: r"C:\Program Files\a.exe".into(),
                arguments: "-x \"b c\"".into()
            }
        );
        assert_eq!(get("super+e"), None);
        assert_eq!(get("super+b").unwrap().action, Action::Browser);
        assert_eq!(all.len(), DEFAULTS.len() + 1);
    }

    /// Applies changes to a file, as the engine does.
    fn after(text: &str, changes: impl Fn(&Keyboard) -> Vec<Change>) -> (String, Keyboard) {
        let keyboard = Config::parse(text).unwrap().keyboard;
        let mut text = text.to_owned();
        for (key, value) in changes(&keyboard) {
            // Each step has to be valid by itself.
            text = crate::edit(&text, &key, value.as_deref()).unwrap();
        }
        let keyboard = Config::parse(&text).unwrap().keyboard;
        (text, keyboard)
    }

    fn chord(name: &str) -> Option<Chord> {
        Some(name.parse().unwrap())
    }

    fn does(keyboard: &Keyboard, name: &str) -> Option<String> {
        let all = keyboard.bindings().unwrap();
        all.get(&name.parse().unwrap()).map(|one| one.text.clone())
    }

    #[test]
    fn a_shortcut_moves_to_another_place_and_returns() {
        let (text, keyboard) = after("", |keyboard| {
            keyboard.reassign("close", chord("super+q"), chord("super+w"))
        });
        assert_eq!(does(&keyboard, "super+w").unwrap(), "close");
        assert_eq!(does(&keyboard, "super+q"), None);

        // Again, and the one that was not usual leaves no trace.
        let (text, keyboard) = after(&text, |keyboard| {
            keyboard.reassign("close", chord("super+w"), chord("super+x"))
        });
        assert!(!text.contains("super+w"), "{text}");
        assert_eq!(does(&keyboard, "super+x").unwrap(), "close");

        let (_, keyboard) = after(&text, |keyboard| keyboard.restore("close"));
        assert_eq!(keyboard, Keyboard::default());
    }

    #[test]
    fn what_the_user_wrote_in_another_order_is_found() {
        let text = "[keyboard.bindings]\n\"Shift+Super+N\" = \"float\"\n";
        let (_, keyboard) = after(text, |keyboard| {
            keyboard.reassign("close", None, chord("super+shift+n"))
        });
        assert_eq!(does(&keyboard, "super+shift+n").unwrap(), "close");
        let (_, keyboard) = after(text, |keyboard| {
            keyboard.reassign("float", chord("super+shift+n"), None)
        });
        assert!(keyboard.bindings.is_empty());
    }

    #[test]
    fn taking_the_place_of_another_and_going_back_to_the_usual() {
        let (text, keyboard) = after("", |keyboard| {
            keyboard.reassign("close", chord("super+q"), chord("super+f"))
        });
        assert_eq!(does(&keyboard, "super+f").unwrap(), "close");
        let (text, keyboard) = after(&text, |keyboard| keyboard.restore("close"));
        assert_eq!(does(&keyboard, "super+q").unwrap(), "close");
        // It was taken from another action, which can ask for it back.
        assert_eq!(does(&keyboard, "super+f"), None);
        let (_, keyboard) = after(&text, |keyboard| keyboard.restore("maximize"));
        assert_eq!(keyboard, Keyboard::default());
    }

    #[test]
    fn mistakes_are_explained() {
        for (text, clue) in [
            ("'super+hyper+a' = 'float'", "hyper"),
            ("'super+a' = 'flaot'", "flaot"),
            ("'super+a' = 'status'", "status"),
            ("'super+a' = 'run '", "run"),
            (
                "'super+shift+a' = 'float'\n'shift+super+a' = 'float'",
                "same",
            ),
        ] {
            let error = bindings(text).unwrap_err();
            assert!(error.contains(clue), "{error}");
        }
    }

    #[test]
    fn the_example_file_lists_the_real_defaults() {
        let example = include_str!("../../../configs/rheo.example.toml");
        let listed: String = example
            .lines()
            .filter_map(|line| line.strip_prefix("# "))
            .filter(|line| line.starts_with("\"super+"))
            .flat_map(|line| [line, "\n"])
            .collect();
        let listed: Keyboard = toml::from_str(&format!("[bindings]\n{listed}")).unwrap();
        assert_eq!(listed.bindings.len(), DEFAULTS.len() + 1);
        assert_eq!(listed.bindings(), Keyboard::default().bindings());
    }
}
