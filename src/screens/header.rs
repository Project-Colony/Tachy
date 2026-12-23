//! The line above the cards: the name, the search, and what there is to know.

use crate::NAME;
use crate::app::forget::{Answer, Forgetting, Span};
use crate::app::{App, Message, Notice, Tone};
use crate::i18n::{t, t_with};
use crate::ui::Look;
use crate::ui::controls::{bold, choice, cross, danger, name, outline, pill, without_keys, words};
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

/// Between the buttons of the state line.
const BUTTON_GAP: f32 = 12.0;
/// Buttons that are wanted now, and are nowhere else.
const WANTED: [&str; 5] = [
    "edit_undo",
    "forget_close",
    "pile_stop",
    "pile_paste_next",
    "pile_copy_next",
];

/// How many lines these buttons take.
fn lines_of(buttons: &[f32], room: f32, gap: f32) -> usize {
    let mut lines = 1;
    let mut left = room;
    for width in buttons {
        if *width > left && left < room {
            lines += 1;
            left = room;
        }
        left -= width + gap;
    }
    lines
}

/// The room that the buttons of the state line take.
struct Buttons {
    labels: Vec<&'static str>,
    each: Vec<f32>,
    /// With the space before each one.
    width: f32,
}

impl Buttons {
    fn new(notice: &Notice, look: &Look, label: fn(&'static str) -> &'static str) -> Self {
        let labels: Vec<_> = notice
            .actions
            .iter()
            .map(|(key, _)| label(t(key)))
            .collect();
        let long = |words: &str, font| measure(words, font, look.size(12.0), f32::INFINITY).width;
        let each = labels.iter().enumerate().map(|(place, label)| match place {
            0 => long(label, look.typo.bold) + look.px(32.0),
            _ => long(label, look.typo.regular) + look.px(24.0),
        });
        let each: Vec<f32> = each.collect();
        Self {
            labels,
            width: each.iter().map(|width| width + look.px(BUTTON_GAP)).sum(),
            each,
        }
    }
}

pub struct Header {
    notice: Notice,
    /// The words of its buttons.
    labels: Vec<&'static str>,
    margin: f32,
    /// What the search can take.
    search: f32,
    /// What the state line can take.
    state: f32,
    is_below: bool,
    /// The buttons have lines of their own, under the words.
    has_buttons_below: bool,
    second_line: f32,
    /// The answers of the line that erases the last minutes, when there are any.
    answers: Option<Answers>,
}

/// Beside the name if they fit there, or on lines of their own.
struct Answers {
    labels: Vec<(Answer, &'static str)>,
    holds: Answer,
    has_lead: bool,
    /// How high they are under the name.
    under: f32,
}

/// The margins of an answer, the space after it, and its height.
const ANSWER_SIDE: f32 = 11.0;
const ANSWER_GAP: f32 = 5.0;
const ANSWER: f32 = 27.0;

impl Answers {
    /// `beside` is the room on the line of the name, `whole` that of a line.
    fn new(forgetting: &Forgetting, look: &Look, beside: f32, whole: f32) -> (Self, f32) {
        let (answers, holds) = forgetting.answers();
        let width =
            |words: &str| measure(words, look.typo.regular, look.size(12.0), f32::INFINITY).width;
        let lead = width(t(forgetting.lead())) + look.px(12.0);
        let labelled = |is_short| -> Vec<_> {
            let label = |answer: Answer| (answer, t(label(answer, is_short)));
            answers.iter().copied().map(label).collect()
        };
        let taken = |label: &str| width(label) + look.px(2.0 * ANSWER_SIDE + ANSWER_GAP);
        let all = |labels: &[(Answer, &str)]| labels.iter().map(|(_, it)| taken(it)).sum::<f32>();
        let mut this = Self {
            labels: labelled(false),
            holds,
            has_lead: true,
            under: 0.0,
        };
        let width = all(&this.labels);
        if lead + width <= beside {
            return (this, lead + width);
        }
        this.has_lead = false;
        this.labels = labelled(true);
        let width = all(&this.labels);
        if width <= beside {
            return (this, width);
        }
        let mut lines = 1.0;
        let mut left = whole;
        for (_, label) in &this.labels {
            // The last one of a line has no space after it.
            if taken(label) - look.px(ANSWER_GAP) > left {
                lines += 1.0;
                left = whole;
            }
            left -= taken(label);
        }
        this.under = lines * look.px(ANSWER + ANSWER_GAP);
        (this, 0.0)
    }

    fn view<'a>(&self, look: &Look, lead: &str) -> Element<'a, Message> {
        let ink = look.on(look.ground);
        let answers = self.labels.iter().map(|(answer, label)| {
            choice(look, label, *answer == self.holds, Message::Answer(*answer))
                .height(look.px(ANSWER))
                .padding(Padding::from([0.0, look.px(ANSWER_SIDE)]))
                .into()
        });
        let gap = look.px(ANSWER_GAP);
        let answers = Row::with_children(answers).spacing(gap).wrap();
        let lead = self.has_lead.then(|| {
            words(look, t(lead), 12.0, ink.muted)
                .wrapping(text::Wrapping::None)
                .width(Length::Shrink)
        });
        Row::new()
            .push(lead)
            .push(answers.vertical_spacing(gap))
            .spacing(look.px(12.0))
            .align_y(Vertical::Center)
            .into()
    }
}

fn label(answer: Answer, is_short: bool) -> &'static str {
    match answer {
        Answer::Span(Span::Minutes(5)) => "forget_5",
        Answer::Span(Span::Minutes(15)) => "forget_15",
        Answer::Span(Span::Minutes(_)) => "forget_60",
        Answer::Span(Span::Everything) if is_short => "forget_all_short",
        Answer::Span(Span::Everything) => "forget_all",
        Answer::Pins(false) => "forget_not_pins",
        Answer::Pins(true) => "forget_pins_too",
    }
}

impl Header {
    pub fn new(app: &App, look: &Look, width: f32) -> Self {
        let mut notice = app.state_line();
        // The others say what Enter does with several cards.
        let is_wanted = (notice.actions.first()).is_some_and(|(label, _)| WANTED.contains(label))
            || !app.lifted().is_empty()
            || app.is_reading_text();
        let is_hint = notice.tone == Tone::Quiet && app.notice.is_none() && !is_wanted;
        if is_hint && !app.page.open && width < look.px(plan::NARROW) {
            notice = app.why_absent().unwrap_or(notice);
        }
        let is_hint = is_hint && notice.tone == Tone::Quiet;
        let margin = look.px(MARGIN).min(width * 0.05);
        let room = width - 2.0 * margin;
        let long = |content: &str, font, size| {
            measure(content, font, look.size(size), f32::INFINITY).width
        };
        // The name, its gear, and the line after it.
        let name = long(NAME, look.typo.bold, 18.0) + look.px(28.0 + AFTER_NAME + GAP);
        let mut buttons = Buttons::new(&notice, look, |label| label);
        let state_of = |words: &str, buttons: &Buttons| {
            long(words, look.typo.regular, STATE) + buttons.width + look.px(20.0)
        };
        let rest = (room - name).max(1.0);
        if matches!(notice.actions[..], [("edit_undo", _)]) && !app.page.open {
            // Whoever deletes a password may have copied more of them.
            let more = format!("{} {}", notice.words, t("state_deleted_more"));
            if rest - state_of(&more, &buttons) >= look.px(NARROWEST_SEARCH) {
                notice.words = more;
            }
        }
        let forgetting = app.forgetting.as_ref().filter(|_| !app.page.open);
        let answers =
            forgetting.map(|forgetting| Answers::new(forgetting, look, rest - look.px(GAP), room));
        let under = answers.as_ref().map_or(0.0, |(answers, _)| answers.under);
        let least = match &answers {
            Some((_, width)) => width + look.px(GAP),
            None if app.page.open => 0.0,
            None => look.px(NARROWEST_SEARCH),
        };
        let answers = answers.map(|(answers, _)| answers);

        let mut state = state_of(&notice.words, &buttons);
        if rest - state < least {
            buttons = Buttons::new(&notice, look, without_keys);
            state = state_of(&notice.words, &buttons);
        }
        let is_below = rest - state < least;
        // A hint that does not fit is left out. The rest is always said.
        if is_below && is_hint {
            notice.words.clear();
            notice.actions.clear();
            return Self {
                notice,
                labels: Vec::new(),
                margin,
                search: rest,
                state: 0.0,
                is_below: false,
                has_buttons_below: false,
                second_line: under,
                answers,
            };
        }
        let state_room = if is_below { room } else { state };
        // Several buttons would leave a few letters on each line of the words.
        let has_buttons_below = is_below && buttons.width > room * 0.55;
        let lines = if is_below {
            let beside = if has_buttons_below {
                0.0
            } else {
                buttons.width
            };
            let words = measure(
                &notice.words,
                look.typo.regular,
                look.size(STATE),
                (room - beside).max(1.0),
            );
            let button = look.px(28.0);
            let words = words.height;
            look.px(6.0)
                + if has_buttons_below {
                    let gap = look.px(BUTTON_GAP / 2.0);
                    words + lines_of(&buttons.each, room, gap) as f32 * (button + gap)
                } else {
                    words.max(button)
                }
        } else {
            0.0
        };
        Self {
            notice,
            labels: buttons.labels,
            margin,
            search: if is_below { rest } else { rest - state },
            state: state_room,
            is_below,
            has_buttons_below,
            second_line: lines + under,
            answers,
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
        let lead = app.forgetting.as_ref().map_or("", Forgetting::lead);
        let mut under = None;
        if let Some(answers) = &self.answers {
            let shown = answers.view(look, lead);
            if answers.under == 0.0 {
                let shown = container(shown).padding(Padding::ZERO.left(look.px(GAP)));
                first = first.push(line(look.line)).push(shown.width(Length::Fill));
            } else {
                first = first.push(space().width(Length::Fill));
                under = Some(container(shown).height(answers.under - look.px(ANSWER_GAP)));
            }
        } else if !app.page.open {
            let search = container(self.search(app, look))
                .width(Length::Fill)
                .clip(true);
            first = first.push(line(look.line)).push(search);
        } else {
            first = first.push(space().width(Length::Fill));
        }
        let state = self.state_view(app, look);
        let header = if self.is_below {
            column![first].push(under).push(state)
        } else {
            column![first.push(state)].push(under)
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
        let content: Row<'a, Message> = if let Some(naming) = &app.naming {
            let lead = t("name_lead");
            let taken = measure(lead, look.typo.regular, look.size(SEARCH), f32::INFINITY).width;
            let room = self.search - gap - taken - look.px(22.0);
            let typed = end_of(&naming.typed, look, room);
            row![
                words(look, lead, SEARCH, ink.muted).wrapping(text::Wrapping::None),
                bold(look, typed, SEARCH, ink.text).wrapping(text::Wrapping::None),
                caret,
            ]
            .spacing(look.px(6.0))
        } else if app.shows_steps() {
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
        let buttons = self.notice.actions.iter().zip(&self.labels).enumerate();
        let buttons = buttons.map(|(place, ((key, message), label))| match (place, *key) {
            (_, "forget_enter") => danger(look, label, message.clone()).into(),
            (0, _) => pill(look, label, Some(message.clone())).into(),
            _ => outline(look, label, Some(message.clone())).into(),
        });
        let words = words(look, self.notice.words.clone(), STATE, color).wrapping(wrapping);
        if self.has_buttons_below {
            let gap = look.px(BUTTON_GAP / 2.0);
            let buttons = Row::with_children(buttons).spacing(gap).wrap();
            let lines = column![words, buttons.vertical_spacing(gap)].spacing(gap);
            return lines.width(self.state).into();
        }
        let words = if self.is_below && !self.notice.actions.is_empty() {
            container(words).width(Length::Fill)
        } else {
            container(words)
        };
        let line = row![words]
            .extend(buttons)
            .spacing(look.px(BUTTON_GAP))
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
    fn buttons_wrap_as_they_are_drawn() {
        assert_eq!(lines_of(&[100.0], 50.0, 6.0), 1, "nowhere else to go");
        assert_eq!(lines_of(&[100.0, 94.0], 200.0, 6.0), 1);
        assert_eq!(lines_of(&[100.0, 95.0], 200.0, 6.0), 2);
        assert_eq!(lines_of(&[150.0, 90.0, 150.0], 200.0, 6.0), 3);
    }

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
