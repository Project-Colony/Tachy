//! The one that decides: what enters the history, what leaves it, and what goes
//! back on the clipboard.

mod dealer;

use super::{Asker, Event, ReadSettings};
use crate::engine::card::name;
use crate::engine::card::{CardId, Content, Draft};
use crate::engine::clipboard::{self, Asked, Shared, Watch, Watched};
use crate::engine::control::{
    Became, Deleted, Emptied, Forgot, HiddenCard, LastCopy, NotKept, Refusal, Request, Status,
};
use crate::engine::files::FileList;
use crate::engine::history::{self, Arrival, History, Home, StorageProblem};
use crate::engine::left_out;
use crate::engine::lock::Lock;
use crate::engine::origin::Owner;
use crate::engine::outbox;
use crate::engine::pause::Pause;
use crate::engine::pile::Pile;
use crate::engine::places::Places;
use crate::engine::settings::{Limits, Settings};
use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::Ordering;
use std::sync::mpsc::Sender;
use std::sync::{Arc, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// A program that copies again can empty the clipboard just before.
const MOMENT: Duration = Duration::from_millis(100);
/// For a program to end after its copy has gone.
const FAREWELL: Duration = Duration::from_secs(2);
/// For a large picture to be made into the type that every program takes.
const PREPARING: Duration = Duration::from_secs(5);
/// For the desktop to show an offer of Tachy. It can take more than a second on a busy
/// computer. After this time the hand says that nobody answered, although the card can
/// still come.
const OFFERING: Duration = Duration::from_secs(4);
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
    /// Offered by Tachy, without its formatting when it `is_plain`.
    Ours { card: CardId, is_plain: bool },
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

/// A card that goes on the clipboard, and how.
#[derive(Debug, Clone, Copy)]
struct Wish {
    card: CardId,
    /// Without the formatting of its text.
    is_plain: bool,
    /// It keeps its place among the cards: others of the pile follow.
    is_in_a_row: bool,
}

impl Wish {
    fn new(card: CardId, is_plain: bool) -> Self {
        Self {
            card,
            is_plain,
            is_in_a_row: false,
        }
    }

    fn in_a_row(card: CardId, is_plain: bool) -> Self {
        Self {
            is_in_a_row: true,
            ..Self::new(card, is_plain)
        }
    }
}

/// An offer of Tachy that the desktop has not shown yet.
struct Offered {
    number: u64,
    wish: Wish,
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

/// Cards that were deleted together a moment ago.
struct Removed {
    cards: Vec<CardId>,
    until: i64,
    /// What the clipboard held, if it was one of them, and the number of that copy.
    held: Option<(u64, Held)>,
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
    /// Every copy up to this number was erased, those that were on their way here
    /// too.
    erased_up_to: u64,
    offered: Option<Offered>,
    /// When a program read what Tachy offers.
    asked: Asked,
    /// The last one is brought back first.
    removed: Vec<Removed>,
    last_offer: u64,
    /// After a failure to clean, until when not to try again.
    rest_until: i64,
    /// The same for the file of a pause that is over.
    pause_rests_until: Option<i64>,
    /// After a history could not go where it should be, when to try again.
    move_at: i64,
    /// When the disk is asked again to take the cards that are in memory.
    save_at: i64,
    /// When the files that were made for other programs are looked at again.
    tidy_at: i64,
    status: Status,
    lock_is_known: bool,
    /// The cards that wait to be pasted one after the other.
    pile: Option<Pile>,
    /// One of them is on its way to a window.
    is_dealing: bool,
    /// Who asked for the next ones meanwhile, and whether without the formatting.
    waiting: VecDeque<(Asker, bool)>,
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
            erased_up_to: 0,
            offered: None,
            asked: Asked::default(),
            removed: Vec::new(),
            last_offer: 0,
            rest_until: 0,
            pause_rests_until: None,
            move_at: 0,
            save_at: 0,
            tidy_at: 0,
            status: Status {
                version: env!("CARGO_PKG_VERSION").to_string(),
                ..Status::default()
            },
            // Until the bus has answered: no alarm for the first moments.
            lock_is_known: true,
            pile: None,
            is_dealing: false,
            waiting: VecDeque::new(),
        };
        keeper.pile = Pile::read(&keeper.places, history::now());
        if keeper.pile_now().is_some() {
            dealer::show_the_tab();
        }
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
            Event::Dealt {
                card,
                result,
                asker,
            } => self.dealt(card, result, &asker),
            Event::Taken => self.taken(),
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

    fn copied(&mut self, ticket: u64, mut watch: Watch) {
        if watch == Watch::Reading && ticket <= self.erased_up_to {
            watch = Watch::NotKept(NotKept::Deleted);
        }
        self.ticket = ticket;
        self.emptied = None;
        let is_own = matches!(watch, Watch::Own(_));
        if !is_own {
            no_answer(self.offered.take_if(|offered| !offered.is_sent));
        }
        let is_on_purpose = |reason: &&NotKept| {
            matches!(
                reason,
                NotKept::Paused | NotKept::Skipped | NotKept::Deleted | NotKept::Listed(_)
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
        // The first report is about a copy that was there before the daemon.
        if let Some(pile) = self.pile.as_mut().filter(|_| ticket > 1) {
            match &watch {
                Watch::Reading => pile.expect(ticket),
                Watch::NotKept(reason) => pile.leave_out(reason, history::now()),
                Watch::Own(_) => {}
            }
            self.pile_changed();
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
    fn read(&mut self, ticket: u64, result: Result<Box<Draft>, NotKept>, owner: Option<Owner>) {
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
        if let Some(pile) = &mut self.pile {
            let now = history::now();
            let card = match &kept {
                Ok(Held::Kept { card, .. }) => Some(*card),
                _ => None,
            };
            pile.arrived(ticket, card, now);
            if let Err(reason) = &kept {
                pile.leave_out(reason, now);
            }
            self.pile_changed();
        }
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
                self.status.taken_back = Some(HiddenCard {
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
        self.removed.retain_mut(|removed| {
            removed.cards.retain(|deleted| *deleted != card);
            !removed.cards.is_empty()
        });
    }

    fn now_holds(&mut self, at: i64, kept: Result<Held, NotKept>) {
        let became = match &kept {
            Ok(Held::Kept { card, .. } | Held::Ours { card, .. }) => Became::Kept(*card),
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
        if let Some(NotKept::Secret | NotKept::Deleted) = self.status.last_refused() {
            // It is gone: nobody has to hear that there was one.
            self.status.last = None;
        }
        match self.held {
            Held::Kept { .. } => self.settle(),
            // Another program took it away, and meant it.
            Held::Ours { .. } => self.held = Held::Nothing,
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
        if comes_back && let Err(refusal) = self.offer(Wish::new(card, false), None) {
            tracing::warn!("the last copy is not given back: {refusal:?}");
        }
    }

    /// Puts a card on the clipboard. The answer comes when the desktop shows
    /// it.
    fn offer(&mut self, wish: Wish, asker: Option<Asker>) -> Result<(), Refusal> {
        let card = wish.card;
        let (content, formats) = self.with_history(|history| {
            let formats = if wish.is_plain {
                Vec::new()
            } else {
                history.formats(card)?
            };
            Ok((history.content(card)?, formats))
        })?;
        let content = content.ok_or(Refusal::NoCard)?;
        self.last_offer += 1;
        let number = self.last_offer;
        let replaced = self.offered.replace(Offered {
            number,
            wish,
            until: Instant::now() + PREPARING,
            is_sent: false,
            asker,
        });
        no_answer(replaced);
        let events = self.events.clone();
        thread::spawn(move || {
            let offer = clipboard::prepare(content, formats);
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
        if let Err(error) = clipboard::offer(offer, number, &self.asked) {
            tracing::error!("cannot offer a card: {error}");
            no_answer(self.offered.take());
        }
    }

    fn offer_shown(&mut self, number: u64) {
        let Some(offered) = self.offered.take_if(|offered| offered.number == number) else {
            // Of a daemon that has ended, or copied by another program.
            if !matches!(self.held, Held::Ours { .. }) {
                self.held = Held::Nothing;
                self.status.last = None;
            }
            return;
        };
        let held = Held::Ours {
            card: offered.wish.card,
            is_plain: offered.wish.is_plain,
        };
        self.now_holds(history::now(), Ok(held));
        if let Some(asker) = offered.asker {
            if !offered.wish.is_in_a_row {
                self.renew(offered.wish.card);
            }
            let _ = asker.send(Ok(self.status()));
        }
    }

    fn answer(&mut self, request: Request, asker: Asker) {
        let done = match request {
            Request::Status => Ok(()),
            Request::Take(card) | Request::TakePlain(card) => {
                let is_plain = request == Request::TakePlain(card);
                if self.offers_already(card, is_plain) {
                    self.renew(card);
                    Ok(())
                } else {
                    match self.offer(Wish::new(card, is_plain), Some(asker.clone())) {
                        // Answered later, by `offer_shown`.
                        Ok(()) => return,
                        refused => refused,
                    }
                }
            }
            Request::Make(text) => {
                let made = self.make(&Draft::of_text(text.into_bytes()));
                match made.and_then(|card| self.offer(Wish::new(card, true), Some(asker.clone()))) {
                    Ok(()) => return,
                    refused => refused,
                }
            }
            Request::MakeFiles(list) => {
                let files = FileList::from_uri_list(list.as_bytes());
                let made = self.make(&Draft::of_files(files));
                match made.and_then(|card| self.offer(Wish::new(card, true), Some(asker.clone()))) {
                    Ok(()) => return,
                    refused => refused,
                }
            }
            Request::Pin(cards) => found(self.with_history(|history| history.pin(&cards))),
            Request::Unpin(cards) => found(self.with_history(|history| {
                let mut found = false;
                for card in &cards {
                    found |= history.unpin(*card)?;
                }
                Ok(found)
            })),
            Request::Delete(cards) => self.delete(&cards),
            Request::Undo => self.undo(),
            Request::Forget { since, with_pins } => match self.forget(since, with_pins) {
                Ok(forgot) => {
                    let status = Status {
                        forgot: Some(forgot),
                        ..self.status()
                    };
                    let _ = asker.send(Ok(status));
                    return;
                }
                Err(refusal) => Err(refusal),
            },
            Request::Name(card, typed) => {
                let name = name(&typed);
                found(self.with_history(|history| history.name(card, name.as_deref())))
            }
            Request::SwapPins(one, other) => {
                found(self.with_history(|history| history.swap_pins(one, other)))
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
            Request::Collect => self.collect(),
            Request::Pile {
                cards,
                plain,
                pastes,
            } => match self.pile_up(&cards, plain, pastes, asker.clone()) {
                Ok(()) => return,
                refused => refused,
            },
            Request::Next { plain } => return self.deal(asker, plain),
            Request::Back => self.step_back(),
            Request::EndPile => {
                self.end_pile();
                Ok(())
            }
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

    /// A card of what the user made of others, which stay.
    fn make(&mut self, draft: &Draft) -> Result<CardId, Refusal> {
        let limits = self.limits;
        if draft.content.stored().1.len() as u64 > limits.item_bytes {
            return Err(Refusal::TooLarge(limits.item_bytes));
        }
        let arrival = self.history.arrival();
        let card = self.with_history(|history| history.add(draft, arrival, &limits))?;
        // The same text can have a card that was deleted a moment ago.
        self.is_shown_again(card);
        Ok(card)
    }

    /// The card was taken. It is on the clipboard whatever the disk says.
    fn renew(&mut self, card: CardId) {
        if let Err(problem) = self.with_history(|history| history.renew(card)) {
            tracing::error!("a card that was taken keeps its old place: {problem:?}");
        }
    }

    /// Hides cards. They are erased a few seconds later, or when the daemon starts
    /// again. One undo brings them back.
    fn delete(&mut self, cards: &[CardId]) -> Result<(), Refusal> {
        let now = history::now();
        let mut hidden = Vec::new();
        let done = self.with_history(|history| {
            for card in cards {
                if history.hide(*card, now)? {
                    hidden.push(*card);
                }
            }
            Ok(())
        });
        if hidden.is_empty() {
            return done.map_err(Into::into).and(Err(Refusal::NoCard));
        }
        self.removed.retain(|removed| removed.until > now);
        let held = self.forget_what_is_gone();
        self.removed.push(Removed {
            cards: hidden,
            until: now + history::HIDDEN,
            held: held.map(|held| (self.ticket, held)),
        });
        Ok(done?)
    }

    /// Brings what was deleted last back, on the clipboard too if nothing else was
    /// copied since.
    fn undo(&mut self) -> Result<(), Refusal> {
        let now = history::now();
        self.removed.retain(|removed| removed.until > now);
        let removed = self.removed.pop().ok_or(Refusal::NothingToUndo)?;
        found(self.with_history(|history| {
            let mut found = false;
            for card in &removed.cards {
                found |= history.show(*card)?;
            }
            Ok(found)
        }))?;
        match removed.held {
            Some((ticket, held)) if ticket == self.ticket && matches!(self.held, Held::Nothing) => {
                if let Held::Ours { card, is_plain } = held {
                    // The clipboard was emptied with it.
                    self.offer(Wish::new(card, is_plain), None)?;
                } else {
                    left_out::write(&self.places, None);
                    self.held = held;
                    // Its program can have ended in between.
                    self.settle();
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Erases the last minutes, or everything, for good: the cards, those that
    /// could still come back, what is arriving, and the clipboard if its copy is
    /// from then. The clipboard goes first: many cards take seconds.
    fn forget(&mut self, since: Option<i64>, with_pins: bool) -> Result<Forgot, Refusal> {
        self.shared.catch_up();
        let clipboard = self.is_clipboard_from(since, with_pins)?;
        self.forget_what_arrives();
        if clipboard {
            self.held = Held::Nothing;
            // Until the desktop says that it is empty.
            self.leave_the_copy_alone();
            self.status.last = None;
            empty_the_clipboard();
        }
        // Nobody knows which cards they were made of.
        outbox::clean(&self.places, true);
        let cards = self.with_history(|history| history.forget(since, with_pins))?;
        self.status.overdue = None;
        self.status.taken_back = None;
        self.removed.clear();
        self.forget_what_is_gone();
        Ok(Forgot {
            cards,
            clipboard: if clipboard {
                Emptied::Yes
            } else {
                Emptied::NotOfThatTime
            },
        })
    }

    /// Whether what is on the clipboard, or about to be, goes with the cards that
    /// [`History::forget`] erases.
    fn is_clipboard_from(&self, since: Option<i64>, with_pins: bool) -> Result<bool, Refusal> {
        // Not heard of yet, so it was made this very moment.
        if self.shared.newest() > self.ticket {
            return Ok(true);
        }
        let goes = |card| self.history.is_from(card, since, with_pins);
        if let Some(offered) = self.offered.as_ref().filter(|offered| offered.is_sent)
            && goes(offered.wish.card)?
        {
            return Ok(true);
        }
        if self.emptied.is_some() {
            return Ok(false);
        }
        Ok(match self.held {
            Held::Ours { card, .. } | Held::Kept { card, .. } => goes(card)?,
            Held::Reading => true,
            // A copy that has no card is still a copy of that time.
            Held::Nothing => match (since, &self.status.last) {
                (Some(since), Some(last)) => last.at >= since,
                (since, _) => since.is_none(),
            },
        })
    }

    /// A copy from before must not come in after.
    fn forget_what_arrives(&mut self) {
        self.erased_up_to = self.shared.newest();
        self.reading.clear();
        if let Some(pile) = &mut self.pile {
            pile.forget_what_comes();
        }
        if matches!(self.held, Held::Reading) {
            self.held = Held::Nothing;
            if self
                .status
                .last
                .as_ref()
                .is_some_and(|last| last.became == Became::Reading)
            {
                self.status.last = None;
            }
        }
    }

    fn clear(&mut self) -> Result<(), Refusal> {
        self.shared.catch_up();
        self.forget_what_arrives();
        outbox::clean(&self.places, true);
        self.with_history(|history| history.forget(None, false))?;
        self.status.overdue = None;
        self.status.taken_back = None;
        self.removed.clear();
        self.forget_what_is_gone();
        if matches!(self.held, Held::Nothing) {
            // Nor after the next start, whatever became of it.
            self.leave_the_copy_alone();
        }
        Ok(())
    }

    /// A card that is gone does not stay on the clipboard by the hand of Tachy.
    /// What another program offers is left alone. What was held, if it was such a
    /// card.
    fn forget_what_is_gone(&mut self) -> Option<Held> {
        let history = &self.history;
        let is_gone = |card: CardId| !history.has(card).unwrap_or(true);
        let offered = self.offered.take_if(|offered| is_gone(offered.wish.card));
        let is_sent = offered.as_ref().is_some_and(|offered| offered.is_sent);
        no_answer(offered);
        let is_held = matches!(
            self.held,
            Held::Ours { card, .. } | Held::Kept { card, .. } if is_gone(card)
        );
        let held = is_held.then(|| std::mem::replace(&mut self.held, Held::Nothing));
        match &held {
            Some(Held::Ours { .. }) => empty_the_clipboard(),
            _ if is_sent => empty_the_clipboard(),
            Some(_) => self.leave_the_copy_alone(),
            None => {}
        }
        held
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
                let list = self.settings.never_kept.clone();
                *self
                    .shared
                    .never_kept
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner) = list;
                self.go_home();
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

    /// Takes the history where the user wants it, if it is not there.
    fn go_home(&mut self) {
        let (home, places) = (self.settings.home(), self.places.clone());
        let moved = self.with_history(|history| history.move_to(&places, home));
        self.status.not_moved = moved
            .inspect_err(|problem| tracing::error!("the history does not move: {problem:?}"))
            .err();
        self.move_at = history::now() + REST;
    }

    fn lock(&mut self, lock: Lock) {
        match lock {
            Lock::Watching => self.lock_is_known = true,
            Lock::Unknown(reason) => {
                tracing::warn!("nothing says when the session is locked: {reason}");
                self.lock_is_known = false;
            }
            Lock::Locked => {
                // Nothing of before the lock is pasted after it.
                self.end_pile();
                let erased = if self.settings.clear_on_lock {
                    self.clear()
                } else {
                    self.erase_what_waits()
                };
                if let Err(refusal) = erased {
                    tracing::error!("cards are not erased at lock: {refusal:?}");
                    if let Refusal::Storage(problem) = refusal {
                        self.status.overdue = Some(problem);
                    }
                }
            }
        }
    }

    /// Nobody can bring the deleted cards back any more.
    fn erase_what_waits(&mut self) -> Result<(), Refusal> {
        self.removed.clear();
        self.status.taken_back = None;
        Ok(self.with_history(History::erase_hidden)?)
    }

    fn on_clipboard(&self) -> Option<CardId> {
        match self.held {
            Held::Ours { card, .. } | Held::Kept { card, .. } if self.emptied.is_none() => {
                Some(card)
            }
            _ => None,
        }
    }

    /// Whether the clipboard has this card in the way that is asked for. The
    /// program that made the copy offers more types than a card has.
    fn offers_already(&self, card: CardId, is_plain: bool) -> bool {
        let way = match self.held {
            Held::Ours { is_plain, .. } => is_plain,
            _ => false,
        };
        self.on_clipboard() == Some(card) && way == is_plain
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
            deleted: self
                .removed
                .iter()
                .rfind(|removed| now < removed.until)
                .map(|removed| Deleted {
                    cards: removed.cards.clone(),
                    until: removed.until,
                }),
            pile: self.pile_now(),
            has_history_in_memory: self.history.home() == Home::Memory,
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
        let moving = self.status.not_moved.as_ref().map(|_| self.move_at);
        let next = expiry.into_iter().chain(save).chain(moving);
        let next = next.chain(self.pause().end());
        let next = next.chain(self.pile.as_ref().map(Pile::until));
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
        if self.tidy_at <= now {
            self.tidy_at = now + ROUND.as_secs().cast_signed();
            outbox::clean(&self.places, false);
        }
        if self.pile.as_ref().is_some_and(|pile| pile.until() <= now) {
            self.end_pile();
        }
        if self.history.refused().is_some() && self.save_at <= now {
            self.save_at = now + NEXT_TRY;
            self.history.save();
        }
        if self.status.not_moved.is_some() && self.move_at <= now {
            self.go_home();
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

fn empty_the_clipboard() {
    if let Err(error) = clipboard::clear() {
        tracing::error!("cannot empty the clipboard: {error}");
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
