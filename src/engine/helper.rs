//! A program that works for Tachy in the background: it gets something, answers and
//! ends. It has a time, a low priority, and can be stopped.

use rustix::process::{Pid, Signal, kill_process_group, setpriority_process};
use std::io::{self, Read, Write};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug)]
pub enum Trouble {
    NotStarted(io::Error),
    TooLong,
    /// By the user.
    Stopped,
    /// What it said last.
    Failed(String),
}

/// Stops the work that has it, from any thread.
#[derive(Debug, Clone, Default)]
pub struct Leash(Arc<Mutex<Work>>);

#[derive(Debug, Default)]
struct Work {
    /// The program that runs now, with those that it started.
    group: Option<Pid>,
    is_stopped: bool,
}

impl Leash {
    fn work(&self) -> MutexGuard<'_, Work> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Nothing of the work is left when this returns.
    pub fn stop(&self) {
        let mut work = self.work();
        work.is_stopped = true;
        end(work.group.take());
    }

    pub fn is_stopped(&self) -> bool {
        self.work().is_stopped
    }
}

fn end(group: Option<Pid>) {
    if let Some(group) = group {
        let _ = kill_process_group(group, Signal::KILL);
    }
}

/// The largest answer that is read, and as much of the complaints.
const LONGEST: u64 = 8 * 1024 * 1024;
const LONGEST_COMPLAINT: u64 = 16 * 1024;
/// Between two looks at a program that works.
const ROUND: Duration = Duration::from_millis(10);
/// For the last words of one that has ended.
const LAST_WORDS: Duration = Duration::from_secs(1);

/// Gives `input` to a program, and returns what it answers.
pub fn run(
    mut command: Command,
    input: Vec<u8>,
    limit: Duration,
    leash: &Leash,
) -> Result<Vec<u8>, Trouble> {
    let start = Instant::now();
    let mut program = {
        // Held until the program is known, or it could not be stopped.
        let mut work = leash.work();
        if work.is_stopped {
            return Err(Trouble::Stopped);
        }
        let program = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .spawn()
            .map_err(Trouble::NotStarted)?;
        work.group = Some(Pid::from_child(&program));
        program
    };
    // The user is doing something else.
    let _ = setpriority_process(Some(Pid::from_child(&program)), 15);
    if let Some(mut pipe) = program.stdin.take() {
        // One that ends early does not read it all.
        thread::spawn(move || pipe.write_all(&input));
    }
    let answer = read(program.stdout.take(), LONGEST);
    let complaint = read(program.stderr.take(), LONGEST_COMPLAINT);

    let status = wait(&mut program, start + limit, leash)?;
    let last_words = |pipe: &Receiver<Vec<u8>>| pipe.recv_timeout(LAST_WORDS).unwrap_or_default();
    if status.success() {
        return Ok(last_words(&answer));
    }
    let said = String::from_utf8_lossy(&last_words(&complaint)).into_owned();
    let last = said.lines().map(str::trim).rfind(|line| !line.is_empty());
    Err(Trouble::Failed(
        last.map_or_else(|| status.to_string(), str::to_string),
    ))
}

fn read(pipe: Option<impl Read + Send + 'static>, limit: u64) -> Receiver<Vec<u8>> {
    let (sender, receiver) = channel();
    if let Some(pipe) = pipe {
        thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = pipe.take(limit).read_to_end(&mut bytes);
            let _ = sender.send(bytes);
        });
    }
    receiver
}

/// Waits for the end, whoever brings it.
fn wait(program: &mut Child, until: Instant, leash: &Leash) -> Result<ExitStatus, Trouble> {
    loop {
        // Its number is not given to another program before it is waited for here.
        let mut work = leash.work();
        let is_late = Instant::now() >= until;
        let has_ended = program.try_wait().map_err(Trouble::NotStarted)?;
        if (work.is_stopped || is_late) && has_ended.is_none() {
            end(work.group.take());
        }
        if let Some(status) = has_ended {
            work.group = None;
            return if work.is_stopped {
                Err(Trouble::Stopped)
            } else {
                Ok(status)
            };
        }
        let is_stopped = work.is_stopped;
        drop(work);
        if is_stopped || is_late {
            let _ = program.wait();
            return Err(if is_stopped {
                Trouble::Stopped
            } else {
                Trouble::TooLong
            });
        }
        thread::sleep(ROUND);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sh(script: &str) -> Command {
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        command
    }

    const LONG: Duration = Duration::from_secs(20);

    #[test]
    fn a_program_gets_its_input_and_answers() {
        let input = vec![b'x'; 300_000];
        let answer = run(sh("cat; echo end"), input, LONG, &Leash::default()).unwrap();
        assert_eq!(answer.len(), 300_004);
        assert!(answer.ends_with(b"xend\n"));
        // It does not read what it gets.
        let answer = run(
            sh("echo quick"),
            vec![0; 3_000_000],
            LONG,
            &Leash::default(),
        );
        assert_eq!(answer.unwrap(), b"quick\n");
    }

    #[test]
    fn a_failure_has_its_last_words() {
        let script = "echo first >&2; echo ' the reason ' >&2; echo >&2; exit 3";
        let failed = run(sh(script), Vec::new(), LONG, &Leash::default());
        assert!(matches!(failed, Err(Trouble::Failed(words)) if words == "the reason"));
        let silent = run(sh("exit 3"), Vec::new(), LONG, &Leash::default());
        assert!(matches!(silent, Err(Trouble::Failed(words)) if words.contains('3')));
        let missing = Command::new("/nowhere/at/all");
        let missing = run(missing, Vec::new(), LONG, &Leash::default());
        assert!(matches!(missing, Err(Trouble::NotStarted(_))));
    }

    /// The numbers of a program and of the one that it started.
    fn numbers(file: &std::path::Path) -> Vec<i32> {
        let start = Instant::now();
        loop {
            let text = std::fs::read_to_string(file).unwrap_or_default();
            let found: Vec<i32> = text.lines().filter_map(|it| it.parse().ok()).collect();
            if found.len() == 2 {
                return found;
            }
            assert!(start.elapsed() < LONG, "it never started");
            thread::sleep(ROUND);
        }
    }

    fn is_there(number: i32) -> bool {
        // A zombie has ended too.
        let status = std::fs::read_to_string(format!("/proc/{number}/stat"));
        status.is_ok_and(|status| !status.contains(") Z "))
    }

    #[test]
    fn one_that_never_ends_is_ended_with_those_it_started() {
        let folder = tempfile::tempdir().unwrap();
        let script = |file: &std::path::Path| {
            sh(&format!(
                "sleep 100 & printf '%s\\n' $$ $! > {}; wait",
                file.display()
            ))
        };
        let late = folder.path().join("late");
        let start = Instant::now();
        let limit = Duration::from_millis(700);
        let ended = run(script(&late), Vec::new(), limit, &Leash::default());
        assert!(matches!(ended, Err(Trouble::TooLong)));
        assert!(start.elapsed() < LONG);

        let (stopped, leash) = (folder.path().join("stopped"), Leash::default());
        let (command, held) = (script(&stopped), leash.clone());
        let work = thread::spawn(move || run(command, Vec::new(), LONG * 5, &held));
        let all = [numbers(&late), numbers(&stopped)].concat();
        leash.stop();
        assert!(matches!(work.join().unwrap(), Err(Trouble::Stopped)));
        let start = Instant::now();
        while all.iter().any(|number| is_there(*number)) {
            assert!(start.elapsed() < LONG, "something is left");
            thread::sleep(ROUND);
        }
        // Nothing starts with a leash that was used up.
        let again = run(sh("echo"), Vec::new(), LONG, &leash);
        assert!(matches!(again, Err(Trouble::Stopped)));
    }
}
