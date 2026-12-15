//! What drops down from the buttons of the bar.

use rheo_core::{Link, Network, Order, Volume};
use rheo_ipc::Request;
use rheo_render::{Area, Attention, Element, Role, Scene, Theme};

use crate::{CHECK, Content, GAP, HEIGHT, PADDING, bluetooth_icon, network_icon, volume_icon};

/// Width of a panel, in logical units.
pub const PANEL_WIDTH: f32 = 300.0;

const MARGIN: f32 = 8.0;
const ROW: f32 = 34.0;
const LINE: f32 = 24.0;

const SEARCH: char = '\u{E721}';
const PAUSE: char = '\u{E769}';
const PLAY: char = '\u{E768}';
const PREVIOUS: char = '\u{E892}';
const NEXT: char = '\u{E893}';
const RELOAD: char = '\u{E72C}';
const HIDE: char = '\u{E70E}';
const SETTINGS: char = '\u{E713}';
const CLOSE: char = '\u{E8BB}';
const MAXIMIZE: char = '\u{E922}';
const FLOAT: char = '\u{E8A7}';
const GO: char = '\u{E72A}';
const SEND: char = '\u{E724}';

/// Parts of a panel are told apart by their row. What they do comes with them.
const FIRST: u32 = 1;

/// Something that drops down from the bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    /// Rheo itself.
    Menu,
    /// The window in use.
    Window,
    /// Every layout.
    Layouts,
    /// Sound.
    Volume,
    /// Network.
    Network,
    /// Bluetooth.
    Bluetooth,
    /// What is playing.
    Media,
    /// Windows that Rheo cannot arrange.
    OutOfReach,
    /// A workspace, by its number.
    Workspace(u8),
}

/// What the user wants after using the bar or a panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Ask the engine for something.
    Ask(Request),
    /// Ask the computer for something.
    Order(Order),
    /// Open an address of Windows, such as `ms-settings:sound`.
    Open(&'static str),
    /// Show a panel under the button.
    Show(Panel),
}

impl Action {
    /// Whether the panel remains open afterwards, to go on using it.
    pub fn keeps_panel(&self) -> bool {
        matches!(self, Self::Order(_) | Self::Show(_))
    }
}

impl Content {
    /// The contents of a panel of the bar of a monitor, or `None` if there is
    /// no longer anything to show.
    pub fn panel(&self, panel: Panel, monitor: &str, attention: Attention) -> Option<Scene> {
        let rows = self.rows(panel, monitor, attention)?;
        Some(Scene {
            background: self.theme.opaque().surface,
            elements: rows.elements,
        })
    }

    /// What a button of a panel does.
    pub fn panel_action(&self, panel: Panel, monitor: &str, id: u32) -> Option<Action> {
        let rows = self.rows(panel, monitor, Attention::default())?;
        let index = rows.elements.iter().position(|element| element.id == id)?;
        rows.actions.into_iter().nth(index)?
    }

    /// What a slider of a panel does when it is moved.
    pub fn panel_amount(&self, panel: Panel, amount: u8) -> Option<Action> {
        (panel == Panel::Volume).then_some(Action::Order(Order::Volume(amount)))
    }

    /// What a panel is, for screen readers.
    pub fn panel_name(&self, panel: Panel) -> &'static str {
        match panel {
            Panel::Menu => "Rheo",
            Panel::Window => self.say("Window", "Ventana"),
            Panel::Layouts => "Layout",
            Panel::Volume => self.say("Sound", "Sonido"),
            Panel::Network => self.say("Network", "Red"),
            Panel::Bluetooth => "Bluetooth",
            Panel::Media => self.say("Media", "Multimedia"),
            Panel::OutOfReach => self.say("Out of reach", "Fuera de alcance"),
            Panel::Workspace(_) => "Workspace",
        }
    }

    fn rows(&self, panel: Panel, monitor: &str, attention: Attention) -> Option<Rows> {
        let mut rows = Rows {
            theme: self.theme,
            attention,
            top: MARGIN,
            elements: Vec::new(),
            actions: Vec::new(),
        };
        let here = |request| {
            Action::Ask(Request::OnMonitor {
                monitor: monitor.into(),
                request: Box::new(request),
            })
        };
        match panel {
            Panel::Menu => {
                rows.title("Rheo");
                let search = self.say("Search…", "Buscar…");
                rows.button(SEARCH, search, Action::Ask(Request::Launcher));
                if self.status.mode == "paused" {
                    let resume = self.say("Resume Rheo", "Reanudar Rheo");
                    rows.button(PLAY, resume, Action::Ask(Request::Resume));
                } else {
                    let pause = self.say("Pause Rheo", "Pausar Rheo");
                    rows.button(PAUSE, pause, Action::Ask(Request::Pause));
                }
                let reload = self.say("Reload the configuration", "Recargar la configuración");
                rows.button(RELOAD, reload, Action::Ask(Request::Reload));
                let own = self.say("Rheo Settings", "Ajustes de Rheo");
                rows.button(SETTINGS, own, Action::Ask(Request::Settings));
                let hide = self.say("Hide the bar", "Ocultar la barra");
                rows.button(HIDE, hide, Action::Ask(Request::Bar { enabled: false }));
                let settings = self.say("Windows Settings", "Configuración de Windows");
                rows.button(SETTINGS, settings, Action::Open("ms-settings:"));
                let quit = self.say("Quit Rheo", "Cerrar Rheo");
                rows.button(CLOSE, quit, Action::Ask(Request::Stop));
            }
            Panel::Window => {
                if self.app.is_empty() {
                    return None;
                }
                rows.title(&self.app);
                let maximize = self.say("Maximize or restore", "Maximizar o restaurar");
                rows.button(MAXIMIZE, maximize, Action::Ask(Request::ToggleMaximized));
                if self.status.tiling {
                    let float = self.say("Float or tile", "Flotar o volver al tiling");
                    rows.button(FLOAT, float, Action::Ask(Request::ToggleFloating));
                }
                let close = self.say("Close the window", "Cerrar la ventana");
                rows.button(CLOSE, close, Action::Ask(Request::Close));
            }
            Panel::Layouts => {
                rows.title(self.say("Layout of this monitor", "Layout de este monitor"));
                let current = self.layout(monitor);
                for layout in &self.layouts {
                    let request = Request::SetLayout {
                        name: layout.clone(),
                        everywhere: false,
                    };
                    let on = layout == current;
                    rows.choice(None, layout, on, self.state(on), here(request));
                }
            }
            Panel::Volume => {
                let volume = self.computer.volume?;
                let Volume { percent, muted } = volume;
                let name = self.say("Volume", "Volumen");
                rows.title(&format!("{name}: {percent} %"));
                rows.slider(percent, name);
                let mute = self.say("Mute", "Silenciar");
                let icon = Some(volume_icon(Volume {
                    muted: true,
                    ..volume
                }));
                let order = Action::Order(Order::Mute(!muted));
                rows.choice(icon, mute, muted, self.state(muted), order);
                let mixer = self.say("Volume mixer", "Mezclador de volumen");
                rows.button(SETTINGS, mixer, Action::Open("ms-settings:apps-volume"));
                let devices = self.say("Devices and sound settings", "Dispositivos y sonido");
                rows.button(SETTINGS, devices, Action::Open("ms-settings:sound"));
            }
            Panel::Network => {
                let network = self.computer.network.as_ref()?;
                rows.title(self.say("Network", "Red"));
                for line in self.network_lines(network) {
                    rows.line(&line);
                }
                if matches!(network.link, Link::Wifi { .. }) {
                    let page = Action::Open("ms-settings:network-wifi");
                    rows.button(network_icon(network), "Wi-Fi", page);
                }
                let settings = self.say("Network settings", "Ajustes de red");
                rows.button(
                    SETTINGS,
                    settings,
                    Action::Open("ms-settings:network-status"),
                );
            }
            Panel::Bluetooth => {
                let bluetooth = self.computer.bluetooth.as_ref()?;
                let on = bluetooth.on;
                rows.title("Bluetooth");
                let order = Action::Order(Order::Bluetooth(!on));
                let text = self.say("Turned on", "Encendido");
                rows.choice(Some(bluetooth_icon()), text, on, self.state(on), order);
                for device in &bluetooth.devices {
                    rows.line(device);
                }
                if on && bluetooth.devices.is_empty() {
                    rows.line(self.say("No connected devices", "Ningún dispositivo conectado"));
                }
                let devices = self.say("Devices", "Dispositivos");
                rows.button(SETTINGS, devices, Action::Open("ms-settings:bluetooth"));
            }
            Panel::Media => {
                let media = self.computer.media.as_ref()?;
                let title = match media.title.as_str() {
                    "" => self.say("Without title", "Sin título"),
                    title => title,
                };
                rows.title(title);
                if !media.artist.is_empty() {
                    rows.line(&media.artist);
                }
                let (icon, text) = if media.playing {
                    (PAUSE, self.say("Pause", "Pausar"))
                } else {
                    (PLAY, self.say("Play", "Reproducir"))
                };
                rows.button(icon, text, Action::Order(Order::PlayPause));
                if media.previous {
                    let text = self.say("Previous", "Anterior");
                    rows.button(PREVIOUS, text, Action::Order(Order::Previous));
                }
                if media.next {
                    let text = self.say("Next", "Siguiente");
                    rows.button(NEXT, text, Action::Order(Order::Next));
                }
            }
            Panel::OutOfReach => {
                if self.status.out_of_reach.is_empty() {
                    return None;
                }
                rows.title(self.say("Out of the reach of Rheo", "Fuera del alcance de Rheo"));
                for app in &self.status.out_of_reach {
                    rows.line(app);
                }
                // One line each: texts are not split.
                for (english, spanish) in [
                    (
                        "They run as administrator, and",
                        "Usan permisos de administrador, y",
                    ),
                    (
                        "Windows protects them: Rheo cannot",
                        "Windows los protege: Rheo no puede",
                    ),
                    ("arrange them or hide them.", "ordenarlos ni ocultarlos."),
                ] {
                    rows.line(self.say(english, spanish));
                }
            }
            Panel::Workspace(number) => {
                let mut all = self.workspaces.iter();
                let workspace = all.find(|workspace| workspace.number == number)?;
                rows.title(&format!("Workspace {}", crate::label(workspace)));
                for app in &self.apps {
                    rows.line(app);
                }
                if self.apps.is_empty() {
                    rows.line(self.say("Empty", "Vacío"));
                }
                let go = self.say("Go to it", "Ir a él");
                rows.button(GO, go, here(Request::ShowWorkspace { number }));
                if !self.app.is_empty() {
                    let send = self.say("Send the window in use", "Enviar la ventana en uso");
                    let request = Request::MoveToWorkspace { number };
                    rows.button(SEND, send, Action::Ask(request));
                }
            }
        }
        Some(rows)
    }

    fn state(&self, on: bool) -> &'static str {
        match on {
            true => self.say("on", "encendido"),
            false => self.say("off", "apagado"),
        }
    }

    /// How the computer is connected, in words.
    pub(crate) fn network_lines(&self, network: &Network) -> Vec<String> {
        let mut lines = Vec::new();
        match network.link {
            Link::None => {
                lines.push(self.say("Not connected", "Sin conexión").into());
                return lines;
            }
            Link::Wired => lines.push(network.name.clone()),
            Link::Wifi { bars } => {
                let signal = self.say("signal", "señal");
                let of = self.say("of", "de");
                lines.push(format!("{}, {signal} {bars} {of} 5", network.name));
            }
        }
        if !network.internet {
            lines.push(
                self.say("No Internet access", "Sin acceso a Internet")
                    .into(),
            );
        }
        lines
    }
}

/// Parts of a panel, from top to bottom, with what each one does.
struct Rows {
    theme: Theme,
    attention: Attention,
    top: f32,
    elements: Vec<Element>,
    actions: Vec<Option<Action>>,
}

impl Rows {
    fn push(
        &mut self,
        height: f32,
        role: Role,
        text: &str,
        action: Option<Action>,
    ) -> &mut Element {
        let id = FIRST + self.elements.len() as u32;
        let hovered = self.attention.hovered == Some(id) && role.is_control();
        let fill = (hovered && role == Role::Button).then_some(self.theme.raised);
        let border = if self.attention.focused == Some(id) {
            Some(self.theme.focus)
        } else {
            // In high contrast, what is under the mouse has the usual background.
            (fill == Some(self.theme.surface)).then_some(self.theme.text)
        };
        let element = Element {
            id,
            area: Area {
                left: MARGIN,
                top: self.top,
                width: PANEL_WIDTH - 2.0 * MARGIN,
                height,
            },
            role,
            name: text.into(),
            text: text.into(),
            icon: None,
            image: None,
            centered: false,
            ink: self.theme.text,
            fill,
            border,
        };
        self.top += height + 2.0;
        self.actions.push(action);
        self.elements.push(element);
        let last = self.elements.len() - 1;
        &mut self.elements[last]
    }

    fn title(&mut self, text: &str) {
        self.push(LINE, Role::Text, text, None);
    }

    fn line(&mut self, text: &str) {
        let muted = self.theme.muted;
        self.push(LINE, Role::Text, text, None).ink = muted;
    }

    fn button(&mut self, icon: char, text: &str, action: Action) {
        self.push(ROW, Role::Button, text, Some(action)).icon = Some(icon);
    }

    /// A button for something that can be on.
    fn choice(&mut self, icon: Option<char>, text: &str, on: bool, state: &str, action: Action) {
        let theme = self.theme;
        let element = self.push(ROW, Role::Button, text, Some(action));
        element.name = format!("{text}: {state}");
        // Without a symbol, its place is kept, so that texts are aligned.
        element.icon = Some(icon.unwrap_or(if on { CHECK } else { ' ' }));
        if on {
            element.fill = Some(theme.accent);
            element.ink = theme.on_accent;
        }
    }

    fn slider(&mut self, percent: u8, name: &str) {
        let theme = self.theme;
        let element = self.push(ROW, Role::Slider(percent), "", None);
        element.name = name.into();
        element.ink = theme.accent;
        element.fill = Some(theme.muted);
    }
}

// Panels hang from the bar, so they have to agree in how they are built.
const _: () = assert!(ROW > HEIGHT && MARGIN >= PADDING && GAP < MARGIN);

#[cfg(test)]
mod tests {
    use rheo_core::{Bluetooth, Computer, Media};

    use super::*;
    use crate::tests::{MAIN, content};

    fn full() -> Content {
        let mut content = content();
        content.layouts = ["master-stack", "grid"].map(str::to_owned).into();
        content.apps = vec!["Excel".into()];
        content.status.out_of_reach = vec!["Taskmgr.exe".into()];
        content.computer = Computer {
            volume: Some(Volume {
                percent: 45,
                muted: false,
            }),
            network: Some(Network {
                name: "Casa".into(),
                link: Link::Wifi { bars: 4 },
                internet: true,
            }),
            bluetooth: Some(Bluetooth {
                on: true,
                devices: vec!["Auriculares".into()],
            }),
            media: Some(Media {
                title: "Canción".into(),
                artist: "Grupo".into(),
                playing: true,
                previous: false,
                next: true,
            }),
            load: None,
        };
        content
    }

    const ALL: [Panel; 9] = [
        Panel::Menu,
        Panel::Window,
        Panel::Layouts,
        Panel::Volume,
        Panel::Network,
        Panel::Bluetooth,
        Panel::Media,
        Panel::OutOfReach,
        Panel::Workspace(2),
    ];

    fn scene(content: &Content, panel: Panel) -> Scene {
        let scene = content.panel(panel, MAIN, Attention::default());
        scene.unwrap()
    }

    /// What the button whose name starts so does.
    fn action(content: &Content, panel: Panel, name: &str) -> Action {
        let scene = scene(content, panel);
        let mut all = scene.elements.iter();
        let element = all.find(|element| element.name.starts_with(name)).unwrap();
        content.panel_action(panel, MAIN, element.id).unwrap()
    }

    #[test]
    fn every_button_does_something_and_nothing_overlaps() {
        let content = full();
        for panel in ALL {
            let scene = scene(&content, panel);
            assert_eq!(scene.background.opacity, 100);
            for element in &scene.elements {
                let action = content.panel_action(panel, MAIN, element.id);
                assert_eq!(action.is_some(), element.role == Role::Button);
                assert!(!element.name.is_empty());
                assert!(element.area.right() <= PANEL_WIDTH);
            }
            for pair in scene.elements.windows(2) {
                assert!(pair[0].area.bottom() <= pair[1].area.top);
            }
        }
    }

    #[test]
    fn without_the_thing_there_is_no_panel() {
        let mut content = full();
        content.computer = Computer::default();
        content.app = String::new();
        content.status.out_of_reach.clear();
        for panel in ALL {
            let there = matches!(panel, Panel::Menu | Panel::Layouts | Panel::Workspace(_));
            let scene = content.panel(panel, MAIN, Attention::default());
            assert_eq!(scene.is_some(), there, "{panel:?}");
        }
    }

    #[test]
    fn buttons_say_and_change_the_current_state() {
        let mut content = full();
        let mute = |muted| Action::Order(Order::Mute(muted));
        assert_eq!(
            action(&content, Panel::Volume, "Silenciar: apagado"),
            mute(true)
        );
        content.computer.volume = Some(Volume {
            percent: 45,
            muted: true,
        });
        assert_eq!(
            action(&content, Panel::Volume, "Silenciar: encendido"),
            mute(false)
        );
        let off = Action::Order(Order::Bluetooth(false));
        assert_eq!(
            action(&content, Panel::Bluetooth, "Encendido: encendido"),
            off
        );
        let pause = Action::Order(Order::PlayPause);
        assert_eq!(action(&content, Panel::Media, "Pausar"), pause);
        assert!(pause.keeps_panel());
        let Action::Ask(Request::OnMonitor { monitor, request }) =
            action(&content, Panel::Layouts, "grid: apagado")
        else {
            panic!("not for this monitor");
        };
        assert_eq!(monitor, MAIN);
        let grid = Request::SetLayout {
            name: "grid".into(),
            everywhere: false,
        };
        assert_eq!(*request, grid);
        let send = action(&content, Panel::Workspace(2), "Enviar");
        assert_eq!(send, Action::Ask(Request::MoveToWorkspace { number: 2 }));
        assert!(!send.keeps_panel());
        assert!(
            scene(&content, Panel::Layouts).elements[1]
                .name
                .ends_with("encendido")
        );
    }

    #[test]
    fn the_slider_sets_the_volume() {
        let content = full();
        let scene = scene(&content, Panel::Volume);
        let slider = scene.elements.iter().find(|e| e.role == Role::Slider(45));
        assert!(scene.has_button(slider.unwrap().id));
        let set = Action::Order(Order::Volume(70));
        assert_eq!(content.panel_amount(Panel::Volume, 70), Some(set));
        assert_eq!(content.panel_amount(Panel::Menu, 70), None);
    }
}
