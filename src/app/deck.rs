//! The cards that the hand holds, the search among them, and the raised one. The
//! pinned cards come first, in the order that the user gave them.

use crate::engine::search::{Index, Query};
use crate::engine::{Card, CardId, Face};
use iced::Size;
use iced::widget::image::Handle;
use std::collections::HashMap;

/// What a card shows beyond the list of the cards, read a little later.
#[derive(Debug, Clone)]
pub enum Detail {
    Picture(Option<Small>),
    Files {
        /// Of the first files.
        names: Vec<String>,
        /// How many of the files are not there any more.
        lost: usize,
    },
}

/// The small picture of a card.
#[derive(Debug, Clone)]
pub struct Small {
    pub picture: Handle,
    pub size: Size,
}

/// How many cards on each side of the raised one have their pictures ready, and
/// how many keep them. The widest screens show about fifteen cards.
pub const READY: usize = 16;
const KEPT: usize = 48;

/// What the search looks in.
#[derive(Debug, Default)]
enum Texts {
    /// Nothing is filtered before they are there.
    #[default]
    Coming,
    Here(Index),
    Unread,
}

#[derive(Debug, Default)]
pub struct Deck {
    cards: Vec<Card>,
    texts: Texts,
    /// What was typed, and what it means.
    typed: String,
    query: Query,
    /// The cards that the search finds, by their place in `cards`.
    found: Vec<usize>,
    /// Of the texts whose start does not show what was searched for.
    extracts: HashMap<CardId, String>,
    /// The raised card, by its place in `found`.
    chosen: usize,
    details: HashMap<CardId, Option<Detail>>,
}

impl Deck {
    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }

    /// Whether the search finds it or not.
    pub fn get(&self, id: CardId) -> Option<&Card> {
        self.cards.iter().find(|card| card.id == id)
    }

    pub fn has(&self, id: CardId) -> bool {
        self.cards.iter().any(|card| card.id == id)
    }

    /// The cards that are not pinned, the last copied first.
    pub fn loose_cards(&self) -> impl Iterator<Item = &Card> {
        self.cards.iter().filter(|card| !card.pinned)
    }

    /// The pinned cards that were copied or taken since that time.
    pub fn pins_since(&self, since: i64) -> impl Iterator<Item = &Card> {
        let pins = self.cards.iter().filter(|card| card.pinned);
        pins.filter(move |card| card.copied_at >= since)
    }

    /// The pinned card that stands this many places from another one, whether the
    /// search finds it or not.
    pub fn pin_beside(&self, id: CardId, steps: i32) -> Option<CardId> {
        let place = self.cards.iter().position(|card| card.id == id)?;
        let other = self.cards.get(place.checked_add_signed(steps as isize)?)?;
        (self.cards[place].pinned && other.pinned).then_some(other.id)
    }

    /// Whether something was typed that nobody has looked for yet: the raised
    /// card is not the one that was searched for.
    pub fn is_waiting(&self) -> bool {
        !self.query.words().is_empty() && matches!(self.texts, Texts::Coming)
    }

    pub fn cannot_search(&self) -> bool {
        !self.query.words().is_empty() && matches!(self.texts, Texts::Unread)
    }

    /// Whether the search did not look at the end of a long text.
    pub fn has_unread_ends(&self) -> bool {
        matches!(&self.texts, Texts::Here(index) if index.has_unread_ends())
    }

    pub fn holds_files(&self, id: CardId) -> bool {
        let is_it = |card: &Card| card.id == id && matches!(card.face, Face::Files { .. });
        self.cards.iter().any(is_it)
    }

    /// What was typed.
    pub fn typed(&self) -> &str {
        &self.typed
    }

    pub fn query(&self) -> &Query {
        &self.query
    }

    pub fn extract(&self, id: CardId) -> Option<&str> {
        self.extracts.get(&id).map(String::as_str)
    }

    /// What is known of a card and has a word that `shown` has not: the reason
    /// why the search finds it.
    pub fn hidden_reason<'a>(
        &self,
        id: CardId,
        shown: impl Iterator<Item = &'a str>,
    ) -> Option<&str> {
        let Texts::Here(index) = &self.texts else {
            return None;
        };
        let missing = self.query.missing_in(shown)?;
        index.line_with(id, missing)
    }

    pub fn chosen(&self) -> usize {
        self.chosen
    }

    /// The cards that the search finds.
    pub fn found(&self) -> impl ExactSizeIterator<Item = &Card> + DoubleEndedIterator {
        self.found.iter().map(|place| &self.cards[*place])
    }

    /// How many of the cards that the search finds are pinned: the first ones.
    pub fn pins(&self) -> usize {
        self.found().take_while(|card| card.pinned).count()
    }

    /// The card that rises first: the one whose name was typed, or the last copy,
    /// or the pinned card beside it.
    fn first(&self) -> usize {
        let is_named = |card: &Card| {
            let name = card.name.as_deref();
            name.is_some_and(|name| self.query.is_in_name(name))
        };
        let named = self.found().position(is_named);
        named.unwrap_or_else(|| self.pins().min(self.found.len().saturating_sub(1)))
    }

    pub fn chosen_card(&self) -> Option<&Card> {
        self.card(self.chosen)
    }

    pub fn card(&self, place: usize) -> Option<&Card> {
        self.found.get(place).map(|place| &self.cards[*place])
    }

    pub fn detail(&self, id: CardId) -> Option<&Detail> {
        self.details.get(&id)?.as_ref()
    }

    /// Takes the cards as they are now. The raised card stays raised, or the one
    /// that takes its place when it is gone.
    pub fn replace(&mut self, mut cards: Vec<Card>) {
        // The others stay as they come, the last copied first.
        cards.sort_by_key(|card| (!card.pinned, if card.pinned { card.place } else { 0 }));
        let raised = self.chosen_card().map(|card| card.id);
        self.details
            .retain(|id, _| cards.iter().any(|card| card.id == *id));
        self.cards = cards;
        self.filter();
        if raised.is_none() {
            self.chosen = self.first();
        }
        self.raise(raised);
    }

    pub fn set_index(&mut self, index: Index) {
        let raised = self.chosen_card().map(|card| card.id);
        let waited = self.is_waiting();
        self.texts = Texts::Here(index);
        self.filter();
        if waited {
            self.chosen = self.first();
        } else {
            self.raise(raised);
        }
    }

    /// The texts could not be read. A search finds nothing from now on, or Enter
    /// would take a card that nobody asked for.
    pub fn give_up_search(&mut self) {
        if !matches!(self.texts, Texts::Here(_)) {
            self.texts = Texts::Unread;
            self.filter();
        }
    }

    /// Searches. The last copied card that is found rises; without a search, the
    /// raised one stays, so that its neighbours in time come around it.
    pub fn search(&mut self, typed: String) {
        let raised = self.chosen_card().map(|card| card.id);
        self.query = Query::read(&typed);
        self.typed = typed;
        self.filter();
        if self.typed.is_empty() {
            self.raise(raised);
        } else {
            self.chosen = self.first();
        }
    }

    fn filter(&mut self) {
        let has_words = !self.query.words().is_empty();
        let is_found = |card: &Card| {
            self.query.keeps(card)
                && match &self.texts {
                    Texts::Coming => true,
                    Texts::Here(index) => index.has(card.id, &self.query),
                    Texts::Unread => !has_words,
                }
        };
        let cards = self.cards.iter().enumerate();
        self.found = cards
            .filter(|(_, card)| is_found(card))
            .map(|(place, _)| place)
            .collect();
        self.extracts.clear();
        if let (Texts::Here(index), true) = (&self.texts, has_words) {
            let found = self.found.iter().map(|place| &self.cards[*place]);
            let texts = found.filter(|card| matches!(card.face, Face::Text { .. }));
            self.extracts = texts
                .filter_map(|card| Some((card.id, index.extract(card.id, &self.query)?)))
                .collect();
        }
        self.chosen = self.chosen.min(self.found.len().saturating_sub(1));
    }

    fn raise(&mut self, id: Option<CardId>) {
        let place = self
            .found
            .iter()
            .position(|place| Some(self.cards[*place].id) == id);
        if let Some(place) = place {
            self.chosen = place;
        }
    }

    /// `false` when it is not among the cards.
    pub fn raise_card(&mut self, id: CardId) -> bool {
        self.raise(Some(id));
        self.chosen_card().is_some_and(|card| card.id == id)
    }

    pub fn choose(&mut self, place: usize) {
        self.chosen = place.min(self.found.len().saturating_sub(1));
    }

    /// The cards whose details have to be read now, `others` among them wherever
    /// they are. They count as asked for.
    pub fn wanted(&mut self, others: &[CardId]) -> Vec<CardId> {
        let around = |reach: usize| {
            let first = self.chosen.saturating_sub(reach);
            let last = (self.chosen + reach + 1).min(self.found.len());
            self.found[first..last]
                .iter()
                .map(|place| &self.cards[*place])
        };
        let others = || others.iter().filter_map(|id| self.get(*id));
        let kept = around(KEPT).chain(others());
        let kept: Vec<CardId> = kept.map(|card| card.id).collect();
        let near = around(READY).map(|card| card.id).collect::<Vec<_>>();
        let far = others().filter(|card| !near.contains(&card.id));
        let wanted: Vec<CardId> = around(READY)
            .chain(far)
            .filter(|card| matches!(card.face, Face::Picture { .. } | Face::Files { .. }))
            .map(|card| card.id)
            .filter(|id| !self.details.contains_key(id))
            .collect();
        self.details.retain(|id, _| kept.contains(id));
        self.details.extend(wanted.iter().map(|id| (*id, None)));
        wanted
    }

    /// Details that were read before the cards are known here.
    pub fn set_early(&mut self, details: Vec<(CardId, Detail)>) {
        let details = details.into_iter();
        self.details
            .extend(details.map(|(id, detail)| (id, Some(detail))));
    }

    pub fn set_details(&mut self, details: Vec<(CardId, Detail)>) {
        for (id, detail) in details {
            // Not one that went out of reach since.
            if let Some(place) = self.details.get_mut(&id) {
                *place = Some(detail);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::demo;

    fn deck(texts: &[&str]) -> Deck {
        let mut deck = Deck::default();
        let cards = texts.iter().enumerate();
        deck.replace(cards.map(|(n, text)| demo::text(n as i64, text)).collect());
        deck.set_index(demo::index(texts));
        deck
    }

    fn first_of(deck: &Deck) -> CardId {
        deck.card(0).unwrap().id
    }

    fn raised(deck: &Deck) -> i64 {
        deck.chosen_card().unwrap().id.number()
    }

    #[test]
    fn a_search_raises_the_last_copy_and_its_end_keeps_the_card() {
        let mut deck = deck(&["one", "two", "three", "two again", "four"]);
        deck.choose(4);
        deck.search("two".into());
        assert_eq!(deck.found().len(), 2);
        assert_eq!(raised(&deck), 1);
        deck.choose(1);
        assert_eq!(raised(&deck), 3);

        deck.search(String::new());
        assert_eq!(deck.found().len(), 5);
        assert_eq!(raised(&deck), 3, "its neighbours in time are around it");

        deck.search("nothing like it".into());
        assert!(deck.chosen_card().is_none());
        deck.search(String::new());
        assert_eq!(deck.found().len(), 5);
    }

    #[test]
    fn the_pinned_cards_come_first_in_their_own_order() {
        let mut deck = Deck::default();
        let card = |number, place| Card {
            pinned: place > 0,
            place,
            ..demo::text(number, "text")
        };
        deck.replace(vec![card(1, 0), card(2, 30), card(3, 0), card(4, 20)]);
        let order = |deck: &Deck| {
            deck.found()
                .map(|card| card.id.number())
                .collect::<Vec<_>>()
        };
        assert_eq!(order(&deck), [4, 2, 1, 3]);
        assert_eq!(
            (deck.pins(), raised(&deck)),
            (2, 1),
            "it opens on the last copy"
        );
        deck.search("/pinned".into());
        assert_eq!((order(&deck), raised(&deck)), (vec![4, 2], 2));
        // Only pinned cards are left.
        deck.search(String::new());
        deck.replace(vec![card(2, 30), card(4, 20)]);
        assert_eq!(raised(&deck), 2);
    }

    #[test]
    fn a_card_whose_name_was_typed_rises_before_the_last_copy() {
        let mut deck = deck(&["invoice of today", "plain", "a template"]);
        let mut cards: Vec<Card> = deck.found().cloned().collect();
        cards[2].name = Some("Invoice, model".into());
        cards[2].pinned = true;
        let mut index = demo::index(&["invoice of today", "plain"]);
        let words = crate::engine::search::Words {
            name: "Invoice, model",
            ..Default::default()
        };
        index.add(cards[2].id, &words);
        deck.replace(cards);
        deck.set_index(index);
        deck.search("invoice".into());
        assert_eq!((deck.found().len(), raised(&deck)), (2, 2));
        deck.search("today".into());
        assert_eq!(raised(&deck), 0);
    }

    #[test]
    fn the_raised_card_survives_a_new_copy_and_gives_its_place() {
        let mut deck = deck(&["one", "two", "three"]);
        deck.choose(1);
        let mut cards: Vec<Card> = deck.found().cloned().collect();
        cards.insert(0, demo::text(9, "new"));
        deck.replace(cards.clone());
        assert_eq!((deck.chosen(), raised(&deck)), (2, 1));

        cards.remove(2);
        deck.replace(cards.clone());
        assert_eq!(raised(&deck), 2, "the next one takes its place");
        cards.truncate(1);
        deck.replace(cards);
        assert_eq!(raised(&deck), 9);
    }

    #[test]
    fn nothing_disappears_before_the_texts_are_read() {
        let mut deck = Deck::default();
        deck.replace(vec![demo::text(0, "one"), demo::text(1, "two")]);
        deck.search("two".into());
        assert_eq!(deck.found().len(), 2);
        assert!(
            deck.is_waiting(),
            "the raised card is not the one searched for"
        );
        deck.choose(0);
        deck.set_index(demo::index(&["one", "two"]));
        assert!(!deck.is_waiting());
        assert_eq!(raised(&deck), 1);

        let mut deck = Deck::default();
        deck.replace(vec![demo::text(0, "one")]);
        deck.search("two".into());
        deck.give_up_search();
        assert!(!deck.is_waiting() && deck.chosen_card().is_none());
        deck.search(String::new());
        assert_eq!(raised(&deck), 0);
    }

    #[test]
    fn pictures_are_asked_for_once_and_only_near_the_raised_card() {
        let mut deck = Deck::default();
        deck.replace((0..200).map(|id| demo::picture(id, None)).collect());
        assert_eq!(deck.wanted(&[]).len(), READY + 1);
        assert!(deck.wanted(&[]).is_empty(), "asked for already");
        let far = deck.card(199).unwrap().id;
        assert_eq!(deck.wanted(&[first_of(&deck), far]), [far]);
        assert!(deck.wanted(&[far]).is_empty());
        let first = deck.card(0).unwrap().id;
        deck.set_details(vec![(first, Detail::Picture(None))]);
        assert!(deck.detail(first).is_some());

        deck.choose(150);
        assert_eq!(deck.wanted(&[]).len(), 2 * READY + 1);
        assert!(deck.detail(first).is_none(), "out of reach, forgotten");
        deck.set_details(vec![(first, Detail::Picture(None))]);
        assert!(deck.detail(first).is_none(), "too late");
    }
}
