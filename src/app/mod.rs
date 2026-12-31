//! The hand: its state, and what each message does. It opens over the other
//! windows, gives a card back and closes; Preferences open in its place.

mod absent;
pub mod close_up;
pub mod deck;
#[cfg(test)]
pub mod demo;
#[cfg(test)]
mod driver;
pub mod errands;
pub mod forget;
mod keys;
mod leaves;
pub mod lift;
mod naming;
mod page;
#[cfg(test)]
mod pictures;
pub mod programs;
#[cfg(test)]
mod tests;

pub use leaves::keys_label;
pub use page::{Edit, HISTORY, PRIVACY, Page, SHORTCUTS};

use crate::desktop::hand_over::Gift;
use crate::desktop::shortcuts::{Desktop, Shortcut};
use crate::engine::change::Change;
use crate::engine::control::{Answer, Forgot, Refusal, Request, Status};
use crate::engine::history::Space;
use crate::engine::places::Known;
use crate::engine::programs::Programs;
use crate::engine::search::{self, Index};
use crate::engine::service::State as Service;
use crate::engine::tools::Tools;
use crate::engine::{Card, CardId, Face, Places, StorageProblem, history};
use crate::i18n::{t, t_with};
use crate::preferences::{self, Prefs};
use crate::ui::hand::Touch;
use crate::ui::hear::Hear;
use crate::ui::zoom::{Move, Part};
use crate::{screens, wording};
use absent::erased_in;
use close_up::CloseUp;
pub use close_up::draft;
use colony_ui::theme::{Palette, active_palette, effective_accent};
use deck::{Deck, Detail};
use forget::Forgetting;
use iced::time::{Duration, Instant};
use iced::widget::text_editor;
use iced::{Element, Event, Size, Task, Theme, event, keyboard, theme};
use leaves::Step;
use naming::Naming;
use programs::Errand;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

/// For what the first picture needs. Without it, the hand opens on outlines.
const EARLY: Duration = Duration::from_millis(100);
/// What takes no longer than this is not announced.
const SOON: Duration = Duration::from_millis(300);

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
    /// The first card of a pile is to be pasted.
    pub deals: bool,
    /// A card for another program.
    pub gift: Option<Gift>,
    /// A line that the user copied here. It has to outlive the window.
    pub copied: Option<String>,
    /// The address of a page for the browser, which could not come before the
    /// hand otherwise.
    pub page: Option<String>,
}

pub type SharedEnding = Arc<Mutex<Ending>>;

/// The cards on the disk, as far as they are known.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Reading {
    Coming,
    Here,
    Failed(StorageProblem),
}

/// How a card is taken.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct How {
    /// Into the window below too.
    pub paste: bool,
    /// Without the formatting of its text.
    pub plain: bool,
}

/// What Enter asked for and has to wait for something else.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Wanted {
    /// The first card of a search, once the texts are read.
    Found(How),
    /// This, once the daemon runs.
    Request(Request),
}

/// The service is on its way to another state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turn {
    On,
    Off,
    /// It ends and starts again.
    Again,
}

impl Turn {
    pub fn words(self) -> &'static str {
        match self {
            Self::On => "step_starting",
            Self::Off => "startup_stopping",
            Self::Again => "state_restarting",
        }
    }
}

/// What the line on the right says.
#[derive(Debug, Clone)]
pub struct Notice {
    pub words: String,
    pub tone: Tone,
    /// The buttons beside it, the main one first: the key of their words, and what
    /// they do.
    pub actions: Vec<(&'static str, Message)>,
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
    /// A shortcut pastes the next card of a pile.
    knows_next: bool,
    /// Several cards were chosen once.
    knows_several: bool,
    /// The user moved in the hand: no card rises by itself any more.
    has_moved: bool,

    /// The last word of the daemon. `None` before the first one.
    pub(crate) daemon: Option<Answer>,
    pub(crate) service: Option<Service>,
    pub(crate) turn: Option<Turn>,
    pub(crate) not_offered: bool,
    /// The types on the clipboard, as the desktop says them.
    on_desktop: Option<Vec<String>>,
    /// The same, when the daemon said otherwise the last time.
    in_doubt: Option<Vec<String>>,
    /// The daemon runs and does not hear of the copies any more.
    is_left_behind: bool,
    /// The daemon of another version was replaced, or could not be, or a card
    /// was asked of it.
    is_renewed: bool,

    /// The daemon erases or moves many cards, and answers nothing else meanwhile.
    working: Option<&'static str>,
    /// What just happened. The next key or click takes it away.
    pub(crate) notice: Option<Notice>,
    /// The next key goes to the search, whatever it is.
    pub(crate) verbatim: bool,
    /// Pinned cards that Delete was pressed on once, and those that go with them.
    about_to_delete: Vec<CardId>,
    /// The cards that are taken together, in the order of the user.
    lifted: Vec<CardId>,
    /// They are being joined in one copy, whose card the hand leaves with. The face
    /// of the first one tells how it is pasted.
    joined: Option<Face>,
    /// Since when cards are read to be joined, or for another program.
    preparing: Option<Instant>,
    /// The last minutes are about to be erased.
    pub(crate) forgetting: Option<Forgetting>,
    /// A card is being named.
    pub(crate) naming: Option<Naming>,
    /// A pinned card is on its way to another place. The next step waits for it.
    is_moving_pin: bool,
    wanted: Option<Wanted>,
    /// The card that was asked for goes into the window below.
    pastes: bool,
    /// The raised card, when it is seen from close.
    pub(crate) close_up: Option<CloseUp>,
    /// The cards that are read to be seen from close.
    queue: errands::Queue,
    /// The other programs that are there.
    pub(crate) tools: Tools,
    /// The text of a picture is being read.
    reading_text: Option<errands::Leash>,
    /// The band has the height that such a card needs. It keeps it until the card
    /// is back among the others.
    pub(crate) is_high: bool,
    /// A card made here, to raise as soon as it is read.
    awaited: Option<CardId>,
    /// The hand closes once the text that was written has its card.
    leaves_after: bool,
    pub(crate) copied: Option<String>,
    /// The keyboard is on a button, and Enter presses it.
    is_on_button: bool,

    pub(crate) page: Page,

    /// How high the band is.
    height: u32,
    is_leaving: bool,
    ending: SharedEnding,
    /// When the program started, until the cards are on the screen.
    started: Option<Instant>,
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
    /// An answer of the line that erases the last minutes.
    Answer(forget::Answer),
    /// Does what this line says.
    Forget,
    /// Opens it.
    AskToForget,
    /// Gives a name to the raised card.
    Name,
    /// Moves the raised pinned card by this many places.
    MovePin(i32),
    /// Another way to join the lifted texts.
    ChangeJoint,
    /// What makes one card of the lifted ones. Or a sentence that says why not.
    Joined(Result<Request, String>),
    Forgot(Result<Forgot, String>),
    /// The session is locked.
    Locked,
    /// What can be added to the list of the programs that are never kept.
    Programs(Programs),
    /// Whether the desktop lets a program follow the clipboard.
    Support(bool),
    /// The names of the types on the clipboard. `None` when nobody says them.
    Offered(Option<Vec<String>>),
    /// The cards are on the screen, with their pictures.
    Shown,
    Measured(Option<Space>),
    /// Whether the keyboard is on a button.
    Focused(bool),

    /// Puts the raised card on the clipboard.
    Take {
        plain: bool,
    },
    /// All that a card holds. `None` when it is gone.
    Opened(CardId, Result<Option<close_up::Content>, StorageProblem>),
    /// The card that was seen from close is back among the others.
    Lowered,
    Zoom(Move),
    /// A part of the picture that is seen from close.
    Drawn(CardId, Part),
    EditText,
    Write(text_editor::Action),
    Undo,
    Redo,
    /// The selected part of the text goes on the clipboard.
    CopyPart {
        cuts: bool,
    },
    KeepDraft,
    LeaveDraft,
    Change(Change),
    /// A card of this text.
    Make(String),
    Save,
    /// Where a card was saved, or a sentence that says why it is not.
    Saved(Result<String, String>),
    /// The link of a card, or the page that it comes from.
    Open,
    /// The address of a link. `None` when it cannot be read.
    Address(Option<String>),
    Tools(Tools),
    /// Makes a card of the text of the raised picture.
    ReadText,
    StopReading,
    /// The text, or what says why there is none. `None` when it was stopped.
    HasRead(Option<Result<String, Notice>>),
    Errand(Errand),
    /// What the other program gets, once the hand is closed. Or a sentence that says
    /// why not.
    Ready(Result<Gift, String>),
    /// The next card of the pile.
    TakeNext,
    /// Opens the page with the lines for the desktop.
    ShowShortcuts,

    ClearSearch,
    /// Reads the cards once more.
    Retry,
    Start,
    Restart,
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
    pub started: Option<Instant>,
}

impl App {
    /// The state at launch, with the saved preferences in effect before the
    /// first frame is drawn.
    pub fn boot(setup: Setup) -> (Self, Task<Message>) {
        let early = setup.places.as_ref().map(errands::read_early);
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

        let knows = |what| (setup.places.as_ref()).is_none_or(|places| places.knows(what));
        let lacks_shortcut = !setup.by_shortcut && !knows(Known::Shortcut);
        let (knows_next, knows_several) = (knows(Known::NextShortcut), knows(Known::Several));
        let mut app = Self {
            prefs_path,
            desktop: Desktop::current(),
            program: crate::engine::program::path().unwrap_or_else(|_| crate::cli::BINARY.into()),
            lacks_shortcut,
            knows_next,
            knows_several,
            ..Self::new(prefs, setup)
        };
        if let Some(error) = error {
            tracing::warn!("cannot read the preferences: {error}");
            app.say(
                Tone::Warning,
                t_with("preferences_load_failed", &[("error", &error)]),
            );
        }
        // The first time, this loads the letters, which takes longer than to read
        // the cards.
        app.height = app.needed_height();
        let Some(places) = app.places.clone() else {
            return (app, errands::nowhere());
        };
        let early = early.and_then(|early| early.recv_timeout(EARLY).ok());
        let first = match early {
            Some(early) => {
                app.deck.set_early(early.pictures);
                let read = app.receive(Message::Read(early.cards));
                let heard = app.receive(Message::Heard(early.answer));
                app.height = app.needed_height();
                Task::batch([read, heard, errands::read_texts(&places)])
            }
            None => Task::batch([errands::read_cards(&places), errands::listen(&places)]),
        };
        let around = [errands::look_at_service(), errands::look_at_tools()];
        (app, Task::batch([first, Task::batch(around)]))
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
            knows_next: false,
            knows_several: true,
            has_moved: false,
            daemon: None,
            service: None,
            turn: None,
            not_offered: false,
            on_desktop: None,
            in_doubt: None,
            is_left_behind: false,
            is_renewed: false,
            working: None,
            notice: None,
            verbatim: false,
            about_to_delete: Vec::new(),
            lifted: Vec::new(),
            joined: None,
            preparing: None,
            forgetting: None,
            naming: None,
            is_moving_pin: false,
            wanted: None,
            pastes: false,
            close_up: None,
            queue: errands::Queue::default(),
            tools: Tools::default(),
            reading_text: None,
            is_high: false,
            awaited: None,
            leaves_after: false,
            copied: None,
            is_on_button: false,
            page: Page::default(),
            height: 0,
            is_leaving: false,
            ending: setup.ending,
            started: setup.started,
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
            Message::Start
                | Message::Restart
                | Message::Ask(_)
                | Message::Copy(_)
                | Message::Retry
                | Message::EditText
                | Message::KeepDraft
                | Message::LeaveDraft
                | Message::Change(_)
                | Message::Make(_)
                | Message::Forget
                | Message::AskToForget
                | Message::Name
                | Message::MovePin(_)
                | Message::ChangeJoint
                | Message::ReadText
                | Message::StopReading
                | Message::Errand(_)
                | Message::TakeNext
                | Message::ShowShortcuts
                | Message::Answer(_)
        ) {
            self.is_on_button = false;
        }
        match message {
            Message::Resize(_) => {}
            Message::Key(event) => return self.key(event),
            Message::Touch(touch) => return self.touch(touch),
            Message::Leave => return self.leave_with_the_draft(),

            Message::Read(Ok(cards)) => return self.take_in(cards),
            Message::Read(Err(problem)) => {
                tracing::error!("cannot read the cards: {problem:?}");
                self.deck.replace(Vec::new());
                self.reading = Reading::Failed(problem);
            }
            Message::Indexed(Ok(index)) => {
                self.deck.set_index(index);
                let mut next = vec![self.read_details(), self.follow()];
                if let Some(Wanted::Found(how)) = self.wanted {
                    self.wanted = None;
                    next.push(self.take(how));
                }
                return Task::batch(next);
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
                if self.working.is_some() && answer == Err(Refusal::NoAnswer) {
                    return next.unwrap_or(Task::none());
                }
                return Task::batch([
                    self.answered(Request::Status, answer),
                    errands::look_at_clipboard(),
                    next.unwrap_or(Task::none()),
                ]);
            }
            Message::Service(state) => return self.service_said(state),
            Message::Cleared(done) => {
                match done {
                    Ok(()) => self.say(Tone::Quiet, t("cli_cleared").to_string()),
                    Err(reason) => self.say(Tone::Error, reason),
                }
                return self.has_worked();
            }
            Message::Answer(answer) => self.answer_forgetting(answer),
            Message::Forget => return self.forget(),
            Message::AskToForget => return self.toggle_forgetting(),
            Message::Name => self.start_naming(),
            Message::MovePin(steps) => return self.move_pin(steps),
            Message::ChangeJoint => self.change_joint(),
            Message::Joined(joined) => return self.take_joined(joined),
            Message::Forgot(done) => return self.forgot(done),
            Message::Locked => return self.leave_at_lock(),
            Message::Programs(programs) => self.page.programs = Some(programs),
            Message::Support(is_offered) => self.not_offered = !is_offered,
            Message::Offered(types) => {
                self.compare(types);
                return self.renew_daemon();
            }
            Message::Shown => {
                if let (Some(started), Some(places)) = (self.started.take(), &self.places) {
                    return errands::keep_opening(places, started.elapsed());
                }
            }
            Message::Measured(space) => self.page.space = space,
            Message::Focused(is_on_button) => self.is_on_button = is_on_button,

            Message::Take { plain } => {
                return self.take(How {
                    paste: false,
                    plain,
                });
            }
            Message::Opened(card, Ok(content)) => return self.opened(card, content),
            Message::Opened(_, Err(problem)) => {
                self.lower();
                self.say(Tone::Error, wording::storage(&problem));
            }
            // Not if another one was brought closer since.
            Message::Lowered => self.is_high = self.close_up.is_some(),
            Message::Zoom(change) => return self.zoom(change),
            Message::Drawn(card, part) => return self.drawn(card, part),
            Message::EditText => return self.edit_text(),
            Message::Write(action) => self.write(action),
            Message::Undo => self.undo(),
            Message::Redo => self.redo(),
            Message::CopyPart { cuts } => return self.copy_selection(cuts),
            Message::KeepDraft => return self.keep_draft(),
            Message::LeaveDraft => return self.leave_draft(close_up::DOUBLE_CLICK),
            Message::Change(change) => return self.change(change),
            Message::Make(text) => return self.ask_or_wait(Request::Make(text)),
            Message::Save => return self.save_card(),
            Message::Saved(Ok(path)) => {
                self.say(Tone::Quiet, t_with("saved", &[("path", &path)]));
            }
            Message::Saved(Err(reason)) => {
                self.say(Tone::Error, t_with("save_failed", &[("reason", &reason)]));
            }
            Message::Open => return self.open_page(),
            Message::Address(Some(address)) => return self.leave_for(address),
            Message::Address(None) => {
                self.say(Tone::Error, t("refusal_no_card").to_string());
            }

            Message::Tools(tools) => self.tools = tools,
            Message::ReadText => return self.read_text(),
            Message::StopReading => drop(self.stop_reading()),
            Message::HasRead(text) => return self.has_read(text),
            Message::Errand(errand) => return self.run_errand(errand),
            Message::Ready(gift) => return self.hand_over(gift),
            Message::TakeNext => return self.take_next(),
            Message::ShowShortcuts => {
                self.page.category = page::SHORTCUTS;
                return self.toggle_page();
            }

            Message::ClearSearch => return self.search(String::new()),
            Message::Retry => {
                self.reading = Reading::Coming;
                return self.read_again();
            }
            Message::Start => return self.start(),
            Message::Restart => return self.restart(false),
            Message::Ask(request) => return self.ask(request),
            Message::Copy(text) => {
                self.say(Tone::Quiet, t("copied_line").to_string());
                if text == self.toggle_line() {
                    self.learn(Known::Shortcut);
                    self.lacks_shortcut = false;
                } else if text == self.line_for(Shortcut::Next) {
                    self.learn(Known::NextShortcut);
                    self.knows_next = true;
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

    /// The cards were erased, and are read again.
    fn has_worked(&mut self) -> Task<Message> {
        self.working = None;
        if std::mem::take(&mut self.leaves_after) {
            return self.leave();
        }
        Task::batch([self.read_again(), self.measure()])
    }

    /// The next hands do not explain it any more.
    fn learn(&self, what: Known) {
        if let Some(places) = &self.places {
            places.remember(what);
        }
    }

    fn say(&mut self, tone: Tone, words: String) {
        self.notice = Some(Notice {
            words,
            tone,
            actions: Vec::new(),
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
        let wanted = self.deck.wanted(&self.lifted);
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
        self.is_moving_pin = false;
        self.deck.replace(cards.unwrap_or_default());
        self.lifted.retain(|card| self.deck.has(*card));
        self.greet(was_never_used);
        if self.awaited.is_some_and(|card| self.deck.raise_card(card)) {
            self.awaited = None;
        }
        self.raise_the_second();
        Task::batch([self.read_details(), self.follow()])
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
        if self.has_moved || self.shows_steps() || !self.deck.typed().is_empty() {
            return;
        }
        let Some(Ok(status)) = &self.daemon else {
            return;
        };
        if status.on_clipboard.is_none() && status.last.is_none() {
            // Nothing is known yet by a daemon that has just started: the cards
            // must not jump under the next key.
            return;
        }
        let pins = self.deck.pins();
        let first = self.deck.card(pins).map(|card| card.id);
        if first.is_some() {
            let is_there = first == status.on_clipboard;
            self.deck.choose(pins + usize::from(is_there));
        }
    }

    fn answered(&mut self, request: Request, answer: Answer) -> Task<Message> {
        let before = self.daemon.take();
        let is_known = !matches!(answer, Err(Refusal::NoCard));
        if request == Request::Reload {
            self.working = None;
        }
        let mut next = Vec::new();

        if before.is_none() && answer == Err(Refusal::NotRunning) {
            next.push(errands::look_at_desktop());
        }

        match (&request, &answer) {
            (Request::Take(card) | Request::TakePlain(card), Ok(_)) => {
                self.daemon = Some(answer);
                return self.taken(*card);
            }
            (Request::Make(_) | Request::MakeFiles(_), Ok(status)) if self.joined.is_some() => {
                let card = status.on_clipboard;
                self.daemon = Some(answer);
                return card.map_or(Task::none(), |card| self.taken(card));
            }
            (Request::Pile { .. }, Ok(_)) => {
                self.ending().deals = std::mem::take(&mut self.pastes);
                self.copied = None;
                return self.leave();
            }
            (Request::Next { .. }, Ok(_)) => return self.leave(),
            (Request::Make(text), Ok(status)) => {
                next.push(self.made(text, status.on_clipboard));
            }
            (Request::Undo, Ok(_)) => {
                let before = before.as_ref().and_then(|before| before.as_ref().ok());
                let back = before.and_then(|before| before.deleted.as_ref());
                let back = back.map_or(&[][..], |deleted| &deleted.cards);
                self.awaited = back.first().copied();
                self.say(Tone::Quiet, wording::cards("undone", back.len().max(1)));
            }
            // Asked by itself, so nobody waits for the answer.
            (Request::Status, _) => {}
            (
                Request::Take(_)
                | Request::TakePlain(_)
                | Request::Make(_)
                | Request::MakeFiles(_)
                | Request::Pile { .. },
                Err(Refusal::NotRunning),
            ) if self.can_start() => {
                next.push(self.start());
                self.wanted = Some(Wanted::Request(request.clone()));
            }
            (_, Err(refusal)) => {
                self.is_moving_pin = false;
                self.pastes = false;
                self.joined = None;
                self.leaves_after = false;
                let actions = match refusal {
                    Refusal::NotRunning if self.can_start() => vec![("start", Message::Start)],
                    Refusal::OtherVersion(_) if self.has_service() => {
                        vec![("restart", Message::Restart)]
                    }
                    _ => Vec::new(),
                };
                self.notice = Some(Notice {
                    words: wording::refusal(refusal),
                    tone: Tone::Error,
                    actions,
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
        let changes = !matches!(
            request,
            Request::Status | Request::Take(_) | Request::TakePlain(_)
        );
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
        next.push(self.follow());
        Task::batch(next)
    }

    /// The card is on the clipboard.
    fn taken(&mut self, id: CardId) -> Task<Message> {
        if self.pastes {
            let card = self.deck.get(id).map(|card| card.face.clone());
            self.ending().paste = card.or(self.joined.take());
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
                self.leaves_after = false;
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
        if let Some(Wanted::Request(request)) = wanted {
            let is_text = matches!(request, Request::Make(_));
            let draft = is_text.then(|| self.send_draft_again()).flatten();
            next.push(draft.unwrap_or_else(|| self.ask(request)));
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

    fn restart(&mut self, only_ours: bool) -> Task<Message> {
        let Some(places) = &self.places else {
            return Task::none();
        };
        let restart = errands::restart_service(places, only_ours);
        self.turn = Some(Turn::Again);
        self.notice = None;
        self.is_left_behind = false;
        self.in_doubt = None;
        restart
    }

    /// Whether systemd holds the daemon, and can start it again.
    fn has_service(&self) -> bool {
        matches!(self.service, Some(Service::Active | Service::ActiveOnce))
    }

    /// Compares what the desktop says of the clipboard with what the daemon
    /// knows. A copy can come between the two questions, so it takes the same
    /// difference two times.
    fn compare(&mut self, types: Option<Vec<String>>) {
        self.on_desktop = types;
        // The daemon of 0.1.0 says nothing of the types.
        let known = self.status().filter(|status| !status.version.is_empty());
        let differs = match (&self.on_desktop, known) {
            (Some(now), Some(status)) => *now != status.offered,
            _ => false,
        };
        let doubt = self.on_desktop.clone().filter(|_| differs);
        self.is_left_behind = differs && self.in_doubt == doubt;
        self.in_doubt = doubt;
    }

    /// After an update, the daemon of the older version still runs. It gives way
    /// to this one, unless the clipboard would be empty then: Tachy holds the
    /// copy itself.
    fn renew_daemon(&mut self) -> Task<Message> {
        let is_old = self.status().is_some_and(|status| !status.is_current());
        let is_safe = self
            .on_desktop
            .as_ref()
            .is_some_and(|types| !is_ours(types));
        let is_time = is_old && is_safe && self.has_service() && self.turn.is_none();
        if !is_time || std::mem::replace(&mut self.is_renewed, true) {
            return Task::none();
        }
        self.restart(true)
    }

    /// Whether the time of this opening is still being measured.
    pub fn is_timed(&self) -> bool {
        self.started.is_some() && self.reading == Reading::Here
    }

    fn touch(&mut self, touch: Touch) -> Task<Message> {
        if self.forgetting.is_some() || self.naming.is_some() {
            if matches!(touch, Touch::Step(_)) {
                return Task::none();
            }
            // The click ends what goes on, and does nothing to the card under it.
            self.forgetting = None;
            return self.keep_name();
        }
        if self.is_editing() {
            // A wheel turns by itself, and never means to leave a text.
            if matches!(touch, Touch::Step(_)) || !self.may_leave_draft() {
                return Task::none();
            }
        }
        self.clear_notice();
        let key = match touch {
            Touch::Step(steps) => return self.step_by(steps),
            Touch::Take { card, .. }
            | Touch::Pin(card)
            | Touch::Delete(card)
            | Touch::Look(card)
            | Touch::Lift(card)
            | Touch::Raise(card) => card,
        };
        // It can be gone since the click.
        let Some(place) = self.place_of(key) else {
            return Task::none();
        };
        let was_raised = self.chosen() == place;
        self.raise(place);
        let done = match touch {
            Touch::Step(_) => Task::none(),
            Touch::Raise(_) => self.read_details(),
            Touch::Take { shift, .. } => {
                let how = How {
                    paste: self.pastes_with(shift),
                    plain: false,
                };
                // One that is not lifted goes alone.
                match self.raised_card() {
                    Some(card) if self.lifted.contains(&card.id) => self.take_lifted(how),
                    Some(card) => self.take_card(card.id, how),
                    None => self.take(how),
                }
            }
            Touch::Lift(_) => self.lift_raised(),
            Touch::Pin(_) => self.pin(self.targets_of_raised()),
            Touch::Delete(_) => self.delete(self.targets_of_raised()),
            Touch::Look(_) if was_raised && self.close_up.is_some() => {
                self.lower();
                Task::none()
            }
            Touch::Look(_) => self.look_closer(),
        };
        Task::batch([done, self.follow()])
    }

    /// Something else is done now.
    fn clear_notice(&mut self) {
        self.notice = None;
        self.wanted = None;
        self.joined = None;
        self.is_on_button = false;
        self.forget_question();
    }

    /// When others would be deleted than those that were asked about.
    fn forget_question(&mut self) {
        let asked = &self.about_to_delete;
        if *asked != self.targets() && *asked != self.targets_of_raised() {
            self.about_to_delete.clear();
        }
    }

    fn step_by(&mut self, steps: i32) -> Task<Message> {
        let chosen = self.chosen();
        self.go_to(chosen.saturating_add_signed(steps as isize))
    }

    fn raise(&mut self, place: usize) {
        self.has_moved = true;
        let (pins, steps) = (self.deck.pins(), self.steps().len());
        let place = place.min(self.count().saturating_sub(1));
        self.chosen_step = None;
        if place < pins {
            self.deck.choose(place);
        } else if place < pins + steps {
            self.chosen_step = Some(place - pins);
        } else {
            self.deck.choose(place - steps);
        }
        self.forget_question();
    }

    /// The place of the raised card, or step. The pinned cards come first, then the
    /// steps, then the last copies.
    pub fn chosen(&self) -> usize {
        let (pins, steps) = (self.deck.pins(), self.steps());
        match (self.chosen_step, self.deck.chosen()) {
            (Some(step), _) if !steps.is_empty() => pins + step.min(steps.len() - 1),
            (_, card) if card < pins => card,
            (_, card) => card + steps.len(),
        }
    }

    /// How many steps and cards can be taken.
    fn count(&self) -> usize {
        self.steps().len() + self.deck.found().len()
    }

    fn raised_step(&self) -> Option<Step> {
        let step = self.chosen().checked_sub(self.deck.pins())?;
        self.steps().get(step).copied()
    }

    fn raised_card(&self) -> Option<&Card> {
        if self.raised_step().is_some() {
            return None;
        }
        self.deck.chosen_card()
    }

    /// Whether Enter, a digit or a click pastes. With Shift they do the opposite.
    fn pastes_with(&self, shift: bool) -> bool {
        shift != self.prefs.enter_pastes
    }

    /// The same without Shift, on a desktop where Tachy can paste.
    pub fn enter_pastes(&self) -> bool {
        self.can_paste && self.pastes_with(false)
    }

    /// What Enter does, in a sentence.
    fn enter_does(&self) -> &'static str {
        t(if self.enter_pastes() {
            "pastes"
        } else {
            "copies"
        })
    }

    /// Puts the lifted cards on the clipboard, or the raised one, or does the raised
    /// step.
    fn take(&mut self, how: How) -> Task<Message> {
        if !self.lifted.is_empty() && !self.is_apart() {
            return self.take_lifted(how);
        }
        if let Some(step) = self.raised_step() {
            return self.do_step(step);
        }
        if matches!(self.reading, Reading::Failed(_)) {
            return self.update(Message::Retry);
        }
        let Some(card) = self.raised_card().map(|card| card.id) else {
            return Task::none();
        };
        self.take_card(card, how)
    }

    fn take_card(&mut self, card: CardId, how: How) -> Task<Message> {
        self.pastes = how.paste && self.can_paste;
        self.ask_or_wait(if how.plain {
            Request::TakePlain(card)
        } else {
            Request::Take(card)
        })
    }

    /// Enter: the raised card, or the first one of a search that is not over.
    fn take_raised(&mut self, how: How) -> Task<Message> {
        if self.deck.is_waiting() {
            self.wanted = Some(Wanted::Found(how));
            return Task::none();
        }
        self.take(how)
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

    /// Pins all of them, or unpins them when all are pinned.
    fn pin(&mut self, cards: Vec<CardId>) -> Task<Message> {
        if cards.is_empty() {
            Task::none()
        } else if self.cards_of(&cards).all(|card| card.pinned) {
            self.ask(Request::Unpin(cards))
        } else {
            self.ask(Request::Pin(cards))
        }
    }

    /// A pinned card is one that someone wanted to keep: it takes two times.
    fn delete(&mut self, cards: Vec<CardId>) -> Task<Message> {
        if cards.is_empty() {
            return Task::none();
        }
        let pins = self.cards_of(&cards).filter(|card| card.pinned).count();
        if pins > 0 && self.about_to_delete != cards {
            let words = match cards.len() {
                1 => t("delete_pinned").to_string(),
                _ => wording::cards("delete_pins_among", pins),
            };
            self.about_to_delete = cards;
            self.say(Tone::Warning, words);
            return Task::none();
        }
        self.about_to_delete.clear();
        self.ask(Request::Delete(cards))
    }

    /// Moves the raised pinned card by one place, to the left or to the right.
    fn move_pin(&mut self, steps: i32) -> Task<Message> {
        let Some(card) = self.raised_card() else {
            return Task::none();
        };
        if !card.pinned {
            self.say(Tone::Warning, t("move_only_pins").to_string());
            return Task::none();
        }
        let id = card.id;
        let Some(other) = self
            .deck
            .pin_beside(id, steps)
            .filter(|_| !self.is_moving_pin)
        else {
            return Task::none();
        };
        if !self.deck.found().any(|card| card.id == other) {
            // It would go past a card that nobody sees.
            self.say(Tone::Warning, t("move_not_in_a_search").to_string());
            return Task::none();
        }
        let request = Request::SwapPins(id, other);
        self.is_moving_pin = true;
        self.ask(request)
    }

    fn search(&mut self, query: String) -> Task<Message> {
        self.has_moved = true;
        self.deck.search(query);
        Task::batch([self.read_details(), self.follow()])
    }

    /// Writes the raised card in a file.
    fn save_card(&mut self) -> Task<Message> {
        let Some(card) = self.raised_card() else {
            return Task::none();
        };
        if matches!(card.face, Face::Files { .. }) {
            self.say(Tone::Warning, t("save_files").to_string());
            return Task::none();
        }
        let (card, name) = (card.id, name_of(card));
        let places = self.places.as_ref();
        places.map_or(Task::none(), |places| errands::save(places, card, name))
    }

    /// Opens the link of the raised card, or the page that it comes from.
    fn open_page(&mut self) -> Task<Message> {
        let Some(card) = self.raised_card() else {
            return Task::none();
        };
        if let Face::Link { .. } = card.face {
            let (places, card) = (self.places.as_ref(), card.id);
            return places.map_or(Task::none(), |places| errands::read_address(places, card));
        }
        let page = card.page.as_ref().and_then(|page| page.address.clone());
        match page {
            Some(address) => self.leave_for(address),
            None => {
                self.say(Tone::Warning, t("open_nothing").to_string());
                Task::none()
            }
        }
    }

    /// The browser opens once the hand is gone: it would come behind it, without
    /// the keyboard.
    fn leave_for(&mut self, address: String) -> Task<Message> {
        self.ending().page = Some(address);
        self.leave()
    }

    /// A click beside the hand, or its shortcut. Nobody can be asked any more, so
    /// a text that was written becomes a card instead of being lost.
    fn leave_with_the_draft(&mut self) -> Task<Message> {
        if self.has_unsaved_text() {
            self.leaves_after = true;
            return self.keep_draft();
        }
        self.leave()
    }

    /// The session is locked: the cards must not be there when it is not any more,
    /// and nothing is pasted then. A text that was being written becomes a card,
    /// unless the lock clears them.
    fn leave_at_lock(&mut self) -> Task<Message> {
        self.pastes = false;
        self.ending().paste = None;
        self.forgetting = None;
        if self.prefs.history.clear_on_lock {
            return self.leave();
        }
        self.leave_with_the_draft()
    }

    /// Whether the raised pinned card has another one on that side.
    pub fn can_move_pin(&self, steps: i32) -> bool {
        let card = self.raised_card();
        card.is_some_and(|card| self.deck.pin_beside(card.id, steps).is_some())
    }

    fn leave(&mut self) -> Task<Message> {
        if self.working.is_some() && self.status().is_none() {
            // Without a daemon this process does the work, and would end with it.
            self.leaves_after = true;
            return Task::none();
        }
        self.stop_reading();
        self.is_leaving = true;
        let copied = self.copied.take();
        self.ending().copied = copied;
        iced::exit()
    }

    /// What the daemon said last, when it runs.
    pub fn status(&self) -> Option<&Status> {
        self.daemon.as_ref()?.as_ref().ok()
    }

    /// Why the last copy has no card, for a screen where the outline that says
    /// it does not fit beside the raised card.
    pub fn why_absent(&self) -> Option<Notice> {
        let words = wording::not_kept(self.status()?.last_refused()?)?;
        Some(Notice {
            words,
            tone: Tone::Warning,
            actions: Vec::new(),
        })
    }

    /// What the line on the right says: what just happened, or else what is
    /// wrong, or else what the keys do.
    pub fn state_line(&self) -> Notice {
        if let Some(working) = self.working {
            return Notice {
                words: t(working).to_string(),
                tone: Tone::Warning,
                actions: Vec::new(),
            };
        }
        if let Some(notice) = &self.notice {
            return notice.clone();
        }
        if let Some(line) = self.reading_line() {
            return line;
        }
        let warn = |words: String, action| Notice {
            words,
            tone: Tone::Warning,
            actions: Vec::from_iter(action),
        };
        let quiet = |words: &str, action| Notice {
            words: t(words).to_string(),
            tone: Tone::Quiet,
            actions: Vec::from_iter(action),
        };
        let is_long = |since: Instant| since.elapsed() > SOON;
        if self.preparing.is_some_and(is_long) {
            return quiet("preparing", None);
        }
        if let Some(forgetting) = self.forgetting.as_ref().filter(|_| !self.page.open) {
            return self.forgetting_line(forgetting);
        }
        if self.naming.is_some() && !self.page.open {
            return quiet("hint_name", None);
        }
        if let Some(line) = self.lift_line().filter(|_| !self.page.open) {
            return line;
        }
        if let Some(deleted) = self.status().and_then(|status| status.deleted.as_ref()) {
            let left = erased_in(deleted.until, history::now());
            let count = deleted.cards.len().to_string();
            let key = match deleted.cards.len() {
                1 => "state_deleted",
                _ => "state_deleted_many",
            };
            let words = t_with(key, &[("count", &count), ("left", &left)]);
            return Notice {
                words,
                tone: Tone::Quiet,
                actions: vec![("edit_undo", Message::Ask(Request::Undo))],
            };
        }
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
                return warn(paused(status), resume);
            }
            Some(Ok(_)) if self.is_left_behind => {
                let restart = self.has_service().then_some(("restart", Message::Restart));
                return warn(t("state_behind").to_string(), restart);
            }
            Some(Ok(status)) => {
                if let Some(taken) = &status.taken_back {
                    let keep = Message::Ask(Request::Restore(taken.card));
                    let left = erased_in(taken.until, history::now());
                    let words = t_with("state_taken_back", &[("left", &left)]);
                    return warn(words, Some(("keep", keep)));
                }
                if let Some(problem) = &status.not_moved {
                    let reason = wording::storage(problem);
                    return warn(t_with("state_not_moved", &[("reason", &reason)]), None);
                }
                if let Some(problem) = &status.in_memory {
                    let reason = wording::storage(problem);
                    return warn(t_with("state_in_memory", &[("reason", &reason)]), None);
                }
                if let Some(cards) = status.rescued {
                    let words = t_with("state_rescued", &[("count", &cards.to_string())]);
                    let understood = Message::Ask(Request::Understood);
                    return warn(words, Some(("understood", understood)));
                }
                if let Some(pile) = &status.pile {
                    return self.pile_line(pile);
                }
                if status.skips {
                    let cancel = Some(("cancel", Message::Ask(Request::Resume)));
                    return quiet("state_skips", cancel);
                }
                // Otherwise the first place of the hand says it.
                if self.shows_steps()
                    && let Some(notice) = self.why_absent()
                {
                    return notice;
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
        if self.is_editing() && !self.page.open {
            return quiet("hint_edit", None);
        }
        if self.page.open {
            // The page has a button that says it.
            return Notice {
                words: String::new(),
                tone: Tone::Quiet,
                actions: Vec::new(),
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
        } else if search::starts_a_filter(self.deck.typed()) {
            "hint_filters"
        } else if self.deck.found().len() == 0 {
            "hint_search_end"
        } else if !self.deck.typed().is_empty() {
            // Pinned cards have no number.
            match self.deck.found().len() - self.deck.pins() {
                0 | 1 => "hint_search_few",
                _ => "hint_search",
            }
        } else if self.close_up.is_some() {
            "hint_close_up"
        } else if self.raised_card().is_some_and(|card| card.pinned) {
            "hint_pin"
        } else if self.has_moved && !self.knows_several && self.count() > 1 {
            "hint_several"
        } else if self.enter_pastes() {
            "hint_paste_first"
        } else if self.can_paste {
            "hint_paste"
        } else {
            "hint_copy"
        };
        Notice {
            words: t_with(key, &[("does", self.enter_does())]),
            tone: Tone::Quiet,
            actions: Vec::new(),
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        let hand = iced::widget::responsive(move |size| screens::view(self, size));
        Hear::new(hand, heard).into()
    }
}

/// A key is for the hand when no control took it.
fn heard(event: &Event, status: event::Status) -> Option<Message> {
    match event {
        Event::Keyboard(key) if status == event::Status::Ignored => Some(Message::Key(key.clone())),
        _ => None,
    }
}

/// The iced theme built from the active palette, so the widgets colony-ui does not
/// draw (scrollbars, the drop-down list) match the rest.
pub fn theme() -> Theme {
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

pub fn style() -> theme::Style {
    theme::Style {
        background_color: Palette::BG_PRIMARY(),
        text_color: Palette::TEXT_PRIMARY(),
    }
}

/// The sign of the kind of a card, in Font Awesome.
pub fn sign_of(face: &Face) -> char {
    match face {
        Face::Text { .. } => '\u{f15c}',
        Face::Link { .. } => '\u{f0ac}',
        Face::Colour { .. } => '\u{f53f}',
        Face::Picture { .. } => '\u{f03e}',
        Face::Files { .. } => '\u{f0c5}',
    }
}

/// What the file of a card is called: the name of the card, or its first words.
pub fn name_of(card: &Card) -> String {
    if let Some(name) = &card.name {
        return name.clone();
    }
    match &card.face {
        Face::Picture {
            name: Some(name), ..
        } => name.clone(),
        Face::Picture {
            size: Some((width, height)),
            ..
        } => {
            format!("{} {width}x{height}", t("picture_without_name"))
        }
        Face::Picture { .. } => t("picture_without_name").to_string(),
        Face::Text { start, .. } => start.clone(),
        Face::Link { host, path } => format!("{host} {path}"),
        Face::Colour { text, .. } => text.clone(),
        Face::Files { first, .. } => first.clone(),
    }
}

#[cfg(target_os = "linux")]
use crate::engine::clipboard::is_ours;

/// Nobody follows the clipboard there.
#[cfg(not(target_os = "linux"))]
fn is_ours(_: &[String]) -> bool {
    false
}

/// "Paused" and, when the pause ends by itself, how long it still lasts.
pub fn paused(status: &Status) -> String {
    match status.paused_until {
        Some(end) => {
            let left = wording::left(end - history::now());
            t_with("state_paused_for", &[("left", &left)])
        }
        None => t("state_paused").to_string(),
    }
}
