//! Command line client for the Rheo engine.

mod doctor;

use std::io;
use std::process::ExitCode;
use std::time::Duration;

use rheo_config::Paths;
use rheo_ipc::{Monitor, Rect, Request, Response, Status, Window, Workspace};
use rheo_recovery::{RunState, WindowJournal, repair_config};
use rheo_windows::{
    Autostart, allow_focus_change, call, enable_dpi_awareness, pipe_name, restore, show,
};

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
  layout next                    Change it to the next one
  focus left|right|up|down       Focus the next window in a direction
  move left|right|up|down        Move the focused window
  resize wider|narrower|taller|shorter|reset
                                 Change the size of the focused window
  float                          Take the focused window out of the layout,
                                 or put it back
  maximize                       Maximize the focused window, or undo it
  close                          Ask the focused window to close

Workspaces:
  workspace <1-9>                Go to a workspace
  workspace move <1-9>           Send the focused window to a workspace
  workspace next|previous        Go to another workspace with windows
  workspace list                 List the workspaces

Bar:
  bar on|off                     Show or hide the bar
  bar focus                      Use it with the keyboard: arrows, Enter, Escape

Dock:
  dock on|off                    Show or hide the applications at the bottom

Launcher:
  launcher                       Open it, or close it: type to search, arrows to
                                 choose, Enter to open

Control center:
  control                        Open it, or close it

Settings:
  settings                       Open the window of the settings
  config set <key> <value>       Change the configuration file and apply it,
                                 e.g. `config set tiling.gap 12`
  config reset <key>             Go back to the default

Keyboard:
  keys                           List the shortcuts
  keys on|off                    Start or stop using them
  Ctrl+Alt+Win+P pauses and resumes Rheo, always

With or without an engine:
  autostart on|off
             Open Rheo with Windows, or stop doing it
  doctor     Check the system, the configuration and the last run
  recover    Repair a broken configuration, leave safe mode and return
             windows that a crashed engine left hidden or out of place
  --version  Print the version

Exit codes: 0 success, 1 failure, 2 wrong usage, 3 engine not running";

const TIMEOUT: Duration = Duration::from_secs(5);

/// Why a command did not succeed.
enum Failure {
    NotRunning,
    NotResponding,
    Other(String),
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self::Other(message)
    }
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let request = match words[..] {
        ["doctor"] => return finish(with_paths(doctor::run)),
        ["recover"] => return finish(with_paths(recover)),
        ["autostart", "on"] => return finish(with_paths(|paths| autostart(paths, true))),
        ["autostart", "off"] => return finish(with_paths(|paths| autostart(paths, false))),
        ["--version"] => {
            println!("rheoctl {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        ["--help" | "-h" | "help"] => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        _ => match Request::from_words(&words) {
            Some(request) => request,
            None => {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
        },
    };
    if request.moves_focus() {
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
        Err(Failure::NotResponding) => {
            eprintln!("rheoctl: the engine does not respond");
            ExitCode::FAILURE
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
        io::ErrorKind::TimedOut => Failure::NotResponding,
        _ => Failure::Other(format!("cannot talk to the engine: {error}")),
    })?;
    match rheo_ipc::decode(&answer)? {
        Response::Error { message } => Err(message.into()),
        response => Ok(response),
    }
}

/// Windows keeps it, so the engine has nothing to do with it.
fn autostart(paths: &Paths, on: bool) -> Result<(), Failure> {
    let own = std::env::current_exe().map_err(|e| format!("cannot find the engine: {e}"))?;
    let engine = own.with_file_name("rheo.exe");
    if on && !engine.exists() {
        return Err(Failure::Other(format!(
            "{} does not exist",
            engine.display()
        )));
    }
    Autostart::new(&engine, paths.isolated_home.as_deref())
        .set(on)
        .map_err(|e| format!("Windows did not accept it: {e}"))?;
    println!("Done");
    Ok(())
}

/// Safe to run at any time and any number of times.
fn recover(paths: &Paths) -> Result<(), Failure> {
    // The places in the journal are in real pixels.
    let _ = enable_dpi_awareness();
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
        Err(Failure::NotResponding) => {
            show_hidden(paths);
            return Err(Failure::Other(
                "the engine does not respond. End the rheo.exe process and repeat this command"
                    .into(),
            ));
        }
        Err(other) => return Err(other),
    }
    if !changed {
        println!("Nothing to repair");
    }
    Ok(())
}

/// Shows what a hung engine is hiding. The journal is still its own.
fn show_hidden(paths: &Paths) {
    let (journal, _) = WindowJournal::open(&paths.windows);
    let hidden = journal.hidden();
    let shown = hidden.iter().filter(|window| show(window).is_ok()).count();
    if shown > 0 {
        println!("{shown} hidden windows are visible again");
    }
}

/// Returns the windows that a crashed engine left hidden or arranged.
fn return_windows(paths: &Paths) -> Result<bool, Failure> {
    let (mut journal, opened) = WindowJournal::open(&paths.windows);
    if let Err(error) = opened {
        println!("The record of window positions cannot be used: {error}");
        let kept = journal.set_aside();
        if let Some(kept) = kept.map_err(|e| format!("cannot put it aside: {e}"))? {
            println!("It is now {}", kept.display());
        }
        return Ok(true);
    }
    if journal.is_empty() {
        return Ok(false);
    }
    let problems = journal.undo(show, restore);
    for error in &problems {
        println!("A window could not be returned to its place: {error}");
    }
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
        Response::Keys {
            enabled,
            bindings,
            slowest_us,
        } => {
            for (chord, action) in bindings {
                println!("  {chord:<20} {action}");
            }
            println!(
                "\nShortcuts are {}. Slowest key: {slowest_us} us",
                if *enabled { "on" } else { "off" }
            );
        }
        Response::Workspaces { workspaces } => print_workspaces(workspaces),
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
    println!("Workspace {}", status.workspace);
    println!("Bar       {}", if status.bar { "on" } else { "off" });
    println!(
        "Dock      {}",
        if status.dock.is_some() { "on" } else { "off" }
    );
    println!("Shortcuts {}", if status.keyboard { "on" } else { "off" });
    println!(
        "Uptime    {} s (ready in {} ms)",
        status.uptime_seconds, status.startup_ms
    );
    println!(
        "Windows   {} tile, {} float, {} ignored",
        status.tiled, status.floating, status.ignored
    );
    println!("Monitors  {}", status.monitors);
    if !status.out_of_reach.is_empty() {
        println!(
            "\nRunning as administrator, so Rheo cannot arrange or hide: {}",
            status.out_of_reach.join(", ")
        );
    }
    if let Some(problem) = &status.config_problem {
        println!("\nThe configuration file is not in use:\n{problem}");
    }
}

fn print_windows(windows: &[Window]) {
    println!(
        "  {:<22} {:<10} {:<28} {:<20} {:<14} CLASS",
        "DISPOSITION", "WORKSPACE", "PROCESS", "FRAME", "MONITOR"
    );
    for window in windows {
        let hidden = if window.hidden { " hidden" } else { "" };
        let workspace = window.workspace.map(|number| number.to_string());
        println!(
            "{} {:<22} {:<10} {:<28} {:<20} {:<14} {}",
            if window.focused { '*' } else { ' ' },
            window.disposition,
            workspace.unwrap_or_default() + hidden,
            window.process,
            describe(window.frame),
            window.monitor,
            window.class
        );
    }
}

fn print_workspaces(workspaces: &[Workspace]) {
    for workspace in workspaces {
        println!(
            "{} {} {:<16} {:>3} windows  {:<13} {}{}",
            if workspace.current { '*' } else { ' ' },
            workspace.number,
            workspace.name,
            workspace.windows,
            workspace.layout,
            workspace.monitor.as_deref().unwrap_or_default(),
            if workspace.visible { "  visible" } else { "" }
        );
    }
}

fn print_monitors(monitors: &[Monitor]) {
    for monitor in monitors {
        println!(
            "{}  {}  work area {}  scale {}%  {}{}{}",
            monitor.name,
            describe(monitor.bounds),
            describe(monitor.work_area),
            monitor.dpi * 100 / 96,
            monitor.layout,
            monitor
                .workspace
                .map(|number| format!("  workspace {number}"))
                .unwrap_or_default(),
            if monitor.primary { "  primary" } else { "" }
        );
    }
}

fn describe(rect: Rect) -> String {
    format!("{}x{}{:+}{:+}", rect.width, rect.height, rect.x, rect.y)
}
