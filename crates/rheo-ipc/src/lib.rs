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
    /// Shut the engine down cleanly.
    Stop,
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
    Status(Status),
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
    /// Why the configuration file is not in use, if it is not.
    pub config_problem: Option<String>,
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

/// A visible window. Titles are never sent.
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
    /// Has the foreground.
    pub focused: bool,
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
