use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::panic;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rheo_config::LogLevel;
use tracing::Level;

/// Size at which the log is rotated. One old file is kept.
const MAX_BYTES: u64 = 1024 * 1024;

/// Sends log records to `path` and to the console, and records panics.
pub(crate) fn init(path: &Path, level: LogLevel) {
    let level = match level {
        LogLevel::Error => Level::ERROR,
        LogLevel::Warn => Level::WARN,
        LogLevel::Info => Level::INFO,
        LogLevel::Debug => Level::DEBUG,
    };
    let file = match RotatingFile::open(path.to_path_buf(), MAX_BYTES) {
        Ok(file) => Some(file),
        Err(error) => {
            eprintln!("rheo: cannot write {}: {error}", path.display());
            None
        }
    };
    // Fails only if a subscriber already exists, which would also do.
    let _ = tracing_subscriber::fmt()
        .with_max_level(level)
        .with_writer(Mutex::new(Output { file }))
        .try_init();
    panic::set_hook(Box::new(|details| tracing::error!(%details, "panic")));
}

/// Console plus file. Failing to log must never stop the engine.
struct Output {
    file: Option<RotatingFile>,
}

impl Write for Output {
    fn write(&mut self, record: &[u8]) -> io::Result<usize> {
        let _ = io::stderr().write_all(record);
        if let Some(file) = &mut self.file {
            let _ = file.append(record);
        }
        Ok(record.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct RotatingFile {
    path: PathBuf,
    file: File,
    size: u64,
    limit: u64,
}

impl RotatingFile {
    fn open(path: PathBuf, limit: u64) -> io::Result<Self> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        let size = file.metadata()?.len();
        Ok(Self {
            path,
            file,
            size,
            limit,
        })
    }

    fn append(&mut self, record: &[u8]) -> io::Result<()> {
        if self.size >= self.limit {
            // If another program holds the file, keep writing to it and retry
            // after another `limit` bytes.
            self.size = 0;
            if fs::rename(&self.path, self.path.with_extension("log.1")).is_ok() {
                self.file = OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&self.path)?;
            }
        }
        self.file.write_all(record)?;
        self.size += record.len() as u64;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_rotates_and_never_exceeds_two_files() {
        let dir = std::env::temp_dir().join(format!("rheo-log-{}", std::process::id()));
        let mut log = RotatingFile::open(dir.join("logs").join("rheo.log"), 10).unwrap();
        for record in ["aaaaaaaaaa\n", "bbbbbbbbbb\n", "c\n"] {
            log.append(record.as_bytes()).unwrap();
        }
        let read = |name: &str| fs::read_to_string(dir.join("logs").join(name)).unwrap();
        assert_eq!(read("rheo.log"), "c\n");
        assert_eq!(read("rheo.log.1"), "bbbbbbbbbb\n");
        assert_eq!(fs::read_dir(dir.join("logs")).unwrap().count(), 2);
        drop(log);
        fs::remove_dir_all(dir).unwrap();
    }
}
