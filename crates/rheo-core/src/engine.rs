use std::collections::BTreeMap;

use crate::{Disposition, Monitor, Rules, WindowId, WindowSnapshot};

/// Read access to the desktop. Implemented by `rheo-windows` and by test fakes.
pub trait Platform {
    /// Every visible top-level window, in any order.
    fn windows(&self) -> Vec<WindowSnapshot>;
    /// Current state of one window, or `None` if it is gone, hidden or a child.
    fn inspect(&self, id: WindowId) -> Option<WindowSnapshot>;
    /// Connected monitors.
    fn monitors(&self) -> Vec<Monitor>;
    /// Window that currently has the foreground.
    fn foreground(&self) -> Option<WindowId>;
}

/// A hint that something changed on the desktop.
///
/// Events carry no state: by the time one is handled its data could be stale,
/// so the engine always asks the [`Platform`] for the current truth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatformEvent {
    /// A window was created, shown, hidden, moved, minimized or destroyed.
    WindowChanged(WindowId),
    /// The foreground window changed.
    ForegroundChanged,
    /// Displays, work areas or scaling changed, or the system resumed.
    DesktopChanged,
}

/// Whether Rheo is allowed to act on the desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Coexists with Explorer.
    Compatible,
    /// Observes, but never acts.
    Paused,
}

impl Mode {
    /// Stable machine-readable name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Compatible => "compatible",
            Self::Paused => "paused",
        }
    }
}

/// Single owner of Rheo's view of the desktop.
#[derive(Debug)]
pub struct Engine<P> {
    platform: P,
    rules: Rules,
    mode: Mode,
    windows: BTreeMap<WindowId, (WindowSnapshot, Disposition)>,
    monitors: Vec<Monitor>,
    focused: Option<WindowId>,
}

impl<P: Platform> Engine<P> {
    /// Creates the engine and takes a first full picture of the desktop.
    pub fn new(platform: P, rules: Rules, mode: Mode) -> Self {
        let mut engine = Self {
            platform,
            rules,
            mode,
            windows: BTreeMap::new(),
            monitors: Vec::new(),
            focused: None,
        };
        engine.resync();
        engine
    }

    /// Updates the state in response to a platform hint.
    pub fn handle(&mut self, event: PlatformEvent) {
        match event {
            PlatformEvent::WindowChanged(id) => match self.platform.inspect(id) {
                Some(window) => self.track(window),
                None => {
                    self.windows.remove(&id);
                }
            },
            PlatformEvent::ForegroundChanged => self.refresh_focus(),
            PlatformEvent::DesktopChanged => self.resync(),
        }
    }

    /// Discards the current picture and rebuilds it from the platform.
    pub fn resync(&mut self) {
        self.windows.clear();
        self.monitors = self.platform.monitors();
        for window in self.platform.windows() {
            self.track(window);
        }
        self.refresh_focus();
    }

    /// Replaces the user rules and reclassifies every window.
    pub fn set_rules(&mut self, rules: Rules) {
        self.rules = rules;
        self.resync();
    }

    /// Changes the operating mode.
    pub fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
    }

    /// Current operating mode.
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Visible windows and what Rheo decided about each one.
    pub fn windows(&self) -> impl Iterator<Item = (&WindowSnapshot, Disposition)> {
        self.windows
            .values()
            .map(|(window, disposition)| (window, *disposition))
    }

    /// Connected monitors.
    pub fn monitors(&self) -> &[Monitor] {
        &self.monitors
    }

    /// Window with the foreground, managed or not.
    pub fn focused(&self) -> Option<WindowId> {
        self.focused
    }

    fn refresh_focus(&mut self) {
        self.focused = self.platform.foreground();
        // Some windows become eligible without any other event, so the focused
        // one is always re-inspected.
        if let Some(window) = self.focused.and_then(|id| self.platform.inspect(id)) {
            self.track(window);
        }
    }

    fn track(&mut self, window: WindowSnapshot) {
        let disposition = self.rules.classify(&window);
        self.windows.insert(window.id, (window, disposition));
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;
    use crate::{MonitorId, Rect};

    #[derive(Default)]
    struct Desktop {
        windows: Vec<WindowSnapshot>,
        monitors: Vec<Monitor>,
        foreground: Option<WindowId>,
    }

    #[derive(Clone, Default)]
    struct Fake(Rc<RefCell<Desktop>>);

    impl Platform for Fake {
        fn windows(&self) -> Vec<WindowSnapshot> {
            self.0.borrow().windows.clone()
        }
        fn inspect(&self, id: WindowId) -> Option<WindowSnapshot> {
            self.0.borrow().windows.iter().find(|w| w.id == id).cloned()
        }
        fn monitors(&self) -> Vec<Monitor> {
            self.0.borrow().monitors.clone()
        }
        fn foreground(&self) -> Option<WindowId> {
            self.0.borrow().foreground
        }
    }

    fn start(windows: Vec<WindowSnapshot>) -> (Fake, Engine<Fake>) {
        let fake = Fake::default();
        fake.0.borrow_mut().windows = windows;
        let engine = Engine::new(fake.clone(), Rules::default(), Mode::Compatible);
        (fake, engine)
    }

    fn ids(engine: &Engine<Fake>) -> Vec<isize> {
        engine.windows().map(|(w, _)| w.id.0).collect()
    }

    #[test]
    fn startup_sees_existing_windows() {
        let (_, engine) = start(vec![WindowSnapshot::sample(2), WindowSnapshot::sample(1)]);
        assert_eq!(ids(&engine), [1, 2]);
    }

    #[test]
    fn windows_appear_and_disappear() {
        let (fake, mut engine) = start(vec![]);
        fake.0.borrow_mut().windows.push(WindowSnapshot::sample(7));
        engine.handle(PlatformEvent::WindowChanged(WindowId(7)));
        assert_eq!(ids(&engine), [7]);

        fake.0.borrow_mut().windows.clear();
        engine.handle(PlatformEvent::WindowChanged(WindowId(7)));
        assert!(ids(&engine).is_empty());
    }

    #[test]
    fn events_for_unknown_windows_are_harmless() {
        let (_, mut engine) = start(vec![WindowSnapshot::sample(1)]);
        engine.handle(PlatformEvent::WindowChanged(WindowId(999)));
        assert_eq!(ids(&engine), [1]);
    }

    #[test]
    fn recycled_identifiers_take_the_new_windows_data() {
        let (fake, mut engine) = start(vec![WindowSnapshot::sample(1)]);
        fake.0.borrow_mut().windows[0].process = "other.exe".into();
        fake.0.borrow_mut().windows[0].owned = true;
        engine.handle(PlatformEvent::WindowChanged(WindowId(1)));
        let (window, disposition) = engine.windows().next().unwrap();
        assert_eq!(window.process, "other.exe");
        assert_eq!(disposition.as_str(), "float:owned");
    }

    #[test]
    fn focus_follows_the_platform_and_may_be_absent() {
        let (fake, mut engine) = start(vec![WindowSnapshot::sample(1)]);
        assert_eq!(engine.focused(), None);
        fake.0.borrow_mut().foreground = Some(WindowId(1));
        engine.handle(PlatformEvent::ForegroundChanged);
        assert_eq!(engine.focused(), Some(WindowId(1)));
        fake.0.borrow_mut().foreground = None;
        engine.handle(PlatformEvent::ForegroundChanged);
        assert_eq!(engine.focused(), None);
    }

    #[test]
    fn display_changes_refresh_monitors_and_drop_missed_closures() {
        let (fake, mut engine) = start(vec![WindowSnapshot::sample(1), WindowSnapshot::sample(2)]);
        {
            let mut desktop = fake.0.borrow_mut();
            desktop.windows.remove(0);
            desktop.monitors.push(Monitor {
                id: MonitorId(5),
                name: "new".into(),
                bounds: Rect::from_edges(-1920, 0, 0, 1080),
                work_area: Rect::from_edges(-1920, 0, 0, 1032),
                dpi: 144,
                primary: false,
            });
        }
        engine.handle(PlatformEvent::DesktopChanged);
        assert_eq!(ids(&engine), [2]);
        assert_eq!(engine.monitors().len(), 1);
    }

    #[test]
    fn new_rules_reclassify_existing_windows() {
        let (_, mut engine) = start(vec![WindowSnapshot::sample(1)]);
        engine.set_rules(Rules {
            ignore_classes: vec!["App".into()],
            ..Rules::default()
        });
        assert_eq!(
            engine.windows().next().unwrap().1.as_str(),
            "ignore:user-rule"
        );
        engine.set_rules(Rules::default());
        assert_eq!(engine.windows().next().unwrap().1, Disposition::Tile);
    }

    #[test]
    fn pausing_keeps_the_picture_current() {
        let (fake, mut engine) = start(vec![]);
        engine.set_mode(Mode::Paused);
        fake.0.borrow_mut().windows.push(WindowSnapshot::sample(3));
        engine.handle(PlatformEvent::WindowChanged(WindowId(3)));
        engine.set_mode(Mode::Compatible);
        assert_eq!(ids(&engine), [3]);
    }
}
