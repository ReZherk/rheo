use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use rheo_config::{Config, EXAMPLE, Paths, edit};

use crate::write_atomic;

/// Where the active configuration came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The user's file.
    File,
    /// Built-in values; there is no user file.
    Defaults,
    /// The last file that worked, because the current one is broken.
    LastGood,
    /// Built-in values, because the file is broken and there is no usable copy.
    DefaultsAfterError,
}

/// A usable configuration plus how it was obtained.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedConfig {
    /// Configuration to apply.
    pub config: Config,
    /// Its origin.
    pub source: Source,
    /// What is wrong with the user's file, if anything.
    pub problem: Option<String>,
}

/// Loads a configuration. Never fails: a broken file falls back to the last
/// good copy and then to the defaults.
pub fn load_config(paths: &Paths) -> LoadedConfig {
    let problem = match reload_config(paths) {
        Ok(loaded) => return loaded,
        Err(problem) => Some(problem),
    };
    match read(&paths.last_good) {
        Ok(Some((config, _))) => LoadedConfig {
            config,
            source: Source::LastGood,
            problem,
        },
        _ => LoadedConfig {
            config: Config::default(),
            source: Source::DefaultsAfterError,
            problem,
        },
    }
}

/// Loads the user's file or reports why it cannot be used, without falling
/// back. Refreshes the last good copy on success.
pub fn reload_config(paths: &Paths) -> Result<LoadedConfig, String> {
    let Some((config, text)) = read(&paths.config)? else {
        let config = Config::default();
        return Ok(LoadedConfig {
            config,
            source: Source::Defaults,
            problem: None,
        });
    };
    // Losing the backup only weakens a future fallback, so it is not an error.
    if fs::read_to_string(&paths.last_good).ok().as_ref() != Some(&text) {
        let _ = write_atomic(&paths.last_good, text.as_bytes());
    }
    Ok(LoadedConfig {
        config,
        source: Source::File,
        problem: None,
    })
}

/// Changes one setting of the user's file, as [`edit`] does. If there is none,
/// it creates it from the example. A broken file is left as it is.
pub fn change_config(paths: &Paths, key: &str, value: Option<&str>) -> Result<(), String> {
    let current = read(&paths.config)?;
    let text = current.as_ref().map_or(EXAMPLE, |(_, text)| text);
    let changed = edit(text, key, value)?;
    if current.is_some() && changed == text {
        return Ok(());
    }
    // If it is a link, what changes is the file it leads to.
    let target = fs::canonicalize(&paths.config).unwrap_or_else(|_| paths.config.clone());
    write_atomic(&target, changed.as_bytes())
        .map_err(|error| format!("{}: {error}", paths.config.display()))
}

/// Replaces a broken user file with the last good copy, or removes it so the
/// defaults apply. The broken file is kept next to it; its new path is returned.
/// Does nothing, and returns `None`, when the file is valid or absent.
pub fn repair_config(paths: &Paths) -> io::Result<Option<PathBuf>> {
    match fs::read(&paths.config) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        // An unreadable file (locked, denied) is not a broken one: do not move it.
        Err(error) => return Err(error),
        Ok(_) if read(&paths.config).is_ok() => return Ok(None),
        Ok(_) => {}
    }
    let kept = (1..u32::MAX)
        .map(|n| {
            paths
                .config
                .with_file_name(format!("config.invalid-{n}.toml"))
        })
        .find(|candidate| !candidate.exists())
        .ok_or_else(|| io::Error::other("no free name for the broken configuration"))?;
    fs::rename(&paths.config, &kept)?;
    if let Ok(Some((_, text))) = read(&paths.last_good) {
        write_atomic(&paths.config, text.as_bytes())?;
    }
    Ok(Some(kept))
}

fn read(path: &Path) -> Result<Option<(Config, String)>, String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("{}: {error}", path.display())),
    };
    let config = Config::parse(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Some((config, text)))
}

#[cfg(test)]
mod tests {
    use rheo_config::LogLevel;

    use super::*;
    use crate::testing::TempHome;

    const GOOD: &str = "[log]\nlevel = \"debug\"\n";
    const BAD: &str = "[log]\nlevel = ";

    #[test]
    fn no_file_means_defaults_and_writes_nothing() {
        let home = TempHome::new();
        let loaded = load_config(&home.paths());
        assert_eq!((loaded.source, loaded.problem), (Source::Defaults, None));
        assert_eq!(fs::read_dir(&home.0).unwrap().count(), 0);
    }

    #[test]
    fn a_broken_file_falls_back_to_the_last_good_copy() {
        let home = TempHome::new();
        let paths = home.paths();
        fs::write(&paths.config, GOOD).unwrap();
        assert_eq!(load_config(&paths).source, Source::File);
        fs::write(&paths.config, BAD).unwrap();
        let loaded = load_config(&paths);
        assert_eq!(loaded.source, Source::LastGood);
        assert_eq!(loaded.config.log.level, LogLevel::Debug);
        assert!(loaded.problem.unwrap().contains("config.toml"));
        assert!(reload_config(&paths).is_err());
    }

    #[test]
    fn without_a_good_copy_a_broken_file_falls_back_to_defaults() {
        let home = TempHome::new();
        let paths = home.paths();
        fs::write(&paths.config, b"\xff\xff").unwrap();
        let loaded = load_config(&paths);
        assert_eq!(loaded.source, Source::DefaultsAfterError);
        assert_eq!(loaded.config, Config::default());
    }

    #[test]
    fn repair_restores_the_good_copy_and_keeps_the_broken_file() {
        let home = TempHome::new();
        let paths = home.paths();
        fs::write(&paths.config, GOOD).unwrap();
        load_config(&paths);
        fs::write(&paths.config, BAD).unwrap();
        let kept = repair_config(&paths).unwrap().unwrap();
        assert_eq!(fs::read_to_string(kept).unwrap(), BAD);
        assert_eq!(fs::read_to_string(&paths.config).unwrap(), GOOD);
        assert_eq!(repair_config(&paths).unwrap(), None);
    }

    #[test]
    fn a_setting_changes_the_file_of_the_user() {
        let home = TempHome::new();
        let paths = home.paths();
        change_config(&paths, "tiling.gap", Some("20")).unwrap();
        assert_eq!(load_config(&paths).config.tiling.gap, 20);
        // Created from the example, so it explains itself.
        let text = fs::read_to_string(&paths.config).unwrap();
        assert!(text.contains("# Separation between windows"));
        assert!(change_config(&paths, "tiling.gap", Some("-1")).is_err());
        assert_eq!(fs::read_to_string(&paths.config).unwrap(), text);
        fs::write(&paths.config, BAD).unwrap();
        assert!(change_config(&paths, "tiling.gap", Some("5")).is_err());
        assert_eq!(fs::read_to_string(&paths.config).unwrap(), BAD);
    }

    #[test]
    fn repair_never_overwrites_an_earlier_broken_file() {
        let home = TempHome::new();
        let paths = home.paths();
        for text in ["a = ", "b = "] {
            fs::write(&paths.config, text).unwrap();
            let kept = repair_config(&paths).unwrap().unwrap();
            assert_eq!(fs::read_to_string(kept).unwrap(), text);
            assert!(!paths.config.exists());
        }
    }
}
