//! The line above the cards: the name, the search, and what there is to know.

use crate::NAME;
use crate::app::{App, Message, Notice, Tone};
use crate::i18n::{t, t_with};
use crate::ui::Look;
use crate::ui::controls::{bold, cross, name, pill, words};
use crate::ui::fit::{fit, measure};
use crate::ui::plan::{self, MARGIN};
use iced::alignment::Vertical;
use iced::widget::{Row, column, container, row, space, text};
use iced::{Element, Length, Padding};

/// Where the line ends, from the top of the band in the design.
pub const BOTTOM: f32 = 49.0;
const TOP: f32 = 19.0;
const HEIGHT: f32 = BOTTOM - TOP;
const SEARCH: f32 = 16.0;
const STATE: f32 = 13.0;
/// On both sides of the line after the name. The name takes some of the first one
/// for its background.
const AFTER_NAME: f32 = 17.0;
const GAP: f32 = 26.0;
/// The least that a search needs, with its button and its count.
const NARROWEST_SEARCH: f32 = 230.0;

pub struct Header {
    notice: Notice,
    margin: f32,
    /// What the search can take.
    search: f32,
    /// What the state line can take.
    state: f32,
    is_below: bool,
    second_line: f32,
}

impl Header {
    pub fn new(app: &App, look: &Look, width: f32) -> Self {
        let mut notice = app.state_line();
        let is_hint = notice.tone == Tone::Quiet && app.notice.is_none();
        if is_hint && !app.page.open && width < look.px(plan::NARROW) {
            notice = app.why_absent().unwrap_or(notice);
        }
        let margin = look.px(MARGIN).min(width * 0.05);
        let room = width - 2.0 * margin;
        let long = |content: &str, font, size| {
            measure(content, font, look.size(size), f32::INFINITY).width
        };
        // The name, its gear, and the line after it.
        let name = long(NAME, look.typo.bold, 18.0) + look.px(28.0 + AFTER_NAME + GAP);
        let button = notice.action.as_ref().map_or(0.0, |(label, _)| {
            long(t(label), look.typo.bold, 12.0) + look.px(32.0 + 12.0)
        });
        let state = long(&notice.words, look.typo.regular, STATE) + button + look.px(20.0);
        let rest = (room - name).max(1.0);
        let least = if app.page.open {
            0.0
        } else {
            look.px(NARROWEST_SEARCH)
        };

        let is_below = rest - state < least;
        // A hint that does not fit is left out. The rest is always said.
        if is_below && notice.tone == Tone::Quiet && app.notice.is_none() {
            notice.words.clear();
            notice.action = None;
            return Self {
                notice,
                margin,
                search: rest,
                state: 0.0,
                is_below: false,
                second_line: 0.0,
            };
        }
        let state_room = if is_below { room } else { state };
        let lines = if is_below {
            let words = measure(
                &notice.words,
                look.typo.regular,
                look.size(STATE),
                (room - button).max(1.0),
            );
            words.height.max(look.px(28.0)) + look.px(6.0)
        } else {
            0.0
        };
        Self {
            notice,
            margin,
            search: if is_below { rest } else { rest - state },
            state: state_room,
            is_below,
            second_line: lines,
        }
    }

    /// How much higher the band is for a sentence that needs a line of its own.
    pub fn second_line(&self) -> f32 {
        self.second_line
    }

    /// The space on both sides of the band.
    pub fn margin(&self) -> f32 {
        self.margin
    }

    pub fn view<'a>(&self, app: &'a App, look: &Look) -> Element<'a, Message> {
        let line = |color| {
            container(space())
                .width(look.px(2.0))
                .height(look.px(22.0))
                .style(move |_theme| container::Style {
                    background: Some(iced::Background::Color(color)),
                    ..container::Style::default()
                })
        };
        let mut first = row![
            name(look, NAME, app.page.open, Message::TogglePreferences),
            space().width(look.px(AFTER_NAME)),
        ]
        .align_y(Vertical::Center)
        .height(look.px(HEIGHT));
        if !app.page.open {
            let search = container(self.search(app, look))
                .width(Length::Fill)
                .clip(true);
            first = first.push(line(look.line)).push(search);
        } else {
            first = first.push(space().width(Length::Fill));
        }
        let state = self.state_view(app, look);
        let header = if self.is_below {
            column![first, state]
        } else {
            column![first.push(state)]
        };
        container(header.spacing(look.px(4.0)))
            .padding(Padding {
                top: look.px(TOP),
                right: self.margin,
                bottom: 0.0,
                left: self.margin,
            })
            .height(look.px(BOTTOM) + self.second_line)
            .into()
    }

    /// What was typed, with the mark where the next letter goes. There is no
    /// field to click in: every letter comes here.
    fn search<'a>(&self, app: &'a App, look: &Look) -> Element<'a, Message> {
        let ink = look.on(look.ground);
        let is_listening = app.status().is_some_and(|status| !status.paused);
        let color = if app.is_editing() {
            // The letters go to the text.
            look.line
        } else if is_listening || app.daemon.is_none() {
            look.accent
        } else {
            ink.faint
        };
        let caret = container(space())
            .width(look.px(2.5))
            .height(look.px(21.0))
            .style(move |_theme| container::Style {
                background: Some(color.into()),
                ..container::Style::default()
            });
        let query = app.deck.typed();
        let gap = look.px(GAP);
        let content: Row<'a, Message> = if app.shows_steps() {
            // Letters do nothing here, so there is no mark for them.
            let title = if app.cannot_work_here() {
                "search_not_here"
            } else {
                "search_steps"
            };
            let title = fit(
                t(title),
                look.typo.regular,
                look.size(SEARCH),
                self.search - gap,
                1,
            );
            row![words(look, title, SEARCH, ink.muted).wrapping(text::Wrapping::None)]
        } else if query.is_empty() {
            let room = self.search - gap - look.px(10.0);
            let (font, size) = (look.typo.regular, look.size(SEARCH));
            let hint = if app.verbatim {
                "search_verbatim"
            } else if measure(t("search_hint"), font, size, f32::INFINITY).width <= room {
                "search_hint"
            } else {
                "search_hint_short"
            };
            let hint = fit(t(hint), font, size, room, 1);
            row![
                caret,
                words(look, hint, SEARCH, ink.faint).wrapping(text::Wrapping::None)
            ]
            .spacing(look.px(6.0))
        } else {
            let count = app.deck.found().len();
            let count = match count {
                _ if app.deck.is_waiting() || app.deck.cannot_search() => String::new(),
                0 => t("search_none").to_string(),
                1 => t("search_one").to_string(),
                _ => t_with("search_many", &[("count", &count.to_string())]),
            };
            let taken = measure(&count, look.typo.regular, look.size(12.0), f32::INFINITY).width;
            let room = self.search - gap - taken - look.px(22.0 + 40.0);
            let shown = end_of(query, look, room);
            row![
                bold(look, shown, SEARCH, ink.text).wrapping(text::Wrapping::None),
                caret,
                space().width(look.px(8.0)),
                cross(look, Message::ClearSearch),
                words(look, count, 12.0, ink.faint).wrapping(text::Wrapping::None),
            ]
            .spacing(look.px(4.0))
        };
        container(content.align_y(Vertical::Center))
            .padding(Padding::ZERO.left(gap))
            .into()
    }

    fn state_view<'a>(&self, app: &App, look: &Look) -> Element<'a, Message> {
        let ink = look.on(look.ground);
        let color = match self.notice.tone {
            Tone::Quiet if app.notice.is_some() => ink.muted,
            Tone::Quiet => ink.faint,
            Tone::Warning => look.warning,
            Tone::Error => look.error,
        };
        let wrapping = if self.is_below {
            text::Wrapping::WordOrGlyph
        } else {
            text::Wrapping::None
        };
        let button = self
            .notice
            .action
            .as_ref()
            .map(|(label, message)| pill(look, t(label), Some(message.clone())));
        let words = words(look, self.notice.words.clone(), STATE, color).wrapping(wrapping);
        let words = if self.is_below && button.is_some() {
            container(words).width(Length::Fill)
        } else {
            container(words)
        };
        let line = row![words]
            .push(button)
            .spacing(look.px(12.0))
            .align_y(Vertical::Center);
        container(line).max_width(self.state).into()
    }
}

/// The end of a search that is too long for its place: what is typed now.
fn end_of(query: &str, look: &Look, room: f32) -> String {
    let is_short = |text: &str| {
        let size = look.size(SEARCH);
        measure(text, look.typo.bold, size, f32::INFINITY).width <= room
    };
    if is_short(query) {
        return query.to_string();
    }
    let starts: Vec<usize> = query.char_indices().map(|(at, _)| at).collect();
    let from = |at: usize| format!("…{}", &query[at..]);
    let first = starts.partition_point(|at| !is_short(&from(*at)));
    from(starts[first.min(starts.len() - 1)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::demo::with_globals;

    #[test]
    fn a_long_search_shows_its_end() {
        with_globals(|| {
            let look = Look::current(560.0);
            assert_eq!(end_of("forêt", &look, 200.0), "forêt");
            let long = "un très long texte, collé dans la recherche";
            let shown = end_of(long, &look, 200.0);
            assert!(shown.starts_with('…') && shown.ends_with("recherche"));
            assert!(shown.chars().count() > 12, "{shown}");
            assert_eq!(end_of("é", &look, 0.0), "…é");
        });
    }
}
