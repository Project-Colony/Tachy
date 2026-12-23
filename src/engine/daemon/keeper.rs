//! The one that decides: what enters the history, what leaves it, and what goes
//! back on the clipboard.

use super::{Asker, Event, ReadSettings};
use crate::engine::card::{CardId, Content, Draft};
use crate::engine::clipboard::{self, Shared, Watch, Watched};
use crate::engine::control::{Became, LastCopy, NotKept, Refusal, Request, Status, TakenBack};
use crate::engine::history::{self, Arrival, History, StorageProblem};
use crate::engine::left_out;
use crate::engine::lock::Lock;
use crate::engine::origin::Owner;
use crate::engine::pause::Pause;
use crate::engine::places::Places;
use crate::engine::settings::{Limits, Settings};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, Instant};

/// A program that copies again can empty the clipboard just before.
const MOMENT: Duration = Duration::from_millis(100);
/// For a program to end after its copy has gone.
const FAREWELL: Duration = Duration::from_secs(2);
/// For a large picture to be made into the type that every program takes.
const PREPARING: Duration = Duration::from_secs(5);
/// For the desktop to show an offer of Tachy.
const OFFERING: Duration = Duration::from_secs(1);
/// Between two tries to take the cards in memory to a disk that refuses them, in
/// seconds.
const NEXT_TRY: i64 = 30;
/// Before something that the disk refused is tried again, in seconds. Without it
/// the daemon would try without an end.
const REST: i64 = 60;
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
    Kept { card: CardId, comes_back: ComesBack },
    /// Offered by Tachy.
    Ours(CardId),
}

/// Whether Tachy offers a copy again once its program does not.
enum ComesBack {
    Always,
    Never,
    /// A program that has ended lost its copy. One that still runs took it back,
    /// as password managers do, and it must stay gone.
    IfItEnded(Owner),
}

impl ComesBack {
    fn of(draft: &Draft, owner: Option<Owner>) -> Self {
        match &draft.content {
            // Without an owner nobody can tell, and it could be a password. Its
            // card is still there.
            Content::Text(_) => owner.map_or(Self::Never, Self::IfItEnded),
            // It cannot be decoded: its program ended before it had sent it all.
            Content::Picture { .. } if draft.thumbnail.is_none() => Self::Never,
            Content::Picture { .. } | Content::Files(_) => Self::Always,
        }
    }

    /// Takes as long as the program needs to end.
    fn settle(self, emptied: Instant) -> bool {
        match self {
            Self::Always => true,
            Self::Never => false,
            Self::IfItEnded(owner) => owner.took_its_copy_along(emptied, FAREWELL),
        }
    }
}

/// An offer of Tachy that the desktop has not shown yet.
struct Offered {
    number: u64,
    card: CardId,
    until: Instant,
    /// The desktop has it. Before that, a new copy takes its place.
    is_sent: bool,
    /// Nobody asked when the copy of a closed program is given back.
    asker: Option<Asker>,
}

/// A copy that is being read.
struct Coming {
    arrival: Arrival,
    /// The card that its program, or another one, offered just before.
    before: Option<CardId>,
}

pub struct Keeper {
    history: History,
    places: Places,
    shared: Arc<Shared>,
    read_settings: ReadSettings,
    events: Sender<Event>,

    settings: Settings,
    limits: Limits,
    held: Held,
    /// The number of the last copy.
    ticket: u64,
    /// Since when the clipboard is empty.
    emptied: Option<Instant>,
    /// The copies being read.
    reading: BTreeMap<u64, Coming>,
    offered: Option<Offered>,
    last_offer: u64,
    /// After a failure to clean, until when not to try again.
    rest_until: i64,
    /// The same for the file of a pause that is over.
    pause_rests_until: Option<i64>,
    /// When the disk is asked again to take the cards that are in memory.
    save_at: i64,
    status: Status,
    lock_is_known: bool,
}

impl Keeper {
    pub fn new(
        history: History,
        places: Places,
        shared: Arc<Shared>,
        read_settings: ReadSettings,
        events: Sender<Event>,
    ) -> Self {
        *shared.pause() = Pause::read(&places.paused(), history::now());
        let settings = Settings::cautious();
        let mut keeper = Self {
            history,
            places,
            shared,
            read_settings,
            events,
            limits: settings.limits(),
            settings,
            held: Held::Nothing,
            ticket: 0,
            emptied: Some(Instant::now()),
            reading: BTreeMap::new(),
            offered: None,
            last_offer: 0,
            rest_until: 0,
            pause_rests_until: None,
            save_at: 0,
            status: Status {
                version: env!("CARGO_PKG_VERSION").to_string(),
                ..Status::default()
            },
            // Until the bus has answered: no alarm for the first moments.
            lock_is_known: true,
        };
        keeper.reload();
        keeper
    }

    /// Why the present copy must not be read, when the last daemon knew it. A
    /// pause can also have ended while no daemon was there.
    pub fn left_out(&self) -> Option<NotKept> {
        left_out::read(&self.places).or_else(|| self.has_old_pause().then_some(NotKept::Paused))
    }

    pub fn follows_through(&mut self, protocol: Option<&str>) {
        self.status.protocol = protocol.unwrap_or_default().to_string();
    }

    /// What happened on the clipboard.
    pub fn hear(&mut self, watched: Watched) {
        match watched {
            Watched::Copied {
                ticket,
                types,
                watch,
            } => {
                self.status.offered = types;
                self.copied(ticket, watch);
            }
            Watched::Read {
                ticket,
                result,
                owner,
            } => self.read(ticket, result, owner),
            Watched::Emptied(at) => self.emptied(at),
            Watched::Ended(_) => {}
        }
    }

    pub fn take_in(&mut self, event: Event) {
        match event {
            Event::Watched(watched) => self.hear(*watched),
            Event::Settled { ticket, comes_back } => self.settled(ticket, comes_back),
            Event::Prepared { number, offer } => self.prepared(number, offer),
            Event::Lock(lock) => self.lock(lock),
            Event::Asked(request, asker) => self.answer(request, asker),
        }
    }

    /// Does something to the history. A cache cleaner can have deleted its
    /// folder, or the disk damaged it: it starts again then, and so does this.
    fn with_history<T>(
        &mut self,
        mut work: impl FnMut(&mut History) -> history::Result<T>,
    ) -> history::Result<T> {
        match work(&mut self.history) {
            Err(StorageProblem::Lost) => {
                tracing::warn!("the history is damaged or gone, it is opened again");
                self.history.mend(&self.places)?;
                work(&mut self.history)
            }
            done => done,
        }
    }

    fn copied(&mut self, ticket: u64, watch: Watch) {
        self.ticket = ticket;
        self.emptied = None;
        let is_own = matches!(watch, Watch::Own(_));
        if !is_own {
            no_answer(self.offered.take_if(|offered| !offered.is_sent));
        }
        let is_on_purpose = |reason: &&NotKept| {
            matches!(
                reason,
                NotKept::Paused | NotKept::Skipped | NotKept::Deleted
            )
        };
        let left_out = match &watch {
            Watch::NotKept(reason) => Some(reason).filter(is_on_purpose),
            Watch::Own(_) | Watch::Reading => None,
        };
        left_out::write(&self.places, left_out);
        if !is_own {
            // Only now: whenever the daemon stops, one of the two files says that
            // this copy is not to be read.
            self.forget_old_pause(history::now());
        }
        match watch {
            Watch::Own(number) => self.offer_shown(number),
            Watch::Reading => {
                let coming = Coming {
                    arrival: self.history.arrival(),
                    before: match self.held {
                        Held::Kept { card, .. } => Some(card),
                        _ => None,
                    },
                };
                self.status.last = Some(LastCopy {
                    at: coming.arrival.at,
                    became: Became::Reading,
                });
                self.reading.insert(ticket, coming);
                self.held = Held::Reading;
            }
            Watch::NotKept(reason) => {
                self.now_holds(history::now(), Err(reason));
            }
        }
    }

    /// The end of a [`Watch::Reading`].
    fn read(&mut self, ticket: u64, result: Result<Draft, NotKept>, owner: Option<Owner>) {
        // Not there any more: everything was cleared since.
        let Some(Coming { arrival, before }) = self.reading.remove(&ticket) else {
            return;
        };
        let limits = self.limits;
        let kept = result.and_then(|draft| {
            let card = self
                .with_history(|history| history.add(&draft, arrival, &limits))
                .inspect_err(|error| tracing::error!("a copy is not kept: {error:?}"))
                .map_err(NotKept::Storage)?;
            self.is_shown_again(card);
            Ok(Held::Kept {
                card,
                comes_back: ComesBack::of(&draft, owner),
            })
        });
        self.save_at = history::now() + NEXT_TRY;
        if let (Err(NotKept::Emptied), Some(card)) = (&kept, before) {
            self.take_back(card);
        }
        if ticket == self.ticket {
            self.now_holds(arrival.at, kept);
        }
    }

    /// A program has put nothing in the place of its copy, as password managers
    /// do after a while.
    fn take_back(&mut self, card: CardId) {
        let now = history::now();
        match self.with_history(|history| history.take_back(card, now)) {
            Ok(true) => {
                tracing::info!("a program took its copy back");
                self.status.taken_back = Some(TakenBack {
                    card,
                    until: now + history::HIDDEN,
                });
            }
            Ok(false) => {}
            Err(problem) => tracing::error!("a copy taken back is still there: {problem:?}"),
        }
    }

    /// Its content was copied again since, or the user wants it.
    fn is_shown_again(&mut self, card: CardId) {
        self.status.taken_back.take_if(|taken| taken.card == card);
    }

    fn now_holds(&mut self, at: i64, kept: Result<Held, NotKept>) {
        let became = match &kept {
            Ok(Held::Kept { card, .. } | Held::Ours(card)) => Became::Kept(*card),
            Ok(Held::Reading | Held::Nothing) => Became::Reading,
            Err(reason) => Became::Refused(reason.clone()),
        };
        self.status.last = Some(LastCopy { at, became });
        self.held = kept.unwrap_or(Held::Nothing);
        // The program can have ended while its copy was read.
        self.settle();
    }

    fn emptied(&mut self, at: Instant) {
        left_out::write(&self.places, None);
        if self.emptied.is_some() {
            return;
        }
        self.emptied = Some(at);
        self.status.offered.clear();
        if self.status.last_refused() == Some(&NotKept::Secret) {
            // It is gone: nobody has to hear that there was one.
            self.status.last = None;
        }
        match self.held {
            Held::Kept { .. } => self.settle(),
            // Another program took it away, and meant it.
            Held::Ours(_) => self.held = Held::Nothing,
            // The end of the reading decides.
            Held::Reading | Held::Nothing => {}
        }
    }

    /// When the clipboard is empty and its last copy is a card, finds out
    /// whether this copy comes back.
    fn settle(&mut self) {
        let (Held::Kept { comes_back, .. }, Some(emptied)) = (&mut self.held, self.emptied) else {
            return;
        };
        let comes_back = std::mem::replace(comes_back, ComesBack::Never);
        let (ticket, events) = (self.ticket, self.events.clone());
        thread::spawn(move || {
            thread::sleep(MOMENT);
            let comes_back = comes_back.settle(emptied);
            let _ = events.send(Event::Settled { ticket, comes_back });
        });
    }

    fn settled(&mut self, ticket: u64, comes_back: bool) {
        let Held::Kept { card, .. } = self.held else {
            return;
        };
        // Something was copied since, or recording is paused.
        if ticket != self.ticket || self.emptied.is_none() || self.pause().is_on(history::now()) {
            return;
        }
        self.held = Held::Nothing;
        if comes_back && let Err(refusal) = self.offer(card, None) {
            tracing::warn!("the last copy is not given back: {refusal:?}");
        }
    }

    /// Puts a card on the clipboard. The answer comes when the desktop shows
    /// it.
    fn offer(&mut self, card: CardId, asker: Option<Asker>) -> Result<(), Refusal> {
        let content = self
            .with_history(|history| history.content(card))?
            .ok_or(Refusal::NoCard)?;
        self.last_offer += 1;
        let number = self.last_offer;
        let replaced = self.offered.replace(Offered {
            number,
            card,
            until: Instant::now() + PREPARING,
            is_sent: false,
            asker,
        });
        no_answer(replaced);
        let events = self.events.clone();
        thread::spawn(move || {
            let offer = clipboard::prepare(content);
            let _ = events.send(Event::Prepared { number, offer });
        });
        Ok(())
    }

    fn prepared(&mut self, number: u64, offer: clipboard::Prepared) {
        // Something newer was copied or taken since, or it took too long.
        let is_wanted = |offered: &&mut Offered| offered.number == number;
        let Some(offered) = self.offered.as_mut().filter(is_wanted) else {
            return;
        };
        offered.is_sent = true;
        offered.until = Instant::now() + OFFERING;
        if let Err(error) = clipboard::offer(offer, number) {
            tracing::error!("cannot offer a card: {error}");
            no_answer(self.offered.take());
        }
    }

    fn offer_shown(&mut self, number: u64) {
        let Some(offered) = self.offered.take_if(|offered| offered.number == number) else {
            // Of a daemon that has ended, or copied by another program.
            if !matches!(self.held, Held::Ours(_)) {
                self.held = Held::Nothing;
                self.status.last = None;
            }
            return;
        };
        self.now_holds(history::now(), Ok(Held::Ours(offered.card)));
        if let Some(asker) = offered.asker {
            self.renew(offered.card);
            let _ = asker.send(Ok(self.status()));
        }
    }

    fn answer(&mut self, request: Request, asker: Asker) {
        let done = match request {
            Request::Status => Ok(()),
            // The program that made the copy offers more types than a card has.
            Request::Take(card) if self.on_clipboard() == Some(card) => {
                self.renew(card);
                Ok(())
            }
            Request::Take(card) => match self.offer(card, Some(asker.clone())) {
                // Answered later, by `offer_shown`.
                Ok(()) => return,
                refused => refused,
            },
            Request::Make(text) => {
                let made = self.make(text);
                match made.and_then(|card| self.offer(card, Some(asker.clone()))) {
                    Ok(()) => return,
                    refused => refused,
                }
            }
            Request::Pin(card) => found(self.with_history(|history| history.pin(card))),
            Request::Unpin(card) => found(self.with_history(|history| history.unpin(card))),
            Request::Delete(card) => {
                let found = found(self.with_history(|history| history.delete(card)));
                self.forget_what_is_gone();
                found
            }
            Request::Restore(card) => {
                self.is_shown_again(card);
                found(self.with_history(|history| history.show(card)))
            }
            Request::Clear => self.clear(),
            Request::Pause => self.set_pause(Pause::Open),
            Request::PauseFor(seconds) => {
                self.set_pause(Pause::Until(history::now() + i64::from(seconds)))
            }
            Request::Skip if self.pause().is_on(history::now()) => Err(Refusal::Paused),
            Request::Skip => self.set_pause(Pause::NextCopy),
            Request::Resume => self.set_pause(Pause::No),
            Request::Reload => {
                self.reload();
                Ok(())
            }
            Request::Understood => {
                self.history.forget_damage();
                Ok(())
            }
        };
        let _ = asker.send(done.map(|()| self.status()));
    }

    /// A card of a text that the user changed. The one it comes from stays.
    fn make(&mut self, text: String) -> Result<CardId, Refusal> {
        let limits = self.limits;
        if text.len() as u64 > limits.item_bytes {
            return Err(Refusal::TooLarge(limits.item_bytes));
        }
        let draft = Draft::of_text(text.into_bytes());
        let arrival = self.history.arrival();
        Ok(self.with_history(|history| history.add(&draft, arrival, &limits))?)
    }

    /// The card was taken. It is on the clipboard whatever the disk says.
    fn renew(&mut self, card: CardId) {
        if let Err(problem) = self.with_history(|history| history.renew(card)) {
            tracing::error!("a card that was taken keeps its old place: {problem:?}");
        }
    }

    fn clear(&mut self) -> Result<(), Refusal> {
        // A copy from before must not come in after.
        self.reading.clear();
        if matches!(self.held, Held::Reading) {
            self.held = Held::Nothing;
            self.status.last = None;
        }
        self.with_history(History::clear)?;
        self.status.overdue = None;
        self.status.taken_back = None;
        self.forget_what_is_gone();
        if matches!(self.held, Held::Nothing) {
            // Nor after the next start, whatever became of it.
            self.leave_the_copy_alone();
        }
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
        if matches!(self.held, Held::Ours(_)) {
            if let Err(error) = clipboard::clear() {
                tracing::error!("cannot empty the clipboard: {error}");
            }
        } else {
            self.leave_the_copy_alone();
        }
        self.held = Held::Nothing;
    }

    /// Its program still offers a copy whose card is gone. The next daemon must
    /// not make a new card of it.
    fn leave_the_copy_alone(&self) {
        if self.emptied.is_none() && left_out::read(&self.places).is_none() {
            left_out::write(&self.places, Some(&NotKept::Deleted));
        }
    }

    fn pause(&self) -> Pause {
        *self.shared.pause()
    }

    fn set_pause(&mut self, pause: Pause) -> Result<(), Refusal> {
        let written = pause.write(&self.places.paused());
        // A pause that cannot be written still works until the daemon stops. A
        // file that stays would pause again later, without a word.
        if pause != Pause::No || written.is_ok() {
            *self.shared.pause() = pause;
        }
        written.map_err(|error| Refusal::Storage(error.into()))
    }

    /// The file of a pause that is over: its time has passed, or the one copy
    /// that was asked for is left out.
    fn has_old_pause(&self) -> bool {
        self.pause() == Pause::No && self.places.paused().exists()
    }

    /// Ends a pause whose time has passed, and removes the file that is left of
    /// it. The pause ends even if the file stays, which knows its own end.
    fn forget_old_pause(&mut self, now: i64) {
        let is_over = |pause: &Pause| pause.end().is_some_and(|end| end <= now);
        let mut pause = self.shared.pause();
        if is_over(&pause) {
            *pause = Pause::No;
        }
        drop(pause);
        if !self.has_old_pause() {
            self.pause_rests_until = None;
            return;
        }
        if self.pause_rests_until.is_some_and(|until| now < until) {
            return;
        }
        match Pause::No.write(&self.places.paused()) {
            Ok(()) => self.pause_rests_until = None,
            Err(error) => {
                if self.pause_rests_until.is_none() {
                    tracing::error!("the pause is over and its file stays: {error}");
                }
                self.pause_rests_until = Some(now + REST);
            }
        }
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
                    if let Refusal::Storage(problem) = refusal {
                        self.status.overdue = Some(problem);
                    }
                }
            }
            Lock::Locked => {}
        }
    }

    fn on_clipboard(&self) -> Option<CardId> {
        match self.held {
            Held::Ours(card) | Held::Kept { card, .. } if self.emptied.is_none() => Some(card),
            _ => None,
        }
    }

    fn status(&self) -> Status {
        let (pause, now) = (self.pause(), history::now());
        Status {
            // It can have reached its limits since.
            on_clipboard: self
                .on_clipboard()
                .filter(|card| self.history.has(*card).unwrap_or(false)),
            paused: pause.is_on(now),
            paused_until: pause.end().filter(|end| now < *end),
            skips: pause == Pause::NextCopy,
            taken_back: self.status.taken_back.filter(|taken| now < taken.until),
            in_memory: self.history.refused().cloned(),
            rescued: self.history.rescued(),
            lock_unknown: self.settings.clear_on_lock && !self.lock_is_known,
            ..self.status.clone()
        }
    }

    /// How long nothing has to be done.
    pub fn time_to_next(&self) -> Duration {
        let now = history::now();
        let expiry = self.history.next_expiry(&self.limits).ok().flatten();
        let expiry = expiry.map(|at| at.max(self.rest_until));
        let save = self.history.refused().map(|_| self.save_at);
        let next = expiry.into_iter().chain(save).chain(self.pause().end());
        let next = next.min().map_or(ROUND, |at| {
            Duration::from_secs(at.saturating_sub(now).max(0) as u64)
        });
        let offered = self.offered.as_ref().map_or(ROUND, |offered| {
            offered.until.saturating_duration_since(Instant::now())
        });
        ROUND.min(next).min(offered)
    }

    pub fn do_what_is_due(&mut self, now: i64) {
        no_answer(
            self.offered
                .take_if(|offered| offered.until <= Instant::now()),
        );
        let is_over = self.pause().end().is_some_and(|end| end <= now);
        if is_over || self.pause_rests_until.is_some() {
            self.forget_old_pause(now);
        }
        if self.history.refused().is_some() && self.save_at <= now {
            self.save_at = now + NEXT_TRY;
            self.history.save();
        }
        let is_due = |at| at <= now && self.rest_until <= now;
        if matches!(self.history.next_expiry(&self.limits), Ok(Some(at)) if is_due(at)) {
            self.clean(now);
        }
    }

    fn clean(&mut self, now: i64) {
        let limits = self.limits;
        let cleaned = self.with_history(|history| history.clean(&limits, now));
        self.rest_until = 0;
        if let Err(problem) = &cleaned {
            tracing::error!("old cards are not deleted: {problem:?}");
            self.rest_until = now + REST;
        }
        self.status.overdue = cleaned.err();
        if let Held::Kept { card, .. } = self.held
            && !self.history.has(card).unwrap_or(true)
        {
            // Its time is over. The next daemon would give it a new one.
            self.leave_the_copy_alone();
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
