//! Which program a copy probably comes from: the one that had the keyboard.
//! Wayland does not say who copied. Only Hyprland is asked for now.

use super::card::Source;
use super::hyprland;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::process::{Pid, PidfdFlags, pidfd_open};
use std::fs;
use std::os::fd::OwnedFd;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Default)]
pub struct Origin {
    pub source: Option<Source>,
    pub process: Option<Process>,
}

pub fn now() -> Origin {
    let Some(window) = hyprland::active_window() else {
        return Origin::default();
    };
    Origin {
        process: Process::open(window.pid),
        source: (!window.class.is_empty()).then(|| Source {
            name: name_of(&window.class),
            class: window.class,
        }),
    }
}

/// A program that runs or has ended. Its number can be given to another one,
/// this cannot.
#[derive(Debug)]
pub struct Process(OwnedFd);

impl Process {
    pub fn open(pid: i32) -> Option<Self> {
        pidfd_open(Pid::from_raw(pid)?, PidfdFlags::empty())
            .ok()
            .map(Self)
    }

    /// Waits for its end, no longer than `patience`.
    pub fn ends_within(&self, patience: Duration) -> bool {
        let patience = Timespec::try_from(patience).expect("a few seconds");
        matches!(
            poll(&mut [PollFd::new(&self.0, PollFlags::IN)], Some(&patience)),
            Ok(1..)
        )
    }
}

/// The name that the desktop shows for the windows of this class.
fn name_of(class: &str) -> String {
    let named = (!class.contains('/'))
        .then(|| {
            application_folders().iter().find_map(|folder| {
                [class.to_string(), class.to_lowercase()]
                    .iter()
                    .find_map(|id| fs::read_to_string(folder.join(format!("{id}.desktop"))).ok())
            })
        })
        .flatten()
        .and_then(|entry| name_in(&entry));
    named.unwrap_or_else(|| {
        // "org.wezfurlong.wezterm": the last part is the program.
        let last = class.rsplit('.').next().unwrap_or(class);
        let mut letters = last.chars();
        letters.next().map_or_else(String::new, |first| {
            first.to_uppercase().chain(letters).collect()
        })
    })
}

fn name_in(entry: &str) -> Option<String> {
    entry
        .lines()
        .skip_while(|line| line.trim() != "[Desktop Entry]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .find_map(|line| line.strip_prefix("Name=").map(str::trim))
        .filter(|name| !name.is_empty())
        .map(str::to_string)
}

fn application_folders() -> Vec<PathBuf> {
    let variable = |name| std::env::var(name).ok().filter(|value| !value.is_empty());
    let own = variable("XDG_DATA_HOME")
        .or_else(|| variable("HOME").map(|home| format!("{home}/.local/share")));
    let shared =
        variable("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".to_string());
    own.iter()
        .map(String::as_str)
        .chain(shared.split(':'))
        .map(|folder| PathBuf::from(folder).join("applications"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    #[test]
    fn a_program_without_an_entry_is_named_after_its_class() {
        assert_eq!(name_of("org.example.nothing-like-it"), "Nothing-like-it");
        assert_eq!(name_of("../../../etc/passwd"), "/etc/passwd");
        assert_eq!(name_of("élan-that-is-not-there"), "Élan-that-is-not-there");
    }

    #[test]
    fn the_name_comes_from_the_entry_and_not_from_its_actions() {
        let entry = "# comment\n[Desktop Entry]\nType=Application\nName[fr]=Fichiers\n\
                     Name=Files\n[Desktop Action new]\nName=New window\n";
        assert_eq!(name_in(entry).as_deref(), Some("Files"));
        assert_eq!(name_in("[Desktop Entry]\n[Desktop Action a]\nName=b"), None);
        assert_eq!(name_in(""), None);
    }

    #[test]
    fn the_end_of_a_program_is_seen() {
        let mut child = Command::new("cat")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let process = Process::open(child.id() as i32).unwrap();
        assert!(!process.ends_within(Duration::from_millis(20)));
        drop(child.stdin.take());
        assert!(process.ends_within(Duration::from_secs(5)));
        child.wait().unwrap();
        assert!(process.ends_within(Duration::ZERO), "and it stays ended");
        assert!(Process::open(0).is_none());
    }
}
