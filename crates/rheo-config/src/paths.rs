use std::env;
use std::path::{Path, PathBuf};

/// Where Rheo keeps its files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    /// User configuration.
    pub config: PathBuf,
    /// Copy of the last configuration that loaded correctly.
    pub last_good: PathBuf,
    /// Run journal used to detect crash loops.
    pub journal: PathBuf,
    /// Original position of the windows that Rheo has moved, and those it hides.
    pub windows: PathBuf,
    /// Workspace of each window and monitor, for the next run.
    pub workspaces: PathBuf,
    /// What was chosen in the launcher, to offer it first.
    pub launcher: PathBuf,
    /// Engine log.
    pub log: PathBuf,
    /// Set when `RHEO_HOME` isolates this instance from the user's real one.
    pub isolated_home: Option<PathBuf>,
}

impl Paths {
    /// Resolves the locations from the environment.
    ///
    /// `RHEO_HOME`, when set, places everything under a single directory. It
    /// exists for development and tests.
    pub fn from_env() -> Result<Self, String> {
        if let Some(home) = env::var_os("RHEO_HOME").filter(|value| !value.is_empty()) {
            let home = std::path::absolute(home).map_err(|e| format!("RHEO_HOME: {e}"))?;
            return Ok(Self::isolated(&home));
        }
        let dir = |name: &str| {
            env::var_os(name)
                .filter(|value| !value.is_empty())
                .map(|value| PathBuf::from(value).join("Rheo"))
                .ok_or_else(|| format!("environment variable {name} is not set"))
        };
        Ok(Self::new(&dir("APPDATA")?, &dir("LOCALAPPDATA")?, None))
    }

    /// Places every file under `home`.
    pub fn isolated(home: &Path) -> Self {
        Self::new(home, home, Some(home.to_path_buf()))
    }

    fn new(config_dir: &Path, state_dir: &Path, isolated_home: Option<PathBuf>) -> Self {
        Self {
            config: config_dir.join("config.toml"),
            last_good: state_dir.join("config.last-good.toml"),
            journal: state_dir.join("journal.toml"),
            windows: state_dir.join("windows.toml"),
            workspaces: state_dir.join("workspaces.toml"),
            launcher: state_dir.join("launcher.toml"),
            log: state_dir.join("logs").join("rheo.log"),
            isolated_home,
        }
    }
}
