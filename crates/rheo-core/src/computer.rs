//! State of the computer, as a person would describe it.

/// What is known about the computer. A part is `None` if the computer does not
/// have it, if nobody asked for it or if it cannot be read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Computer {
    /// Sound.
    pub volume: Option<Volume>,
    /// Network.
    pub network: Option<Network>,
    /// Bluetooth.
    pub bluetooth: Option<Bluetooth>,
    /// What is playing.
    pub media: Option<Media>,
    /// Work of the computer.
    pub load: Option<Load>,
}

/// Volume of the speakers or headphones in use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Volume {
    /// From 0 to 100.
    pub percent: u8,
    /// Silenced, whatever the volume.
    pub muted: bool,
}

/// How the computer is connected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Network {
    /// Name of the network, or empty without one.
    pub name: String,
    /// Kind of connection.
    pub link: Link,
    /// The network leads to the Internet.
    pub internet: bool,
}

/// Kind of connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    /// Not connected.
    None,
    /// By cable, or by anything that is not Wi-Fi.
    Wired,
    /// By Wi-Fi.
    Wifi {
        /// Strength of the signal, from 0 to 5.
        bars: u8,
    },
}

/// Bluetooth of the computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bluetooth {
    /// Turned on.
    pub on: bool,
    /// Names of the connected devices.
    pub devices: Vec<String>,
}

/// What an application is playing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Media {
    /// Title, or empty.
    pub title: String,
    /// Who plays it, or empty.
    pub artist: String,
    /// Playing, and not paused.
    pub playing: bool,
    /// There is something before it.
    pub previous: bool,
    /// There is something after it.
    pub next: bool,
}

/// Work of the computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Load {
    /// Processor in use, from 0 to 100.
    pub processor: u8,
    /// Memory in use, from 0 to 100.
    pub memory: u8,
}

/// Something the user wants from the computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// Set the volume, from 0 to 100.
    Volume(u8),
    /// Silence it, or stop doing so.
    Mute(bool),
    /// Turn Bluetooth on or off.
    Bluetooth(bool),
    /// Play, or pause.
    PlayPause,
    /// Play what comes before.
    Previous,
    /// Play what comes after.
    Next,
}
