//! The words and the buttons around the hand, and those of Preferences.

use super::fit::fit;
use super::look::{Look, mix};
use super::press::{Press, Status};
use colony_ui::contrast_on;
use colony_ui::fonts::{glyph_font, icon_font};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::canvas::{Frame, LineCap, LineJoin, Path, Stroke};
use iced::widget::{Row, Text, column, container, row, scrollable, space, text};
use iced::{Border, Color, Element, Length, Padding, Point, Size, Theme, border};

/// Words in the interface font.
pub fn words<'a>(look: &Look, content: impl Into<String>, size: f32, color: Color) -> Text<'a> {
    text(content.into())
        .size(look.size(size))
        .font(look.typo.regular)
        .color(color)
        .wrapping(text::Wrapping::WordOrGlyph)
}

pub fn bold<'a>(look: &Look, content: impl Into<String>, size: f32, color: Color) -> Text<'a> {
    words(look, content, size, color).font(look.typo.bold)
}

fn line<'a>(color: Color, width: f32) -> Stroke<'a> {
    Stroke {
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default().with_color(color).with_width(width)
    }
}

fn draw_ring(frame: &mut Frame, look: &Look, radius: f32) {
    outline_of(frame, radius, look.ring(), 2.0);
}

fn outline_of(frame: &mut Frame, radius: f32, color: Color, width: f32) {
    let size = Size::new(frame.width() - 2.0, frame.height() - 2.0);
    let shape = Path::rounded_rectangle(Point::new(1.0, 1.0), size, border::radius(radius));
    frame.stroke(&shape, line(color, width));
}

fn fill_rounded(frame: &mut Frame, inset: f32, radius: f32, color: Color) {
    let size = Size::new(frame.width() - 2.0 * inset, frame.height() - 2.0 * inset);
    let shape = Path::rounded_rectangle(Point::new(inset, inset), size, border::radius(radius));
    frame.fill(&shape, color);
}

/// How much a control lights up.
fn strength(status: Status) -> f32 {
    if status.pressed {
        0.3
    } else {
        0.16 * status.hover
    }
}

/// "Copy" of "Copy (Enter)", where there is no room for both.
pub fn without_keys(label: &'static str) -> &'static str {
    label.split(" (").next().unwrap_or(label)
}

/// The main thing to do, a full pill.
pub fn pill<'a, Message: Clone + 'a>(
    look: &Look,
    label: &str,
    message: Option<Message>,
) -> Press<'a, Message> {
    filled(look, look.accent, label, message)
}

/// What cannot be undone.
pub fn danger<'a, Message: Clone + 'a>(
    look: &Look,
    label: &str,
    message: Message,
) -> Press<'a, Message> {
    filled(look, look.error, label, Some(message))
}

fn filled<'a, Message: Clone + 'a>(
    look: &Look,
    color: Color,
    label: &str,
    message: Option<Message>,
) -> Press<'a, Message> {
    let look = *look;
    let (fill, ink) = if message.is_some() {
        (color, contrast_on(color))
    } else {
        (
            mix(look.ground, look.accent, 0.16),
            look.on(look.ground).muted,
        )
    };
    let label = bold(&look, label, 12.0, ink).wrapping(text::Wrapping::None);
    Press::new(label, move |frame: &mut Frame, status: Status| {
        // The ring needs room around the pill.
        let inset = if status.focused { 4.0 } else { 0.0 };
        let radius = frame.height() / 2.0;
        let light = mix(fill, contrast_on(fill), strength(status));
        fill_rounded(frame, inset, radius - inset, light);
        if status.focused {
            draw_ring(frame, &look, radius);
        }
    })
    .on_press_maybe(message)
    .height(look.px(28.0))
    .padding(Padding::from([0.0, look.px(16.0)]))
}

/// One of several equal actions: the outline of a pill.
pub fn outline<'a, Message: Clone + 'a>(
    look: &Look,
    label: &str,
    message: Option<Message>,
) -> Press<'a, Message> {
    let look = *look;
    let ink = look.on(look.ground);
    let color = if message.is_some() {
        ink.text
    } else {
        ink.faint
    };
    let label = words(&look, label, 12.0, color).wrapping(text::Wrapping::None);
    Press::new(label, move |frame: &mut Frame, status: Status| {
        let radius = frame.height() / 2.0;
        let fill = mix(look.ground, look.accent, strength(status));
        fill_rounded(frame, 1.0, radius, fill);
        if status.focused {
            draw_ring(frame, &look, radius);
        } else {
            let edge = if status.disabled {
                mix(look.ground, look.accent, 0.25)
            } else {
                mix(look.edge(), look.accent, status.hover)
            };
            outline_of(frame, radius, edge, 1.5);
        }
    })
    .on_press_maybe(message)
    .height(look.px(28.0))
    .padding(Padding::from([0.0, look.px(12.0)]))
}

/// Something on a list, which a click takes away.
pub fn removable<'a, Message: Clone + 'a>(
    look: &Look,
    label: &str,
    message: Message,
) -> Press<'a, Message> {
    let look = *look;
    let fill = mix(look.ground, look.accent, 0.2);
    let ink = look.on(fill);
    let cross = text('\u{f00d}')
        .size(look.size(10.0))
        .font(icon_font())
        .color(ink.muted);
    let label = bold(&look, label, 12.0, ink.text).wrapping(text::Wrapping::None);
    let content = row![label, cross]
        .spacing(look.px(8.0))
        .align_y(Vertical::Center);
    Press::new(content, move |frame: &mut Frame, status: Status| {
        let radius = frame.height() / 2.0;
        fill_rounded(frame, 1.0, radius, mix(fill, look.error, strength(status)));
        if status.focused {
            draw_ring(frame, &look, radius);
        }
    })
    .on_press(message)
    .height(look.px(28.0))
    .padding(Padding::from([0.0, look.px(12.0)]))
}

/// The margin of the name on each side, for its background.
const NAME_SIDE: f32 = 7.0;

/// The name of the program, which opens Preferences and closes them.
pub fn name<'a, Message: Clone + 'a>(
    look: &Look,
    name: &str,
    open: bool,
    message: Message,
) -> Press<'a, Message> {
    let look = *look;
    let ink = look.on(look.ground);
    let gear = text(colony_ui::widgets::icons::GEAR)
        .size(look.size(11.0))
        .font(glyph_font())
        .color(if open {
            ink.text
        } else {
            mix(look.ground, ink.faint, 0.75)
        });
    let content = row![
        bold(&look, name, 18.0, ink.text).wrapping(text::Wrapping::None),
        gear
    ]
    .spacing(look.px(5.0))
    .align_y(Vertical::Center);
    Press::new(content, move |frame: &mut Frame, status: Status| {
        let strength = strength(status) + if open { 0.12 } else { 0.0 };
        if strength > 0.0 {
            fill_rounded(frame, 0.0, 8.0, mix(look.ground, look.accent, strength));
        }
        if status.focused {
            draw_ring(frame, &look, 8.0);
        }
    })
    .on_press(message)
    .padding(Padding::from([look.px(3.0), look.px(NAME_SIDE)]))
    .flush(look.px(NAME_SIDE))
}

/// A small round button with a cross.
pub fn cross<'a, Message: Clone + 'a>(look: &Look, message: Message) -> Press<'a, Message> {
    let look = *look;
    let side = look.px(22.0);
    let sign = text('\u{f00d}')
        .size(look.size(12.0))
        .font(icon_font())
        .color(look.on(look.ground).muted);
    Press::new(sign, move |frame: &mut Frame, status: Status| {
        let radius = frame.height() / 2.0;
        let strength = strength(status);
        if strength > 0.0 {
            fill_rounded(frame, 0.0, radius, mix(look.ground, look.accent, strength));
        }
        if status.focused {
            draw_ring(frame, &look, radius);
        }
    })
    .on_press(message)
    .width(side)
    .height(side)
}

/// Something that is on or off, with what it does. All of it is the control.
pub fn switch<'a, Message: Clone + 'a>(
    look: &Look,
    label: &str,
    description: &str,
    is_on: bool,
    message: Option<Message>,
) -> Press<'a, Message> {
    let look = *look;
    // The size of those of the kit.
    let track = Size::new(34.0, 18.0);
    let ink = look.on(look.ground);
    let color = if message.is_some() {
        ink.text
    } else {
        ink.muted
    };
    let label = row![
        column![
            words(&look, label, 13.0, color),
            words(&look, description, 12.0, ink.muted),
        ]
        .spacing(3)
        .width(Length::Fill),
        space().width(track.width - 4.0),
    ]
    .spacing(20);
    Press::new(label, move |frame: &mut Frame, status: Status| {
        let strength = strength(status) * 0.6;
        if strength > 0.0 {
            fill_rounded(frame, 0.0, 6.0, mix(look.ground, look.accent, strength));
        }
        let at = Point::new(
            // In line with the other controls, with room for the ring.
            frame.width() - 4.0 - track.width,
            (frame.height() - track.height) / 2.0,
        );
        let radius = track.height / 2.0;
        let shape = Path::rounded_rectangle(at, track, border::radius(radius));
        let (fill, knob, x) = if is_on {
            (look.accent, contrast_on(look.accent), track.width - radius)
        } else {
            (look.card, look.edge(), radius)
        };
        frame.fill(&shape, fill);
        if !is_on {
            frame.stroke(&shape, line(look.edge(), 1.5));
        }
        let centre = Point::new(at.x + x, at.y + radius);
        frame.fill(&Path::circle(centre, radius - 4.0), knob);
        if status.focused {
            draw_ring(frame, &look, 6.0);
        }
    })
    .on_press_maybe(message)
    .width(Length::Fill)
    .align(Horizontal::Left, Vertical::Center)
    .padding(Padding::from([6.0, SWITCH_SIDE]))
    .flush(SWITCH_SIDE)
}

/// The margin of a switch on each side, for its background and its ring.
pub const SWITCH_SIDE: f32 = 8.0;

/// A choice among a few, of which one holds.
pub fn choice<'a, Message: Clone + 'a>(
    look: &Look,
    label: &str,
    chosen: bool,
    message: Message,
) -> Press<'a, Message> {
    let look = *look;
    let fill = if chosen { look.accent } else { look.ground };
    let ink = if chosen {
        contrast_on(fill)
    } else {
        look.on(look.ground).muted
    };
    let label = words(&look, label, 12.0, ink).wrapping(text::Wrapping::None);
    Press::new(label, move |frame: &mut Frame, status: Status| {
        let radius = frame.height() / 2.0;
        let tint = if chosen {
            contrast_on(fill)
        } else {
            look.accent
        };
        fill_rounded(frame, 0.0, radius, mix(fill, tint, strength(status)));
        if status.focused {
            draw_ring(frame, &look, radius);
        }
    })
    .on_press(message)
    .padding(Padding::from([look.px(5.0), look.px(10.0)]))
}

/// A scrollable area with a thin bar.
pub fn scroll<'a, Message: 'a>(
    look: &Look,
    content: impl Into<Element<'a, Message>>,
) -> scrollable::Scrollable<'a, Message> {
    let look = *look;
    let bar = scrollable::Scrollbar::new()
        .width(5.0)
        .scroller_width(5.0)
        .spacing(5.0);
    scrollable(content)
        .direction(scrollable::Direction::Vertical(bar))
        .width(Length::Fill)
        .style(move |theme: &Theme, status| {
            let is_held = matches!(
                status,
                scrollable::Status::Hovered {
                    is_vertical_scrollbar_hovered: true,
                    ..
                } | scrollable::Status::Dragged { .. }
            );
            let color = if is_held { look.accent } else { look.edge() };
            let mut style = scrollable::default(theme, status);
            style.container.background = None;
            style.vertical_rail.background = None;
            style.vertical_rail.border = Border::default();
            style.vertical_rail.scroller.background = color.into();
            style.vertical_rail.scroller.border = border::rounded(3);
            style
        })
}

/// Lines to copy, with a button for it.
pub fn sample<'a, Message: Clone + 'a>(
    look: &Look,
    lines: &str,
    copy: &str,
    message: Message,
) -> container::Container<'a, Message> {
    let look = *look;
    let boxed = Look {
        ground: look.card,
        ..look
    };
    let shown = words(&boxed, lines, 12.0, boxed.on(boxed.card).text).width(Length::Fill);
    container(
        row![shown, outline(&boxed, copy, Some(message))]
            .spacing(12)
            .align_y(Vertical::Center),
    )
    .padding(12)
    .style(move |_theme| container::Style {
        background: Some(look.card.into()),
        border: border::rounded(8).color(look.line).width(1.0),
        ..container::Style::default()
    })
}

/// A way to write a colour: its name, if there is room for it, and the button that
/// makes a card of it. The one of the card is no button, and `note` says that it is
/// this one.
pub fn notation<'a, Message: Clone + 'a>(
    look: &Look,
    name: Option<&str>,
    code: &str,
    note: Option<&str>,
    room: Size,
    message: Option<Message>,
) -> Row<'a, Message> {
    const NAME: f32 = 44.0;
    const GAP: f32 = 8.0;
    const SIDE: f32 = 12.0;
    let ink = look.on(look.ground);
    let small = |content| words(look, content, 11.0, ink.muted).wrapping(text::Wrapping::None);
    let taken = 2.0 * SIDE + name.map_or(0.0, |_| NAME + GAP);
    let width = (room.width - look.px(taken)).max(1.0);
    let code = |font| fit(code, font, look.size(12.0), width, 1);
    let shown: Element<'a, Message> = if message.is_some() {
        outline(look, &code(look.typo.regular), message)
            .height(room.height)
            .into()
    } else {
        let code = bold(look, code(look.typo.bold), 12.0, ink.text);
        container(code.wrapping(text::Wrapping::None))
            .padding(Padding::from([0.0, look.px(SIDE)]))
            .center_y(room.height)
            .into()
    };
    Row::new()
        .push(name.map(|name| small(name).width(look.px(NAME))))
        .push(shown)
        .push(note.map(small))
        .spacing(look.px(GAP))
        .align_y(Vertical::Center)
}
