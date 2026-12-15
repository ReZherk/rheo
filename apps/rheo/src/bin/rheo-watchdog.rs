//! Shows the windows that Rheo was hiding if the engine dies.
//!
//! Started by the engine before hiding anything; not meant to be run by hand.
//! It sleeps until the engine ends, so it costs no processor time.
//!
//! `rheo-watchdog <pid>` starts the real watchdog, `rheo-watchdog --watch
//! <pid>`, prints its process id and exits. The detour leaves the watchdog
//! without a parent, so that ending the process tree of the engine, as the
//! Task Manager offers, does not end the watchdog too.

#![windows_subsystem = "windows"]

use std::io::{self, BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::process::{Command, ExitCode, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use rheo_config::Paths;
use rheo_recovery::WindowJournal;
use rheo_windows::{PipeServer, Process, enable_dpi_awareness, pipe_name, restore, show};

const DETACHED_PROCESS: u32 = 0x0000_0008;
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;

/// How long the pipe of a dead engine may take to disappear.
const PIPE_WAIT: Duration = Duration::from_secs(1);

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let outcome = match arguments[..] {
        ["--watch", pid] => pid.parse().map_err(io::Error::other).and_then(watch),
        [pid] => launch(pid),
        _ => return ExitCode::from(2),
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

/// Starts the real watchdog and tells its process id once it is watching.
fn launch(pid: &str) -> io::Result<()> {
    let program = std::env::current_exe()?;
    let start = |flags: u32| {
        let mut command = Command::new(&program);
        command
            .args(["--watch", pid])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | flags);
        // Otherwise it would keep the folder of the user busy.
        if let Some(folder) = program.parent() {
            command.current_dir(folder);
        }
        command.spawn()
    };
    // Some terminals end everything they started when they close. Not all of
    // them let a process leave.
    let mut watchdog = start(CREATE_BREAKAWAY_FROM_JOB).or_else(|_| start(0))?;
    let mut ready = String::new();
    if let Some(output) = watchdog.stdout.take() {
        BufReader::new(output).read_line(&mut ready)?;
    }
    if ready.trim() != "ready" {
        return Err(io::Error::other("the watchdog did not start"));
    }
    writeln!(io::stdout(), "{}", watchdog.id())
}

fn watch(pid: u32) -> io::Result<()> {
    let engine = Process::open(pid);
    writeln!(io::stdout(), "ready")?;
    // If it cannot be opened, it is already gone.
    if let Ok(engine) = engine {
        engine.wait()?;
    }
    let paths = Paths::from_env().map_err(io::Error::other)?;
    if WindowJournal::open(&paths.windows).0.is_empty() {
        return Ok(());
    }
    // Owning the pipe proves that no engine shares the journal.
    let pipe = pipe_name(paths.isolated_home.as_deref());
    let deadline = Instant::now() + PIPE_WAIT;
    let _lock = loop {
        match PipeServer::bind(&pipe) {
            Ok(server) => break server,
            Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
            // A new engine, which undoes by itself what the last one left.
            Err(_) if Instant::now() > deadline => return Ok(()),
            Err(_) => thread::sleep(Duration::from_millis(20)),
        }
    };
    let _ = enable_dpi_awareness();
    // Read again: a new engine may have come and gone.
    let mut journal = WindowJournal::open(&paths.windows).0;
    // What fails stays in the journal, for the next engine or `recover`.
    journal.undo(show, restore);
    Ok(())
}
