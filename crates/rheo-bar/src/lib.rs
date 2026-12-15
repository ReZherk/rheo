//! Contents of the bar and what each part does.
//!
//! It knows nothing about Windows: it turns the state of the engine into a
//! [`Scene`], and the buttons of that scene into requests.

use rheo_ipc::{Request, Status, Workspace};
use rheo_render::{Area, Attention, Color, Element, Language, Role, Scene, Theme};

/// Height of the bar, in logical units.
pub const HEIGHT: f32 = 30.0;

const MARGIN: f32 = 12.0;
const GAP: f32 = 4.0;
const PADDING: f32 = 8.0;
const INSET: f32 = 3.0;
const ICON_WIDTH: f32 = 20.0;
/// Narrower than this, the name of an application says nothing.
const USEFUL_TEXT: f32 = 48.0;

// Symbols of the font "Segoe Fluent Icons", part of Windows 11.
const CHECK: char = '\u{E73E}';
const PLAY: char = '\u{E768}';

// Workspaces use their own number as identifier.
const APP: u32 = 100;
const RESUME: u32 = 101;
const LAYOUT: u32 = 102;
const TILING: u32 = 103;
const KEYS: u32 = 104;
const BATTERY: u32 = 105;
const CLOCK: u32 = 106;

/// Charge of the battery.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Battery {
    /// From 0 to 100.
    pub percent: u8,
    /// Connected to the mains.
    pub charging: bool,
}

/// Everything that the bars show.
#[derive(Debug, Clone, PartialEq)]
pub struct Content {
    /// State of the engine.
    pub status: Status,
    /// Every workspace.
    pub workspaces: Vec<Workspace>,
    /// Name of the application in use, or empty.
    pub app: String,
    /// `None` without a battery.
    pub battery: Option<Battery>,
    /// Date and time, as the user prefers them.
    pub clock: String,
    /// Colors.
    pub theme: Theme,
    /// Language.
    pub language: Language,
}

impl Content {
    /// The bar of one monitor. `measure` says how wide a text is.
    pub fn scene(
        &self,
        monitor: &str,
        width: f32,
        attention: Attention,
        measure: &dyn Fn(&str) -> f32,
    ) -> Scene {
        let painter = Painter {
            theme: self.theme,
            attention,
            measure,
        };
        let mut center: Vec<Element> = self
            .workspaces
            .iter()
            .map(|workspace| self.workspace(workspace, monitor, &painter))
            .collect();
        let mut right = self.right(monitor, &painter);

        let right_start = line_up(&mut right, |total| width - MARGIN - total);
        // On a narrow monitor, first go the workspaces with nothing to see.
        let room = right_start - 2.0 * MARGIN;
        if length(&center) > room {
            let useful = |number: u32| {
                let mut all = self.workspaces.iter();
                let this = all.find(|workspace| u32::from(workspace.number) == number);
                this.is_some_and(|workspace| workspace.visible || workspace.windows > 0)
            };
            center.retain(|element| useful(element.id));
        }
        while length(&center) > room {
            center.pop();
        }
        // In the middle, unless the right side needs that space.
        let center_start = line_up(&mut center, |total| {
            ((width - total) / 2.0)
                .min(right_start - MARGIN - total)
                .max(MARGIN)
        });

        let room = center_start - 2.0 * MARGIN;
        let mut elements = Vec::new();
        if !self.app.is_empty() && room >= USEFUL_TEXT {
            let mut app = painter.element(APP, Role::Text, &self.app, None, false);
            app.area.left = MARGIN;
            app.area.width = app.area.width.min(room);
            app.centered = false;
            elements.push(app);
        }
        elements.extend(center);
        elements.extend(right);
        Scene {
            background: self.theme.surface,
            elements,
        }
    }

    fn workspace(&self, workspace: &Workspace, monitor: &str, painter: &Painter<'_>) -> Element {
        let number = workspace.number;
        let text = if workspace.name.is_empty() {
            number.to_string()
        } else {
            format!("{number} {}", workspace.name)
        };
        let here = workspace.visible && workspace.monitor.as_deref() == Some(monitor);
        let mut element = painter.element(u32::from(number), Role::Button, &text, None, here);
        if !here && workspace.windows == 0 {
            element.ink = self.theme.muted;
        }
        // On another monitor. It is not filled, so color is not the only sign.
        if workspace.visible && !here && element.border.is_none() {
            element.border = Some(self.theme.accent);
        }
        let windows = workspace.windows;
        let count = match (self.language, windows) {
            (Language::English, 0) => "empty".into(),
            (Language::English, 1) => "1 window".into(),
            (Language::English, _) => format!("{windows} windows"),
            (Language::Spanish, 0) => "vacío".into(),
            (Language::Spanish, 1) => "1 ventana".into(),
            (Language::Spanish, _) => format!("{windows} ventanas"),
        };
        let place = match (here, workspace.visible) {
            (true, _) => self.say(", shown here", ", a la vista aquí"),
            (_, true) => self.say(", shown on another monitor", ", a la vista en otro monitor"),
            _ => "",
        };
        element.name = format!("Workspace {text}, {count}{place}");
        element
    }

    fn right(&self, monitor: &str, painter: &Painter<'_>) -> Vec<Element> {
        let mut elements = Vec::new();
        let status = &self.status;
        let mut button = |id, text: &str, name: String, icon, active| {
            let mut element = painter.element(id, Role::Button, text, icon, active);
            element.name = name;
            elements.push(element);
        };
        if status.mode == "paused" {
            let text = self.say("Paused", "En pausa");
            let name = self.say("Rheo is paused. Resume", "Rheo está en pausa. Reanudar");
            button(RESUME, text, name.into(), Some(PLAY), true);
        } else {
            let mut shown = self.workspaces.iter().filter(|workspace| workspace.visible);
            let shown = shown.find(|workspace| workspace.monitor.as_deref() == Some(monitor));
            let layout = shown.map_or(&status.layout, |workspace| &workspace.layout);
            if status.tiling {
                let change = self.say("Change to the next one", "Cambiar al siguiente");
                button(
                    LAYOUT,
                    layout,
                    format!("Layout {layout}. {change}"),
                    None,
                    false,
                );
            }
            for (id, text, on) in [
                (TILING, "Tiling", status.tiling),
                (KEYS, self.say("Shortcuts", "Atajos"), status.keyboard),
            ] {
                let state = match on {
                    true => self.say("on", "encendido"),
                    false => self.say("off", "apagado"),
                };
                button(
                    id,
                    text,
                    format!("{text}: {state}"),
                    on.then_some(CHECK),
                    false,
                );
            }
        }
        if let Some(Battery { percent, charging }) = self.battery {
            let text = format!("{percent} %");
            let icon = Some(battery_icon(percent, charging));
            let mut element = painter.element(BATTERY, Role::Text, &text, icon, false);
            let state = if charging {
                self.say(", plugged in", ", enchufada")
            } else {
                ""
            };
            element.name = format!("{} {text}{state}", self.say("Battery", "Batería"));
            elements.push(element);
        }
        elements.push(painter.element(CLOCK, Role::Text, &self.clock, None, false));
        elements
    }

    /// What a button asks the engine to do, on the monitor of its bar.
    pub fn request(&self, monitor: &str, id: u32) -> Option<Request> {
        let request = match id {
            RESUME => Request::Resume,
            LAYOUT => Request::NextLayout,
            TILING => Request::Tiling {
                enabled: !self.status.tiling,
            },
            KEYS => Request::Keyboard {
                enabled: !self.status.keyboard,
            },
            _ => Request::ShowWorkspace {
                number: self
                    .workspaces
                    .iter()
                    .map(|workspace| workspace.number)
                    .find(|number| u32::from(*number) == id)?,
            },
        };
        Some(Request::OnMonitor {
            monitor: monitor.into(),
            request: Box::new(request),
        })
    }

    fn say(&self, english: &'static str, spanish: &'static str) -> &'static str {
        match self.language {
            Language::English => english,
            Language::Spanish => spanish,
        }
    }
}

struct Painter<'a> {
    theme: Theme,
    attention: Attention,
    measure: &'a dyn Fn(&str) -> f32,
}

impl Painter<'_> {
    /// An element without a position yet.
    fn element(
        &self,
        id: u32,
        role: Role,
        text: &str,
        icon: Option<char>,
        active: bool,
    ) -> Element {
        let hovered = self.attention.hovered == Some(id) && role == Role::Button;
        let (ink, fill) = match (active, hovered) {
            (true, _) => (self.theme.on_accent, Some(self.theme.accent)),
            (_, true) => (self.theme.text, Some(self.theme.raised)),
            _ => (self.theme.text, None),
        };
        let focused = self.attention.focused == Some(id);
        // In high contrast, what is under the mouse has the usual background.
        let border: Option<Color> = if focused {
            Some(self.theme.focus)
        } else {
            (hovered && fill == Some(self.theme.surface)).then_some(self.theme.text)
        };
        let icon_width = if icon.is_some() { ICON_WIDTH } else { 0.0 };
        let width = (self.measure)(text).ceil() + icon_width + 2.0 * PADDING;
        Element {
            id,
            area: Area {
                left: 0.0,
                top: INSET,
                width: width.max(HEIGHT - INSET),
                height: HEIGHT - 2.0 * INSET,
            },
            role,
            name: text.into(),
            text: text.into(),
            icon,
            image: None,
            centered: true,
            ink,
            fill,
            border,
        }
    }
}

/// Width of several elements, one after another.
fn length(elements: &[Element]) -> f32 {
    let widths: f32 = elements.iter().map(|element| element.area.width).sum();
    widths + GAP * elements.len().saturating_sub(1) as f32
}

/// Places elements one after another. Returns where the first one starts.
fn line_up(elements: &mut [Element], start: impl Fn(f32) -> f32) -> f32 {
    let start = start(length(elements));
    let mut left = start;
    for element in elements {
        element.area.left = left;
        left += element.area.width + GAP;
    }
    start
}

fn battery_icon(percent: u8, charging: bool) -> char {
    let tenths = u32::from(percent.min(100) / 10);
    let code = match (charging, tenths) {
        (false, 10) => 0xE83F,
        (false, _) => 0xE850 + tenths,
        (true, 10) => 0xEA93,
        (true, 9) => 0xE83E,
        (true, _) => 0xE85A + tenths,
    };
    char::from_u32(code).unwrap_or(' ')
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT: &str = r"\\.\DISPLAY1";
    const MAIN: &str = r"\\.\DISPLAY2";

    fn content() -> Content {
        let workspace = |number: u8| Workspace {
            number,
            name: if number == 2 {
                "Web".into()
            } else {
                String::new()
            },
            monitor: match number {
                1 => Some(MAIN.into()),
                2 => Some(LEFT.into()),
                _ => None,
            },
            visible: number <= 2,
            current: number == 1,
            windows: usize::from(number == 1) * 3,
            layout: if number == 2 { "grid" } else { "master-stack" }.into(),
        };
        Content {
            status: Status {
                version: "0.1.0".into(),
                pid: 1,
                mode: "compatible".into(),
                tiling: true,
                layout: "master-stack".into(),
                workspace: 1,
                keyboard: false,
                safe_mode: false,
                uptime_seconds: 0,
                startup_ms: 0,
                tiled: 3,
                floating: 0,
                ignored: 0,
                monitors: 2,
                config_problem: None,
                bar: true,
                launcher: false,
                launcher_history: false,
                launcher_files: false,
            },
            workspaces: (1..=9).map(workspace).collect(),
            app: "Microsoft Edge".into(),
            battery: Some(Battery {
                percent: 84,
                charging: true,
            }),
            clock: "mar 15 dic  14:32".into(),
            theme: Theme::DARK,
            language: Language::Spanish,
        }
    }

    fn scene(content: &Content, monitor: &str, width: f32) -> Scene {
        let measure = |text: &str| text.chars().count() as f32 * 7.0;
        content.scene(monitor, width, Attention::default(), &measure)
    }

    fn find(scene: &Scene, id: u32) -> Option<&Element> {
        scene.elements.iter().find(|element| element.id == id)
    }

    #[test]
    fn nothing_overlaps_or_leaves_the_bar() {
        // A small laptop held sideways, common monitors and an ultrawide.
        for width in [768.0, 1080.0, 1280.0, 1920.0, 2560.0, 5120.0] {
            for paused in [false, true] {
                let mut content = content();
                if paused {
                    content.status.mode = "paused".into();
                }
                let scene = scene(&content, MAIN, width);
                for pair in scene.elements.windows(2) {
                    assert!(
                        pair[0].area.right() < pair[1].area.left,
                        "{width}: {pair:?}"
                    );
                }
                let last = scene.elements.last().unwrap();
                assert!(last.area.right() <= width, "{width}: {last:?}");
                assert!(scene.elements[0].area.left >= 0.0);
            }
        }
    }

    #[test]
    fn a_narrow_bar_keeps_the_workspaces_in_use() {
        let scene = scene(&content(), MAIN, 768.0);
        assert!(find(&scene, 1).is_some() && find(&scene, 2).is_some());
        assert!(find(&scene, 5).is_none());
        assert!(find(&scene, CLOCK).is_some());
    }

    #[test]
    fn each_bar_marks_the_workspace_of_its_monitor() {
        let content = content();
        let (here, there) = (scene(&content, MAIN, 1920.0), scene(&content, LEFT, 1920.0));
        let accent = Some(Theme::DARK.accent);
        assert_eq!(find(&here, 1).unwrap().fill, accent);
        assert_eq!(find(&here, 2).unwrap().fill, None);
        assert_eq!(find(&here, 2).unwrap().border, accent);
        assert_eq!(find(&there, 2).unwrap().fill, accent);
        assert_eq!(find(&here, LAYOUT).unwrap().text, "master-stack");
        assert_eq!(find(&there, LAYOUT).unwrap().text, "grid");
    }

    #[test]
    fn names_say_what_colors_show() {
        let content = content();
        let scene = scene(&content, MAIN, 1920.0);
        let name = |id| find(&scene, id).unwrap().name.as_str();
        assert_eq!(name(1), "Workspace 1, 3 ventanas, a la vista aquí");
        assert_eq!(
            name(2),
            "Workspace 2 Web, vacío, a la vista en otro monitor"
        );
        assert_eq!(name(TILING), "Tiling: encendido");
        assert_eq!(name(KEYS), "Atajos: apagado");
        assert_eq!(name(BATTERY), "Batería 84 %, enchufada");
        assert!(
            scene
                .elements
                .iter()
                .all(|element| !element.name.is_empty())
        );
    }

    #[test]
    fn every_button_does_something_and_texts_do_not() {
        let mut content = content();
        for mode in ["compatible", "paused"] {
            content.status.mode = mode.into();
            for element in scene(&content, MAIN, 1920.0).elements {
                let request = content.request(MAIN, element.id);
                assert_eq!(
                    request.is_some(),
                    element.role == Role::Button,
                    "{element:?}"
                );
            }
        }
        let ask = |id| match content.request(MAIN, id) {
            Some(Request::OnMonitor { monitor, request }) => {
                assert_eq!(monitor, MAIN);
                *request
            }
            other => panic!("{other:?}"),
        };
        assert_eq!(ask(7), Request::ShowWorkspace { number: 7 });
        assert_eq!(ask(TILING), Request::Tiling { enabled: false });
        assert_eq!(ask(KEYS), Request::Keyboard { enabled: true });
        assert_eq!(ask(RESUME), Request::Resume);
    }

    #[test]
    fn a_paused_engine_only_offers_to_resume() {
        let mut content = content();
        content.status.mode = "paused".into();
        let scene = scene(&content, MAIN, 1920.0);
        assert!(find(&scene, RESUME).is_some());
        assert!(find(&scene, TILING).is_none() && find(&scene, LAYOUT).is_none());
    }

    #[test]
    fn the_battery_has_a_symbol_for_every_level() {
        let icons = |charging| (0..=10).map(move |tenth| battery_icon(tenth * 10, charging));
        let mut all: Vec<char> = icons(false).chain(icons(true)).collect();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), 22);
        assert!(!all.contains(&' '));
    }
}
