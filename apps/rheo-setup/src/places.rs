use std::path::PathBuf;

use rheo_config::Paths;
use rheo_windows::{programs_folder, registry_root, start_menu_folder};

/// Everything that installing Rheo touches.
#[derive(Debug, Clone)]
pub struct Places {
    /// Folder of the programs.
    pub folder: PathBuf,
    /// Entry of the Start menu.
    pub shortcut: PathBuf,
    /// Key with what Windows shows among the installed applications.
    pub registry: String,
    /// Files that Rheo writes when it runs.
    pub paths: Paths,
}

impl Places {
    /// Those of the current user, or others if `RHEO_HOME` isolates this
    /// instance.
    pub fn find() -> Result<Self, String> {
        let paths = Paths::from_env()?;
        let home = paths.isolated_home.as_deref();
        let (programs, menu) = match home {
            Some(home) => (home.join("programs"), home.join("menu")),
            None => (
                programs_folder().ok_or("Windows does not say where programs go")?,
                start_menu_folder().ok_or("Windows does not say where the Start menu is")?,
            ),
        };
        Ok(Self {
            folder: programs.join("Rheo"),
            shortcut: menu.join("Rheo.lnk"),
            registry: format!(r"{}\Uninstall\Rheo", registry_root(home)),
            paths,
        })
    }
}
