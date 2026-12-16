use std::io::{self, BufRead, BufReader};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::channel;
use std::thread;
use std::time::Duration;

use rheo_windows::Process;
use tracing::info;

/// How long it may take to start. Until then, the engine does nothing else.
const START: Duration = Duration::from_secs(5);

/// Do not open a console window.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// The process that shows hidden windows if the engine dies. It exists only
/// since the first time that Rheo hides something.
pub(crate) struct Watchdog {
    /// Isolated home of this instance, if any.
    home: Option<PathBuf>,
    process: Option<Process>,
}

impl Watchdog {
    pub(crate) fn new(home: Option<PathBuf>) -> Self {
        Self {
            home,
            process: None,
        }
    }

    /// Returns once the watchdog is watching, starting it if needed.
    pub(crate) fn ensure(&mut self) -> io::Result<()> {
        if self.process.as_ref().is_some_and(Process::is_running) {
            return Ok(());
        }
        let program = std::env::current_exe()?.with_file_name("rheo-watchdog.exe");
        let mut command = Command::new(program);
        command
            .arg(std::process::id().to_string())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW);
        if let Some(home) = &self.home {
            command.env("RHEO_HOME", home);
        }
        let mut launcher = command.spawn()?;
        let (sender, receiver) = channel();
        if let Some(output) = launcher.stdout.take() {
            thread::spawn(move || {
                // Only the first line: the watchdog may keep the other end open.
                let mut answer = String::new();
                let read = BufReader::new(output).read_line(&mut answer);
                let _ = sender.send(read.map(|_| answer));
            });
        }
        let Ok(answer) = receiver.recv_timeout(START) else {
            launcher.kill()?;
            return Err(io::Error::other("the watchdog takes too long to start"));
        };
        let answer = answer?;
        let pid = answer
            .trim()
            .parse()
            .map_err(|_| io::Error::other("the watchdog did not start"))?;
        self.process = Some(Process::open(pid)?);
        info!(pid, "watchdog started");
        Ok(())
    }
}
