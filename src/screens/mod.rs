//! Draws the hand and Preferences, in the band at the bottom of the screen.

mod close_up;
mod header;
mod preferences;
mod tab;

pub use preferences::PAGE;
pub use tab::view as tab;

use crate::app::{App, Message, Surface};
use crate::engine::history;
use crate::ui::Look;
use crate::ui::hand::{Hand, Room};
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
/// What always shows of the screen above Preferences, and above a card that is
/// seen from close.
const LEFT_ABOVE: f32 = 40.0;
/// How much of the screen such a card takes.
const CLOSE: f32 = 0.7;

/// What the band needs around the cards.
fn around(app: &App, look: &Look, width: f32) -> f32 {
    let header = Header::new(app, look, width);
    EDGE + look.px(OVER_CARDS + UNDER_CARDS) + header.second_line()
}

/// How high the band has to be on this screen.
pub fn height(app: &App, screen: Size) -> f32 {
    let look = Look::current(screen.height);
    let around = around(app, &look, screen.width);
    let hand = around + plan::height(&look);
    let close = if app.is_high {
        (around + screen.height * CLOSE).min(screen.height - LEFT_ABOVE)
    } else {
        0.0
    };
    let page = if app.page.open {
        look.px(PAGE_HEIGHT).min(screen.height - LEFT_ABOVE)
    } else {
        0.0
    };
    hand.max(close).max(page).min(screen.height)
}

/// `size` is that of the band, or of the window.
pub fn view(app: &App, size: Size) -> Element<'_, Message> {
    let screen = match app.surface {
        Surface::Overlay(screen) => screen,
        Surface::Window => size,
    };
    let look = Look::current(screen.height);
    let header = Header::new(app, &look, size.width);

    let content: Element<'_, Message> = if app.page.open {
        let page = preferences::view(app, size.width, header.margin());
        let page = container(page).padding(Padding::ZERO.top(look.px(14.0)));
        column![header.view(app, &look), page].into()
    } else {
        let (leaves, chosen) = app.leaves(history::now());
        let over = look.px(OVER_CARDS) + header.second_line();
        let left = size.height - EDGE - over - plan::height(&look);
        let room = Room {
            over,
            // A low band keeps its cards as long as it can.
            under: look.px(UNDER_CARDS).min(left.max(size.height * 0.07)),
            is_at_the_bottom: app.surface != Surface::Window,
        };
        let words = header.view(app, &look);
        let hand = Hand::new(&look, words, room, leaves, chosen, Message::Touch);
        let (pins, fanned) = app.pins();
        let mut hand = hand.with_pins(pins, fanned);
        if !app.deck.is_waiting() {
            hand = hand.searched(app.deck.query());
        }
        if app.is_timed() {
            hand = hand.on_shown(Message::Shown);
        }
        let cards = size.height - EDGE - room.over - room.under;
        // The desktop gives the band its height a moment after it was asked for.
        let low = around(app, &look, size.width) + plan::height(&look) + 1.0;
        let has_room =
            app.surface == Surface::Window || size.height > low || height(app, screen) <= low;
        // It is there before it is seen, or the keyboard could not be put on the
        // editor.
        let close = plan::closest(&look, size.width, cards.max(1.0));
        if let Some(content) = close_up::view(app, &look, close) {
            hand = hand.with_content(content);
        }
        if app.close_up.is_some() && has_room {
            hand = hand.seen_from_close();
        } else if app.close_up.is_none() && app.is_high {
            hand = hand.on_lowered(Message::Lowered);
        }
        hand.into()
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
    column![
        container(space())
            .width(Length::Fill)
            .height(EDGE)
            .style(filled(edge)),
        container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .clip(true)
            .style(filled(look.ground)),
    ]
    .into()
}
