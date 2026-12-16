//! Observes a real window owned by another process. Needs an interactive
//! desktop; the window is small, harmless and never takes the focus.

#![allow(clippy::unwrap_used)]

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use rheo_core::{Disposition, Platform, PlatformEvent, Rect, Rules, WindowId};
use rheo_windows::{
    Desktop, EventSource, SourceEvent, default_browser, enable_dpi_awareness, place,
};

struct Helper(Child, WindowId);

impl Helper {
    /// Starts `examples/test_window.rs`, which `cargo test` builds.
    fn start() -> Self {
        // The folder of this test depends on the version of cargo.
        let test = std::env::current_exe().unwrap();
        let example = |folder: &std::path::Path| folder.join("examples/test_window.exe");
        let mut folders = test.ancestors().map(example);
        let program = folders.find(|program| program.exists()).unwrap();
        let mut child = Command::new(program)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        Self(child, WindowId(line.trim().parse().unwrap()))
    }

    fn command(&mut self, command: &str) {
        writeln!(self.0.stdin.as_mut().unwrap(), "{command}").unwrap();
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn wait_for(events: &mpsc::Receiver<SourceEvent>, id: WindowId) {
    let wanted = SourceEvent::Platform(PlatformEvent::WindowChanged(id));
    let deadline = Instant::now() + Duration::from_secs(10);
    while events
        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .unwrap()
        != wanted
    {}
}

#[test]
fn follows_the_life_of_a_window() {
    let _ = enable_dpi_awareness();
    let (sender, events) = mpsc::channel();
    let source = EventSource::start(move |event| {
        let _ = sender.send(event);
    })
    .unwrap();

    let mut helper = Helper::start();
    let id = helper.1;
    assert_eq!(Desktop.inspect(id), None, "hidden windows are not reported");

    helper.command("show");
    wait_for(&events, id);
    let window = Desktop.inspect(id).unwrap();
    assert_eq!(window.class, "RheoTestWindow");
    assert_eq!(window.pid, helper.0.id());
    assert!(window.process.ends_with(".exe"), "{}", window.process);
    assert_eq!(Rules::default().classify(&window), Disposition::Tile);
    assert!(Desktop.windows().iter().any(|w| w.id == id));
    assert!(Desktop.monitors().iter().any(|m| m.id == window.monitor));

    helper.command("close");
    wait_for(&events, id);
    let deadline = Instant::now() + Duration::from_secs(5);
    while Desktop.inspect(id).is_some() {
        assert!(Instant::now() < deadline, "the window is still reported");
    }

    drop(source);
    assert_eq!(events.iter().last(), Some(SourceEvent::Stopped));
}

#[test]
fn monitors_are_consistent() {
    let _ = enable_dpi_awareness();
    let monitors = Desktop.monitors();
    assert_eq!(monitors.iter().filter(|m| m.primary).count(), 1);
    for monitor in monitors {
        assert!(!monitor.bounds.is_empty() && !monitor.work_area.is_empty());
        assert!(monitor.work_area.width <= monitor.bounds.width);
        assert!(monitor.dpi >= 96 && monitor.name.starts_with(r"\\.\DISPLAY"));
    }
}

/// The invisible borders are measured while earlier moves are on their way.
#[test]
fn moves_in_quick_succession_end_in_the_right_place() {
    let _ = enable_dpi_awareness();
    let mut helper = Helper::start();
    helper.command("show");
    let visible = Instant::now() + Duration::from_secs(5);
    while Desktop.inspect(helper.1).is_none() {
        assert!(Instant::now() < visible, "the window did not show");
        std::thread::sleep(Duration::from_millis(5));
    }
    let area = Desktop.monitors()[0].work_area;
    let frame = |size: i32| Rect::from_edges(area.x, area.y, area.x + size, area.y + size);
    // Large steps and small ones, which are harder to tell from a border. They
    // fit in a small screen, such as the one of CI.
    for (one, other) in [(300, 600), (600, 610)] {
        for round in 0..150 {
            place(helper.1, frame(one)).unwrap();
            std::thread::sleep(Duration::from_micros(round * 10));
            place(helper.1, frame(other)).unwrap();
            let deadline = Instant::now() + Duration::from_secs(1);
            loop {
                let seen = Desktop.inspect(helper.1).unwrap().frame;
                if seen == frame(other) {
                    break;
                }
                assert!(
                    Instant::now() < deadline,
                    "round {round}: {seen:?}, not {other}"
                );
            }
        }
    }
}

#[test]
fn the_default_browser_is_a_program_that_exists() {
    let browser = default_browser().unwrap();
    assert!(std::path::Path::new(&browser).is_file(), "{browser}");
}
