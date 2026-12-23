//! What other programs do with a card: read the text of a picture, draw on it, send
//! it to another device, show its files.

use super::{App, Message, Notice, Tone, errands, name_of};
use crate::desktop::hand_over::Gift;
use crate::engine::control::Request;
use crate::engine::{Card, CardId, Face};
use crate::i18n::{t, t_with};
use iced::Task;
use iced::time::Instant;

/// Something that needs another program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Errand {
    Annotate,
    Send,
    Show,
}

/// The button that copies the command of a package.
pub fn copy_command(command: String) -> (&'static str, Message) {
    ("copy_command", Message::Copy(command))
}

impl App {
    /// Reads the text of the raised picture, and makes a card of it.
    pub(super) fn read_text(&mut self) -> Task<Message> {
        if self.reading_text.is_some() {
            return Task::none();
        }
        let Some(card) = self.raised_card() else {
            return Task::none();
        };
        if !matches!(card.face, Face::Picture { .. }) {
            return self.refuse_errand(t("read_only_pictures").to_string());
        }
        let card = card.id;
        let Some(tesseract) = self.tools.tesseract.clone() else {
            self.tell_how_to_install(errands::how_to_install_a_reader());
            return Task::none();
        };
        let Some(places) = &self.places else {
            return Task::none();
        };
        let leash = errands::Leash::default();
        self.reading_text = Some(leash.clone());
        errands::read_text(places, card, tesseract, leash)
    }

    pub(super) fn tell_how_to_install(&mut self, command: Option<String>) {
        let words = match &command {
            Some(command) => t_with("read_install", &[("command", command)]),
            None => t("read_install_yourself").to_string(),
        };
        self.notice = Some(Notice {
            words,
            tone: Tone::Warning,
            actions: Vec::from_iter(command.map(copy_command)),
        });
    }

    /// The text of the picture, or what says why there is none. `None`
    /// when nobody wants it any more.
    pub(super) fn has_read(&mut self, text: Option<Result<String, Notice>>) -> Task<Message> {
        let Some(text) = text.filter(|_| self.reading_text.take().is_some()) else {
            return Task::none();
        };
        match text {
            Ok(text) => self.ask_or_wait(Request::Make(text)),
            Err(notice) => {
                self.notice = Some(notice);
                Task::none()
            }
        }
    }

    /// `false` when nothing is being read.
    pub(super) fn stop_reading(&mut self) -> bool {
        let leash = self.reading_text.take();
        leash.inspect(errands::Leash::stop).is_some()
    }

    pub fn is_reading_text(&self) -> bool {
        self.reading_text.is_some()
    }

    /// The hand reads the card, then leaves it to the other program.
    pub(super) fn run_errand(&mut self, errand: Errand) -> Task<Message> {
        let (program, is_there) = match errand {
            Errand::Annotate => ("Photogenic", self.tools.photogenic.is_some()),
            Errand::Send => ("Tetrapod", self.tools.tetrapod.is_some()),
            Errand::Show => ("", self.tools.has_file_manager),
        };
        // A picture is drawn on alone. The rest goes for all the lifted cards.
        let targets = match errand {
            Errand::Annotate => self.raised_card().map(|card| card.id).into_iter().collect(),
            Errand::Send | Errand::Show => self.targets(),
        };
        // The first one is still being prepared: a second would send it all twice.
        if targets.is_empty() || self.preparing.is_some() {
            return Task::none();
        }
        let is = |test: fn(&Face) -> bool| self.cards_of(&targets).all(|card| test(&card.face));
        let refusal = match errand {
            Errand::Annotate if !is(|face| matches!(face, Face::Picture { .. })) => {
                Some(t("annotate_only_pictures").to_string())
            }
            Errand::Show if !is(|face| matches!(face, Face::Files { .. })) => {
                Some(t("show_only_files").to_string())
            }
            Errand::Show if !is_there => Some(t("show_nobody").to_string()),
            _ if !is_there => Some(t_with("program_missing", &[("program", program)])),
            _ => None,
        };
        if let Some(words) = refusal {
            return self.refuse_errand(words);
        }
        let cards: Vec<(CardId, String)> = self
            .cards_of(&targets)
            .map(|card: &Card| (card.id, name_of(card)))
            .collect();
        self.preparing = Some(Instant::now());
        let (places, tools) = (self.places.as_ref(), self.tools.clone());
        places.map_or(Task::none(), |places| {
            errands::prepare(places, errand, cards, tools)
        })
    }

    fn refuse_errand(&mut self, words: String) -> Task<Message> {
        self.say(Tone::Warning, words);
        Task::none()
    }

    /// The other program starts once the hand is gone.
    pub(super) fn hand_over(&mut self, gift: Result<Gift, String>) -> Task<Message> {
        self.preparing = None;
        match gift {
            Ok(gift) => {
                self.ending().gift = Some(gift);
                self.leave()
            }
            Err(reason) => self.refuse_errand(reason),
        }
    }

    /// The line while a picture is read.
    pub(super) fn reading_line(&self) -> Option<Notice> {
        self.reading_text.as_ref().map(|_| Notice {
            words: t("read_going_on").to_string(),
            tone: Tone::Quiet,
            actions: vec![("read_stop", Message::StopReading)],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::demo::{self, app, with, with_globals};

    fn on(card: i64) -> App {
        let mut app = app(demo::hand());
        let place = app.place_of(card as u64).unwrap();
        let _ = app.go_to(place);
        app
    }

    #[test]
    fn what_cannot_be_done_is_said() {
        with_globals(|| {
            let said = |card, message: Message| with(on(card), [message]).state_line().words;
            let errand = Message::Errand;
            assert_eq!(said(1, Message::ReadText), t("read_only_pictures"));
            assert_eq!(
                said(1, errand(Errand::Annotate)),
                t("annotate_only_pictures")
            );
            assert_eq!(said(1, errand(Errand::Show)), t("show_only_files"));
            assert_eq!(said(5, errand(Errand::Show)), t("show_nobody"));
            assert!(said(2, errand(Errand::Annotate)).contains("Photogenic"));
            assert!(said(1, errand(Errand::Send)).contains("Tetrapod"));
            assert!(said(2, Message::ReadText).contains("tesseract"));
        });
    }

    #[test]
    fn a_text_that_comes_too_late_makes_no_card() {
        with_globals(|| {
            let mut app = on(2);
            app.tools.tesseract = Some("/nowhere".into());
            app = with(app, [Message::ReadText]);
            assert!(app.is_reading_text());
            assert_eq!(app.state_line().words, t("read_going_on"));
            app = with(app, [Message::StopReading, Message::HasRead(None)]);
            assert!(!app.is_reading_text());
            let refused = |words: &str| {
                Message::HasRead(Some(Err(Notice {
                    words: words.into(),
                    tone: Tone::Warning,
                    actions: Vec::new(),
                })))
            };
            app = with(app, [refused("late")]);
            assert!(app.notice.is_none());

            app = with(app, [Message::ReadText, refused("why")]);
            assert_eq!(app.state_line().words, "why");
            assert!(!app.is_reading_text());
        });
    }
}
