//! Which program a copy probably comes from: the one that had the keyboard.
//! Wayland does not say who copied. Only Hyprland is asked for now.

use super::card::Source;
use super::hyprland;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::process::{Pid, PidfdFlags, pidfd_open};
use std::fs;
use std::io::{PipeWriter, pipe};
use std::os::fd::OwnedFd;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Default)]
pub struct Origin {
    pub source: Option<Source>,
    pub owner: Option<Owner>,
}

pub fn now() -> Origin {
    let Some(window) = hyprland::active_window() else {
        return Origin::default();
    };
    Origin {
        owner: Process::open(window.pid).and_then(Owner::watch),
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

/// The program that seems to own a copy, followed for as long as this lives.
#[derive(Debug)]
pub struct Owner {
    process: Arc<Process>,
    ended: Arc<OnceLock<Instant>>,
    /// Closed with this, which ends the thread that waits.
    _open: PipeWriter,
}

impl Owner {
    /// The desktop needs a moment to see that a program has ended, and the
    /// daemon one more to hear of it.
    const NEWS: Duration = Duration::from_millis(500);

    pub fn watch(process: Process) -> Option<Self> {
        let (closed, open) = pipe().ok()?;
        let process = Arc::new(process);
        let ended = Arc::new(OnceLock::new());
        let (watched, end) = (process.clone(), ended.clone());
        thread::spawn(move || {
            let mut either = [
                PollFd::new(&watched.0, PollFlags::IN),
                PollFd::new(&closed, PollFlags::IN),
            ];
            if poll(&mut either, None).is_ok() && !either[0].revents().is_empty() {
                let _ = end.set(Instant::now());
            }
        });
        Some(Self {
            process,
            ended,
            _open: open,
        })
    }

    /// Whether the clipboard became empty, at that time, because this program
    /// ended. It can take `patience` more to end. One that had ended while the
    /// copy was still there did not make it: another program did, and took it
    /// back.
    pub fn took_its_copy_along(&self, emptied: Instant, patience: Duration) -> bool {
        self.process.ends_within(patience)
            && self
                .ended
                .get()
                .is_none_or(|ended| *ended + Self::NEWS >= emptied)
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

    #[test]
    fn a_copy_that_stays_after_the_program_was_not_its_own() {
        let mut child = Command::new("cat").stdin(Stdio::piped()).spawn().unwrap();
        let owner = Owner::watch(Process::open(child.id() as i32).unwrap()).unwrap();
        let start = Instant::now();
        assert!(!owner.took_its_copy_along(start, Duration::from_millis(20)));
        drop(child.stdin.take());
        assert!(owner.took_its_copy_along(start, Duration::from_secs(5)));
        child.wait().unwrap();
        let later = Instant::now() + Owner::NEWS * 2;
        while owner.ended.get().is_none() {
            thread::sleep(Duration::from_millis(1));
        }
        assert!(!owner.took_its_copy_along(later, Duration::ZERO));
    }
}
