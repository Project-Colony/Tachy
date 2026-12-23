//! The pile, card after card: each one goes on the clipboard, then into the window
//! that has the keyboard.

use super::{Asker, Event, Keeper, OFFERING, PREPARING, Wish, found};
use crate::engine::card::CardId;
use crate::engine::control::{PileNow, Refusal, Status};
use crate::engine::history;
use crate::engine::paste::Target;
use crate::engine::pile::{Next, Pile};
use crate::engine::program;
use std::process::{Command, Stdio};
use std::sync::mpsc::sync_channel;
use std::thread;
use std::time::Duration;

/// For the window to ask for what is pasted, before the next card takes its place.
const PASTING: Duration = Duration::from_millis(250);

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
    /// answer comes when it is there.
    pub(super) fn start_pile(&mut self, cards: &[CardId], asker: Asker) -> Result<(), Refusal> {
        let pile = Pile::of(cards, history::now());
        let Next::Card(first) = pile.next(|card| self.is_there(card)) else {
            return Err(Refusal::NoCard);
        };
        let is_there = self.offers_already(first, false);
        if !is_there {
            self.offer(Wish::in_a_row(first), Some(asker.clone()))?;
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
    pub(super) fn deal(&mut self, asker: Asker) {
        self.waiting.push_back(asker);
        self.deal_to_the_next();
    }

    fn deal_to_the_next(&mut self) {
        while !self.is_dealing
            && let Some(asker) = self.waiting.pop_front()
        {
            if let Err(refusal) = self.begin_to_deal(&asker) {
                let _ = asker.send(Err(refusal));
            }
        }
    }

    fn begin_to_deal(&mut self, asker: &Asker) -> Result<(), Refusal> {
        let pile = self.pile.as_ref().ok_or(Refusal::NoPile)?;
        let card = match pile.next(|card| self.is_there(card)) {
            Next::Card(card) => card,
            Next::Coming => return Err(Refusal::PileComing),
            Next::Nothing => return Err(Refusal::NoPile),
        };
        let face = self.with_history(|history| Ok(history.card(card)?.map(|card| card.face)))?;
        let face = face.ok_or(Refusal::NoCard)?;
        // `None` on a desktop where the user pastes.
        let window = Target::that_has_the_keyboard().map_err(|_| Refusal::NoWindow)?;
        let (done, shown) = sync_channel(1);
        if self.offers_already(card, false) {
            let _ = done.send(Ok(Status::default()));
        } else {
            self.offer(Wish::in_a_row(card), Some(done))?;
        }
        self.is_dealing = true;
        let (events, asker) = (self.events.clone(), asker.clone());
        thread::spawn(move || {
            let shown = shown.recv_timeout(PREPARING + OFFERING * 2);
            let result = shown.unwrap_or(Err(Refusal::NoAnswer)).and_then(|_| {
                let Some(window) = window else {
                    return Ok(());
                };
                window.press(&face).map_err(|error| {
                    tracing::warn!("a card of the pile is not pasted: {error:?}");
                    Refusal::NoWindow
                })?;
                thread::sleep(PASTING);
                Ok(())
            });
            let _ = events.send(Event::Dealt {
                card,
                result,
                asker,
            });
        });
        Ok(())
    }

    /// The window has the card, or is gone: the pile waits then.
    pub(super) fn dealt(&mut self, card: CardId, result: Result<(), Refusal>, asker: &Asker) {
        self.is_dealing = false;
        if result.is_ok()
            && let Some(mut pile) = self.pile.take()
        {
            pile.deal(card, |card| self.is_there(card), history::now());
            self.pile = Some(pile);
            self.pile_changed();
        }
        let _ = asker.send(result.map(|()| self.status()));
        self.deal_to_the_next();
    }

    pub(super) fn pile_changed(&self) {
        Pile::write(self.pile.as_ref(), &self.places);
    }

    /// One that is over is kept for a step back, and nobody hears of it.
    pub(super) fn pile_now(&self) -> Option<PileNow> {
        let has = |card| self.is_there(card);
        let pile = self.pile.as_ref().filter(|pile| !pile.is_over(has))?;
        Some(PileNow {
            next: match pile.next(has) {
                Next::Card(card) => Some(card),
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
