use std::io;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use rheo_core::{OriginalWindow, Placement, Rect, Relocation, WindowId, WindowIdentity};
use rheo_recovery::WindowJournal;
use rheo_windows::{capture, hide, identify, place, relocate, restore, show, still_exists};
use tracing::{info, warn};

use crate::watchdog::Watchdog;

/// Windows are asked to move and to appear, and they do it when they can. For
/// this long, what is seen of them may still be what was before.
const ON_THE_WAY: Duration = Duration::from_secs(3);

/// Carries out the engine's plans. The only place in Rheo that moves or hides
/// windows, and never before the way to undo it is on disk.
pub(crate) struct Mover {
    journal: WindowJournal,
    watchdog: Watchdog,
    /// Windows that are returning to their place, and since when.
    returning: Vec<(OriginalWindow, Instant)>,
    /// Windows that are appearing, and since when.
    appearing: Vec<(WindowId, Instant)>,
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
        let now = Instant::now();
        let returning = journal.windows().iter().map(|window| (*window, now));
        let returning = returning.collect();
        if !journal.is_empty() {
            info!("returning windows left by a run that did not end cleanly");
            for error in journal.undo(show, restore) {
                warn!(%error, "cannot return a window to its place");
            }
        }
        Self {
            journal,
            watchdog: Watchdog::new(home),
            returning,
            appearing: Vec::new(),
        }
    }

    /// Moves windows. Returns those that could not be moved, or an error if
    /// the journal cannot be written, in which case nothing was moved.
    pub(crate) fn apply(&mut self, plan: &[Placement]) -> io::Result<Vec<Refused>> {
        // Also drops recycled identifiers, which would hide a new window.
        self.journal.retain(still_exists)?;
        let new = plan
            .iter()
            .filter(|placement| !self.journal.contains(placement.id))
            .map(|placement| placement.id)
            .collect::<Vec<_>>();
        let new: Vec<_> = new.into_iter().filter_map(|id| self.original(id)).collect();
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

    /// Where a window is or, if it has not finished returning, where it goes.
    fn original(&mut self, id: WindowId) -> Option<OriginalWindow> {
        self.returning
            .retain(|(_, since)| since.elapsed() < ON_THE_WAY);
        let now = capture(id)?;
        let mut returning = self.returning.iter().map(|(window, _)| window);
        let known = returning.find(|window| window.window == now.window);
        Some(known.copied().unwrap_or(now))
    }

    /// Forgets where these windows were: the user has left them elsewhere.
    pub(crate) fn forget(&mut self, windows: &[WindowId]) {
        if windows.is_empty() {
            return;
        }
        self.returning
            .retain(|(window, _)| !windows.contains(&window.window.id));
        if let Err(error) = self.journal.retain(|window| !windows.contains(&window.id)) {
            warn!(%error, "cannot update the window journal");
        }
    }

    /// Moves a window because the user sent it elsewhere. That is its place
    /// from now on, so there is nothing to return it to.
    pub(crate) fn relocate(&mut self, order: Relocation) {
        let id = order.id;
        self.returning.retain(|(window, _)| window.window.id != id);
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
        let now = Instant::now();
        self.appearing
            .retain(|(_, since)| since.elapsed() < ON_THE_WAY);
        self.appearing.extend(shown.iter().map(|id| (*id, now)));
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

    /// Returns these windows to their original place, if they were moved. Those
    /// that now belong to another monitor, whose space is given, stay in it.
    pub(crate) fn restore(&mut self, windows: &[(WindowId, Option<Rect>)]) {
        for (id, area) in windows {
            let mut known = self.journal.windows().iter();
            let original = known.find(|window| window.window.id == *id).copied();
            let (Some(original), Some(area)) = (original, area) else {
                continue;
            };
            let Rect {
                x,
                y,
                width,
                height,
            } = original.bounds;
            let (x, y) = (x + width / 2, y + height / 2);
            let inside =
                (area.x..area.right()).contains(&x) && (area.y..area.bottom()).contains(&y);
            if inside || self.is_hidden(*id) {
                continue;
            }
            let (width, height) = (width.min(area.width), height.min(area.height));
            self.relocate(Relocation {
                id: *id,
                frame: Rect {
                    x: area.x + (area.width - width) / 2,
                    y: area.y + (area.height - height) / 2,
                    width,
                    height,
                },
                maximized: original.maximized,
            });
        }
        self.restore_where(|window| windows.iter().any(|(id, _)| *id == window));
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
            let id = window.window.id;
            let mut appearing = self.appearing.iter();
            let appearing =
                appearing.any(|(other, since)| *other == id && since.elapsed() < ON_THE_WAY);
            if let Err(error) = restore(window, appearing) {
                warn!(id = window.window.id.0, %error, "cannot return a window to its place");
            }
        }
        let now = Instant::now();
        self.returning
            .extend(chosen.iter().map(|window| (*window, now)));
        let done = |window: &WindowIdentity| chosen.iter().any(|other| other.window == *window);
        if let Err(error) = self.journal.retain(|window| !done(window)) {
            warn!(%error, "cannot update the window journal");
        }
        true
    }
}
