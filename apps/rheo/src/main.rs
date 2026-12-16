//! Rheo's resident engine.

// Otherwise Windows would open a console along with it.
#![windows_subsystem = "windows"]

mod logging;
mod mover;
mod service;
mod ui;
mod watchdog;

use std::io;
use std::process::ExitCode;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use rheo_config::{Config, Paths};
use rheo_ipc::{Request, Response};
use rheo_recovery::{Journal, LoadedConfig, STABLE_AFTER, Source, WindowJournal, load_config};
use rheo_windows::{
    EventSource, Keyboard, KeyboardEvent, PipeServer, SourceEvent, allow_focus_change,
    attach_console, call, enable_dpi_awareness, pipe_name,
};
use tracing::{debug, error, info, warn};

use service::Service;

/// How long to wait for the previous engine, or its watchdog, to finish.
const TAKEOVER_WAIT: Duration = Duration::from_millis(500);

const USAGE: &str = "\
Usage: rheo [--open] [--safe-mode]

Runs the Rheo engine, without a window, until `rheoctl stop`.

  --open        Open the settings too, also if Rheo was already running
  --safe-mode   Ignore the configuration file and start paused
  --version     Print the version";

/// Everything that can wake the engine.
enum Message {
    Source(SourceEvent),
    Keyboard(KeyboardEvent),
    Request(Request, Sender<Response>),
}

fn main() -> ExitCode {
    let started = Instant::now();
    let (mut safe_mode, mut open) = (false, false);
    for argument in std::env::args().skip(1) {
        match argument.as_str() {
            "--safe-mode" => safe_mode = true,
            "--open" => open = true,
            "--version" => {
                attach_console();
                println!("rheo {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            "--help" | "-h" => {
                attach_console();
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            other => {
                attach_console();
                eprintln!("unknown argument: {other}\n\n{USAGE}");
                return ExitCode::from(2);
            }
        }
    }
    if open && open_settings() {
        return ExitCode::SUCCESS;
    }
    match run(started, safe_mode, open) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            attach_console();
            eprintln!("rheo: {message}");
            ExitCode::FAILURE
        }
    }
}

/// Asks the engine that is running to open the settings. Returns whether there
/// is one.
fn open_settings() -> bool {
    let Ok(paths) = Paths::from_env() else {
        return false;
    };
    let pipe = pipe_name(paths.isolated_home.as_deref());
    allow_focus_change();
    let line = rheo_ipc::encode(&Request::Settings);
    line.is_ok_and(|line| call(&pipe, &line, Duration::from_secs(5)).is_ok())
}

fn run(started: Instant, safe_mode_requested: bool, open: bool) -> Result<(), String> {
    let paths = Paths::from_env()?;
    // First of all: owning the pipe proves no other engine shares our files.
    let server = bind(&pipe_name(paths.isolated_home.as_deref())).map_err(|e| {
        if e.kind() == io::ErrorKind::AlreadyExists {
            "already running (see `rheoctl status`)".to_owned()
        } else {
            format!("cannot open the control pipe: {e}")
        }
    })?;

    let (journal, journal_written) = Journal::begin(&paths.journal);
    let safe_mode = safe_mode_requested || journal.safe_mode();
    let loaded = if safe_mode {
        LoadedConfig {
            config: Config::default(),
            source: Source::Defaults,
            problem: None,
        }
    } else {
        load_config(&paths)
    };
    logging::init(&paths.log, loaded.config.log.level);
    info!(version = env!("CARGO_PKG_VERSION"), safe_mode, config = ?loaded.source, "starting");
    if let Err(error) = journal_written {
        warn!(%error, "cannot write the run journal; crash loops will not be detected");
    }
    if let Some(problem) = &loaded.problem {
        warn!(%problem, "the configuration file was not used");
    }
    if let Err(error) = enable_dpi_awareness() {
        warn!(%error, "coordinates may be wrong on scaled monitors");
    }

    let (sender, messages) = mpsc::channel();
    // Subscribe before the first enumeration so that no change falls between.
    let on_key = sender.clone();
    let keyboard = Keyboard::start(move |event| drop(on_key.send(Message::Keyboard(event))))
        .map_err(|e| format!("cannot start the keyboard thread: {e}"))?;
    let release = keyboard.control();
    let on_event = sender.clone();
    let source = EventSource::start(move |event| {
        // At once, without waiting for the engine, which may be the problem.
        if event == SourceEvent::Emergency {
            release.release();
        }
        let _ = on_event.send(Message::Source(event));
    })
    .map_err(|e| format!("cannot observe the desktop: {e}"))?;
    if !source.has_emergency_key() {
        warn!("another program owns the emergency shortcut; use `rheoctl pause` instead");
    }
    let (windows, opened) = WindowJournal::open(&paths.windows);
    if let Err(error) = opened {
        warn!(%error, "cannot read the window journal; some windows may be out of place");
    }
    let mut service = Service::new(paths, loaded, windows, keyboard, safe_mode, started);

    if open && let Response::Error { message } = service.answer(&Request::Settings) {
        warn!(%message, "the settings did not open");
    }

    let stopper = server.stopper();
    let control = thread::Builder::new()
        .name("rheo-control".into())
        .spawn(move || serve(server, &sender))
        .map_err(|e| format!("cannot start the control thread: {e}"))?;

    let outcome = run_loop(&mut service, &messages, &journal, started);
    service.shut_down();
    // Recorded first: if Windows is ending the session, time is short.
    if outcome.is_ok()
        && let Err(error) = journal.finish()
    {
        warn!(%error, "cannot record the clean exit");
    }
    drop(source);
    // Releases clients whose request is still queued.
    drop(messages);
    stopper.stop();
    let _ = control.join();
    match &outcome {
        Ok(()) => info!("stopped"),
        Err(error) => error!(%error, "stopped unexpectedly"),
    }
    outcome
}

fn bind(name: &str) -> io::Result<PipeServer> {
    let deadline = Instant::now() + TAKEOVER_WAIT;
    loop {
        match PipeServer::bind(name) {
            Err(error)
                if error.kind() == io::ErrorKind::AlreadyExists && Instant::now() < deadline =>
            {
                thread::sleep(Duration::from_millis(20));
            }
            outcome => return outcome,
        }
    }
}

/// Handles messages one at a time until asked to stop. Sleeps when idle.
fn run_loop(
    service: &mut Service,
    messages: &Receiver<Message>,
    journal: &Journal,
    started: Instant,
) -> Result<(), String> {
    let mut stable_at = Some(started + STABLE_AFTER);
    loop {
        let message = match stable_at {
            Some(at) => match messages.recv_timeout(at.saturating_duration_since(Instant::now())) {
                Err(RecvTimeoutError::Timeout) => {
                    stable_at = None;
                    if let Err(error) = journal.mark_stable() {
                        warn!(%error, "cannot update the run journal");
                    }
                    continue;
                }
                other => other.ok(),
            },
            None => messages.recv().ok(),
        };
        match message {
            Some(Message::Source(SourceEvent::Platform(event))) => {
                debug!(?event, "desktop");
                service.handle(event);
            }
            Some(Message::Source(SourceEvent::Emergency)) => service.toggle_pause(),
            Some(Message::Keyboard(KeyboardEvent::Guide(shown))) => {
                service.guide(shown);
            }
            Some(Message::Keyboard(KeyboardEvent::Shortcut(chord))) => {
                // Not logged: it would tell what the user presses and when.
                if service.run_shortcut(chord) == Some(Request::Stop) {
                    return Ok(());
                }
            }
            Some(Message::Source(SourceEvent::SessionEnding)) => {
                info!("the Windows session is ending");
                return Ok(());
            }
            Some(Message::Request(request, reply)) => {
                // The bar asks every time that something changes.
                if request.is_action() {
                    info!(?request, "control");
                } else {
                    debug!(?request, "control");
                }
                let response = service.answer(&request);
                let _ = reply.send(response);
                if request == Request::Stop {
                    return Ok(());
                }
            }
            Some(Message::Source(SourceEvent::Stopped)) | None => {
                return Err("lost contact with the desktop".into());
            }
        }
    }
}

/// Control thread: passes requests to the engine, which owns all the state.
fn serve(server: PipeServer, engine: &Sender<Message>) {
    let result = server.serve(|line| {
        let response = rheo_ipc::decode(line)
            .and_then(|request| {
                let (reply, answer) = mpsc::channel();
                engine
                    .send(Message::Request(request, reply))
                    .ok()
                    .and_then(|()| answer.recv().ok())
                    .ok_or_else(|| "the engine is shutting down".into())
            })
            .unwrap_or_else(|message| Response::Error { message });
        rheo_ipc::encode(&response).unwrap_or_else(|error| {
            error!(%error, "response lost");
            b"\n".to_vec()
        })
    });
    if let Err(error) = result {
        error!(%error, "control pipe failed; rheoctl will not work until Rheo restarts");
    }
}
