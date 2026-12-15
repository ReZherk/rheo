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
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Keyboard {
    /// Use the shortcuts as soon as Rheo starts.
    pub enabled: bool,
    /// Changes to the default shortcuts, as written by the user.
    pub bindings: BTreeMap<String, String>,
}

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
    fn parse(text: &str) -> Result<Self, String> {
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
