use std::io;
use std::path::{Path, PathBuf};

use crate::registry::{
    first_byte, registry_root, registry_text, remove_registry_value, set_registry_text,
};

const NAME: &str = "Rheo";

/// Whether Windows opens a program when the user signs in. Windows itself keeps
/// it, and it is the only place where it is written.
#[derive(Debug, Clone)]
pub struct Autostart {
    root: String,
    program: PathBuf,
}

impl Autostart {
    /// About this program. An isolated instance changes nothing real.
    pub fn new(program: &Path, isolated_home: Option<&Path>) -> Self {
        Self {
            root: registry_root(isolated_home),
            program: program.to_path_buf(),
        }
    }

    fn command(&self) -> String {
        format!("\"{}\"", self.program.display())
    }

    fn key(&self) -> String {
        format!(r"{}\Run", self.root)
    }

    /// Where the Task Manager notes what the user turned off.
    fn noted(&self) -> String {
        format!(r"{}\Explorer\StartupApproved\Run", self.root)
    }

    /// Whether it is about this program, and not another copy of it.
    fn is_ours(&self) -> bool {
        let now = registry_text(&self.key(), NAME);
        now.is_some_and(|now| now.eq_ignore_ascii_case(&self.command()))
    }

    /// Whether it opens this program.
    pub fn is_on(&self) -> bool {
        // Not documented, but it has been an odd number since Windows 8. If it
        // changed, only what the settings show would be wrong.
        let refused = first_byte(&self.noted(), NAME).is_some_and(|byte| byte % 2 == 1);
        self.is_ours() && !refused
    }

    /// Turns it on, instead of any other copy, or off.
    pub fn set(&self, on: bool) -> io::Result<()> {
        if on {
            // Or it would go on being off.
            remove_registry_value(&self.noted(), NAME)?;
            return set_registry_text(&self.key(), NAME, &self.command());
        }
        // Another copy is not ours to remove.
        if self.is_ours() {
            remove_registry_value(&self.key(), NAME)?;
            remove_registry_value(&self.noted(), NAME)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::{remove_registry_key, set};
    use windows_sys::Win32::System::Registry::REG_BINARY;

    #[test]
    fn only_one_copy_opens_and_the_others_do_not_undo_it() {
        let home = std::env::temp_dir().join(format!("autostart-{}", std::process::id()));
        let one = Autostart::new(Path::new(r"C:\My apps\rheo.exe"), Some(&home));
        let other = Autostart::new(Path::new(r"D:\rheo.exe"), Some(&home));
        assert!(!one.is_on());
        one.set(true).unwrap();
        assert!(one.is_on() && !other.is_on());
        other.set(false).unwrap();
        assert!(one.is_on());
        other.set(true).unwrap();
        assert!(!one.is_on() && other.is_on());
        // Turned off in the Task Manager.
        set(&other.noted(), NAME, REG_BINARY, &[3, 0, 0, 0]).unwrap();
        assert!(!other.is_on());
        other.set(true).unwrap();
        assert!(other.is_on());
        other.set(false).unwrap();
        assert!(!other.is_on());
        remove_registry_key(&registry_root(Some(&home))).unwrap();
    }
}
