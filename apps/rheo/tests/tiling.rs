//! The engine arranging real windows of another process. It is told to manage
//! only those, so it never touches the windows of whoever runs the tests.

#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::time::{Duration, Instant};

use common::windows::{
    FOCUS_KEYS, TestWindow, column, setup, side_by_side, take_focus, tiling, wait,
};
use common::{low_integrity, press};
use rheo_core::{Platform, Rect};
use rheo_ipc::{Direction, Request, Response};
use rheo_windows::{Desktop, capture};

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
fn a_window_closed_to_the_notification_area_stays_there() {
    let (_guard, home) = setup("");
    let mut window = TestWindow::open();
    window.command("maximize");
    wait("maximized", || capture(window.id).unwrap().maximized);
    let engine = home.start();
    tiling(&engine, true);
    window.wait_for_frame(column(0, 1));
    window.command("hide");
    wait("the window to hide", || {
        Desktop.inspect(window.id).is_none()
    });
    tiling(&engine, false);
    engine.stop();
    std::thread::sleep(Duration::from_millis(500));
    assert!(Desktop.inspect(window.id).is_none());
}

#[test]
fn turning_tiling_off_and_on_at_once_does_not_lose_the_original_place() {
    let (_guard, home) = setup("");
    let (a, b) = (TestWindow::open(), TestWindow::open());
    let engine = home.start();
    for _ in 0..5 {
        tiling(&engine, true);
        tiling(&engine, false);
    }
    a.wait_for_original();
    b.wait_for_original();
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
fn the_rest_make_room_while_a_window_is_held_and_it_joins_that_side() {
    let (_guard, home) = setup("");
    home.write_config(
        "[windows]\nonly_processes = [\"test_window.exe\"]\n[tiling]\ngap = 0\nlayout = \"master-stack\"",
    );
    let mut windows: Vec<TestWindow> = (0..4).map(|_| TestWindow::open()).collect();
    let engine = home.start();
    tiling(&engine, true);
    let (left, right) = (column(0, 2), column(1, 2));
    let count = |windows: &[TestWindow], side: Rect| {
        let frames = windows.iter().map(TestWindow::frame);
        frames
            .filter(|f| f.x == side.x && f.width == side.width)
            .count()
    };
    wait("one and three", || {
        count(&windows, left) == 1 && count(&windows, right) == 3
    });
    let position = windows.iter().position(|w| w.frame().x == right.x).unwrap();
    let mut held = windows.remove(position);
    let outer = capture(held.id).unwrap().bounds;
    let (width, height) = (outer.width, outer.height);
    let (x, y) = (left.x + 20, left.bottom() - height - 20);
    held.command("grab");
    // Several steps, as a mouse does.
    for step in [60, 30, 0] {
        held.command(&format!("slide {} {y} {width} {height}", x + step));
        std::thread::sleep(Duration::from_millis(50));
    }
    wait("the rest to make room", || {
        count(&windows, left) == 1
            && count(&windows, right) == 2
            && windows.iter().all(|w| w.frame().height == left.height / 2)
    });
    assert_ne!(held.frame().x, left.x, "still in the hand");
    held.command(&format!("drag {x} {y} {width} {height}"));
    held.wait_for_frame(Rect::from_edges(
        left.x,
        left.y + left.height / 2,
        left.right(),
        left.bottom(),
    ));
    engine.stop();
    held.wait_for_original();
}

/// Side by side they do not fit, and they refuse to shrink.
#[test]
fn windows_that_do_not_fit_in_a_line_never_cover_part_of_another() {
    let (_guard, home) = setup("");
    let area = column(0, 1);
    let (width, height) = (area.width * 2 / 5, area.height / 3);
    let size = [width.to_string(), height.to_string()];
    let open = || TestWindow::open_with(&[&size[0], &size[1]]);
    let windows = [open(), open(), open(), open()];
    let engine = home.start();
    tiling(&engine, true);
    wait("two lines of two", || {
        let mut frames: Vec<_> = windows
            .iter()
            .map(|window| window.frame())
            .map(|frame| (frame.x, frame.y, frame.width, frame.height))
            .collect();
        frames.sort_unstable();
        let (x, y, w, h) = (area.x, area.y, area.width / 2, area.height / 2);
        frames
            == [
                (x, y, w, h),
                (x, y + h, w, h),
                (x + w, y, w, h),
                (x + w, y + h, w, h),
            ]
    });
    engine.stop();
    windows.iter().for_each(TestWindow::wait_for_original);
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
    let program = low_integrity(&home);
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
    let status = engine.status();
    assert!(status.tiling);
    assert_eq!(status.out_of_reach, ["test_window.exe"]);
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
