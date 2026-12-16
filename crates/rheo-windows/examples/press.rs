//! Presses a shortcut for the integration tests: `press super+f20`. Prints
//! `hidden` if somebody intercepted its last key and `seen` otherwise. With
//! `press super`, it holds only that key, for one second.

#![allow(unsafe_code, clippy::unwrap_used)]

use std::mem::size_of;
use std::thread;
use std::time::Duration;

use rheo_input::{Chord, Key, Modifiers};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
    VK_CONTROL, VK_LMENU, VK_LWIN, VK_SHIFT,
};

fn main() {
    let name = std::env::args().nth(1).unwrap();
    let alone = name == "super";
    let emergency = name == "emergency";
    let chord: Chord = if emergency {
        Chord::EMERGENCY
    } else if alone {
        Chord {
            modifiers: Modifiers::default(),
            key: Key(VK_LWIN as u8),
        }
    } else {
        name.parse().unwrap()
    };
    let held = chord.modifiers;
    let mut keys = Vec::new();
    for (held, key) in [
        (held.logo, VK_LWIN),
        (held.ctrl, VK_CONTROL),
        (held.alt, VK_LMENU),
        (held.shift, VK_SHIFT),
    ] {
        if held {
            keys.push(key);
        }
    }
    keys.push(u16::from(chord.key.0));

    // One call each way: what the user types meanwhile is not mixed in.
    send(keys.iter().map(|key| (*key, 0)));
    if alone {
        // A real keyboard repeats the key that is held.
        for _ in 0..30 {
            thread::sleep(Duration::from_millis(33));
            send(keys.iter().map(|key| (*key, 0)));
        }
    }
    thread::sleep(Duration::from_millis(20));
    // SAFETY: accepts any key code.
    let seen = unsafe { GetAsyncKeyState(i32::from(chord.key.0)) } < 0;
    send(keys.iter().rev().map(|key| (*key, KEYEVENTF_KEYUP)));
    println!("{}", if seen { "seen" } else { "hidden" });
}

fn send(events: impl Iterator<Item = (u16, u32)>) {
    let events: Vec<INPUT> = events
        .map(|(key, flags)| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: key,
                    dwFlags: flags,
                    ..Default::default()
                },
            },
        })
        .collect();
    // SAFETY: the array is live, and its length and element size are right.
    let sent = unsafe {
        SendInput(
            events.len() as u32,
            events.as_ptr(),
            size_of::<INPUT>() as i32,
        )
    };
    assert_eq!(sent as usize, events.len(), "Windows refused the keys");
}
