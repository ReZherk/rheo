//! Contents of the dock and what each part does: the applications that the user
//! keeps in it and the ones that are open, and nothing else.
//!
//! It knows nothing about Windows or the engine: it receives windows as numbers
//! and applications as texts that tell them apart.

use std::collections::BTreeMap;
use std::sync::Arc;

use rheo_render::{Area, Attention, Element, Image, Language, Role, Scene, Theme};

/// Height of the dock, in logical units, with room above for a name.
pub const HEIGHT: f32 = LABEL + LABEL_GAP + PLATE + MARGIN;
/// Part of the height that windows have to leave free.
pub const RESERVED: f32 = PLATE + 2.0 * MARGIN;
/// Side of an icon, in logical units.
pub const ICON: f32 = SLOT - 2.0 * Element::PICTURE_MARGIN;

const LABEL: f32 = 26.0;
const LABEL_GAP: f32 = 6.0;
const PLATE: f32 = 54.0;
const MARGIN: f32 = 6.0;
/// Place of an icon.
const SLOT: f32 = 42.0;
/// With many applications they get closer, and smaller only until here.
const SMALLEST: f32 = 30.0;
const BETWEEN: f32 = 2.0;
const SIDE: f32 = 8.0;
/// Space between what is kept and what is only open.
const DIVISION: f32 = 13.0;
const DOT: f32 = 4.0;

/// Buttons have their own numbers, from this one.
const FIRST: u32 = 1000;
const PLATE_ID: u32 = 1;
const LABEL_ID: u32 = 2;
const DIVISION_ID: u32 = 3;
const HINT_ID: u32 = 4;
/// The mark under a button has its number plus this one.
const MARK: u32 = 1_000_000;

// Symbols of the font "Segoe Fluent Icons", part of Windows 11.
const PIN: char = '\u{E718}';
const UNPIN: char = '\u{E77A}';
const OPEN: char = '\u{E8A7}';
const CLOSE: char = '\u{E8BB}';

/// What the user wants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Start an application.
    Open(String),
    /// Go to a window, wherever it is.
    Show(i64),
    /// Put a window away.
    Minimize(i64),
    /// Ask these windows to close.
    Close(Vec<i64>),
    /// Keep these applications in the dock, in this order.
    Keep(Vec<String>),
}

struct Details {
    name: String,
    image: Option<Arc<Image>>,
}

/// The applications of the dock.
pub struct Dock {
    language: Language,
    kept: Vec<String>,
    /// Open windows with their application, from the one open the longest.
    windows: Vec<(i64, String)>,
    focused: Option<i64>,
    /// Windows in the order in which they were used, the last one at the end.
    used: Vec<i64>,
    details: BTreeMap<String, Details>,
    /// Every application seen, so that each one always has the same number.
    seen: Vec<String>,
}

/// Whether two texts are the same application. Paths ignore case.
fn same(one: &str, other: &str) -> bool {
    one.eq_ignore_ascii_case(other)
}

impl Dock {
    /// An empty dock.
    pub fn new(language: Language) -> Self {
        Self {
            language,
            kept: Vec::new(),
            windows: Vec::new(),
            focused: None,
            used: Vec::new(),
            details: BTreeMap::new(),
            seen: Vec::new(),
        }
    }

    /// Changes the applications that are always there.
    pub fn set_kept(&mut self, kept: Vec<String>) {
        self.kept = kept;
        self.number();
    }

    /// Changes the open windows, each one with its application, and which one
    /// is in use. Those that were already there keep their place.
    pub fn set_windows(&mut self, windows: Vec<(i64, String)>, focused: Option<i64>) {
        self.windows
            .retain(|old| windows.iter().any(|new| new == old));
        for window in windows {
            if !self.windows.contains(&window) {
                self.windows.push(window);
            }
        }
        let open = |id: &i64| self.windows.iter().any(|(window, _)| window == id);
        self.focused = focused.filter(open);
        self.used.retain(open);
        if let Some(id) = self.focused {
            self.used.retain(|other| *other != id);
            self.used.push(id);
        }
        self.number();
    }

    fn number(&mut self) {
        let all = self.kept.iter();
        for app in all.chain(self.windows.iter().map(|(_, app)| app)) {
            if !self.seen.iter().any(|seen| same(seen, app)) {
                self.seen.push(app.clone());
            }
        }
    }

    /// Applications in sight whose name and icon are still unknown.
    pub fn unknown(&self) -> Vec<String> {
        let (kept, open) = self.apps();
        let all = kept.into_iter().chain(open);
        all.filter(|app| !self.details.contains_key(*app))
            .map(ToOwned::to_owned)
            .collect()
    }

    /// Says what an application is called and how it looks.
    pub fn describe(&mut self, app: String, name: String, image: Option<Image>) {
        let image = image.map(Arc::new);
        self.details.insert(app, Details { name, image });
    }

    /// Forgets every icon, because another size is needed.
    pub fn forget_icons(&mut self) {
        self.details.clear();
    }

    /// What is kept, and what is only open.
    fn apps(&self) -> (Vec<&str>, Vec<&str>) {
        let kept: Vec<&str> = self.kept.iter().map(String::as_str).collect();
        let mut open: Vec<&str> = Vec::new();
        for (_, app) in &self.windows {
            if !kept.iter().chain(&open).any(|other| same(other, app)) {
                open.push(app);
            }
        }
        (kept, open)
    }

    fn windows_of(&self, app: &str) -> Vec<i64> {
        let windows = self.windows.iter();
        let windows = windows.filter(|(_, other)| same(other, app));
        windows.map(|(id, _)| *id).collect()
    }

    fn id(&self, app: &str) -> u32 {
        let position = self.seen.iter().position(|seen| same(seen, app));
        FIRST + position.unwrap_or_default() as u32
    }

    fn app(&self, id: u32) -> Option<&str> {
        let index = id.checked_sub(FIRST)? as usize;
        self.seen.get(index).map(String::as_str)
    }

    fn name<'a>(&'a self, app: &'a str) -> &'a str {
        match self.details.get(app) {
            Some(details) => &details.name,
            // Until its name is known, the one of its file.
            None => app.rsplit(['\\', '/']).next().unwrap_or(app),
        }
    }

    fn say(&self, english: &'static str, spanish: &'static str) -> &'static str {
        match self.language {
            Language::English => english,
            Language::Spanish => spanish,
        }
    }

    /// The dock, in the middle of a surface this wide. `measure` says how wide
    /// a text is.
    pub fn scene(
        &self,
        width: f32,
        theme: Theme,
        attention: Attention,
        measure: &dyn Fn(&str) -> f32,
    ) -> Scene {
        let part = |id, area, role, name: &str| Element {
            id,
            area,
            role,
            name: name.into(),
            text: String::new(),
            icon: None,
            image: None,
            centered: true,
            ink: theme.text,
            fill: None,
            border: None,
        };
        let top = LABEL + LABEL_GAP;
        let see_through = theme.surface.opacity < 100;
        let plate_color = if see_through {
            theme.surface.with_opacity(75)
        } else {
            theme.surface
        };
        let plate = |length: f32| {
            let area = Area {
                left: (width - length) / 2.0,
                top,
                width: length,
                height: PLATE,
            };
            let mut plate = part(PLATE_ID, area, Role::Text, "Dock");
            plate.fill = Some(plate_color);
            // In high contrast, what is raised has the usual background.
            plate.border = Some(if theme.raised == theme.surface {
                theme.text
            } else {
                theme.raised
            });
            plate
        };
        let background = theme.surface.with_opacity(0);

        let (kept, open) = self.apps();
        let count = kept.len() + open.len();
        if count == 0 {
            let hint = self.say(
                "Open an application and right-click its icon to keep it here",
                "Abre un programa y haz clic derecho en su icono para dejarlo aquí",
            );
            let plate = plate((measure(hint) + 4.0 * SIDE).min(width));
            let mut text = part(HINT_ID, plate.area, Role::Text, hint);
            text.text = hint.into();
            return Scene {
                background,
                elements: vec![plate, text],
            };
        }
        let divided = !kept.is_empty() && !open.is_empty();
        let around = 2.0 * SIDE + if divided { DIVISION } else { 0.0 };
        let room = width - 2.0 * MARGIN - around;
        let slot = (room / count as f32 - BETWEEN).clamp(SMALLEST, SLOT);
        // What does not fit even so is at the end, and is only open.
        let count = count.min((room / (slot + BETWEEN)) as usize);
        let length = around + count as f32 * (slot + BETWEEN) - BETWEEN;
        let plate = plate(length);
        let mut left = plate.area.left + SIDE;
        let mut elements = vec![plate];
        let pointed = attention.focused.or(attention.hovered);
        let mut label = None;
        for (index, app) in kept.iter().chain(&open).take(count).enumerate() {
            if divided && index == kept.len() {
                let area = Area {
                    left: left + (DIVISION - BETWEEN) / 2.0 - 0.5,
                    top: top + 14.0,
                    width: 1.0,
                    height: PLATE - 28.0,
                };
                let mut line = part(DIVISION_ID, area, Role::Text, "");
                line.fill = Some(theme.muted);
                elements.push(line);
                left += DIVISION;
            }
            let area = Area {
                left,
                top: top + (PLATE - slot) / 2.0 - 2.0,
                width: slot,
                height: slot,
            };
            left += slot + BETWEEN;
            let windows = self.windows_of(app);
            let in_use = self.focused.is_some_and(|id| windows.contains(&id));
            let name = self.name(app);
            let id = self.id(app);
            let state = match (windows.len(), in_use) {
                (0, _) => self.say("closed", "cerrado").to_owned(),
                (1, true) => self.say("in use", "en uso").into(),
                (1, false) => self.say("open", "abierto").into(),
                (count, _) => format!("{count} {}", self.say("windows", "ventanas")),
            };
            let mut button = part(id, area, Role::Button, &format!("{name}: {state}"));
            button.image = self.details.get(*app).and_then(|known| known.image.clone());
            if button.image.is_none() {
                let first = name.chars().next();
                button.text = first.map(String::from).unwrap_or_default().to_uppercase();
            }
            if attention.hovered == Some(id) {
                button.fill = Some(theme.raised);
                // In high contrast it has the usual background.
                button.border = (theme.raised == theme.surface).then_some(theme.text);
            }
            if attention.focused == Some(id) {
                button.border = Some(theme.focus);
            }
            elements.push(button);
            if !windows.is_empty() {
                // Its width, and not only its color, says which one is in use.
                let length = if in_use { 4.0 * DOT } else { DOT };
                let area = Area {
                    left: area.left + (slot - length) / 2.0,
                    top: top + PLATE - DOT - 3.0,
                    width: length,
                    height: DOT,
                };
                let mut mark = part(MARK + id, area, Role::Text, "");
                mark.fill = Some(if in_use {
                    theme.accent_over(plate_color, 3.0)
                } else {
                    theme.text
                });
                elements.push(mark);
            }
            if pointed == Some(id) {
                label = Some((name, area.left + area.width / 2.0));
            }
        }
        if let Some((name, middle)) = label {
            let length = (measure(name) + 22.0).min(width);
            let area = Area {
                left: (middle - length / 2.0).clamp(0.0, width - length),
                top: 0.0,
                width: length,
                height: LABEL,
            };
            // The button has already said it.
            let mut text = part(LABEL_ID, area, Role::Text, "");
            text.text = name.into();
            text.fill = Some(theme.opaque().surface);
            text.border = Some(theme.raised);
            elements.push(text);
        }
        Scene {
            background,
            elements,
        }
    }

    /// What a click on a button does.
    pub fn press(&self, id: u32) -> Option<Action> {
        let app = self.app(id)?;
        let windows = self.windows_of(app);
        let last = |id: &&i64| windows.contains(id);
        match self.focused.filter(|id| windows.contains(id)) {
            // Again on the same one puts it away, as the taskbar does.
            Some(id) if windows.len() == 1 => Some(Action::Minimize(id)),
            // The one not used for longest, so that all of them have a turn.
            Some(_) => {
                let never = windows.iter().find(|id| !self.used.contains(id));
                let next = never.or_else(|| self.used.iter().find(last));
                next.map(|id| Action::Show(*id))
            }
            None => {
                let recent = self.used.iter().rev().find(last);
                match recent.or(windows.last()) {
                    Some(id) => Some(Action::Show(*id)),
                    None => Some(Action::Open(app.into())),
                }
            }
        }
    }

    /// Name of the application of a button.
    pub fn title(&self, id: u32) -> Option<&str> {
        self.app(id).map(|app| self.name(app))
    }

    fn menu_items(&self, id: u32) -> Option<Vec<(char, &'static str, Action)>> {
        let app = self.app(id)?;
        let windows = self.windows_of(app);
        let mut kept = self.kept.clone();
        let is_kept = kept.iter().any(|other| same(other, app));
        if !is_kept && windows.is_empty() {
            return None;
        }
        let open = if windows.is_empty() {
            self.say("Open", "Abrir")
        } else {
            self.say("Open another one", "Abrir otra ventana")
        };
        let mut items = vec![(OPEN, open, Action::Open(app.into()))];
        if is_kept {
            kept.retain(|other| !same(other, app));
            let text = self.say("Remove from the dock", "Quitar del dock");
            items.push((UNPIN, text, Action::Keep(kept)));
        } else {
            kept.push(app.into());
            let text = self.say("Keep in the dock", "Dejar en el dock");
            items.push((PIN, text, Action::Keep(kept)));
        }
        if !windows.is_empty() {
            let text = match windows.len() {
                1 => self.say("Close the window", "Cerrar la ventana"),
                _ => self.say("Close its windows", "Cerrar sus ventanas"),
            };
            items.push((CLOSE, text, Action::Close(windows)));
        }
        Some(items)
    }

    /// The menu of a button, for a panel this wide. `None` if its application
    /// is no longer there.
    pub fn menu(&self, id: u32, width: f32, theme: Theme, attention: Attention) -> Option<Scene> {
        const EDGE: f32 = 8.0;
        const ROW: f32 = 34.0;
        const TITLE: f32 = 24.0;
        let items = self.menu_items(id)?;
        let row = |id, top, height, role, text: &str| Element {
            id,
            area: Area {
                left: EDGE,
                top,
                width: width - 2.0 * EDGE,
                height,
            },
            role,
            name: text.into(),
            text: text.into(),
            icon: None,
            image: None,
            centered: false,
            ink: theme.text,
            fill: None,
            border: None,
        };
        let title = self.title(id).unwrap_or_default();
        let mut elements = vec![row(1, EDGE, TITLE, Role::Text, title)];
        let mut top = EDGE + TITLE + 4.0;
        for (index, (icon, text, _)) in items.iter().enumerate() {
            let id = index as u32 + 2;
            let mut button = row(id, top, ROW, Role::Button, text);
            button.icon = Some(*icon);
            if attention.hovered == Some(id) {
                button.fill = Some(theme.raised);
                // In high contrast it has the usual background.
                button.border = (theme.raised == theme.surface).then_some(theme.text);
            }
            if attention.focused == Some(id) {
                button.border = Some(theme.focus);
            }
            elements.push(button);
            top += ROW + 4.0;
        }
        Some(Scene {
            background: theme.opaque().surface,
            elements,
        })
    }

    /// What a button of the menu of another one does.
    pub fn menu_action(&self, id: u32, item: u32) -> Option<Action> {
        let index = item.checked_sub(2)? as usize;
        let items = self.menu_items(id)?.into_iter();
        items.map(|(_, _, action)| action).nth(index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EDGE: &str = "MSEdge";
    const EDITOR: &str = r"C:\Apps\Editor.exe";
    const MUSIC: &str = "Music!App";

    fn dock() -> Dock {
        let mut dock = Dock::new(Language::Spanish);
        dock.set_kept(vec![EDGE.into(), EDITOR.into()]);
        for (app, name) in [(EDGE, "Edge"), (EDITOR, "Editor"), (MUSIC, "Música")] {
            dock.describe(app.into(), name.into(), None);
        }
        dock
    }

    fn open(dock: &mut Dock, windows: &[(i64, &str)], focused: Option<i64>) {
        let windows = windows.iter().map(|(id, app)| (*id, (*app).to_owned()));
        dock.set_windows(windows.collect(), focused);
    }

    fn scene(dock: &Dock, width: f32, hovered: Option<u32>) -> Scene {
        let attention = Attention {
            hovered,
            focused: None,
        };
        dock.scene(width, Theme::DARK, attention, &|text| {
            text.chars().count() as f32 * 7.0
        })
    }

    fn buttons(scene: &Scene) -> Vec<&Element> {
        let all = scene.elements.iter();
        all.filter(|element| element.role.is_control()).collect()
    }

    #[test]
    fn what_is_kept_comes_first_and_what_is_open_follows() {
        let mut dock = dock();
        open(&mut dock, &[(1, MUSIC), (2, EDITOR), (3, MUSIC)], Some(2));
        let scene = scene(&dock, 1920.0, None);
        let names: Vec<&str> = buttons(&scene)
            .iter()
            .map(|one| one.name.as_str())
            .collect();
        let expected = ["Edge: cerrado", "Editor: en uso", "Música: 2 ventanas"];
        assert_eq!(names, expected);
        assert!(scene.element(DIVISION_ID).is_some());
        // A mark for each open one, and the one in use is wider.
        let mark = |app| scene.element(MARK + dock.id(app)).map(|one| one.area.width);
        assert_eq!(mark(EDGE), None);
        assert!(mark(EDITOR) > mark(MUSIC));
    }

    #[test]
    fn everything_is_inside_and_nothing_overlaps() {
        let mut dock = dock();
        let many: Vec<String> = (0..60).map(|number| format!("app{number}")).collect();
        for count in [0, 1, 5, 30, 60] {
            let windows: Vec<(i64, &str)> = many[..count]
                .iter()
                .enumerate()
                .map(|(index, app)| (index as i64, app.as_str()))
                .collect();
            open(&mut dock, &windows, None);
            for width in [800.0, 1920.0, 2560.0] {
                let plain = scene(&dock, width, None);
                let all = buttons(&plain);
                assert!(all.len() >= 2);
                for (index, one) in all.iter().enumerate() {
                    let plate = plain.element(PLATE_ID).unwrap().area;
                    assert!(plate.left >= 0.0 && plate.right() <= width);
                    assert!(one.area.left >= plate.left && one.area.right() <= plate.right());
                    if let Some(next) = all.get(index + 1) {
                        assert!(one.area.right() <= next.area.left);
                    }
                    let hovered = scene(&dock, width, Some(one.id));
                    let label = hovered.element(LABEL_ID).unwrap().area;
                    assert!(label.left >= 0.0 && label.right() <= width);
                    assert!(label.bottom() <= plate.top);
                }
            }
        }
        let empty = scene(&Dock::new(Language::Spanish), 1920.0, None);
        assert!(buttons(&empty).is_empty() && empty.elements.len() == 2);
    }

    #[test]
    fn a_click_opens_goes_puts_away_or_takes_turns() {
        let mut dock = dock();
        let press = |dock: &Dock, app| dock.press(dock.id(app)).unwrap();
        assert_eq!(press(&dock, EDGE), Action::Open(EDGE.into()));
        open(&mut dock, &[(1, EDGE), (2, EDITOR)], Some(2));
        assert_eq!(press(&dock, EDGE), Action::Show(1));
        assert_eq!(press(&dock, EDITOR), Action::Minimize(2));
        let three = [(1, EDGE), (2, EDITOR), (3, EDGE), (4, EDGE)];
        open(&mut dock, &three, Some(3));
        open(&mut dock, &three, Some(1));
        open(&mut dock, &three, Some(2));
        // The last one used.
        assert_eq!(press(&dock, EDGE), Action::Show(1));
        open(&mut dock, &three, Some(1));
        assert_eq!(press(&dock, EDGE), Action::Show(4));
        open(&mut dock, &three, Some(4));
        assert_eq!(press(&dock, EDGE), Action::Show(3));
        assert_eq!(dock.press(PLATE_ID), None);
    }

    #[test]
    fn the_menu_keeps_removes_and_closes() {
        let mut dock = dock();
        open(&mut dock, &[(1, MUSIC), (2, MUSIC)], None);
        let texts = |dock: &Dock, app| {
            let scene = dock.menu(dock.id(app), 300.0, Theme::DARK, Attention::default());
            let elements = scene.unwrap().elements.into_iter();
            elements.map(|one| one.text).collect::<Vec<_>>()
        };
        let music = [
            "Música",
            "Abrir otra ventana",
            "Dejar en el dock",
            "Cerrar sus ventanas",
        ];
        assert_eq!(texts(&dock, MUSIC), music);
        assert_eq!(texts(&dock, EDGE), ["Edge", "Abrir", "Quitar del dock"]);
        let id = dock.id(MUSIC);
        let all = [EDGE, EDITOR, MUSIC].map(String::from);
        assert_eq!(dock.menu_action(id, 3), Some(Action::Keep(all.into())));
        assert_eq!(dock.menu_action(id, 4), Some(Action::Close(vec![1, 2])));
        assert_eq!(dock.menu_action(id, 1), None);
        let remove = Action::Keep(vec![EDITOR.into()]);
        assert_eq!(dock.menu_action(dock.id(EDGE), 3), Some(remove));
        // It closed by itself while its menu was open.
        open(&mut dock, &[], None);
        assert!(
            dock.menu(id, 300.0, Theme::DARK, Attention::default())
                .is_none()
        );
    }

    #[test]
    fn places_and_numbers_do_not_change_under_the_mouse() {
        let mut dock = dock();
        open(&mut dock, &[(5, "a"), (3, "b")], None);
        let before = (dock.id("a"), dock.id("b"));
        // Windows may come in any order, and paths in any case.
        open(&mut dock, &[(1, "c"), (3, "b"), (5, "a")], None);
        let scene = scene(&dock, 1920.0, None);
        let ids: Vec<u32> = buttons(&scene).iter().map(|one| one.id).collect();
        assert_eq!(ids[2..4], [before.0, before.1]);
        open(&mut dock, &[(7, r"c:\apps\EDITOR.exe")], None);
        assert_eq!(dock.apps().1.len(), 0);
        assert_eq!(dock.press(dock.id(EDITOR)), Some(Action::Show(7)));
    }

    #[test]
    fn only_what_is_in_sight_is_asked_for() {
        let mut dock = dock();
        assert!(dock.unknown().is_empty());
        open(&mut dock, &[(1, "new"), (2, "new")], None);
        assert_eq!(dock.unknown(), ["new"]);
        dock.forget_icons();
        assert_eq!(dock.unknown(), [EDGE, EDITOR, "new"]);
    }
}
