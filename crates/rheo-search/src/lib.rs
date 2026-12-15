//! Finds entries by what the user has typed so far.
//!
//! It knows nothing about Windows: the caller provides the entries, such as
//! the installed applications and the Rheo [`commands`]. Nothing is stored or
//! logged.

mod commands;
mod matching;
mod search;
mod settings;
mod text;

pub use commands::{Command, commands};
pub use search::{Entry, search, search_surely};
pub use settings::{SETTINGS, SettingsPage};
