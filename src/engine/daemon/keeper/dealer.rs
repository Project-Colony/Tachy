//! The pile, card after card: each one goes on the clipboard, then into the window
//! that has the keyboard.

use super::{Asker, Event, Held, Keeper, OFFERING, PREPARING, Wish, found};
use crate::engine::card::CardId;
use crate::engine::clipboard::Asked;
use crate::engine::control::{PileNow, Refusal, Status};
use crate::engine::history;
use crate::engine::paste::Target;
use crate::engine::pile::{Next, Pile};
use crate::engine::program;
use std::process::{Command, Stdio};
use std::sync::mpsc::sync_channel;
use std::thread;
use std::time::{Duration, Instant};

/// For the other programs that follow the clipboard to read a new card, before the
/// shortcut is sent: who reads after that is the window.
const FOLLOWERS: Duration = Duration::from_millis(50);
/// The next card never takes the place of one before this time. A follower can be
/// late, and look like the window.
const PASTING: Duration = Duration::from_millis(250);
/// A window can read a card in several ways, one after the other.
const QUIET: Duration = Duration::from_millis(100);
/// For a window that is busy to read the card.
///
/// shortcut: a window that is busy for longer than this gets the card after it when
/// `next` was pressed again meanwhile. One that has read the card before the shortcut
/// cannot be told from it, as Wine does, and must not hold the pile for good.
const LONGEST: Duration = Duration::from_secs(4);

impl Keeper {
    /// Every copy joins a pile from now on. One that collects already goes on.
    pub(super) fn collect(&mut self) -> Result<(), Refusal> {
        let now = history::now();
        if self.pause().is_on(now) {
            return Err(Refusal::Paused);
        }
        match &mut self.pile {
            Some(pile) if pile.collects() => pile.touch(now),
            _ => self.pile = Some(Pile::collecting(now)),
        }
        self.pile_changed();
        show_the_tab();
        Ok(())
    }

    /// Makes a pile of these cards, and puts the first one on the clipboard. The
    /// answer comes when it is there. The user pastes it, so the next one is the
    /// second, unless Tachy `pastes`. A pile that is there takes them all.
    pub(super) fn pile_up(
        &mut self,
        cards: &[CardId],
        is_plain: bool,
        pastes: bool,
        asker: Asker,
    ) -> Result<(), Refusal> {
        let now = history::now();
        let is_open = self.pile_now().is_some();
        if let Some(pile) = self.pile.as_mut().filter(|_| is_open) {
            pile.add(cards, is_plain, now);
            self.pile_changed();
            let _ = asker.send(Ok(self.status()));
            return Ok(());
        }
        let mut pile = Pile::of(cards, is_plain, now);
        let Next::Card { card, .. } = pile.next(|card| self.is_there(card)) else {
            return Err(Refusal::NoCard);
        };
        let is_there = self.offers_already(card, is_plain);
        if !is_there {
            self.offer(Wish::in_a_row(card, is_plain), Some(asker.clone()))?;
        }
        if !pastes {
            pile.deal(card, |card| self.is_there(card), now);
        }
        self.pile = Some(pile);
        self.pile_changed();
        show_the_tab();
        if is_there {
            let _ = asker.send(Ok(self.status()));
        }
        Ok(())
    }

    pub(super) fn end_pile(&mut self) {
        self.pile = None;
        self.pile_changed();
    }

    pub(super) fn step_back(&mut self) -> Result<(), Refusal> {
        let mut pile = self.pile.take().ok_or(Refusal::NoPile)?;
        let was_over = pile.is_over(|card| self.is_there(card));
        let has_moved = pile.step_back(|card| self.is_there(card), history::now());
        self.pile = Some(pile);
        self.pile_changed();
        if was_over && has_moved {
            show_the_tab();
        }
        found(Ok(has_moved)).map_err(|_| Refusal::PileAtStart)
    }

    /// Pastes the next card. Two of these one after the other take their turn, or
    /// the second would take the place of the first before it is pasted.
    pub(super) fn deal(&mut self, asker: Asker, is_plain: bool) {
        self.waiting.push_back((asker, is_plain));
        self.deal_to_the_next();
    }

    fn deal_to_the_next(&mut self) {
        while !self.is_dealing
            && let Some((asker, is_plain)) = self.waiting.pop_front()
        {
            if let Err(refusal) = self.begin_to_deal(&asker, is_plain) {
                let _ = asker.send(Err(refusal));
            }
        }
    }

    fn begin_to_deal(&mut self, asker: &Asker, plain: bool) -> Result<(), Refusal> {
        let pile = self.pile.as_ref().ok_or(Refusal::NoPile)?;
        let (card, is_plain) = match pile.next(|card| self.is_there(card)) {
            Next::Card { card, is_plain } => (card, is_plain || plain),
            Next::Coming => return Err(Refusal::PileComing),
            Next::Nothing => return Err(Refusal::NoPile),
        };
        let face = self.with_history(|history| Ok(history.card(card)?.map(|card| card.face)))?;
        let face = face.ok_or(Refusal::NoCard)?;
        // `None` on a desktop where the user pastes.
        let window = Target::that_has_the_keyboard().map_err(|_| Refusal::NoWindow)?;
        let (done, shown) = sync_channel(1);
        // Only of its own offers does Tachy know who reads them.
        let is_ours = matches!(self.held, Held::Ours { .. });
        if is_ours && self.offers_already(card, is_plain) {
            let _ = done.send(Ok(Status::default()));
        } else {
            self.offer(Wish::in_a_row(card, is_plain), Some(done))?;
        }
        self.is_dealing = true;
        let (events, asker, asked) = (self.events.clone(), asker.clone(), self.asked.clone());
        thread::spawn(move || {
            let shown = shown.recv_timeout(PREPARING + OFFERING * 2);
            let mut pressed = None;
            let result = shown.unwrap_or(Err(Refusal::NoAnswer)).and_then(|_| {
                let Some(window) = window else {
                    return Ok(());
                };
                thread::sleep(FOLLOWERS);
                pressed = Some(Instant::now());
                window.press(&face).map_err(|error| {
                    tracing::warn!("a card of the pile is not pasted: {error:?}");
                    pressed = None;
                    Refusal::NoWindow
                })
            });
            let _ = events.send(Event::Dealt {
                card,
                result,
                asker,
            });
            if let Some(pressed) = pressed {
                wait_for_the_window(&asked, pressed);
            }
            let _ = events.send(Event::Taken);
        });
        Ok(())
    }

    /// The card was pasted, or its window is gone: the pile waits then.
    pub(super) fn dealt(&mut self, card: CardId, result: Result<(), Refusal>, asker: &Asker) {
        if result.is_ok()
            && let Some(mut pile) = self.pile.take()
        {
            pile.deal(card, |card| self.is_there(card), history::now());
            self.pile = Some(pile);
            self.pile_changed();
        }
        let _ = asker.send(result.map(|()| self.status()));
    }

    pub(super) fn taken(&mut self) {
        self.is_dealing = false;
        self.deal_to_the_next();
    }

    pub(super) fn pile_changed(&self) {
        Pile::write(self.pile.as_ref(), &self.places);
    }

    /// One that is over is kept for a step back, and nobody hears of it.
    pub(super) fn pile_now(&self) -> Option<PileNow> {
        let pile = self.pile.as_ref()?;
        // The tab asks for this many times a second.
        let cards = self.history.ids().unwrap_or_default();
        let has = |card| cards.contains(&card);
        if pile.is_over(has) {
            return None;
        }
        Some(PileNow {
            next: match pile.next(has) {
                Next::Card { card, .. } => Some(card),
                Next::Coming | Next::Nothing => None,
            },
            left: pile.left(has),
            collects: pile.collects(),
            left_out: pile.left_out(),
        })
    }

    fn is_there(&self, card: CardId) -> bool {
        self.history.has(card).unwrap_or(false)
    }
}

/// Until the window that was told to paste has read the card.
fn wait_for_the_window(asked: &Asked, pressed: Instant) {
    let has_read = || {
        let last = asked.last().filter(|last| *last > pressed);
        last.is_some_and(|last| last.elapsed() > QUIET)
    };
    while pressed.elapsed() < PASTING || !has_read() {
        if pressed.elapsed() > LONGEST {
            tracing::info!("no window has read the card that was pasted");
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

/// The tab at the bottom of the screen is a program of its own: it shows what comes
/// next for as long as there is a pile. One that is there already stays.
pub(super) fn show_the_tab() {
    let tab = program::path().and_then(|program| {
        Command::new(program)
            .arg("tab")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
    });
    match tab {
        // Or it would stay as a zombie until the daemon ends.
        Ok(mut tab) => drop(thread::spawn(move || tab.wait())),
        Err(error) => tracing::warn!("nothing shows the pile: {error}"),
    }
}
