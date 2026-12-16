use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use rheo_core::{OriginalWindow, Rect, WindowId, WindowIdentity};
use serde::{Deserialize, Serialize};

use crate::write_atomic;

/// An antivirus or a backup may have the file for a moment.
const ATTEMPTS: u32 = 10;
const PAUSE: Duration = Duration::from_millis(100);

/// What Rheo has done to the windows of others: where they were before it moved
/// them and which ones it is hiding. Kept on disk so that it can be undone even
/// if the engine is killed.
///
/// Rule: [`record`](Self::record) first, move afterwards;
/// [`record_hidden`](Self::record_hidden) first, hide afterwards.
#[derive(Debug)]
pub struct WindowJournal {
    path: PathBuf,
    contents: Contents,
    /// The file has something that could not be understood.
    unreadable: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Contents {
    windows: Vec<OriginalWindow>,
    hidden: Vec<WindowIdentity>,
}

impl WindowJournal {
    /// Opens the journal. Entries are left over from a run that could not
    /// clean up. Fails if the file exists but cannot be understood; then it is
    /// put aside before anything else is written.
    pub fn open(path: &Path) -> (Self, io::Result<()>) {
        let (contents, result) = match read(path) {
            Ok(contents) => (contents, Ok(())),
            Err(error) => (Contents::default(), Err(error)),
        };
        (
            Self {
                path: path.to_path_buf(),
                contents,
                unreadable: result.is_err(),
            },
            result,
        )
    }

    /// Puts aside a file that could not be understood, without losing it.
    /// Returns where it is now.
    pub fn set_aside(&mut self) -> io::Result<Option<PathBuf>> {
        if !self.unreadable {
            return Ok(None);
        }
        let kept = self.path.with_extension("unreadable.toml");
        match fs::rename(&self.path, &kept) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        self.unreadable = false;
        Ok(Some(kept))
    }

    /// Windows that were moved.
    pub fn windows(&self) -> &[OriginalWindow] {
        &self.contents.windows
    }

    /// Windows that are hidden.
    pub fn hidden(&self) -> &[WindowIdentity] {
        &self.contents.hidden
    }

    /// Whether there is nothing to undo.
    pub fn is_empty(&self) -> bool {
        self.contents == Contents::default()
    }

    /// Whether the original position of `id` is recorded.
    pub fn contains(&self, id: WindowId) -> bool {
        self.contents.windows.iter().any(|w| w.window.id == id)
    }

    /// Adds windows and returns once they are safely on disk. Known windows
    /// keep their first record: that is the original one.
    pub fn record(&mut self, new: impl IntoIterator<Item = OriginalWindow>) -> io::Result<()> {
        let mut contents = self.contents.clone();
        for window in new {
            let known = |known: &OriginalWindow| known.window.id == window.window.id;
            if !contents.windows.iter().any(known) {
                contents.windows.push(window);
            }
        }
        self.replace(contents)
    }

    /// Keeps only the moved windows for which `keep` returns true.
    pub fn retain(&mut self, mut keep: impl FnMut(&WindowIdentity) -> bool) -> io::Result<()> {
        let mut contents = self.contents.clone();
        contents.windows.retain(|window| keep(&window.window));
        self.replace(contents)
    }

    /// Adds windows that are going to be hidden and returns once they are
    /// safely on disk.
    pub fn record_hidden(
        &mut self,
        new: impl IntoIterator<Item = WindowIdentity>,
    ) -> io::Result<()> {
        let mut contents = self.contents.clone();
        for window in new {
            contents.hidden.retain(|known| known.id != window.id);
            contents.hidden.push(window);
        }
        self.replace(contents)
    }

    /// Keeps only the hidden windows for which `keep` returns true.
    pub fn retain_hidden(&mut self, keep: impl FnMut(&WindowIdentity) -> bool) -> io::Result<()> {
        let mut contents = self.contents.clone();
        contents.hidden.retain(keep);
        self.replace(contents)
    }

    /// Undoes everything: shows what is hidden and returns what was moved.
    /// Windows that could not be shown stay recorded, to try again later.
    /// `restore` is also told whether the window was one of the hidden ones.
    /// Returns what went wrong.
    pub fn undo(
        &mut self,
        mut show: impl FnMut(&WindowIdentity) -> io::Result<()>,
        mut restore: impl FnMut(&OriginalWindow, bool) -> io::Result<()>,
    ) -> Vec<io::Error> {
        let mut problems = Vec::new();
        let mut left = Contents::default();
        for window in &self.contents.hidden {
            if let Err(error) = show(window) {
                problems.push(error);
                left.hidden.push(*window);
            }
        }
        for window in &self.contents.windows {
            let hidden = self.contents.hidden.contains(&window.window);
            problems.extend(restore(window, hidden).err());
        }
        problems.extend(self.replace(left).err());
        problems
    }

    fn replace(&mut self, contents: Contents) -> io::Result<()> {
        if contents == self.contents {
            return Ok(());
        }
        self.set_aside()?;
        if contents == Contents::default() {
            match fs::remove_file(&self.path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
        } else {
            let file = File {
                window: contents.windows.iter().map(Entry::from).collect(),
                hidden: contents.hidden.iter().map(Hidden::from).collect(),
            };
            let text = toml::to_string(&file).map_err(io::Error::other)?;
            write_atomic(&self.path, text.as_bytes())?;
        }
        self.contents = contents;
        Ok(())
    }
}

fn read(path: &Path) -> io::Result<Contents> {
    let mut attempt = 1;
    let text = loop {
        match fs::read_to_string(path) {
            Ok(text) => break text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(Contents::default());
            }
            Err(error) if attempt == ATTEMPTS || error.kind() == io::ErrorKind::InvalidData => {
                return Err(error);
            }
            Err(_) => thread::sleep(PAUSE),
        }
        attempt += 1;
    };
    let file: File = toml::from_str(&text).map_err(io::Error::other)?;
    Ok(Contents {
        windows: file.window.iter().map(OriginalWindow::from).collect(),
        hidden: file.hidden.iter().map(WindowIdentity::from).collect(),
    })
}

#[derive(Serialize, Deserialize)]
struct File {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    window: Vec<Entry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    hidden: Vec<Hidden>,
}

#[derive(Serialize, Deserialize)]
struct Hidden {
    id: i64,
    pid: u32,
    process_started: u64,
}

impl From<&WindowIdentity> for Hidden {
    fn from(window: &WindowIdentity) -> Self {
        Self {
            id: window.id.0 as i64,
            pid: window.pid,
            process_started: window.process_started,
        }
    }
}

impl From<&Hidden> for WindowIdentity {
    fn from(entry: &Hidden) -> Self {
        Self {
            id: WindowId(entry.id as isize),
            pid: entry.pid,
            process_started: entry.process_started,
        }
    }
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
            id: window.window.id.0 as i64,
            pid: window.window.pid,
            process_started: window.window.process_started,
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
            window: WindowIdentity {
                id: WindowId(entry.id as isize),
                pid: entry.pid,
                process_started: entry.process_started,
            },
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

    fn identity(id: isize) -> WindowIdentity {
        WindowIdentity {
            id: WindowId(id),
            pid: 7,
            process_started: 133_000_000_000_000_000,
        }
    }

    fn window(id: isize, x: i32) -> OriginalWindow {
        OriginalWindow {
            window: identity(id),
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
    fn hidden_windows_are_recorded_apart() {
        let home = TempHome::new();
        let path = home.paths().windows;
        let (mut journal, _) = WindowJournal::open(&path);
        journal.record([window(1, 0)]).unwrap();
        journal.record_hidden([identity(1), identity(3)]).unwrap();
        journal.record_hidden([identity(3)]).unwrap();
        journal.retain(|_| false).unwrap();
        let (mut journal, opened) = WindowJournal::open(&path);
        opened.unwrap();
        assert!(journal.windows().is_empty() && !journal.is_empty());
        assert_eq!(journal.hidden(), [identity(1), identity(3)]);
        journal.retain_hidden(|_| false).unwrap();
        assert!(journal.is_empty() && !path.exists());
    }

    #[test]
    fn undoing_remembers_what_could_not_be_shown() {
        let home = TempHome::new();
        let (mut journal, _) = WindowJournal::open(&home.paths().windows);
        journal.record([window(1, 0), window(2, 0)]).unwrap();
        journal.record_hidden([identity(1), identity(2)]).unwrap();
        let mut restored = Vec::new();
        let problems = journal.undo(
            |hidden| match hidden.id.0 {
                1 => Err(io::ErrorKind::PermissionDenied.into()),
                _ => Ok(()),
            },
            |moved, hidden| {
                assert!(hidden);
                restored.push(moved.window.id.0);
                Ok(())
            },
        );
        assert_eq!((problems.len(), restored), (1, vec![1, 2]));
        assert_eq!(journal.hidden(), [identity(1)]);
        assert!(journal.undo(|_| Ok(()), |_, _| Ok(())).is_empty() && journal.is_empty());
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
        let (mut journal, opened) = WindowJournal::open(&path);
        assert!(opened.is_err() && journal.windows().is_empty());
        // It may be the only trace of something hidden.
        journal.record([window(1, 0)]).unwrap();
        let kept = path.with_extension("unreadable.toml");
        assert_eq!(fs::read_to_string(kept).unwrap(), "window = 3");
        assert!(WindowJournal::open(&path).1.is_ok());
        assert_eq!(journal.set_aside().unwrap(), None);
    }
}
