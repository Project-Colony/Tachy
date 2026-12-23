//! The pile: cards that wait to be pasted one after the other, the first one
//! first. The daemon holds it, and writes it in a file of the session, so that one
//! that starts again goes on with it. Nothing of what the cards hold is there.

use super::card::CardId;
use super::control::NotKept;
use super::places::{Places, create_private_file, create_private_folder_of};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::time::{Duration, Instant};

/// Without a copy or a paste for this long, in seconds, it ends.
pub const LIFE: i64 = 300;

/// Some programs copy twice for one Ctrl+C, and nobody does it so fast.
const TWICE: Duration = Duration::from_millis(150);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Item {
    /// `None` while the copy is being read.
    card: Option<CardId>,
    /// It is pasted without the formatting of its text.
    is_plain: bool,
    /// The number of the copy, and when it came.
    #[serde(skip)]
    copy: Option<(u64, Instant)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pile {
    items: Vec<Item>,
    /// How many of them were pasted.
    dealt: usize,
    /// New copies join it.
    collects: bool,
    /// Copies that could not join it: a secret, or one that is too large.
    left_out: usize,
    /// When it ends, in seconds since 1970.
    until: i64,
}

/// What comes next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    Card {
        card: CardId,
        is_plain: bool,
    },
    /// Its program is still sending it.
    Coming,
    Nothing,
}

impl Pile {
    /// One that takes the copies that come.
    pub fn collecting(now: i64) -> Self {
        Self {
            items: Vec::new(),
            dealt: 0,
            collects: true,
            left_out: 0,
            until: now + LIFE,
        }
    }

    /// One of cards that were chosen.
    pub fn of(cards: &[CardId], is_plain: bool, now: i64) -> Self {
        let mut pile = Self {
            collects: false,
            ..Self::collecting(now)
        };
        pile.add(cards, is_plain, now);
        pile
    }

    /// Cards that were chosen come after those that wait already.
    pub fn add(&mut self, cards: &[CardId], is_plain: bool, now: i64) {
        let item = |card: &CardId| Item {
            card: Some(*card),
            is_plain,
            copy: None,
        };
        self.items.extend(cards.iter().map(item));
        self.touch(now);
    }

    pub fn collects(&self) -> bool {
        self.collects
    }

    pub fn left_out(&self) -> usize {
        self.left_out
    }

    pub fn until(&self) -> i64 {
        self.until
    }

    /// It was used: it has its whole time again.
    pub fn touch(&mut self, now: i64) {
        self.until = now + LIFE;
    }

    /// A copy takes its place, which it keeps however long it takes to come.
    pub fn expect(&mut self, number: u64) {
        if self.collects {
            self.items.push(Item {
                card: None,
                is_plain: false,
                copy: Some((number, Instant::now())),
            });
        }
    }

    /// The copy of that number is a card now, or it is not kept.
    pub fn arrived(&mut self, number: u64, card: Option<CardId>, now: i64) {
        let is_it = |item: &Item| item.copy.is_some_and(|copy| copy.0 == number);
        let Some(place) = self.items.iter().position(is_it) else {
            return;
        };
        self.touch(now);
        let came = self.items[place].copy;
        let is_twin = place.checked_sub(1).is_some_and(|before| {
            let before = &self.items[before];
            before.card == card
                && before
                    .copy
                    .zip(came)
                    .is_some_and(|(before, this)| this.1.duration_since(before.1) < TWICE)
        });
        if card.is_none() || is_twin {
            self.items.remove(place);
        } else {
            self.items[place].card = card;
        }
    }

    /// A copy that has no card. An empty one is no loss.
    pub fn leave_out(&mut self, reason: &NotKept, now: i64) {
        let is_nothing = matches!(reason, NotKept::Blank | NotKept::Emptied | NotKept::Deleted);
        if self.collects && !is_nothing {
            self.left_out += 1;
            self.touch(now);
        }
    }

    /// Everything that was on its way was erased.
    pub fn forget_what_comes(&mut self) {
        self.items.retain(|item| item.card.is_some());
    }

    /// The place of the next card. One that was deleted since is passed over, and
    /// counts again when it comes back.
    fn place(&self, has: &impl Fn(CardId) -> bool) -> Option<usize> {
        let left = self.items.iter().enumerate().skip(self.dealt);
        let mut there = left.filter(|(_, item)| item.card.is_none_or(has));
        there.next().map(|(place, _)| place)
    }

    pub fn next(&self, has: impl Fn(CardId) -> bool) -> Next {
        let Some(item) = self.place(&has).map(|place| &self.items[place]) else {
            return Next::Nothing;
        };
        item.card.map_or(Next::Coming, |card| Next::Card {
            card,
            is_plain: item.is_plain,
        })
    }

    /// How many are left to paste.
    pub fn left(&self, has: impl Fn(CardId) -> bool) -> usize {
        let left = self.items.iter().skip(self.dealt);
        left.filter(|item| item.card.is_none_or(&has)).count()
    }

    /// This card was pasted.
    pub fn deal(&mut self, card: CardId, has: impl Fn(CardId) -> bool, now: i64) {
        if let Some(place) = self.place(&has)
            && self.items[place].card == Some(card)
        {
            self.dealt = place + 1;
        }
        self.touch(now);
        if self.is_over(has) {
            // What is copied after the last paste is an ordinary copy.
            self.collects = false;
        }
    }

    /// The last card that was pasted is the next one again. `false` when there is
    /// none.
    pub fn step_back(&mut self, has: impl Fn(CardId) -> bool, now: i64) -> bool {
        let mut dealt = self.items[..self.dealt].iter();
        let Some(place) = dealt.rposition(|item| item.card.is_some_and(&has)) else {
            return false;
        };
        self.dealt = place;
        self.touch(now);
        true
    }

    /// Whether nothing is left to paste. One that still collects is not over before
    /// its first paste.
    pub fn is_over(&self, has: impl Fn(CardId) -> bool) -> bool {
        self.left(has) == 0 && (self.dealt > 0 || !self.collects)
    }

    /// The one that the last daemon left. `None` when its time has passed.
    pub fn read(places: &Places, now: i64) -> Option<Self> {
        let file = fs::read(places.pile()?).ok()?;
        let pile: Self = serde_json::from_slice(&file)
            .inspect_err(|error| tracing::warn!("the pile cannot be read: {error}"))
            .ok()?;
        (pile.until > now && pile.dealt <= pile.items.len()).then_some(pile)
    }

    /// Writes it down, or removes what is left of the last one.
    pub fn write(pile: Option<&Self>, places: &Places) {
        let Some(file) = places.pile() else {
            return;
        };
        let written = match pile {
            Some(pile) => {
                let mut pile = pile.clone();
                pile.forget_what_comes();
                create_private_folder_of(&file)
                    .and_then(|()| create_private_file(&file))
                    .and_then(|_| fs::write(&file, serde_json::to_vec(&pile)?))
            }
            None => match fs::remove_file(&file) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                removed => removed,
            },
        };
        if let Err(error) = written {
            tracing::warn!("the pile will not outlive this daemon: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(_: CardId) -> bool {
        true
    }

    fn cards(numbers: &[i64]) -> Vec<CardId> {
        numbers.iter().map(|number| CardId(*number)).collect()
    }

    fn next(card: i64) -> Next {
        Next::Card {
            card: CardId(card),
            is_plain: false,
        }
    }

    /// Pastes to the end.
    fn dealt(mut pile: Pile, has: impl Fn(CardId) -> bool) -> Vec<i64> {
        let mut numbers = Vec::new();
        while let Next::Card { card, .. } = pile.next(&has) {
            pile.deal(card, &has, 0);
            numbers.push(card.number());
        }
        assert!(pile.is_over(&has));
        numbers
    }

    #[test]
    fn copies_keep_the_order_in_which_they_came() {
        let mut pile = Pile::collecting(0);
        assert!(!pile.is_over(all), "it waits for the first one");
        for number in 1..=3 {
            pile.expect(number);
        }
        pile.arrived(2, Some(CardId(20)), 0);
        assert_eq!(pile.next(all), Next::Coming, "the first one is slow");
        pile.arrived(3, None, 0);
        pile.arrived(1, Some(CardId(10)), 0);
        assert_eq!(pile.left(all), 2);
        assert_eq!(dealt(pile, all), [10, 20]);
    }

    #[test]
    fn the_same_text_copied_twice_is_there_twice_but_not_within_a_moment() {
        let mut pile = Pile::collecting(0);
        for number in 1..=2 {
            pile.expect(number);
            pile.arrived(number, Some(CardId(7)), 0);
        }
        assert_eq!(pile.left(all), 1, "one Ctrl+C of an odd program");
        std::thread::sleep(TWICE);
        pile.expect(3);
        pile.arrived(3, Some(CardId(7)), 0);
        assert_eq!(dealt(pile, all), [7, 7]);
    }

    #[test]
    fn what_cannot_join_is_counted_and_an_empty_copy_is_not() {
        let mut pile = Pile::collecting(0);
        for reason in [NotKept::Secret, NotKept::TooLarge(1), NotKept::Emptied] {
            pile.leave_out(&reason, 9);
        }
        assert_eq!((pile.left_out(), pile.until()), (2, 9 + LIFE));
        let mut chosen = Pile::of(&cards(&[1]), false, 0);
        chosen.leave_out(&NotKept::Secret, 9);
        chosen.expect(1);
        assert_eq!((chosen.left_out(), chosen.left(all)), (0, 1));
    }

    #[test]
    fn a_step_back_gives_the_last_one_again_even_at_the_end() {
        let mut pile = Pile::of(&cards(&[1, 2, 3]), false, 0);
        assert!(!pile.step_back(all, 0));
        for card in cards(&[1, 2, 3]) {
            pile.deal(card, all, 0);
        }
        assert!(pile.is_over(all));
        assert!(pile.step_back(all, 5));
        assert_eq!(pile.next(all), next(3));
        assert!(!pile.is_over(all));
        // The one that would be next is not the one that was pasted.
        pile.deal(CardId(1), all, 0);
        assert_eq!(pile.next(all), next(3));
    }

    #[test]
    fn a_card_that_is_gone_is_passed_over() {
        let without_two = |card: CardId| card.number() != 2;
        let pile = Pile::of(&cards(&[2, 1, 2, 3, 2]), false, 0);
        assert_eq!(pile.left(without_two), 2);
        assert_eq!(dealt(pile.clone(), without_two), [1, 3]);
        assert_eq!(dealt(pile, all), [2, 1, 2, 3, 2], "it came back");
    }

    #[test]
    fn chosen_cards_join_a_pile_that_collects() {
        let mut pile = Pile::collecting(0);
        pile.expect(1);
        pile.arrived(1, Some(CardId(1)), 0);
        pile.add(&cards(&[7, 8]), true, 50);
        assert_eq!((pile.left(all), pile.until()), (3, 50 + LIFE));
        pile.expect(2);
        pile.arrived(2, Some(CardId(2)), 50);
        assert_eq!(pile.next(all), next(1), "as it was copied");
        pile.deal(CardId(1), all, 50);
        let plain = Next::Card {
            card: CardId(7),
            is_plain: true,
        };
        assert_eq!(pile.next(all), plain);
        assert_eq!(dealt(pile, all), [7, 8, 2]);
    }

    #[test]
    fn a_daemon_that_starts_again_goes_on() {
        let folder = tempfile::tempdir().unwrap();
        let places = Places::new(folder.path().join("data"), Some(folder.path().into()));
        assert_eq!(Pile::read(&places, 0), None);
        let mut pile = Pile::collecting(100);
        pile.expect(1);
        pile.arrived(1, Some(CardId(5)), 100);
        // Its copy ends with the daemon.
        pile.expect(2);
        Pile::write(Some(&pile), &places);
        let read = Pile::read(&places, 399).unwrap();
        assert!(read.collects());
        assert_eq!(dealt(read, all), [5]);
        assert_eq!(Pile::read(&places, 400), None, "its time has passed");
        fs::write(places.pile().unwrap(), "odd").unwrap();
        assert_eq!(Pile::read(&places, 0), None);
        for _ in 0..2 {
            Pile::write(None, &places);
            assert!(!places.pile().unwrap().exists());
        }
    }
}
