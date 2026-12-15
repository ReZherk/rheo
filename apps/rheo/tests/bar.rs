//! The real bar, on the monitors of this computer.

#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::path::Path;
use std::process::Command;
use std::sync::MutexGuard;

use common::windows::{TestWindow, setup, take_focus, tiling, wait};
use common::{Engine, Home, press};
use rheo_core::{Monitor, Platform, WindowId, WindowSnapshot};
use rheo_ipc::{Request, Response, Workspace};
use rheo_windows::{Desktop, PANEL_CLASS, Process, STRIP_CLASS};

const END: &str = "35";
const RIGHT: &str = "39";
const ENTER: &str = "13";
const ESCAPE: &str = "27";

/// Also waits for the bar of the previous test to close.
fn alone(tiling: &str) -> (MutexGuard<'static, ()>, Home) {
    let ready = setup(tiling);
    wait_for_no_bars();
    ready
}

fn bar(engine: &Engine<'_>, enabled: bool) {
    assert_eq!(engine.ask(Request::Bar { enabled }), Response::Done);
}

/// Space reserved at the top of each monitor.
fn reserved() -> Vec<i32> {
    let top = |monitor: &Monitor| monitor.work_area.y - monitor.bounds.y;
    Desktop.monitors().iter().map(top).collect()
}

fn bars() -> Vec<WindowSnapshot> {
    let mut windows = Desktop.windows();
    windows.retain(|window| window.class == STRIP_CLASS);
    windows
}

/// Waits until there is a bar on every monitor. Returns their windows.
fn wait_for_bars() -> Vec<WindowSnapshot> {
    wait("a bar on each monitor", || {
        bars().len() == Desktop.monitors().len() && reserved().iter().all(|top| *top > 0)
    });
    bars()
}

fn wait_for_no_bars() {
    wait("the space to be free", || {
        bars().is_empty() && reserved().iter().all(|top| *top == 0)
    });
}

/// The bar of the primary monitor.
fn main_bar() -> WindowId {
    let primary = Desktop.monitors().into_iter().find(|m| m.primary).unwrap();
    let mut all = bars().into_iter();
    all.find(|bar| bar.monitor == primary.id).unwrap().id
}

/// The open panel, if there is one.
fn panel() -> Option<WindowId> {
    let mut all = Desktop.windows().into_iter();
    all.find(|window| window.class == PANEL_CLASS)
        .map(|window| window.id)
}

/// Does something to a bar or to a panel. Returns what the helper printed.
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

fn current(engine: &Engine<'_>) -> Workspace {
    let Response::Workspaces { workspaces } = engine.ask(Request::Workspaces) else {
        panic!("unexpected answer");
    };
    workspaces.into_iter().find(|w| w.current).unwrap()
}

#[test]
fn windows_make_room_for_the_bar_and_take_it_back() {
    let (_guard, home) = alone("");
    let window = TestWindow::open();
    let engine = home.start();
    bar(&engine, true);
    tiling(&engine, true);
    wait_for_bars();
    assert!(engine.status().bar);
    let primary = || Desktop.monitors().into_iter().find(|m| m.primary).unwrap();
    window.wait_for_frame(primary().work_area);
    assert!(window.frame().y > primary().bounds.y);

    bar(&engine, false);
    wait_for_no_bars();
    window.wait_for_frame(primary().work_area);
    // Right after closing, when the previous one may still be on its way out.
    bar(&engine, true);
    bar(&engine, false);
    bar(&engine, true);
    wait_for_bars();
    engine.stop();
    wait_for_no_bars();
    window.wait_for_original();
}

#[test]
fn the_bar_never_outlives_the_engine() {
    let (_guard, home) = alone("");
    let engine = home.start();
    bar(&engine, true);
    let pid = wait_for_bars()[0].pid;
    let process = Process::open(pid).unwrap();
    engine.crash();
    wait_for_no_bars();
    wait("the process to end", || !process.is_running());
}

#[test]
fn a_bar_that_dies_returns_the_space_and_is_not_reopened_forever() {
    let (_guard, home) = alone("");
    let engine = home.start();
    bar(&engine, true);
    let pid = wait_for_bars()[0].pid;
    let mut kill = Command::new("taskkill");
    let output = kill
        .args(["/f", "/pid", &pid.to_string()])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    wait_for_no_bars();
    // It had just started: something is wrong with it.
    let _window = TestWindow::open();
    wait("the engine to give up", || !engine.status().bar);
    assert!(bars().is_empty());
    // Until somebody asks again.
    bar(&engine, true);
    wait_for_bars();
    engine.stop();
}

#[test]
fn the_mouse_and_screen_readers_can_use_it() {
    let (_guard, home) = alone("");
    let engine = home.start();
    bar(&engine, true);
    wait_for_bars();
    let window = main_bar();
    let list = || reader(window, &["list"]);
    let names = list();
    let buttons = |text: &str| text.lines().filter(|l| l.starts_with("button|")).count();
    assert!(buttons(&names) >= 11, "{names}");
    assert!(names.lines().all(|line| !line.contains("||")), "{names}");

    reader(window, &["invoke", "Workspace 7"]);
    wait("workspace 7", || current(&engine).number == 7);
    reader(window, &["click", "Workspace 8"]);
    wait("workspace 8", || current(&engine).number == 8);
    reader(window, &["click", "Tiling"]);
    wait("tiling", || engine.status().tiling);
    // Now there is a button to change the layout.
    wait("the new button", || list().contains("button|Layout "));
    reader(window, &["click", "Layout"]);
    wait("the panel", || panel().is_some());
    let open = panel().unwrap();
    let layouts = reader(open, &["list"]);
    assert_eq!(buttons(&layouts), 7, "{layouts}");
    assert!(layouts.contains("button|columns: "), "{layouts}");
    reader(open, &["click", "grid"]);
    wait("the layout", || current(&engine).layout == "grid");
    wait("the panel to close", || panel().is_none());

    // The other button of the mouse opens a menu, and the same one closes it.
    reader(window, &["menu", "Workspace 8"]);
    wait("the menu", || panel().is_some());
    let list = reader(panel().unwrap(), &["list"]);
    assert!(list.starts_with("text|Workspace 8|"), "{list}");
    reader(window, &["menu", "Workspace 8"]);
    wait("no menu", || panel().is_none());
    engine.stop();
    wait_for_no_bars();
}

#[test]
fn each_bar_acts_on_its_own_monitor() {
    let (_guard, home) = alone("enabled = true");
    let monitors = Desktop.monitors();
    if monitors.len() < 2 {
        eprintln!("skipped: it needs two monitors");
        return;
    }
    let engine = home.start();
    bar(&engine, true);
    for bar in wait_for_bars() {
        let monitor = monitors.iter().find(|m| m.id == bar.monitor).unwrap();
        // Workspaces that nobody has opened yet appear where they are asked.
        let number = if monitor.primary { 6 } else { 7 };
        reader(bar.id, &["click", &format!("Workspace {number}")]);
        wait("the workspace", || current(&engine).number == number);
        assert_eq!(current(&engine).monitor.as_ref(), Some(&monitor.name));
    }
    engine.stop();
}

/// Takes the focus and presses shortcuts.
#[test]
#[ignore = "interferes with whoever is using the computer"]
fn the_keyboard_reaches_every_button_and_returns() {
    let (_guard, home) = alone("");
    home.write_config(
        "[windows]\nonly_processes = [\"test_window.exe\"]\n[keyboard]\nenabled = true\n\
         [keyboard.bindings]\nf20 = \"focus right\"\nf21 = \"focus left\"\nf24 = \"bar focus\"",
    );
    let window = TestWindow::open();
    let engine = home.start();
    bar(&engine, true);
    wait_for_bars();
    take_focus(&window);
    let bar = main_bar();
    let focused = || {
        let list = reader(bar, &["list"]);
        let mut lines = list.lines().filter(|line| line.ends_with("|true"));
        lines.next().unwrap_or_default().to_owned()
    };
    // Nobody is as fast as to change window and go to the bar before it knows.
    wait("the bar to know who has the focus", || {
        reader(bar, &["list"]).contains("button|test_window. ")
    });
    assert!(press("f24"));
    wait("the bar to have the focus", || {
        Desktop.foreground() == Some(bar) && focused().contains("Rheo")
    });
    // First the menu of Rheo and the one of the window in use.
    reader(bar, &["keys", RIGHT, RIGHT, RIGHT]);
    wait("the third button", || focused().contains("Workspace 2,"));
    reader(bar, &["keys", END]);
    wait("the last button", || {
        !focused().is_empty() && !focused().contains("Rheo") && !focused().contains("Workspace")
    });
    reader(bar, &["keys", ESCAPE]);
    wait("the focus to return", || {
        Desktop.foreground() == Some(window.id)
    });
    assert_eq!(focused(), "");

    assert!(press("f24"));
    wait("the bar again", || focused().contains("Rheo"));
    // A panel takes the keyboard, and returns it to the window.
    reader(bar, &["keys", RIGHT, ENTER]);
    wait("the panel of the window", || {
        panel().is_some_and(|panel| Desktop.foreground() == Some(panel))
    });
    let list = reader(panel().unwrap(), &["list"]);
    assert!(
        list.lines()
            .any(|line| line.starts_with("button|") && line.ends_with("|true"))
    );
    reader(panel().unwrap(), &["keys", ESCAPE]);
    wait("the focus to return again", || {
        panel().is_none() && Desktop.foreground() == Some(window.id)
    });
    assert!(press("f24"));
    wait("the bar once more", || focused().contains("Rheo"));
    reader(bar, &["keys", END, RIGHT, RIGHT, RIGHT, RIGHT, RIGHT]);
    reader(bar, &["keys", RIGHT, RIGHT, RIGHT, RIGHT, RIGHT]);
    wait("ten steps", || focused().contains("Workspace 8,"));
    reader(bar, &["keys", ENTER]);
    wait("workspace 8", || current(&engine).number == 8);
    engine.stop();
}

/// Takes the focus and covers the main monitor for a moment.
#[test]
#[ignore = "interferes with whoever is using the computer"]
fn the_bar_gives_way_to_full_screen_applications() {
    let (_guard, home) = alone("");
    home.write_config(
        "[windows]\nonly_processes = [\"test_window.exe\"]\n[keyboard]\nenabled = true\n\
         [keyboard.bindings]\nf20 = \"focus right\"\nf21 = \"focus left\"",
    );
    let mut window = TestWindow::open();
    let engine = home.start();
    bar(&engine, true);
    wait_for_bars();
    take_focus(&window);
    // The list goes from the top window to the bottom one.
    let covered = |window: &TestWindow| {
        let order = Desktop.windows();
        let position = |id| order.iter().position(|window| window.id == id).unwrap();
        position(window.id) < position(main_bar())
    };
    assert!(!covered(&window));
    window.command("fullscreen");
    wait("the bar to give way", || covered(&window));
    window.command("close");
    wait("the bar to return", || {
        let order = Desktop.windows();
        let bar = order.iter().position(|window| window.id == main_bar());
        let first_app = order
            .iter()
            .position(|window| !window.tool_window && !window.cloaked && !window.system_surface);
        bar < first_app
    });
    engine.stop();
}
