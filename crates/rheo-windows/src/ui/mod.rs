//! Surfaces that Rheo draws itself.

mod automation;
mod guide;
mod paint;
mod palette;
mod panel;
mod preferences;
mod strip;

pub use guide::{GUIDE_CLASS, Glance};
pub use palette::{FieldColors, PALETTE_CLASS, PaletteApp, PaletteShape, copy_text};
pub use panel::{PANEL_CLASS, PanelApp, SETTINGS_CLASS, WindowShape};
pub(crate) use preferences::program_name;
pub use preferences::{Power, Preferences, app_name, clock, language, power, preferences};
pub use strip::{
    DOCK_CLASS, DockShape, STRIP_CLASS, Signals, Strip, StripApp, StripShape, Wanted, WindowApp,
    run_ui,
};
