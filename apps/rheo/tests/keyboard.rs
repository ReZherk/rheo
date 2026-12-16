//! The engine intercepting real key presses. Unless they say otherwise, the
//! tests only press F20 and F21, which no ordinary keyboard has.

#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use common::{Engine, Home, press};
use rheo_core::Platform;
use rheo_ipc::{Request, Response};
use rheo_windows::{Desktop, GUIDE_CLASS};

/// There is a single keyboard.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn setup(enabled: bool, bindings: &str) -> (MutexGuard<'static, ()>, Home) {
    let guard = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let home = Home::new();
    home.write_config(&config(enabled, bindings));
    (guard, home)
}

fn config(enabled: bool, bindings: &str) -> String {
    format!(
        "[log]\nlevel = \"debug\"\n[windows]\nonly_processes = [\"test_window.exe\"]\n\
         [tiling]\nlayout = \"columns\"\n\
         [keyboard]\nenabled = {enabled}\n[keyboard.bindings]\n{bindings}"
    )
}

fn do_it(engine: &Engine<'_>, request: Request) {
    assert_eq!(engine.ask(request), Response::Done);
}

fn wait(what: &str, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !condition() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn the_keyboard_is_untouched_until_asked() {
    let (_guard, home) = setup(false, "f20 = \"layout next\"");
    let engine = home.start();
    assert!(!engine.status().keyboard);
    assert!(!press("f20"));
    assert_eq!(engine.status().layout, "columns");

    do_it(&engine, Request::Keyboard { enabled: true });
    assert!(engine.status().keyboard);
    assert!(press("f20"));
    wait("the layout", || engine.status().layout == "rows");
    assert!(!press("f21"), "keys without a shortcut pass");

    do_it(&engine, Request::Keyboard { enabled: false });
    assert!(!press("f20"));
    engine.stop();
}

#[test]
fn pausing_stopping_or_killing_rheo_gives_the_keyboard_back() {
    let (_guard, home) = setup(true, "f20 = \"layout next\"\nf21 = \"pause\"");
    let engine = home.start();
    assert!(press("f20"));
    assert!(press("f21"));
    wait("the pause", || engine.status().mode == "paused");
    assert!(!engine.status().keyboard);
    assert!(!press("f20"));
    do_it(&engine, Request::Resume);
    assert!(press("f20"));
    engine.stop();
    assert!(!press("f20"));

    let engine = home.start();
    assert!(press("f20"));
    engine.crash();
    assert!(!press("f20"));
}

#[test]
fn reloading_changes_the_shortcuts() {
    let (_guard, home) = setup(true, "f20 = \"layout next\"");
    let engine = home.start();
    home.write_config(&config(true, "f21 = \"layout next\""));
    do_it(&engine, Request::Reload);
    assert!(!press("f20"));
    assert!(press("f21"));

    // A mistake keeps the shortcuts that worked.
    home.write_config(&config(true, "f20 = \"layout nxt\""));
    let Response::Error { message } = engine.ask(Request::Reload) else {
        panic!("the mistake was accepted");
    };
    assert!(message.contains("layout nxt"), "{message}");
    assert!(press("f21"));
    engine.stop();
}

/// The hook sees everything the user types, so this must never change.
#[test]
fn no_key_press_reaches_the_disk() {
    let (_guard, home) = setup(true, "f20 = \"layout next\"");
    let engine = home.start();
    let log = || {
        let files = std::fs::read_dir(home.0.join("logs")).unwrap();
        files
            .map(|file| std::fs::read_to_string(file.unwrap().path()).unwrap())
            .collect::<String>()
    };
    let lines = |text: &str| {
        text.lines()
            .filter(|line| !line.contains("desktop") && !line.contains("control"))
            .count()
    };
    engine.status();
    let before = lines(&log());
    for _ in 0..3 {
        press("f20");
        press("f21");
    }
    engine.status();
    assert_eq!(lines(&log()), before, "{}", log());
    engine.stop();
}

#[test]
#[ignore = "presses the Windows key"]
fn super_works_without_opening_the_start_menu_and_the_emergency_key_toggles() {
    let (_guard, home) = setup(true, "'super+f20' = \"layout next\"");
    let engine = home.start();
    let before = Desktop.foreground();
    assert!(press("super+f20"));
    wait("the layout", || engine.status().layout == "rows");
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!(Desktop.foreground(), before, "something opened");

    press("emergency");
    wait("the pause", || engine.status().mode == "paused");
    assert!(!press("super+f20"));
    press("emergency");
    wait("the return", || engine.status().keyboard);
    assert!(press("super+f20"));
    engine.stop();
}

#[test]
#[ignore = "holds the Windows key"]
fn holding_super_shows_the_shortcuts_and_not_the_start_menu() {
    let (_guard, home) = setup(false, "");
    let text = config(true, "f20 = \"layout next\"");
    home.write_config(&text.replace("[keyboard]\n", "[keyboard]\nguide_ms = 300\n"));
    let engine = home.start();
    let guide = || {
        let windows = Desktop.windows();
        windows.iter().any(|window| window.class == GUIDE_CLASS)
    };
    let before = Desktop.foreground();
    // A shortcut does not bring it.
    assert!(press("f20"));
    assert!(!guide());
    std::thread::scope(|scope| {
        scope.spawn(|| press("super"));
        wait("the guide", guide);
    });
    wait("the guide to go", || !guide());
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!(Desktop.foreground(), before, "something opened");
    engine.stop();
}

#[test]
#[ignore = "opens a console for an instant"]
fn a_shortcut_opens_programs_with_their_arguments() {
    let (_guard, home) = setup(false, "");
    let proof = home.0.join("with space.txt");
    home.write_config(&config(
        true,
        &format!("f20 = 'run cmd.exe /c type nul > \"{}\"'", proof.display()),
    ));
    let engine = home.start();
    assert!(press("f20"));
    wait("the program", || proof.exists());
    engine.stop();
}
