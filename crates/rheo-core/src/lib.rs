//! Platform-independent heart of Rheo.
//!
//! Nothing in this crate knows about Windows: the operating system is reached
//! only through the [`Platform`] trait, so every rule here is unit-testable.

mod classify;
mod engine;
mod geometry;
mod window;

pub use classify::{Disposition, FloatReason, IgnoreReason, Rules};
pub use engine::{Engine, Mode, Platform, PlatformEvent};
pub use geometry::{Monitor, MonitorId, Rect};
pub use window::{WindowId, WindowSnapshot};
