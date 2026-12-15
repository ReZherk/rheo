//! Keeps Rheo startable: crash-loop detection, safe mode and configuration
//! fallback, and what has to be undone to every window that was moved or hidden. Every
//! operation is idempotent.

mod config_store;
mod journal;
mod usage_store;
mod window_journal;
mod workspace_store;

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub use config_store::{
    LoadedConfig, Source, change_config, load_config, reload_config, repair_config,
};
pub use journal::{FAILURE_LIMIT, Journal, RunState, STABLE_AFTER};
pub use usage_store::{load_usage, save_usage};
pub use window_journal::WindowJournal;
pub use workspace_store::{load_workspaces, save_workspaces};

/// Replaces `path` so that readers see the old or the new contents, never a mix.
fn write_atomic(path: &Path, contents: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut name = path.as_os_str().to_owned();
    name.push(".tmp");
    let temporary = PathBuf::from(name);
    let mut file = fs::File::create(&temporary)?;
    file.write_all(contents)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&temporary, path)
}

#[cfg(test)]
mod testing {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};

    use rheo_config::Paths;

    /// Directory removed when the test ends.
    pub(crate) struct TempHome(pub(crate) PathBuf);

    impl TempHome {
        pub(crate) fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let unique = NEXT.fetch_add(1, Ordering::Relaxed);
            let name = format!("rheo-recovery-{}-{unique}", std::process::id());
            let path = std::env::temp_dir().join(name);
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        pub(crate) fn paths(&self) -> Paths {
            Paths::isolated(&self.0)
        }
    }

    impl Drop for TempHome {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}
