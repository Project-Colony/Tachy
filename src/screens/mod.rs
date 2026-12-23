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
use iced::widget::{column, container, float, mouse_area, space};
use iced::{Color, Element, Length, Padding, Size, Vector};

/// From the top of the band to the raised card, and from there to the bottom, in
/// the design.
const OVER_CARDS: f32 = 60.0;
const UNDER_CARDS: f32 = 32.0;
/// The band is a little transparent.
const OPACITY: f32 = 0.95;
/// Preferences are as high as this, if the screen is.
const PAGE_HEIGHT: f32 = 660.0;
/// What always shows of the screen above Preferences.
const LEFT_ABOVE: f32 = 40.0;

pub fn view(app: &App, size: Size) -> Element<'_, Message> {
    let look = Look::current(size.height);
    let header = header::Header::new(app, &look, size.width);
    let over = look.px(OVER_CARDS) + header.second_line();
    let under = look.px(UNDER_CARDS);
    let hand = (over + plan::height(&look) + under).min(size.height);
    let page = look.px(PAGE_HEIGHT).min(size.height - LEFT_ABOVE);
    let height = match app.surface {
        Surface::Window => size.height,
        Surface::Overlay => hand + (page - hand).max(0.0) * app.grown,
    };

    // A low band keeps its cards as long as it can.
    let under = under.min(height * 0.07);
    let content: Element<'_, Message> = if app.page.open {
        let page = preferences::view(app, size.width);
        container(page)
            .padding(Padding::ZERO.top(look.px(14.0)))
            .into()
    } else {
        let hand = Hand::new(
            &look,
            app.leaves(history::now()),
            app.chosen(),
            Message::Touch,
        );
        container(hand)
            .height(plan::height(&look).min(height - over - under))
            .into()
    };
    let space_over_cards = if app.page.open {
        0.0
    } else {
        look.px(OVER_CARDS - header::BOTTOM)
    };
    let band = column![
        header.view(app, &look),
        space().height(space_over_cards),
        content,
        space().height(if app.page.open { 0.0 } else { under }),
    ]
    .width(Length::Fill);

    let is_overlay = app.surface == Surface::Overlay;
    let ground = if is_overlay && !look.strong {
        Color {
            a: OPACITY,
            ..look.ground
        }
    } else {
        look.ground
    };
    let edge = if look.strong {
        look.line
    } else {
        mix(look.ground, look.line, 0.5)
    };
    let band = container(band)
        .width(Length::Fill)
        .height(height)
        .clip(true)
        .style(move |_theme| container::Style {
            background: Some(ground.into()),
            ..container::Style::default()
        });
    if !is_overlay {
        return band.into();
    }

    let line = container(space())
        .width(Length::Fill)
        .height(1.0)
        .style(move |_theme| container::Style {
            background: Some(edge.into()),
            ..container::Style::default()
        });
    let hidden = (1.0 - app.risen) * (height + 1.0);
    column![
        // The desktop shows there. A click on it closes the hand.
        mouse_area(space().width(Length::Fill).height(Length::Fill)).on_press(Message::Leave),
        float(column![line, band]).translate(move |_, _| Vector::new(0.0, hidden)),
    ]
    .into()
}
