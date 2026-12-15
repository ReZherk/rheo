//! The real launcher. It takes the focus when it opens, so most of these tests
//! only run on demand.

#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::path::Path;
use std::process::Command;
use std::sync::MutexGuard;

use common::windows::{TestWindow, setup, take_focus, wait};
use common::{Engine, Home, press};
use rheo_core::{Monitor, Platform, WindowId};
use rheo_ipc::{Request, Response, Workspace};
use rheo_windows::{Desktop, PALETTE_CLASS, Process};

const DOWN: &str = "40";
const UP: &str = "38";
const ENTER: &str = "13";
const ESCAPE: &str = "27";

const KEYS: &str = "[windows]\nonly_processes = [\"test_window.exe\"]\n[keyboard]\nenabled = true\n\
     [keyboard.bindings]\nf20 = \"focus right\"\nf21 = \"focus left\"\nf22 = \"workspace 7\"\nf24 = \"launcher\"";

/// An instance whose launcher opens with F24.
fn ready() -> (MutexGuard<'static, ()>, Home) {
    let (guard, home) = setup("");
    home.write_config(KEYS);
    (guard, home)
}

/// The launcher, if it is in sight.
fn launcher() -> Option<WindowId> {
    let mut windows = Desktop.windows().into_iter();
    let found = windows.find(|window| window.class == PALETTE_CLASS);
    found.map(|window| window.id)
}

/// Opens the launcher with the keyboard.
fn open() -> WindowId {
    assert!(press("f24"));
    wait("the launcher", || {
        launcher().is_some() && Desktop.foreground() == launcher()
    });
    launcher().unwrap()
}

/// Does something to the launcher. Returns what the helper printed.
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

/// Types a text and waits until what it finds first is selected. `first` may
/// have several forms, one for each language.
fn search(window: WindowId, typed: &str, first: &str) {
    reader(window, &["type", typed]);
    wait(first, || {
        let selected = selected(window);
        first.split('|').any(|form| selected.contains(form))
    });
}

fn selected(window: WindowId) -> String {
    let list = reader(window, &["list"]);
    let mut lines = list.lines().filter(|line| line.starts_with("button|"));
    let line = lines.find(|line| line.ends_with("|true"));
    line.unwrap_or_default().to_owned()
}

fn current(engine: &Engine<'_>) -> Workspace {
    let Response::Workspaces { workspaces } = engine.ask(Request::Workspaces) else {
        panic!("unexpected answer");
    };
    workspaces.into_iter().find(|w| w.current).unwrap()
}

/// Processes of the interface that belong to this engine.
fn interfaces(engine: &Engine<'_>) -> Vec<u32> {
    let id = engine.process.id();
    let mine = |line: &str| line.trim().parse().ok();
    let query = format!(
        "Get-CimInstance Win32_Process -Filter \"Name='rheo-ui.exe' AND ParentProcessId={id}\" \
         | ForEach-Object ProcessId"
    );
    let mut command = Command::new("powershell");
    let output = command.args(["-NoProfile", "-Command", &query]);
    let output = output.output().unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    text.lines().filter_map(mine).collect()
}

#[test]
fn it_waits_out_of_sight_without_the_bar_and_ends_with_the_engine() {
    let (_guard, home) = ready();
    let engine = home.start();
    assert!(engine.status().launcher);
    let found = interfaces(&engine);
    assert_eq!(found.len(), 1);
    let process = Process::open(found[0]).unwrap();
    // Closing the bar must not take the launcher with it.
    for enabled in [true, false] {
        assert_eq!(engine.ask(Request::Bar { enabled }), Response::Done);
    }
    std::thread::sleep(std::time::Duration::from_millis(1500));
    assert!(process.is_running());
    assert_eq!(launcher(), None);
    engine.crash();
    wait("the process to end", || !process.is_running());
}

#[test]
fn it_is_not_started_until_somebody_wants_it() {
    let (_guard, home) = setup("");
    let engine = home.start();
    assert!(!engine.status().launcher);
    assert!(interfaces(&engine).is_empty());
    engine.stop();
}

#[test]
#[ignore = "interferes with whoever is using the computer"]
fn actions_affect_the_window_that_was_in_use() {
    let (_guard, home) = ready();
    let window = TestWindow::open();
    let engine = home.start();
    take_focus(&window);

    let palette = open();
    search(palette, "ir al workspace 7", "workspace 7");
    reader(palette, &["field", ENTER]);
    wait("workspace 7", || current(&engine).number == 7);
    assert_eq!(launcher(), None);
    // What was used is offered first.
    let palette = open();
    wait("the last choice", || {
        selected(palette).contains("workspace 7")
    });
    search(palette, "ir al workspace 1", "workspace 1");
    reader(palette, &["field", ENTER]);
    wait("workspace 1", || current(&engine).number == 1);
    wait("the window to have the focus", || {
        Desktop.foreground() == Some(window.id)
    });

    let palette = open();
    search(
        palette,
        "cerrar la ventana",
        "Cerrar la ventana|Close the window",
    );
    reader(palette, &["field", ENTER]);
    wait("the window to close", || {
        Desktop.inspect(window.id).is_none()
    });
    engine.stop();
}

#[test]
#[ignore = "interferes with whoever is using the computer"]
fn it_closes_without_doing_anything() {
    let (_guard, home) = ready();
    let window = TestWindow::open();
    let engine = home.start();
    take_focus(&window);
    let back = || {
        wait("the focus to return", || {
            launcher().is_none() && Desktop.foreground() == Some(window.id)
        });
    };
    let palette = open();
    reader(palette, &["field", ESCAPE]);
    back();
    // The shortcut that opens it also closes it.
    open();
    assert!(press("f24"));
    back();
    // Many times in a row, as somebody in a hurry.
    for _ in 0..10 {
        open();
        assert!(press("f24"));
        back();
    }
    // Going elsewhere closes it, and the focus does not come back.
    open();
    assert!(press("f22"));
    wait("the launcher to close", || launcher().is_none());
    assert_eq!(current(&engine).number, 7);
    assert_ne!(Desktop.foreground(), Some(window.id));
    engine.stop();
}

#[test]
#[ignore = "interferes with whoever is using the computer"]
fn the_list_is_used_with_the_keyboard_the_mouse_and_screen_readers() {
    let (_guard, home) = ready();
    let window = TestWindow::open();
    let engine = home.start();
    take_focus(&window);
    let palette = open();
    let list = reader(palette, &["list"]);
    // The text field says what it is for.
    assert!(
        list.lines().any(|line| line.starts_with("edit|")
            && (line.contains("acción") || line.contains("action"))),
        "{list}"
    );
    search(palette, "ir al workspace", "workspace 1");
    reader(palette, &["field", DOWN, DOWN]);
    wait("two steps down", || {
        selected(palette).contains("workspace 3")
    });
    reader(palette, &["field", UP]);
    wait("a step up", || selected(palette).contains("workspace 2"));
    let name = selected(palette);
    let name = name.split('|').nth(1).unwrap();
    reader(palette, &["click", name]);
    wait("workspace 2", || current(&engine).number == 2);

    let palette = open();
    search(palette, "ir al workspace 5", "workspace 5");
    let name = selected(palette);
    reader(palette, &["invoke", name.split('|').nth(1).unwrap()]);
    wait("workspace 5", || current(&engine).number == 5);
    engine.stop();
}

#[test]
#[ignore = "interferes with whoever is using the computer"]
fn it_says_when_something_is_not_possible() {
    let (_guard, home) = ready();
    let window = TestWindow::open();
    let engine = home.start();
    take_focus(&window);
    let palette = open();
    search(palette, "flotar", "Flotar|Float");
    reader(palette, &["field", ENTER]);
    wait("the reason", || {
        launcher().is_some() && reader(palette, &["list"]).contains("tiling is off")
    });
    reader(palette, &["type", "x"]);
    wait("the list again", || {
        !reader(palette, &["list"]).contains("tiling is off")
    });
    engine.stop();
}

/// Without the shortcuts, the first time has to start the process.
#[test]
#[ignore = "interferes with whoever is using the computer"]
fn it_opens_the_first_time_and_after_failing() {
    let (_guard, home) = setup("");
    let engine = home.start();
    for _ in 0..2 {
        assert_eq!(engine.ask(Request::Launcher), Response::Done);
        wait("the launcher", || launcher().is_some());
        let process = interfaces(&engine)[0];
        let running = Process::open(process).unwrap();
        let mut kill = Command::new("taskkill");
        let output = kill.args(["/f", "/pid", &process.to_string()]).output();
        assert!(output.unwrap().status.success());
        wait("the launcher to end", || !running.is_running());
    }
    engine.stop();
}

/// The mouse is not moved: the window goes to the monitor where it is not.
#[test]
#[ignore = "interferes with whoever is using the computer"]
fn it_opens_where_the_mouse_is() {
    let (_guard, home) = ready();
    let monitors = Desktop.monitors();
    let (x, y) = Desktop.cursor().unwrap();
    let has = |monitor: &&Monitor| {
        let bounds = monitor.bounds;
        (bounds.x..bounds.right()).contains(&x) && (bounds.y..bounds.bottom()).contains(&y)
    };
    let here = monitors.iter().find(has).unwrap();
    let Some(other) = monitors.iter().find(|monitor| monitor.id != here.id) else {
        eprintln!("skipped: it needs two monitors");
        return;
    };
    let mut window = TestWindow::open();
    let area = other.work_area;
    window.command(&format!("slide {} {} 400 300", area.x + 50, area.y + 50));
    let monitor_of = |id| Desktop.inspect(id).unwrap().monitor;
    wait("the other monitor", || monitor_of(window.id) == other.id);
    let engine = home.start();
    take_focus(&window);
    let palette = open();
    assert_eq!(monitor_of(palette), here.id);
    // And what is about a monitor happens there.
    search(palette, "ir al workspace 7", "workspace 7");
    reader(palette, &["field", ENTER]);
    wait("workspace 7", || current(&engine).number == 7);
    assert_eq!(current(&engine).monitor.as_ref(), Some(&here.name));
    engine.stop();
}
