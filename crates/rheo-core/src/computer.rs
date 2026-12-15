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
    /// Light of the screen.
    pub brightness: Option<Brightness>,
    /// Volume of each application that uses the speakers.
    pub apps: Option<Vec<AppVolume>>,
}

/// Light of the screen built into the computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Brightness {
    /// No screen lets Windows change it.
    Fixed,
    /// From 0 to 100.
    Percent(u8),
}

/// What an application has chosen for itself. It adds to the general volume.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppVolume {
    /// Tells it apart from the others while it is there. 0 is Windows itself.
    pub id: u32,
    /// Its name, or empty for Windows.
    pub name: String,
    /// Its volume.
    pub volume: Volume,
}

impl Computer {
    /// This one, completed with what only `other` knows.
    #[must_use]
    pub fn or(self, other: Self) -> Self {
        Self {
            volume: self.volume.or(other.volume),
            network: self.network.or(other.network),
            bluetooth: self.bluetooth.or(other.bluetooth),
            media: self.media.or(other.media),
            load: self.load.or(other.load),
            brightness: self.brightness.or(other.brightness),
            apps: self.apps.or(other.apps),
        }
    }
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
    /// Set the volume of an application, from 0 to 100.
    AppVolume(u32, u8),
    /// Silence an application, or stop doing so.
    AppMute(u32, bool),
    /// Set the light of the screen, from 0 to 100.
    Brightness(u8),
    /// Turn Bluetooth on or off.
    Bluetooth(bool),
    /// Play, or pause.
    PlayPause,
    /// Play what comes before.
    Previous,
    /// Play what comes after.
    Next,
}
