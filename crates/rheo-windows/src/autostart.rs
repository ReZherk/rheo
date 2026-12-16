use std::io;
use std::path::{Path, PathBuf};

use crate::registry::{registry_root, registry_text, remove_registry_value, set_registry_text};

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

    /// Whether it opens this program, and not another copy of it.
    pub fn is_on(&self) -> bool {
        let now = registry_text(&self.key(), NAME);
        now.is_some_and(|now| now.eq_ignore_ascii_case(&self.command()))
    }

    /// Turns it on, instead of any other copy, or off.
    pub fn set(&self, on: bool) -> io::Result<()> {
        if on {
            return set_registry_text(&self.key(), NAME, &self.command());
        }
        // Another copy is not ours to remove.
        if self.is_on() {
            remove_registry_value(&self.key(), NAME)?;
            // What the Task Manager noted about it, which would go on being true
            // the next time it is turned on.
            let noted = format!(r"{}\Explorer\StartupApproved\Run", self.root);
            remove_registry_value(&noted, NAME)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::remove_registry_key;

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
        other.set(false).unwrap();
        assert!(!other.is_on());
        remove_registry_key(&registry_root(Some(&home))).unwrap();
    }
}
