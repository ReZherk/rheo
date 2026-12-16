use std::io;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use rheo_core::{MonitorId, Platform, WindowId};
use rheo_ipc::{Status, Workspace};
use rheo_windows::{Desktop, STRIP_CLASS, Signal, Signals, allow_focus_change, pipe_name};
use tracing::{error, info, warn};

/// Do not open a console window.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// A process that fails twice within this time is left closed.
const PATIENCE: Duration = Duration::from_secs(60);

/// How long to wait for a process that is closing before opening another one.
const CLOSE_WAIT: Duration = Duration::from_millis(300);

/// What the bar shows, as far as the engine knows.
type Shown = (Status, Vec<Workspace>, Option<WindowId>);

/// The process that draws the bar and the launcher. It asks the engine what to
/// show when a signal tells it to, and ends by itself when neither is wanted or
/// the engine is gone.
pub(crate) struct Ui {
    /// Isolated home of this instance, if any.
    home: Option<PathBuf>,
    bar: bool,
    dock: bool,
    /// The launcher waits out of sight, to open at once.
    launcher: bool,
    signals: Option<Signals>,
    process: Option<(Child, Instant)>,
    /// What the bar was last told about.
    shown: Option<Shown>,
}

impl Ui {
    pub(crate) fn new(home: Option<PathBuf>) -> Self {
        Self {
            home,
            bar: false,
            dock: false,
            launcher: false,
            signals: None,
            process: None,
            shown: None,
        }
    }

    pub(crate) fn has_bar(&self) -> bool {
        self.bar
    }

    pub(crate) fn has_launcher(&self) -> bool {
        self.launcher
    }

    pub(crate) fn show_bar(&mut self) -> io::Result<()> {
        self.run()?;
        self.bar = true;
        Ok(())
    }

    pub(crate) fn hide_bar(&mut self) {
        self.bar = false;
        self.shown = None;
        // It finds out what is still wanted when it asks.
        if let Some(signals) = &self.signals {
            signals.changed.raise();
        }
    }

    pub(crate) fn has_dock(&self) -> bool {
        self.dock
    }

    pub(crate) fn show_dock(&mut self) -> io::Result<()> {
        self.run()?;
        self.dock = true;
        Ok(())
    }

    pub(crate) fn hide_dock(&mut self) {
        self.dock = false;
        self.shown = None;
        self.announce();
    }

    /// Keeps the launcher ready from now on.
    pub(crate) fn prepare_launcher(&mut self) -> io::Result<()> {
        if !self.launcher {
            self.run()?;
            self.launcher = true;
        }
        Ok(())
    }

    /// Opens the launcher, or closes it if it is open.
    pub(crate) fn toggle_launcher(&mut self) -> io::Result<()> {
        // It may have failed while nobody was looking.
        self.run()?;
        self.launcher = true;
        allow_focus_change();
        if let Some(signals) = &self.signals {
            signals.launcher.raise();
        }
        Ok(())
    }

    /// Opens the window of the settings, or brings it to the front.
    pub(crate) fn open_settings(&mut self) -> io::Result<()> {
        self.run()?;
        // What keeps the process alive, as with the launcher.
        self.launcher = true;
        allow_focus_change();
        if let Some(signals) = &self.signals {
            signals.settings.raise();
        }
        Ok(())
    }

    /// Opens the control center, or closes it.
    pub(crate) fn toggle_control(&mut self) -> io::Result<()> {
        self.run()?;
        // As with the settings: it also opens without the bar.
        self.launcher = true;
        allow_focus_change();
        if let Some(signals) = &self.signals {
            signals.control.raise();
        }
        Ok(())
    }

    /// Shows the guide of shortcuts, or hides it.
    pub(crate) fn guide(&mut self, shown: bool) -> io::Result<()> {
        if shown {
            self.run()?;
            // As with the settings.
            self.launcher = true;
        }
        if let Some(signals) = &self.signals {
            let signal = if shown {
                &signals.guide
            } else {
                &signals.guide_end
            };
            signal.raise();
        }
        Ok(())
    }

    /// The configuration has changed, whoever is looking at it.
    pub(crate) fn announce(&self) {
        if let Some(signals) = &self.signals {
            signals.changed.raise();
        }
    }

    /// Starts the process, unless it is already there.
    fn run(&mut self) -> io::Result<()> {
        if self.signals.is_none() {
            let pipe = pipe_name(self.home.as_deref());
            self.signals = Some(Signals {
                changed: Signal::create(&pipe, "changed")?,
                launcher: Signal::create(&pipe, "launcher")?,
                settings: Signal::create(&pipe, "settings")?,
                control: Signal::create(&pipe, "control")?,
                guide: Signal::create(&pipe, "guide")?,
                guide_end: Signal::create(&pipe, "guide-end")?,
            });
        }
        if !self.bar && !self.dock && !self.launcher {
            let deadline = Instant::now() + CLOSE_WAIT;
            while self.is_running() && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(5));
            }
        }
        if !self.is_running() {
            self.start()?;
        }
        Ok(())
    }

    /// Tells the bar if any of this is new. Opens it again if it failed.
    pub(crate) fn update(&mut self, current: Shown) {
        if !self.is_running() {
            let recent = |since: &Instant| since.elapsed() < PATIENCE;
            if self.process.as_ref().is_some_and(|(_, at)| recent(at)) {
                error!("the bar ended soon after starting; it stays closed until `rheoctl bar on`");
                self.give_up();
                return;
            }
            warn!("the bar ended unexpectedly; opening it again");
            if let Err(error) = self.start() {
                error!(%error, "cannot open the bar");
                self.give_up();
                return;
            }
        }
        if self.shown.as_ref() != Some(&current) {
            self.shown = Some(current);
            if let Some(signals) = &self.signals {
                signals.changed.raise();
            }
        }
    }

    fn give_up(&mut self) {
        (self.bar, self.dock, self.launcher) = (false, false, false);
    }

    /// Window of the bar of a monitor, or of any of them.
    pub(crate) fn bar_window(&self, monitor: Option<MonitorId>) -> Option<WindowId> {
        let pid = self.process.as_ref().filter(|_| self.bar)?.0.id();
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
        info!(pid = process.id(), "interface started");
        self.process = Some((process, Instant::now()));
        Ok(())
    }
}
