//! Preferences: what is open on the page, and what each control changes.

use super::{App, Message, Tone, Turn, errands};
use crate::engine::control::Request;
use crate::engine::history::{self, Space};
use crate::engine::programs::Programs;
use crate::engine::{Card, Settings};
use crate::i18n::{self, t, t_with};
use crate::preferences::{self, Language};
use crate::{screens, wording};
use colony_ui::preferences::Change;
use iced::Task;
use iced::widget::operation::{self, RelativeOffset};
use std::collections::HashSet;

/// The place of a category in the list.
pub const HISTORY: usize = 3;
pub const PRIVACY: usize = 4;
pub const SHORTCUTS: usize = 5;

#[derive(Debug)]
pub struct Page {
    pub open: bool,
    pub category: usize,
    /// The open sections, by key.
    pub expanded: HashSet<String>,
    /// Lower limits, which wait for a yes.
    pub lowered: Option<Lowered>,
    /// Clearing the history waits for a yes.
    pub clears: bool,
    pub space: Option<Space>,
    /// What can be added to the list of the programs that are never kept. `None`
    /// before anyone has looked.
    pub programs: Option<Programs>,
}

impl Default for Page {
    fn default() -> Self {
        Self {
            open: false,
            category: 0,
            // General would be empty without them.
            expanded: ["startup", "language"].map(str::to_string).into(),
            lowered: None,
            clears: false,
            space: None,
            programs: None,
        }
    }
}

/// Limits that delete cards at once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lowered {
    pub settings: Settings,
    pub cards: usize,
}

#[derive(Debug, Clone)]
pub enum Edit {
    Category(usize),
    Section(&'static str),
    Standard(Change),
    Language(Language),
    EnterPastes(bool),
    /// New limits. The ones that delete cards ask first.
    Limits(Settings),
    AcceptLimits,
    RefuseLimits,
    ClearOnLock(bool),
    MemoryOnly(bool),
    /// The windows of this class are those of a program that is never kept.
    Exclude(String),
    Include(String),
    StartWithSession(bool),
    Clear,
    AcceptClear,
    RefuseClear,
}

impl App {
    pub(super) fn toggle_page(&mut self) -> Task<Message> {
        self.notice = None;
        let was_open = self.page.open;
        let category = if was_open { 0 } else { self.page.category };
        self.page = Page {
            open: !was_open,
            category,
            ..Page::default()
        };
        if was_open {
            return Task::none();
        }
        Task::batch([
            errands::look_at_service(),
            errands::look_at_programs(self.prefs.history.never_kept.clone()),
            self.measure(),
        ])
    }

    pub(super) fn measure(&self) -> Task<Message> {
        self.places.as_ref().map_or(Task::none(), errands::measure)
    }

    pub(super) fn edit(&mut self, edit: Edit) -> Task<Message> {
        self.notice = None;
        match edit {
            Edit::Category(category) => {
                self.page.category = category;
                self.page.lowered = None;
                self.page.clears = false;
                return operation::snap_to(screens::PAGE, RelativeOffset::START);
            }
            Edit::Section(key) => {
                if !self.page.expanded.remove(key) {
                    self.page.expanded.insert(key.to_string());
                }
            }
            Edit::Standard(change) => {
                self.prefs.standard.update(change);
                self.save(|prefs, new| prefs.standard = new.standard.clone());
                if matches!(change, Change::Theme { .. }) && self.notice.is_none() {
                    self.say(Tone::Quiet, t("theme_applied").to_string());
                }
            }
            Edit::Language(language) => {
                self.prefs.language = language;
                i18n::set_locale(language.locale());
                self.save(|prefs, new| prefs.language = new.language);
            }
            Edit::EnterPastes(enter_pastes) => {
                self.prefs.enter_pastes = enter_pastes;
                self.save(|prefs, new| prefs.enter_pastes = new.enter_pastes);
            }
            Edit::Limits(settings) => {
                let cards = self.deck.over(&settings, history::now());
                if cards > 0 {
                    self.page.lowered = Some(Lowered { settings, cards });
                } else {
                    self.page.lowered = None;
                    return self.change_history(settings);
                }
            }
            Edit::AcceptLimits => {
                if let Some(lowered) = self.page.lowered.take() {
                    return self.change_much(lowered.settings, "working_forget");
                }
            }
            Edit::RefuseLimits => self.page.lowered = None,
            Edit::ClearOnLock(clear_on_lock) => {
                return self.change_history(Settings {
                    clear_on_lock,
                    ..self.prefs.history.clone()
                });
            }
            Edit::MemoryOnly(memory_only) => {
                let settings = Settings {
                    memory_only,
                    ..self.prefs.history.clone()
                };
                let change = self.change_much(settings, "working_move");
                if self.notice.is_none() && self.status().is_none() {
                    self.say(Tone::Quiet, t("memory_later").to_string());
                }
                return change;
            }
            Edit::Exclude(class) => {
                let mut settings = self.prefs.history.clone();
                settings.never_kept.retain(|listed| *listed != class);
                settings.never_kept.push(class);
                return self.change_history(settings);
            }
            Edit::Include(class) => {
                let mut settings = self.prefs.history.clone();
                settings.never_kept.retain(|listed| *listed != class);
                return self.change_history(settings);
            }
            Edit::StartWithSession(true) => return self.start(),
            Edit::StartWithSession(false) => {
                self.turn = Some(Turn::Off);
                return errands::remove_service();
            }
            Edit::Clear => self.page.clears = true,
            Edit::AcceptClear => {
                self.page.clears = false;
                self.working = self.places.is_some().then_some("working_forget");
                return self.places.as_ref().map_or(Task::none(), errands::clear);
            }
            Edit::RefuseClear => self.page.clears = false,
        }
        Task::none()
    }

    /// A choice for which the daemon has much to erase or to move.
    fn change_much(&mut self, settings: Settings, words: &'static str) -> Task<Message> {
        let change = self.change_history(settings);
        if self.notice.is_none() && self.status().is_some() {
            self.working = Some(words);
        }
        change
    }

    /// Saves the choice, then has the daemon read it.
    fn change_history(&mut self, settings: Settings) -> Task<Message> {
        self.prefs.history = settings;
        self.save(|prefs, new| prefs.history = new.history.clone());
        if self.notice.is_some() || !matches!(self.daemon, Some(Ok(_))) {
            // The daemon reads it when it starts.
            return Task::none();
        }
        self.ask(Request::Reload)
    }

    /// Writes one change; there is no Save button. The rest of the file is read
    /// again first, so that a file with a mistake in it is not replaced by the
    /// defaults without a word. A failure is shown, and the change still applies
    /// until the hand closes.
    pub(super) fn save(
        &mut self,
        change: impl FnOnce(&mut preferences::Prefs, &preferences::Prefs),
    ) {
        let Some(path) = &self.prefs_path else {
            return;
        };
        let saved = preferences::load(path)
            .map(|mut prefs| {
                change(&mut prefs, &self.prefs);
                prefs
            })
            .and_then(|prefs| {
                preferences::save(path, &prefs).map_err(|error| wording::unwritten(&error))
            });
        if let Err(error) = saved {
            tracing::warn!("cannot save the preferences: {error}");
            self.say(
                Tone::Error,
                t_with("preferences_save_failed", &[("error", &error)]),
            );
        }
    }
}

impl super::deck::Deck {
    /// How many cards these limits would delete.
    pub fn over(&self, settings: &Settings, now: i64) -> usize {
        let loose: Vec<&Card> = self.loose_cards().collect();
        history::over(&loose, &settings.limits(), now)
    }

    /// The number of cards that are not pinned.
    pub fn loose(&self) -> usize {
        self.loose_cards().count()
    }
}
