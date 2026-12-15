//! The configuration changed from outside of its file, and the window that does
//! it. The window takes the focus when it opens, so that test only runs on demand.

#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::fs;
use std::path::Path;
use std::process::Command;

use common::Home;
use common::windows::{setup, wait};
use rheo_core::{Platform, WindowId};
use rheo_ipc::{Request, Response, ThemeName};
use rheo_windows::{Desktop, SETTINGS_CLASS};

fn configure(key: &str, value: Option<&str>) -> Request {
    Request::Configure {
        key: key.into(),
        value: value.map(str::to_owned),
    }
}

fn file(home: &Home) -> String {
    fs::read_to_string(home.0.join("config.toml")).unwrap()
}

#[test]
fn a_setting_is_saved_and_applied_without_undoing_the_rest() {
    let home = Home::new();
    // Nothing may be arranged on the desktop of whoever runs this.
    let mine = "[windows]\nonly_processes = [\"test_window.exe\"] # mine\n";
    home.write_config(mine);
    let engine = home.start();
    assert_eq!(
        engine.ask(Request::Tiling { enabled: true }),
        Response::Done
    );
    let set = |key, value| engine.ask(configure(key, Some(value)));
    assert_eq!(set("tiling.gap", "12"), Response::Done);
    assert_eq!(set("appearance.theme", "amoled"), Response::Done);
    assert_eq!(set("appearance.accent", "#DE5A55"), Response::Done);
    let status = engine.status();
    // Turned on by hand, and not by the file.
    assert!(status.tiling);
    assert_eq!(status.theme, ThemeName::Amoled);
    assert_eq!(status.accent, Some(0xDE5A55));
    let text = file(&home);
    assert!(
        text.starts_with(mine) && text.contains("gap = 12"),
        "{text}"
    );

    for (key, value) in [("tiling.gap", "900"), ("tiling.gpa", "1")] {
        assert!(matches!(set(key, value), Response::Error { .. }), "{key}");
    }
    assert_eq!(file(&home), text);
    assert_eq!(
        engine.ask(configure("appearance.theme", None)),
        Response::Done
    );
    assert_eq!(engine.status().theme, ThemeName::System);

    // A broken file is for its owner to fix.
    home.write_config("[tiling\n");
    assert!(matches!(set("tiling.gap", "3"), Response::Error { .. }));
    assert_eq!(file(&home), "[tiling\n");
    engine.stop();
}

/// The window, if it is in sight.
fn window() -> Option<WindowId> {
    let mut windows = Desktop.windows().into_iter();
    let found = windows.find(|window| window.class == SETTINGS_CLASS);
    found.map(|window| window.id)
}

/// Does something to the window. Returns what the helper printed.
fn reader(window: WindowId, arguments: &[&str]) -> String {
    let engine = Path::new(env!("CARGO_BIN_EXE_rheo"));
    let program = engine.with_file_name("examples").join("reader.exe");
    assert!(
        program.exists(),
        "run `cargo build -p rheo-windows --example reader`"
    );
    let mut command = Command::new(program);
    command.arg(window.0.to_string()).args(arguments);
    let output = command.output().unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

/// Name of the button that starts with one of these, one for each language.
fn button(window: WindowId, names: &str) -> Option<String> {
    let list = reader(window, &["list"]);
    let buttons = list.lines().filter_map(|line| line.strip_prefix("button|"));
    let mut names_of = buttons.filter_map(|line| line.split('|').next());
    let found = names_of.find(|name| names.split('|').any(|form| name.starts_with(form)));
    found.map(str::to_owned)
}

fn press(window: WindowId, names: &str) {
    let name = button(window, names).unwrap_or_else(|| panic!("no {names}"));
    reader(window, &["invoke", &name]);
}

#[test]
#[ignore = "opens a window that takes the focus"]
fn the_window_changes_the_file_and_shows_what_it_says() {
    let (_guard, home) = setup("");
    let before = Desktop.foreground();
    let engine = home.start();
    assert_eq!(window(), None);
    assert_eq!(engine.ask(Request::Settings), Response::Done);
    wait("the window", || window().is_some());
    let window = window().unwrap();
    wait("its contents", || {
        button(window, "At startup|Al iniciar").is_some()
    });

    press(window, "Launcher|Lanzador");
    let files = "Look for files too|Buscar también archivos";
    wait("the page", || button(window, files).is_some());
    let on = button(window, files).unwrap();
    press(window, files);
    wait("the file", || file(&home).contains("files = false"));
    wait("the new state", || {
        button(window, files).is_some_and(|name| name != on)
    });
    assert!(!engine.status().launcher_files);

    // Also when it changes from somewhere else.
    let back = engine.ask(configure("launcher.files", Some("true")));
    assert_eq!(back, Response::Done);
    wait("the old state", || {
        button(window, files).as_ref() == Some(&on)
    });

    // Escape.
    reader(window, &["keys", "27"]);
    wait("the window to close", || self::window().is_none());
    if let Some(before) = before {
        let _ = rheo_windows::focus(before);
    }
    engine.stop();
}
