//! Behaviour of `rheoctl` when there is no engine, which is when it matters most.

#![allow(clippy::unwrap_used)]

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use rheo_core::{Platform, Rect, WindowId};
use rheo_recovery::WindowJournal;
use rheo_windows::{Desktop, capture, place};

struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("rheoctl-{name}-{}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn run(&self, arguments: &[&str]) -> (Option<i32>, String) {
        let output = Command::new(env!("CARGO_BIN_EXE_rheoctl"))
            .args(arguments)
            .env("RHEO_HOME", &self.0)
            .output()
            .unwrap();
        let text = [output.stdout, output.stderr].concat();
        (output.status.code(), String::from_utf8(text).unwrap())
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn exit_codes_distinguish_usage_errors_from_a_stopped_engine() {
    let home = Home::new("codes");
    assert_eq!(home.run(&["status"]).0, Some(3));
    assert_eq!(home.run(&[]).0, Some(2));
    assert_eq!(home.run(&["status", "extra"]).0, Some(2));
    assert_eq!(home.run(&["--help"]).0, Some(0));
}

#[test]
fn doctor_finds_a_broken_configuration_and_recover_fixes_it() {
    let home = Home::new("recover");
    fs::write(home.0.join("config.toml"), "broken").unwrap();
    fs::write(
        home.0.join("journal.toml"),
        "failed_runs = 3\nrunning = true",
    )
    .unwrap();

    let (code, report) = home.run(&["doctor"]);
    assert_eq!(code, Some(1), "{report}");
    assert!(
        report.contains("[fail]") && report.contains("safe mode"),
        "{report}"
    );

    assert_eq!(home.run(&["recover"]).0, Some(0));
    assert!(home.0.join("config.invalid-1.toml").exists());

    let (code, report) = home.run(&["doctor"]);
    assert_eq!(code, Some(0), "{report}");
    let (code, report) = home.run(&["recover"]);
    assert_eq!((code, report.trim()), (Some(0), "Nothing to repair"));
}

#[test]
fn recover_returns_windows_left_by_a_crashed_engine() {
    let home = Home::new("windows");
    rheo_windows::enable_dpi_awareness().unwrap();
    let program = PathBuf::from(env!("CARGO_BIN_EXE_rheoctl"));
    let program = program.with_file_name("examples").join("test_window.exe");
    let mut helper = Command::new(program)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(helper.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let id = WindowId(line.trim().parse().unwrap());

    // What the engine does before dying.
    let original = capture(id).unwrap();
    let (mut journal, _) = WindowJournal::open(&home.0.join("windows.toml"));
    journal.record([original]).unwrap();
    journal.record_hidden([original.window]).unwrap();
    place(id, Rect::from_edges(0, 0, 900, 700)).unwrap();
    let wait_until = |restored: bool| {
        let deadline = Instant::now() + Duration::from_secs(5);
        while (capture(id) == Some(original)) != restored {
            assert!(Instant::now() < deadline, "{:?}", capture(id));
        }
    };
    wait_until(false);

    assert!(Desktop.inspect(id).is_none());
    let (code, report) = home.run(&["recover"]);
    assert_eq!(code, Some(0), "{report}");
    let deadline = Instant::now() + Duration::from_secs(5);
    wait_until(true);
    // The helper starts hidden, as if the engine had hidden it.
    while Desktop.inspect(id).is_none() {
        assert!(Instant::now() < deadline, "still hidden");
    }
    assert_eq!(home.run(&["recover"]).1.trim(), "Nothing to repair");
    helper.kill().unwrap();
    helper.wait().unwrap();
}
