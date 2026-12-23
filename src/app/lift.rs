//! Several cards at once. They are lifted in the order that the user chooses, and
//! go together after that: joined in one copy, or one by one from a pile.

use super::deck::Detail;
use super::{App, How, Message, Notice, Tone, errands};
use crate::engine::control::Request;
use crate::engine::{Card, CardId, Face};
use crate::i18n::{t, t_with};
use crate::wording;
use iced::Task;
use serde::{Deserialize, Serialize};

/// What stands between two texts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Joint {
    #[default]
    Line,
    Space,
    Comma,
    Tab,
    /// They are not joined: each one is pasted alone.
    OneByOne,
}

impl Joint {
    const ALL: [Self; 5] = [
        Self::Line,
        Self::Space,
        Self::Comma,
        Self::Tab,
        Self::OneByOne,
    ];

    fn next(self) -> Self {
        let place = Self::ALL.iter().position(|joint| *joint == self);
        Self::ALL[place.map_or(0, |place| (place + 1) % Self::ALL.len())]
    }

    fn words(self) -> &'static str {
        match self {
            Self::Line => "lift_lines",
            Self::Space => "lift_spaces",
            Self::Comma => "lift_commas",
            Self::Tab => "lift_tabs",
            Self::OneByOne => "lift_one_by_one",
        }
    }

    pub fn join(self, texts: &[String]) -> String {
        let between = match self {
            Self::Line | Self::OneByOne => "\n",
            Self::Space => " ",
            Self::Comma => ", ",
            Self::Tab => "\t",
        };
        let mut all = String::new();
        for (place, text) in texts.iter().enumerate() {
            if place > 0 {
                // A line that was copied with its end would leave an empty one.
                let end = all.strip_suffix('\n').unwrap_or(&all);
                let end = end.strip_suffix('\r').unwrap_or(end).len();
                all.truncate(end);
                all.push_str(between);
            }
            all.push_str(text);
        }
        all
    }
}

/// What the lifted cards become when they are taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Together {
    Texts,
    Files {
        files: usize,
        /// They are not there any more, and are left out.
        lost: usize,
    },
    /// A picture cannot be joined, nor a text with files.
    Pile,
}

impl App {
    /// The lifted cards, in the order of the user.
    pub fn lifted(&self) -> &[CardId] {
        &self.lifted
    }

    /// The place of a card among them, from 1.
    pub(super) fn place_in_lift(&self, card: CardId) -> Option<usize> {
        let place = self.lifted.iter().position(|lifted| *lifted == card);
        place.map(|place| place + 1)
    }

    /// What a key does something to: the lifted cards, or the raised one.
    pub(super) fn targets(&self) -> Vec<CardId> {
        if self.lifted.is_empty() {
            self.raised_card().map(|card| card.id).into_iter().collect()
        } else {
            self.lifted.clone()
        }
    }

    /// The same for a sign of the raised card, which can be beside the lifted ones.
    pub(super) fn targets_of_raised(&self) -> Vec<CardId> {
        match self.raised_card() {
            Some(card) if !self.lifted.contains(&card.id) => vec![card.id],
            _ => self.targets(),
        }
    }

    pub(super) fn cards_of<'a>(&'a self, ids: &'a [CardId]) -> impl Iterator<Item = &'a Card> {
        ids.iter().filter_map(|id| self.deck.get(*id))
    }

    /// Lifts the raised card, or puts it back.
    pub(super) fn lift_raised(&mut self) -> Task<Message> {
        let Some(card) = self.raised_card().map(|card| card.id) else {
            return Task::none();
        };
        self.has_moved = true;
        if self.lifted.contains(&card) {
            self.lifted.retain(|lifted| *lifted != card);
        } else {
            self.lifted.push(card);
        }
        // How many of its files are gone can be unknown yet.
        self.read_details()
    }

    /// Lifts the raised card and the next one. Going back the same way puts them
    /// back, as a selection does.
    pub(super) fn lift_by(&mut self, steps: i32) -> Task<Message> {
        let Some(from) = self.raised_card().map(|card| card.id) else {
            return self.step_by(steps);
        };
        let step = self.step_by(steps);
        let to = self.raised_card().map_or(from, |card| card.id);
        if let [.., before, last] = self.lifted[..]
            && last == from
            && before == to
        {
            self.lifted.pop();
            return step;
        }
        for card in [from, to] {
            if !self.lifted.contains(&card) {
                self.lifted.push(card);
            }
        }
        Task::batch([step, self.read_details()])
    }

    fn together(&self) -> Together {
        let faces = || self.cards_of(&self.lifted).map(|card| &card.face);
        let is_text = |face: &Face| {
            matches!(
                face,
                Face::Text { .. } | Face::Link { .. } | Face::Colour { .. }
            )
        };
        if faces().all(is_text) {
            return Together::Texts;
        }
        if !faces().all(|face| matches!(face, Face::Files { .. })) {
            return Together::Pile;
        }
        let files = faces().map(|face| match face {
            Face::Files { count, .. } => *count,
            _ => 0,
        });
        let lost = self
            .lifted
            .iter()
            .map(|card| match self.deck.detail(*card) {
                Some(Detail::Files { lost, .. }) => *lost,
                _ => 0,
            });
        Together::Files {
            files: files.sum(),
            lost: lost.sum(),
        }
    }

    /// Enter: one copy of all of them, or a pile.
    pub(super) fn take_lifted(&mut self, how: How) -> Task<Message> {
        if let [card] = self.lifted[..] {
            return self.take_card(card, how);
        }
        self.pastes = how.paste && self.can_paste;
        let is_pile = match self.together() {
            Together::Texts => self.prefs.joint == Joint::OneByOne,
            Together::Files { .. } => false,
            Together::Pile => true,
        };
        if is_pile {
            return self.ask_or_wait(Request::Pile(self.lifted.clone()));
        }
        let first = self.lifted.first().and_then(|card| self.deck.get(*card));
        self.joined = first.map(|card| card.face.clone());
        let places = self.places.as_ref();
        places.map_or(Task::none(), |places| {
            errands::join(places, self.lifted.clone(), self.prefs.joint)
        })
    }

    /// The joined cards make a new one, which goes on the clipboard.
    pub(super) fn take_joined(&mut self, joined: Result<Request, String>) -> Task<Message> {
        // Something else was done since.
        if self.joined.is_none() {
            return Task::none();
        }
        match joined {
            Ok(request) => self.ask_or_wait(request),
            Err(reason) => {
                self.joined = None;
                self.say(Tone::Error, reason);
                Task::none()
            }
        }
    }

    /// Ctrl+J, and the button that says it.
    pub(super) fn change_joint(&mut self) {
        if self.lifted.len() > 1 && self.together() == Together::Texts {
            self.prefs.joint = self.prefs.joint.next();
            self.save(|prefs, new| prefs.joint = new.joint);
        }
    }

    /// What Enter does with the lifted cards.
    pub(super) fn lift_line(&self) -> Option<Notice> {
        let count = self.lifted.len().to_string();
        let count = [("count", count.as_str())];
        let mut action = None;
        let words = match self.lifted.len() {
            0 => return None,
            1 => t("lift_first").to_string(),
            _ => match self.together() {
                Together::Texts => {
                    action = Some(("lift_joint", Message::ChangeJoint));
                    t_with(self.prefs.joint.words(), &count)
                }
                Together::Pile => t_with("lift_pile", &count),
                Together::Files { files, lost } => {
                    let words = t_with("lift_files", &[("count", &(files - lost).to_string())]);
                    match lost {
                        0 => words,
                        lost => format!("{words}, {}", wording::cards("lift_lost", lost)),
                    }
                }
            },
        };
        Some(Notice {
            words,
            tone: Tone::Quiet,
            action,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_are_joined_without_the_end_of_their_line() {
        let texts = ["un\n", "deux\r\n", "trois ", "quatre\n"].map(str::to_string);
        for (joint, expected) in [
            (Joint::Line, "un\ndeux\ntrois \nquatre\n"),
            (Joint::Space, "un deux trois  quatre\n"),
            (Joint::Comma, "un, deux, trois , quatre\n"),
            (Joint::Tab, "un\tdeux\ttrois \tquatre\n"),
        ] {
            assert_eq!(joint.join(&texts), expected);
        }
        // An empty line that was copied stays.
        let two = ["a\n\n", "b"].map(str::to_string);
        assert_eq!(Joint::Line.join(&two), "a\n\nb");
        assert_eq!(Joint::Comma.join(&two[..1]), "a\n\n");
    }

    #[test]
    fn every_joint_has_its_turn() {
        let mut joint = Joint::default();
        for expected in Joint::ALL {
            assert_eq!(joint, expected);
            joint = joint.next();
        }
        assert_eq!(joint, Joint::default());
    }
}
