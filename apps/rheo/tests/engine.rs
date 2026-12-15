//! Runs the real engine in an isolated home.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::fs;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use rheo_ipc::{Request, Response, Status, decode, encode};
use rheo_windows::{call, pipe_name};

struct Home(PathBuf);

impl Home {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let unique = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("rheo-e2e-{}-{unique}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rheo"));
        command.env("RHEO_HOME", &self.0).stderr(Stdio::null());
        command
    }

    fn start(&self) -> Engine<'_> {
        let engine = Engine {
            home: self,
            process: self.command().spawn().unwrap(),
        };
        let deadline = Instant::now() + Duration::from_secs(10);
        while engine.try_ask(&encode(&Request::Status).unwrap()).is_err() {
            assert!(Instant::now() < deadline, "the engine did not start");
            std::thread::sleep(Duration::from_millis(10));
        }
        engine
    }

    fn write_config(&self, text: &str) {
        fs::write(self.0.join("config.toml"), text).unwrap();
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Engine<'a> {
    home: &'a Home,
    process: Child,
}

impl Engine<'_> {
    fn try_ask(&self, line: &[u8]) -> std::io::Result<Vec<u8>> {
        call(&pipe_name(Some(&self.home.0)), line, Duration::from_secs(5))
    }

    fn ask(&self, request: Request) -> Response {
        decode(&self.try_ask(&encode(&request).unwrap()).unwrap()).unwrap()
    }

    fn status(&self) -> Status {
        match self.ask(Request::Status) {
            Response::Status(status) => status,
            other => panic!("unexpected answer: {other:?}"),
        }
    }

    fn stop(mut self) {
        assert_eq!(self.ask(Request::Stop), Response::Done);
        assert!(self.process.wait().unwrap().success());
    }

    fn crash(mut self) {
        self.process.kill().unwrap();
        self.process.wait().unwrap();
    }
}

impl Drop for Engine<'_> {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

#[test]
fn starts_without_configuration_answers_and_stops_cleanly() {
    let home = Home::new();
    let engine = home.start();
    let status = engine.status();
    assert_eq!(
        (status.mode.as_str(), status.safe_mode),
        ("compatible", false)
    );
    assert!(status.monitors >= 1);
    assert_eq!(status.config_problem, None);

    assert_eq!(engine.ask(Request::Pause), Response::Done);
    assert_eq!(engine.status().mode, "paused");
    assert_eq!(engine.ask(Request::Resume), Response::Done);
    assert_eq!(engine.status().mode, "compatible");
    assert!(matches!(
        engine.ask(Request::Windows),
        Response::Windows { .. }
    ));

    let garbage = engine.try_ask(b"not json\n").unwrap();
    assert!(matches!(decode(&garbage).unwrap(), Response::Error { .. }));

    engine.stop();
    let journal = fs::read_to_string(home.0.join("journal.toml")).unwrap();
    assert!(journal.contains("running = false"), "{journal}");
}

#[test]
fn a_second_engine_refuses_to_start_and_leaves_the_first_alone() {
    let home = Home::new();
    let engine = home.start();
    let journal = fs::read_to_string(home.0.join("journal.toml")).unwrap();
    assert_eq!(home.command().status().unwrap().code(), Some(1));
    assert_eq!(
        fs::read_to_string(home.0.join("journal.toml")).unwrap(),
        journal
    );
    engine.stop();
}

#[test]
fn a_broken_configuration_never_prevents_starting_or_replaces_a_good_one() {
    let home = Home::new();
    home.write_config("nonsense");
    let engine = home.start();
    assert!(
        engine
            .status()
            .config_problem
            .unwrap()
            .contains("config.toml")
    );

    home.write_config("[windows]\nignore_classes = [\"X\"]");
    assert_eq!(engine.ask(Request::Reload), Response::Done);
    assert_eq!(engine.status().config_problem, None);

    home.write_config("[windows]\nignore_clases = []");
    assert!(matches!(
        engine.ask(Request::Reload),
        Response::Error { .. }
    ));
    assert!(
        engine
            .status()
            .config_problem
            .unwrap()
            .contains("ignore_clases")
    );
    engine.stop();
}

#[test]
fn repeated_crashes_start_safe_mode_and_a_clean_stop_ends_it() {
    let home = Home::new();
    for _ in 0..3 {
        let engine = home.start();
        assert!(!engine.status().safe_mode);
        engine.crash();
    }
    let engine = home.start();
    let status = engine.status();
    assert_eq!((status.mode.as_str(), status.safe_mode), ("paused", true));
    engine.stop();
    let engine = home.start();
    assert!(!engine.status().safe_mode);
    engine.stop();
}
