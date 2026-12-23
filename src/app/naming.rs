//! F2: a name for the raised card. What is typed goes there, in the place of the
//! search.

use super::{App, Message};
use crate::engine::CardId;
use crate::engine::card::LONGEST_NAME;
use crate::engine::control::Request;
use iced::Task;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Naming {
    card: CardId,
    /// What the card is called now.
    was: String,
    pub typed: String,
}

impl App {
    pub(super) fn start_naming(&mut self) {
        let Some(card) = self.raised_card() else {
            return;
        };
        let was = card.name.clone().unwrap_or_default();
        self.naming = Some(Naming {
            card: card.id,
            typed: was.clone(),
            was,
        });
    }

    pub(super) fn write_name(&mut self, change: impl FnOnce(&str) -> String) {
        if let Some(naming) = &mut self.naming {
            let typed = change(&naming.typed);
            naming.typed = typed.chars().take(LONGEST_NAME).collect();
        }
    }

    /// Gives the card what was typed. Nothing typed takes its name away.
    pub(super) fn keep_name(&mut self) -> Task<Message> {
        let Some(naming) = self.naming.take() else {
            return Task::none();
        };
        if naming.typed.trim() == naming.was {
            return Task::none();
        }
        self.ask(Request::Name(naming.card, naming.typed))
    }
}
