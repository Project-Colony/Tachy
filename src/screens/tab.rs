//! The tab of the pile: how many cards are left, and the next one.

use crate::NAME;
use crate::app::{keys_label, name_of, sign_of};
use crate::desktop::shortcuts::Shortcut;
use crate::engine::{Card, Face};
use crate::i18n::{t, t_with};
use crate::tab::{Message, News, SIGN, SIGN_RADIUS};
use crate::ui::Look;
use crate::ui::controls::{bold, words};
use crate::ui::fit::fit;
use crate::wording;
use colony_ui::contrast_on;
use colony_ui::fonts::icon_font;
use iced::alignment::Vertical;
use iced::widget::{Column, column, container, image, row, space, text};
use iced::{Color, ContentFit, Element, Length, Padding, border};

const SIDE: f32 = 14.0;
const DISC: f32 = 28.0;

pub fn view<'a>(news: &'a News, look: &Look) -> Element<'a, Message> {
    let look = *look;
    let ink = look.on(look.ground);
    let pile = &news.pile;
    let one_line = text::Wrapping::None;

    let is_empty = pile.left == 0;
    let fill = if is_empty { look.line } else { look.accent };
    let size = if pile.left > 99 { 10.0 } else { 13.0 };
    let count = bold(&look, pile.left.to_string(), size, contrast_on(fill));
    let disc = container(count.wrapping(one_line))
        .center(look.px(DISC))
        .style(move |_theme| filled(fill, look.px(DISC / 2.0)));

    let left_out = (pile.left_out > 0).then(|| {
        let count = wording::cards("tab_left_out", pile.left_out);
        words(&look, count, 11.0, look.warning)
            .wrapping(text::Wrapping::Word)
            .align_x(iced::alignment::Horizontal::Right)
            .width(look.px(86.0))
    });
    let next = if news.has_shortcut {
        t_with("tab_next", &[("keys", &keys_label(Shortcut::Next))])
    } else {
        t_with("tab_next_in_hand", &[("name", NAME)])
    };
    let (lead, title) = match &news.card {
        Some((card, _)) => (next, title_of(card)),
        None if is_empty => (t("tab_open").to_string(), t("tab_open_words").to_string()),
        None => (next, t("tab_coming").to_string()),
    };
    let taken = SIDE * 2.0 + DISC + 12.0 * 2.0 + SIGN.width;
    let taken = taken + if left_out.is_some() { 98.0 } else { 0.0 };
    let room = (crate::tab::size().width - look.px(taken)).max(1.0);
    let lead = fit(&lead, look.typo.regular, look.size(11.0), room, 1);
    let title = fit(&title, look.typo.bold, look.size(14.0), room, 1);
    let lines = column![
        words(&look, lead, 11.0, ink.muted).wrapping(one_line),
        bold(&look, title, 14.0, ink.text).wrapping(one_line),
    ]
    .spacing(look.px(1.0))
    .width(Length::Fill);

    let content = row![disc]
        .push(sign(news, &look))
        .push(lines)
        .push(left_out)
        .spacing(look.px(12.0))
        .align_y(Vertical::Center);
    let edge = container(space()).width(Length::Fill).height(look.px(2.0));
    let content = container(content)
        .padding(Padding::from([0.0, look.px(SIDE)]))
        .center_y(Length::Fill);
    Column::new()
        .push(edge.style(move |_theme| filled(look.accent, 0.0)))
        .push(content.style(move |_theme| filled(look.ground, 0.0)))
        .into()
}

/// The picture itself, the colour, or the sign of its kind.
fn sign<'a>(news: &'a News, look: &Look) -> Element<'a, Message> {
    let look = *look;
    let size = (look.px(SIGN.width), look.px(SIGN.height));
    let framed = |content: Element<'a, Message>, fill: Color| {
        container(content)
            .center_x(size.0)
            .center_y(size.1)
            .clip(true)
            .style(move |_theme| filled(fill, look.px(SIGN_RADIUS)))
            .into()
    };
    match &news.card {
        Some((_, Some(picture))) => {
            let picture = image(picture.clone())
                .content_fit(ContentFit::Fill)
                .width(size.0)
                .height(size.1);
            framed(picture.into(), look.card)
        }
        card => {
            let face = card.as_ref().map(|(card, _)| &card.face);
            if let Some(Face::Colour { rgba, .. }) = face {
                let [red, green, blue, opacity] = *rgba;
                let color = Color::from_rgba8(red, green, blue, f32::from(opacity) / 255.0);
                return framed(space().into(), color);
            }
            let sign = text(face.map_or('\u{f328}', sign_of))
                .size(look.size(15.0))
                .font(icon_font())
                .color(look.on(look.card).muted);
            framed(sign.into(), look.card)
        }
    }
}

fn filled(color: Color, radius: f32) -> container::Style {
    container::Style {
        background: Some(color.into()),
        border: border::rounded(radius),
        ..container::Style::default()
    }
}

/// The first line of what tells the card from the others.
fn title_of(card: &Card) -> String {
    match &card.face {
        Face::Files { count, .. } if *count > 1 && card.name.is_none() => {
            t_with("kind_files", &[("count", &count.to_string())])
        }
        _ => {
            let name = name_of(card);
            let mut lines = name.lines().map(str::trim);
            lines
                .find(|line| !line.is_empty())
                .unwrap_or_default()
                .to_string()
        }
    }
}
