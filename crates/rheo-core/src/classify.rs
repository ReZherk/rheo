use crate::WindowSnapshot;

/// What Rheo should do with a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Disposition {
    /// Takes part in tiling.
    Tile,
    /// Managed, but keeps its own size and position.
    Float(FloatReason),
    /// Never touched.
    Ignore(IgnoreReason),
}

/// Why a window floats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloatReason {
    /// Has an owner window: a dialog or a popup.
    Owned,
    /// The application does not allow resizing.
    FixedSize,
    /// Covers a whole monitor: a game, a video or a presentation.
    Fullscreen,
    /// The user took it out of the layout.
    User,
}

/// Why a window is ignored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IgnoreReason {
    /// Hidden by the compositor.
    Cloaked,
    /// Part of the desktop shell.
    SystemSurface,
    /// Excluded by the user's configuration.
    UserRule,
    /// Tool window.
    ToolWindow,
    /// Overlay that refuses activation.
    NoActivate,
    /// Covers no pixels.
    Empty,
    /// The user listed the applications to manage, and this is not one.
    NotSelected,
    /// Windows does not let Rheo move it; typical of elevated applications.
    AccessDenied,
}

impl Disposition {
    /// Stable machine-readable name, used by the CLI and logs.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tile => "tile",
            Self::Float(FloatReason::Owned) => "float:owned",
            Self::Float(FloatReason::FixedSize) => "float:fixed-size",
            Self::Float(FloatReason::Fullscreen) => "float:fullscreen",
            Self::Float(FloatReason::User) => "float:user",
            Self::Ignore(reason) => match reason {
                IgnoreReason::Cloaked => "ignore:cloaked",
                IgnoreReason::SystemSurface => "ignore:system-surface",
                IgnoreReason::UserRule => "ignore:user-rule",
                IgnoreReason::ToolWindow => "ignore:tool-window",
                IgnoreReason::NoActivate => "ignore:no-activate",
                IgnoreReason::Empty => "ignore:empty",
                IgnoreReason::NotSelected => "ignore:not-selected",
                IgnoreReason::AccessDenied => "ignore:access-denied",
            },
        }
    }
}

/// User rules that influence classification.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rules {
    /// When not empty, the only executables to manage. Case-insensitive.
    pub only_processes: Vec<String>,
    /// Executable names to ignore, compared case-insensitively.
    pub ignore_processes: Vec<String>,
    /// Window classes to ignore, compared exactly.
    pub ignore_classes: Vec<String>,
}

impl Rules {
    /// Decides what to do with `window`. The first matching rule wins.
    pub fn classify(&self, window: &WindowSnapshot) -> Disposition {
        use IgnoreReason as I;
        let ignored = if window.system_surface {
            Some(I::SystemSurface)
        } else if window.cloaked {
            Some(I::Cloaked)
        } else if !self.only_processes.is_empty() && !lists(&self.only_processes, window) {
            Some(I::NotSelected)
        } else if self.ignore_classes.contains(&window.class)
            || lists(&self.ignore_processes, window)
        {
            Some(I::UserRule)
        } else if window.tool_window && !window.app_window {
            Some(I::ToolWindow)
        } else if window.no_activate && !window.app_window {
            Some(I::NoActivate)
        } else if window.frame.is_empty() && !window.minimized {
            Some(I::Empty)
        } else {
            None
        };
        match ignored {
            Some(reason) => Disposition::Ignore(reason),
            None if window.owner.is_some() => Disposition::Float(FloatReason::Owned),
            None if window.fullscreen => Disposition::Float(FloatReason::Fullscreen),
            None if !window.resizable => Disposition::Float(FloatReason::FixedSize),
            None => Disposition::Tile,
        }
    }
}

fn lists(processes: &[String], window: &WindowSnapshot) -> bool {
    processes
        .iter()
        .any(|name| name.to_lowercase() == window.process.to_lowercase())
}

#[cfg(test)]
mod tests {
    use rheo_layout::Rect;

    use super::*;

    fn classify(change: impl FnOnce(&mut WindowSnapshot)) -> &'static str {
        let mut window = WindowSnapshot::sample(1);
        change(&mut window);
        Rules::default().classify(&window).as_str()
    }

    #[test]
    fn ordinary_windows_tile() {
        assert_eq!(classify(|_| {}), "tile");
    }

    #[test]
    fn dialogs_and_fixed_windows_float() {
        assert_eq!(
            classify(|w| w.owner = Some(crate::WindowId(2))),
            "float:owned"
        );
        assert_eq!(classify(|w| w.resizable = false), "float:fixed-size");
    }

    #[test]
    fn unmanageable_windows_are_ignored_with_a_reason() {
        assert_eq!(classify(|w| w.cloaked = true), "ignore:cloaked");
        assert_eq!(
            classify(|w| w.system_surface = true),
            "ignore:system-surface"
        );
        assert_eq!(classify(|w| w.tool_window = true), "ignore:tool-window");
        assert_eq!(classify(|w| w.no_activate = true), "ignore:no-activate");
        assert_eq!(classify(|w| w.frame = Rect::default()), "ignore:empty");
    }

    #[test]
    fn app_window_style_overrides_tool_and_no_activate() {
        let disposition = classify(|w| {
            w.tool_window = true;
            w.no_activate = true;
            w.app_window = true;
        });
        assert_eq!(disposition, "tile");
    }

    #[test]
    fn minimized_windows_stay_managed() {
        let disposition = classify(|w| {
            w.minimized = true;
            w.frame = Rect::default();
        });
        assert_eq!(disposition, "tile");
    }

    #[test]
    fn fullscreen_windows_are_left_alone() {
        assert_eq!(classify(|w| w.fullscreen = true), "float:fullscreen");
    }

    #[test]
    fn a_selection_excludes_everything_else() {
        let window = WindowSnapshot::sample(1);
        let select = |name: &str| Rules {
            only_processes: vec![name.into()],
            ..Rules::default()
        };
        assert_eq!(select("App.EXE").classify(&window), Disposition::Tile);
        assert_eq!(
            select("other.exe").classify(&window).as_str(),
            "ignore:not-selected"
        );
    }

    #[test]
    fn user_rules_match_process_ignoring_case_and_class_exactly() {
        let window = WindowSnapshot::sample(1);
        let ignored = Disposition::Ignore(IgnoreReason::UserRule);
        let by_process = Rules {
            ignore_processes: vec!["APP.exe".into()],
            ..Rules::default()
        };
        let by_class = Rules {
            ignore_classes: vec!["App".into()],
            ..Rules::default()
        };
        let other_case = Rules {
            ignore_classes: vec!["app".into()],
            ..Rules::default()
        };
        assert_eq!(by_process.classify(&window), ignored);
        assert_eq!(by_class.classify(&window), ignored);
        assert_eq!(other_case.classify(&window), Disposition::Tile);
    }
}
