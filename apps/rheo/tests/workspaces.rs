//! Workspaces with real windows of another process, and what happens to the
//! hidden ones when the engine dies.

#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use common::windows::{
    FOCUS_KEYS, TestWindow, column, setup, side_by_side, take_focus, tiling, wait,
};
use common::{Engine, Home, press};
use rheo_core::{Platform, WindowId};
use rheo_ipc::{Request, Response, Workspace};
use rheo_windows::Desktop;

fn go(engine: &Engine<'_>, number: u8) {
    assert_eq!(
        engine.ask(Request::ShowWorkspace { number }),
        Response::Done
    );
}

fn visible(window: &TestWindow) -> bool {
    Desktop.inspect(window.id).is_some()
}

fn wait_for(shown: bool, windows: &[&TestWindow]) {
    let what = if shown { "showing" } else { "hiding" };
    wait(what, || windows.iter().all(|w| visible(w) == shown));
}

fn workspaces(engine: &Engine<'_>) -> Vec<Workspace> {
    match engine.ask(Request::Workspaces) {
        Response::Workspaces { workspaces } => workspaces,
        other => panic!("unexpected answer: {other:?}"),
    }
}

fn no_journal(home: &Home) -> bool {
    !home.0.join("windows.toml").exists()
}

#[test]
fn windows_hide_with_their_workspace_and_return_with_it() {
    let (_guard, home) = setup("enabled = true");
    let (a, b) = (TestWindow::open(), TestWindow::open());
    let engine = home.start();
    side_by_side(&a, &b);
    go(&engine, 7);
    wait_for(false, &[&a, &b]);
    let c = TestWindow::open();
    c.wait_for_frame(column(0, 1));
    let all = workspaces(&engine);
    assert_eq!((all[0].windows, all[6].windows), (2, 1));
    assert!(all[6].current && !all[0].visible);

    assert_eq!(
        engine.ask(Request::CycleWorkspace { forward: true }),
        Response::Done
    );
    wait_for(true, &[&a, &b]);
    wait_for(false, &[&c]);
    side_by_side(&a, &b);

    // Turning tiling off does not show the others, but returns them later.
    tiling(&engine, false);
    a.wait_for_original();
    assert!(!visible(&c));
    go(&engine, 7);
    wait_for(true, &[&c]);
    c.wait_for_original();

    engine.stop();
    wait_for(true, &[&a, &b, &c]);
    assert!(no_journal(&home));
}

#[test]
fn hidden_windows_appear_when_the_engine_is_killed() {
    let (_guard, home) = setup("enabled = true");
    let (a, b) = (TestWindow::open(), TestWindow::open());
    let engine = home.start();
    side_by_side(&a, &b);
    go(&engine, 8);
    wait_for(false, &[&a, &b]);
    engine.crash();
    wait_for(true, &[&a, &b]);
    a.wait_for_original();
    b.wait_for_original();
    wait("the journal to empty", || no_journal(&home));
    // The next engine continues where this one was cut.
    let engine = home.start();
    wait_for(false, &[&a, &b]);
    engine.stop();
    wait_for(true, &[&a, &b]);
}

#[test]
fn ending_the_process_tree_does_not_leave_windows_hidden() {
    let (_guard, home) = setup("");
    let a = TestWindow::open();
    let mut engine = home.start();
    go(&engine, 8);
    wait_for(false, &[&a]);
    let pid = engine.process.id().to_string();
    let mut kill = Command::new("taskkill");
    kill.args(["/T", "/F", "/PID", &pid]).stdout(Stdio::null());
    assert!(kill.status().unwrap().success());
    engine.process.wait().unwrap();
    wait_for(true, &[&a]);
    a.wait_for_original();
}

#[test]
fn an_engine_started_at_once_after_a_crash_takes_over() {
    let (_guard, home) = setup("");
    let a = TestWindow::open();
    for _ in 0..5 {
        let engine = home.start();
        go(&engine, 8);
        wait_for(false, &[&a]);
        engine.crash();
        // It competes with the watchdog of the dead one.
        let engine = home.start();
        go(&engine, 1);
        wait_for(true, &[&a]);
        engine.stop();
        a.wait_for_original();
        assert!(no_journal(&home));
    }
}

#[test]
fn without_a_watchdog_nothing_is_hidden() {
    let (_guard, home) = setup("");
    let program = home.0.join("rheo.exe");
    std::fs::copy(env!("CARGO_BIN_EXE_rheo"), &program).unwrap();
    let a = TestWindow::open();
    let engine = home.start_program(&program);
    assert!(matches!(
        engine.ask(Request::ShowWorkspace { number: 8 }),
        Response::Error { .. }
    ));
    std::thread::sleep(Duration::from_millis(200));
    assert!(visible(&a) && no_journal(&home));
    engine.stop();
}

/// As in the tiling tests, an engine with low integrity stands for windows of
/// an elevated program.
#[test]
fn windows_that_cannot_be_hidden_stay_in_sight() {
    let (_guard, home) = setup("");
    let program = common::low_integrity(&home);
    let a = TestWindow::open();
    let engine = home.start_program(&program);
    go(&engine, 8);
    std::thread::sleep(Duration::from_millis(200));
    assert!(visible(&a) && no_journal(&home));
    let Response::Windows { windows } = engine.ask(Request::Windows) else {
        panic!("unexpected answer");
    };
    let seen = windows.iter().find(|w| w.process == "test_window.exe");
    assert!(!seen.unwrap().hidden);
    engine.stop();
}

#[test]
fn pausing_shows_everything_and_resuming_hides_it_again() {
    let (_guard, home) = setup("enabled = true");
    let a = TestWindow::open();
    let engine = home.start();
    go(&engine, 8);
    wait_for(false, &[&a]);
    assert_eq!(engine.ask(Request::Pause), Response::Done);
    a.wait_for_original();
    assert!(matches!(
        engine.ask(Request::ShowWorkspace { number: 1 }),
        Response::Error { .. }
    ));
    assert_eq!(engine.ask(Request::Resume), Response::Done);
    wait_for(false, &[&a]);
    go(&engine, 1);
    a.wait_for_frame(column(0, 1));
    engine.stop();
    a.wait_for_original();
}

#[test]
fn a_hidden_window_left_outside_every_monitor_returns_within_reach() {
    let (_guard, home) = setup("");
    let mut a = TestWindow::open();
    let engine = home.start();
    go(&engine, 8);
    wait_for(false, &[&a]);
    // Where the window would be if its monitor had been unplugged.
    a.command("drag -30000 -30000 620 510");
    std::thread::sleep(Duration::from_millis(200));
    engine.crash();
    wait_for(true, &[&a]);
    wait("the window to be within reach", || {
        let frame = a.frame();
        Desktop.monitors().iter().any(|monitor| {
            let area = monitor.work_area;
            frame.x >= area.x
                && frame.y >= area.y
                && frame.right() <= area.right()
                && frame.bottom() <= area.bottom()
        })
    });
}

#[test]
fn a_window_shown_by_its_application_joins_the_workspace_in_use() {
    let (_guard, home) = setup("enabled = true");
    let mut a = TestWindow::open();
    let engine = home.start();
    go(&engine, 8);
    wait_for(false, &[&a]);
    std::thread::sleep(Duration::from_millis(700));
    a.command("show");
    wait("the window to join", || workspaces(&engine)[7].windows == 1);
    a.wait_for_frame(column(0, 1));
    engine.crash();
    a.wait_for_frame(column(0, 1));
}

#[test]
fn minimized_windows_stay_minimized() {
    let (_guard, home) = setup("");
    let mut a = TestWindow::open();
    a.command("minimize");
    wait("minimizing", || Desktop.inspect(a.id).unwrap().minimized);
    let engine = home.start();
    go(&engine, 8);
    wait_for(false, &[&a]);
    go(&engine, 1);
    wait_for(true, &[&a]);
    assert!(Desktop.inspect(a.id).unwrap().minimized);
    engine.stop();
}

#[test]
fn a_hung_application_does_not_stop_the_change() {
    let (_guard, home) = setup("enabled = true");
    let (mut hung, healthy) = (TestWindow::open(), TestWindow::open());
    hung.command("hang");
    std::thread::sleep(Duration::from_millis(200));
    let engine = home.start();
    for number in [8, 1, 8] {
        let started = Instant::now();
        go(&engine, number);
        wait_for(number == 1, &[&healthy]);
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "{:?}",
            started.elapsed()
        );
    }
    engine.stop();
    wait_for(true, &[&healthy]);
}

#[test]
fn applications_open_in_their_workspace() {
    let (_guard, home) = setup("enabled = true\n[workspaces.6]\napps = [\"Test_Window.exe\"]");
    let engine = home.start();
    let a = TestWindow::open();
    a.wait_for_frame(column(0, 1));
    assert!(workspaces(&engine)[5].current);
    engine.stop();
}

#[test]
#[ignore = "takes the focus"]
fn the_focus_goes_with_the_user() {
    let keys = format!(
        "{FOCUS_KEYS}f24 = \"workspace move 8\"\nf19 = \"workspace 8\"\nf18 = \"workspace 1\"\n"
    );
    let (_guard, home) = setup(&keys);
    let (a, b) = (TestWindow::open(), TestWindow::open());
    let engine = home.start();
    tiling(&engine, true);
    let focused = |id: WindowId| wait("the focus", || Desktop.foreground() == Some(id));
    take_focus(&a);
    assert!(press("f24"));
    wait_for(false, &[&a]);
    focused(b.id);
    b.wait_for_frame(column(0, 1));
    for _ in 0..5 {
        assert!(press("f19"));
        focused(a.id);
        wait_for(false, &[&b]);
        assert!(press("f18"));
        focused(b.id);
        wait_for(false, &[&a]);
    }
    engine.stop();
    wait_for(true, &[&a, &b]);
}

#[test]
#[ignore = "takes the focus"]
fn maximized_windows_return_maximized() {
    let (_guard, home) = setup("");
    let mut a = TestWindow::open();
    a.command("maximize");
    wait("maximizing", || Desktop.inspect(a.id).unwrap().maximized);
    let engine = home.start();
    go(&engine, 8);
    wait_for(false, &[&a]);
    engine.crash();
    wait_for(true, &[&a]);
    assert!(Desktop.inspect(a.id).unwrap().maximized);
}

/// Needs two monitors; with one there is nothing to check.
#[test]
#[ignore = "takes the focus"]
fn windows_follow_their_workspace_to_another_monitor() {
    let keys = format!("{FOCUS_KEYS}f24 = \"workspace move 2\"\nf19 = \"workspace move 1\"\n");
    let (_guard, home) = setup(&keys);
    let monitors = Desktop.monitors();
    let Some(other) = monitors.iter().find(|monitor| !monitor.primary) else {
        return;
    };
    let on = |window: &TestWindow, monitor| Desktop.inspect(window.id).unwrap().monitor == monitor;
    let primary = monitors.iter().find(|monitor| monitor.primary).unwrap();
    let mut a = TestWindow::open();
    let engine = home.start();

    // Without tiling it keeps its size, also when it was maximized.
    take_focus(&a);
    let size = (a.frame().width, a.frame().height);
    assert!(press("f24"));
    wait("the other monitor", || on(&a, other.id));
    assert_eq!((a.frame().width, a.frame().height), size);
    a.command("maximize");
    wait("maximizing", || Desktop.inspect(a.id).unwrap().maximized);
    assert!(press("f19"));
    wait("the first monitor, maximized", || {
        on(&a, primary.id) && Desktop.inspect(a.id).unwrap().maximized
    });
    a.command("restore");
    wait("its size", || a.frame().width.abs_diff(size.0) < 40);

    let b = TestWindow::open();
    tiling(&engine, true);
    side_by_side(&a, &b);
    take_focus(&a);
    assert!(press("f24"));
    a.wait_for_frame(other.work_area);
    b.wait_for_frame(column(0, 1));
    engine.stop();
}
