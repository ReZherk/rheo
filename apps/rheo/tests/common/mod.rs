//! Runs the real engine in an isolated home.

#![allow(
    dead_code,
    unreachable_pub,
    missing_docs,
    clippy::unwrap_used,
    clippy::panic
)]

pub mod windows;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use rheo_ipc::{Request, Response, Status, decode, encode};
use rheo_windows::{call, pipe_name};

pub struct Home(pub PathBuf);

impl Home {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let unique = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("rheo-e2e-{}-{unique}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    pub fn command(&self) -> Command {
        self.command_for(Path::new(env!("CARGO_BIN_EXE_rheo")))
    }

    fn command_for(&self, program: &Path) -> Command {
        let mut command = Command::new(program);
        command.env("RHEO_HOME", &self.0).stderr(Stdio::null());
        command
    }

    pub fn start(&self) -> Engine<'_> {
        self.start_program(Path::new(env!("CARGO_BIN_EXE_rheo")))
    }

    /// Runs a copy of the engine.
    pub fn start_program(&self, program: &Path) -> Engine<'_> {
        let engine = Engine {
            home: self,
            process: self.command_for(program).spawn().unwrap(),
        };
        let deadline = Instant::now() + Duration::from_secs(10);
        while engine.try_ask(&encode(&Request::Status).unwrap()).is_err() {
            assert!(Instant::now() < deadline, "the engine did not start");
            std::thread::sleep(Duration::from_millis(10));
        }
        engine
    }

    pub fn write_config(&self, text: &str) {
        fs::write(self.0.join("config.toml"), text).unwrap();
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub struct Engine<'a> {
    pub home: &'a Home,
    pub process: Child,
}

impl Engine<'_> {
    pub fn try_ask(&self, line: &[u8]) -> std::io::Result<Vec<u8>> {
        call(&pipe_name(Some(&self.home.0)), line, Duration::from_secs(5))
    }

    pub fn ask(&self, request: Request) -> Response {
        decode(&self.try_ask(&encode(&request).unwrap()).unwrap()).unwrap()
    }

    pub fn status(&self) -> Status {
        match self.ask(Request::Status) {
            Response::Status(status) => *status,
            other => panic!("unexpected answer: {other:?}"),
        }
    }

    pub fn stop(mut self) {
        assert_eq!(self.ask(Request::Stop), Response::Done);
        assert!(self.process.wait().unwrap().success());
    }

    pub fn crash(mut self) {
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

/// Presses a shortcut. Returns whether somebody intercepted it.
pub fn press(chord: &str) -> bool {
    let engine = Path::new(env!("CARGO_BIN_EXE_rheo"));
    let program = engine.with_file_name("examples").join("press.exe");
    assert!(
        program.exists(),
        "run `cargo build -p rheo-windows --example press`"
    );
    let output = Command::new(program).arg(chord).output().unwrap();
    match String::from_utf8(output.stdout).unwrap().trim() {
        "hidden" => true,
        "seen" => false,
        other => panic!("unexpected output: {other:?}"),
    }
}

/// Copies the engine and its watchdog to `home`, to run below the usual
/// integrity level. Returns the engine.
pub fn low_integrity(home: &Home) -> PathBuf {
    let label = |path: &Path, level: &str| {
        let mut icacls = Command::new("icacls");
        icacls
            .arg(path)
            .args(["/setintegritylevel", level])
            .stdout(Stdio::null());
        assert!(icacls.status().unwrap().success());
    };
    label(&home.0, "(OI)(CI)L");
    for original in [
        env!("CARGO_BIN_EXE_rheo-watchdog"),
        env!("CARGO_BIN_EXE_rheo"),
    ] {
        let copy = home.0.join(Path::new(original).file_name().unwrap());
        fs::copy(original, &copy).unwrap();
        label(&copy, "L");
    }
    home.0.join("rheo.exe")
}
