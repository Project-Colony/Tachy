//! The hand: its state, and what each message does. It opens over the other
//! windows, gives a card back and closes; Preferences open in its place.

mod deck;
#[cfg(test)]
pub mod demo;
#[cfg(test)]
mod driver;
mod errands;
mod keys;
mod leaves;
mod page;
#[cfg(test)]
mod pictures;
#[cfg(test)]
mod tests;

pub use leaves::keys_label;
pub use page::{Edit, HISTORY, PRIVACY, Page, SHORTCUTS};

use crate::desktop::shortcuts::Desktop;
use crate::engine::control::{Answer, Refusal, Request, Status};
use crate::engine::history::Space;
use crate::engine::search::Index;
use crate::engine::service::State as Service;
use crate::engine::{Card, CardId, Face, Places, StorageProblem};
use crate::i18n::{t, t_with};
use crate::preferences::{self, Prefs};
use crate::ui::hand::Touch;
use crate::{screens, wording};
use colony_ui::theme::{Palette, active_palette, effective_accent};
use deck::{Deck, Detail};
use iced::{Element, Size, Subscription, Task, Theme, keyboard, theme};
use leaves::Step;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

/// Where the hand is drawn.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Surface {
    /// A band over the windows, along the bottom of a screen of this size.
    Overlay(Size),
    /// An ordinary window, which the hand fills.
    #[default]
    Window,
}

/// What is left to do once the hand is closed.
#[derive(Debug, Default)]
pub struct Ending {
    /// The card to paste.
    pub paste: Option<Face>,
    /// A line that the user copied here. It has to outlive the window.
    pub copied: Option<String>,
}

pub type SharedEnding = Arc<Mutex<Ending>>;

/// The cards on the disk, as far as they are known.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Reading {
    Coming,
    Here,
    Failed(StorageProblem),
}

/// What Enter asked for and has to wait for something else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wanted {
    /// The first card of a search, once the texts are read.
    Found { paste: bool },
    /// This card, once the daemon runs.
    Card(CardId),
}

/// The service is on its way to another state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turn {
    On,
    Off,
}

impl Turn {
    pub fn words(self) -> &'static str {
        match self {
            Self::On => "step_starting",
            Self::Off => "startup_stopping",
        }
    }
}

/// What the line on the right says.
#[derive(Debug, Clone)]
pub struct Notice {
    pub words: String,
    pub tone: Tone,
    pub action: Option<(&'static str, Message)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// A hint, or something that went well.
    Quiet,
    Warning,
    Error,
}

pub struct App {
    pub(crate) prefs: Prefs,
    /// Where preferences are saved. `None` keeps them in memory: in the tests,
    /// and on a system without a configuration folder.
    pub(crate) prefs_path: Option<PathBuf>,
    places: Option<Places>,
    pub(crate) surface: Surface,
    pub(crate) desktop: Desktop,
    program: PathBuf,
    pub(crate) can_paste: bool,

    reading: Reading,
    pub(crate) deck: Deck,
    /// The first steps show, until this hand closes.
    is_new: bool,
    /// The raised step. `None` once a card beside the steps is raised.
    chosen_step: Option<usize>,
    /// Nothing opens the hand yet but a click somewhere.
    lacks_shortcut: bool,
    /// The user moved in the hand: no card rises by itself any more.
    has_moved: bool,

    /// The last word of the daemon. `None` before the first one.
    pub(crate) daemon: Option<Answer>,
    pub(crate) service: Option<Service>,
    pub(crate) turn: Option<Turn>,
    pub(crate) not_offered: bool,

    /// What just happened. The next key or click takes it away.
    pub(crate) notice: Option<Notice>,
    /// The next key goes to the search, whatever it is.
    pub(crate) verbatim: bool,
    /// A pinned card that Delete was pressed on once.
    about_to_delete: Option<CardId>,
    wanted: Option<Wanted>,
    /// The card that was asked for goes into the window below.
    pastes: bool,
    pub(crate) copied: Option<String>,
    /// The keyboard is on a button, and Enter presses it.
    is_on_button: bool,

    pub(crate) page: Page,

    /// How high the band is.
    height: u32,
    is_leaving: bool,
    ending: SharedEnding,
}

#[derive(Debug, Clone)]
pub enum Message {
    /// For the desktop: the band needs this height now.
    Resize(u32),
    Key(keyboard::Event),
    Touch(Touch),
    /// A click beside the hand, or the same shortcut again.
    Leave,

    /// `None` when nothing was ever kept.
    Read(Result<Option<Vec<Card>>, StorageProblem>),
    Indexed(Result<Index, StorageProblem>),
    Detailed(Vec<(CardId, Detail)>),
    Answered(Request, Answer),
    /// The state of the daemon, asked for again and again.
    Heard(Answer),
    /// Or a sentence that says what went wrong.
    Service(Result<Service, String>),
    Cleared(Result<(), String>),
    /// Whether the desktop lets a program follow the clipboard.
    Support(bool),
    Measured(Option<Space>),
    /// Whether the keyboard is on a button.
    Focused(bool),

    ClearSearch,
    /// Reads the cards once more.
    Retry,
    Start,
    Ask(Request),
    Copy(String),
    DismissNotice,

    /// Sent by the program's name, by the page's Close button and by Escape.
    TogglePreferences,
    Edit(Edit),
}

/// What the program knows before the hand opens.
pub struct Setup {
    pub places: Option<Places>,
    pub surface: Surface,
    pub can_paste: bool,
    /// A shortcut of the desktop opened the hand.
    pub by_shortcut: bool,
    pub ending: SharedEnding,
}

impl App {
    /// The state at launch, with the saved preferences in effect before the
    /// first frame is drawn.
    pub fn boot(setup: Setup) -> (Self, Task<Message>) {
        let prefs_path = preferences::file_path();
        let loaded = prefs_path
            .as_deref()
            .map_or(Ok(Prefs::default()), preferences::load);
        let (prefs, error) = match loaded {
            Ok(prefs) => (prefs, None),
            Err(error) => (Prefs::default(), Some(error)),
        };
        // Before the notice below, so it is written in the chosen language.
        prefs.apply();

        let by_shortcut = setup.by_shortcut;
        let mut app = Self {
            prefs_path,
            desktop: Desktop::current(),
            program: crate::engine::program::path().unwrap_or_else(|_| crate::cli::BINARY.into()),
            ..Self::new(prefs, setup)
        };
        if let Some(error) = error {
            tracing::warn!("cannot read the preferences: {error}");
            app.say(
                Tone::Warning,
                t_with("preferences_load_failed", &[("error", &error)]),
            );
        }
        app.lacks_shortcut = (app.places.as_ref()).is_some_and(|places| !places.has_shortcut());
        if by_shortcut {
            app.has_shortcut();
        }
        app.height = app.needed_height();
        let first = match &app.places {
            Some(places) => Task::batch([
                errands::read_cards(places),
                errands::listen(places),
                errands::look_at_service(),
            ]),
            None => errands::nowhere(),
        };
        (app, first)
    }

    fn new(prefs: Prefs, setup: Setup) -> Self {
        Self {
            prefs,
            prefs_path: None,
            places: setup.places,
            surface: setup.surface,
            desktop: Desktop::Other,
            program: PathBuf::new(),
            can_paste: setup.can_paste,
            reading: Reading::Coming,
            deck: Deck::default(),
            is_new: false,
            chosen_step: None,
            lacks_shortcut: false,
            has_moved: false,
            daemon: None,
            service: None,
            turn: None,
            not_offered: false,
            notice: None,
            verbatim: false,
            about_to_delete: None,
            wanted: None,
            pastes: false,
            copied: None,
            is_on_button: false,
            page: Page::default(),
            height: 0,
            is_leaving: false,
            ending: setup.ending,
        }
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        let done = self.receive(message);
        let height = self.needed_height();
        if height == self.height {
            return done;
        }
        self.height = height;
        Task::batch([done, Task::done(Message::Resize(height))])
    }

    /// How high the band is. An ordinary window has the height that the user
    /// gives it.
    pub fn height(&self) -> u32 {
        self.height
    }

    fn needed_height(&self) -> u32 {
        match self.surface {
            Surface::Overlay(screen) => screens::height(self, screen).ceil() as u32,
            Surface::Window => 0,
        }
    }

    fn receive(&mut self, message: Message) -> Task<Message> {
        // The button that sent it can be gone after that.
        if matches!(
            message,
            Message::Start | Message::Ask(_) | Message::Copy(_) | Message::Retry
        ) {
            self.is_on_button = false;
        }
        match message {
            Message::Resize(_) => {}
            Message::Key(event) => return self.key(event),
            Message::Touch(touch) => return self.touch(touch),
            Message::Leave => return self.leave(),

            Message::Read(Ok(cards)) => return self.take_in(cards),
            Message::Read(Err(problem)) => {
                tracing::error!("cannot read the cards: {problem:?}");
                self.deck.replace(Vec::new());
                self.reading = Reading::Failed(problem);
            }
            Message::Indexed(Ok(index)) => {
                self.deck.set_index(index);
                let details = self.read_details();
                if let Some(Wanted::Found { paste }) = self.wanted {
                    self.wanted = None;
                    return Task::batch([details, self.take(paste)]);
                }
                return details;
            }
            Message::Indexed(Err(problem)) => {
                tracing::error!("cannot read the texts: {problem:?}");
                self.deck.give_up_search();
                self.say(Tone::Error, wording::storage(&problem));
            }
            Message::Detailed(details) => self.deck.set_details(details),
            Message::Answered(request, answer) => return self.answered(request, answer),
            Message::Heard(answer) => {
                let next = self.places.as_ref().map(errands::listen_later);
                return Task::batch([
                    self.answered(Request::Status, answer),
                    next.unwrap_or(Task::none()),
                ]);
            }
            Message::Service(state) => return self.service_said(state),
            Message::Cleared(done) => {
                match done {
                    Ok(()) => self.say(Tone::Quiet, t("cli_cleared").to_string()),
                    Err(reason) => self.say(Tone::Error, reason),
                }
                return Task::batch([self.read_again(), self.measure()]);
            }
            Message::Support(is_offered) => self.not_offered = !is_offered,
            Message::Measured(space) => self.page.space = space,
            Message::Focused(is_on_button) => self.is_on_button = is_on_button,

            Message::ClearSearch => return self.search(String::new()),
            Message::Retry => {
                self.reading = Reading::Coming;
                return self.read_again();
            }
            Message::Start => return self.start(),
            Message::Ask(request) => return self.ask(request),
            Message::Copy(text) => {
                self.say(Tone::Quiet, t("copied_line").to_string());
                if text == self.toggle_line() {
                    self.has_shortcut();
                }
                self.copied = Some(text.clone());
                return iced::clipboard::write(text);
            }
            Message::DismissNotice => self.notice = None,

            Message::TogglePreferences => return self.toggle_page(),
            Message::Edit(edit) => return self.edit(edit),
        }
        Task::none()
    }

    /// The user is not told of the shortcut any more.
    fn has_shortcut(&mut self) {
        if let Some(places) = self.places.as_ref().filter(|_| self.lacks_shortcut)
            && let Err(error) = places.remember_shortcut()
        {
            tracing::warn!("the shortcut will be proposed again: {error}");
        }
        self.lacks_shortcut = false;
    }

    fn say(&mut self, tone: Tone, words: String) {
        self.notice = Some(Notice {
            words,
            tone,
            action: None,
        });
    }

    /// Everything that reaches the engine goes through a place on the disk.
    fn ask(&self, request: Request) -> Task<Message> {
        match &self.places {
            Some(places) => errands::ask(places, request),
            None => errands::nowhere(),
        }
    }

    fn read_again(&self) -> Task<Message> {
        self.places
            .as_ref()
            .map_or(Task::none(), errands::read_cards)
    }

    fn read_details(&mut self) -> Task<Message> {
        let wanted = self.deck.wanted();
        let Some(places) = &self.places else {
            return Task::none();
        };
        let (files, pictures): (Vec<_>, Vec<_>) = wanted
            .into_iter()
            .partition(|card| self.deck.holds_files(*card));
        // Files can be in a network folder that does not answer. Each list is
        // looked at apart, so that it holds nothing else.
        let files = files
            .into_iter()
            .map(|card| errands::read_details(places, vec![card]));
        Task::batch(files.chain([errands::read_details(places, pictures)]))
    }

    fn take_in(&mut self, cards: Option<Vec<Card>>) -> Task<Message> {
        let is_first = self.reading == Reading::Coming;
        self.reading = Reading::Here;
        let was_never_used = is_first && cards.is_none();
        self.deck.replace(cards.unwrap_or_default());
        self.greet(was_never_used);
        self.raise_the_second();
        self.read_details()
    }

    /// The first steps come on the first day, and when Tachy does not follow the
    /// clipboard and has nothing else to show. Then they stay: the first copy
    /// comes as soon as Tachy starts, and the shortcut is still to be set.
    fn greet(&mut self, was_never_used: bool) {
        let is_idle = self.deck.is_empty() && matches!(self.daemon, Some(Err(_)));
        if self.reading == Reading::Here && !self.is_new && (was_never_used || is_idle) {
            self.is_new = true;
            self.chosen_step = Some(0);
        }
    }

    /// The hand opens on the second card when the first one is what a paste
    /// gives already, as Alt+Tab opens on the second window.
    fn raise_the_second(&mut self) {
        if self.has_moved || self.shows_steps() || !self.deck.query().is_empty() {
            return;
        }
        let Some(Ok(status)) = &self.daemon else {
            return;
        };
        let first = self.deck.card(0).map(|card| card.id);
        if first.is_some() {
            self.deck.choose(usize::from(first == status.on_clipboard));
        }
    }

    fn answered(&mut self, request: Request, answer: Answer) -> Task<Message> {
        let before = self.daemon.take();
        let is_known = !matches!(answer, Err(Refusal::NoCard));
        let mut next = Vec::new();

        if before.is_none() && answer == Err(Refusal::NotRunning) {
            next.push(errands::look_at_desktop());
        }

        match (&request, &answer) {
            (Request::Take(card), Ok(_)) => {
                self.daemon = Some(answer);
                return self.taken(*card);
            }
            // Asked by itself, so nobody waits for the answer.
            (Request::Status, _) => {}
            (Request::Take(card), Err(Refusal::NotRunning)) if self.can_start() => {
                next.push(self.start());
                self.wanted = Some(Wanted::Card(*card));
            }
            (_, Err(refusal)) => {
                self.pastes = false;
                self.notice = Some(Notice {
                    words: wording::refusal(refusal),
                    tone: Tone::Error,
                    action: (*refusal == Refusal::NotRunning && self.can_start())
                        .then_some(("start", Message::Start)),
                });
            }
            _ => {}
        }

        let is_news = match (&before, &answer) {
            (Some(Ok(before)), Ok(now)) => before != now,
            (Some(Err(_)), Ok(_)) => true,
            _ => false,
        };
        let is_unknown =
            |status: &Status| status.on_clipboard.is_some_and(|card| !self.deck.has(card));
        let changes = !matches!(request, Request::Status | Request::Take(_));
        if self.reading != Reading::Coming
            && (is_news || changes || !is_known || answer.as_ref().is_ok_and(is_unknown))
        {
            next.push(self.read_again());
            if self.page.open {
                next.push(self.measure());
            }
        }
        // A card that is gone says nothing of the daemon.
        self.daemon = if is_known { Some(answer) } else { before };
        self.greet(false);
        self.raise_the_second();
        next.push(self.read_details());
        Task::batch(next)
    }

    /// The card is on the clipboard.
    fn taken(&mut self, id: CardId) -> Task<Message> {
        if self.pastes {
            let card = self.deck.found().find(|card| card.id == id);
            self.ending().paste = card.map(|card| card.face.clone());
        }
        // It took the place of a line that was copied here.
        self.copied = None;
        self.leave()
    }

    fn ending(&self) -> std::sync::MutexGuard<'_, Ending> {
        self.ending.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn service_said(&mut self, state: Result<Service, String>) -> Task<Message> {
        let turn = self.turn.take();
        let wanted = self.wanted.take();
        match state {
            Ok(state) => self.service = Some(state),
            Err(reason) => {
                self.pastes = false;
                self.say(Tone::Error, reason);
                return Task::none();
            }
        }
        if turn.is_none() {
            self.wanted = wanted;
            return Task::none();
        }
        if turn == Some(Turn::On) && self.chosen_step == Some(0) {
            // Done: the shortcut is next.
            self.chosen_step = Some(1);
        }
        // A daemon that has just started has something new to say.
        let mut next = vec![self.ask(Request::Status), self.read_again()];
        if let Some(Wanted::Card(card)) = wanted {
            next.push(self.ask(Request::Take(card)));
        }
        Task::batch(next)
    }

    /// Whether a button can start the daemon.
    pub fn can_start(&self) -> bool {
        !self.not_offered
            && self.turn.is_none()
            && self.places.is_some()
            && !matches!(self.daemon, Some(Err(Refusal::NotOnThisSystem)))
            && !matches!(self.service, None | Some(Service::Unsupported))
    }

    fn start(&mut self) -> Task<Message> {
        let Some(places) = &self.places else {
            return Task::none();
        };
        let start = errands::start_service(places);
        self.turn = Some(Turn::On);
        self.notice = None;
        start
    }

    fn touch(&mut self, touch: Touch) -> Task<Message> {
        self.clear_notice();
        match touch {
            Touch::Step(steps) => self.step_by(steps),
            Touch::Take { card, paste } => {
                self.raise(card);
                self.take(paste)
            }
            Touch::Pin(card) => {
                self.raise(card);
                self.pin()
            }
            Touch::Delete(card) => {
                self.raise(card);
                self.delete()
            }
        }
    }

    /// Something else is done now.
    fn clear_notice(&mut self) {
        self.notice = None;
        self.wanted = None;
        self.is_on_button = false;
        self.forget_question();
    }

    /// When another card is raised than the one that was asked about.
    fn forget_question(&mut self) {
        let raised = self.raised_card().map(|card| card.id);
        if raised != self.about_to_delete {
            self.about_to_delete = None;
        }
    }

    fn step_by(&mut self, steps: i32) -> Task<Message> {
        let chosen = self.chosen();
        self.raise(chosen.saturating_add_signed(steps as isize));
        self.read_details()
    }

    fn raise(&mut self, place: usize) {
        self.has_moved = true;
        let steps = self.steps().len();
        let place = place.min(self.count().saturating_sub(1));
        if place < steps {
            self.chosen_step = Some(place);
        } else {
            self.chosen_step = None;
            self.deck.choose(place - steps);
        }
        self.forget_question();
    }

    /// The place of the raised card, or step.
    pub fn chosen(&self) -> usize {
        let steps = self.steps();
        match self.chosen_step {
            Some(step) if !steps.is_empty() => step.min(steps.len() - 1),
            _ => steps.len() + self.deck.chosen(),
        }
    }

    /// How many steps and cards can be taken.
    fn count(&self) -> usize {
        self.steps().len() + self.deck.found().len()
    }

    fn raised_step(&self) -> Option<Step> {
        self.steps().get(self.chosen()).copied()
    }

    fn raised_card(&self) -> Option<&Card> {
        let card = self.chosen().checked_sub(self.steps().len())?;
        self.deck.card(card)
    }

    /// Puts the raised card on the clipboard, or does the raised step.
    fn take(&mut self, paste: bool) -> Task<Message> {
        if let Some(step) = self.raised_step() {
            return self.do_step(step);
        }
        if matches!(self.reading, Reading::Failed(_)) {
            return self.update(Message::Retry);
        }
        let Some(card) = self.raised_card().map(|card| card.id) else {
            return Task::none();
        };
        self.pastes = paste && self.can_paste;
        self.ask(Request::Take(card))
    }

    /// Enter: the raised card, or the first one of a search that is not over.
    fn take_raised(&mut self, paste: bool) -> Task<Message> {
        if self.deck.is_waiting() {
            self.wanted = Some(Wanted::Found { paste });
            return Task::none();
        }
        self.take(paste)
    }

    fn do_step(&mut self, step: Step) -> Task<Message> {
        match step {
            Step::Start if matches!(self.daemon, Some(Ok(_))) => Task::none(),
            Step::Start if self.can_start() => self.start(),
            Step::Start if self.service == Some(Service::Unsupported) => {
                self.update(Message::Copy(self.start_line()))
            }
            Step::Start => Task::none(),
            Step::Shortcut => self.update(Message::Copy(self.toggle_line())),
            Step::Secrets => {
                self.page.category = page::PRIVACY;
                self.toggle_page()
            }
        }
    }

    fn pin(&mut self) -> Task<Message> {
        match self.raised_card() {
            Some(card) if card.pinned => self.ask(Request::Unpin(card.id)),
            Some(card) => self.ask(Request::Pin(card.id)),
            None => Task::none(),
        }
    }

    /// A pinned card is one that someone wanted to keep: it takes two times.
    fn delete(&mut self) -> Task<Message> {
        let Some(card) = self.raised_card() else {
            return Task::none();
        };
        let (id, is_pinned) = (card.id, card.pinned);
        if is_pinned && self.about_to_delete != Some(id) {
            self.about_to_delete = Some(id);
            self.say(Tone::Warning, t("delete_pinned").to_string());
            return Task::none();
        }
        self.about_to_delete = None;
        self.ask(Request::Delete(id))
    }

    fn search(&mut self, query: String) -> Task<Message> {
        self.has_moved = true;
        self.deck.search(query);
        self.read_details()
    }

    fn leave(&mut self) -> Task<Message> {
        self.is_leaving = true;
        let copied = self.copied.take();
        self.ending().copied = copied;
        iced::exit()
    }

    /// What the daemon said last, when it runs.
    pub fn status(&self) -> Option<&Status> {
        self.daemon.as_ref()?.as_ref().ok()
    }

    pub fn subscription(&self) -> Subscription<Message> {
        keyboard::listen().map(Message::Key)
    }

    /// What the line on the right says: what just happened, or else what is
    /// wrong, or else what the keys do.
    pub fn state_line(&self) -> Notice {
        if let Some(notice) = &self.notice {
            return notice.clone();
        }
        let warn = |words: String, action| Notice {
            words,
            tone: Tone::Warning,
            action,
        };
        let quiet = |words: &str, action| Notice {
            words: t(words).to_string(),
            tone: Tone::Quiet,
            action,
        };
        if let Some(turn) = self.turn {
            return quiet(turn.words(), None);
        }
        if matches!(self.reading, Reading::Failed(_)) && !self.page.open {
            let retry = Some(("retry", Message::Retry));
            return warn(t("state_unread").to_string(), retry);
        }
        match &self.daemon {
            // The first step says it already.
            Some(Err(_)) if self.shows_steps() => {}
            Some(Err(Refusal::NotRunning)) if self.not_offered => {
                let words = t("state_not_offered").to_string();
                return warn(words, None);
            }
            Some(Err(Refusal::NotRunning)) => {
                let start = self.can_start().then_some(("start", Message::Start));
                return warn(t("state_stopped").to_string(), start);
            }
            Some(Err(refusal)) => return warn(wording::refusal(refusal), None),
            Some(Ok(status)) if status.paused => {
                let resume = Some(("resume", Message::Ask(Request::Resume)));
                return warn(t("state_paused").to_string(), resume);
            }
            Some(Ok(status)) => {
                let not_kept = status.last_refused.as_ref().and_then(wording::not_kept);
                if let Some(words) = not_kept {
                    return warn(words, None);
                }
                if status.preferences_unread {
                    return warn(t("state_preferences_unread").to_string(), None);
                }
                if let Some(problem) = &status.overdue {
                    let reason = wording::storage(problem);
                    return warn(t_with("state_overdue", &[("reason", &reason)]), None);
                }
                if status.lock_unknown {
                    return warn(t("state_lock_unknown").to_string(), None);
                }
            }
            None => {}
        }
        if self.is_on_button {
            return quiet("hint_button", None);
        }
        if self.page.open {
            // The page has a button that says it.
            return Notice {
                words: String::new(),
                tone: Tone::Quiet,
                action: None,
            };
        }
        if self.lacks_shortcut && !self.shows_steps() && self.status().is_some() {
            let copy = Message::Copy(self.toggle_line());
            return quiet("state_no_shortcut", Some((self.copy_label(), copy)));
        }
        let key = if self.cannot_work_here() {
            "hint_close"
        } else if self.shows_steps() {
            "hint_steps"
        } else if self.deck.is_empty() {
            "hint_close"
        } else if self.deck.found().len() == 0 {
            "hint_search_end"
        } else if !self.deck.query().is_empty() {
            "hint_search"
        } else if self.can_paste {
            "hint_paste"
        } else {
            "hint_copy"
        };
        quiet(key, None)
    }

    pub fn view(&self) -> Element<'_, Message> {
        iced::widget::responsive(move |size| screens::view(self, size)).into()
    }

    /// The iced theme built from the active palette, so the widgets colony-ui
    /// does not draw (scrollbars, the drop-down list) match the rest.
    pub fn theme(&self) -> Theme {
        let palette = active_palette();
        Theme::custom(
            "Colony",
            theme::Palette {
                background: palette.bg_primary,
                text: palette.text_primary,
                primary: effective_accent(),
                success: palette.success,
                warning: palette.warning,
                danger: palette.error,
            },
        )
    }

    pub fn style(&self, _theme: &Theme) -> theme::Style {
        theme::Style {
            background_color: Palette::BG_PRIMARY(),
            text_color: Palette::TEXT_PRIMARY(),
        }
    }
}
