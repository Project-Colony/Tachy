//! What the interface and the command line ask of the daemon, over a socket in
//! the folder of the session. One request and one answer, each a line of JSON.

use super::card::CardId;
use super::history::StorageProblem;
use super::places::Places;
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Request {
    Status,
    /// Puts a card on the clipboard. Answered once the desktop shows it.
    Take(CardId),
    /// The same without the formatting of the text.
    TakePlain(CardId),
    /// Makes a card of this text and puts it on the clipboard, for a text that
    /// was changed in the hand. A pause does not stop it: the user asks for it.
    /// Answered as [`Request::Take`], and [`Status::on_clipboard`] is the card.
    Make(String),
    /// The same for files: their addresses, one on each line.
    MakeFiles(String),
    /// All of them, or none when there is no room for all.
    Pin(Vec<CardId>),
    Unpin(Vec<CardId>),
    /// They can come back for a few seconds: [`Status::deleted`].
    Delete(Vec<CardId>),
    /// Brings back what was deleted last.
    Undo,
    /// Erases for good what was copied or taken since that time, in seconds since
    /// 1970, or everything. The pinned cards of that time go only `with_pins`. The
    /// clipboard is emptied if its copy is of that time.
    Forget {
        since: Option<i64>,
        with_pins: bool,
    },
    /// Gives a name to a card. An empty one takes it away.
    Name(CardId, String),
    /// Exchanges the places of two pinned cards.
    SwapPins(CardId, CardId),
    /// Shows a hidden card again: [`Status::taken_back`].
    Restore(CardId),
    /// Deletes everything but the pinned cards.
    Clear,
    /// Stops recording, until [`Request::Resume`] and even after a restart.
    Pause,
    /// The same for this many seconds.
    PauseFor(u32),
    /// Leaves the next copy out, and no other.
    Skip,
    /// Ends a pause, or a [`Request::Skip`] that is still waiting.
    Resume,
    /// Every copy joins a pile from now on: [`Status::pile`].
    Collect,
    /// Makes a pile of these cards, and puts the first one on the clipboard. The
    /// next one is the second, unless a [`Request::Next`] `pastes` the first. When a
    /// pile is there, they join it and the clipboard stays as it is.
    Pile {
        cards: Vec<CardId>,
        plain: bool,
        pastes: bool,
    },
    /// Puts the next card of the pile on the clipboard, and pastes it in the window
    /// that has the keyboard where Tachy can.
    Next {
        plain: bool,
    },
    /// The card that was pasted last is the next one again.
    Back,
    EndPile,
    /// Reads the preferences again.
    Reload,
    /// The user knows of [`Status::rescued`].
    Understood,
}

impl Request {
    /// How long the daemon can take. Erasing or moving a history of 1 GB is the work
    /// of a slow disk for minutes.
    pub fn patience(&self) -> Duration {
        Duration::from_secs(match self {
            Self::Forget { .. } | Self::Clear | Self::Reload => 600,
            // Others can come before it, each with a large picture.
            Self::Next { .. } => 20,
            // A card has 5 seconds to be prepared and 4 to be on the clipboard.
            _ => 10,
        })
    }
}

/// Every request that worked is answered with the state it leaves.
pub type Answer = Result<Status, Refusal>;

/// Every field can be missing: the daemon of another version may answer, for as
/// long as it runs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Status {
    /// Of the daemon. Tachy 0.1.0 does not say it.
    pub version: String,
    /// The one through which it follows the clipboard.
    pub protocol: String,
    pub paused: bool,
    /// When the pause ends by itself, in seconds since 1970.
    pub paused_until: Option<i64>,
    /// The next copy is left out.
    pub skips: bool,
    /// The card that a paste would give, if it was kept.
    pub on_clipboard: Option<CardId>,
    /// `None` until something is copied.
    pub last: Option<LastCopy>,
    /// The copy that a program has just taken back.
    pub taken_back: Option<HiddenCard>,
    /// What the user deleted last, as long as it can come back.
    pub deleted: Option<Deleted>,
    pub pile: Option<PileNow>,
    /// What [`Request::Forget`] did, in its own answer only.
    pub forgot: Option<Forgot>,
    /// The types on the clipboard, sorted, as the daemon knows them. If the
    /// desktop says otherwise, the daemon does not follow any more.
    pub offered: Vec<String>,
    /// Why new cards are in memory alone.
    pub in_memory: Option<StorageProblem>,
    /// The file of the history was damaged, and this many cards were read in it.
    pub rescued: Option<usize>,
    /// The history is in the folder of the session, and not on the disk.
    pub has_history_in_memory: bool,
    /// Why the history is not where the user wants it.
    pub not_moved: Option<StorageProblem>,
    /// Whether the daemon can tell which window copies. `None` from an older one.
    pub windows: Option<Windows>,
    /// The clearing at lock is on, and nothing says when the session is locked.
    pub lock_unknown: bool,
    /// The preferences cannot be read. The daemon then keeps more, not less.
    pub preferences_unread: bool,
    /// Why cards that had to go, old or at a lock, are still there.
    pub overdue: Option<StorageProblem>,
}

impl Status {
    /// Whether the daemon is of the version of this program.
    pub fn is_current(&self) -> bool {
        self.version == env!("CARGO_PKG_VERSION")
    }

    /// Why the last copy is not in the history. `None` when it is.
    pub fn last_refused(&self) -> Option<&NotKept> {
        match &self.last.as_ref()?.became {
            Became::Refused(reason) => Some(reason),
            _ => None,
        }
    }
}

/// Whether a process can know the window that has the keyboard: only Hyprland
/// says it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Windows {
    Known,
    /// The desktop is Hyprland, which cannot be reached or does not answer.
    NoAnswer,
    #[default]
    NotHere,
}

/// The cards that wait to be pasted one after the other.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PileNow {
    /// `None` when there is none yet, or while its program sends it.
    pub next: Option<CardId>,
    pub left: usize,
    /// New copies join it.
    pub collects: bool,
    /// How many could not: a secret, or a copy that is too large.
    pub left_out: usize,
}

/// A card that is hidden, and erased in a few seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HiddenCard {
    pub card: CardId,
    /// When it is erased, in seconds since 1970.
    pub until: i64,
}

/// Cards that were deleted together.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Deleted {
    pub cards: Vec<CardId>,
    /// When they are erased, in seconds since 1970.
    pub until: i64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Forgot {
    /// How many cards are gone.
    pub cards: usize,
    pub clipboard: Emptied,
}

/// What became of the clipboard then.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Emptied {
    Yes,
    /// It is empty, or its copy is older, or it is the one of a pinned card.
    #[default]
    NotOfThatTime,
    /// Nobody knows how old its copy is: no daemon follows it.
    StillThere,
}

/// The last thing that was copied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastCopy {
    /// In seconds since 1970.
    pub at: i64,
    pub became: Became,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Became {
    /// Its program is still sending it.
    Reading,
    Kept(CardId),
    Refused(NotKept),
}

/// Why a copy is not in the history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotKept {
    /// Marked by the program that made it. Its content was not read.
    Secret,
    Paused,
    /// The user asked for that copy to be left out.
    Skipped,
    /// It had a card, which was deleted. The daemon has started again since.
    Deleted,
    /// Made by a program of the user's list, with the name of that program. `None`
    /// when the desktop did not say which one it was.
    Listed(Option<String>),
    /// Only spaces.
    Blank,
    /// An empty text, or one zero byte: how some programs clear the clipboard.
    Emptied,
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
    /// The daemon of this other version does not know the request.
    OtherVersion(String),
    /// The card is gone.
    NoCard,
    /// No card was deleted a few seconds ago.
    NothingToUndo,
    /// Larger than one card can be. The limit, in bytes.
    TooLarge(u64),
    /// Nothing is recorded, so there is no copy to leave out or to collect.
    Paused,
    /// Nothing waits to be pasted.
    NoPile,
    /// The next card of the pile is still being read.
    PileComing,
    /// Nothing of the pile was pasted yet.
    PileAtStart,
    /// No window has the keyboard, or it closed before the card came. The pile
    /// waits.
    NoWindow,
    Storage(StorageProblem),
    /// The daemon follows the clipboard on Linux only.
    NotOnThisSystem,
}

impl From<StorageProblem> for Refusal {
    fn from(problem: StorageProblem) -> Self {
        Self::Storage(problem)
    }
}

/// Asks the daemon, and waits for its answer: a few milliseconds, or as long as
/// [`Request::patience`] when something is stuck.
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

    /// For the other side to take a request or an answer.
    const PATIENCE: Duration = Duration::from_secs(8);
    /// Nothing longer is read. [`Request::Make`] can hold several texts together, as
    /// large as one card can be, and the end of each line takes two bytes here.
    const LONGEST: u64 = 256 * 1024 * 1024;

    pub fn ask(places: &Places, request: Request) -> Answer {
        let socket = places.socket().ok_or(Refusal::NotRunning)?;
        let stream = UnixStream::connect(socket).map_err(|_| Refusal::NotRunning)?;
        exchange(&stream, &request).unwrap_or_else(|error| {
            tracing::warn!("the daemon does not answer: {error}");
            // It can do so before it has read a long request to its end.
            let has_hung_up = matches!(
                error.kind(),
                io::ErrorKind::UnexpectedEof
                    | io::ErrorKind::BrokenPipe
                    | io::ErrorKind::ConnectionReset
            );
            if has_hung_up
                && request != Request::Status
                && let Ok(status) = ask(places, Request::Status)
                && !status.is_current()
            {
                return Err(Refusal::OtherVersion(status.version));
            }
            Err(Refusal::NoAnswer)
        })
    }

    fn exchange(mut stream: &UnixStream, request: &Request) -> io::Result<Answer> {
        // The daemon gives up first, and says it.
        stream.set_read_timeout(Some(request.patience() + PATIENCE))?;
        stream.set_write_timeout(Some(PATIENCE))?;
        stream.write_all(&line(request)?)?;
        let mut answer = String::new();
        if BufReader::new(stream).read_line(&mut answer)? == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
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
