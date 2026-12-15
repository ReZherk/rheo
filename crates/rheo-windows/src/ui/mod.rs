//! Surfaces that Rheo draws itself.

mod automation;
mod paint;
mod palette;
mod panel;
mod preferences;
mod strip;

pub use palette::{FieldColors, PALETTE_CLASS, PaletteApp, PaletteShape, copy_text};
pub use panel::{PANEL_CLASS, PanelApp};
pub use preferences::{Power, Preferences, app_name, clock, language, power, preferences};
pub use strip::{STRIP_CLASS, Signals, Strip, StripApp, Wanted, run_ui};
