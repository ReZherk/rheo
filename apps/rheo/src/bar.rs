use std::io;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use rheo_core::{MonitorId, Platform, WindowId};
use rheo_ipc::{Status, Workspace};
use rheo_windows::{Desktop, STRIP_CLASS, Signal, pipe_name};
use tracing::{error, info, warn};

/// Do not open a console window.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// A bar that fails twice within this time is left closed.
const PATIENCE: Duration = Duration::from_secs(60);

/// How long to wait for a bar that is closing before opening another one.
const CLOSE_WAIT: Duration = Duration::from_millis(300);

/// What the bar shows, as far as the engine knows.
type Shown = (Status, Vec<Workspace>, Option<WindowId>);

/// The process that draws the bar. It asks the engine what to show when the
/// signal tells it to, and ends by itself when the bar is off or the engine is
/// gone.
pub(crate) struct Bar {
    /// Isolated home of this instance, if any.
    home: Option<PathBuf>,
    wanted: bool,
    changed: Option<Signal>,
    process: Option<(Child, Instant)>,
    /// What it was last told about.
    shown: Option<Shown>,
}

impl Bar {
    pub(crate) fn new(home: Option<PathBuf>) -> Self {
        Self {
            home,
            wanted: false,
            changed: None,
            process: None,
            shown: None,
        }
    }

    pub(crate) fn is_wanted(&self) -> bool {
        self.wanted
    }

    pub(crate) fn show(&mut self) -> io::Result<()> {
        if self.changed.is_none() {
            self.changed = Some(Signal::create(&pipe_name(self.home.as_deref()))?);
        }
        if !self.wanted {
            let deadline = Instant::now() + CLOSE_WAIT;
            while self.is_running() && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(5));
            }
        }
        if !self.is_running() {
            self.start()?;
        }
        self.wanted = true;
        Ok(())
    }

    pub(crate) fn hide(&mut self) {
        self.wanted = false;
        self.shown = None;
        // It finds out that it is no longer wanted when it asks.
        if let Some(changed) = &self.changed {
            changed.raise();
        }
    }

    /// Tells the bar if any of this is new. Opens it again if it failed.
    pub(crate) fn update(&mut self, current: Shown) {
        if !self.is_running() {
            let recent = |since: &Instant| since.elapsed() < PATIENCE;
            if self.process.as_ref().is_some_and(|(_, at)| recent(at)) {
                error!("the bar ended soon after starting; it stays closed until `rheoctl bar on`");
                self.wanted = false;
                return;
            }
            warn!("the bar ended unexpectedly; opening it again");
            if let Err(error) = self.start() {
                error!(%error, "cannot open the bar");
                self.wanted = false;
                return;
            }
        }
        if self.shown.as_ref() != Some(&current) {
            self.shown = Some(current);
            if let Some(changed) = &self.changed {
                changed.raise();
            }
        }
    }

    /// Window of the bar of a monitor, or of any of them.
    pub(crate) fn window(&self, monitor: Option<MonitorId>) -> Option<WindowId> {
        let pid = self.process.as_ref().filter(|_| self.wanted)?.0.id();
        let mut windows = Desktop.windows();
        windows.retain(|window| window.pid == pid && window.class == STRIP_CLASS);
        let mut all = windows.iter();
        let here = all.find(|window| Some(window.monitor) == monitor);
        here.or(windows.first()).map(|window| window.id)
    }

    fn is_running(&mut self) -> bool {
        let process = self.process.as_mut();
        process.is_some_and(|(process, _)| matches!(process.try_wait(), Ok(None)))
    }

    fn start(&mut self) -> io::Result<()> {
        let program = std::env::current_exe()?.with_file_name("rheo-ui.exe");
        let mut command = Command::new(program);
        command
            .arg(std::process::id().to_string())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW);
        if let Some(home) = &self.home {
            command.env("RHEO_HOME", home);
        }
        let process = command.spawn()?;
        info!(pid = process.id(), "bar started");
        self.process = Some((process, Instant::now()));
        Ok(())
    }
}
