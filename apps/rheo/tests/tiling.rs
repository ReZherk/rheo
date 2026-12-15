//! The engine arranging real windows of another process. It is told to manage
//! only those, so it never touches the windows of whoever runs the tests.

#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use common::{Engine, Home, press};
use rheo_core::{OriginalWindow, Platform, Rect, WindowId};
use rheo_ipc::{Direction, Request, Response};
use rheo_windows::{Desktop, capture, enable_dpi_awareness};

/// Engines of different tests would fight over each other's windows.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn setup(tiling: &str) -> (MutexGuard<'static, ()>, Home) {
    let guard = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let _ = enable_dpi_awareness();
    let home = Home::new();
    home.write_config(&format!(
        "[windows]\nonly_processes = [\"test_window.exe\"]\n\
         [tiling]\nlayout = \"columns\"\ngap = 0\n{tiling}"
    ));
    (guard, home)
}

struct TestWindow {
    process: Child,
    id: WindowId,
    original: OriginalWindow,
}

impl TestWindow {
    fn open() -> Self {
        Self::open_with(&[])
    }

    fn open_with(arguments: &[&str]) -> Self {
        let engine = Path::new(env!("CARGO_BIN_EXE_rheo"));
        let program = engine.with_file_name("examples").join("test_window.exe");
        assert!(
            program.exists(),
            "run `cargo build -p rheo-windows --example test_window`"
        );
        let mut process = Command::new(program)
            .args(arguments)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        BufReader::new(process.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        let id = WindowId(line.trim().parse().unwrap());
        let mut window = Self {
            process,
            id,
            original: capture(id).unwrap(),
        };
        window.command("show");
        wait("the window to show", || Desktop.inspect(id).is_some());
        window
    }

    fn command(&mut self, command: &str) {
        writeln!(self.process.stdin.as_mut().unwrap(), "{command}").unwrap();
    }

    fn frame(&self) -> Rect {
        Desktop.inspect(self.id).unwrap().frame
    }

    #[track_caller]
    fn wait_for_frame(&self, expected: Rect) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while self.frame() != expected {
            let seen = self.frame();
            assert!(
                Instant::now() < deadline,
                "still at {seen:?} instead of {expected:?}"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn wait_for_original(&self) {
        wait("the original position", || {
            capture(self.id) == Some(self.original)
        });
    }
}

impl Drop for TestWindow {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

fn wait(what: &str, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !condition() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// `index`-th of `count` equal columns of the primary monitor.
fn column(index: i32, count: i32) -> Rect {
    let area = Desktop
        .monitors()
        .into_iter()
        .find(|m| m.primary)
        .unwrap()
        .work_area;
    let edge = |index: i32| area.x + area.width * index / count;
    Rect::from_edges(edge(index), area.y, edge(index + 1), area.bottom())
}

/// For tests that need the focus. Windows denies it to new windows while
/// somebody uses the computer, but not to the shortcuts of the engine.
const FOCUS_KEYS: &str = "[keyboard]\nenabled = true\n[keyboard.bindings]\n\
     f20 = \"focus right\"\nf21 = \"focus left\"\nf22 = \"maximize\"\nf23 = \"close\"\n";

fn take_focus(window: &TestWindow) {
    wait("the focus", || {
        for key in ["f20", "f21"] {
            if Desktop.foreground() == Some(window.id) {
                return true;
            }
            assert!(press(key));
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    });
}

fn tiling(engine: &Engine<'_>, enabled: bool) {
    assert_eq!(engine.ask(Request::Tiling { enabled }), Response::Done);
}

/// Waits until the two windows share the screen, in either order, and returns
/// them from left to right.
fn side_by_side<'a>(a: &'a TestWindow, b: &'a TestWindow) -> [&'a TestWindow; 2] {
    let (left, right) = (column(0, 2), column(1, 2));
    wait("two columns", || {
        let frames = (a.frame(), b.frame());
        frames == (left, right) || frames == (right, left)
    });
    if a.frame() == left { [a, b] } else { [b, a] }
}

#[test]
fn nothing_moves_until_asked_and_everything_returns() {
    let (_guard, home) = setup("");
    let (a, b) = (TestWindow::open(), TestWindow::open());
    let engine = home.start();
    assert!(!engine.status().tiling);
    assert_eq!(capture(a.id), Some(a.original));

    tiling(&engine, true);
    side_by_side(&a, &b);
    tiling(&engine, false);
    a.wait_for_original();
    b.wait_for_original();

    tiling(&engine, true);
    side_by_side(&a, &b);
    assert_eq!(engine.ask(Request::Pause), Response::Done);
    a.wait_for_original();
    assert_eq!(engine.ask(Request::Resume), Response::Done);
    side_by_side(&a, &b);

    engine.stop();
    a.wait_for_original();
    b.wait_for_original();
    assert!(!home.0.join("windows.toml").exists());
}

#[test]
fn windows_return_after_the_engine_is_killed() {
    let (_guard, home) = setup("");
    let (a, b) = (TestWindow::open(), TestWindow::open());
    let engine = home.start();
    tiling(&engine, true);
    side_by_side(&a, &b);
    engine.crash();
    side_by_side(&a, &b);

    let engine = home.start();
    a.wait_for_original();
    b.wait_for_original();
    engine.stop();
}

#[test]
fn the_layout_follows_windows_as_they_come_and_go() {
    let (_guard, home) = setup("enabled = true");
    let engine = home.start();
    let a = TestWindow::open();
    a.wait_for_frame(column(0, 1));
    let mut b = TestWindow::open();
    b.wait_for_frame(column(1, 2));
    a.wait_for_frame(column(0, 2));

    b.command("minimize");
    a.wait_for_frame(column(0, 1));
    b.command("show");
    a.wait_for_frame(column(0, 2));
    b.wait_for_frame(column(1, 2));

    assert_eq!(
        engine.ask(Request::SetLayout {
            name: "monocle".into(),
            everywhere: true
        }),
        Response::Done
    );
    a.wait_for_frame(column(0, 1));
    b.wait_for_frame(column(0, 1));

    b.command("close");
    assert_eq!(
        engine.ask(Request::SetLayout {
            name: "columns".into(),
            everywhere: true
        }),
        Response::Done
    );
    a.wait_for_frame(column(0, 1));
    assert!(matches!(
        engine.ask(Request::SetLayout {
            name: "spiral".into(),
            everywhere: true
        }),
        Response::Error { .. }
    ));
    engine.stop();
}

#[test]
fn an_application_that_stopped_responding_does_not_stop_the_rest() {
    let (_guard, home) = setup("");
    let (mut hung, healthy) = (TestWindow::open(), TestWindow::open());
    hung.command("hang");
    std::thread::sleep(Duration::from_millis(200)); // it cannot tell us it has hung
    let engine = home.start();
    let started = Instant::now();
    tiling(&engine, true);
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "{:?}",
        started.elapsed()
    );
    wait("the healthy window", || {
        healthy.frame() == column(0, 2) || healthy.frame() == column(1, 2)
    });
    let started = Instant::now();
    engine.stop();
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "{:?}",
        started.elapsed()
    );
    healthy.wait_for_original();
}

/// Maximizing and focusing take the foreground for a moment, so this one runs
/// only on request: `cargo test -- --ignored`.
#[test]
#[ignore = "takes the focus"]
fn maximized_windows_are_tiled_and_maximized_again_and_focus_moves() {
    let (_guard, home) = setup(FOCUS_KEYS);
    let (mut a, b) = (TestWindow::open(), TestWindow::open());
    a.command("maximize");
    wait("maximizing", || Desktop.inspect(a.id).unwrap().maximized);
    let engine = home.start();

    tiling(&engine, true);
    let [left, right] = side_by_side(&a, &b);
    assert!(!Desktop.inspect(a.id).unwrap().maximized);

    let toward = |target: &TestWindow| {
        if target.id == right.id {
            Direction::Right
        } else {
            Direction::Left
        }
    };
    take_focus(&a);
    assert_eq!(
        engine.ask(Request::Move {
            direction: toward(&b)
        }),
        Response::Done
    );
    let order = if left.id == a.id { [&b, &a] } else { [&a, &b] };
    order[0].wait_for_frame(column(0, 2));
    order[1].wait_for_frame(column(1, 2));

    assert_eq!(engine.ask(Request::ToggleFloating), Response::Done);
    b.wait_for_frame(column(0, 1));
    wait("maximizing again", || {
        Desktop.inspect(a.id).unwrap().maximized
    });
    engine.stop();
    b.wait_for_original();
    assert!(Desktop.inspect(a.id).unwrap().maximized);
}

#[test]
#[ignore = "takes the focus"]
fn maximizing_again_does_not_take_the_focus() {
    let (_guard, home) = setup(FOCUS_KEYS);
    let (mut a, b) = (TestWindow::open(), TestWindow::open());
    a.command("maximize");
    wait("maximizing", || Desktop.inspect(a.id).unwrap().maximized);
    let engine = home.start();
    tiling(&engine, true);
    let [left, _] = side_by_side(&a, &b);
    let direction = if left.id == a.id {
        Direction::Right
    } else {
        Direction::Left
    };
    take_focus(&a);
    assert_eq!(engine.ask(Request::Focus { direction }), Response::Done);
    wait("the focus", || Desktop.foreground() == Some(b.id));

    tiling(&engine, false);
    wait("maximizing again", || {
        Desktop.inspect(a.id).is_some_and(|window| window.maximized)
    });
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(Desktop.foreground(), Some(b.id));
    engine.stop();
}

#[test]
fn a_window_with_a_large_minimum_does_not_overlap_its_neighbour() {
    let (_guard, home) = setup("");
    let area = column(0, 1);
    let minimum = area.width * 3 / 4;
    let a = TestWindow::open_with(&[&minimum.to_string(), "200"]);
    let b = TestWindow::open();
    let engine = home.start();
    tiling(&engine, true);
    wait("the wide window", || {
        a.frame().width >= minimum - 40 && b.frame().width < area.width / 2
    });
    wait("an exact fit", || {
        let (a, b) = (a.frame(), b.frame());
        a.right() == b.x || b.right() == a.x
    });
    assert_eq!(a.frame().width + b.frame().width, area.width);
    engine.stop();
    a.wait_for_original();
    b.wait_for_original();
}

#[test]
fn dragging_resizes_and_swaps() {
    let (_guard, home) = setup("");
    let (mut a, mut b) = (TestWindow::open(), TestWindow::open());
    let engine = home.start();
    tiling(&engine, true);
    if side_by_side(&a, &b)[0].id != a.id {
        std::mem::swap(&mut a, &mut b);
    }
    let area = column(0, 1);

    // The right edge of the left window moves 200 pixels.
    let Rect {
        x,
        y,
        width,
        height,
    } = a.frame();
    a.command(&format!("drag {x} {y} {} {height}", width + 200));
    wait("the neighbour to shrink", || b.frame().width < width - 150);
    wait("an exact fit", || a.frame().right() == b.frame().x);
    assert_eq!(a.frame().width + b.frame().width, area.width);

    // Dropped on the other one, at its current size.
    let outer = capture(a.id).unwrap().bounds;
    a.command(&format!(
        "drag {} {} {} {}",
        outer.x + width,
        outer.y,
        outer.width,
        outer.height
    ));
    wait("the swap", || {
        b.frame().x == area.x && b.frame().right() == a.frame().x
    });
    engine.stop();
    a.wait_for_original();
    b.wait_for_original();
}

#[test]
fn a_monitor_can_have_its_own_layout() {
    let primary = Desktop
        .monitors()
        .into_iter()
        .find(|monitor| monitor.primary)
        .unwrap();
    let (_guard, home) = setup(&format!("[tiling.monitors]\n'{}' = \"rows\"", primary.name));
    let (a, b) = (TestWindow::open(), TestWindow::open());
    let engine = home.start();
    tiling(&engine, true);
    let area = column(0, 1);
    wait("two rows", || {
        let (a, b) = (a.frame(), b.frame());
        a.width == area.width && b.width == area.width && a.height + b.height == area.height
    });
    engine.stop();
}

#[test]
fn full_screen_windows_are_left_alone() {
    let (_guard, home) = setup("");
    let (mut a, b) = (TestWindow::open(), TestWindow::open());
    let engine = home.start();
    tiling(&engine, true);
    side_by_side(&a, &b);
    a.command("fullscreen");
    wait("full screen", || Desktop.inspect(a.id).unwrap().fullscreen);
    let whole = a.frame();
    // Anything that makes the engine plan again.
    let c = TestWindow::open();
    wait("the others to share the screen", || {
        let (b, c) = (b.frame(), c.frame());
        b.width == c.width && b.width + c.width == column(0, 1).width
    });
    assert_eq!(a.frame(), whole);
    engine.stop();
}

/// Windows protects the windows of an elevated program from the rest by
/// comparing integrity levels. An engine below the usual level meets the same
/// wall with ordinary windows, without asking anybody for elevation.
#[test]
fn windows_of_more_privileged_programs_are_left_alone() {
    let (_guard, home) = setup("enabled = true");
    let program = home.0.join("rheo.exe");
    std::fs::copy(env!("CARGO_BIN_EXE_rheo"), &program).unwrap();
    for (path, level) in [(&home.0, "(OI)(CI)L"), (&program, "L")] {
        let mut icacls = Command::new("icacls");
        icacls
            .arg(path)
            .args(["/setintegritylevel", level])
            .stdout(Stdio::null());
        assert!(icacls.status().unwrap().success());
    }
    let window = TestWindow::open();
    let before = window.frame();
    let engine = home.start_program(&program);
    let disposition = || match engine.ask(Request::Windows) {
        Response::Windows { windows } => windows
            .into_iter()
            .find(|seen| seen.process == "test_window.exe")
            .map(|seen| seen.disposition),
        other => panic!("unexpected answer: {other:?}"),
    };
    wait("the refusal", || {
        disposition().as_deref() == Some("ignore:access-denied")
    });
    assert!(engine.status().tiling);
    assert_eq!(window.frame(), before);
    engine.stop();
}

#[test]
#[ignore = "takes the focus"]
fn shortcuts_change_focus_maximize_and_close() {
    let (_guard, home) = setup(FOCUS_KEYS);
    let (a, b) = (TestWindow::open(), TestWindow::open());
    let engine = home.start();
    tiling(&engine, true);
    let [left, right] = side_by_side(&a, &b);
    take_focus(left);
    press("f20");
    wait("the right one", || Desktop.foreground() == Some(right.id));
    press("f21");
    wait("the left one", || Desktop.foreground() == Some(left.id));

    press("f22");
    wait("maximizing", || Desktop.inspect(left.id).unwrap().maximized);
    press("f22");
    left.wait_for_frame(column(0, 2));
    assert!(!Desktop.inspect(left.id).unwrap().maximized);

    press("f23");
    wait("closing", || Desktop.inspect(left.id).is_none());
    right.wait_for_frame(column(0, 1));
    engine.stop();
}
