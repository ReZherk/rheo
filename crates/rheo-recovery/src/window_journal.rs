use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use rheo_core::{OriginalWindow, Rect, WindowId};
use serde::{Deserialize, Serialize};

use crate::write_atomic;

/// Where windows were before Rheo moved them, kept on disk so that they can be
/// returned even if the engine is killed.
///
/// Rule: [`record`](Self::record) first, move afterwards.
#[derive(Debug)]
pub struct WindowJournal {
    path: PathBuf,
    windows: Vec<OriginalWindow>,
}

impl WindowJournal {
    /// Opens the journal. Entries are left over from a run that could not
    /// clean up. Fails if the file exists but cannot be understood.
    pub fn open(path: &Path) -> (Self, io::Result<()>) {
        let (windows, result) = match read(path) {
            Ok(windows) => (windows, Ok(())),
            Err(error) => (Vec::new(), Err(error)),
        };
        (
            Self {
                path: path.to_path_buf(),
                windows,
            },
            result,
        )
    }

    /// Recorded windows.
    pub fn windows(&self) -> &[OriginalWindow] {
        &self.windows
    }

    /// Whether `id` is already recorded.
    pub fn contains(&self, id: WindowId) -> bool {
        self.windows.iter().any(|window| window.id == id)
    }

    /// Adds windows and returns once they are safely on disk. Known windows
    /// keep their first record: that is the original one.
    pub fn record(&mut self, new: impl IntoIterator<Item = OriginalWindow>) -> io::Result<()> {
        let mut windows = self.windows.clone();
        for window in new {
            if !windows.iter().any(|known| known.id == window.id) {
                windows.push(window);
            }
        }
        self.replace(windows)
    }

    /// Keeps only the windows for which `keep` returns true.
    pub fn retain(&mut self, keep: impl FnMut(&OriginalWindow) -> bool) -> io::Result<()> {
        let mut windows = self.windows.clone();
        windows.retain(keep);
        self.replace(windows)
    }

    fn replace(&mut self, windows: Vec<OriginalWindow>) -> io::Result<()> {
        if windows == self.windows {
            return Ok(());
        }
        if windows.is_empty() {
            match fs::remove_file(&self.path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
        } else {
            let file = File {
                window: windows.iter().map(Entry::from).collect(),
            };
            let text = toml::to_string(&file).map_err(io::Error::other)?;
            write_atomic(&self.path, text.as_bytes())?;
        }
        self.windows = windows;
        Ok(())
    }
}

fn read(path: &Path) -> io::Result<Vec<OriginalWindow>> {
    let text = match fs::read_to_string(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        other => other?,
    };
    let file: File = toml::from_str(&text).map_err(io::Error::other)?;
    Ok(file.window.iter().map(OriginalWindow::from).collect())
}

#[derive(Serialize, Deserialize)]
struct File {
    window: Vec<Entry>,
}

/// On-disk form, independent from the engine's types.
#[derive(Serialize, Deserialize)]
struct Entry {
    id: i64,
    pid: u32,
    process_started: u64,
    maximized: bool,
    bounds: [i32; 4],
    normal: [i32; 4],
}

impl From<&OriginalWindow> for Entry {
    fn from(window: &OriginalWindow) -> Self {
        let array = |rect: Rect| [rect.x, rect.y, rect.width, rect.height];
        Self {
            id: window.id.0 as i64,
            pid: window.pid,
            process_started: window.process_started,
            maximized: window.maximized,
            bounds: array(window.bounds),
            normal: array(window.normal),
        }
    }
}

impl From<&Entry> for OriginalWindow {
    fn from(entry: &Entry) -> Self {
        let rect = |[x, y, width, height]: [i32; 4]| Rect {
            x,
            y,
            width,
            height,
        };
        Self {
            id: WindowId(entry.id as isize),
            pid: entry.pid,
            process_started: entry.process_started,
            maximized: entry.maximized,
            bounds: rect(entry.bounds),
            normal: rect(entry.normal),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempHome;

    fn window(id: isize, x: i32) -> OriginalWindow {
        OriginalWindow {
            id: WindowId(id),
            pid: 7,
            process_started: 133_000_000_000_000_000,
            bounds: Rect {
                x,
                y: -5,
                width: 300,
                height: 200,
            },
            normal: Rect {
                x: 1,
                y: 2,
                width: 3,
                height: 4,
            },
            maximized: id == 2,
        }
    }

    #[test]
    fn records_survive_a_crash_exactly() {
        let home = TempHome::new();
        let path = home.paths().windows;
        let (mut journal, opened) = WindowJournal::open(&path);
        opened.unwrap();
        journal.record([window(1, -1900), window(2, 0)]).unwrap();
        drop(journal);
        let (journal, _) = WindowJournal::open(&path);
        assert_eq!(journal.windows(), [window(1, -1900), window(2, 0)]);
    }

    #[test]
    fn the_first_record_of_a_window_is_never_replaced() {
        let home = TempHome::new();
        let (mut journal, _) = WindowJournal::open(&home.paths().windows);
        journal.record([window(1, 10)]).unwrap();
        journal.record([window(1, 99)]).unwrap();
        assert_eq!(journal.windows(), [window(1, 10)]);
        assert!(journal.contains(WindowId(1)));
    }

    #[test]
    fn an_empty_journal_leaves_no_file() {
        let home = TempHome::new();
        let path = home.paths().windows;
        let (mut journal, _) = WindowJournal::open(&path);
        journal.record([window(1, 0)]).unwrap();
        assert!(path.exists());
        journal.retain(|_| false).unwrap();
        journal.retain(|_| false).unwrap();
        assert!(!path.exists());
    }

    #[test]
    fn what_could_not_be_written_is_not_considered_recorded() {
        let home = TempHome::new();
        let path = home.paths().windows;
        let (mut journal, _) = WindowJournal::open(&path);
        fs::create_dir(&path).unwrap(); // makes every write fail
        assert!(journal.record([window(1, 0)]).is_err());
        assert!(journal.windows().is_empty());
    }

    #[test]
    fn a_damaged_file_is_reported() {
        let home = TempHome::new();
        let path = home.paths().windows;
        fs::write(&path, "window = 3").unwrap();
        let (journal, opened) = WindowJournal::open(&path);
        assert!(opened.is_err() && journal.windows().is_empty());
    }
}
