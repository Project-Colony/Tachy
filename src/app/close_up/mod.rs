//! The raised card seen from close: it grows over the others and shows all that
//! it holds. It is the same card, so the arrows still go from one to the next.

pub mod draft;

use super::{App, Message, Tone, Wanted, errands};
use crate::engine::change::{self, Change};
use crate::engine::control::Request;
use crate::engine::files::Seen;
use crate::engine::{Card, CardId, Face};
use crate::i18n::{t, t_with};
use crate::ui::paper::Paper;
use crate::ui::zoom::{Move, Part, Whole, Zoom};
use crate::wording;
use draft::Draft;
use iced::widget::text_editor::{Action, Edit};
use iced::{Size, Task};
use std::sync::Arc;

/// The editor, for the keyboard.
pub const EDITOR: &str = "editor";

/// All that a card holds, ready to be shown.
#[derive(Debug, Clone)]
pub enum Content {
    /// A link and a colour are texts too.
    Text {
        text: Arc<str>,
        paper: Arc<Paper>,
        /// The first line with what was searched for.
        first: usize,
        /// Those that would change something.
        changes: Vec<Change>,
    },
    Picture(Whole),
    /// Damaged, or too large.
    NoPicture,
    Files(Vec<Seen>),
}

#[derive(Debug)]
pub enum View {
    /// The card shows what it did, only larger.
    Coming,
    Text {
        text: Arc<str>,
        paper: Arc<Paper>,
        first: usize,
        changes: Vec<Change>,
    },
    Picture(Box<Zoom>),
    NoPicture,
    Files(Vec<Seen>),
}

#[derive(Debug)]
pub struct CloseUp {
    /// A copy: the user can be writing when the card itself goes.
    pub card: Card,
    pub view: View,
    pub draft: Option<Draft>,
    /// The editor opens as soon as the text is there, with what was written in the
    /// meantime.
    early: Option<String>,
}

impl CloseUp {
    fn of(card: &Card) -> Self {
        Self {
            card: card.clone(),
            view: View::Coming,
            draft: None,
            early: None,
        }
    }
}

impl App {
    fn draft(&mut self) -> Option<&mut Draft> {
        self.close_up.as_mut()?.draft.as_mut()
    }

    pub fn is_editing(&self) -> bool {
        let close_up = self.close_up.as_ref();
        close_up.is_some_and(|close_up| close_up.draft.is_some())
    }

    /// The editor was asked for and the text is not there yet.
    pub(super) fn is_about_to_edit(&self) -> bool {
        let close_up = self.close_up.as_ref();
        close_up.is_some_and(|close_up| close_up.early.is_some())
    }

    /// The raised card grows. Nothing happens to a step or to an empty hand.
    pub(super) fn look_closer(&mut self) -> Task<Message> {
        self.has_moved = true;
        let Some(card) = self.raised_card().filter(|_| !self.deck.is_waiting()) else {
            return Task::none();
        };
        let id = card.id;
        if self
            .close_up
            .as_ref()
            .is_some_and(|open| open.card.id == id)
        {
            return Task::none();
        }
        self.close_up = Some(CloseUp::of(card));
        self.is_high = true;
        self.read_whole(id)
    }

    /// The card goes back among the others. The band stays high until it is
    /// there: [`Message::Lowered`].
    pub(super) fn lower(&mut self) {
        self.close_up = None;
    }

    fn read_whole(&self, card: CardId) -> Task<Message> {
        self.places.as_ref().map_or(Task::none(), |places| {
            errands::read_whole(places, card, self.deck.query().clone())
        })
    }

    /// Another card can be the raised one now: it is this one that is seen from
    /// close, unless the user writes.
    pub(super) fn follow(&mut self) -> Task<Message> {
        if self.close_up.is_none() || self.is_editing() {
            return Task::none();
        }
        if self.raised_card().is_none() {
            self.lower();
            return Task::none();
        }
        self.look_closer()
    }

    /// The content of a card. `None` when the card is gone.
    pub(super) fn opened(&mut self, card: CardId, content: Option<Content>) -> Task<Message> {
        let is_wanted = |open: &&mut CloseUp| open.card.id == card && open.draft.is_none();
        let Some(open) = self.close_up.as_mut().filter(is_wanted) else {
            return Task::none();
        };
        let Some(content) = content else {
            self.lower();
            self.say(Tone::Error, t("refusal_no_card").to_string());
            return Task::none();
        };
        open.view = match content {
            Content::Text {
                text,
                paper,
                first,
                changes,
            } => View::Text {
                text,
                paper,
                first,
                changes,
            },
            Content::Picture(whole) => View::Picture(Box::new(Zoom::new(whole))),
            Content::NoPicture => View::NoPicture,
            Content::Files(files) => View::Files(files),
        };
        if let Some(early) = open.early.take() {
            let opened = self.open_editor();
            self.write_apart(early);
            return opened;
        }
        Task::none()
    }

    /// What the pointer or a key does to the picture.
    pub(super) fn zoom(&mut self, change: Move) -> Task<Message> {
        if let Some(zoom) = self.picture() {
            zoom.apply(change);
        }
        self.draw_part()
    }

    pub(super) fn picture(&mut self) -> Option<&mut Zoom> {
        match &mut self.close_up.as_mut()?.view {
            View::Picture(zoom) => Some(zoom),
            _ => None,
        }
    }

    pub(super) fn drawn(&mut self, card: CardId, part: Part) -> Task<Message> {
        if self
            .close_up
            .as_ref()
            .is_some_and(|open| open.card.id == card)
            && let Some(zoom) = self.picture()
        {
            zoom.set_part(part);
        }
        // It can have moved since.
        self.draw_part()
    }

    fn draw_part(&mut self) -> Task<Message> {
        let card = self.close_up.as_ref().map(|open| open.card.id);
        let (Some(card), Some(zoom)) = (card, self.picture()) else {
            return Task::none();
        };
        let Some(wish) = zoom.wish() else {
            return Task::none();
        };
        zoom.is_busy = true;
        errands::draw_part(card, zoom.whole.clone(), wish)
    }

    /// Ctrl+E: the text of the raised card in an editor.
    pub(super) fn edit_text(&mut self) -> Task<Message> {
        let is_text = |card: &Card| {
            matches!(
                card.face,
                Face::Text { .. } | Face::Link { .. } | Face::Colour { .. }
            )
        };
        match self.raised_card() {
            Some(card) if !is_text(card) => {
                self.say(Tone::Warning, t("edit_only_text").to_string());
                return Task::none();
            }
            Some(_) => {}
            None => return Task::none(),
        }
        let read = self.look_closer();
        let Some(open) = &mut self.close_up else {
            return read;
        };
        if matches!(open.view, View::Coming) {
            open.early.get_or_insert_default();
            return read;
        }
        self.open_editor()
    }

    fn open_editor(&mut self) -> Task<Message> {
        let Some(open) = &mut self.close_up else {
            return Task::none();
        };
        let View::Text { text, .. } = &open.view else {
            return Task::none();
        };
        if open.draft.is_some() {
            return Task::none();
        }
        if text.len() > change::LARGEST {
            let limit = wording::size(change::LARGEST as u64);
            self.say(
                Tone::Warning,
                t_with("edit_too_large", &[("limit", &limit)]),
            );
            return Task::none();
        }
        open.draft = Some(Draft::new(text.clone()));
        iced::widget::operation::focus(EDITOR)
    }

    pub(super) fn write(&mut self, action: Action) {
        if !matches!(action, Action::Scroll { .. }) {
            self.notice = None;
        }
        if let Some(draft) = self.draft() {
            draft.perform(action);
        }
    }

    /// Letters that did not go through the editor: it has the keyboard a moment
    /// after it was asked for, and not after a click beside it. `false` when no
    /// text is being written, nor about to be.
    pub(super) fn write_apart(&mut self, letters: String) -> bool {
        let Some(open) = &mut self.close_up else {
            return false;
        };
        if let Some(early) = &mut open.early {
            early.push_str(&letters);
        } else if open.draft.is_none() {
            return false;
        } else if !letters.is_empty() {
            self.write(Action::Edit(Edit::Paste(Arc::new(letters))));
        }
        true
    }

    pub(super) fn undo(&mut self) {
        if let Some(draft) = self.draft() {
            draft.undo();
        }
    }

    pub(super) fn redo(&mut self) {
        if let Some(draft) = self.draft() {
            draft.redo();
        }
    }

    /// Puts the selected part on the clipboard, and takes it out of the text.
    pub(super) fn copy_selection(&mut self, cuts: bool) -> Task<Message> {
        let Some(draft) = self.draft() else {
            return Task::none();
        };
        let Some(part) = draft.selection() else {
            return Task::none();
        };
        if cuts {
            draft.delete_selection();
        }
        self.receive(Message::Copy(part))
    }

    /// Makes a card of the changed text. The editor closes once it is there, so
    /// nothing is lost if it cannot be.
    pub(super) fn keep_draft(&mut self) -> Task<Message> {
        let Some(draft) = self.draft() else {
            return Task::none();
        };
        if !draft.is_changed() {
            self.give_up_draft();
            return Task::none();
        }
        if draft.text().trim().is_empty() {
            self.say(Tone::Warning, t("edit_blank").to_string());
            return Task::none();
        }
        let text = draft.text().to_string();
        self.ask_or_wait(Request::Make(text))
    }

    /// Escape: asks once when something would be lost.
    pub(super) fn leave_draft(&mut self) {
        let Some(draft) = self.draft() else {
            return;
        };
        if draft.is_changed() && !draft.asks {
            draft.asks = true;
            self.say(Tone::Warning, t("edit_leaves").to_string());
            return;
        }
        self.give_up_draft();
    }

    fn give_up_draft(&mut self) {
        self.notice = None;
        if let Some(open) = &mut self.close_up {
            open.draft = None;
        }
    }

    /// Whether a text was written that has no card yet.
    pub(super) fn has_unsaved_text(&self) -> bool {
        let draft = self.close_up.as_ref().and_then(|open| open.draft.as_ref());
        draft.is_some_and(|draft| draft.is_changed() && !draft.text().trim().is_empty())
    }

    /// A small change to the text of the card, which makes another card.
    pub(super) fn change(&mut self, change: Change) -> Task<Message> {
        let View::Text { text, .. } = &self.close_up.as_ref().map_or(&View::Coming, |it| &it.view)
        else {
            return Task::none();
        };
        match change.of(text) {
            Some(changed) => self.ask_or_wait(Request::Make(changed)),
            None => Task::none(),
        }
    }

    /// A card was made of a text of the user: it is the first one, and on the
    /// clipboard.
    pub(super) fn made(&mut self, card: Option<CardId>) -> Task<Message> {
        self.give_up_draft();
        self.copied = None;
        if self.leaves_after {
            return self.leave();
        }
        self.awaited = card;
        self.say(Tone::Quiet, t("made_card").to_string());
        self.search(String::new())
    }

    /// Asks the daemon now, or once it runs.
    pub(super) fn ask_or_wait(&mut self, request: Request) -> Task<Message> {
        // A daemon that ends would take the card off the clipboard with it.
        if self.turn.is_some() {
            self.wanted = Some(Wanted::Request(request));
            return Task::none();
        }
        self.is_renewed = true;
        self.ask(request)
    }

    /// How large the picture is, for the words of the card.
    pub fn close_scale(&self) -> Option<f32> {
        match &self.close_up.as_ref()?.view {
            View::Picture(zoom) if zoom.room() != Size::ZERO => Some(zoom.scale()),
            _ => None,
        }
    }
}
