//! Messages exchanged between the engine and its clients.
//!
//! One request and one response per connection, each a single line of JSON.
//! The transport lives in `rheo-windows`; see
//! `docs/architecture/ipc-protocol.md` for the rules.

use serde::{Deserialize, Serialize};

/// Protocol version. Bump it on any incompatible change.
pub const PROTOCOL_VERSION: u32 = 1;

/// An action requested by a client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Request {
    /// Engine summary.
    Status,
    /// Visible windows and their classification.
    Windows,
    /// Connected monitors.
    Monitors,
    /// Stop acting on the desktop.
    Pause,
    /// Resume after a pause.
    Resume,
    /// Read the configuration file again.
    Reload,
    /// Start or stop arranging windows.
    Tiling {
        /// Whether to arrange them.
        enabled: bool,
    },
    /// Available layouts and the current one.
    Layouts,
    /// Change the layout.
    SetLayout {
        /// Name, as listed by [`Request::Layouts`].
        name: String,
        /// On every monitor, instead of the one in use.
        everywhere: bool,
    },
    /// Change the layout of the monitor in use to the next one.
    NextLayout,
    /// Focus the next window in a direction.
    Focus {
        /// Where to look.
        direction: Direction,
    },
    /// Move the focused window in a direction.
    Move {
        /// Where to go.
        direction: Direction,
    },
    /// Change the size of the focused window.
    Resize {
        /// What to change.
        change: Resize,
    },
    /// Give every window of the monitor in use its default size.
    ResetSizes,
    /// Take the focused window out of the layout, or put it back.
    ToggleFloating,
    /// Maximize the focused window, or return it to its place.
    ToggleMaximized,
    /// Ask the focused window to close.
    Close,
    /// Every workspace.
    Workspaces,
    /// Go to a workspace.
    ShowWorkspace {
        /// Its number, from 1.
        number: u8,
    },
    /// Go to the next workspace with windows out of sight.
    CycleWorkspace {
        /// To the next one instead of the previous one.
        forward: bool,
    },
    /// Send the focused window to a workspace.
    MoveToWorkspace {
        /// Its number, from 1.
        number: u8,
    },
    /// Start or stop using the shortcuts.
    Keyboard {
        /// Whether to use them.
        enabled: bool,
    },
    /// Shortcuts and what they do.
    Keys,
    /// Show or hide the bar.
    Bar {
        /// Whether to show it.
        enabled: bool,
    },
    /// Give the keyboard focus to the bar.
    FocusBar,
    /// Show or hide the dock.
    Dock {
        /// Whether to show it.
        enabled: bool,
    },
    /// Do something with a window, whatever its workspace.
    Window {
        /// Window handle value.
        id: i64,
        /// What to do.
        order: WindowOrder,
    },
    /// Open the launcher, or close it.
    Launcher,
    /// Do something as if the user were on a monitor.
    OnMonitor {
        /// Its device name.
        monitor: String,
        /// What to do.
        request: Box<Request>,
    },
    /// Open the control center, or close it.
    Control,
    /// Open the window of the settings, or bring it to the front.
    Settings,
    /// Change the configuration file, and apply it.
    Configure {
        /// Dotted name of the setting, e.g. `tiling.gap`.
        key: String,
        /// As written in the file. Without it, the default returns.
        value: Option<String>,
    },
    /// Shut the engine down cleanly.
    Stop,
}

impl Request {
    /// Reads a command as the user writes it, e.g. `["focus", "left"]`.
    pub fn from_words(words: &[&str]) -> Option<Self> {
        let direction = |name: &str| match name {
            "left" => Some(Direction::Left),
            "right" => Some(Direction::Right),
            "up" => Some(Direction::Up),
            "down" => Some(Direction::Down),
            _ => None,
        };
        let switch = |name: &str| match name {
            "on" => Some(true),
            "off" => Some(false),
            _ => None,
        };
        let workspace = |name: &str| name.parse().ok().filter(|number| (1..=9).contains(number));
        Some(match *words {
            ["status"] => Self::Status,
            ["windows"] => Self::Windows,
            ["monitors"] => Self::Monitors,
            ["pause"] => Self::Pause,
            ["resume"] => Self::Resume,
            ["reload"] => Self::Reload,
            ["stop"] => Self::Stop,
            ["tiling", enabled] => Self::Tiling {
                enabled: switch(enabled)?,
            },
            ["bar", "focus"] => Self::FocusBar,
            ["bar", enabled] => Self::Bar {
                enabled: switch(enabled)?,
            },
            ["dock", enabled] => Self::Dock {
                enabled: switch(enabled)?,
            },
            ["launcher"] => Self::Launcher,
            ["control"] => Self::Control,
            ["settings"] => Self::Settings,
            ["config", "set", key, value] => Self::Configure {
                key: key.into(),
                value: Some(value.into()),
            },
            ["config", "reset", key] => Self::Configure {
                key: key.into(),
                value: None,
            },
            ["keys"] => Self::Keys,
            ["keys", enabled] => Self::Keyboard {
                enabled: switch(enabled)?,
            },
            ["layout", "list"] => Self::Layouts,
            ["layout", "next"] => Self::NextLayout,
            ["layout", "set", name] => Self::SetLayout {
                name: name.into(),
                everywhere: false,
            },
            ["layout", "set", name, "all"] => Self::SetLayout {
                name: name.into(),
                everywhere: true,
            },
            ["focus", name] => Self::Focus {
                direction: direction(name)?,
            },
            ["move", name] => Self::Move {
                direction: direction(name)?,
            },
            ["resize", "reset"] => Self::ResetSizes,
            ["resize", change] => Self::Resize {
                change: match change {
                    "wider" => Resize::Wider,
                    "narrower" => Resize::Narrower,
                    "taller" => Resize::Taller,
                    "shorter" => Resize::Shorter,
                    _ => return None,
                },
            },
            ["workspace", "list"] => Self::Workspaces,
            ["workspace", "next"] => Self::CycleWorkspace { forward: true },
            ["workspace", "previous"] => Self::CycleWorkspace { forward: false },
            ["workspace", "move", number] => Self::MoveToWorkspace {
                number: workspace(number)?,
            },
            ["workspace", number] => Self::ShowWorkspace {
                number: workspace(number)?,
            },
            ["float"] => Self::ToggleFloating,
            ["maximize"] => Self::ToggleMaximized,
            ["close"] => Self::Close,
            _ => return None,
        })
    }

    /// Whether it may change which window has the focus.
    pub fn moves_focus(&self) -> bool {
        if let Self::OnMonitor { request, .. } = self {
            return request.moves_focus();
        }
        matches!(
            self,
            Self::Focus { .. }
                | Self::ShowWorkspace { .. }
                | Self::CycleWorkspace { .. }
                | Self::MoveToWorkspace { .. }
                | Self::FocusBar
                | Self::Window { .. }
                | Self::Launcher
                | Self::Control
                | Self::Settings
        )
    }

    /// Whether it does something, rather than ask.
    pub fn is_action(&self) -> bool {
        if let Self::OnMonitor { request, .. } = self {
            return request.is_action();
        }
        !matches!(
            self,
            Self::Status
                | Self::Windows
                | Self::Monitors
                | Self::Layouts
                | Self::Keys
                | Self::Workspaces
        )
    }
}

/// What to do with a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WindowOrder {
    /// Go to its workspace and give it the focus.
    Show,
    /// Put it away.
    Minimize,
    /// Ask it to close.
    Close,
}

/// What the dock shows.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dock {
    /// Applications that are always there, as written in the configuration.
    pub apps: Vec<String>,
    /// Open windows, also those of other workspaces.
    pub windows: Vec<i64>,
}

/// Change of size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[allow(missing_docs)]
pub enum Resize {
    Wider,
    Narrower,
    Taller,
    Shorter,
}

/// Direction on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[allow(missing_docs)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

/// The engine's answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Response {
    /// The action was carried out.
    Done,
    /// The action failed; nothing changed.
    Error {
        /// Human-readable reason.
        message: String,
    },
    /// Answer to [`Request::Status`].
    Status(Box<Status>),
    /// Answer to [`Request::Windows`].
    Windows {
        /// Visible windows.
        windows: Vec<Window>,
    },
    /// Answer to [`Request::Monitors`].
    Monitors {
        /// Connected monitors.
        monitors: Vec<Monitor>,
    },
    /// Answer to [`Request::Layouts`].
    Layouts {
        /// Layout of the monitor in use.
        current: String,
        /// Every layout.
        available: Vec<String>,
    },
    /// Answer to [`Request::Workspaces`].
    Workspaces {
        /// Every workspace, in order.
        workspaces: Vec<Workspace>,
    },
    /// Answer to [`Request::Keys`].
    Keys {
        /// The shortcuts are in use.
        enabled: bool,
        /// Every shortcut, e.g. `super+q`, with its action.
        bindings: Vec<(String, String)>,
        /// Longest time taken to decide about a key, in microseconds.
        slowest_us: u64,
    },
}

/// Engine summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    /// Engine version.
    pub version: String,
    /// Engine process id.
    pub pid: u32,
    /// `compatible` or `paused`.
    pub mode: String,
    /// Windows are being arranged.
    pub tiling: bool,
    /// Layout of the monitor in use, also when tiling is off.
    pub layout: String,
    /// Number of the workspace in use.
    pub workspace: u8,
    /// Shortcuts are in use.
    pub keyboard: bool,
    /// Started with default settings after repeated failures.
    pub safe_mode: bool,
    /// Seconds since the engine started.
    pub uptime_seconds: u64,
    /// Time from process entry to ready, in milliseconds.
    pub startup_ms: u64,
    /// Windows that take part in tiling.
    pub tiled: usize,
    /// Managed windows that float.
    pub floating: usize,
    /// Visible windows Rheo leaves alone.
    pub ignored: usize,
    /// Connected monitors.
    pub monitors: usize,
    /// Executables of the windows that Windows does not let Rheo touch, because
    /// they run as administrator.
    #[serde(default)]
    pub out_of_reach: Vec<String>,
    /// Why the configuration file is not in use, if it is not.
    pub config_problem: Option<String>,
    /// The bar is in sight.
    #[serde(default)]
    pub bar: bool,
    /// Contents of the dock, if it is in sight.
    pub dock: Option<Dock>,
    /// What the bar shows on its right side, in order.
    #[serde(default)]
    pub bar_modules: Vec<BarModule>,
    /// The launcher is ready to open at once.
    #[serde(default)]
    pub launcher: bool,
    /// The launcher remembers what is chosen.
    #[serde(default)]
    pub launcher_history: bool,
    /// The launcher looks for files.
    #[serde(default)]
    pub launcher_files: bool,
    /// Colors of what Rheo draws.
    #[serde(default)]
    pub theme: ThemeName,
    /// Color of what is active, as `0xRRGGBB`, instead of the one of the theme.
    #[serde(default)]
    pub accent: Option<u32>,
    /// Grows every time the configuration is read again.
    #[serde(default)]
    pub config_revision: u64,
}

/// Colors of what Rheo draws.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeName {
    /// Dark or light, as Windows.
    #[default]
    System,
    /// Light text on a dark surface.
    Dark,
    /// Dark text on a light surface.
    Light,
    /// Light text on pure black.
    Amoled,
}

impl ThemeName {
    /// Every theme.
    pub const ALL: [Self; 4] = [Self::System, Self::Dark, Self::Light, Self::Amoled];

    /// Name in the configuration file.
    pub fn name(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Dark => "dark",
            Self::Light => "light",
            Self::Amoled => "amoled",
        }
    }
}

/// A part of the right side of the bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[allow(missing_docs)]
pub enum BarModule {
    Media,
    Performance,
    Layout,
    Tiling,
    Shortcuts,
    Network,
    Bluetooth,
    Volume,
    Battery,
    Control,
    Clock,
}

impl BarModule {
    /// Every module, in the usual order.
    pub const ALL: [Self; 11] = [
        Self::Media,
        Self::Performance,
        Self::Layout,
        Self::Tiling,
        Self::Shortcuts,
        Self::Network,
        Self::Bluetooth,
        Self::Volume,
        Self::Battery,
        Self::Control,
        Self::Clock,
    ];

    /// Name in the configuration file.
    pub fn name(self) -> &'static str {
        match self {
            Self::Media => "media",
            Self::Performance => "performance",
            Self::Layout => "layout",
            Self::Tiling => "tiling",
            Self::Shortcuts => "shortcuts",
            Self::Network => "network",
            Self::Bluetooth => "bluetooth",
            Self::Volume => "volume",
            Self::Battery => "battery",
            Self::Control => "control",
            Self::Clock => "clock",
        }
    }
}

/// Rectangle in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    /// Left edge.
    pub x: i32,
    /// Top edge.
    pub y: i32,
    /// Width.
    pub width: i32,
    /// Height.
    pub height: i32,
}

/// A window that is visible, or that Rheo is hiding. Titles are never sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Window {
    /// Window handle value.
    pub id: i64,
    /// Executable name.
    pub process: String,
    /// Window class.
    pub class: String,
    /// Visible bounds.
    pub frame: Rect,
    /// Name of the monitor holding the window.
    pub monitor: String,
    /// `tile`, `float:<reason>` or `ignore:<reason>`.
    pub disposition: String,
    /// Workspace it belongs to, if Rheo manages it.
    pub workspace: Option<u8>,
    /// Out of sight, because its workspace is.
    pub hidden: bool,
    /// Has the foreground.
    pub focused: bool,
}

/// A workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workspace {
    /// Number, from 1.
    pub number: u8,
    /// Name from the configuration, or empty.
    pub name: String,
    /// Symbol from the configuration, or empty.
    #[serde(default)]
    pub icon: String,
    /// Monitor that shows it, or that last did.
    pub monitor: Option<String>,
    /// Some monitor is showing it.
    pub visible: bool,
    /// It is the one in use.
    pub current: bool,
    /// Windows in it.
    pub windows: usize,
    /// Its layout, also when tiling is off.
    pub layout: String,
}

/// A connected display.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Monitor {
    /// Device name.
    pub name: String,
    /// Full bounds.
    pub bounds: Rect,
    /// Usable bounds.
    pub work_area: Rect,
    /// Effective DPI.
    pub dpi: u32,
    /// Primary display.
    pub primary: bool,
    /// Layout, also when tiling is off.
    pub layout: String,
    /// Workspace on it.
    pub workspace: Option<u8>,
}

#[derive(Serialize, Deserialize)]
struct Envelope<T> {
    version: u32,
    body: T,
}

/// Encodes a message as one line of JSON, newline included.
pub fn encode<T: Serialize>(body: &T) -> Result<Vec<u8>, String> {
    let mut line = serde_json::to_vec(&Envelope {
        version: PROTOCOL_VERSION,
        body,
    })
    .map_err(|e| format!("cannot encode message: {e}"))?;
    line.push(b'\n');
    Ok(line)
}

/// Decodes a message, checking the protocol version before its contents.
pub fn decode<T: for<'a> Deserialize<'a>>(line: &[u8]) -> Result<T, String> {
    let envelope: Envelope<serde_json::Value> =
        serde_json::from_slice(line).map_err(|e| format!("malformed message: {e}"))?;
    if envelope.version != PROTOCOL_VERSION {
        return Err(format!(
            "protocol version mismatch: got {}, expected {PROTOCOL_VERSION}",
            envelope.version
        ));
    }
    serde_json::from_value(envelope.body).map_err(|e| format!("unexpected message: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_format_is_stable() {
        let line = encode(&Request::Status).unwrap();
        assert_eq!(line, b"{\"version\":1,\"body\":{\"type\":\"status\"}}\n");
    }

    #[test]
    fn messages_survive_a_round_trip() {
        let response = Response::Error {
            message: "a \"quoted\"\nline ñ".into(),
        };
        let line = encode(&response).unwrap();
        assert_eq!(line.iter().filter(|&&b| b == b'\n').count(), 1);
        assert_eq!(decode::<Response>(&line).unwrap(), response);
    }

    #[test]
    fn other_versions_are_refused_even_with_unknown_contents() {
        let error = decode::<Request>(b"{\"version\":9,\"body\":{\"type\":\"new\"}}").unwrap_err();
        assert!(error.contains("version mismatch"), "{error}");
    }

    #[test]
    fn the_dock_is_turned_on_and_off() {
        let on = Some(Request::Dock { enabled: true });
        assert_eq!(Request::from_words(&["dock", "on"]), on);
        assert_eq!(Request::from_words(&["dock"]), None);
        let go = Request::Window {
            id: -7,
            order: WindowOrder::Show,
        };
        assert!(go.moves_focus() && go.is_action());
        assert_eq!(decode::<Request>(&encode(&go).unwrap()).unwrap(), go);
    }

    #[test]
    fn workspaces_go_from_one_to_nine() {
        let parse = |text: &str| Request::from_words(&text.split(' ').collect::<Vec<_>>());
        assert_eq!(
            parse("workspace 9"),
            Some(Request::ShowWorkspace { number: 9 })
        );
        assert_eq!(
            parse("workspace move 1"),
            Some(Request::MoveToWorkspace { number: 1 })
        );
        for wrong in [
            "workspace 0",
            "workspace 10",
            "workspace move",
            "workspace x",
        ] {
            assert_eq!(parse(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn what_happens_on_a_monitor_is_judged_by_what_it_is() {
        let on = |request| Request::OnMonitor {
            monitor: "one".into(),
            request: Box::new(request),
        };
        let go = on(Request::ShowWorkspace { number: 2 });
        assert!(go.moves_focus() && go.is_action());
        assert!(!on(Request::Status).is_action());
        let line = encode(&go).unwrap();
        assert_eq!(decode::<Request>(&line).unwrap(), go);
    }

    #[test]
    fn garbage_is_an_error_not_a_panic() {
        for line in [
            &b""[..],
            b"{",
            b"null",
            b"\xff\xfe",
            b"{\"version\":1,\"body\":7}",
        ] {
            assert!(decode::<Request>(line).is_err());
        }
    }
}
