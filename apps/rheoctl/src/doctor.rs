use rheo_config::Paths;
use rheo_ipc::{Request, Response};
use rheo_recovery::{RunState, Source, load_config};
use rheo_windows::{is_elevated, os_build, running_processes};

use crate::{Failure, ask};

/// First Windows 11 build.
const WINDOWS_11: u32 = 22000;

/// Programs that also move windows and would fight with Rheo.
const RIVALS: [&str; 5] = [
    "glazewm.exe",
    "komorebi.exe",
    "powertoys.fancyzones.exe",
    "seelen-ui.exe",
    "workspacer.exe",
];

enum Check {
    Ok(String),
    Warn(String),
    Fail(String),
}

/// Prints every check. Fails if any of them does. Changes nothing except the
/// backup of a valid configuration.
pub(crate) fn run(paths: &Paths) -> Result<(), Failure> {
    let checks = [
        windows_version(),
        privileges(),
        rivals(),
        config(paths),
        engine(paths),
    ];
    let mut failed = false;
    for check in checks {
        match check {
            Check::Ok(message) => println!("[ ok ] {message}"),
            Check::Warn(message) => println!("[warn] {message}"),
            Check::Fail(message) => {
                println!("[fail] {message}");
                failed = true;
            }
        }
    }
    println!("\nConfiguration  {}", paths.config.display());
    println!("Log            {}", paths.log.display());
    if failed {
        Err(Failure::Other("some checks failed".into()))
    } else {
        Ok(())
    }
}

fn windows_version() -> Check {
    match os_build() {
        build if build >= WINDOWS_11 => Check::Ok(format!("Windows 11, build {build}")),
        build => Check::Fail(format!(
            "Windows build {build}; Rheo needs {WINDOWS_11} or later"
        )),
    }
}

fn privileges() -> Check {
    match is_elevated() {
        Ok(false) => Check::Ok("Running without administrator privileges".into()),
        Ok(true) => Check::Warn("This console is elevated; Rheo does not need it".into()),
        Err(error) => Check::Warn(format!("Cannot read the privilege level: {error}")),
    }
}

fn rivals() -> Check {
    let running = match running_processes() {
        Ok(running) => running,
        Err(error) => return Check::Warn(format!("Cannot list processes: {error}")),
    };
    let found: Vec<_> = running
        .into_iter()
        .filter(|name| RIVALS.contains(&name.to_lowercase().as_str()))
        .collect();
    if found.is_empty() {
        Check::Ok("No other window manager is running".into())
    } else {
        Check::Warn(format!(
            "These programs also manage windows: {}",
            found.join(", ")
        ))
    }
}

fn config(paths: &Paths) -> Check {
    let loaded = load_config(paths);
    match loaded.problem {
        Some(problem) => Check::Fail(format!("{problem}\n       Fix it or run `rheoctl recover`")),
        None if loaded.source == Source::File => Check::Ok("Configuration file is valid".into()),
        None => Check::Ok("No configuration file; using defaults".into()),
    }
}

fn engine(paths: &Paths) -> Check {
    match ask(paths, &Request::Status) {
        Ok(Response::Status(status)) if status.safe_mode => {
            Check::Warn("The engine is running in safe mode".into())
        }
        Ok(_) => Check::Ok("The engine is running and responds".into()),
        Err(Failure::NotResponding) => Check::Fail(
            "The engine does not respond. End the rheo.exe process and run `rheoctl recover`"
                .into(),
        ),
        Err(Failure::Other(message)) => Check::Fail(message),
        Err(Failure::NotRunning) => {
            let last = RunState::read(&paths.journal);
            if last.needs_safe_mode() {
                Check::Warn(format!(
                    "The engine failed {} times in a row and will start in safe mode\n       \
                     Run `rheoctl recover` to start normally",
                    last.failed_runs
                ))
            } else if last.running {
                Check::Warn("The engine is not running; its last run did not end cleanly".into())
            } else {
                Check::Ok("The engine is not running; no failed runs on record".into())
            }
        }
    }
}
