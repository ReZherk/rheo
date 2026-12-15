//! Configuration schema, validation and file locations.
//!
//! Only settings that already have an effect exist here; unknown keys are
//! rejected so that a typo never fails silently.

mod paths;

use std::fmt;

use serde::Deserialize;

pub use paths::Paths;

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
    /// Window management options.
    pub windows: Windows,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            log: Log::default(),
            windows: Windows::default(),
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
    /// Executable names Rheo must never manage.
    pub ignore_processes: Vec<String>,
    /// Window classes Rheo must never manage.
    pub ignore_classes: Vec<String>,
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

    fn validate(&self) -> Result<(), ConfigError> {
        for (key, values) in [
            ("windows.ignore_processes", &self.windows.ignore_processes),
            ("windows.ignore_classes", &self.windows.ignore_classes),
        ] {
            if values.iter().any(|value| value.trim().is_empty()) {
                return Err(ConfigError::Invalid(format!(
                    "{key} contains an empty name"
                )));
            }
        }
        match self
            .windows
            .ignore_processes
            .iter()
            .find(|name| name.contains(['\\', '/']))
        {
            Some(path) => Err(ConfigError::Invalid(format!(
                "windows.ignore_processes expects file names such as \"app.exe\", not paths: {path}"
            ))),
            None => Ok(()),
        }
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
        let example = include_str!("../../../configs/rheo.example.toml");
        assert_eq!(Config::parse(example).unwrap(), Config::default());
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
}
