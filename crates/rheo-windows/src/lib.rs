//! Safe wrappers over the public Win32 APIs used by Rheo.
//!
//! This is the only crate allowed to contain `unsafe` code. Nothing here makes
//! decisions: it reports facts about the system and carries bytes.

#![allow(unsafe_code)]

mod apps;
mod autostart;
mod brightness;
mod computer;
mod desktop;
mod dialog;
mod events;
mod files;
mod icons;
mod identity;
mod keyboard;
mod launch;
mod mixer;
mod pipe;
mod placement;
mod process;
mod registry;
mod shortcut;
mod signal;
mod system;
mod ui;

pub use apps::{App, installed_apps};
pub use autostart::Autostart;
pub use computer::{ComputerWatch, Parts};
pub use desktop::Desktop;
pub use dialog::Question;
pub use events::{EventSource, SourceEvent};
pub use files::{UserFile, programs_folder, start_menu_folder, user_files};
pub use icons::icon;
pub use identity::{app_of, app_target, describe_app};
pub use keyboard::{Keyboard, KeyboardEvent, KeyboardRelease};
pub use launch::{default_browser, launch};
pub use pipe::{PipeServer, Stopper, call, pipe_name};
pub use placement::{
    allow_focus_change, capture, close, focus, focus_desktop, hide, identify, place, relocate,
    restore, set_minimized, show, still_exists, toggle_maximized,
};
pub use process::Process;
pub use registry::{
    registry_root, registry_text, remove_registry_key, remove_registry_value, set_registry_number,
    set_registry_text,
};
pub use shortcut::Shortcut;
pub use signal::Signal;
pub use system::{attach_console, enable_dpi_awareness, is_elevated, os_build, running_processes};
pub use ui::{
    DOCK_CLASS, DockShape, FieldColors, GUIDE_CLASS, Glance, PALETTE_CLASS, PANEL_CLASS,
    PaletteApp, PaletteShape, PanelApp, Power, Preferences, SETTINGS_CLASS, STRIP_CLASS, Signals,
    Strip, StripApp, StripShape, Wanted, WindowApp, WindowShape, app_name, clock, copy_text,
    language, power, preferences, run_ui,
};

/// Null-terminated UTF-16 copy of `text`.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

/// Text up to the first null, replacing invalid UTF-16.
fn from_wide(buffer: &[u16]) -> String {
    let end = buffer
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}
