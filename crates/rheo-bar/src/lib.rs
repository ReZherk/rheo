//! Contents of the bar and what each part does.
//!
//! It knows nothing about Windows: it turns the state of the engine into a
//! [`Scene`], and the buttons of that scene into [`Action`]s.

mod panel;

pub use panel::{Action, PANEL_WIDTH, Panel};
use rheo_core::{Computer, Link, Network, Order, Volume};
use rheo_ipc::{BarModule, Request, Status, Workspace};
use rheo_render::{Area, Attention, Color, Element, Language, Role, Scene, Theme};

/// Height of the bar, in logical units.
pub const HEIGHT: f32 = 30.0;

const MARGIN: f32 = 12.0;
const GAP: f32 = 4.0;
const PADDING: f32 = 8.0;
const INSET: f32 = 3.0;
const ICON_WIDTH: f32 = 20.0;
/// A longer title would leave no room for the rest.
const MEDIA_WIDTH: f32 = 180.0;
/// Narrower than this, the name of an application says nothing.
const USEFUL_TEXT: f32 = 48.0;

// Symbols of the font "Segoe Fluent Icons", part of Windows 11.
const CHECK: char = '\u{E73E}';
const PLAY: char = '\u{E768}';
const LOGO: char = '\u{E700}';
const MUSIC: char = '\u{E8D6}';
const CHIP: char = '\u{E950}';
const SHIELD: char = '\u{EA18}';
const SWITCHES: char = '\u{E9E9}';

// Workspaces use their own number as identifier.
const APP: u32 = 100;
const RESUME: u32 = 101;
const LAYOUT: u32 = 102;
const TILING: u32 = 103;
const KEYS: u32 = 104;
const BATTERY: u32 = 105;
const CLOCK: u32 = 106;
const MENU: u32 = 107;
const MEDIA: u32 = 108;
const PERFORMANCE: u32 = 109;
const NETWORK: u32 = 110;
const BLUETOOTH: u32 = 111;
const VOLUME: u32 = 112;
const OUT_OF_REACH: u32 = 113;
/// The button of the control center.
pub const CONTROL: u32 = 114;

/// The first to go when there is no room for everything. The volume, the clock
/// and whatever is needed to resume are always there.
const EXPENDABLE: [u32; 8] = [
    PERFORMANCE,
    MEDIA,
    BLUETOOTH,
    KEYS,
    TILING,
    NETWORK,
    LAYOUT,
    BATTERY,
];

/// Each step of the wheel of the mouse, over the volume.
const WHEEL: i32 = 2;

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
    /// Name of every layout.
    pub layouts: Vec<String>,
    /// Applications of the workspace whose panel is open.
    pub apps: Vec<String>,
    /// State of the computer.
    pub computer: Computer,
    /// The panel that is open comes from the control center, and goes back to it.
    pub from_control: bool,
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

        for id in EXPENDABLE {
            if length(&right) > width * 0.6 {
                right.retain(|element| element.id != id);
            }
        }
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

        let mut menu = painter.element(MENU, Role::Button, "", Some(LOGO), false);
        menu.name = self.say("Rheo menu", "Menú de Rheo").into();
        menu.area.left = MARGIN;
        let start = menu.area.right() + GAP;
        let mut elements = Vec::new();
        if menu.area.right() + MARGIN <= center_start {
            elements.push(menu);
        }
        let room = center_start - MARGIN - start;
        if !self.app.is_empty() && room >= USEFUL_TEXT {
            let mut app = painter.element(APP, Role::Button, &self.app, None, false);
            let window = self.say("Window in use", "Ventana en uso");
            app.name = format!("{}. {window}", self.app);
            app.area.left = start;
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
        .with_clear_focus(self.theme.focus)
    }

    fn workspace(&self, workspace: &Workspace, monitor: &str, painter: &Painter<'_>) -> Element {
        let number = workspace.number;
        let text = label(workspace);
        let here = workspace.visible && workspace.monitor.as_deref() == Some(monitor);
        let empty = !here && workspace.windows == 0;
        let shown = match empty && self.only_shapes() {
            true => format!("({text})"),
            false => text.clone(),
        };
        let id = u32::from(number);
        let mut element = painter.element(id, Role::Button, &shown, None, here);
        if empty {
            element.ink = self.theme.muted;
        }
        // On another monitor. It is not filled, so color is not the only sign.
        if workspace.visible && !here && element.border.is_none() {
            element.border = Some(self.theme.accent_over(self.theme.surface, 3.0));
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

    /// In high contrast there is only one color for texts.
    fn only_shapes(&self) -> bool {
        self.theme.muted == self.theme.text
    }

    /// Layout of a monitor.
    fn layout(&self, monitor: &str) -> &String {
        let mut shown = self.workspaces.iter().filter(|workspace| workspace.visible);
        let shown = shown.find(|workspace| workspace.monitor.as_deref() == Some(monitor));
        shown.map_or(&self.status.layout, |workspace| &workspace.layout)
    }

    fn right(&self, monitor: &str, painter: &Painter<'_>) -> Vec<Element> {
        let mut elements = Vec::new();
        if self.status.mode == "paused" {
            let text = self.say("Paused", "En pausa");
            let mut element = painter.element(RESUME, Role::Button, text, Some(PLAY), true);
            let name = self.say("Rheo is paused. Resume", "Rheo está en pausa. Reanudar");
            element.name = name.into();
            elements.push(element);
        }
        let count = self.status.out_of_reach.len();
        if count > 0 {
            let text = count.to_string();
            let icon = Some(SHIELD);
            let mut element = painter.element(OUT_OF_REACH, Role::Button, &text, icon, false);
            let name = self.say("Out of the reach of Rheo", "Fuera del alcance de Rheo");
            let apps = self.status.out_of_reach.join(", ");
            element.name = format!("{name}: {apps}");
            elements.push(element);
        }
        let modules = self.status.bar_modules.iter();
        elements.extend(modules.filter_map(|module| self.module(*module, monitor, painter)));
        elements
    }

    /// A part of the right side, if there is anything to say about it.
    fn module(&self, module: BarModule, monitor: &str, painter: &Painter<'_>) -> Option<Element> {
        let paused = self.status.mode == "paused";
        let part = |id, role, text: &str, icon, name: String| {
            let mut element = painter.element(id, role, text, icon, false);
            element.name = name;
            Some(element)
        };
        let switch = |id, text: &str, on: bool| {
            let state = match on {
                true => self.say("on", "encendido"),
                false => self.say("off", "apagado"),
            };
            let icon = on.then_some(CHECK);
            part(id, Role::Button, text, icon, format!("{text}: {state}"))
        };
        match module {
            BarModule::Media => {
                let media = self.computer.media.as_ref()?;
                let text = match (media.title.as_str(), media.artist.as_str()) {
                    ("", "") => return None,
                    ("", artist) => artist,
                    (title, _) => title,
                };
                let icon = if media.playing { MUSIC } else { PLAY };
                let state = match media.playing {
                    true => self.say("Playing", "Sonando"),
                    false => self.say("Paused", "En pausa"),
                };
                let mut element = part(
                    MEDIA,
                    Role::Button,
                    text,
                    Some(icon),
                    format!("{state}: {text}"),
                )?;
                element.centered = false;
                element.area.width = element.area.width.min(MEDIA_WIDTH);
                Some(element)
            }
            BarModule::Performance => {
                let load = self.computer.load?;
                let memory = self.say("memory", "memoria");
                let processor = self.say("Processor", "Procesador");
                let text = format!("CPU {} %  RAM {} %", load.processor, load.memory);
                let name = format!(
                    "{processor} {} %, {memory} {} %",
                    load.processor, load.memory
                );
                part(PERFORMANCE, Role::Text, &text, Some(CHIP), name)
            }
            BarModule::Layout if self.status.tiling && !paused => {
                let layout = self.layout(monitor);
                let change = self.say("Choose another one", "Elegir otro");
                let name = format!("Layout {layout}. {change}");
                part(LAYOUT, Role::Button, layout, None, name)
            }
            BarModule::Tiling if !paused => switch(TILING, "Tiling", self.status.tiling),
            BarModule::Shortcuts if !paused => {
                let text = self.say("Shortcuts", "Atajos");
                switch(KEYS, text, self.status.keyboard)
            }
            BarModule::Layout | BarModule::Tiling | BarModule::Shortcuts => None,
            BarModule::Network => {
                let network = self.computer.network.as_ref()?;
                let title = self.say("Network", "Red");
                let name = format!("{title}: {}", self.network_lines(network).join(". "));
                part(NETWORK, Role::Button, "", Some(network_icon(network)), name)
            }
            BarModule::Bluetooth => {
                let bluetooth = self.computer.bluetooth.as_ref()?;
                let state = match bluetooth.on {
                    true => self.say("on", "encendido"),
                    false => self.say("off", "apagado"),
                };
                let icon = Some(bluetooth_icon());
                let name = format!("Bluetooth: {state}");
                let text = if !bluetooth.on && self.only_shapes() {
                    state
                } else {
                    ""
                };
                let mut element = part(BLUETOOTH, Role::Button, text, icon, name)?;
                if !bluetooth.on {
                    // The panel says it in words.
                    element.ink = self.theme.muted;
                }
                Some(element)
            }
            BarModule::Volume => {
                let volume = self.computer.volume?;
                let percent = volume.percent;
                let state = match volume.muted {
                    true => self.say(", muted", ", silenciado"),
                    false => "",
                };
                let title = self.say("Volume", "Volumen");
                let name = format!("{title} {percent} %{state}");
                part(VOLUME, Role::Button, "", Some(volume_icon(volume)), name)
            }
            BarModule::Battery => {
                let Battery { percent, charging } = self.battery?;
                let text = format!("{percent} %");
                let state = match charging {
                    true => self.say(", plugged in", ", enchufada"),
                    false => "",
                };
                let title = self.say("Battery", "Batería");
                let icon = Some(battery_icon(percent, charging));
                part(
                    BATTERY,
                    Role::Text,
                    &text,
                    icon,
                    format!("{title} {text}{state}"),
                )
            }
            BarModule::Control => {
                let name = self.panel_name(Panel::Control).into();
                part(CONTROL, Role::Button, "", Some(SWITCHES), name)
            }
            BarModule::Clock => {
                let open = self.say(
                    "Open the notifications and the calendar",
                    "Abrir las notificaciones y el calendario",
                );
                let name = format!("{}. {open}", self.clock);
                part(CLOCK, Role::Button, &self.clock, None, name)
            }
        }
    }

    /// What a button does, on the monitor of its bar.
    pub fn action(&self, monitor: &str, id: u32) -> Option<Action> {
        let request = match id {
            MENU => return Some(Action::Show(Panel::Menu)),
            APP => return Some(Action::Show(Panel::Window)),
            LAYOUT => return Some(Action::Show(Panel::Layouts)),
            VOLUME => return Some(Action::Show(Panel::Volume)),
            NETWORK => return Some(Action::Show(Panel::Network)),
            BLUETOOTH => return Some(Action::Show(Panel::Bluetooth)),
            CONTROL => return Some(Action::Show(Panel::Control)),
            MEDIA => return Some(Action::Show(Panel::Media)),
            OUT_OF_REACH => return Some(Action::Show(Panel::OutOfReach)),
            // Only Windows can show its notifications.
            CLOCK => return Some(Action::Open("ms-actioncenter:")),
            RESUME => Request::Resume,
            TILING => Request::Tiling {
                enabled: !self.status.tiling,
            },
            KEYS => Request::Keyboard {
                enabled: !self.status.keyboard,
            },
            _ => Request::ShowWorkspace {
                number: self.workspace_number(id)?,
            },
        };
        Some(Action::Ask(Request::OnMonitor {
            monitor: monitor.into(),
            request: Box::new(request),
        }))
    }

    /// What the menu of a button is, with the other button of the mouse.
    pub fn menu(&self, monitor: &str, id: u32) -> Option<Action> {
        if let Some(number) = self.workspace_number(id) {
            return Some(Action::Show(Panel::Workspace(number)));
        }
        let action = self.action(monitor, id);
        action.filter(|action| matches!(action, Action::Show(_)))
    }

    /// What the wheel of the mouse does over a button. Up is positive.
    pub fn wheel(&self, id: u32, steps: i32) -> Option<Action> {
        let volume = self.computer.volume.filter(|_| id == VOLUME)?;
        let percent = i32::from(volume.percent).saturating_add(steps.saturating_mul(WHEEL));
        Some(Action::Order(Order::Volume(percent.clamp(0, 100) as u8)))
    }

    fn workspace_number(&self, id: u32) -> Option<u8> {
        let mut numbers = self.workspaces.iter().map(|workspace| workspace.number);
        numbers.find(|number| u32::from(*number) == id)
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
        let text_width = if text.is_empty() {
            0.0
        } else {
            (self.measure)(text).ceil()
        };
        let width = text_width + icon_width + 2.0 * PADDING;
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

/// Number of a workspace, with its symbol and its name.
fn label(workspace: &Workspace) -> String {
    let mut text = workspace.number.to_string();
    for part in [&workspace.icon, &workspace.name] {
        if !part.is_empty() {
            text.push(' ');
            text.push_str(part);
        }
    }
    text
}

fn volume_icon(volume: Volume) -> char {
    match volume.percent {
        _ if volume.muted => '\u{E74F}',
        0 => '\u{E992}',
        1..34 => '\u{E993}',
        34..67 => '\u{E994}',
        _ => '\u{E995}',
    }
}

fn network_icon(network: &Network) -> char {
    match network.link {
        Link::None => '\u{F384}',
        Link::Wired => '\u{E839}',
        Link::Wifi { bars: 0..2 } => '\u{E872}',
        Link::Wifi { bars: 2 } => '\u{E873}',
        Link::Wifi { bars: 3 } => '\u{E874}',
        Link::Wifi { .. } => '\u{E701}',
    }
}

const fn bluetooth_icon() -> char {
    '\u{E702}'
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
pub(crate) mod tests {
    use super::*;

    const LEFT: &str = r"\\.\DISPLAY1";
    pub(crate) const MAIN: &str = r"\\.\DISPLAY2";

    pub(crate) fn content() -> Content {
        let workspace = |number: u8| Workspace {
            number,
            name: if number == 2 {
                "Web".into()
            } else {
                String::new()
            },
            icon: String::new(),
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
                out_of_reach: Vec::new(),
                config_problem: None,
                bar: true,
                dock: None,
                bar_modules: vec![
                    BarModule::Media,
                    BarModule::Performance,
                    BarModule::Layout,
                    BarModule::Tiling,
                    BarModule::Shortcuts,
                    BarModule::Network,
                    BarModule::Bluetooth,
                    BarModule::Volume,
                    BarModule::Battery,
                    BarModule::Control,
                    BarModule::Clock,
                ],
                launcher: false,
                launcher_history: false,
                launcher_files: false,
                theme: rheo_ipc::ThemeName::System,
                accent: None,
                config_revision: 0,
            },
            workspaces: (1..=9).map(workspace).collect(),
            app: "Microsoft Edge".into(),
            layouts: Vec::new(),
            apps: Vec::new(),
            computer: Computer {
                volume: Some(Volume {
                    percent: 45,
                    muted: false,
                }),
                ..Computer::default()
            },
            from_control: false,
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
        let scene = scene(&content(), MAIN, 520.0);
        assert!(find(&scene, 1).is_some() && find(&scene, 2).is_some());
        assert!(find(&scene, 5).is_none());
        assert!(find(&scene, CLOCK).is_some() && find(&scene, VOLUME).is_some());
        // Less important than the workspaces.
        assert!(find(&scene, PERFORMANCE).is_none());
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
                let action = content.action(MAIN, element.id);
                assert_eq!(
                    action.is_some(),
                    element.role == Role::Button,
                    "{element:?}"
                );
            }
        }
        let ask = |id| match content.action(MAIN, id) {
            Some(Action::Ask(Request::OnMonitor { monitor, request })) => {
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
    fn only_the_chosen_modules_are_shown_in_their_order() {
        let mut content = content();
        content.status.bar_modules = vec![BarModule::Clock, BarModule::Volume, BarModule::Network];
        let scene = scene(&content, MAIN, 1920.0);
        let ids: Vec<u32> = scene.elements.iter().map(|element| element.id).collect();
        // There is nothing to say about the network.
        assert_eq!(ids[ids.len() - 3..], [9, CLOCK, VOLUME]);
    }

    #[test]
    fn windows_out_of_reach_are_announced_only_when_there_are() {
        let mut content = content();
        assert!(find(&scene(&content, MAIN, 1920.0), OUT_OF_REACH).is_none());
        content.status.out_of_reach = vec!["Taskmgr.exe".into()];
        let scene = scene(&content, MAIN, 1920.0);
        let element = find(&scene, OUT_OF_REACH).unwrap();
        assert_eq!(element.name, "Fuera del alcance de Rheo: Taskmgr.exe");
        let panel = Action::Show(Panel::OutOfReach);
        assert_eq!(content.action(MAIN, OUT_OF_REACH), Some(panel));
    }

    #[test]
    fn workspaces_show_their_symbol_and_have_a_menu() {
        let mut content = content();
        content.workspaces[1].icon = "🌐".into();
        let scene = scene(&content, MAIN, 1920.0);
        assert_eq!(find(&scene, 2).unwrap().text, "2 🌐 Web");
        let panel = Action::Show(Panel::Workspace(2));
        assert_eq!(content.menu(MAIN, 2), Some(panel));
        assert_eq!(content.menu(MAIN, TILING), None);
    }

    #[test]
    fn the_wheel_changes_the_volume_within_its_limits() {
        let content = content();
        let set = |percent| Some(Action::Order(Order::Volume(percent)));
        assert_eq!(content.wheel(VOLUME, 1), set(47));
        assert_eq!(content.wheel(VOLUME, -100), set(0));
        assert_eq!(content.wheel(VOLUME, i32::MAX), set(100));
        assert_eq!(content.wheel(CLOCK, 1), None);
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
