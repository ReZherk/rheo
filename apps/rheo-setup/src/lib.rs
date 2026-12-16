//! Installs, updates and removes Rheo for the current user, without privileges.
//!
//! The installer is this program followed by the files that it installs, as
//! [`package`] describes.

mod install;
pub mod package;
mod places;

pub use install::{Failure, Installed, install, is_installed, uninstall};
pub use places::Places;
