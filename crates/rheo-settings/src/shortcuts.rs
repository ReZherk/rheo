use std::collections::BTreeMap;

use rheo_config::{Action as Bound, Binding, Keyboard};
use rheo_input::{Chord, Key, Modifiers};
use rheo_render::Role;
use rheo_shortcuts::{Group, chord_text, describe, key_text, used_by_windows};

use super::{Action, GAP, LINE, Press, ROW, Settings, Sheet};

/// Shortcuts in sight. If there are more, the last row goes to the others.
const ROWS: usize = 8;
/// Part of the width for what a shortcut does.
const WORDS: f32 = 0.58;

/// What the page of the shortcuts remembers.
#[derive(Debug, Clone)]
pub(super) struct Page {
    group: Group,
    /// How many shortcuts come before the ones in sight.
    skipped: usize,
    pub(super) editing: Option<Editing>,
}

impl Default for Page {
    fn default() -> Self {
        Self {
            group: Group::Rheo,
            skipped: 0,
            editing: None,
        }
    }
}

/// A shortcut that the user is changing.
#[derive(Debug, Clone)]
pub(super) struct Editing {
    /// The action, as written in the file.
    text: String,
    from: Option<Chord>,
    modifiers: Modifiers,
    key: Option<Key>,
    /// The next key is the one of the shortcut.
    waiting: bool,
    /// The last key cannot be part of a shortcut.
    refused: bool,
}

/// A modifier that a shortcut may need.
#[derive(Debug, Clone, Copy)]
pub(super) enum Held {
    Logo,
    Ctrl,
    Alt,
    Shift,
}

impl Held {
    fn of(self, modifiers: &mut Modifiers) -> &mut bool {
        match self {
            Self::Logo => &mut modifiers.logo,
            Self::Ctrl => &mut modifiers.ctrl,
            Self::Alt => &mut modifiers.alt,
            Self::Shift => &mut modifiers.shift,
        }
    }
}

/// What the buttons of this page do inside of it.
pub(super) enum Step {
    Group(Group),
    Skip(usize),
    Edit(Option<Editing>),
    Toggle(Held),
    /// Wait for the key, or no longer.
    Wait(bool),
}

/// An action of the list, with one of its shortcuts, if it has any.
struct Entry {
    text: String,
    words: String,
    chord: Option<Chord>,
}

impl Page {
    pub(super) fn follow(&mut self, step: Step) {
        match step {
            Step::Group(group) => (self.group, self.skipped) = (group, 0),
            Step::Skip(skipped) => self.skipped = skipped,
            Step::Edit(editing) => self.editing = editing,
            Step::Toggle(held) => {
                if let Some(editing) = &mut self.editing {
                    let held = held.of(&mut editing.modifiers);
                    *held = !*held;
                }
            }
            Step::Wait(waiting) => {
                if let Some(editing) = &mut self.editing {
                    (editing.waiting, editing.refused) = (waiting, false);
                }
            }
        }
    }

    /// Returns whether it was waiting for a key.
    pub(super) fn key(&mut self, code: u16) -> bool {
        const ESCAPE: u16 = 0x1B;
        // Shift, Ctrl, Alt and the Windows keys have their own buttons.
        const MODIFIERS: [u16; 5] = [0x10, 0x11, 0x12, 0x5B, 0x5C];
        let Some(editing) = self.editing.as_mut().filter(|editing| editing.waiting) else {
            return false;
        };
        if MODIFIERS.contains(&code) {
            return true;
        }
        editing.waiting = false;
        if code != ESCAPE {
            let key = u8::try_from(code).ok().and_then(Key::from_code);
            editing.refused = key.is_none();
            editing.key = key.or(editing.key);
        }
        true
    }
}

impl Editing {
    fn new(entry: &Entry) -> Self {
        let usual = Modifiers {
            logo: true,
            ..Modifiers::default()
        };
        Self {
            text: entry.text.clone(),
            from: entry.chord,
            modifiers: entry.chord.map_or(usual, |chord| chord.modifiers),
            key: entry.chord.map(|chord| chord.key),
            waiting: false,
            refused: false,
        }
    }

    /// The new shortcut, if there is a key, and whether it is possible.
    fn chord(&self) -> Option<(Chord, bool)> {
        let chord = Chord {
            modifiers: self.modifiers,
            key: self.key?,
        };
        let valid = chord.to_string().parse::<Chord>() == Ok(chord);
        Some((chord, valid))
    }
}

impl Settings {
    pub(super) fn shortcuts(&self, sheet: &mut Sheet) {
        let keyboard = &self.config.keyboard;
        // What cannot be read never gets here.
        let bindings = keyboard.bindings().unwrap_or_default();
        match &self.shortcuts.editing {
            Some(editing) => {
                // What was under the focus in the list is not here.
                sheet.next = 1000;
                self.editor(sheet, keyboard, &bindings, editing);
            }
            None => self.list(sheet, &bindings),
        }
    }

    fn list(&self, sheet: &mut Sheet, bindings: &BTreeMap<Chord, Binding>) {
        let page = &self.shortcuts;
        let groups = Group::ALL.map(|group| {
            let press = Press::Shortcuts(Step::Group(group));
            (group.name(self.language), group == page.group, press)
        });
        sheet.choices(3, groups);
        let entries = self.entries(bindings, page.group);
        let paged = entries.len() > ROWS;
        let rows = if paged { ROWS - 1 } else { ROWS };
        for entry in entries.iter().skip(page.skipped).take(rows) {
            let shown = match entry.chord {
                Some(chord) => chord_text(chord, self.language),
                None => self.say("None", "Ninguno").into(),
            };
            let change = self.say("Change", "Cambiar");
            let raised = sheet.theme.raised;
            sheet.pair(
                WORDS,
                |sheet| {
                    sheet.push(ROW, Role::Text, &entry.words, None);
                },
                |sheet| {
                    let press = Press::Shortcuts(Step::Edit(Some(Editing::new(entry))));
                    let button = sheet.push(ROW, Role::Button, &shown, Some(press));
                    button.name = format!("{}: {shown}. {change}", entry.words);
                    button.fill = Some(raised);
                    button.centered = true;
                },
            );
        }
        if !paged {
            return;
        }
        let (skipped, count) = (page.skipped, entries.len());
        let mut turns = Vec::new();
        if skipped > 0 {
            let back = skipped.saturating_sub(rows);
            turns.push((self.say("Previous ones", "Anteriores"), back));
        }
        if skipped + rows < count {
            turns.push((self.say("Next ones", "Siguientes"), skipped + rows));
        }
        let turns = turns
            .into_iter()
            .map(|(text, skipped)| (text, Press::Shortcuts(Step::Skip(skipped))));
        sheet.buttons(turns.collect());
    }

    /// Actions of a group, as they usually come, and then those of the user.
    fn entries(&self, bindings: &BTreeMap<Chord, Binding>, group: Group) -> Vec<Entry> {
        let mut texts: Vec<&str> = Keyboard::usual().map(|(_, text)| text).collect();
        for binding in bindings.values() {
            if !texts.contains(&binding.text.as_str()) {
                texts.push(&binding.text);
            }
        }
        let mut entries = Vec::new();
        for text in texts {
            let Ok(action) = Bound::parse(text) else {
                continue;
            };
            let (its_group, words) = describe(&action, self.language);
            if its_group != group {
                continue;
            }
            let chords = bindings.iter().filter(|(_, binding)| binding.text == text);
            let mut chords: Vec<_> = chords.map(|(chord, _)| Some(*chord)).collect();
            if chords.is_empty() {
                chords.push(None);
            }
            entries.extend(chords.into_iter().map(|chord| Entry {
                text: text.into(),
                words: words.clone(),
                chord,
            }));
        }
        entries
    }

    fn editor(
        &self,
        sheet: &mut Sheet,
        keyboard: &Keyboard,
        bindings: &BTreeMap<Chord, Binding>,
        editing: &Editing,
    ) {
        let language = self.language;
        let words = |text: &str| {
            let action = Bound::parse(text).ok();
            action.map_or_else(|| text.to_owned(), |action| describe(&action, language).1)
        };
        sheet.title(&words(&editing.text));
        let held = editing.modifiers;
        let tiles = [
            ("SUPER", held.logo, Held::Logo),
            ("Ctrl", held.ctrl, Held::Ctrl),
            ("Alt", held.alt, Held::Alt),
            (self.say("Shift", "Mayús"), held.shift, Held::Shift),
        ];
        sheet.choices(
            4,
            tiles.map(|(text, on, held)| (text, on, Press::Shortcuts(Step::Toggle(held)))),
        );
        let title = self.say("Key", "Tecla");
        let key = match (editing.waiting, editing.key) {
            (true, _) => self
                .say(
                    "Press only the key, without SUPER…",
                    "Pulsa solo la tecla, sin SUPER…",
                )
                .into(),
            (false, Some(key)) => format!("{title}: {}", key_text(key, language)),
            (false, None) => self.say("Choose the key", "Elegir la tecla").into(),
        };
        let theme = sheet.theme;
        let press = Press::Shortcuts(Step::Wait(!editing.waiting));
        let button = sheet.push(ROW, Role::Button, &key, Some(press));
        button.centered = true;
        (button.fill, button.ink) = if editing.waiting {
            (Some(theme.accent), theme.on_accent)
        } else {
            (Some(theme.raised), theme.text)
        };
        sheet.next_row(ROW);

        let chord = editing.chord();
        let possible = chord.filter(|(_, valid)| *valid).map(|(chord, _)| chord);
        let top = sheet.top;
        let after = sheet.next + 10;
        if editing.refused {
            sheet.line(self.say(
                "That key cannot be used: it changes with the keyboard",
                "Esa tecla no sirve: cambia según el teclado",
            ));
        }
        match chord {
            Some((chord, true)) => {
                let shown = chord_text(chord, language);
                let now = if Some(chord) == editing.from {
                    self.say("Now", "Ahora")
                } else {
                    self.say("It will be", "Quedará")
                };
                sheet.line(&format!("{now}: {shown}"));
                let other = bindings.get(&chord);
                if let Some(other) = other.filter(|other| other.text != editing.text) {
                    let taken = self.say("It is taken from", "Se lo quita a");
                    sheet.line(&format!("{taken}: {}", words(&other.text)));
                }
                if let Some(use_) = used_by_windows(chord, language) {
                    let windows = self.say(
                        "Without Rheo, Windows uses it for",
                        "Sin Rheo, Windows lo usa para",
                    );
                    sheet.line(&format!("{windows}: {use_}"));
                }
            }
            Some((chord, false)) => {
                let Modifiers {
                    logo, ctrl, alt, ..
                } = chord.modifiers;
                sheet.line(if logo || ctrl || alt {
                    self.say(
                        "Reserved by Windows or by Rheo: choose another one",
                        "Reservado por Windows o por Rheo: elige otro",
                    )
                } else {
                    self.say("It needs SUPER, Ctrl or Alt", "Necesita SUPER, Ctrl o Alt")
                });
            }
            None => {}
        }
        // The buttons do not move when there is more or less to say.
        sheet.top = top + 4.0 * (LINE + GAP);
        sheet.next = after;

        let mut buttons = Vec::new();
        let change = |changes| Press::Do(Action::Change(changes));
        if let Some(chord) = possible.filter(|chord| Some(*chord) != editing.from) {
            let changes = keyboard.reassign(&editing.text, editing.from, Some(chord));
            buttons.push((self.say("Save", "Guardar"), change(changes)));
        }
        buttons.push((
            self.say("Cancel", "Cancelar"),
            Press::Shortcuts(Step::Edit(None)),
        ));
        sheet.buttons(buttons);
        let mut buttons = Vec::new();
        if editing.from.is_some() {
            let changes = keyboard.reassign(&editing.text, editing.from, None);
            buttons.push((
                self.say("Remove the shortcut", "Quitar el atajo"),
                change(changes),
            ));
        }
        let changes = keyboard.restore(&editing.text);
        if !changes.is_empty() {
            buttons.push((
                self.say("Back to the usual", "Volver al original"),
                change(changes),
            ));
        }
        sheet.buttons(buttons);
    }
}

#[cfg(test)]
mod tests {
    use rheo_config::{Config, edit};
    use rheo_render::{Attention, Language};

    use super::*;

    /// The window in this page, and its file.
    struct Window {
        settings: Settings,
        file: String,
    }

    impl Window {
        fn new() -> Self {
            let mut settings = Settings::new(Language::Spanish);
            settings.page = super::super::Page::Shortcuts;
            Self {
                settings,
                file: String::new(),
            }
        }

        fn names(&self) -> Vec<String> {
            let scene = self.settings.scene(Attention::default());
            scene.elements.into_iter().map(|one| one.name).collect()
        }

        fn has(&self, start: &str) -> bool {
            self.names().iter().any(|name| name.starts_with(start))
        }

        /// Presses a button, and does what the engine would do.
        fn press(&mut self, start: &str) {
            let scene = self.settings.scene(Attention::default());
            let mut all = scene.elements.into_iter().filter(|e| e.role.is_control());
            let button = all.find(|element| element.name.starts_with(start));
            let button = button.unwrap_or_else(|| panic!("no {start}: {:?}", self.names()));
            if let Some(Action::Change(changes)) = self.settings.press(button.id) {
                for (key, value) in changes {
                    self.file = edit(&self.file, &key, value.as_deref()).unwrap();
                }
                self.settings.set_config(Config::parse(&self.file).unwrap());
            }
        }
    }

    #[test]
    fn a_shortcut_changes_and_returns() {
        let mut window = Window::new();
        window.press("Ventana: ");
        window.press("Cerrar la ventana: SUPER + Q");
        assert!(!window.has("Guardar"));
        window.press("Tecla: Q");
        assert!(window.settings.key(u16::from(b'W')));
        assert!(window.has("Quedará: SUPER + W"));
        assert!(window.has("Sin Rheo, Windows lo usa para: widgets"));
        window.press("Guardar");
        assert!(window.has("Cerrar la ventana: SUPER + W"));
        assert!(!window.has("Cerrar la ventana: SUPER + Q"));

        window.press("Cerrar la ventana: SUPER + W");
        window.press("Volver al original");
        assert!(window.has("Cerrar la ventana: SUPER + Q"));
        window.press("Cerrar la ventana: SUPER + Q");
        window.press("Quitar el atajo");
        assert!(window.has("Cerrar la ventana: Ninguno"));
    }

    #[test]
    fn what_is_taken_or_impossible_is_said() {
        let mut window = Window::new();
        window.press("Ventana: ");
        window.press("Cerrar la ventana");
        let key = |window: &mut Window, code: u16| {
            window.press("Tecla");
            assert!(window.settings.key(code));
        };
        key(&mut window, u16::from(b'F'));
        assert!(window.has("Se lo quita a: Maximizar"));
        key(&mut window, u16::from(b'L'));
        assert!(window.has("Reservado") && !window.has("Guardar"));
        // A key that is elsewhere in another keyboard.
        key(&mut window, 0xBA);
        assert!(window.has("Esa tecla no sirve"));
        key(&mut window, u16::from(b'K'));
        window.press("SUPER: encendido");
        assert!(window.has("Necesita SUPER") && !window.has("Guardar"));
        window.press("Ctrl: apagado");
        assert!(window.has("Quedará: Ctrl + K"));
        window.press("Cancelar");
        assert!(window.has("Cerrar la ventana: SUPER + Q"));
        assert!(window.file.is_empty());
    }

    #[test]
    fn only_the_key_that_was_asked_for_is_taken() {
        let mut window = Window::new();
        assert!(!window.settings.key(u16::from(b'W')));
        window.press("Abrir el lanzador");
        assert!(!window.settings.key(u16::from(b'W')));
        window.press("Tecla");
        // Shift alone, and then Escape, which gives up.
        assert!(window.settings.key(0x10));
        assert!(window.has("Pulsa solo"));
        assert!(window.settings.key(0x1B));
        assert!(window.has("Tecla: Espacio"));
        assert!(!window.settings.key(0x1B));
    }

    #[test]
    fn every_action_is_within_reach() {
        let mut window = Window::new();
        window.press("Workspaces");
        assert!(!window.has("Ir al workspace 9"));
        window.press("Siguientes");
        assert!(window.has("Ir al workspace 9"));
        window.press("Anteriores");
        assert!(window.has("Ir al workspace 1"));
    }
}
