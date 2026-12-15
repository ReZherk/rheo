//! Surfaces that Rheo draws itself.

mod automation;
mod paint;
mod preferences;
mod strip;

pub use preferences::{
    Language, Power, Preferences, app_name, clock, language, power, preferences,
};
pub use strip::{STRIP_CLASS, Strip, StripApp, run_strips};
