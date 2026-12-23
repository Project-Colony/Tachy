//! Draws the hand and Preferences, in the band at the bottom of the screen.

mod header;
mod preferences;

pub use preferences::PAGE;

use crate::app::{App, Message, Surface};
use crate::engine::history;
use crate::ui::Look;
use crate::ui::hand::Hand;
use crate::ui::look::mix;
use crate::ui::plan;
use header::Header;
use iced::widget::{column, container, space};
use iced::{Color, Element, Length, Padding, Size};

/// From the top of the band to the raised card, and from there to the bottom, in
/// the design.
const OVER_CARDS: f32 = 60.0;
const UNDER_CARDS: f32 = 32.0;
/// Between the band and the windows above it.
const EDGE: f32 = 1.0;
/// Preferences are as high as this, if the screen is.
const PAGE_HEIGHT: f32 = 660.0;
/// What always shows of the screen above Preferences.
const LEFT_ABOVE: f32 = 40.0;

/// How high the band has to be on this screen.
pub fn height(app: &App, screen: Size) -> f32 {
    let look = Look::current(screen.height);
    let header = Header::new(app, &look, screen.width);
    let words = look.px(OVER_CARDS + UNDER_CARDS) + header.second_line();
    let hand = EDGE + words + plan::height(&look);
    let page = if app.page.open {
        look.px(PAGE_HEIGHT).min(screen.height - LEFT_ABOVE)
    } else {
        0.0
    };
    hand.max(page).min(screen.height)
}

/// `size` is that of the band, or of the window.
pub fn view(app: &App, size: Size) -> Element<'_, Message> {
    let screen = match app.surface {
        Surface::Overlay(screen) => screen.height,
        Surface::Window => size.height,
    };
    let look = Look::current(screen);
    let header = Header::new(app, &look, size.width);

    let content: Element<'_, Message> = if app.page.open {
        let page = preferences::view(app, size.width, header.margin());
        container(page)
            .padding(Padding::ZERO.top(look.px(14.0)))
            .into()
    } else {
        let (leaves, chosen) = app.leaves(history::now());
        let mut hand = Hand::new(&look, leaves, chosen, Message::Touch);
        if app.is_timed() {
            hand = hand.on_shown(Message::Shown);
        }
        let over = look.px(OVER_CARDS) + header.second_line();
        // A low band keeps its cards as long as it can.
        let under = look.px(UNDER_CARDS).min(size.height * 0.07);
        let room = size.height - EDGE - over - under;
        column![
            space().height(look.px(OVER_CARDS - header::BOTTOM)),
            container(hand).height(plan::height(&look).min(room)),
        ]
        .into()
    };

    let edge = if look.strong {
        look.line
    } else {
        mix(look.ground, look.line, 0.5)
    };
    let filled = |color: Color| {
        move |_: &iced::Theme| container::Style {
            background: Some(color.into()),
            ..container::Style::default()
        }
    };
    let band = column![header.view(app, &look), content].width(Length::Fill);
    column![
        container(space())
            .width(Length::Fill)
            .height(EDGE)
            .style(filled(edge)),
        container(band)
            .width(Length::Fill)
            .height(Length::Fill)
            .clip(true)
            .style(filled(look.ground)),
    ]
    .into()
}
