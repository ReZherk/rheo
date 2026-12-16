//! What each shortcut does, in words, and the guide that shows them while
//! SUPER is held.

mod guide;
mod words;

pub use guide::{Around, Guide, guide};
pub use words::{Group, chord_text, describe, key_text, used_by_windows};
