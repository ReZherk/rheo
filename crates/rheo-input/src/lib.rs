//! Pure keyboard logic: what a shortcut is and which keys to intercept.
//!
//! Nothing here remembers what was typed. The only state is which of the
//! *intercepted* keys are still held down.

mod hold;

use std::collections::BTreeSet;
use std::fmt;
use std::str::FromStr;

pub use hold::{Hold, HoldStep};

/// Modifiers held while a key is pressed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Modifiers {
    /// The Windows key.
    pub logo: bool,
    /// Either Ctrl.
    pub ctrl: bool,
    /// The left Alt. The right one is `AltGr` on many keyboards, where it
    /// writes characters, so it never counts.
    pub alt: bool,
    /// Either Shift.
    pub shift: bool,
}

/// A key, identified by its virtual-key code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Key(pub u8);

/// Keys with a name of their own. Punctuation is missing on purpose: its
/// position and code change with the keyboard layout.
const NAMED: [(&str, u8); 15] = [
    ("backspace", 0x08),
    ("tab", 0x09),
    ("enter", 0x0D),
    ("escape", 0x1B),
    ("space", 0x20),
    ("pageup", 0x21),
    ("pagedown", 0x22),
    ("end", 0x23),
    ("home", 0x24),
    ("left", 0x25),
    ("up", 0x26),
    ("right", 0x27),
    ("down", 0x28),
    ("insert", 0x2D),
    ("delete", 0x2E),
];
const F1: u8 = 0x70;

impl Key {
    fn from_name(name: &str) -> Option<Self> {
        if let Some((_, code)) = NAMED.iter().find(|(known, _)| *known == name) {
            return Some(Self(*code));
        }
        if let [letter @ (b'a'..=b'z' | b'0'..=b'9')] = name.as_bytes() {
            return Some(Self(letter.to_ascii_uppercase()));
        }
        let number: u8 = name.strip_prefix('f')?.parse().ok()?;
        (1..=24).contains(&number).then(|| Self(F1 + number - 1))
    }

    /// A key that may be part of a shortcut, from its virtual-key code.
    pub fn from_code(code: u8) -> Option<Self> {
        let key = Self(code);
        (Self::from_name(&key.to_string()) == Some(key)).then_some(key)
    }

    /// Keys F13 to F24, which no ordinary keyboard has.
    fn is_spare(self) -> bool {
        (F1 + 12..F1 + 24).contains(&self.0)
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some((name, _)) = NAMED.iter().find(|(_, code)| *code == self.0) {
            f.write_str(name)
        } else if (F1..F1 + 24).contains(&self.0) {
            write!(f, "f{}", self.0 - F1 + 1)
        } else if self.0.is_ascii_uppercase() || self.0.is_ascii_digit() {
            write!(f, "{}", char::from(self.0).to_ascii_lowercase())
        } else {
            write!(f, "key {}", self.0)
        }
    }
}

/// A key together with the exact modifiers it needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Chord {
    /// Modifiers; no more and no fewer.
    pub modifiers: Modifiers,
    /// The key that completes it.
    pub key: Key,
}

impl Chord {
    /// Pauses or resumes Rheo without depending on the interception of keys.
    pub const EMERGENCY: Self = Self {
        modifiers: Modifiers {
            logo: true,
            ctrl: true,
            alt: true,
            shift: false,
        },
        key: Key(b'P'),
    };
}

impl FromStr for Chord {
    type Err = String;

    /// Reads e.g. `super+shift+left`, in any order and case.
    fn from_str(text: &str) -> Result<Self, String> {
        let problem = |reason: &str| Err(format!("{text:?} is not a valid shortcut: {reason}"));
        let mut modifiers = Modifiers::default();
        let mut key = None;
        for part in text.split('+') {
            let part = part.trim().to_ascii_lowercase();
            let held = match part.as_str() {
                "super" | "win" => &mut modifiers.logo,
                "ctrl" => &mut modifiers.ctrl,
                "alt" => &mut modifiers.alt,
                "shift" => &mut modifiers.shift,
                name => {
                    let Some(found) = Key::from_name(name) else {
                        return problem(&format!("unknown key {name:?}"));
                    };
                    if key.replace(found).is_some() {
                        return problem("it has more than one key");
                    }
                    continue;
                }
            };
            if std::mem::replace(held, true) {
                return problem(&format!("{part} is repeated"));
            }
        }
        let Some(key) = key else {
            return problem("it has only modifiers");
        };
        let chord = Self { modifiers, key };
        if !(modifiers.logo || modifiers.ctrl || modifiers.alt || key.is_spare()) {
            return problem("it needs super, ctrl or alt, or that key could not be typed");
        }
        if chord == Self::EMERGENCY {
            return problem("it is reserved for pausing Rheo in an emergency");
        }
        let only = |logo, ctrl, alt| {
            modifiers
                == Modifiers {
                    logo,
                    ctrl,
                    alt,
                    shift: false,
                }
        };
        if (only(true, false, false) && key.0 == b'L')
            || (only(false, true, true) && key == Key(0x2E))
        {
            return problem("Windows reserves it");
        }
        Ok(chord)
    }
}

impl fmt::Display for Chord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Modifiers {
            logo,
            ctrl,
            alt,
            shift,
        } = self.modifiers;
        for (held, name) in [
            (logo, "super+"),
            (ctrl, "ctrl+"),
            (alt, "alt+"),
            (shift, "shift+"),
        ] {
            if held {
                f.write_str(name)?;
            }
        }
        self.key.fmt(f)
    }
}

/// What to do with a key event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Let it through untouched.
    Pass,
    /// Hide it: it belongs to a shortcut that already ran.
    Swallow,
    /// Hide it and run this shortcut.
    Run(Chord),
}

/// Decides about each key event.
#[derive(Debug)]
pub struct Filter {
    chords: BTreeSet<Chord>,
    /// Intercepted keys that are still down, by code.
    held: [bool; 256],
}

impl Default for Filter {
    fn default() -> Self {
        Self {
            chords: BTreeSet::new(),
            held: [false; 256],
        }
    }
}

impl Filter {
    /// Replaces the shortcuts. Keys that are down stay intercepted until they
    /// are released.
    pub fn set_chords(&mut self, chords: BTreeSet<Chord>) {
        self.chords = chords;
    }

    /// Forgets the keys that were down, when their release will not be seen.
    pub fn forget_held(&mut self) {
        self.held = [false; 256];
    }

    /// Decides about one event. `modifiers` is only asked when the key appears
    /// in some shortcut; `None` means that this is not a moment for shortcuts.
    pub fn handle(
        &mut self,
        key: Key,
        down: bool,
        modifiers: impl FnOnce() -> Option<Modifiers>,
    ) -> Verdict {
        let held = &mut self.held[usize::from(key.0)];
        if *held {
            // Repetitions, and the release of a key whose press was hidden.
            *held = down;
            return Verdict::Swallow;
        }
        if !down || !self.chords.iter().any(|chord| chord.key == key) {
            return Verdict::Pass;
        }
        let Some(modifiers) = modifiers() else {
            return Verdict::Pass;
        };
        let chord = Chord { modifiers, key };
        if self.chords.contains(&chord) {
            *held = true;
            Verdict::Run(chord)
        } else {
            Verdict::Pass
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    const SUPER: Modifiers = Modifiers {
        logo: true,
        ctrl: false,
        alt: false,
        shift: false,
    };

    fn chord(text: &str) -> Chord {
        text.parse().unwrap()
    }

    fn filter(chords: &[&str]) -> Filter {
        let mut filter = Filter::default();
        filter.set_chords(chords.iter().map(|text| chord(text)).collect());
        filter
    }

    #[test]
    fn shortcuts_have_one_canonical_form() {
        for (text, canonical) in [
            ("Shift + Super+LEFT", "super+shift+left"),
            ("win+q", "super+q"),
            ("alt+ctrl+F12", "ctrl+alt+f12"),
            ("f20", "f20"),
            ("super+1", "super+1"),
        ] {
            assert_eq!(chord(text).to_string(), canonical);
            assert_eq!(chord(canonical), chord(text));
        }
    }

    #[test]
    fn a_key_whose_release_was_not_seen_works_again() {
        let mut filter = filter(&["super+p"]);
        let key = chord("super+p").key;
        let run = filter.handle(key, true, || Some(SUPER));
        assert_eq!(run, Verdict::Run(chord("super+p")));
        filter.forget_held();
        assert_eq!(filter.handle(key, true, || None), Verdict::Pass);
    }

    #[test]
    fn every_key_survives_a_round_trip() {
        for code in 0..=u8::MAX {
            let name = Key(code).to_string();
            if let Some(key) = Key::from_name(&name) {
                assert_eq!(key, Key(code), "{name}");
            }
        }
        assert_eq!(Key::from_name("f25"), None);
        assert_eq!(Key::from_name("f0"), None);
    }

    #[test]
    fn dangerous_or_meaningless_shortcuts_are_rejected() {
        for text in [
            "",
            "super",
            "super+",
            "q",
            "shift+q",
            "f5",
            "super+q+w",
            "super+super+q",
            "super+ñ",
            "super+l",
            "ctrl+alt+delete",
            "super+ctrl+alt+p",
        ] {
            assert!(text.parse::<Chord>().is_err(), "{text}");
        }
    }

    #[test]
    fn a_shortcut_runs_once_and_hides_the_whole_press() {
        let mut filter = filter(&["super+q"]);
        let q = chord("super+q").key;
        assert_eq!(
            filter.handle(q, true, || Some(SUPER)),
            Verdict::Run(chord("super+q"))
        );
        // Repeats, also when the modifier is released first.
        assert_eq!(filter.handle(q, true, || Some(SUPER)), Verdict::Swallow);
        assert_eq!(
            filter.handle(q, true, || Some(Modifiers::default())),
            Verdict::Swallow
        );
        assert_eq!(filter.handle(q, false, || None), Verdict::Swallow);
        // From then on it is an ordinary key again.
        assert_eq!(
            filter.handle(q, true, || Some(Modifiers::default())),
            Verdict::Pass
        );
        assert_eq!(filter.handle(q, false, || None), Verdict::Pass);
    }

    #[test]
    fn modifiers_must_match_exactly() {
        let mut filter = filter(&["super+q"]);
        let q = chord("super+q").key;
        let shift = Modifiers {
            shift: true,
            ..SUPER
        };
        assert_eq!(filter.handle(q, true, || Some(shift)), Verdict::Pass);
        assert_eq!(filter.handle(q, true, || None), Verdict::Pass);
    }

    #[test]
    fn other_keys_pass_without_even_looking_at_modifiers() {
        let mut filter = filter(&["super+q", "super+left"]);
        for code in 0..=u8::MAX {
            if [b'Q', 0x25].contains(&code) {
                continue;
            }
            for down in [true, false] {
                let verdict = filter.handle(Key(code), down, || unreachable!());
                assert_eq!(verdict, Verdict::Pass);
            }
        }
    }

    #[test]
    fn a_key_hidden_before_the_shortcuts_change_is_still_released_in_silence() {
        let mut filter = filter(&["super+q"]);
        let q = chord("super+q").key;
        filter.handle(q, true, || Some(SUPER));
        filter.set_chords(BTreeSet::new());
        assert_eq!(filter.handle(q, false, || None), Verdict::Swallow);
        assert_eq!(filter.handle(q, true, || Some(SUPER)), Verdict::Pass);
    }
}
