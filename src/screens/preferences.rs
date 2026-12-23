//! The Preferences page: the categories of the Colony kit, then the history,
//! the privacy and the shortcuts.

use crate::app::{self, App, Edit, Message, Turn, keys_label};
use crate::desktop::shortcuts::{Desktop, Shortcut};
use crate::engine::Settings;
use crate::engine::control::{Request, Windows};
use crate::engine::history::{MOST_PINNED_BYTES, MOST_PINS};
use crate::engine::programs::{Program, Programs};
use crate::engine::service::State as Service;
use crate::i18n::{t, t_with};
use crate::logging::Log;
use crate::preferences::Language;
use crate::ui::Look;
use crate::ui::controls::{
    SWITCH_SIDE, bold, choice, danger, outline, removable, sample, scroll, switch, words,
};
use crate::ui::look::Ink;
use crate::ui::reach::Reach;
use crate::{NAME, wording};
use colony_ui::Typography;
use colony_ui::widgets::{self, ABOUT_CATEGORY, PreferencesView, STANDARD_CATEGORIES};
use iced::alignment::Vertical;
use iced::widget::{Column, Row, column, container, row, space};
use iced::{Element, Length, Padding};

/// The scrollable part, for the keyboard.
pub const PAGE: &str = "page";

/// The shortcuts, as pairs of string keys: what to press, what happens.
const KEYS: [(&str, &str); 33] = [
    ("keys_letters", "keys_letters_do"),
    ("keys_filters", "keys_filters_do"),
    ("keys_move", "keys_move_do"),
    ("keys_ends", "keys_ends_do"),
    ("keys_enter", "keys_enter_do"),
    ("keys_paste", "keys_paste_do"),
    ("keys_plain", "keys_plain_do"),
    ("keys_lift", "keys_lift_do"),
    ("keys_lift_one", "keys_lift_one_do"),
    ("keys_joint", "keys_joint_do"),
    ("keys_next", "keys_next_do"),
    ("keys_digit", "keys_digit_do"),
    ("keys_alt_digit", "keys_alt_digit_do"),
    ("keys_verbatim", "keys_verbatim_do"),
    ("keys_closer", "keys_closer_do"),
    ("keys_zoom", "keys_zoom_do"),
    ("keys_edit", "keys_edit_do"),
    ("keys_save", "keys_save_do"),
    ("keys_open", "keys_open_do"),
    ("keys_read", "keys_read_do"),
    ("keys_annotate", "keys_annotate_do"),
    ("keys_send", "keys_send_do"),
    ("keys_show", "keys_show_do"),
    ("keys_pin", "keys_pin_do"),
    ("keys_move_pin", "keys_move_pin_do"),
    ("keys_name", "keys_name_do"),
    ("keys_delete", "keys_delete_do"),
    ("keys_undo", "keys_undo_do"),
    ("keys_forget", "keys_forget_do"),
    ("keys_word", "keys_word_do"),
    ("keys_tab", "keys_tab_do"),
    ("keys_preferences", "keys_preferences_do"),
    ("keys_escape", "keys_escape_do"),
];

/// A setting and its control stay close to each other on a wide screen, and all
/// of the page is in the middle.
const WIDEST: f32 = 1100.0;

const HOURS: [u32; 4] = [1, 24, 7 * 24, 30 * 24];
const ITEMS: [u32; 5] = [50, 100, 200, 500, 1000];
const ITEM_MEGABYTES: [u32; 4] = [5, 20, 50, 100];
const TOTAL_MEGABYTES: [u32; 4] = [100, 200, 500, 1000];

pub fn view(app: &App, width: f32, margin: f32) -> Element<'_, Message> {
    // The page has the sizes of the kit, whatever the screen.
    let look = Look::current(0.0);
    let typo = Typography {
        bold: look.typo.bold,
        ..Typography::current()
    };
    let kit = PreferencesView::new(
        typo,
        &app.prefs.standard,
        &app.page.expanded,
        |change| Message::Edit(Edit::Standard(change)),
        section_message,
    );
    let page_ink = look.on(look.ground);
    let page = Page {
        app,
        typo,
        look,
        ink: page_ink,
        is_narrow: width < 760.0 * look.typo.scale,
    };
    let content: Element<'_, Message> = match app.page.category {
        0 => kit
            .general()
            .push(page.startup())
            .push(page.language())
            .into(),
        1 => kit.appearance().into(),
        2 => kit.accessibility().into(),
        app::HISTORY => page.history(),
        app::PRIVACY => page.privacy(),
        app::SHORTCUTS => page.shortcuts(),
        _ => page.about(),
    };
    let own = [
        "preferences_cat_history",
        "preferences_cat_privacy",
        "preferences_cat_shortcuts",
        ABOUT_CATEGORY,
    ];
    let labels: Vec<&'static str> = STANDARD_CATEGORIES.into_iter().chain(own).map(t).collect();
    let select = |index| Message::Edit(Edit::Category(index));

    let content = container(Reach::new(content, &look)).padding(Padding {
        top: 0.0,
        right: 14.0,
        bottom: 24.0,
        // For what a switch has around its words.
        left: SWITCH_SIDE,
    });
    let content = scroll(&look, content).id(PAGE).height(Length::Fill);
    // One way out, which says its key.
    let head = row![
        bold(&look, t("settings_title"), 22.0, page_ink.text).width(Length::Fill),
        outline(&look, t("back_to_cards"), Some(Message::TogglePreferences)),
    ]
    .align_y(Vertical::Center);
    let body: Element<'_, Message> = if width < 640.0 * look.typo.scale {
        let categories = labels.iter().enumerate().map(|(index, label)| {
            choice(&look, label, index == app.page.category, select(index)).into()
        });
        column![Row::with_children(categories).spacing(4).wrap(), content]
            .spacing(12)
            .into()
    } else {
        let categories = widgets::category_list(&typo, labels, app.page.category, select);
        row![Reach::new(categories, &look), content].into()
    };
    let page = column![head, body].spacing(14).max_width(look.px(WIDEST));
    container(page)
        .center_x(Length::Fill)
        .padding(Padding::from([0.0, margin]))
        .into()
}

fn section_message(key: &'static str) -> Message {
    Message::Edit(Edit::Section(key))
}

struct Page<'a> {
    app: &'a App,
    typo: Typography,
    look: Look,
    ink: Ink,
    is_narrow: bool,
}

impl<'a> Page<'a> {
    fn section(
        &self,
        key: &'static str,
        title: &str,
        content: Column<'a, Message>,
    ) -> Element<'a, Message> {
        widgets::collapsible_section(
            &self.typo,
            t(title),
            self.app.page.expanded.contains(key),
            section_message(key),
            content.into(),
        )
    }

    fn heading(&self, title: &str, description: &str) -> Column<'a, Message> {
        widgets::category_heading(&self.typo, t(title), t(description)).spacing(16)
    }

    fn title(&self, text: impl Into<String>) -> Element<'a, Message> {
        words(&self.look, text, 13.0, self.ink.text).into()
    }

    fn say(&self, text: impl Into<String>) -> Element<'a, Message> {
        words(&self.look, text, 12.0, self.ink.muted).into()
    }

    fn warn(&self, text: impl Into<String>) -> Element<'a, Message> {
        words(&self.look, text, 12.0, self.look.warning).into()
    }

    /// A setting with its control on the right, or under it in a narrow
    /// window.
    fn setting(
        &self,
        title: &str,
        description: &str,
        control: impl Into<Element<'a, Message>>,
    ) -> Element<'a, Message> {
        self.setting_with(title, t(description).to_string(), control)
    }

    /// The same, with a sentence that is worked out.
    fn setting_with(
        &self,
        title: &str,
        description: String,
        control: impl Into<Element<'a, Message>>,
    ) -> Element<'a, Message> {
        let about = column![self.title(t(title)), self.say(description)].spacing(3);
        if self.is_narrow {
            column![about, control.into()].spacing(8).into()
        } else {
            row![about.width(Length::Fill), control.into()]
                .spacing(20)
                .align_y(Vertical::Center)
                .into()
        }
    }

    /// Lines for a terminal or a file, with a button that copies them.
    fn sample(&self, lines: String) -> Element<'a, Message> {
        let is_copied = self.app.copied.as_deref() == Some(&lines);
        let label = t(if is_copied { "copied" } else { "copy" });
        sample(&self.look, &lines, label, Message::Copy(lines.clone())).into()
    }

    fn startup(&self) -> Element<'a, Message> {
        let app = self.app;
        let look = &self.look;
        let line = |key: &str| {
            let words = match app.desktop.file() {
                Some(file) => t_with(&format!("{key}_line"), &[("file", file)]),
                None => t(&format!("{key}_command")).to_string(),
            };
            column![self.say(words), self.sample(app.start_line())].spacing(8)
        };
        let content = match app.service {
            Some(Service::Unsupported) | None => line("step_start"),
            Some(service) => {
                let starts = match app.turn {
                    Some(turn) => turn == Turn::On,
                    None => service != Service::Missing,
                };
                let change = Message::Edit(Edit::StartWithSession(!starts));
                let change = app.turn.is_none().then_some(change);
                let about = t_with("startup_session_desc", &[("name", NAME)]);
                let once = service == Service::ActiveOnce;
                Column::new()
                    .push(switch(look, t("startup_session"), &about, starts, change))
                    .push(once.then(|| line("startup_once")))
                    .spacing(8)
            }
        };
        // The line at the top of the band says the rest.
        let why = app
            .not_offered
            .then(|| self.warn(t_with("stop_not_offered", &[("name", NAME)])));
        self.section("startup", "preferences_section_startup", content.push(why))
    }

    fn language(&self) -> Element<'a, Message> {
        let options = Language::ALL.map(|choice| (choice, t(choice.label_key()).to_string()));
        let chosen = &self.app.prefs.language;
        let list = widgets::dropdown(&self.typo, options, chosen, |language| {
            Message::Edit(Edit::Language(language))
        });
        let content = column![
            widgets::section_description(&self.typo, t("preferences_language_desc")),
            self.setting(
                "preferences_language",
                "preferences_language_auto_desc",
                list
            ),
        ];
        self.section("language", "preferences_section_language", content)
    }

    /// How long and how much is kept.
    fn history(&self) -> Element<'a, Message> {
        let app = self.app;
        let settings = &app.prefs.history;
        let megabytes = |number: u32| wording::size(u64::from(number) * 1_000_000);
        let limit = |title: &str,
                     choices: &[u32],
                     read: fn(&Settings) -> u32,
                     label: &dyn Fn(u32) -> String,
                     change: fn(&mut Settings, u32)| {
            let current = read(settings);
            // One written by hand in the file is shown too.
            let mut choices = choices.to_vec();
            if !choices.contains(&current) {
                choices.push(current);
                choices.sort_unstable();
            }
            let options = choices.into_iter().map(|choice| (choice, label(choice)));
            let settings = settings.clone();
            let list = widgets::dropdown(&self.typo, options, &current, move |choice| {
                let mut settings = settings.clone();
                change(&mut settings, choice);
                Message::Edit(Edit::Limits(settings))
            });
            // The question is under what was changed.
            let question = app
                .page
                .lowered
                .as_ref()
                .filter(|lowered| read(&lowered.settings) != current)
                .map(|lowered| {
                    self.question(
                        wording::cards("history_lowered", lowered.cards),
                        &wording::cards("delete_cards", lowered.cards),
                        Edit::AcceptLimits,
                        Edit::RefuseLimits,
                    )
                });
            Column::new()
                .push(self.setting(title, &format!("{title}_desc"), list))
                .push(question)
                .spacing(8)
        };

        let mut page = self
            .heading("preferences_cat_history", "history_desc")
            .push(limit(
                "history_hours",
                &HOURS,
                |settings| settings.hours,
                &wording::duration,
                |settings, hours| settings.hours = hours,
            ))
            .push(limit(
                "history_picture_hours",
                &HOURS,
                |settings| settings.picture_hours,
                &wording::duration,
                |settings, hours| settings.picture_hours = hours,
            ))
            .push(limit(
                "history_file_hours",
                &HOURS,
                |settings| settings.file_hours,
                &wording::duration,
                |settings, hours| settings.file_hours = hours,
            ))
            .push(limit(
                "history_items",
                &ITEMS,
                |settings| settings.items,
                &|items| items.to_string(),
                |settings, items| settings.items = items,
            ))
            .push(limit(
                "history_item_size",
                &ITEM_MEGABYTES,
                |settings| settings.item_megabytes,
                &megabytes,
                |settings, size| settings.item_megabytes = size,
            ))
            .push(limit(
                "history_total_size",
                &TOTAL_MEGABYTES,
                |settings| settings.total_megabytes,
                &megabytes,
                |settings, size| settings.total_megabytes = size,
            ));
        let is_in_memory = settings.memory_only;
        page = page.push(
            column![
                switch(
                    &self.look,
                    t("history_memory"),
                    t("history_memory_desc"),
                    is_in_memory,
                    Some(Message::Edit(Edit::MemoryOnly(!is_in_memory)))
                ),
                self.say(t("history_memory_old")),
            ]
            .spacing(3),
        );
        if let Some(space) = &app.page.space {
            page = page.push(self.say(t_with(
                if space.is_in_memory {
                    "history_space_in_memory"
                } else {
                    "history_space"
                },
                &[
                    ("history", &wording::size(space.history)),
                    ("pins", &wording::size(space.pins)),
                    ("count", &space.pin_count.to_string()),
                    ("most", &MOST_PINS.to_string()),
                    ("room", &wording::size(MOST_PINNED_BYTES)),
                ],
            )));
        }
        page.into()
    }

    /// A choice that cannot be undone waits for a yes.
    fn question(
        &self,
        words: String,
        yes: &str,
        accept: Edit,
        refuse: Edit,
    ) -> Element<'a, Message> {
        let look = &self.look;
        let answers = row![
            danger(look, yes, Message::Edit(accept)),
            outline(look, t("cancel"), Some(Message::Edit(refuse))),
        ]
        .spacing(10);
        let words = self.warn(words);
        if self.is_narrow {
            column![words, answers].spacing(8).into()
        } else {
            row![container(words).width(Length::Fill), answers]
                .spacing(20)
                .align_y(Vertical::Center)
                .into()
        }
    }

    fn privacy(&self) -> Element<'a, Message> {
        let app = self.app;
        let look = &self.look;
        let status = app.status();
        let clears = app.prefs.history.clear_on_lock;
        let lock_unknown = status.is_some_and(|status| status.lock_unknown);

        let ask =
            |label: &str, request| outline(look, t(label), status.map(|_| Message::Ask(request)));
        let is_paused = status.is_some_and(|status| status.paused);
        let pause: Element<'a, Message> = if is_paused {
            ask("resume", Request::Resume).into()
        } else {
            row![
                ask("pause_minutes", Request::PauseFor(600)),
                ask("pause_hour", Request::PauseFor(3600)),
                ask("pause_open", Request::Pause),
            ]
            .spacing(8)
            .wrap()
            .vertical_spacing(8)
            .into()
        };
        let pause_words = match status {
            Some(status) if status.paused => app::paused(status),
            Some(_) => t("privacy_pause_desc").to_string(),
            None => t("privacy_stopped").to_string(),
        };
        let skips = status.is_some_and(|status| status.skips);
        let skip: Element<'a, Message> = if skips {
            ask("cancel", Request::Resume).into()
        } else {
            let skip = status.filter(|status| !status.paused);
            let skip = skip.map(|_| Message::Ask(Request::Skip));
            outline(look, t("skip"), skip).into()
        };
        let skip_words = if skips {
            "state_skips"
        } else {
            "privacy_skip_desc"
        };

        let forget = self.setting(
            "privacy_forget",
            "privacy_forget_desc",
            outline(
                look,
                t("forget_choose"),
                (!app.shows_steps()).then_some(Message::AskToForget),
            ),
        );
        let loose = app.deck.loose();
        let clear: Element<'a, Message> = if app.page.clears {
            self.question(
                wording::cards("privacy_clear_sure", loose),
                &wording::cards("delete_cards", loose),
                Edit::AcceptClear,
                Edit::RefuseClear,
            )
        } else {
            let clear = (loose > 0).then_some(Message::Edit(Edit::Clear));
            self.setting(
                "privacy_clear",
                "privacy_clear_desc",
                outline(look, t("clear"), clear),
            )
        };
        let paragraph =
            |title: &str, text: String| column![self.title(t(title)), self.say(text)].spacing(3);

        self.heading("preferences_cat_privacy", "privacy_desc")
            .push(
                column![switch(
                    look,
                    t("privacy_lock"),
                    t("privacy_lock_desc"),
                    clears,
                    Some(Message::Edit(Edit::ClearOnLock(!clears)))
                )]
                .push(lock_unknown.then(|| self.warn(t("state_lock_unknown"))))
                .spacing(3),
            )
            .push(self.setting_with("privacy_pause", pause_words, pause))
            .push(self.setting("privacy_skip", skip_words, skip))
            .push(self.programs())
            .push(forget)
            .push(clear)
            .push(paragraph(
                "step_secrets",
                t_with("privacy_secrets", &[("name", NAME), ("skip", t("skip"))]),
            ))
            .push(paragraph(
                "privacy_return",
                t_with("privacy_return_desc", &[("name", NAME)]),
            ))
            .push(paragraph(
                "privacy_taken_back",
                t_with("privacy_taken_back_desc", &[("name", NAME)]),
            ))
            .push(paragraph(
                "privacy_formats",
                t_with("privacy_formats_desc", &[("name", NAME)]),
            ))
            .push(paragraph(
                "privacy_page",
                t_with("privacy_page_desc", &[("name", NAME)]),
            ))
            .push(paragraph(
                "privacy_disk",
                t_with("privacy_disk_desc", &[("name", NAME)]),
            ))
            .into()
    }

    /// The programs whose copies are not read, then those that can be added: the
    /// installed password managers, and whatever has a window now.
    fn programs(&self) -> Element<'a, Message> {
        let look = &self.look;
        let nothing = Programs::default();
        let programs = self.app.page.programs.as_ref();
        // The daemon does not always have the variables of the desktop.
        let windows = match self.app.status().and_then(|status| status.windows) {
            Some(windows) => Some(windows),
            None => programs.map(|programs| programs.windows),
        };
        let programs = programs.unwrap_or(&nothing);
        let list = &self.app.prefs.history.never_kept;
        let known = || {
            let programs_known = programs.listed.iter().chain(&programs.suggested);
            programs_known.chain(&programs.open)
        };
        let chosen = list.iter().map(|class| {
            let program = known().find(|program| program.has(class));
            let name = program.map_or(class.as_str(), |program| &program.name);
            removable(look, name, Message::Edit(Edit::Include(class.clone()))).into()
        });
        let add = |lead: &str, programs: Vec<&Program>| {
            let buttons = programs.iter().map(|program| {
                let add = Message::Edit(Edit::Exclude(program.class.clone()));
                outline(look, &program.name, Some(add)).into()
            });
            (!programs.is_empty()).then(|| {
                let lead = container(self.say(t(lead))).center_y(look.px(28.0));
                let all = std::iter::once(lead.into()).chain(buttons);
                Row::with_children(all)
                    .spacing(8)
                    .wrap()
                    .vertical_spacing(8)
            })
        };
        let free = |program: &&Program| !program.is_on(list);
        let suggested: Vec<_> = programs.suggested.iter().filter(free).collect();
        let mut open: Vec<_> = programs.open.iter().filter(free).collect();
        open.retain(|program| !suggested.iter().any(|it| it.has(&program.class)));

        let about = column![
            self.title(t("privacy_programs")),
            self.say(t("privacy_programs_desc")),
        ];
        let mut content = column![about.spacing(3)].spacing(8);
        let warning = match windows {
            Some(Windows::NotHere) => Some("privacy_programs_unknown"),
            Some(Windows::NoAnswer) => Some("privacy_programs_no_answer"),
            Some(Windows::Known) | None => None,
        };
        content = content.push(warning.map(|key| self.warn(t(key))));
        content
            .push((!list.is_empty()).then(|| {
                Row::with_children(chosen)
                    .spacing(8)
                    .wrap()
                    .vertical_spacing(8)
            }))
            .push(add("programs_installed", suggested))
            .push(add("programs_open", open))
            .into()
    }

    fn shortcuts(&self) -> Element<'a, Message> {
        let app = self.app;
        let look = &self.look;
        let bind = |title: &str, shortcut| {
            let keys = keys_label(shortcut);
            let words = match app.desktop.file() {
                Some(file) if shortcut == Shortcut::Toggle => {
                    t_with("shortcut_line", &[("keys", &keys), ("file", file)])
                }
                Some(_) => t_with("shortcut_line_too", &[("keys", &keys)]),
                None => t_with("shortcut_command", &[("keys", &keys)]),
            };
            column![
                self.title(t(title)),
                self.say(words),
                self.sample(app.line_for(shortcut)),
            ]
            .spacing(6)
        };
        // Without a window below, nothing can be pasted for the moment.
        let is_hyprland =
            app.can_paste || matches!(app.desktop, Desktop::HyprlandLua | Desktop::HyprlandConf);
        let pastes = app.prefs.enter_pastes;
        let enter = is_hyprland.then(|| {
            switch(
                look,
                t("shortcut_enter"),
                &t_with("shortcut_enter_desc", &[("name", NAME)]),
                pastes,
                Some(Message::Edit(Edit::EnterPastes(!pastes))),
            )
        });
        let mut page = self
            .heading("preferences_cat_shortcuts", "shortcuts_desc")
            .push(bind("shortcut_open", Shortcut::Toggle))
            .push(enter);
        let pile = |words: &str, shortcut| {
            let words = t_with(words, &[("keys", &keys_label(shortcut))]);
            column![self.say(words), self.sample(app.line_for(shortcut))].spacing(6)
        };
        let elsewhere = (!app.can_paste).then(|| self.say(t("shortcut_pile_elsewhere")));
        page = page.push(
            column![
                self.title(t("shortcut_pile")),
                self.say(t("shortcut_pile_desc")),
            ]
            .push(elsewhere)
            .push(pile("shortcut_collect", Shortcut::Collect))
            .push(pile("shortcut_next", Shortcut::Next))
            .spacing(8),
        );
        page = page
            .push(bind("shortcut_skip", Shortcut::Skip))
            .push(bind("shortcut_pause", Shortcut::Pause));
        if let Some(rule) = app.desktop.hide_from_sharing() {
            page = page.push(
                column![
                    self.title(t("shortcut_sharing")),
                    self.say(t("shortcut_sharing_desc")),
                    self.sample(rule),
                ]
                .spacing(6),
            );
        }
        let lines = KEYS
            .iter()
            .filter(|(keys, _)| *keys != "keys_paste" || app.can_paste)
            .map(|(keys, action)| {
                let action = match *keys {
                    "keys_enter" if app.enter_pastes() => "keys_enter_pastes",
                    "keys_paste" if app.enter_pastes() => "keys_paste_copies",
                    "keys_plain" if app.enter_pastes() => "keys_plain_pastes",
                    _ => action,
                };
                row![
                    words(look, t(keys), 13.0, self.ink.text).width(210.0 * self.typo.scale),
                    words(look, t(action), 13.0, self.ink.muted).width(Length::Fill),
                ]
                .spacing(10)
                .into()
            });
        page.push(self.title(t("shortcut_keys")))
            .push(Column::with_children(lines).spacing(8))
            .into()
    }

    fn about(&self) -> Element<'a, Message> {
        let line = |value: String| words(&self.look, value, 13.0, self.ink.text);
        let path_line = |key, path: Option<String>| {
            let path = path.unwrap_or_else(|| t("preferences_about_no_folder").to_string());
            line(t_with(key, &[("path", &path)]))
        };
        let shown = |path: std::path::PathBuf| path.display().to_string();
        let data = colony_ui::paths::locate::data_dir(NAME).ok();
        self.heading(ABOUT_CATEGORY, "preferences_about_desc")
            .push(
                column![
                    line(t_with(
                        "preferences_about_version",
                        &[("version", env!("CARGO_PKG_VERSION"))],
                    )),
                    line(t("preferences_about_license").to_string()),
                    line(t_with(
                        "preferences_about_source",
                        &[("url", env!("CARGO_PKG_REPOSITORY"))],
                    )),
                    space().height(4),
                    path_line(
                        "preferences_about_file",
                        self.app
                            .prefs_path
                            .as_deref()
                            .map(|path| path.display().to_string()),
                    ),
                    path_line("preferences_about_data", data.map(shown)),
                    path_line("preferences_about_log", Log::Window.path().map(shown)),
                ]
                .spacing(8),
            )
            .into()
    }
}
