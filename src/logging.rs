//! The logs: one file for the window and one for the daemon, and stderr. What
//! was copied is never written there.

use crate::NAME;
use colony_ui::paths;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::writer::MakeWriterExt;

/// Whose log. The window and the daemon run at the same time, and each starts
/// its file over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Log {
    Window,
    Daemon,
}

impl Log {
    fn file(self) -> &'static str {
        match self {
            Self::Window => concat!(env!("CARGO_PKG_NAME"), ".log"),
            Self::Daemon => "daemon.log",
        }
    }

    /// Where the log is, found without creating anything.
    pub fn path(self) -> Option<PathBuf> {
        let folder = paths::locate::data_dir(NAME).ok()?;
        Some(folder.join(self.file()))
    }
}

/// Before the reason for which the daemon ends.
pub const STOPPED: &str = "stopped: ";

/// Why a daemon that was started at this time has ended, from its log.
pub fn reason_to_stop(log: &Path, started: SystemTime) -> Option<String> {
    let written = fs::metadata(log).and_then(|log| log.modified()).ok()?;
    let log = fs::read_to_string(log).ok()?;
    let (_, reason) = log.lines().last()?.split_once(STOPPED)?;
    (written >= started).then(|| reason.to_string())
}

/// Starts logging, in a file that holds one run and starts empty at each
/// launch. A desktop launch has no terminal, and a Windows build no console,
/// so stderr alone would reach nobody. `RUST_LOG` replaces the default filter.
pub fn init(log: Log) {
    // iced and wgpu are chatty at info, so only their warnings are kept.
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new(concat!("warn,", env!("CARGO_CRATE_NAME"), "=info")));
    let builder = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false);

    match paths::data_dir(NAME).and_then(|dir| File::create(dir.join(log.file()))) {
        Ok(file) => builder
            .with_writer(Mutex::new(file).and(std::io::stderr))
            .init(),
        Err(error) => {
            builder.with_writer(std::io::stderr).init();
            tracing::warn!("no log file, stderr only: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn the_reason_is_the_last_line_of_a_log_of_this_time() {
        let folder = tempfile::tempdir().unwrap();
        let log = folder.path().join("daemon.log");
        let start = SystemTime::now() - Duration::from_secs(5);
        assert_eq!(reason_to_stop(&log, start), None);
        fs::write(
            &log,
            "INFO a\nERROR tachy::cli: stopped: Le disque est plein.\n",
        )
        .unwrap();
        let reason = Some("Le disque est plein.".to_string());
        assert_eq!(reason_to_stop(&log, start), reason);
        let later = SystemTime::now() + Duration::from_secs(5);
        assert_eq!(reason_to_stop(&log, later), None, "of an older daemon");
        fs::write(&log, "INFO following the clipboard\n").unwrap();
        assert_eq!(reason_to_stop(&log, start), None);
    }
}
