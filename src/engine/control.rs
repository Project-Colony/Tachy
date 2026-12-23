//! What the interface and the command line ask of the daemon, over a socket in
//! the folder of the session. One request and one answer, each a line of JSON.

use super::card::CardId;
use super::history::StorageProblem;
use super::places::Places;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Request {
    Status,
    /// Puts a card on the clipboard. Answered once the desktop shows it.
    Take(CardId),
    Pin(CardId),
    Unpin(CardId),
    Delete(CardId),
    /// Deletes everything but the pinned cards.
    Clear,
    /// Stops recording, until [`Request::Resume`] and even after a restart.
    Pause,
    Resume,
    /// Reads the preferences again.
    Reload,
}

/// Every request that worked is answered with the state it leaves.
pub type Answer = Result<Status, Refusal>;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    pub paused: bool,
    /// The card that a paste would give, if it was kept.
    pub on_clipboard: Option<CardId>,
    /// Why the last copy is not in the history. `None` when it is.
    pub last_refused: Option<NotKept>,
    /// The clearing at lock is on, and nothing says when the session is locked.
    pub lock_unknown: bool,
    /// The preferences cannot be read. The daemon then keeps more, not less.
    pub preferences_unread: bool,
    /// Why cards that had to go, old or at a lock, are still there.
    pub overdue: Option<StorageProblem>,
}

/// Why a copy is not in the history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotKept {
    /// Marked by the program that made it. Its content was not read.
    Secret,
    Paused,
    /// Nothing, or only spaces.
    Blank,
    /// Neither a text, nor a picture, nor files.
    OtherKind,
    /// Larger than one card can be. The limit, in bytes.
    TooLarge(u64),
    /// The program that made it did not send it in time.
    NoAnswer,
    Storage(StorageProblem),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    /// No daemon is running, so nothing is recorded.
    NotRunning,
    /// The daemon, or the desktop behind it, did not answer.
    NoAnswer,
    /// The card is gone.
    NoCard,
    Storage(StorageProblem),
    /// The daemon follows the clipboard on Linux only.
    NotOnThisSystem,
}

impl From<StorageProblem> for Refusal {
    fn from(problem: StorageProblem) -> Self {
        Self::Storage(problem)
    }
}

/// Asks the daemon, and waits for its answer: a few milliseconds, or a few
/// seconds when something is stuck.
#[cfg(target_os = "linux")]
pub fn ask(places: &Places, request: Request) -> Answer {
    linux::ask(places, request)
}

#[cfg(not(target_os = "linux"))]
pub fn ask(_: &Places, _: Request) -> Answer {
    Err(Refusal::NotOnThisSystem)
}

#[cfg(target_os = "linux")]
pub use linux::{Server, listen};

#[cfg(target_os = "linux")]
mod linux {
    use super::{Answer, Places, Refusal, Request};
    use std::fs;
    use std::io::{self, BufRead, BufReader, Read, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::sync::Arc;
    use std::thread;
    use std::time::Duration;

    const PATIENCE: Duration = Duration::from_secs(8);
    /// A request is short. Nothing longer is read.
    const LONGEST: u64 = 1024;

    pub fn ask(places: &Places, request: Request) -> Answer {
        let socket = places.socket().ok_or(Refusal::NotRunning)?;
        let stream = UnixStream::connect(socket).map_err(|_| Refusal::NotRunning)?;
        exchange(&stream, request).unwrap_or_else(|error| {
            tracing::warn!("the daemon does not answer: {error}");
            Err(Refusal::NoAnswer)
        })
    }

    fn exchange(mut stream: &UnixStream, request: Request) -> io::Result<Answer> {
        stream.set_read_timeout(Some(PATIENCE))?;
        stream.set_write_timeout(Some(PATIENCE))?;
        stream.write_all(&line(&request)?)?;
        let mut answer = String::new();
        BufReader::new(stream).read_line(&mut answer)?;
        Ok(serde_json::from_str(&answer)?)
    }

    fn line(value: &impl serde::Serialize) -> io::Result<Vec<u8>> {
        let mut line = serde_json::to_vec(value)?;
        line.push(b'\n');
        Ok(line)
    }

    /// The socket is there, and nobody answers on it yet.
    pub struct Server(UnixListener);

    /// Only for whoever holds [`Places::daemon_lock`]: it takes the place of a
    /// socket that another daemon left.
    pub fn listen(places: &Places) -> io::Result<Server> {
        let socket = places
            .socket()
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        match fs::remove_file(&socket) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        UnixListener::bind(socket).map(Server)
    }

    impl Server {
        /// Answers every request with `answer`, each on a thread of its own.
        pub fn answer_with(self, answer: impl Fn(Request) -> Answer + Send + Sync + 'static) {
            let answer = Arc::new(answer);
            thread::spawn(move || {
                for stream in self.0.incoming() {
                    let answer = answer.clone();
                    let served = stream.and_then(|stream| {
                        thread::Builder::new().spawn(move || {
                            if let Err(error) = serve(&stream, &*answer) {
                                tracing::warn!("a request was left without an answer: {error}");
                            }
                        })
                    });
                    if let Err(error) = served {
                        tracing::warn!("cannot take a request: {error}");
                        // Out of files or threads: it lasts for a while.
                        thread::sleep(Duration::from_millis(200));
                    }
                }
            });
        }
    }

    fn serve(mut stream: &UnixStream, answer: impl Fn(Request) -> Answer) -> io::Result<()> {
        // The folder is closed to other users already.
        let caller = rustix::net::sockopt::socket_peercred(stream)?;
        if caller.uid != rustix::process::getuid() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        stream.set_read_timeout(Some(PATIENCE))?;
        stream.set_write_timeout(Some(PATIENCE))?;
        let mut request = String::new();
        BufReader::new(stream.take(LONGEST)).read_line(&mut request)?;
        let answer = answer(serde_json::from_str(&request)?);
        stream.write_all(&line(&answer)?)
    }
}
