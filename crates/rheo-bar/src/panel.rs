//! What drops down from the buttons of the bar.

use rheo_core::{Brightness, Link, Network, Order, Volume};
use rheo_ipc::{Request, ThemeName};
use rheo_render::{Area, Attention, Element, Role, Scene, Theme};

use crate::{CHECK, Content, GAP, HEIGHT, PADDING, bluetooth_icon, network_icon, volume_icon};

/// Width of a panel, in logical units.
pub const PANEL_WIDTH: f32 = 300.0;

const MARGIN: f32 = 8.0;
const ROW: f32 = 34.0;
const LINE: f32 = 24.0;
const BETWEEN: f32 = 2.0;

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
const BACK: char = '\u{E72B}';
const MIXER: char = '\u{E9E9}';
const QUIET: char = '\u{E708}';
const SCREEN: char = '\u{E7F4}';
const POWER: char = '\u{E945}';
const GRID: char = '\u{E80A}';
const KEYBOARD: char = '\u{E765}';

/// Parts of a panel are told apart by their row. What they do comes with them.
const FIRST: u32 = 1;

// What may appear while the panel is open must not change the number of the
// rest, or the mouse would let go of a slider on another one.
const CONNECTIONS: u32 = 20;
const SOUND: u32 = 30;
const LIGHT: u32 = 40;
const PLAYER: u32 = 50;
const COLORS: u32 = 60;
const PAGES: u32 = 70;
const APPS: u32 = 1000;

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
    /// Everything about the computer and Rheo that changes often.
    Control,
    /// Volume of each application.
    Mixer,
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
    /// The same, and go on using the panel.
    Adjust(Request),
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
        matches!(self, Self::Adjust(_) | Self::Order(_) | Self::Show(_))
    }
}

impl Content {
    /// The contents of a panel of the bar of a monitor, or `None` if there is
    /// no longer anything to show.
    pub fn panel(&self, panel: Panel, monitor: &str, attention: Attention) -> Option<Scene> {
        let rows = self.rows(panel, monitor, attention)?;
        let scene = Scene {
            background: self.theme.opaque().surface,
            elements: rows.elements,
        };
        Some(scene.with_clear_focus(self.theme.focus))
    }

    /// What a button of a panel does.
    pub fn panel_action(&self, panel: Panel, monitor: &str, id: u32) -> Option<Action> {
        let rows = self.rows(panel, monitor, Attention::default())?;
        let index = rows.elements.iter().position(|element| element.id == id)?;
        rows.actions.into_iter().nth(index)?
    }

    /// What a slider of a panel does when it is moved.
    pub fn panel_amount(&self, panel: Panel, monitor: &str, id: u32, amount: u8) -> Option<Action> {
        let rows = self.rows(panel, monitor, Attention::default())?;
        let (_, order) = rows.sliders.into_iter().find(|(slider, _)| *slider == id)?;
        Some(Action::Order(order.with(amount)))
    }

    /// What a panel is, for screen readers.
    pub fn panel_name(&self, panel: Panel) -> &'static str {
        match panel {
            Panel::Menu => "Rheo",
            Panel::Window => self.say("Window", "Ventana"),
            Panel::Layouts => "Layout",
            Panel::Volume => self.say("Sound", "Sonido"),
            Panel::Control => self.say("Control center", "Centro de control"),
            Panel::Mixer => self.say("Volume mixer", "Volumen por aplicación"),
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
            next: FIRST,
            elements: Vec::new(),
            actions: Vec::new(),
            sliders: Vec::new(),
        };
        if self.from_control && panel != Panel::Control {
            let back = self.panel_name(Panel::Control);
            rows.button(BACK, back, Action::Show(Panel::Control));
        }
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
            Panel::Control => self.control(&mut rows),
            Panel::Mixer => {
                rows.title(self.say("Volume mixer", "Volumen por aplicación"));
                let apps = self.computer.apps.iter().flatten();
                for app in apps {
                    // Windows numbers its processes in steps of four.
                    rows.next = APPS.wrapping_add(app.id);
                    let name = match app.name.as_str() {
                        "" => self.say("Sounds of Windows", "Sonidos de Windows"),
                        name => name,
                    };
                    let percent = app.volume.percent;
                    rows.title(&format!("{name}: {percent} %"));
                    self.sound(&mut rows, name, app.volume, Slide::App(app.id));
                }
                if self.computer.apps.as_ref().is_some_and(Vec::is_empty) {
                    rows.line(self.say(
                        "Nobody is using the speakers",
                        "Nadie está usando el sonido",
                    ));
                }
                rows.next = PAGES;
                let mixer = self.say("Sound in Windows", "Sonido en Windows");
                rows.button(SETTINGS, mixer, Action::Open("ms-settings:apps-volume"));
            }
            Panel::Volume => {
                let volume = self.computer.volume?;
                let Volume { percent, muted } = volume;
                let name = self.say("Volume", "Volumen");
                rows.title(&format!("{name}: {percent} %"));
                rows.slider(percent, name, Slide::Volume);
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

    /// The control center. What the computer does not have is left out, and
    /// what it cannot do is said.
    fn control(&self, rows: &mut Rows) {
        rows.title(self.panel_name(Panel::Control));
        if let Some(text) = self.summary() {
            rows.line(&text);
        }

        rows.next = CONNECTIONS;
        let mut tiles = Vec::new();
        if let Some(network) = &self.computer.network {
            let title = self.say("Network", "Red");
            let text = match network.name.as_str() {
                "" => self.say("No network", "Sin red"),
                name => name,
            };
            let mut tile = Tile::new(network_icon(network), text, Action::Show(Panel::Network));
            tile.name = format!("{title}: {text}");
            tiles.push(tile);
        }
        if let Some(bluetooth) = &self.computer.bluetooth {
            let show = Action::Show(Panel::Bluetooth);
            let state = self.state(bluetooth.on);
            let mut tile = Tile::new(bluetooth_icon(), "Bluetooth", show);
            tile.name = format!("Bluetooth: {state}");
            tile.on = bluetooth.on;
            tiles.push(tile);
        }
        rows.tiles(tiles);
        rows.next = CONNECTIONS + 2;
        if self.status.mode == "paused" {
            let resume = self.say("Resume Rheo", "Reanudar Rheo");
            let resume = Tile::new(PLAY, resume, Action::Adjust(Request::Resume));
            rows.tiles(vec![resume]);
        } else {
            let (tiling, keyboard) = (self.status.tiling, self.status.keyboard);
            let toggle = |icon, text: &str, on: bool, request| {
                let mut tile = Tile::new(icon, text, Action::Adjust(request));
                tile.name = format!("{text}: {}", self.state(on));
                tile.on = on;
                tile
            };
            let tiles = vec![
                toggle(GRID, "Tiling", tiling, Request::Tiling { enabled: !tiling }),
                toggle(
                    KEYBOARD,
                    self.say("Shortcuts", "Atajos"),
                    keyboard,
                    Request::Keyboard { enabled: !keyboard },
                ),
            ];
            rows.tiles(tiles);
            let pause = self.say("Pause Rheo", "Pausar Rheo");
            let pause = Tile::new(PAUSE, pause, Action::Adjust(Request::Pause));
            // Only Windows can change it.
            let quiet = self.say("Do not disturb", "No molestar");
            let quiet = Tile::new(QUIET, quiet, Action::Open("ms-settings:notifications"));
            rows.tiles(vec![pause, quiet]);
        }

        rows.next = SOUND;
        if let Some(volume) = self.computer.volume {
            let name = self.say("Volume", "Volumen");
            rows.title(&format!("{name}: {} %", volume.percent));
            self.sound(rows, name, volume, Slide::Volume);
            let mixer = self.say("Volume of each application", "Volumen por aplicación");
            rows.button(MIXER, mixer, Action::Show(Panel::Mixer));
        }

        rows.next = LIGHT;
        let name = self.say("Brightness", "Brillo");
        match self.computer.brightness {
            Some(Brightness::Percent(percent)) => {
                rows.title(&format!("{name}: {percent} %"));
                rows.slider(percent, name, Slide::Brightness);
            }
            Some(Brightness::Fixed) => rows.line(self.say(
                "Brightness: only with its own buttons",
                "Brillo: solo con sus propios botones",
            )),
            None => {}
        }

        rows.next = PLAYER;
        if let Some(media) = &self.computer.media {
            let title = match media.title.as_str() {
                "" => self.say("Media", "Multimedia"),
                title => title,
            };
            rows.title(title);
            let mut tiles = Vec::new();
            let mut add = |icon, name: &str, order| {
                let mut tile = Tile::new(icon, "", Action::Order(order));
                tile.name = name.into();
                tiles.push(tile);
            };
            if media.previous {
                add(PREVIOUS, self.say("Previous", "Anterior"), Order::Previous);
            }
            let (icon, name) = match media.playing {
                true => (PAUSE, self.say("Pause", "Pausar")),
                false => (PLAY, self.say("Play", "Reproducir")),
            };
            add(icon, name, Order::PlayPause);
            if media.next {
                add(NEXT, self.say("Next", "Siguiente"), Order::Next);
            }
            rows.tiles(tiles);
        }

        rows.next = COLORS;
        let title = self.say("Theme", "Tema");
        rows.title(title);
        let themes = ThemeName::ALL.map(|theme| {
            let text = match theme {
                ThemeName::System => self.say("System", "Sistema"),
                ThemeName::Dark => self.say("Dark", "Oscuro"),
                ThemeName::Light => self.say("Light", "Claro"),
                ThemeName::Amoled => "AMOLED",
            };
            let request = Request::Configure {
                key: "appearance.theme".into(),
                value: Some(theme.name().into()),
            };
            let on = theme == self.status.theme;
            Tile {
                icon: None,
                name: format!("{title} {text}: {}", self.state(on)),
                text: text.into(),
                on,
                action: Action::Adjust(request),
            }
        });
        rows.tiles(themes.into());

        rows.next = PAGES;
        let screens = self.say("Displays", "Pantallas");
        let power = self.say("Power", "Energía");
        rows.tiles(vec![
            Tile::new(SCREEN, screens, Action::Open("ms-settings:display")),
            Tile::new(POWER, power, Action::Open("ms-settings:powersleep")),
        ]);
        let own = self.say("Rheo Settings", "Ajustes de Rheo");
        rows.button(SETTINGS, own, Action::Ask(Request::Settings));
    }

    /// Battery and work of the computer, in a line.
    fn summary(&self) -> Option<String> {
        let mut parts = Vec::new();
        if let Some(battery) = self.battery {
            let name = self.say("Battery", "Batería");
            parts.push(format!("{name} {} %", battery.percent));
        }
        if let Some(load) = self.computer.load {
            parts.push(format!("CPU {} %", load.processor));
            parts.push(format!("RAM {} %", load.memory));
        }
        (!parts.is_empty()).then(|| parts.join("  ·  "))
    }

    /// A volume, with a button that silences it.
    fn sound(&self, rows: &mut Rows, name: &str, volume: Volume, slide: Slide) {
        let Volume { percent, muted } = volume;
        let order = match slide {
            Slide::App(id) => Order::AppMute(id, !muted),
            _ => Order::Mute(!muted),
        };
        let mute = self.say("Mute", "Silenciar");
        let mut tile = Tile::new(volume_icon(volume), "", Action::Order(order));
        tile.name = format!("{mute} {name}: {}", self.state(muted));
        tile.on = muted;
        let whole = PANEL_WIDTH - 2.0 * MARGIN;
        let top = rows.top;
        rows.tile(tile, MARGIN, ROW);
        rows.top = top;
        rows.slider(percent, name, slide);
        if let Some(slider) = rows.elements.last_mut() {
            slider.area.left = MARGIN + ROW + BETWEEN;
            slider.area.width = whole - ROW - BETWEEN;
        }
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

/// What a slider changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Slide {
    Volume,
    Brightness,
    App(u32),
}

impl Slide {
    fn with(self, amount: u8) -> Order {
        match self {
            Self::Volume => Order::Volume(amount),
            Self::Brightness => Order::Brightness(amount),
            Self::App(id) => Order::AppVolume(id, amount),
        }
    }
}

/// A button that shares its row with others.
struct Tile {
    icon: Option<char>,
    text: String,
    /// For screen readers.
    name: String,
    on: bool,
    action: Action,
}

impl Tile {
    fn new(icon: char, text: &str, action: Action) -> Self {
        Self {
            icon: Some(icon),
            text: text.into(),
            name: text.into(),
            on: false,
            action,
        }
    }
}

/// Parts of a panel, from top to bottom, with what each one does.
struct Rows {
    theme: Theme,
    attention: Attention,
    top: f32,
    /// Number of the next part.
    next: u32,
    elements: Vec<Element>,
    actions: Vec<Option<Action>>,
    sliders: Vec<(u32, Slide)>,
}

impl Rows {
    fn push(
        &mut self,
        height: f32,
        role: Role,
        text: &str,
        action: Option<Action>,
    ) -> &mut Element {
        let id = self.next;
        self.next = id.wrapping_add(1);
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
        self.top += height + BETWEEN;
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

    /// A button with its place in the row. The row does not end.
    fn tile(&mut self, tile: Tile, left: f32, width: f32) {
        let theme = self.theme;
        let element = self.push(ROW, Role::Button, &tile.text, Some(tile.action));
        element.area.left = left;
        element.area.width = width;
        element.name = tile.name;
        element.icon = tile.icon;
        element.centered = tile.icon.is_none() || tile.text.is_empty();
        if tile.on {
            element.fill = Some(theme.accent);
            element.ink = theme.on_accent;
        } else if element.fill.is_none() {
            // Side by side, it has to be clear where each one ends.
            element.border = element.border.or(Some(theme.raised));
        }
    }

    /// Several buttons of the same width in a row.
    fn tiles(&mut self, tiles: Vec<Tile>) {
        let count = tiles.len() as f32;
        let whole = PANEL_WIDTH - 2.0 * MARGIN;
        let width = (whole - BETWEEN * (count - 1.0)) / count;
        let top = self.top;
        for (index, tile) in tiles.into_iter().enumerate() {
            self.top = top;
            self.tile(tile, MARGIN + index as f32 * (width + BETWEEN), width);
        }
    }

    fn slider(&mut self, percent: u8, name: &str, slide: Slide) {
        let theme = self.theme;
        self.sliders.push((self.next, slide));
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
    use rheo_core::{AppVolume, Bluetooth, Computer, Load, Media};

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
            load: Some(Load {
                processor: 12,
                memory: 50,
            }),
            brightness: Some(Brightness::Percent(60)),
            apps: Some(
                [(0, ""), (4, "Edge"), (8, "Spotify")]
                    .map(|(id, name)| AppVolume {
                        id,
                        name: name.into(),
                        volume: Volume {
                            percent: 80,
                            muted: false,
                        },
                    })
                    .into(),
            ),
        };
        content
    }

    const ALL: [Panel; 11] = [
        Panel::Menu,
        Panel::Control,
        Panel::Mixer,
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
            for (index, one) in scene.elements.iter().enumerate() {
                for other in &scene.elements[index + 1..] {
                    assert_ne!(one.id, other.id, "{panel:?}");
                    let (one, other) = (one.area, other.area);
                    assert!(
                        one.bottom() <= other.top
                            || (one.top == other.top && one.right() <= other.left),
                        "{panel:?}: {one:?} {other:?}"
                    );
                }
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
            let there = matches!(
                panel,
                Panel::Menu | Panel::Control | Panel::Mixer | Panel::Layouts | Panel::Workspace(_)
            );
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
        let id = slider.unwrap().id;
        assert!(scene.has_button(id));
        let set = Action::Order(Order::Volume(70));
        let amount = |panel| content.panel_amount(panel, MAIN, id, 70);
        assert_eq!(amount(Panel::Volume), Some(set));
        assert_eq!(amount(Panel::Menu), None);
    }

    #[test]
    fn each_slider_changes_its_own_thing() {
        let content = full();
        let orders = |panel| {
            let sliders = scene(&content, panel).elements.into_iter();
            let sliders = sliders.filter(|e| matches!(e.role, Role::Slider(_)));
            let order = |e: Element| content.panel_amount(panel, MAIN, e.id, 7);
            let orders: Vec<_> = sliders.filter_map(order).collect();
            orders
        };
        let expected = [Order::Volume(7), Order::Brightness(7)].map(Action::Order);
        assert_eq!(orders(Panel::Control), expected);
        let expected = [0, 4, 8].map(|id| Action::Order(Order::AppVolume(id, 7)));
        assert_eq!(orders(Panel::Mixer), expected);
        let mute = action(&content, Panel::Mixer, "Silenciar Edge: apagado");
        assert_eq!(mute, Action::Order(Order::AppMute(4, true)));
    }

    #[test]
    fn what_appears_while_the_panel_is_open_does_not_rename_the_rest() {
        let mut content = full();
        let brightness = |content: &Content| {
            let mut all = scene(content, Panel::Control).elements.into_iter();
            all.find(|e| e.role == Role::Slider(60)).unwrap().id
        };
        let before = brightness(&content);
        content.computer.media = None;
        content.computer.bluetooth = None;
        content.computer.load = None;
        content.battery = None;
        content.status.mode = "paused".into();
        assert_eq!(brightness(&content), before);
    }

    #[test]
    fn the_control_center_says_what_it_cannot_do() {
        let mut content = full();
        content.computer.brightness = Some(Brightness::Fixed);
        let texts = |content: &Content| {
            let all = scene(content, Panel::Control).elements.into_iter();
            all.map(|e| e.name).collect::<Vec<_>>()
        };
        assert!(
            texts(&content)
                .iter()
                .any(|text| text.starts_with("Brillo: solo"))
        );
        content.computer.brightness = None;
        assert!(
            !texts(&content)
                .iter()
                .any(|text| text.starts_with("Brillo"))
        );
    }

    #[test]
    fn the_control_center_remains_open_and_is_a_way_back() {
        let mut content = full();
        let tiling = action(&content, Panel::Control, "Tiling: encendido");
        assert_eq!(tiling, Action::Adjust(Request::Tiling { enabled: false }));
        assert!(tiling.keeps_panel());
        let dark = action(&content, Panel::Control, "Tema Oscuro: apagado");
        assert!(dark.keeps_panel());
        let mixer = action(&content, Panel::Control, "Volumen por");
        assert_eq!(mixer, Action::Show(Panel::Mixer));
        let names = |content: &Content| scene(content, Panel::Mixer).elements[0].name.clone();
        assert_ne!(names(&content), "Centro de control");
        content.from_control = true;
        let back = action(&content, Panel::Mixer, "Centro de control");
        assert_eq!(back, Action::Show(Panel::Control));
    }
}
