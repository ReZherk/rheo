//! Uses a window of Rheo as a screen reader does, for the integration tests.
//!
//! `reader <window> list` prints one element per line, as `kind|name|focused`.
//! `reader <window> invoke <name>` activates the button whose name starts so,
//! `reader <window> click <name>` does it with the mouse, without moving it,
//! `menu` with its other button, and `reader <window> keys <code>...` sends keys to the window. `field` does
//! that to its text field, and `type <text>` replaces the text.

#![allow(unsafe_code, clippy::unwrap_used, clippy::panic)]

use std::ptr::{null, null_mut};

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationInvokePattern,
    TreeScope_Children, UIA_ButtonControlTypeId, UIA_EditControlTypeId, UIA_InvokePatternId,
    UIA_SliderControlTypeId,
};
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::UI::Controls::EM_SETSEL;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetWindowRect, PostMessageW, WM_CHAR, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_RBUTTONUP,
};

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let window = HWND(words[0].parse::<isize>().unwrap() as *mut _);
    let post_to = |window, message, wparam: usize, lparam: isize| {
        // SAFETY: any handle value is accepted.
        assert!(unsafe { PostMessageW(window, message, wparam, lparam) } != 0);
    };
    let post = |message, wparam, lparam| post_to(window.0, message, wparam, lparam);
    let edit: Vec<u16> = "EDIT\0".encode_utf16().collect();
    // SAFETY: the string ends in null. Null if the window has no text field.
    let field = unsafe { FindWindowExW(window.0, null_mut(), edit.as_ptr(), null()) };
    match words[1..] {
        ["list"] => {
            for element in elements(window) {
                // SAFETY: COM calls on live objects, here and below.
                let (name, kind, focused) = unsafe {
                    (
                        element.CurrentName().unwrap(),
                        element.CurrentControlType().unwrap(),
                        element.CurrentHasKeyboardFocus().unwrap(),
                    )
                };
                let kind = match kind {
                    _ if kind == UIA_ButtonControlTypeId => "button",
                    _ if kind == UIA_EditControlTypeId => "edit",
                    _ if kind == UIA_SliderControlTypeId => "slider",
                    _ => "text",
                };
                let name = String::from_utf16_lossy(&name);
                println!("{kind}|{name}|{}", focused.as_bool());
            }
        }
        ["invoke", name] => {
            let element = find(window, name);
            // SAFETY: see above.
            unsafe {
                let pattern: IUIAutomationInvokePattern =
                    element.GetCurrentPatternAs(UIA_InvokePatternId).unwrap();
                pattern.Invoke().unwrap();
            }
        }
        [how @ ("click" | "menu"), name] => {
            let mut origin = RECT::default();
            // SAFETY: see above; `origin` is a live local.
            let area = unsafe {
                GetWindowRect(window.0, &mut origin);
                find(window, name).CurrentBoundingRectangle().unwrap()
            };
            let x = (area.left + area.right) / 2 - origin.left;
            let y = (area.top + area.bottom) / 2 - origin.top;
            let place = (y << 16 | x) as isize;
            if how == "menu" {
                post(WM_RBUTTONUP, 0, place);
                return;
            }
            post(WM_LBUTTONDOWN, 1, place);
            post(WM_LBUTTONUP, 0, place);
        }
        ["keys", ref codes @ ..] => {
            for code in codes {
                let code = code.parse().unwrap();
                post(WM_KEYDOWN, code, 0);
                post(WM_KEYUP, code, 0);
            }
        }
        ["field", ref codes @ ..] => {
            for code in codes {
                post_to(field, WM_KEYDOWN, code.parse().unwrap(), 0);
            }
        }
        ["type", text] => {
            post_to(field, EM_SETSEL, 0, -1);
            for unit in text.encode_utf16() {
                post_to(field, WM_CHAR, unit.into(), 0);
            }
        }
        _ => panic!("unknown command"),
    }
}

fn elements(window: HWND) -> Vec<IUIAutomationElement> {
    // SAFETY: this thread is ours, and the calls receive live arguments.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap();
        let bar = automation.ElementFromHandle(window).unwrap();
        let everything = automation.CreateTrueCondition().unwrap();
        let found = bar.FindAll(TreeScope_Children, &everything).unwrap();
        let count = found.Length().unwrap();
        (0..count)
            .map(|index| found.GetElement(index).unwrap())
            .collect()
    }
}

fn find(window: HWND, name: &str) -> IUIAutomationElement {
    let all = elements(window);
    // SAFETY: COM call on a live object.
    let named = |element: &IUIAutomationElement| unsafe { element.CurrentName() }.unwrap();
    all.into_iter()
        .find(|element| String::from_utf16_lossy(&named(element)).starts_with(name))
        .unwrap()
}
