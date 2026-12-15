use std::io;
use std::path::PathBuf;

use rheo_core::{Placement, Relocation, WindowId, WindowIdentity};
use rheo_recovery::WindowJournal;
use rheo_windows::{capture, hide, identify, place, relocate, restore, show, still_exists};
use tracing::{info, warn};

use crate::watchdog::Watchdog;

/// Carries out the engine's plans. The only place in Rheo that moves or hides
/// windows, and never before the way to undo it is on disk.
pub(crate) struct Mover {
    journal: WindowJournal,
    watchdog: Watchdog,
}

/// A window that did not do what it was told.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Refused {
    pub(crate) id: WindowId,
    /// Windows does not allow it, and will not: the window has more privileges.
    pub(crate) for_good: bool,
}

impl Refused {
    fn once(id: WindowId) -> Self {
        Self {
            id,
            for_good: false,
        }
    }

    fn because(id: WindowId, error: &io::Error) -> Self {
        Self {
            id,
            for_good: error.kind() == io::ErrorKind::PermissionDenied,
        }
    }
}

impl Mover {
    /// Takes over the journal, undoing first what an earlier run could not.
    pub(crate) fn new(mut journal: WindowJournal, home: Option<PathBuf>) -> Self {
        if !journal.is_empty() {
            info!("returning windows left by a run that did not end cleanly");
            for error in journal.undo(show, restore) {
                warn!(%error, "cannot return a window to its place");
            }
        }
        Self {
            journal,
            watchdog: Watchdog::new(home),
        }
    }

    /// Moves windows. Returns those that could not be moved, or an error if
    /// the journal cannot be written, in which case nothing was moved.
    pub(crate) fn apply(&mut self, plan: &[Placement]) -> io::Result<Vec<Refused>> {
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
                refused.push(Refused::once(placement.id));
            } else if let Err(error) = place(placement.id, placement.frame) {
                warn!(id = placement.id.0, %error, "cannot move a window");
                refused.push(Refused::because(placement.id, &error));
            }
        }
        Ok(refused)
    }

    /// Moves a window because the user sent it elsewhere. That is its place
    /// from now on, so there is nothing to return it to.
    pub(crate) fn relocate(&mut self, order: Relocation) {
        let id = order.id;
        if let Err(error) = self
            .journal
            .retain(|window| window.id != id)
            .and_then(|()| relocate(id, order.frame, order.maximized))
        {
            warn!(id = id.0, %error, "cannot move a window to another monitor");
        }
    }

    /// Makes it safe to hide these windows: there is a watchdog and the way to
    /// show them again is on disk. If it fails, they must not be hidden.
    pub(crate) fn prepare_to_hide(&mut self, windows: &[WindowId]) -> io::Result<()> {
        if windows.is_empty() {
            return Ok(());
        }
        self.watchdog.ensure()?;
        self.journal.retain_hidden(still_exists)?;
        let windows = windows.iter().filter_map(|id| identify(*id));
        self.journal.record_hidden(windows)
    }

    /// Hides windows after [`prepare_to_hide`](Self::prepare_to_hide). Returns
    /// those that could not be hidden.
    pub(crate) fn hide(&mut self, windows: &[WindowId]) -> Vec<Refused> {
        let mut refused = Vec::new();
        for id in windows {
            if !self.is_hidden(*id) {
                refused.push(Refused::once(*id));
            } else if let Err(error) = hide(*id) {
                warn!(id = id.0, %error, "cannot hide a window");
                refused.push(Refused::because(*id, &error));
            }
        }
        let ids: Vec<WindowId> = refused.iter().map(|refused| refused.id).collect();
        self.forget_hidden(&ids);
        refused
    }

    /// Shows windows that were hidden.
    pub(crate) fn show(&mut self, windows: &[WindowId]) {
        let chosen = |window: &&WindowIdentity| windows.contains(&window.id);
        let mut shown = Vec::new();
        for window in self.journal.hidden().iter().filter(chosen) {
            match show(window) {
                Ok(()) => shown.push(window.id),
                // It stays recorded, so that it is tried again later.
                Err(error) => warn!(id = window.id.0, %error, "cannot show a window"),
            }
        }
        self.forget_hidden(&shown);
    }

    fn forget_hidden(&mut self, windows: &[WindowId]) {
        if windows.is_empty() {
            return;
        }
        let outcome = self
            .journal
            .retain_hidden(|window| !windows.contains(&window.id));
        if let Err(error) = outcome {
            warn!(%error, "cannot update the window journal");
        }
    }

    fn is_hidden(&self, id: WindowId) -> bool {
        self.journal.hidden().iter().any(|window| window.id == id)
    }

    /// Returns these windows to their original place, if they were moved.
    pub(crate) fn restore(&mut self, windows: &[WindowId]) -> bool {
        self.restore_where(|window| windows.contains(&window))
    }

    /// Returns every window to its original place. Returns whether there were.
    pub(crate) fn restore_all(&mut self) -> bool {
        self.restore_where(|_| true)
    }

    /// Hidden windows wait until they are shown, because moving some of them
    /// would show them.
    fn restore_where(&mut self, selected: impl Fn(WindowId) -> bool) -> bool {
        let windows = self.journal.windows().iter();
        let chosen: Vec<_> = windows
            .filter(|window| selected(window.window.id) && !self.is_hidden(window.window.id))
            .copied()
            .collect();
        if chosen.is_empty() {
            return false;
        }
        for window in &chosen {
            if let Err(error) = restore(window) {
                warn!(id = window.window.id.0, %error, "cannot return a window to its place");
            }
        }
        let done = |window: &WindowIdentity| chosen.iter().any(|other| other.window == *window);
        if let Err(error) = self.journal.retain(|window| !done(window)) {
            warn!(%error, "cannot update the window journal");
        }
        true
    }
}
