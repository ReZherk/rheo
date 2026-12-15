//! Ordinary windows of another process, for the engine to act on.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use rheo_core::{OriginalWindow, Platform, Rect, WindowId};
use rheo_ipc::{Request, Response};
use rheo_windows::{Desktop, capture, enable_dpi_awareness};

use super::{Engine, Home, press};

/// Engines of different tests would fight over each other's windows.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

pub fn setup(tiling: &str) -> (MutexGuard<'static, ()>, Home) {
    let guard = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let _ = enable_dpi_awareness();
    let home = Home::new();
    home.write_config(&format!(
        "[windows]\nonly_processes = [\"test_window.exe\"]\n\
         [tiling]\nlayout = \"columns\"\ngap = 0\n{tiling}"
    ));
    (guard, home)
}

pub struct TestWindow {
    pub process: Child,
    pub id: WindowId,
    pub original: OriginalWindow,
}

impl TestWindow {
    pub fn open() -> Self {
        Self::open_with(&[])
    }

    pub fn open_with(arguments: &[&str]) -> Self {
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

    pub fn command(&mut self, command: &str) {
        writeln!(self.process.stdin.as_mut().unwrap(), "{command}").unwrap();
    }

    pub fn frame(&self) -> Rect {
        Desktop.inspect(self.id).unwrap().frame
    }

    #[track_caller]
    pub fn wait_for_frame(&self, expected: Rect) {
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

    pub fn wait_for_original(&self) {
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

pub fn wait(what: &str, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !condition() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// `index`-th of `count` equal columns of the primary monitor.
pub fn column(index: i32, count: i32) -> Rect {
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
pub const FOCUS_KEYS: &str = "[keyboard]\nenabled = true\n[keyboard.bindings]\n\
     f20 = \"focus right\"\nf21 = \"focus left\"\nf22 = \"maximize\"\nf23 = \"close\"\n";

pub fn take_focus(window: &TestWindow) {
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

pub fn tiling(engine: &Engine<'_>, enabled: bool) {
    assert_eq!(engine.ask(Request::Tiling { enabled }), Response::Done);
}

/// Waits until the two windows share the screen, in either order, and returns
/// them from left to right.
pub fn side_by_side<'a>(a: &'a TestWindow, b: &'a TestWindow) -> [&'a TestWindow; 2] {
    let (left, right) = (column(0, 2), column(1, 2));
    wait("two columns", || {
        let frames = (a.frame(), b.frame());
        frames == (left, right) || frames == (right, left)
    });
    if a.frame() == left { [a, b] } else { [b, a] }
}
