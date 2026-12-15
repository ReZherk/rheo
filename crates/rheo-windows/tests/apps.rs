//! Lists the applications of this computer. Shows no window and opens nothing.

#![allow(unsafe_code, clippy::unwrap_used)]

use std::collections::HashSet;

use rheo_windows::installed_apps;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::UI::Shell::{IShellItem, SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY};
use windows::core::HSTRING;

#[test]
fn lists_classic_and_store_applications() {
    let apps = installed_apps().unwrap();
    // Part of Windows, and not removable: one of each kind.
    for id in [
        "Microsoft.Windows.Explorer",
        "windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel",
    ] {
        let target = format!(r"shell:AppsFolder\{id}");
        let found = apps.iter().find(|app| app.target == target);
        assert!(!found.unwrap().name.is_empty(), "{id}");
    }
    let targets: HashSet<_> = apps.iter().map(|app| &app.target).collect();
    assert_eq!(targets.len(), apps.len(), "an application is repeated");
}

/// `ShellExecuteW` looks targets up the same way before opening them. Names
/// are not printed: which applications the user has is nobody's business.
#[test]
fn windows_finds_every_target() {
    let apps = installed_apps().unwrap();
    // SAFETY: the thread is ours and the call is balanced below.
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
        .ok()
        .unwrap();
    // It also works in a thread that already uses COM in another mode.
    assert_eq!(installed_apps().unwrap().len(), apps.len());
    let lost = apps
        .iter()
        .filter(|app| {
            // SAFETY: the string ends in null and outlives the call.
            let item: Result<IShellItem, _> =
                unsafe { SHCreateItemFromParsingName(&HSTRING::from(&app.target), None) };
            // SAFETY: the item is live and the constant, documented. The name
            // is not freed, which does not matter in a test.
            let name = item.and_then(|item| unsafe { item.GetDisplayName(SIGDN_NORMALDISPLAY) });
            // SAFETY: on success it is a string that ends in null.
            !name.is_ok_and(|name| unsafe { name.to_string() }.unwrap() == app.name)
        })
        .count();
    // SAFETY: balances the call above; no COM object is left.
    unsafe { CoUninitialize() };
    assert_eq!(lost, 0, "of {} targets", apps.len());
}
