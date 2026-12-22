//! The one that decides: what enters the history, what leaves it, and what goes
//! back on the clipboard.

use super::{Asker, Event, ReadSettings};
use crate::engine::card::{CardId, Content};
use crate::engine::clipboard::{self, Shared, Watch, Watched};
use crate::engine::control::{NotKept, Refusal, Request, Status};
use crate::engine::history::{self, Arrival, History, StorageProblem};
use crate::engine::lock::Lock;
use crate::engine::origin::Process;
use crate::engine::settings::{Limits, Settings};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, Instant};

/// A program that copies again can empty the clipboard just before.
const MOMENT: Duration = Duration::from_millis(100);
/// For a program to end after its copy has gone.
const FAREWELL: Duration = Duration::from_secs(2);
/// For the desktop to show an offer of Tachy.
const OFFERING: Duration = Duration::from_secs(1);
/// A computer that slept does not count that time, so the limits are looked at
/// again after this much, whatever was planned.
const ROUND: Duration = Duration::from_secs(300);

/// What the clipboard holds, as far as it matters here.
enum Held {
    /// Nothing that Tachy could give back: empty, secret, refused, or unknown.
    Nothing,
    /// Being read.
    Reading,
    /// In the history, and still offered by the program that made it.
    Kept {
        card: CardId,
        is_text: bool,
        owner: Option<Process>,
    },
    /// Offered by Tachy.
    Ours(CardId),
}

/// An offer of Tachy that the desktop has not shown yet.
struct Offered {
    number: u64,
    card: CardId,
    until: Instant,
    /// Nobody asked when the copy of a closed program is given back.
    asker: Option<Asker>,
}

pub struct Keeper {
    history: History,
    paused_file: PathBuf,
    shared: Arc<Shared>,
    read_settings: ReadSettings,
    events: Sender<Event>,

    settings: Settings,
    limits: Limits,
    held: Held,
    /// The number of the last copy. The clipboard can have become empty since.
    ticket: u64,
    is_empty: bool,
    /// The copies being read, with their place in the history.
    reading: BTreeMap<u64, Arrival>,
    offered: Option<Offered>,
    last_offer: u64,
    /// After a failure to clean, until when not to try again.
    rest_until: i64,
    status: Status,
    lock_is_known: bool,
}

impl Keeper {
    pub fn new(
        history: History,
        paused_file: PathBuf,
        shared: Arc<Shared>,
        read_settings: ReadSettings,
        events: Sender<Event>,
    ) -> Self {
        // When nobody can tell, not recording is the safe answer.
        let paused = paused_file.try_exists().unwrap_or(true);
        shared.paused.store(paused, Ordering::Relaxed);
        let settings = Settings::cautious();
        let mut keeper = Self {
            history,
            paused_file,
            shared,
            read_settings,
            events,
            limits: settings.limits(),
            settings,
            held: Held::Nothing,
            ticket: 0,
            is_empty: true,
            reading: BTreeMap::new(),
            offered: None,
            last_offer: 0,
            rest_until: 0,
            status: Status {
                paused,
                ..Status::default()
            },
            // Until the bus has answered: no alarm for the first moments.
            lock_is_known: true,
        };
        keeper.reload();
        keeper
    }

    pub fn take_in(&mut self, event: Event) {
        match event {
            Event::Watched(Watched::Copied(ticket, watch)) => self.copied(ticket, watch),
            Event::Watched(Watched::Read {
                ticket,
                result,
                owner,
            }) => {
                // Not there any more: everything was cleared since.
                if let Some(arrival) = self.reading.remove(&ticket) {
                    let kept = result.and_then(|draft| {
                        let card = self
                            .history
                            .add(&draft, arrival, &self.limits)
                            .inspect_err(|error| tracing::error!("a copy is not kept: {error:?}"))
                            .map_err(NotKept::Storage)?;
                        Ok(Held::Kept {
                            card,
                            is_text: matches!(draft.content, Content::Text(_)),
                            owner,
                        })
                    });
                    if ticket == self.ticket {
                        self.now_holds(kept);
                    }
                }
            }
            Event::Watched(Watched::Emptied) => self.emptied(),
            Event::Watched(Watched::Ended(_)) => {}
            Event::OwnerSeen { ticket, ended } => self.owner_seen(ticket, ended),
            Event::Lock(lock) => self.lock(lock),
            Event::Asked(request, asker) => self.answer(request, asker),
        }
    }

    fn copied(&mut self, ticket: u64, watch: Watch) {
        self.ticket = ticket;
        self.is_empty = false;
        match watch {
            Watch::Own(number) => self.offer_shown(number),
            Watch::Reading => {
                let arrival = self.history.arrival();
                self.reading.insert(ticket, arrival);
                self.held = Held::Reading;
            }
            Watch::NotKept(reason) => self.now_holds(Err(reason)),
        }
    }

    fn now_holds(&mut self, kept: Result<Held, NotKept>) {
        match kept {
            Ok(held) => {
                self.held = held;
                self.status.last_refused = None;
                // The program ended while its copy was being read.
                if self.is_empty {
                    self.ask_after_owner();
                }
            }
            Err(reason) => {
                self.held = Held::Nothing;
                self.status.last_refused = Some(reason);
            }
        }
    }

    fn emptied(&mut self) {
        if self.is_empty {
            return;
        }
        self.is_empty = true;
        match self.held {
            Held::Kept { .. } => self.ask_after_owner(),
            // Another program took it away, and meant it.
            Held::Ours(_) => self.held = Held::Nothing,
            // The end of the reading decides.
            Held::Reading | Held::Nothing => {}
        }
    }

    /// The clipboard is empty and its last copy is a card. A program that has
    /// ended lost it; a program that still runs took it back, as password
    /// managers do, and it must stay gone. Pictures and files are no passwords.
    fn ask_after_owner(&mut self) {
        let Held::Kept { is_text, owner, .. } = &mut self.held else {
            return;
        };
        let owner = owner.take().filter(|_| *is_text);
        let (ticket, events) = (self.ticket, self.events.clone());
        thread::spawn(move || {
            thread::sleep(MOMENT);
            // Only Hyprland tells which program it was.
            let ended = owner.is_none_or(|owner| owner.ends_within(FAREWELL));
            let _ = events.send(Event::OwnerSeen { ticket, ended });
        });
    }

    fn owner_seen(&mut self, ticket: u64, ended: bool) {
        let Held::Kept { card, .. } = self.held else {
            return;
        };
        // Something was copied since, or recording is paused.
        if ticket != self.ticket || !self.is_empty || self.status.paused {
            return;
        }
        self.held = Held::Nothing;
        if ended && let Err(refusal) = self.offer(card, None) {
            tracing::warn!("the last copy is not given back: {refusal:?}");
        }
    }

    /// Puts a card on the clipboard. The answer comes when the desktop shows
    /// it.
    fn offer(&mut self, card: CardId, asker: Option<Asker>) -> Result<(), Refusal> {
        let content = self.history.content(card)?.ok_or(Refusal::NoCard)?;
        self.last_offer += 1;
        let number = self.last_offer;
        clipboard::offer(content, number).map_err(|error| {
            tracing::error!("cannot offer a card: {error}");
            Refusal::NoAnswer
        })?;
        let until = Instant::now() + OFFERING;
        let replaced = self.offered.replace(Offered {
            number,
            card,
            until,
            asker,
        });
        no_answer(replaced);
        Ok(())
    }

    fn offer_shown(&mut self, number: u64) {
        let Some(offered) = self.offered.take_if(|offered| offered.number == number) else {
            // Of a daemon that has ended, or copied by another program.
            if !matches!(self.held, Held::Ours(_)) {
                self.held = Held::Nothing;
            }
            return;
        };
        self.held = Held::Ours(offered.card);
        self.status.last_refused = None;
        if let Some(asker) = offered.asker {
            let answer = self.history.renew(offered.card).map_err(Refusal::from);
            let _ = asker.send(answer.map(|()| self.status()));
        }
    }

    fn answer(&mut self, request: Request, asker: Asker) {
        let done = match request {
            Request::Status => Ok(()),
            // The program that made the copy offers more types than a card has.
            Request::Take(card) if self.on_clipboard() == Some(card) => {
                self.history.renew(card).map_err(Refusal::from)
            }
            Request::Take(card) => match self.offer(card, Some(asker.clone())) {
                // Answered later, by `offer_shown`.
                Ok(()) => return,
                refused => refused,
            },
            Request::Pin(card) => found(self.history.pin(card)),
            Request::Unpin(card) => found(self.history.unpin(card)),
            Request::Delete(card) => {
                let found = found(self.history.delete(card));
                self.forget_what_is_gone();
                found
            }
            Request::Clear => self.clear(),
            Request::Pause => self.pause(true),
            Request::Resume => self.pause(false),
            Request::Reload => {
                self.reload();
                Ok(())
            }
        };
        let _ = asker.send(done.map(|()| self.status()));
    }

    fn clear(&mut self) -> Result<(), Refusal> {
        // A copy from before must not come in after.
        self.reading.clear();
        if matches!(self.held, Held::Reading) {
            self.held = Held::Nothing;
        }
        self.history.clear()?;
        self.forget_what_is_gone();
        Ok(())
    }

    /// A card that was deleted does not stay on the clipboard by the hand of
    /// Tachy. What another program offers is left alone.
    fn forget_what_is_gone(&mut self) {
        let (Held::Ours(card) | Held::Kept { card, .. }) = self.held else {
            return;
        };
        if self.history.has(card).unwrap_or(true) {
            return;
        }
        if matches!(self.held, Held::Ours(_))
            && let Err(error) = clipboard::clear()
        {
            tracing::error!("cannot empty the clipboard: {error}");
        }
        self.held = Held::Nothing;
    }

    fn pause(&mut self, paused: bool) -> Result<(), Refusal> {
        let written = if paused {
            fs::write(&self.paused_file, "")
        } else {
            match fs::remove_file(&self.paused_file) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                removed => removed,
            }
        };
        // A pause that cannot be written still works until the daemon stops. A
        // file that stays would pause again later, without a word.
        if paused || written.is_ok() {
            self.shared.paused.store(paused, Ordering::Relaxed);
            self.status.paused = paused;
        }
        written.map_err(|error| Refusal::Storage(error.into()))
    }

    fn reload(&mut self) {
        match (self.read_settings)() {
            Ok(settings) => {
                self.settings = settings;
                self.status.preferences_unread = false;
            }
            Err(error) => {
                tracing::error!("cannot read the preferences: {error}");
                self.status.preferences_unread = true;
            }
        }
        self.limits = self.settings.limits();
        self.shared
            .item_bytes
            .store(self.limits.item_bytes, Ordering::Relaxed);
        self.clean(history::now());
    }

    fn lock(&mut self, lock: Lock) {
        match lock {
            Lock::Watching => self.lock_is_known = true,
            Lock::Unknown(reason) => {
                tracing::warn!("nothing says when the session is locked: {reason}");
                self.lock_is_known = false;
            }
            Lock::Locked if self.settings.clear_on_lock => {
                if let Err(refusal) = self.clear() {
                    tracing::error!("the history is not cleared at lock: {refusal:?}");
                }
            }
            Lock::Locked => {}
        }
    }

    fn on_clipboard(&self) -> Option<CardId> {
        match self.held {
            Held::Ours(card) | Held::Kept { card, .. } if !self.is_empty => Some(card),
            _ => None,
        }
    }

    fn status(&self) -> Status {
        Status {
            on_clipboard: self.on_clipboard(),
            lock_unknown: self.settings.clear_on_lock && !self.lock_is_known,
            ..self.status.clone()
        }
    }

    /// How long nothing has to be done.
    pub fn time_to_next(&self) -> Duration {
        let now = history::now();
        let expiry = self.history.next_expiry(&self.limits).ok().flatten();
        let expiry = expiry.map_or(ROUND, |at| {
            Duration::from_secs(at.max(self.rest_until).saturating_sub(now).max(0) as u64)
        });
        let offered = self.offered.as_ref().map_or(ROUND, |offered| {
            offered.until.saturating_duration_since(Instant::now())
        });
        ROUND.min(expiry).min(offered)
    }

    pub fn do_what_is_due(&mut self, now: i64) {
        no_answer(
            self.offered
                .take_if(|offered| offered.until <= Instant::now()),
        );
        let is_due = |at| at <= now && self.rest_until <= now;
        if matches!(self.history.next_expiry(&self.limits), Ok(Some(at)) if is_due(at)) {
            self.clean(now);
        }
    }

    fn clean(&mut self, now: i64) {
        self.rest_until = 0;
        if let Err(problem) = self.history.clean(&self.limits, now) {
            tracing::error!("old cards are not deleted: {problem:?}");
            // Or a full disk would keep the daemon busy without an end.
            self.rest_until = now + 60;
        }
    }
}

fn no_answer(offered: Option<Offered>) {
    if let Some(asker) = offered.and_then(|offered| offered.asker) {
        let _ = asker.send(Err(Refusal::NoAnswer));
    }
}

fn found(done: Result<bool, StorageProblem>) -> Result<(), Refusal> {
    match done {
        Ok(true) => Ok(()),
        Ok(false) => Err(Refusal::NoCard),
        Err(problem) => Err(problem.into()),
    }
}
