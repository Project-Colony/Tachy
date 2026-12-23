//! `tachy daemon`: follows the clipboard for as long as the session lasts.
//!
//! One thread owns the databases and decides everything, [`Keeper`]. The others
//! wait for something, a copy, a request, a lock, and send it here as an
//! [`Event`].

mod keeper;

use super::card::CardId;
use super::clipboard::{self, Shared, Support, Watched};
use super::control::{self, Answer, NotKept, Refusal, Request, Status};
use super::history::{self, History, Home, StorageProblem};
use super::hyprland;
use super::left_out;
use super::lock::{self, Lock};
use super::outbox;
use super::places::{Places, create_private_file, create_private_folder_of};
use super::settings::Settings;
use keeper::Keeper;
use std::fs::{File, TryLockError};
use std::io;
use std::sync::Arc;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel, sync_channel};

/// Why the daemon stops.
#[derive(Debug)]
pub enum Stop {
    /// Another one runs already.
    AlreadyRunning,
    /// This desktop does not let a program follow the clipboard.
    NotOffered,
    /// There is no Wayland desktop.
    NoDesktop,
    /// The desktop has ended, most often.
    DesktopGone(String),
    Storage(StorageProblem),
    /// Nothing says which folder is the one of the session.
    NoSession,
    /// The folder of the session cannot be used.
    Session(io::Error),
}

impl Stop {
    /// Whether starting again could work: systemd does it for these only.
    pub fn is_worth_a_new_try(&self) -> bool {
        !matches!(
            self,
            Self::AlreadyRunning | Self::NotOffered | Self::Storage(StorageProblem::TooRecent)
        )
    }
}

/// What the threads send to the keeper.
enum Event {
    Watched(Box<Watched>),
    Lock(Lock),
    Asked(Request, Asker),
    /// The clipboard became empty, and it is known by now whether its copy
    /// comes back. The number is the one of that copy.
    Settled {
        ticket: u64,
        comes_back: bool,
    },
    /// What the offer of this number holds is ready.
    Prepared {
        number: u64,
        offer: clipboard::Prepared,
    },
    /// A card of the pile was pasted, or could not be.
    Dealt {
        card: CardId,
        result: Result<(), Refusal>,
        asker: Asker,
    },
    /// The window has read it, so that another card can take its place.
    Taken,
}

/// Whoever waits for an answer.
type Asker = std::sync::mpsc::SyncSender<Answer>;

/// How the daemon reads the choices of the user, now and when they change.
pub type ReadSettings = Box<dyn Fn() -> Result<Settings, String> + Send>;

/// Runs until something stops it.
pub fn run(places: &Places, read_settings: ReadSettings) -> Stop {
    match start(places, read_settings) {
        Ok(stop) | Err(stop) => stop,
    }
}

fn start(places: &Places, read_settings: ReadSettings) -> Result<Stop, Stop> {
    let _alone = be_alone(places)?;
    // Where a first history begins. When nobody can tell, not on the disk.
    let wanted = read_settings().map_or(Home::Memory, |settings| settings.home());
    let history = History::open(places, wanted).map_err(Stop::Storage)?;
    let server = control::listen(places).map_err(Stop::Session)?;
    let shared = Arc::new(Shared::default());
    let (sender, receiver) = channel();
    // Before the watch starts: it has to know the pause and the limits.
    let mut keeper = Keeper::new(
        history,
        places.clone(),
        shared.clone(),
        read_settings,
        sender.clone(),
    );

    let events = sender.clone();
    clipboard::start(shared, keeper.left_out(), move |watched| {
        let _ = events.send(Event::Watched(Box::new(watched)));
    })
    .map_err(|support| match support {
        Support::NotOffered => Stop::NotOffered,
        Support::Ready | Support::NoDesktop => Stop::NoDesktop,
    })?;
    let events = sender.clone();
    lock::watch(move |lock| {
        let _ = events.send(Event::Lock(lock));
    });
    keeper.follows_through(clipboard::protocol());
    server.answer_with(move |request| pass_on(&sender, request));
    tracing::info!("following the clipboard");

    loop {
        let event = match receiver.recv_timeout(keeper.time_to_next()) {
            Ok(event) => Some(event),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => unreachable!("the keeper holds a sender"),
        };
        match event {
            Some(Event::Watched(watched)) => match *watched {
                Watched::Ended(reason) => return Ok(Stop::DesktopGone(reason)),
                watched => keeper.hear(watched),
            },
            Some(event) => keeper.take_in(event),
            None => {}
        }
        keeper.do_what_is_due(history::now());
    }
}

/// The locked file, until it is dropped or the process ends.
fn be_alone(places: &Places) -> Result<File, Stop> {
    let file = places.daemon_lock().ok_or(Stop::NoSession)?;
    create_private_folder_of(&file).map_err(Stop::Session)?;
    let file = create_private_file(&file).map_err(Stop::Session)?;
    file.try_lock().map_err(|error| match error {
        TryLockError::WouldBlock => Stop::AlreadyRunning,
        TryLockError::Error(error) => Stop::Session(error),
    })?;
    Ok(file)
}

/// What [`Request::Forget`] does, when no daemon is there to do it. Nobody knows
/// how old the copy on the clipboard is then, so it stays. How many cards went.
pub fn forget_without_daemon(
    places: &Places,
    since: Option<i64>,
    with_pins: bool,
) -> Result<usize, Stop> {
    let _alone = be_alone(places)?;
    outbox::clean(places, true);
    let count = History::forget_closed(places, since, with_pins).map_err(Stop::Storage)?;
    // The next daemon would find the last copy where it was.
    left_out::write(places, Some(&NotKept::Deleted));
    Ok(count)
}

/// Brings a request to the keeper and waits for what it says.
fn pass_on(events: &Sender<Event>, request: Request) -> Answer {
    let (asker, answer) = sync_channel(1);
    let patience = request.patience();
    events
        .send(Event::Asked(request, asker))
        .map_err(|_| Refusal::NotRunning)?;
    let status = answer
        .recv_timeout(patience)
        .unwrap_or(Err(Refusal::NoAnswer))?;
    Ok(Status {
        // Asked here, on the thread of the request: it can take a moment.
        windows: Some(hyprland::windows_known()),
        ..status
    })
}
