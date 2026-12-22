//! The systemd user service that starts `tachy daemon` with the desktop.
//!
//! It holds the full path of this program, since Colony installs programs
//! outside `PATH` and may move them. [`Service::install`] is called at each
//! launch and writes the path again when it changed.

use super::program;
use crate::NAME;
use colony_ui::paths::locate;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const UNIT: &str = "tachy.service";
/// The daemon ends with it when a new try would change nothing.
pub const NO_NEW_TRY: u8 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// It runs, and will start with the next session.
    Active,
    /// Installed, but stopped or disabled by hand, or it cannot run here.
    Stopped,
    /// Installed for another program file, or by another version.
    Outdated,
    Missing,
    /// No systemd: the daemon has to be started by the desktop.
    Unsupported,
}

#[derive(Debug, Clone)]
pub struct Service {
    /// The folder of the units of this user.
    folder: PathBuf,
    program: PathBuf,
    systemctl: PathBuf,
}

impl Service {
    /// The service of this user, for the program that is running.
    pub fn of_user() -> io::Result<Self> {
        // `<config>/Colony/Tachy`, two folders below the config root.
        let config = locate::config_dir(NAME)?;
        let root = config.ancestors().nth(2).unwrap_or(&config);
        Ok(Self {
            folder: root.join("systemd").join("user"),
            program: program::path()?,
            systemctl: "systemctl".into(),
        })
    }

    /// Writes the unit if it is missing or different, and starts it. A healthy
    /// service is left alone.
    pub fn install(&self) -> io::Result<()> {
        if self.state() == State::Active {
            return Ok(());
        }
        let text = self.text()?;
        fs::create_dir_all(&self.folder)?;
        fs::write(self.folder.join(UNIT), text)?;
        self.systemctl(&["daemon-reload"])?;
        // `reenable` and not `enable`, which keeps links that lead elsewhere.
        self.systemctl(&["reenable", UNIT])?;
        // One that stopped too often is not started again without this.
        let _ = self.systemctl(&["reset-failed", UNIT]);
        self.systemctl(&["restart", UNIT])
    }

    /// Stops the daemon and removes the unit.
    pub fn remove(&self) -> io::Result<()> {
        if matches!(self.state(), State::Unsupported | State::Missing) {
            return Ok(());
        }
        self.systemctl(&["disable", "--now", UNIT])?;
        fs::remove_file(self.folder.join(UNIT))?;
        self.systemctl(&["daemon-reload"])
    }

    pub fn state(&self) -> State {
        if !self.has_systemd() {
            return State::Unsupported;
        }
        let Ok(found) = fs::read_to_string(self.folder.join(UNIT)) else {
            return State::Missing;
        };
        if !self.text().is_ok_and(|text| text == found) {
            return State::Outdated;
        }
        let is = |question| self.systemctl(&[question, UNIT]).is_ok();
        if is("is-active") && is("is-enabled") {
            State::Active
        } else {
            State::Stopped
        }
    }

    fn has_systemd(&self) -> bool {
        cfg!(target_os = "linux") && self.systemctl(&["show", "--property=Version"]).is_ok()
    }

    fn systemctl(&self, arguments: &[&str]) -> io::Result<()> {
        let output = Command::new(&self.systemctl)
            .arg("--user")
            .args(arguments)
            .stdin(Stdio::null())
            .output()?;
        if output.status.success() {
            return Ok(());
        }
        Err(io::Error::other(format!(
            "systemctl --user {}: {}",
            arguments.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        )))
    }

    fn text(&self) -> io::Result<String> {
        Ok(format!(
            "\
[Unit]
Description=Tachy, clipboard history
PartOf=graphical-session.target
After=graphical-session.target

[Service]
ExecStart={} daemon
Restart=on-failure
RestartSec=3
RestartPreventExitStatus={NO_NEW_TRY}

[Install]
WantedBy=graphical-session.target
",
            quoted(&self.program)?
        ))
    }
}

/// Quotes a path for ExecStart. `%` starts a specifier there; `$` is safe, as
/// systemd expands no variable in the name of the program. It refuses the
/// characters below whatever the quoting.
fn quoted(program: &Path) -> io::Result<String> {
    program
        .to_str()
        .filter(|text| !text.contains(['\'', '"', '\\', '*', '?', '[', '\n']))
        .map(|text| format!("\"{}\"", text.replace('%', "%%")))
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "systemd cannot start a program with such a path: {}",
                    program.display()
                ),
            )
        })
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A systemctl that writes down its arguments. The service is active, or
    /// enabled, while the file of that name exists.
    fn service(root: &Path) -> Service {
        let systemctl = root.join("systemctl");
        let text = format!(
            "#!/bin/sh\ncd '{}'\necho \"$*\" >> calls\ncase \"$2\" in\n\
             is-active) [ -e active ];;\nis-enabled) [ -e enabled ];;\n\
             reenable) touch enabled;;\nrestart) touch active;;\n\
             disable) rm -f active enabled;;\nesac\n",
            root.display()
        );
        fs::write(&systemctl, text).unwrap();
        fs::set_permissions(&systemctl, fs::Permissions::from_mode(0o755)).unwrap();
        Service {
            folder: root.join("units"),
            program: "/opt/My $Apps/100%/tachy".into(),
            systemctl,
        }
    }

    #[test]
    fn the_unit_is_written_repaired_and_removed() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        let mut service = service(root);
        let unit = || fs::read_to_string(root.join("units").join(UNIT)).unwrap();
        let calls = || fs::read_to_string(root.join("calls")).unwrap();

        assert_eq!(service.state(), State::Missing);
        service.install().unwrap();
        assert_eq!(service.state(), State::Active);
        assert!(unit().contains("ExecStart=\"/opt/My $Apps/100%%/tachy\" daemon\n"));
        assert!(unit().contains("RestartPreventExitStatus=3\n"));

        // Installed again at each launch, it does not restart a healthy daemon.
        fs::remove_file(root.join("calls")).unwrap();
        service.install().unwrap();
        assert!(!calls().contains("restart"));

        service.program = "/opt/new/tachy".into();
        assert_eq!(service.state(), State::Outdated);
        service.install().unwrap();
        assert!(unit().contains("\"/opt/new/tachy\" daemon"));
        assert!(calls().contains("--user restart tachy.service"));

        fs::remove_file(root.join("active")).unwrap();
        assert_eq!(service.state(), State::Stopped);

        service.remove().unwrap();
        assert_eq!(service.state(), State::Missing);
        service.remove().unwrap();
    }

    #[test]
    fn without_systemd_nothing_is_written() {
        let root = tempfile::tempdir().unwrap();
        let service = Service {
            systemctl: root.path().join("missing"),
            ..service(root.path())
        };
        assert_eq!(service.state(), State::Unsupported);
        assert!(service.remove().is_ok());
    }

    #[test]
    fn a_path_that_systemd_refuses_is_an_error() {
        assert!(quoted(Path::new("/opt/it's/tachy")).is_err());
        assert!(quoted(Path::new("/opt/a\nb")).is_err());
        assert_eq!(quoted(Path::new("/opt/a b")).unwrap(), "\"/opt/a b\"");
    }
}
