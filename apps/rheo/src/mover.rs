use std::io;

use rheo_core::{Placement, WindowId};
use rheo_recovery::WindowJournal;
use rheo_windows::{capture, place, restore, still_exists};
use tracing::{info, warn};

/// Carries out the engine's plans. The only place in Rheo that moves windows,
/// and never before their original position is on disk.
pub(crate) struct Mover {
    journal: WindowJournal,
}

impl Mover {
    /// Takes over the journal, returning first any window that an earlier run
    /// could not return.
    pub(crate) fn new(journal: WindowJournal) -> Self {
        let mut mover = Self { journal };
        if mover.has_moved_windows() {
            info!("returning windows moved by a run that did not end cleanly");
            mover.restore_all();
        }
        mover
    }

    pub(crate) fn has_moved_windows(&self) -> bool {
        !self.journal.windows().is_empty()
    }

    /// Moves windows. Returns those that could not be moved, or an error if
    /// the journal cannot be written, in which case nothing was moved.
    pub(crate) fn apply(&mut self, plan: &[Placement]) -> io::Result<Vec<WindowId>> {
        // Also drops recycled identifiers, which would hide a new window.
        self.journal.retain(still_exists)?;
        let new = plan
            .iter()
            .filter(|placement| !self.journal.contains(placement.id));
        let new: Vec<_> = new.filter_map(|placement| capture(placement.id)).collect();
        self.journal.record(new)?;
        let mut refused = Vec::new();
        for placement in plan {
            if !self.journal.contains(placement.id) {
                refused.push(placement.id);
            } else if let Err(error) = place(placement.id, placement.frame) {
                warn!(id = placement.id.0, %error, "cannot move a window");
                refused.push(placement.id);
            }
        }
        Ok(refused)
    }

    /// Returns these windows to their original place, if they were moved.
    pub(crate) fn restore(&mut self, windows: &[WindowId]) {
        self.restore_where(|window| windows.contains(&window));
    }

    /// Returns every window to its original place.
    pub(crate) fn restore_all(&mut self) {
        self.restore_where(|_| true);
    }

    fn restore_where(&mut self, selected: impl Fn(WindowId) -> bool) {
        for window in self
            .journal
            .windows()
            .iter()
            .filter(|window| selected(window.id))
        {
            if let Err(error) = restore(window) {
                warn!(id = window.id.0, %error, "cannot return a window to its place");
            }
        }
        if let Err(error) = self.journal.retain(|window| !selected(window.id)) {
            warn!(%error, "cannot update the window journal");
        }
    }
}
