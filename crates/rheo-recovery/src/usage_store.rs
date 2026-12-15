use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::write_atomic;

/// Reads what was chosen in the launcher: how many times, and the last day.
/// Empty if there is nothing.
pub fn load_usage(path: &Path) -> io::Result<BTreeMap<String, (u32, u32)>> {
    let text = match fs::read_to_string(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        other => other?,
    };
    let file: File = toml::from_str(&text).map_err(io::Error::other)?;
    Ok(file.used)
}

/// Saves what was chosen in the launcher.
pub fn save_usage(path: &Path, usage: &BTreeMap<String, (u32, u32)>) -> io::Result<()> {
    let used = usage.clone();
    let text = toml::to_string(&File { used }).map_err(io::Error::other)?;
    write_atomic(path, text.as_bytes())
}

#[derive(Serialize, Deserialize)]
struct File {
    used: BTreeMap<String, (u32, u32)>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempHome;

    #[test]
    fn what_is_saved_is_read_back() {
        let home = TempHome::new();
        let path = home.paths().launcher;
        assert!(load_usage(&path).unwrap().is_empty());
        let usage = [(r"shell:AppsFolder\{1AC1}\a b.exe".to_owned(), (3, 20_000))].into();
        save_usage(&path, &usage).unwrap();
        assert_eq!(load_usage(&path).unwrap(), usage);
        fs::write(&path, "used = 1").unwrap();
        assert!(load_usage(&path).is_err());
    }
}
