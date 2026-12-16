//! Configuration schema, validation and file locations.
//!
//! Only settings that already have an effect exist here; unknown keys are
//! rejected so that a typo never fails silently.

mod edit;
mod keyboard;
mod paths;
mod workspaces;

use std::collections::BTreeMap;
use std::fmt;

use rheo_ipc::{BarModule, ThemeName};
use rheo_layout::Layout;
use serde::Deserialize;

pub use edit::{edit, written};
pub use keyboard::{Action, Binding, Change, Keyboard};
pub use paths::Paths;
pub use workspaces::{Workspace, Workspaces};

/// A file with every setting, its default and what it is for.
pub const EXAMPLE: &str = include_str!("../../../configs/rheo.example.toml");

/// Schema version understood by this build.
pub const SCHEMA_VERSION: i64 = 1;

/// Complete user configuration. Every field has a default.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Version of the schema the file was written for.
    pub schema_version: i64,
    /// Logging options.
    pub log: Log,
    /// Which windows to manage.
    pub windows: Windows,
    /// How to arrange them.
    pub tiling: Tiling,
    /// Shortcuts.
    pub keyboard: Keyboard,
    /// Colors.
    pub appearance: Appearance,
    /// The bar.
    pub bar: Bar,
    /// The dock.
    pub dock: Dock,
    /// The launcher.
    pub launcher: Launcher,
    /// Workspaces, by number as written.
    pub workspaces: Workspaces,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            log: Log::default(),
            windows: Windows::default(),
            tiling: Tiling::default(),
            keyboard: Keyboard::default(),
            appearance: Appearance::default(),
            bar: Bar::default(),
            dock: Dock::default(),
            launcher: Launcher::default(),
            workspaces: Workspaces::new(),
        }
    }
}

/// `[log]` section.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Log {
    /// Least severe level written to the log.
    pub level: LogLevel,
}

/// Log verbosity.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    /// Only failures.
    Error,
    /// Failures and degraded behaviour.
    Warn,
    /// Lifecycle messages.
    #[default]
    Info,
    /// Every desktop event.
    Debug,
}

/// `[windows]` section.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Windows {
    /// When not empty, the only executables Rheo may manage.
    pub only_processes: Vec<String>,
    /// Executable names Rheo must never manage.
    pub ignore_processes: Vec<String>,
    /// Window classes Rheo must never manage.
    pub ignore_classes: Vec<String>,
}

/// `[tiling]` section.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Tiling {
    /// Arrange windows as soon as Rheo starts.
    pub enabled: bool,
    /// Name of the layout.
    pub layout: String,
    /// Layouts for particular monitors, by device name.
    pub monitors: BTreeMap<String, String>,
    /// Separation between windows, in logical units.
    pub gap: i32,
    /// Share of the main window in `master-stack`.
    pub master_percent: u8,
}

impl Default for Tiling {
    fn default() -> Self {
        Self {
            enabled: false,
            layout: Layout::default().name().into(),
            monitors: BTreeMap::new(),
            gap: 8,
            master_percent: 50,
        }
    }
}

impl Tiling {
    /// The default layout. Validation guarantees that it exists.
    pub fn layout(&self) -> Layout {
        Layout::from_name(&self.layout).unwrap_or_default()
    }

    /// Layouts by monitor name.
    pub fn layouts(&self) -> BTreeMap<String, Layout> {
        let known = |(name, layout): (&String, &String)| {
            Layout::from_name(layout).map(|layout| (name.clone(), layout))
        };
        self.monitors.iter().filter_map(known).collect()
    }
}

/// `[appearance]` section.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Appearance {
    /// Colors of what Rheo draws.
    pub theme: ThemeName,
    /// Color of what is active, as `#RRGGBB`; empty for the one of the theme.
    pub accent: String,
}

impl Appearance {
    /// The chosen color, as `0xRRGGBB`. Validation guarantees that it is one.
    pub fn accent(&self) -> Option<u32> {
        let digits = self.accent.strip_prefix('#')?;
        let valid = digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit());
        valid.then(|| u32::from_str_radix(digits, 16).ok())?
    }
}

/// `[bar]` section.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Bar {
    /// Show the bar as soon as Rheo starts.
    pub enabled: bool,
    /// What to show on the right side, in order.
    pub modules: Vec<BarModule>,
}

impl Default for Bar {
    fn default() -> Self {
        Self {
            enabled: false,
            // Performance is left out: it has to be measured all the time.
            modules: vec![
                BarModule::Media,
                BarModule::Layout,
                BarModule::Tiling,
                BarModule::Shortcuts,
                BarModule::Network,
                BarModule::Bluetooth,
                BarModule::Volume,
                BarModule::Battery,
                BarModule::Control,
                BarModule::Clock,
            ],
        }
    }
}

/// `[dock]` section.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Dock {
    /// Show the dock as soon as Rheo starts.
    pub enabled: bool,
    /// Applications that are always there, in order: identifiers of the Start
    /// menu or paths of executables.
    pub apps: Vec<String>,
}

/// `[launcher]` section.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Launcher {
    /// Remember what is chosen, to offer it first.
    pub history: bool,
    /// Look for files too.
    pub files: bool,
}

impl Default for Launcher {
    fn default() -> Self {
        Self {
            history: true,
            files: true,
        }
    }
}

/// Why a configuration was rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    /// Not valid TOML, or a key has the wrong name or type.
    Syntax(String),
    /// Written for a schema this build does not know.
    UnsupportedVersion(i64),
    /// Well-formed, but a value makes no sense.
    Invalid(String),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax(message) => f.write_str(message.trim_end()),
            Self::UnsupportedVersion(found) => write!(
                f,
                "schema_version {found} is not supported (this build understands {SCHEMA_VERSION})"
            ),
            Self::Invalid(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for ConfigError {}

impl Config {
    /// Parses and validates a TOML document. An empty document is valid.
    pub fn parse(text: &str) -> Result<Self, ConfigError> {
        // Editors on Windows may prepend a byte-order mark.
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        // The version goes first: a file from a newer Rheo must be reported as
        // such, not as a list of unknown keys.
        let table: toml::Table = text
            .parse()
            .map_err(|e: toml::de::Error| ConfigError::Syntax(e.to_string()))?;
        if let Some(version) = table
            .get("schema_version")
            .and_then(toml::Value::as_integer)
            && version != SCHEMA_VERSION
        {
            return Err(ConfigError::UnsupportedVersion(version));
        }
        // Parsed from text again to keep line numbers in error messages.
        let config: Self = toml::from_str(text).map_err(|e| ConfigError::Syntax(e.to_string()))?;
        config.validate()?;
        Ok(config)
    }

    /// Workspaces by number.
    pub fn workspaces(&self) -> BTreeMap<u8, Workspace> {
        let known = self.workspaces.iter();
        known
            .filter_map(|(key, workspace)| Some((workspaces::number(key)?, workspace.clone())))
            .collect()
    }

    fn validate(&self) -> Result<(), ConfigError> {
        let invalid = |message: String| Err(ConfigError::Invalid(message));
        let Windows {
            only_processes,
            ignore_processes,
            ignore_classes,
        } = &self.windows;
        for (key, values, are_files) in [
            ("windows.only_processes", only_processes, true),
            ("windows.ignore_processes", ignore_processes, true),
            ("windows.ignore_classes", ignore_classes, false),
        ] {
            for value in values {
                if value.trim().is_empty() {
                    return invalid(format!("{key} contains an empty name"));
                }
                if are_files && value.contains(['\\', '/']) {
                    return invalid(format!(
                        "{key} expects file names such as \"app.exe\", not paths: {value}"
                    ));
                }
            }
        }
        let Appearance { accent, .. } = &self.appearance;
        if !accent.is_empty() && self.appearance.accent().is_none() {
            return invalid(format!(
                "appearance.accent must look like \"#5FB3A8\", not {accent:?}"
            ));
        }
        let modules = &self.bar.modules;
        for (index, module) in modules.iter().enumerate() {
            if modules[..index].contains(module) {
                return invalid(format!("bar.modules contains {module:?} twice"));
            }
        }
        let apps = &self.dock.apps;
        for (index, app) in apps.iter().enumerate() {
            if app.trim().is_empty() {
                return invalid("dock.apps contains an empty name".into());
            }
            if apps[..index].iter().any(|o| o.eq_ignore_ascii_case(app)) {
                return invalid(format!("dock.apps contains {app:?} twice"));
            }
        }
        let Tiling {
            layout,
            monitors,
            gap,
            master_percent,
            ..
        } = &self.tiling;
        for layout in monitors.values().chain([layout]) {
            if Layout::from_name(layout).is_none() {
                let names = Layout::ALL.map(Layout::name).join(", ");
                return invalid(format!(
                    "tiling: unknown layout {layout:?}; use one of {names}"
                ));
            }
        }
        if !(0..=200).contains(gap) {
            return invalid(format!("tiling.gap must be between 0 and 200, not {gap}"));
        }
        if !(10..=90).contains(master_percent) {
            return invalid(format!(
                "tiling.master_percent must be between 10 and 90, not {master_percent}"
            ));
        }
        workspaces::validate(&self.workspaces).map_err(ConfigError::Invalid)?;
        let guide = self.keyboard.guide_ms;
        if guide != 0 && !(200..=5000).contains(&guide) {
            return invalid(format!(
                "keyboard.guide_ms must be 0, or between 200 and 5000, not {guide}"
            ));
        }
        let bindings = self.keyboard.bindings();
        bindings.map_or_else(
            |problem| invalid(format!("keyboard: {problem}")),
            |_| Ok(()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_document_is_the_default() {
        assert_eq!(Config::parse("").unwrap(), Config::default());
    }

    #[test]
    fn shipped_example_is_valid_and_equals_the_defaults() {
        assert_eq!(Config::parse(EXAMPLE).unwrap(), Config::default());
    }

    #[test]
    fn partial_documents_keep_other_defaults() {
        let config = Config::parse("[log]\nlevel = \"debug\"").unwrap();
        assert_eq!(config.log.level, LogLevel::Debug);
        assert_eq!(config.windows, Windows::default());
    }

    #[test]
    fn byte_order_mark_is_accepted() {
        assert!(Config::parse("\u{feff}schema_version = 1").is_ok());
    }

    #[test]
    fn typos_are_errors_that_name_the_key() {
        let error = Config::parse("[windows]\nignore_proceses = []").unwrap_err();
        assert!(error.to_string().contains("ignore_proceses"), "{error}");
    }

    #[test]
    fn newer_schema_is_reported_before_unknown_keys() {
        let error = Config::parse("schema_version = 2\nfuture = true").unwrap_err();
        assert_eq!(error, ConfigError::UnsupportedVersion(2));
    }

    #[test]
    fn wrong_types_and_values_are_rejected() {
        assert!(matches!(
            Config::parse("schema_version = \"1\""),
            Err(ConfigError::Syntax(_))
        ));
        assert!(matches!(
            Config::parse("[log]\nlevel = \"loud\""),
            Err(ConfigError::Syntax(_))
        ));
        for invalid in [
            "ignore_classes = [\" \"]",
            "ignore_processes = ['C:\\a\\app.exe']",
        ] {
            let text = format!("[windows]\n{invalid}");
            assert!(
                matches!(Config::parse(&text), Err(ConfigError::Invalid(_))),
                "{text}"
            );
        }
    }

    #[test]
    fn tiling_values_are_checked() {
        let config = Config::parse("[tiling]\nlayout = \"grid\"\ngap = 0").unwrap();
        assert_eq!(
            (config.tiling.layout(), config.tiling.gap),
            (Layout::Grid, 0)
        );
        for invalid in [
            "layout = \"spiral\"",
            "gap = -1",
            "gap = 201",
            "master_percent = 95",
            "monitors = { a = \"x\" }",
        ] {
            let text = format!("[tiling]\n{invalid}");
            assert!(
                matches!(Config::parse(&text), Err(ConfigError::Invalid(_))),
                "{text}"
            );
        }
    }

    #[test]
    fn monitors_are_named_as_windows_does() {
        let text = "[tiling.monitors]\n'\\\\.\\DISPLAY2' = \"rows\"";
        let layouts = Config::parse(text).unwrap().tiling.layouts();
        assert_eq!(layouts.get(r"\\.\DISPLAY2"), Some(&Layout::Rows));
    }

    #[test]
    fn the_bar_shows_known_modules_once() {
        let modules = |list: &str| Config::parse(&format!("[bar]\nmodules = [{list}]"));
        let config = modules(r#""clock", "volume""#).unwrap();
        assert_eq!(config.bar.modules, [BarModule::Clock, BarModule::Volume]);
        assert!(modules("").unwrap().bar.modules.is_empty());
        assert!(modules(r#""weather""#).is_err());
        let twice = modules(r#""clock", "clock""#).unwrap_err();
        assert!(twice.to_string().contains("twice"), "{twice}");
    }

    #[test]
    fn colors_are_checked() {
        let parse = |line: &str| Config::parse(&format!("[appearance]\n{line}"));
        let config = parse("accent = \"#1f7A70\"").unwrap();
        assert_eq!(config.appearance.accent(), Some(0x1F7A70));
        assert_eq!(config.appearance.theme, ThemeName::System);
        for invalid in ["#12345", "#+12345", "red", "123456", "#é1234"] {
            assert!(
                parse(&format!("accent = \"{invalid}\"")).is_err(),
                "{invalid}"
            );
        }
        assert!(parse("theme = \"blue\"").is_err());
    }

    #[test]
    fn names_are_those_of_the_file() {
        for module in BarModule::ALL {
            let text = format!("[bar]\nmodules = [\"{}\"]", module.name());
            assert_eq!(Config::parse(&text).unwrap().bar.modules, [module]);
        }
        for theme in ThemeName::ALL {
            let text = format!("[appearance]\ntheme = \"{}\"", theme.name());
            assert_eq!(Config::parse(&text).unwrap().appearance.theme, theme);
        }
    }

    #[test]
    fn a_workspace_has_one_symbol() {
        let icon = |icon: &str| Config::parse(&format!("[workspaces.1]\nicon = \"{icon}\""));
        assert_eq!(icon("🌐").unwrap().workspaces["1"].icon, "🌐");
        assert!(icon("👩‍💻").is_ok());
        assert!(icon("too many of them").is_err());
    }
}
