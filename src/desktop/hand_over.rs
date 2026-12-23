//! Gives a card to another program, once the hand is gone: its window would come
//! behind the hand otherwise.

use super::file_manager;
use crate::engine::outbox;
use crate::engine::page::web_address;
use crate::engine::places::Places;
use crate::i18n::{t, t_with};
use crate::wording;
use std::io::{self, Write};
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

/// What is given, and to whom.
#[derive(Debug, Clone)]
pub enum Gift {
    /// A picture for Photogenic, which puts what becomes of it on the clipboard.
    Annotate {
        photogenic: PathBuf,
        picture: Vec<u8>,
    },
    /// Files for Tetrapod. Those that are `made` for it, each of a name and its bytes,
    /// are written when it is their turn only: a hand that closes before leaves
    /// nothing behind.
    Send {
        tetrapod: PathBuf,
        files: Vec<PathBuf>,
        made: Vec<(String, Vec<u8>)>,
    },
    /// Addresses of files, for the file manager.
    Show(Vec<String>),
}

/// For a program to say that it cannot. One that can stays for long.
const EARLY_END: Duration = Duration::from_secs(3);
/// For it to take a picture.
const TAKING: Duration = Duration::from_secs(10);

/// How a program that was started is doing.
enum Started {
    Ended,
    Runs(Child),
}

impl Gift {
    /// Returns once the program has what it needs, which can be when it ends. The
    /// error is a sentence.
    pub fn give(self, places: &Places) -> Result<(), String> {
        match self {
            Self::Annotate {
                photogenic,
                picture,
            } => {
                let started = start(Command::new(photogenic).arg("-"), Some(picture));
                let started = started.map_err(|error| failed("Photogenic", &error))?;
                drop(started);
                Ok(())
            }
            Self::Send {
                tetrapod,
                files,
                made,
            } => {
                let made = write(places, &made)?;
                let mut command = Command::new(tetrapod);
                command.args(["send", "--"]).args(&files).args(&made);
                match start(&mut command, None) {
                    Ok(Started::Runs(mut window)) if !made.is_empty() => {
                        let _ = window.wait();
                        made.iter().for_each(|file| outbox::remove(file));
                    }
                    // Another Tetrapod has the names now, and needs the files: they
                    // are removed later.
                    Ok(_) => {}
                    Err(error) => {
                        made.iter().for_each(|file| outbox::remove(file));
                        return Err(failed("Tetrapod", &error));
                    }
                }
                Ok(())
            }
            Self::Show(files) => file_manager::show(files).map_err(|error| {
                tracing::warn!("the file manager shows nothing: {error}");
                t("show_failed").to_string()
            }),
        }
    }
}

/// All of the files, or none.
fn write(places: &Places, made: &[(String, Vec<u8>)]) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    for (name, bytes) in made {
        match outbox::write(places, name, bytes) {
            Ok(file) => files.push(file),
            Err(error) => {
                files.iter().for_each(|file: &PathBuf| outbox::remove(file));
                let reason = wording::unwritten(&error);
                return Err(t_with("save_failed", &[("reason", &reason)]));
            }
        }
    }
    Ok(files)
}

fn failed(program: &str, error: &io::Error) -> String {
    tracing::warn!("{program} did not take a card: {error}");
    t_with("hand_over_failed", &[("program", program)])
}

/// Starts a program that goes on after this one, and gives it `input`. An error if
/// it ends badly within its first moments.
fn start(command: &mut Command, input: Option<Vec<u8>>) -> io::Result<Started> {
    let mut program = apart(command)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .spawn()?;
    if let (Some(input), Some(mut pipe)) = (input, program.stdin.take()) {
        let (done, taken) = channel();
        thread::spawn(move || done.send(pipe.write_all(&input)));
        if taken.recv_timeout(TAKING).is_err() {
            let _ = program.kill();
            let _ = program.wait();
            return Err(io::ErrorKind::TimedOut.into());
        }
        // A broken pipe is told by the way it ends.
    }
    let start = Instant::now();
    while start.elapsed() < EARLY_END {
        if let Some(status) = program.try_wait()? {
            return if status.success() {
                Ok(Started::Ended)
            } else {
                Err(io::Error::other(status.to_string()))
            };
        }
        thread::sleep(Duration::from_millis(20));
    }
    Ok(Started::Runs(program))
}

/// Opens a page in the browser of the user. The address is an argument, and no
/// shell reads it.
/// Only one of the web goes through.
pub fn browse(address: &str) -> io::Result<()> {
    let address = web_address(address).ok_or(io::ErrorKind::InvalidInput)?;
    start(Command::new("xdg-open").arg(address), None).map(|_| ())
}

/// Without a terminal, and without what was set for the hand alone.
fn apart(command: &mut Command) -> &mut Command {
    command
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .env_remove("ICED_BACKEND")
        .env_remove("WGPU_BACKEND")
        // It goes on after this program.
        .process_group(0)
}
