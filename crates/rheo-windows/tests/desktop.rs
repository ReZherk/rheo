//! Observes a real window owned by another process. Needs an interactive
//! desktop; the window is small, harmless and never takes the focus.

#![allow(clippy::unwrap_used)]

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use rheo_core::{Disposition, Platform, PlatformEvent, Rules, WindowId};
use rheo_windows::{Desktop, EventSource, SourceEvent, enable_dpi_awareness};

struct Helper(Child, WindowId);

impl Helper {
    /// Starts `examples/test_window.rs`, which `cargo test` builds.
    fn start() -> Self {
        let tests = std::env::current_exe().unwrap();
        let target = tests.ancestors().nth(2).unwrap();
        let mut child = Command::new(target.join("examples/test_window.exe"))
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
