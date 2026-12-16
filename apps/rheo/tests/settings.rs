//! The configuration changed from outside of its file, and the windows that do
//! it: the settings and the control center. They take the focus when they open,
//! so those tests only run on demand.

#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::fs;
use std::path::Path;
use std::process::Command;

use common::Home;
use common::windows::{setup, wait};
use rheo_core::{Platform, WindowId};
use rheo_ipc::{Request, Response, ThemeName};
use rheo_windows::{Desktop, GUIDE_CLASS, PANEL_CLASS, SETTINGS_CLASS, Signal, pipe_name};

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

/// The window of a class, if it is in sight.
fn find(class: &str) -> Option<WindowId> {
    let mut windows = Desktop.windows().into_iter();
    let found = windows.find(|window| window.class == class);
    found.map(|window| window.id)
}

fn window() -> Option<WindowId> {
    find(SETTINGS_CLASS)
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

#[test]
#[ignore = "opens a window that takes the focus"]
fn a_shortcut_changes_in_the_window_and_in_the_guide() {
    let (_guard, home) = setup("");
    let before = Desktop.foreground();
    let engine = home.start();
    assert_eq!(engine.ask(Request::Settings), Response::Done);
    wait("the window", || window().is_some());
    let window = window().unwrap();
    let go = |names: &str| {
        wait(names, || button(window, names).is_some());
        press(window, names);
    };
    go("Shortcuts|Atajos");
    go("Window: |Ventana: ");
    go("Close the window: SUPER + Q|Cerrar la ventana: SUPER + Q");
    go("Key: |Tecla: ");
    wait("the question", || {
        button(window, "Press only|Pulsa solo").is_some()
    });
    // W.
    reader(window, &["keys", "87"]);
    go("Save|Guardar");
    wait("the change", || {
        button(
            window,
            "Close the window: SUPER + W|Cerrar la ventana: SUPER + W",
        )
        .is_some()
    });
    let text = file(&home);
    assert!(
        text.contains("\"super+w\" = \"close\"") && text.contains("\"super+q\" = \"\""),
        "{text}"
    );

    // What the engine does while SUPER is held, without the keyboard.
    let pipe = pipe_name(Some(&home.0));
    let signal = |what| Signal::open(&pipe, what).unwrap();
    signal("guide").raise();
    wait("the guide", || find(GUIDE_CLASS).is_some());
    let shown = reader(find(GUIDE_CLASS).unwrap(), &["list"]);
    assert!(shown.contains("|SUPER + W|"), "{shown}");
    assert!(!shown.contains("|SUPER + Q|"), "{shown}");
    signal("guide-end").raise();
    wait("the guide to go", || find(GUIDE_CLASS).is_none());

    reader(window, &["keys", "27"]);
    wait("the window to close", || self::window().is_none());
    if let Some(before) = before {
        let _ = rheo_windows::focus(before);
    }
    engine.stop();
}

/// It never touches the sound, the screen or the radios of whoever runs this.
#[test]
#[ignore = "opens a window that takes the focus"]
fn the_control_center_opens_without_a_bar_and_remains_open() {
    let (_guard, home) = setup("");
    let before = Desktop.foreground();
    let engine = home.start();
    assert_eq!(engine.ask(Request::Control), Response::Done);
    wait("the panel", || find(PANEL_CLASS).is_some());
    let panel = find(PANEL_CLASS).unwrap();

    wait("the state of the tiling", || {
        button(panel, "Tiling: off|Tiling: apagado").is_some()
    });
    press(panel, "Tiling: ");
    wait("the tiling", || engine.status().tiling);
    wait("the new state", || {
        button(panel, "Tiling: on|Tiling: encendido").is_some()
    });

    let dark = "Theme Dark: off|Tema Oscuro: apagado";
    press(panel, dark);
    wait("the theme", || engine.status().theme == ThemeName::Dark);
    assert!(file(&home).contains("theme = \"dark\""));
    wait("the mark", || button(panel, dark).is_none());

    // Without speakers there is no mixer.
    let mixer = "Volume of each|Volumen por";
    if button(panel, mixer).is_some() {
        press(panel, mixer);
        let back = "Control center|Centro de control";
        wait("the mixer", || button(panel, back).is_some());
        press(panel, back);
        wait("the way back", || button(panel, "Tiling: ").is_some());
    }

    assert_eq!(engine.ask(Request::Control), Response::Done);
    wait("the panel to close", || find(PANEL_CLASS).is_none());
    // Escape.
    assert_eq!(engine.ask(Request::Control), Response::Done);
    wait("the panel again", || find(PANEL_CLASS).is_some());
    reader(panel, &["keys", "27"]);
    wait("the panel to close again", || find(PANEL_CLASS).is_none());
    if let Some(before) = before {
        let _ = rheo_windows::focus(before);
    }
    engine.stop();
}
