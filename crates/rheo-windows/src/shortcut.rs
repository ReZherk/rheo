use std::io;
use std::path::Path;

use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::core::{HSTRING, Interface};

use crate::apps::Com;

/// What a shortcut opens.
#[derive(Debug, Clone, Copy)]
pub struct Shortcut<'a> {
    /// The program.
    pub program: &'a Path,
    /// What it is told when it starts.
    pub arguments: &'a str,
    /// File with its icon.
    pub icon: &'a Path,
    /// Shown when the mouse rests on it.
    pub description: &'a str,
}

impl Shortcut<'_> {
    /// Saves it as a `.lnk` file, instead of the one that may be there.
    pub fn save(&self, file: &Path) -> io::Result<()> {
        let _com = Com::start();
        let text = |path: &Path| HSTRING::from(path.as_os_str());
        // SAFETY: COM is ready in this thread and every argument is live.
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&text(self.program))?;
            link.SetArguments(&HSTRING::from(self.arguments))?;
            link.SetIconLocation(&text(self.icon), 0)?;
            link.SetDescription(&HSTRING::from(self.description))?;
            let link: IPersistFile = link.cast()?;
            link.Save(&text(file), true)?;
        }
        Ok(())
    }
}
