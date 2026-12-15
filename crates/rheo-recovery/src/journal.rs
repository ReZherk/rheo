use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::write_atomic;

/// Consecutive failed runs that trigger safe mode.
pub const FAILURE_LIMIT: u32 = 3;

/// How long a run must last to count as healthy.
pub const STABLE_AFTER: Duration = Duration::from_secs(60);

/// Contents of the journal file.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RunState {
    /// Runs in a row that ended before proving stable or exiting cleanly.
    pub failed_runs: u32,
    /// An engine started and has not exited cleanly since.
    pub running: bool,
}

impl RunState {
    /// Reads the journal. A missing or damaged file counts as a clean history:
    /// the journal must never be the reason Rheo cannot start.
    pub fn read(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// Whether the next run would start in safe mode.
    pub fn needs_safe_mode(self) -> bool {
        self.failed_runs >= FAILURE_LIMIT
    }

    /// Forgets past failures. Returns whether there was anything to forget.
    pub fn reset(path: &Path) -> io::Result<bool> {
        if Self::read(path) == Self::default() {
            return Ok(false);
        }
        Self::default().write(path)?;
        Ok(true)
    }

    fn write(self, path: &Path) -> io::Result<()> {
        let text = toml::to_string(&self).map_err(io::Error::other)?;
        write_atomic(path, text.as_bytes())
    }
}

/// Records one engine run.
///
/// A run is presumed failed from the moment it begins and is cleared when it
/// proves otherwise, so no code needs to execute during a crash.
#[derive(Debug)]
pub struct Journal {
    path: PathBuf,
    safe_mode: bool,
}

impl Journal {
    /// Registers the start of a run. The journal is usable even when writing
    /// it failed; the error is returned so it can be logged.
    pub fn begin(path: &Path) -> (Self, io::Result<()>) {
        let previous = RunState::read(path);
        let current = RunState {
            failed_runs: previous.failed_runs.saturating_add(1),
            running: true,
        };
        let journal = Self {
            path: path.to_path_buf(),
            safe_mode: previous.needs_safe_mode(),
        };
        (journal, current.write(path))
    }

    /// Whether this run must use default settings and start paused.
    pub fn safe_mode(&self) -> bool {
        self.safe_mode
    }

    /// The run has lasted [`STABLE_AFTER`]: past failures no longer matter.
    pub fn mark_stable(&self) -> io::Result<()> {
        RunState {
            failed_runs: 0,
            running: true,
        }
        .write(&self.path)
    }

    /// The run ended on purpose.
    pub fn finish(self) -> io::Result<()> {
        RunState::default().write(&self.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempHome;

    #[test]
    fn repeated_crashes_lead_to_safe_mode_and_a_clean_exit_leaves_it() {
        let home = TempHome::new();
        let path = home.paths().journal;
        for _ in 0..FAILURE_LIMIT {
            let (journal, written) = Journal::begin(&path);
            written.unwrap();
            assert!(!journal.safe_mode());
            drop(journal); // crash: neither stable nor finished
        }
        let (journal, _) = Journal::begin(&path);
        assert!(journal.safe_mode());
        journal.finish().unwrap();
        assert!(!Journal::begin(&path).0.safe_mode());
    }

    #[test]
    fn a_stable_run_clears_earlier_failures() {
        let home = TempHome::new();
        let path = home.paths().journal;
        drop(Journal::begin(&path));
        let (journal, _) = Journal::begin(&path);
        journal.mark_stable().unwrap();
        assert_eq!(
            RunState::read(&path),
            RunState {
                failed_runs: 0,
                running: true
            }
        );
    }

    #[test]
    fn a_damaged_journal_is_treated_as_empty() {
        let home = TempHome::new();
        let path = home.paths().journal;
        fs::write(&path, b"\xff not toml [").unwrap();
        assert_eq!(RunState::read(&path), RunState::default());
        assert!(!Journal::begin(&path).0.safe_mode());
    }

    #[test]
    fn reset_is_idempotent() {
        let home = TempHome::new();
        let path = home.paths().journal;
        assert!(!RunState::reset(&path).unwrap());
        drop(Journal::begin(&path));
        assert!(RunState::reset(&path).unwrap());
        assert!(!RunState::reset(&path).unwrap());
    }
}
