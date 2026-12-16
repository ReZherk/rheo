use std::io;

use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, KF_FLAG_DEFAULT,
    SHGetKnownFolderItem, SIGDN, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
};
use windows::core::Result;

/// An installed application.
pub struct App {
    /// Name that the Start menu shows, in the language of the user.
    pub name: String,
    /// What [`launch`](crate::launch) opens, without arguments.
    pub target: String,
}

/// Applications that the Start menu offers, classic and from the Store, in the
/// order Windows gives them. It may take a while: do not call it from a thread
/// that has windows to attend to.
pub fn installed_apps() -> io::Result<Vec<App>> {
    let _com = Com::start();
    Ok(list()?)
}

fn list() -> Result<Vec<App>> {
    // SAFETY: COM is ready in this thread; the folder is a documented constant
    // and the type asked for is the one the result is given as.
    let folder: IShellItem =
        unsafe { SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None) }?;
    // SAFETY: the handler is documented to provide this interface.
    let items: IEnumShellItems = unsafe { folder.BindToHandler(None, &BHID_EnumItems) }?;
    let mut apps = Vec::new();
    loop {
        let mut batch = [const { None }; 32];
        let mut count = 0;
        // SAFETY: `batch` and `count` are live, and the slice carries its size.
        unsafe { items.Next(&mut batch, Some(&mut count)) }?;
        if count == 0 {
            return Ok(apps);
        }
        for item in batch.iter().flatten() {
            // One broken entry must not hide the rest.
            let names = text(item, SIGDN_NORMALDISPLAY)
                .and_then(|name| Ok((name, text(item, SIGDN_PARENTRELATIVEPARSING)?)));
            if let Ok((name, id)) = names {
                apps.push(App {
                    name,
                    target: format!(r"shell:AppsFolder\{id}"),
                });
            }
        }
    }
}

pub(crate) fn text(item: &IShellItem, form: SIGDN) -> Result<String> {
    // SAFETY: `item` is live and `form` is one of the documented constants.
    let text = unsafe { item.GetDisplayName(form) }?;
    // SAFETY: on success it is a string that ends in null.
    let copy = String::from_utf16_lossy(unsafe { text.as_wide() });
    // SAFETY: the string was given to us to free, and nobody else has it.
    unsafe { CoTaskMemFree(Some(text.as_ptr().cast())) };
    Ok(copy)
}

/// Keeps COM ready in the current thread.
pub(crate) struct Com(bool);

impl Com {
    pub(crate) fn start() -> Self {
        // SAFETY: the reserved argument is left out. It fails, harmlessly, if
        // the thread already uses COM in another mode.
        let result =
            unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        Self(result.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: balances the call in `start`. Values live and
            // die inside of one function, hence in the same thread, and after
            // every interface obtained there.
            unsafe { CoUninitialize() };
        }
    }
}
