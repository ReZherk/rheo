//! Command line client for the Rheo engine.

mod doctor;

use std::fs;
use std::io;
use std::process::ExitCode;
use std::time::Duration;

use rheo_config::Paths;
use rheo_ipc::{Direction, Monitor, Rect, Request, Resize, Response, Status, Window};
use rheo_recovery::{RunState, WindowJournal, repair_config};
use rheo_windows::{allow_focus_change, call, pipe_name, restore};

const USAGE: &str = "\
Usage: rheoctl <command>

Engine:
  status     Show what the engine is doing
  windows    List visible windows and how Rheo classifies them
  monitors   List connected monitors
  pause      Stop acting on the desktop
  resume     Resume after a pause
  reload     Apply changes to the configuration file
  stop       Return every window to its place and shut the engine down

Windows:
  tiling on|off                  Start or stop arranging windows
  layout list                    List the layouts
  layout set <name> [all]        Change the layout of this monitor, or of all
  focus left|right|up|down       Focus the next window in a direction
  move left|right|up|down        Move the focused window
  resize wider|narrower|taller|shorter|reset
                                 Change the size of the focused window
  float                          Take the focused window out of the layout,
                                 or put it back

With or without an engine:
  doctor     Check the system, the configuration and the last run
  recover    Repair a broken configuration, leave safe mode and return
             windows that a crashed engine left out of place
  --version  Print the version

Exit codes: 0 success, 1 failure, 2 wrong usage, 3 engine not running";

const TIMEOUT: Duration = Duration::from_secs(5);

/// Why a command did not succeed.
enum Failure {
    NotRunning,
    Other(String),
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self::Other(message)
    }
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let request = match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["status"] => Request::Status,
        ["windows"] => Request::Windows,
        ["monitors"] => Request::Monitors,
        ["pause"] => Request::Pause,
        ["resume"] => Request::Resume,
        ["reload"] => Request::Reload,
        ["stop"] => Request::Stop,
        ["tiling", "on"] => Request::Tiling { enabled: true },
        ["tiling", "off"] => Request::Tiling { enabled: false },
        ["layout", "list"] => Request::Layouts,
        ["layout", "set", name] => Request::SetLayout {
            name: name.into(),
            everywhere: false,
        },
        ["layout", "set", name, "all"] => Request::SetLayout {
            name: name.into(),
            everywhere: true,
        },
        ["resize", "wider"] => Request::Resize {
            change: Resize::Wider,
        },
        ["resize", "narrower"] => Request::Resize {
            change: Resize::Narrower,
        },
        ["resize", "taller"] => Request::Resize {
            change: Resize::Taller,
        },
        ["resize", "shorter"] => Request::Resize {
            change: Resize::Shorter,
        },
        ["resize", "reset"] => Request::ResetSizes,
        ["focus", "left"] => Request::Focus {
            direction: Direction::Left,
        },
        ["focus", "right"] => Request::Focus {
            direction: Direction::Right,
        },
        ["focus", "up"] => Request::Focus {
            direction: Direction::Up,
        },
        ["focus", "down"] => Request::Focus {
            direction: Direction::Down,
        },
        ["move", "left"] => Request::Move {
            direction: Direction::Left,
        },
        ["move", "right"] => Request::Move {
            direction: Direction::Right,
        },
        ["move", "up"] => Request::Move {
            direction: Direction::Up,
        },
        ["move", "down"] => Request::Move {
            direction: Direction::Down,
        },
        ["float"] => Request::ToggleFloating,
        ["doctor"] => return finish(with_paths(doctor::run)),
        ["recover"] => return finish(with_paths(recover)),
        ["--version"] => {
            println!("rheoctl {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        ["--help" | "-h" | "help"] => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    if matches!(request, Request::Focus { .. }) {
        allow_focus_change();
    }
    finish(with_paths(|paths| {
        ask(paths, &request).map(|response| print(&response))
    }))
}

fn with_paths(command: impl FnOnce(&Paths) -> Result<(), Failure>) -> Result<(), Failure> {
    command(&Paths::from_env()?)
}

fn finish(result: Result<(), Failure>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure::NotRunning) => {
            eprintln!("rheoctl: the engine is not running");
            ExitCode::from(3)
        }
        Err(Failure::Other(message)) => {
            eprintln!("rheoctl: {message}");
            ExitCode::FAILURE
        }
    }
}

/// Sends `request` to the engine.
fn ask(paths: &Paths, request: &Request) -> Result<Response, Failure> {
    let line = rheo_ipc::encode(request)?;
    let pipe = pipe_name(paths.isolated_home.as_deref());
    let answer = call(&pipe, &line, TIMEOUT).map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => Failure::NotRunning,
        io::ErrorKind::TimedOut => Failure::Other("the engine does not respond".into()),
        _ => Failure::Other(format!("cannot talk to the engine: {error}")),
    })?;
    match rheo_ipc::decode(&answer)? {
        Response::Error { message } => Err(message.into()),
        response => Ok(response),
    }
}

/// Safe to run at any time and any number of times.
fn recover(paths: &Paths) -> Result<(), Failure> {
    let mut changed = false;
    let repaired =
        repair_config(paths).map_err(|e| format!("cannot repair the configuration: {e}"))?;
    if let Some(kept) = repaired {
        println!(
            "Configuration repaired. The broken file is now {}",
            kept.display()
        );
        changed = true;
    }
    match ask(paths, &Request::Reload) {
        // A running engine owns the journal; only its configuration is renewed.
        Ok(_) => {
            println!("The engine is running and has reloaded its configuration");
            changed = true;
        }
        Err(Failure::NotRunning) => {
            changed |= return_windows(paths)?;
            let reset = RunState::reset(&paths.journal)
                .map_err(|e| format!("cannot reset the run journal: {e}"))?;
            if reset {
                println!("Earlier failures forgotten; Rheo will start normally");
                changed = true;
            }
        }
        Err(other) => return Err(other),
    }
    if !changed {
        println!("Nothing to repair");
    }
    Ok(())
}

/// Returns the windows that a crashed engine left arranged.
fn return_windows(paths: &Paths) -> Result<bool, Failure> {
    let (mut journal, opened) = WindowJournal::open(&paths.windows);
    if let Err(error) = opened {
        println!("The record of window positions is damaged and was discarded: {error}");
        fs::remove_file(&paths.windows).map_err(|e| format!("cannot discard it: {e}"))?;
        return Ok(true);
    }
    if journal.windows().is_empty() {
        return Ok(false);
    }
    for window in journal.windows() {
        if let Err(error) = restore(window) {
            println!("A window could not be returned to its place: {error}");
        }
    }
    journal
        .retain(|_| false)
        .map_err(|e| format!("cannot update the window journal: {e}"))?;
    println!("Windows returned to their original place");
    Ok(true)
}

fn print(response: &Response) {
    match response {
        Response::Done => println!("Done"),
        Response::Error { message } => println!("{message}"),
        Response::Status(status) => print_status(status),
        Response::Windows { windows } => print_windows(windows),
        Response::Monitors { monitors } => print_monitors(monitors),
        Response::Layouts { current, available } => {
            for layout in available {
                println!("{} {layout}", if layout == current { '*' } else { ' ' });
            }
        }
    }
}

fn print_status(status: &Status) {
    let safe = if status.safe_mode { " (safe mode)" } else { "" };
    println!("Rheo {}  pid {}", status.version, status.pid);
    println!("Mode      {}{safe}", status.mode);
    println!(
        "Tiling    {} ({})",
        if status.tiling { "on" } else { "off" },
        status.layout
    );
    println!(
        "Uptime    {} s (ready in {} ms)",
        status.uptime_seconds, status.startup_ms
    );
    println!(
        "Windows   {} tile, {} float, {} ignored",
        status.tiled, status.floating, status.ignored
    );
    println!("Monitors  {}", status.monitors);
    if let Some(problem) = &status.config_problem {
        println!("\nThe configuration file is not in use:\n{problem}");
    }
}

fn print_windows(windows: &[Window]) {
    println!(
        "  {:<22} {:<28} {:<20} {:<14} CLASS",
        "DISPOSITION", "PROCESS", "FRAME", "MONITOR"
    );
    for window in windows {
        println!(
            "{} {:<22} {:<28} {:<20} {:<14} {}",
            if window.focused { '*' } else { ' ' },
            window.disposition,
            window.process,
            describe(window.frame),
            window.monitor,
            window.class
        );
    }
}

fn print_monitors(monitors: &[Monitor]) {
    for monitor in monitors {
        println!(
            "{}  {}  work area {}  scale {}%  {}{}",
            monitor.name,
            describe(monitor.bounds),
            describe(monitor.work_area),
            monitor.dpi * 100 / 96,
            monitor.layout,
            if monitor.primary { "  primary" } else { "" }
        );
    }
}

fn describe(rect: Rect) -> String {
    format!("{}x{}{:+}{:+}", rect.width, rect.height, rect.x, rect.y)
}
