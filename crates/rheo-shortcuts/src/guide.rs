use std::collections::BTreeMap;

use rheo_config::{Action, Binding};
use rheo_input::{Chord, Key, Modifiers};
use rheo_ipc::{Direction, Request};
use rheo_render::{Area, Element, Language, Role, Scene, Theme};

use crate::{Group, chord_text, describe};

const MARGIN: f32 = 18.0;
const KEYS: f32 = 170.0;
const WORDS: f32 = 260.0;
const BETWEEN: f32 = 20.0;
const LINE: f32 = 26.0;
/// In each of the two columns. More would not be a glance.
const ROWS: usize = 14;

/// What the guide has to know to leave out what would do nothing now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Around {
    /// Windows are being arranged.
    pub tiling: bool,
    /// The bar is in sight.
    pub bar: bool,
}

/// The guide, with its size in logical units.
#[derive(Debug, Clone, PartialEq)]
pub struct Guide {
    /// What it shows.
    pub scene: Scene,
    /// Width of the surface.
    pub width: f32,
    /// Height of the surface.
    pub height: f32,
}

/// The shortcuts that do something now, to be read at a glance.
pub fn guide(
    bindings: &BTreeMap<Chord, Binding>,
    around: Around,
    theme: Theme,
    language: Language,
) -> Guide {
    let useful = bindings
        .iter()
        .filter(|(_, binding)| around.allows(binding));
    let mut rows = condense(useful, language);
    rows.sort_by_key(|row| row.group);
    let hidden = rows.len().saturating_sub(2 * ROWS);
    rows.truncate(2 * ROWS);

    let mut elements = Vec::new();
    let mut add = |left: f32, top: f32, width: f32, text: &str, ink| {
        elements.push(Element {
            id: elements.len() as u32 + 1,
            area: Area {
                left,
                top,
                width,
                height: LINE,
            },
            role: Role::Text,
            name: text.into(),
            text: text.into(),
            icon: None,
            image: None,
            centered: false,
            ink,
            fill: None,
            border: None,
        });
    };
    let column = KEYS + WORDS;
    let width = 2.0 * MARGIN + 2.0 * column + BETWEEN;
    let half = rows.len().div_ceil(2);
    for (index, row) in rows.iter().enumerate() {
        let (side, line) = (index / half.max(1), index % half.max(1));
        let left = MARGIN + side as f32 * (column + BETWEEN);
        let top = MARGIN + line as f32 * LINE;
        let ink = theme.accent_over(theme.opaque().surface, 4.5);
        add(left, top, KEYS, &row.keys, ink);
        add(left + KEYS, top, WORDS, &row.words, theme.text);
    }
    let mut bottom = MARGIN + half as f32 * LINE;
    if hidden > 0 {
        let text = match language {
            Language::English => format!("And {hidden} more, in the settings of Rheo"),
            Language::Spanish => format!("Y {hidden} más, en los ajustes de Rheo"),
        };
        add(MARGIN, bottom, width - 2.0 * MARGIN, &text, theme.muted);
        bottom += LINE;
    }
    Guide {
        scene: Scene {
            background: theme.opaque().surface,
            elements,
        },
        width,
        height: bottom + MARGIN,
    }
}

impl Around {
    fn allows(self, binding: &Binding) -> bool {
        let Action::Command(request) = &binding.action else {
            return true;
        };
        match request {
            Request::Move { .. }
            | Request::Resize { .. }
            | Request::ResetSizes
            | Request::NextLayout
            | Request::SetLayout { .. }
            | Request::ToggleFloating => self.tiling,
            Request::FocusBar => self.bar,
            _ => true,
        }
    }
}

struct Row {
    group: Group,
    keys: String,
    words: String,
}

/// Four arrows or nine numbers that do the same thing, each with its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Family {
    Focus,
    Move,
    Show,
    Send,
}

impl Family {
    /// The family of a shortcut, if its key says where.
    fn of(chord: Chord, action: &Action) -> Option<Self> {
        let Action::Command(request) = action else {
            return None;
        };
        let arrow = |direction: &Direction| {
            let code = match direction {
                Direction::Left => 0x25,
                Direction::Up => 0x26,
                Direction::Right => 0x27,
                Direction::Down => 0x28,
            };
            chord.key == Key(code)
        };
        let digit = |number: &u8| chord.key == Key(b'0' + number);
        match request {
            Request::Focus { direction } if arrow(direction) => Some(Self::Focus),
            Request::Move { direction } if arrow(direction) => Some(Self::Move),
            Request::ShowWorkspace { number } if digit(number) => Some(Self::Show),
            Request::MoveToWorkspace { number } if digit(number) => Some(Self::Send),
            _ => None,
        }
    }

    fn size(self) -> usize {
        match self {
            Self::Focus | Self::Move => 4,
            Self::Show | Self::Send => 9,
        }
    }

    fn words(self, language: Language) -> (Group, &'static str) {
        let (group, english, spanish) = match self {
            Self::Focus => (
                Group::Focus,
                "Focus the window on that side",
                "Enfocar la ventana de ese lado",
            ),
            Self::Move => (
                Group::Window,
                "Move the window to that side",
                "Mover la ventana a ese lado",
            ),
            Self::Show => (
                Group::Workspaces,
                "Go to that workspace",
                "Ir a ese workspace",
            ),
            Self::Send => (
                Group::Send,
                "Send the window to that workspace",
                "Enviar la ventana a ese workspace",
            ),
        };
        match language {
            Language::English => (group, english),
            Language::Spanish => (group, spanish),
        }
    }
}

/// Puts in one row what is the same with another arrow or number.
fn condense<'a>(
    all: impl Iterator<Item = (&'a Chord, &'a Binding)> + Clone,
    language: Language,
) -> Vec<Row> {
    // How many of each there are, and 0 once it has its row.
    let mut families: BTreeMap<(Family, Modifiers), usize> = BTreeMap::new();
    let family = |chord: Chord, binding: &Binding| {
        Family::of(chord, &binding.action).map(|family| (family, chord.modifiers))
    };
    for (chord, binding) in all.clone() {
        if let Some(family) = family(*chord, binding) {
            *families.entry(family).or_default() += 1;
        }
    }
    families.retain(|(family, _), count| *count == family.size());
    let mut rows = Vec::new();
    for (chord, binding) in all {
        let Some(key) = family(*chord, binding).filter(|key| families.contains_key(key)) else {
            // Those of an incomplete family go one by one.
            let (group, words) = describe(&binding.action, language);
            rows.push(Row {
                group,
                keys: chord_text(*chord, language),
                words,
            });
            continue;
        };
        if families.insert(key, 0) == Some(0) {
            continue;
        }
        let (group, words) = key.0.words(language);
        let one = chord_text(*chord, language);
        let held = one.rsplit_once(" + ").map_or("", |(held, _)| held);
        let keys = match (key.0, language) {
            (Family::Show | Family::Send, _) => "1…9",
            (_, Language::English) => "arrows",
            (_, Language::Spanish) => "flechas",
        };
        rows.push(Row {
            group,
            keys: format!("{held} + {keys}"),
            words: words.into(),
        });
    }
    rows
}

#[cfg(test)]
mod tests {
    use rheo_config::{Config, Keyboard};

    use super::*;

    const ALL: Around = Around {
        tiling: true,
        bar: true,
    };

    fn texts(keyboard: &Keyboard, around: Around) -> Vec<String> {
        let bindings = keyboard.bindings().unwrap();
        let guide = guide(&bindings, around, Theme::DARK, Language::Spanish);
        let elements = guide.scene.elements;
        for (index, one) in elements.iter().enumerate() {
            assert!(one.area.right() <= guide.width && one.area.bottom() <= guide.height);
            for other in &elements[index + 1..] {
                let (one, other) = (one.area, other.area);
                assert!(
                    one.right() <= other.left
                        || other.right() <= one.left
                        || one.bottom() <= other.top
                        || other.bottom() <= one.top
                );
            }
        }
        elements.into_iter().map(|element| element.text).collect()
    }

    fn keyboard(bindings: &str) -> Keyboard {
        let config = Config::parse(&format!("[keyboard.bindings]\n{bindings}"));
        config.unwrap().keyboard
    }

    #[test]
    fn arrows_and_numbers_take_one_row() {
        let texts = texts(&Keyboard::default(), ALL);
        for row in [
            "SUPER + flechas",
            "SUPER + Mayús + flechas",
            "SUPER + 1…9",
            "SUPER + Mayús + 1…9",
            "SUPER + Q",
        ] {
            assert_eq!(texts.iter().filter(|text| *text == row).count(), 1, "{row}");
        }
        assert!(!texts.contains(&"SUPER + 5".to_owned()));
    }

    #[test]
    fn an_incomplete_family_goes_one_by_one() {
        let texts = texts(&keyboard("'super+5' = ''"), ALL);
        assert!(!texts.contains(&"SUPER + 1…9".to_owned()));
        assert!(texts.contains(&"SUPER + 4".to_owned()));
        assert!(!texts.contains(&"SUPER + 5".to_owned()));
    }

    #[test]
    fn what_would_do_nothing_is_left_out() {
        let around = Around {
            tiling: false,
            bar: false,
        };
        let texts = texts(&Keyboard::default(), around);
        assert!(!texts.contains(&"SUPER + T".to_owned()));
        assert!(!texts.contains(&"SUPER + Mayús + B".to_owned()));
        assert!(texts.contains(&"SUPER + Q".to_owned()));
    }

    #[test]
    fn too_many_are_counted() {
        let many: String = (b'a'..=b'z')
            .map(|letter| format!("'ctrl+alt+{}' = 'close'\n", char::from(letter)))
            .collect();
        let texts = texts(&keyboard(&many), ALL);
        assert!(texts.last().unwrap().starts_with("Y "));
    }

    #[test]
    fn nothing_is_also_possible() {
        let guide = guide(&BTreeMap::new(), ALL, Theme::DARK, Language::English);
        assert!(guide.scene.elements.is_empty());
    }
}
