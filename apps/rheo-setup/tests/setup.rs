//! The real installer, with everything that it touches in a folder of its own
//! and in a key of the registry that nobody looks at.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::fs;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use rheo_ipc::{Request, Response, Status, decode, encode};
use rheo_setup::package::{FILES, pack};
use rheo_windows::{Autostart, call, pipe_name, registry_root, registry_text, remove_registry_key};

const VERSION: &str = env!("CARGO_PKG_VERSION");

struct Home(PathBuf);

impl Home {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let unique = NEXT.fetch_add(1, Ordering::Relaxed);
        // With a space, as many names of users have.
        let name = format!("rheo setup-{}-{unique}", std::process::id());
        let home = Self(std::env::temp_dir().join(name));
        fs::create_dir_all(&home.0).unwrap();
        fs::write(
            home.0.join("config.toml"),
            "[windows]\nonly_processes = [\"test_window.exe\"] # mine\n",
        )
        .unwrap();
        home
    }

    fn folder(&self) -> PathBuf {
        self.0.join("programs").join("Rheo")
    }

    fn has_config(&self) -> bool {
        self.0.join("config.toml").exists()
    }

    fn uninstall_key(&self) -> String {
        format!(r"{}\Uninstall\Rheo", registry_root(Some(&self.0)))
    }

    /// Runs a program with everything in this folder. Returns whether it went
    /// well.
    fn run(&self, program: &Path, arguments: &[&str]) -> bool {
        let mut command = Command::new(program);
        command
            .env("RHEO_HOME", &self.0)
            .args(arguments)
            .stdin(Stdio::null())
            .stderr(Stdio::null());
        command.status().unwrap().success()
    }

    /// An installer with another engine, if given.
    fn installer(&self, engine: Option<&Path>) -> PathBuf {
        let built = |name: &str| built(name).unwrap_or_else(|| panic!("run `cargo build`: {name}"));
        let files = FILES.map(|name| {
            let contents = match (name, engine) {
                ("rheo.ico", _) => vec![0],
                ("rheo.exe", Some(engine)) => fs::read(engine).unwrap(),
                _ => fs::read(built(name)).unwrap(),
            };
            (name, contents)
        });
        let setup = fs::read(env!("CARGO_BIN_EXE_rheo-setup")).unwrap();
        let installer = self.0.join("installer.exe");
        fs::write(&installer, pack(&setup, &files)).unwrap();
        installer
    }

    fn status(&self) -> Option<Status> {
        let line = encode(&Request::Status).unwrap();
        let answer = call(&pipe_name(Some(&self.0)), &line, Duration::from_secs(5)).ok()?;
        match decode(&answer).unwrap() {
            Response::Status(status) => Some(*status),
            other => panic!("unexpected answer: {other:?}"),
        }
    }

    fn files(&self) -> Vec<String> {
        let Ok(entries) = fs::read_dir(self.folder()) else {
            return Vec::new();
        };
        let names = entries.map(|entry| entry.unwrap().file_name());
        let mut names: Vec<String> = names.map(|n| n.into_string().unwrap()).collect();
        names.sort();
        names
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let line = encode(&Request::Stop).unwrap();
        let pipe = pipe_name(Some(&self.0));
        if call(&pipe, &line, Duration::from_secs(5)).is_ok() {
            std::thread::sleep(Duration::from_millis(500));
        }
        let _ = remove_registry_key(&registry_root(Some(&self.0)));
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A program of the workspace.
fn built(name: &str) -> Option<PathBuf> {
    let path = Path::new(env!("CARGO_BIN_EXE_rheo-setup")).with_file_name(name);
    path.exists().then_some(path)
}

fn wait(what: &str, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !condition() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

const ALL: [&str; 6] = [
    "rheo-setup.exe",
    "rheo-ui.exe",
    "rheo-watchdog.exe",
    "rheo.exe",
    "rheo.ico",
    "rheoctl.exe",
];

#[test]
fn it_installs_updates_and_leaves_no_trace() {
    let home = Home::new();
    let installer = home.installer(None);
    assert!(home.run(&installer, &["--quiet"]));
    assert_eq!(home.files(), ALL);
    assert!(home.0.join("menu").join("Rheo.lnk").exists());
    let key = home.uninstall_key();
    let text = |name| registry_text(&key, name);
    assert_eq!(text("DisplayVersion").as_deref(), Some(VERSION));
    // Nobody asked for it to run.
    assert!(home.status().is_none());
    let engine = home.folder().join("rheo.exe");
    let autostart = Autostart::new(&engine, Some(&home.0));
    assert!(!autostart.is_on());

    let mut running = Command::new(&engine);
    let mut running = running.env("RHEO_HOME", &home.0).spawn().unwrap();
    wait("the engine", || home.status().is_some());
    assert!(home.run(&home.folder().join("rheoctl.exe"), &["autostart", "on"]));
    assert!(autostart.is_on());
    // An update replaces it while it runs, and leaves it as it was.
    assert!(home.run(&installer, &["--quiet"]));
    assert!(running.wait().unwrap().success());
    assert_ne!(home.status().unwrap().pid, running.id());
    assert_eq!(home.files(), ALL);
    assert!(autostart.is_on() && home.has_config());

    // Somebody may be looking at the file for a while, as whoever reads the last
    // message of the uninstaller does.
    let reader = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(home.folder().join("rheo-setup.exe"))
        .unwrap();
    // As Windows does.
    let setup = home.folder().join("rheo-setup.exe");
    let order = text("QuietUninstallString").unwrap();
    assert_eq!(
        order,
        format!("\"{}\" --uninstall --quiet", setup.display())
    );
    assert!(home.run(&setup, &["--uninstall", "--quiet"]));
    assert!(home.status().is_none());
    assert!(!autostart.is_on());
    assert_eq!(text("DisplayName"), None);
    assert!(!home.0.join("menu").join("Rheo.lnk").exists());
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(home.files(), ["rheo-setup.exe"]);
    drop(reader);
    wait("the folder to go", || !home.folder().exists());
    // Unless asked otherwise.
    assert!(home.has_config());
}

#[test]
fn an_update_that_does_not_work_returns_to_the_previous_version() {
    let home = Home::new();
    let good = home.installer(None);
    assert!(home.run(&good, &["--quiet"]));
    let engine = home.folder().join("rheo.exe");
    let contents = fs::read(&engine).unwrap();
    let mut running = Command::new(&engine);
    let mut running = running.env("RHEO_HOME", &home.0).spawn().unwrap();
    wait("the engine", || home.status().is_some());
    let before = home.status().unwrap().pid;

    // It is not even Rheo, so the one in use goes on.
    let other = home.installer(Some(&built("rheoctl.exe").unwrap()));
    assert!(!home.run(&other, &["--quiet"]));
    assert_eq!(home.status().unwrap().pid, before);
    assert_eq!(home.files(), ALL);

    // It says that it is, but it does not work.
    let broken = built("examples").unwrap().join("broken_engine.exe");
    let broken = home.installer(Some(&broken));
    assert!(!home.run(&broken, &["--quiet"]));
    wait("the previous one", || home.status().is_some());
    assert!(running.wait().unwrap().success());
    assert_ne!(home.status().unwrap().pid, before);
    assert_eq!(home.files(), ALL);
    assert_eq!(fs::read(&engine).unwrap(), contents);

    // It starts, but it never answers.
    let hung = built("examples").unwrap().join("hung_engine.exe");
    let hung = home.installer(Some(&hung));
    assert!(!home.run(&hung, &["--quiet"]));
    wait("the previous one", || home.status().is_some());
    assert_eq!(home.files(), ALL);
    assert_eq!(fs::read(&engine).unwrap(), contents);

    // Somebody else's file stays, and so does its folder.
    fs::write(home.folder().join("notes.txt"), "mine").unwrap();
    let setup = home.folder().join("rheo-setup.exe");
    assert!(home.run(&setup, &["--uninstall", "--forget", "--quiet"]));
    wait("the programs to go", || home.files() == ["notes.txt"]);
    assert!(!home.has_config());
    for file in ["journal.toml", "config.last-good.toml", "logs"] {
        assert!(!home.0.join(file).exists(), "{file}");
    }
}

#[test]
fn a_damaged_installer_changes_nothing() {
    let home = Home::new();
    let installer = home.installer(None);
    let whole = fs::read(&installer).unwrap();
    fs::write(&installer, &whole[..whole.len() - 1000]).unwrap();
    assert!(!home.run(&installer, &["--quiet"]));
    assert!(!home.folder().exists());
    assert_eq!(registry_text(&home.uninstall_key(), "DisplayName"), None);
    assert!(!home.run(&installer, &["--wrong"]));
}
