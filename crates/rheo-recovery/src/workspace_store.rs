use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use rheo_core::{WindowId, WorkspaceState};
use serde::{Deserialize, Serialize};

use crate::write_atomic;

/// Reads the workspaces of the previous run. `None` if there are none.
pub fn load_workspaces(path: &Path) -> io::Result<Option<WorkspaceState>> {
    let text = match fs::read_to_string(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        other => other?,
    };
    let file: File = toml::from_str(&text).map_err(io::Error::other)?;
    let windows = file.window.iter();
    Ok(Some(WorkspaceState {
        shown: file.shown,
        windows: windows
            .map(|entry| (WindowId(entry.id as isize), entry.pid, entry.workspace))
            .collect(),
    }))
}

/// Saves the workspaces for the next run.
pub fn save_workspaces(path: &Path, state: &WorkspaceState) -> io::Result<()> {
    let windows = state.windows.iter();
    let file = File {
        shown: state.shown.clone(),
        window: windows
            .map(|(id, pid, workspace)| Entry {
                id: id.0 as i64,
                pid: *pid,
                workspace: *workspace,
            })
            .collect(),
    };
    let text = toml::to_string(&file).map_err(io::Error::other)?;
    write_atomic(path, text.as_bytes())
}

#[derive(Serialize, Deserialize)]
struct File {
    /// Workspace of each monitor, by device name.
    shown: BTreeMap<String, u8>,
    #[serde(default)]
    window: Vec<Entry>,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    id: i64,
    pid: u32,
    workspace: u8,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempHome;

    #[test]
    fn what_is_saved_is_read_back() {
        let home = TempHome::new();
        let path = home.paths().workspaces;
        assert_eq!(load_workspaces(&path).unwrap(), None);
        for windows in [vec![], vec![(WindowId(-5), 7, 9)]] {
            let state = WorkspaceState {
                shown: [(r"\\.\DISPLAY1".to_owned(), 3)].into(),
                windows,
            };
            save_workspaces(&path, &state).unwrap();
            assert_eq!(load_workspaces(&path).unwrap(), Some(state));
        }
        fs::write(&path, "shown = 1").unwrap();
        assert!(load_workspaces(&path).is_err());
    }
}
