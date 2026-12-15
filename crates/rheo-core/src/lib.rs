//! Platform-independent heart of Rheo.
//!
//! Nothing in this crate knows about Windows: the operating system is reached
//! only through the [`Platform`] trait, so every rule here is unit-testable.

mod classify;
mod computer;
mod engine;
mod geometry;
mod tiling;
mod window;
mod workspace;

pub use classify::{Disposition, FloatReason, IgnoreReason, Rules};
pub use computer::{
    AppVolume, Bluetooth, Brightness, Computer, Link, Load, Media, Network, Order, Volume,
};
pub use engine::{Engine, Mode, Platform, PlatformEvent};
pub use geometry::{Monitor, MonitorId};
pub use rheo_layout::{Axis, Direction, Layout, Rect};
pub use tiling::{Placement, Tiling};
pub use window::{OriginalWindow, WindowId, WindowIdentity, WindowSnapshot};
pub use workspace::{
    FocusWish, Preset, Relocation, Veil, WORKSPACES, WorkspaceInfo, WorkspaceState,
};
