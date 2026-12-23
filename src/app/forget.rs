//! The line that erases the last minutes. It stands in the place of the search,
//! and the cards that would go stand out until the user answers.

use super::{App, Message, Notice, Page, Tone, errands};
use crate::engine::control::{Emptied, Forgot};
use crate::engine::{Card, history};
use crate::i18n::t;
use crate::wording;
use iced::Task;

/// What can be erased.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Span {
    Minutes(i64),
    /// But the pinned cards.
    Everything,
}

pub const SPANS: [Span; 4] = [
    Span::Minutes(5),
    Span::Minutes(15),
    Span::Minutes(60),
    Span::Everything,
];

/// An answer of the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Span(Span),
    /// Whether the pinned cards of that time go too.
    Pins(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Forgetting {
    span: Span,
    /// In seconds since 1970. It does not move while the user thinks, so what goes
    /// is what was shown, and what came since.
    since: Option<i64>,
    /// The question about the pinned cards, once it is asked, with the present
    /// answer.
    takes_pins: Option<bool>,
}

impl Forgetting {
    fn of(span: Span) -> Self {
        Self {
            span,
            since: match span {
                Span::Minutes(minutes) => Some(history::now() - minutes * 60),
                Span::Everything => None,
            },
            takes_pins: None,
        }
    }

    /// The answers that can be given now, and the one that holds.
    pub fn answers(&self) -> (Vec<Answer>, Answer) {
        match self.takes_pins {
            Some(takes) => {
                let answers = [false, true].map(Answer::Pins);
                (answers.into(), Answer::Pins(takes))
            }
            None => (SPANS.map(Answer::Span).into(), Answer::Span(self.span)),
        }
    }

    /// The words before the answers.
    pub fn lead(&self) -> &'static str {
        if self.takes_pins.is_some() {
            "forget_lead_pins"
        } else {
            "forget_lead"
        }
    }

    pub fn takes(&self, card: &Card) -> bool {
        let is_recent = self.since.is_none_or(|since| card.copied_at >= since);
        is_recent && (!card.pinned || (self.since.is_some() && self.takes_pins == Some(true)))
    }
}

impl App {
    /// Ctrl+H opens the line, and closes it.
    pub(super) fn toggle_forgetting(&mut self) -> Task<Message> {
        if self.forgetting.take().is_some() || self.shows_steps() {
            return Task::none();
        }
        if self.page.open {
            self.page = Page::default();
        }
        self.lower();
        let search = self.search(String::new());
        self.forgetting = Some(Forgetting::of(SPANS[0]));
        // The last copies, which go first.
        Task::batch([search, self.go_to(self.deck.pins())])
    }

    pub(super) fn answer_forgetting(&mut self, answer: Answer) {
        match (&mut self.forgetting, answer) {
            (Some(forgetting), Answer::Span(span)) => *forgetting = Forgetting::of(span),
            (Some(forgetting), Answer::Pins(takes)) => forgetting.takes_pins = Some(takes),
            (None, _) => {}
        }
    }

    /// Left and Right.
    pub(super) fn step_forgetting(&mut self, steps: i32) {
        let Some(forgetting) = &self.forgetting else {
            return;
        };
        let (answers, holds) = forgetting.answers();
        let place = answers.iter().position(|answer| *answer == holds);
        let place = place
            .unwrap_or(0)
            .saturating_add_signed(steps.signum() as isize);
        self.answer_forgetting(answers[place.min(answers.len() - 1)]);
    }

    /// The pinned cards of that time.
    fn pins_at_stake(&self, forgetting: &Forgetting) -> usize {
        let since = forgetting.since;
        since.map_or(0, |since| self.deck.pins_since(since).count())
    }

    fn cards_at_stake(&self, forgetting: &Forgetting) -> usize {
        self.deck
            .found()
            .filter(|card| forgetting.takes(card))
            .count()
    }

    /// Something that goes and has no card to show: one that was deleted a moment
    /// ago, or a copy that was not kept.
    fn has_more_at_stake(&self, forgetting: &Forgetting) -> bool {
        let Some(status) = self.status() else {
            return false;
        };
        let is_recent = |at: i64| forgetting.since.is_none_or(|since| at >= since);
        let last = status.last.as_ref().is_some_and(|last| is_recent(last.at));
        status.deleted.is_some() || (last && status.last_refused().is_some())
    }

    fn erases_something(&self, forgetting: &Forgetting) -> bool {
        self.cards_at_stake(forgetting) > 0 || self.has_more_at_stake(forgetting)
    }

    /// Enter, and the button that says it.
    pub(super) fn forget(&mut self) -> Task<Message> {
        let Some(forgetting) = self.forgetting else {
            return Task::none();
        };
        let pins = self.pins_at_stake(&forgetting);
        if pins > 0 && forgetting.takes_pins.is_none() {
            self.answer_forgetting(Answer::Pins(false));
            // The pinned cards fan out to be seen.
            let since = forgetting.since.unwrap_or_default();
            let goes = |card: &Card| card.pinned && card.copied_at >= since;
            let place = self.deck.found().rposition(goes);
            return place.map_or(Task::none(), |place| self.go_to(place));
        }
        if !self.erases_something(&forgetting) {
            if forgetting.takes_pins.is_some() {
                // The answer: keep them. Nothing else is of that time.
                self.forgetting = None;
                self.say(Tone::Quiet, t("forget_kept_all").to_string());
            }
            return Task::none();
        }
        self.forgetting = None;
        self.working = Some("working_forget");
        let with_pins = forgetting.takes_pins == Some(true);
        let places = self.places.as_ref();
        places.map_or(Task::none(), |places| {
            errands::forget(places, forgetting.since, with_pins)
        })
    }

    pub(super) fn forgot(&mut self, done: Result<Forgot, String>) -> Task<Message> {
        match done {
            // It can still be pasted.
            Ok(forgot) if forgot.clipboard == Emptied::StillThere => {
                self.say(Tone::Warning, wording::forgot(&forgot));
            }
            Ok(forgot) => self.say(Tone::Quiet, wording::forgot(&forgot)),
            Err(reason) => self.say(Tone::Error, reason),
        }
        self.has_moved = false;
        self.has_worked()
    }

    /// What the line on the right says meanwhile.
    pub(super) fn forgetting_line(&self, forgetting: &Forgetting) -> Notice {
        let count = self.cards_at_stake(forgetting);
        let pins = self.pins_at_stake(forgetting);
        let warn = |words: String, action| Notice {
            words,
            tone: Tone::Warning,
            actions: Vec::from_iter(action),
        };
        if let Some(takes_pins) = forgetting.takes_pins {
            // What Enter does with the present answer.
            let kept = || wording::cards("forget_pins_kept", pins);
            let words = match (takes_pins, count) {
                (true, count) if count == pins => wording::cards("forget_pins", pins),
                (true, count) => {
                    let all = wording::cards("forget_some", count);
                    format!("{all}, {}", wording::cards("forget_pins_among", pins))
                }
                (false, 1..) => format!("{}, {}", wording::cards("forget_some", count), kept()),
                (false, 0) if self.has_more_at_stake(forgetting) => t("forget_no_card").to_string(),
                (false, 0) => {
                    return Notice {
                        words: format!("{}, {}", kept(), t("forget_nothing_else")),
                        tone: Tone::Quiet,
                        actions: vec![("forget_close", Message::Forget)],
                    };
                }
            };
            return warn(words, Some(("forget_enter", Message::Forget)));
        }
        if count > 0 {
            let words = wording::cards("forget_cards", count);
            return warn(words, Some(("forget_enter", Message::Forget)));
        }
        if pins > 0 {
            let words = t("forget_only_pins").to_string();
            return warn(words, Some(("forget_enter", Message::Forget)));
        }
        if self.has_more_at_stake(forgetting) {
            let words = t("forget_no_card").to_string();
            return warn(words, Some(("forget_enter", Message::Forget)));
        }
        Notice {
            words: t("forget_nothing").to_string(),
            tone: Tone::Quiet,
            actions: Vec::new(),
        }
    }
}
