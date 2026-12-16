use std::io;

use rheo_core::WindowId;
use rheo_render::Image;
use windows::Win32::Foundation as com;
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PropVariantToStringAlloc};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::{IShellItem, SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY};
use windows::core::HSTRING;
use windows_sys::Win32::Foundation::{CloseHandle, HWND};
use windows_sys::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

use crate::apps::{Com, text};
use crate::desktop::process_path;
use crate::ui::program_name;
use crate::{from_wide, icon};

/// The host of the applications of the Store, which is none of them.
const HOST: &str = "ApplicationFrameHost.exe";

/// Tells the application of a window apart from the others: its identifier in
/// Windows if the Start menu knows it, or else the path of its executable. It
/// may take a while: do not call it from a thread that has windows to attend to.
///
/// `None` if the window is gone, or does not yet say what it is.
pub fn app_of(window: WindowId) -> Option<String> {
    let _com = Com::start();
    let mut pid = 0;
    // SAFETY: any handle value is accepted; `pid` is a live local.
    unsafe { GetWindowThreadProcessId(window.0 as HWND, &mut pid) };
    let known = |id: &String| item(id).is_ok();
    if let Some(id) = declared(window).filter(known) {
        return Some(id);
    }
    if let Some(id) = packaged(pid).filter(known) {
        return Some(id);
    }
    process_path(pid).filter(|path| !path.ends_with(HOST))
}

/// Name and icon of an application, as told apart by [`app_of`]. The icon is
/// `size` pixels wide. It may take a while, too.
pub fn describe_app(app: &str, size: u32) -> (String, Option<Image>) {
    let _com = Com::start();
    let target = app_target(app);
    let name = if is_path(app) {
        program_name(app)
    } else {
        let named = item(app).and_then(|item| text(&item, SIGDN_NORMALDISPLAY));
        named.unwrap_or_else(|_| app.to_owned())
    };
    let image: io::Result<Image> = icon(&target, size);
    (name, image.ok())
}

/// What [`launch`](crate::launch) opens to start an application, as told apart
/// by [`app_of`].
pub fn app_target(app: &str) -> String {
    if is_path(app) {
        app.to_owned()
    } else {
        format!(r"shell:AppsFolder\{app}")
    }
}

/// Identifiers may have backslashes, but never start with a drive.
fn is_path(app: &str) -> bool {
    app.as_bytes().get(1) == Some(&b':') || app.starts_with(r"\\")
}

/// The entry of the Start menu with an identifier.
fn item(id: &str) -> windows::core::Result<IShellItem> {
    let name = HSTRING::from(format!(r"shell:AppsFolder\{id}"));
    // SAFETY: COM is ready in this thread and the argument is live.
    unsafe { SHCreateItemFromParsingName(&name, None) }
}

/// The identifier that the window itself declares.
fn declared(window: WindowId) -> Option<String> {
    // SAFETY: COM is ready in this thread, any handle value is accepted, and
    // what Windows hands over is released once.
    unsafe {
        let store: IPropertyStore =
            SHGetPropertyStoreForWindow(com::HWND(window.0 as *mut _)).ok()?;
        let mut value = store.GetValue(&PKEY_AppUserModel_ID).ok()?;
        let text = PropVariantToStringAlloc(&value);
        let _ = PropVariantClear(&mut value);
        let text = text.ok()?;
        let copy = String::from_utf16_lossy(text.as_wide());
        CoTaskMemFree(Some(text.as_ptr().cast()));
        (!copy.is_empty()).then_some(copy)
    }
}

/// The identifier of the package that a process comes from.
fn packaged(pid: u32) -> Option<String> {
    // SAFETY: plain values; returns null on failure.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return None;
    }
    // Above the documented maximum.
    let mut buffer = [0u16; 256];
    let mut length = buffer.len() as u32;
    // SAFETY: `process` is open and `length` announces the size of the buffer.
    let outcome = unsafe { GetApplicationUserModelId(process, &mut length, buffer.as_mut_ptr()) };
    // SAFETY: opened above and not used afterwards.
    unsafe { CloseHandle(process) };
    (outcome == 0).then(|| from_wide(&buffer))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_is_told_by_its_path_and_the_rest_by_the_start_menu() {
        let windows = std::env::var("SystemRoot").unwrap();
        let path = format!(r"{windows}\explorer.exe");
        assert_eq!(app_target(&path), path);
        let (name, image) = describe_app(&path, 48);
        assert!(!name.is_empty() && !name.contains('\\'));
        assert_eq!(image.unwrap().size, 48);

        let id = "Microsoft.Windows.Explorer";
        assert_eq!(app_target(id), format!(r"shell:AppsFolder\{id}"));
        let (name, image) = describe_app(id, 48);
        assert!(name != id && image.is_some(), "{name}");
        // What was uninstalled still has something to be called.
        let gone = "Nobody.Nothing!App";
        assert_eq!(describe_app(gone, 48), (gone.to_owned(), None));
        assert_eq!(app_of(WindowId(0)), None);
    }
}
