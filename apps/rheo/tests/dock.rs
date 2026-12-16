//! The real dock, on the main monitor of this computer, with the windows of a
//! test program only.

#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::path::Path;
use std::process::Command;

use common::windows::{TestWindow, setup, wait};
use common::{Engine, Home};
use rheo_core::{Monitor, Platform, WindowId, WindowSnapshot};
use rheo_ipc::{Request, Response, WindowOrder};
use rheo_windows::{DOCK_CLASS, Desktop, PANEL_CLASS, STRIP_CLASS};

fn turn(engine: &Engine<'_>, enabled: bool) {
    assert_eq!(engine.ask(Request::Dock { enabled }), Response::Done);
}

fn of_class(class: &str) -> Vec<WindowSnapshot> {
    let mut windows = Desktop.windows();
    windows.retain(|window| window.class == class);
    windows
}

fn dock() -> WindowId {
    wait("the dock", || of_class(DOCK_CLASS).len() == 1);
    of_class(DOCK_CLASS)[0].id
}

fn primary() -> Monitor {
    Desktop.monitors().into_iter().find(|m| m.primary).unwrap()
}

/// Space reserved at the bottom of the main monitor. The taskbar has its own.
fn reserved() -> i32 {
    primary().bounds.bottom() - primary().work_area.bottom()
}

/// Does something to a window of Rheo. Returns what the helper printed.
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

/// Buttons of the dock, without what is not a button.
fn buttons(window: WindowId) -> Vec<String> {
    let list = reader(window, &["list"]);
    let lines = list.lines().filter(|line| line.starts_with("button|"));
    lines.map(ToOwned::to_owned).collect()
}

fn workspace(engine: &Engine<'_>) -> u8 {
    engine.status().workspace
}

/// Applications that the dock keeps, in the file of the user.
fn kept(home: &Home) -> usize {
    let text = std::fs::read_to_string(home.0.join("config.toml")).unwrap();
    rheo_config::Config::parse(&text).unwrap().dock.apps.len()
}

#[test]
fn windows_make_room_for_the_dock_and_take_it_back() {
    let (_guard, home) = setup("enabled = true");
    let before = reserved();
    let window = TestWindow::open();
    let engine = home.start();
    turn(&engine, true);
    dock();
    wait("its space", || reserved() > before);
    window.wait_for_frame(primary().work_area);
    // The bar comes and goes by itself.
    assert_eq!(engine.ask(Request::Bar { enabled: true }), Response::Done);
    let monitors = Desktop.monitors().len();
    wait("the bars", || of_class(STRIP_CLASS).len() == monitors);
    assert_eq!(of_class(DOCK_CLASS).len(), 1);
    assert_eq!(engine.ask(Request::Bar { enabled: false }), Response::Done);
    wait("no bars", || of_class(STRIP_CLASS).is_empty());
    assert_eq!(of_class(DOCK_CLASS).len(), 1);
    assert!(reserved() > before);
    engine.crash();
    wait("the space to be free", || reserved() == before);
    wait("no dock", || of_class(DOCK_CLASS).is_empty());
}

#[test]
fn a_click_goes_to_a_window_of_another_workspace() {
    let (_guard, home) = setup("");
    let window = TestWindow::open();
    let engine = home.start();
    assert!(engine.status().dock.is_none());
    turn(&engine, true);
    let dock = dock();
    wait("the application", || buttons(dock).len() == 1);
    let first = workspace(&engine);
    engine.ask(Request::ShowWorkspace { number: 7 });
    wait("hiding", || Desktop.inspect(window.id).is_none());
    // It is still there, because it is still open.
    assert_eq!(buttons(dock).len(), 1);
    reader(dock, &["click", "test_window"]);
    wait("the window", || Desktop.inspect(window.id).is_some());
    assert_eq!(workspace(&engine), first);

    let id = window.id.0 as i64;
    let order = |order| engine.ask(Request::Window { id, order });
    let minimized = || Desktop.inspect(window.id).is_some_and(|w| w.minimized);
    assert_eq!(order(WindowOrder::Minimize), Response::Done);
    wait("minimizing", minimized);
    assert_eq!(buttons(dock).len(), 1);
    order(WindowOrder::Show);
    wait("restoring", || !minimized());
    // Only the windows of applications obey.
    let id = dock.0 as i64;
    let stranger = engine.ask(Request::Window {
        id,
        order: WindowOrder::Close,
    });
    assert!(matches!(stranger, Response::Error { .. }));

    drop(window);
    wait("an empty dock", || buttons(dock).is_empty());
    turn(&engine, false);
    wait("no dock", || of_class(DOCK_CLASS).is_empty());
    engine.stop();
}

#[test]
fn the_menu_keeps_an_application_and_removes_it() {
    let (_guard, home) = setup("");
    let window = TestWindow::open();
    let engine = home.start();
    turn(&engine, true);
    let dock = dock();
    wait("the application", || buttons(dock).len() == 1);
    let choose = |place: usize| {
        reader(dock, &["menu", "test_window"]);
        wait("the menu", || of_class(PANEL_CLASS).len() == 1);
        let menu = &of_class(PANEL_CLASS)[0];
        let place_of_dock = of_class(DOCK_CLASS)[0].frame;
        assert!(menu.frame.bottom() <= place_of_dock.bottom());
        let item = buttons(menu.id)[place].clone();
        let name = item.split('|').nth(1).unwrap().to_owned();
        reader(menu.id, &["click", &name]);
        wait("no menu", || of_class(PANEL_CLASS).is_empty());
    };
    choose(1);
    wait("the file", || kept(&home) == 1);
    // It stays after its window closes.
    drop(window);
    wait("no window", || {
        engine
            .status()
            .dock
            .is_some_and(|dock| dock.windows.is_empty())
    });
    assert_eq!(buttons(dock).len(), 1);
    choose(1);
    wait("the file again", || kept(&home) == 0);
    wait("an empty dock", || buttons(dock).is_empty());
    engine.stop();
}
