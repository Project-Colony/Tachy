//! A picture that the wheel brings closer and the pointer drags. What it does is
//! told, and the picture is given back in its new place.

use super::look::Look;
use super::zoom::{Move, Zoom};
use iced::advanced::image::{FilterMethod, Image, Renderer as _};
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{Quad, Renderer as _};
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, mouse, renderer};
use iced::time::Instant;
use iced::{
    Color, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector, border, touch,
    window,
};
use std::time::Duration;

pub struct Lens<'a, Message> {
    zoom: &'a Zoom,
    ground: Color,
    look: Look,
    on_move: Box<dyn Fn(Move) -> Message + 'a>,
}

impl<'a, Message> Lens<'a, Message> {
    pub fn new(
        look: &Look,
        zoom: &'a Zoom,
        ground: Color,
        on_move: impl Fn(Move) -> Message + 'a,
    ) -> Self {
        Self {
            zoom,
            ground,
            look: *look,
            on_move: Box::new(on_move),
        }
    }
}

/// How much closer one step of the wheel goes.
const NOTCH: f32 = 1.2;
/// A touchpad moves this far for one step.
const STEP: f32 = 60.0;
/// Two clicks that are one gesture.
const DOUBLE: Duration = Duration::from_millis(400);

#[derive(Debug, Default)]
struct State {
    held: Option<Point>,
    last_click: Option<(Instant, Point)>,
}

impl<Message> Widget<Message, Theme, Renderer> for Lens<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::atomic(limits, Length::Fill, Length::Fill)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let area = layout.bounds();
        let mut tell = |change| shell.publish((self.on_move)(change));
        let in_room = |point: Point| point - Vector::new(area.x, area.y);
        match event {
            Event::Window(window::Event::RedrawRequested(_)) => {
                if self.zoom.room() != area.size() {
                    tell(Move::Room(area.size()));
                }
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let Some(point) = cursor.position_over(area) else {
                    return;
                };
                let steps = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => y / STEP,
                };
                tell(Move::Closer {
                    times: NOTCH.powf(steps),
                    at: Some(in_room(point)),
                });
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. }) => {
                let point = match event {
                    Event::Touch(touch::Event::FingerPressed { position, .. }) => Some(*position),
                    _ => cursor.position(),
                };
                let Some(point) = point.filter(|point| area.contains(*point)) else {
                    return;
                };
                let now = Instant::now();
                let is_double = state.last_click.is_some_and(|(at, place)| {
                    now.duration_since(at) < DOUBLE && place.distance(point) < 6.0
                });
                state.last_click = (!is_double).then_some((now, point));
                if is_double {
                    tell(Move::Toggle(Some(in_room(point))));
                }
                state.held = Some(point);
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::CursorMoved { position })
            | Event::Touch(touch::Event::FingerMoved { position, .. }) => {
                if let Some(held) = &mut state.held {
                    let by = *position - *held;
                    *held = *position;
                    if self.zoom.goes_on() {
                        tell(Move::Drag(by));
                    }
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. } | touch::Event::FingerLost { .. })
                if state.held.take().is_some() =>
            {
                shell.capture_event();
            }
            _ => {}
        }
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let area = layout.bounds();
        let quad = Quad {
            bounds: area,
            border: border::rounded(self.look.px(6.0)),
            ..Quad::default()
        };
        renderer.fill_quad(quad, self.ground);
        let Some((pixels, place)) = self.zoom.shown() else {
            return;
        };
        let Some(clip) = area.intersection(viewport) else {
            return;
        };
        let bounds = place + Vector::new(area.x, area.y);
        // From close, a pixel is a square and not a cloud.
        let filter = if self.zoom.scale() >= 2.0 {
            FilterMethod::Nearest
        } else {
            FilterMethod::Linear
        };
        renderer.with_layer(clip, |renderer| {
            let image = Image::new(pixels.clone()).filter_method(filter);
            renderer.draw_image(image, bounds, clip);
        });
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<State>();
        match (cursor.is_over(layout.bounds()), self.zoom.goes_on()) {
            (_, true) if state.held.is_some() => mouse::Interaction::Grabbing,
            (true, true) => mouse::Interaction::Grab,
            (true, false) => mouse::Interaction::ZoomIn,
            _ => mouse::Interaction::None,
        }
    }
}

impl<'a, Message: 'a> From<Lens<'a, Message>> for Element<'a, Message> {
    fn from(lens: Lens<'a, Message>) -> Self {
        Self::new(lens)
    }
}
