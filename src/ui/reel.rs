//! Many lines of which only the visible ones are measured and drawn: a text of a
//! megabyte, a list of ten thousand files.

use super::look::Look;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{Quad, Renderer as _};
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, mouse, renderer};
use iced::keyboard::key::Named;
use iced::keyboard::{self, Key};
use iced::{
    Background, Color, Element, Event, Gradient, Length, Point, Radians, Rectangle, Renderer, Size,
    Theme, border, gradient, touch,
};
use std::f32::consts::PI;

/// What the lines are.
pub trait Sheet {
    fn count(&self) -> usize;
    fn height(&self, line: usize, width: f32) -> f32;
    /// How far a line is in the whole, from 0 to 1. For the bar, so it can be a
    /// guess, as long as it grows.
    fn place(&self, line: usize) -> f32;
    /// In a layer that is cut at the edges of the whole.
    fn draw(&self, renderer: &mut Renderer, line: usize, bounds: Rectangle);
}

pub struct Reel<'a> {
    sheet: Box<dyn Sheet + 'a>,
    look: Look,
    /// What the lines belong to. Another one starts from its `first` line.
    key: u64,
    first: usize,
}

impl<'a> Reel<'a> {
    pub fn new(look: &Look, sheet: impl Sheet + 'a, key: u64) -> Self {
        Self {
            sheet: Box::new(sheet),
            look: *look,
            key,
            first: 0,
        }
    }

    /// The line to begin with.
    pub fn starting_at(mut self, line: usize) -> Self {
        self.first = line;
        self
    }

    /// What the lines have, beside the bar.
    fn width(&self, area: Size) -> f32 {
        (area.width - self.look.px(BAR + 8.0)).max(1.0)
    }

    /// The place from which the last lines fill the area.
    fn last(&self, area: Size) -> Top {
        let width = self.width(area);
        let mut left = area.height;
        for line in (0..self.sheet.count()).rev() {
            let height = self.sheet.height(line, width);
            if height >= left {
                return Top {
                    line,
                    under: height - left,
                };
            }
            left -= height;
        }
        Top::default()
    }

    fn scrolls(&self, area: Size) -> bool {
        self.last(area) != Top::default()
    }

    fn moved(&self, mut top: Top, by: f32, area: Size) -> Top {
        let width = self.width(area);
        top.under += by;
        while top.under < 0.0 && top.line > 0 {
            top.line -= 1;
            top.under += self.sheet.height(top.line, width);
        }
        top.under = top.under.max(0.0);
        while top.line + 1 < self.sheet.count() {
            let height = self.sheet.height(top.line, width);
            if top.under < height {
                break;
            }
            top.under -= height;
            top.line += 1;
        }
        self.held(top, area)
    }

    /// No further than the end.
    fn held(&self, top: Top, area: Size) -> Top {
        let last = self.last(area);
        if (top.line, top.under) > (last.line, last.under) {
            last
        } else {
            top
        }
    }

    /// The part of the whole that is above the area, and the part that is above
    /// its end.
    fn parts(&self, top: Top, area: Size) -> (f32, f32) {
        let width = self.width(area);
        let at = |line: usize, under: f32, height: f32| {
            let (from, to) = (self.sheet.place(line), self.sheet.place(line + 1));
            from + (to - from) * (under / height.max(1.0)).clamp(0.0, 1.0)
        };
        let first = self.sheet.height(top.line, width);
        let above = at(top.line, top.under, first);
        let mut left = area.height + top.under;
        for line in top.line..self.sheet.count() {
            let height = self.sheet.height(line, width);
            if height >= left {
                return (above, at(line, left, height));
            }
            left -= height;
        }
        (above, 1.0)
    }

    /// The bar and the part of it to hold.
    fn bar(&self, top: Top, area: Rectangle) -> (Rectangle, Rectangle) {
        let width = self.look.px(BAR);
        let rail = Rectangle {
            x: area.x + area.width - width,
            width,
            ..area
        };
        let (above, below) = self.parts(top, area.size());
        let height = ((below - above) * area.height)
            .max(self.look.px(24.0))
            .min(area.height);
        let room = 1.0 - (below - above);
        let part = if room > 0.0 { above / room } else { 0.0 };
        let thumb = Rectangle {
            y: area.y + part.clamp(0.0, 1.0) * (area.height - height),
            height,
            ..rail
        };
        (rail, thumb)
    }

    /// Where the lines are when the top of the held part is at `y` on the bar.
    fn pulled(&self, y: f32, top: Top, area: Rectangle) -> Top {
        let (above, below) = self.parts(top, area.size());
        let (_, thumb) = self.bar(top, area);
        let part = (y - area.y) / (area.height - thumb.height).max(1.0);
        if part >= 1.0 {
            return self.last(area.size());
        }
        let place = part.clamp(0.0, 1.0) * (1.0 - (below - above));
        // The line that this place is in.
        let (mut low, mut high) = (0, self.sheet.count().saturating_sub(1));
        while low < high {
            let middle = (low + high).div_ceil(2);
            if self.sheet.place(middle) <= place {
                low = middle;
            } else {
                high = middle - 1;
            }
        }
        let (from, to) = (self.sheet.place(low), self.sheet.place(low + 1));
        let inside = if to > from {
            (place - from) / (to - from)
        } else {
            0.0
        };
        let height = self.sheet.height(low, self.width(area.size()));
        let top = Top {
            line: low,
            under: inside.clamp(0.0, 1.0) * height,
        };
        self.held(top, area.size())
    }
}

/// The width of the bar, in the design.
const BAR: f32 = 5.0;
/// How high the last lines fade when more of them follow, in the design.
const VEIL: f32 = 26.0;
/// One step of a wheel, in the design.
const NOTCH: f32 = 60.0;

/// What is at the top of the area.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Top {
    line: usize,
    /// How much of this line is above the area.
    under: f32,
}

#[derive(Debug, Default)]
struct State {
    key: Option<(u64, usize)>,
    top: Top,
    /// Where the bar is held, from the top of its part to hold.
    held: Option<f32>,
    finger: Option<Point>,
}

impl<Message> Widget<Message, Theme, Renderer> for Reel<'_> {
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
        tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let state = tree.state.downcast_mut::<State>();
        let size = limits.max();
        let key = Some((self.key, self.first));
        if state.key != key {
            *state = State {
                key,
                top: Top {
                    line: self.first,
                    under: 0.0,
                },
                ..State::default()
            };
        }
        if state.top != Top::default() {
            // The lines are not where they were in another width.
            state.top = self.held(state.top, size);
        }
        layout::Node::new(size)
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
        let before = state.top;
        match event {
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if cursor.is_over(area) => {
                let by = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => y * self.look.px(NOTCH),
                    mouse::ScrollDelta::Pixels { y, .. } => *y,
                };
                state.top = self.moved(state.top, -by, area.size());
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let (rail, thumb) = self.bar(state.top, area);
                // A thin bar is hard to hit.
                let reach = rail.expand(self.look.px(6.0));
                if let Some(point) = cursor.position_over(reach)
                    && self.scrolls(area.size())
                {
                    let held = if thumb.expand(self.look.px(6.0)).contains(point) {
                        point.y - thumb.y
                    } else {
                        thumb.height / 2.0
                    };
                    state.held = Some(held);
                    state.top = self.pulled(point.y - held, state.top, area);
                    shell.capture_event();
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if let Some(held) = state.held {
                    state.top = self.pulled(position.y - held, state.top, area);
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if state.held.take().is_some() {
                    shell.capture_event();
                    shell.request_redraw();
                }
            }
            Event::Touch(touch::Event::FingerPressed { position, .. })
                if area.contains(*position) =>
            {
                state.finger = Some(*position);
                shell.capture_event();
            }
            Event::Touch(touch::Event::FingerMoved { position, .. }) => {
                if let Some(last) = state.finger.replace(*position) {
                    state.top = self.moved(state.top, last.y - position.y, area.size());
                    shell.capture_event();
                }
            }
            Event::Touch(touch::Event::FingerLifted { .. } | touch::Event::FingerLost { .. }) => {
                state.finger = None
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Named(key),
                modifiers,
                ..
            }) if modifiers.is_empty() && self.scrolls(area.size()) => {
                let page = area.height * 0.9;
                state.top = match key {
                    Named::PageUp => self.moved(state.top, -page, area.size()),
                    Named::PageDown => self.moved(state.top, page, area.size()),
                    Named::Home => Top::default(),
                    Named::End => self.last(area.size()),
                    _ => return,
                };
                shell.capture_event();
            }
            _ => {}
        }
        if state.top != before {
            shell.request_redraw();
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let area = layout.bounds();
        let Some(clip) = area.intersection(viewport) else {
            return;
        };
        let width = self.width(area.size());
        renderer.with_layer(clip, |renderer| {
            let mut y = area.y - state.top.under;
            for line in state.top.line..self.sheet.count() {
                if y >= area.y + area.height {
                    break;
                }
                let height = self.sheet.height(line, width);
                let bounds = Rectangle {
                    x: area.x,
                    y,
                    width,
                    height,
                };
                self.sheet.draw(renderer, line, bounds);
                y += height;
            }
        });
        if state.top != self.last(area.size()) {
            // A line that is cut looks like a mistake.
            let ground = self.look.ground;
            let height = self.look.px(VEIL).min(area.height);
            let quad = Quad {
                bounds: Rectangle {
                    y: area.y + area.height - height,
                    width,
                    height,
                    ..area
                },
                ..Quad::default()
            };
            let veil = gradient::Linear::new(Radians(PI))
                .add_stop(0.0, Color { a: 0.0, ..ground })
                .add_stop(0.9, ground);
            let veil = Background::Gradient(Gradient::Linear(veil));
            renderer.with_layer(clip, |renderer| renderer.fill_quad(quad, veil));
        }
        if !self.scrolls(area.size()) {
            return;
        }
        let (rail, thumb) = self.bar(state.top, area);
        let is_held = state.held.is_some() || cursor.is_over(rail.expand(self.look.px(6.0)));
        let color = if is_held {
            self.look.accent
        } else {
            self.look.edge()
        };
        let quad = Quad {
            bounds: thumb,
            border: border::rounded(rail.width / 2.0),
            ..Quad::default()
        };
        renderer.with_layer(clip, |renderer| renderer.fill_quad(quad, color));
    }
}

impl<'a, Message: 'a> From<Reel<'a>> for Element<'a, Message> {
    fn from(reel: Reel<'a>) -> Self {
        Self::new(reel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::demo::with_globals;

    /// Lines of 10, 20 and 30, again and again.
    struct Steps(usize);

    impl Sheet for Steps {
        fn count(&self) -> usize {
            self.0
        }

        fn height(&self, line: usize, _: f32) -> f32 {
            assert!(line < self.0);
            10.0 * (1 + line % 3) as f32
        }

        fn place(&self, line: usize) -> f32 {
            line as f32 / self.0 as f32
        }

        fn draw(&self, _: &mut Renderer, _: usize, _: Rectangle) {}
    }

    #[test]
    fn it_goes_from_one_end_to_the_other_and_no_further() {
        with_globals(|| {
            let reel = Reel::new(&Look::current(560.0), Steps(300), 0);
            let area = Size::new(200.0, 100.0);
            // 100 times 60 high in all.
            let mut top = Top::default();
            let mut gone = 0.0;
            while gone < 5900.0 - 7.0 {
                top = reel.moved(top, 7.0, area);
                gone += 7.0;
                let above: f32 = (0..top.line).map(|line| reel.sheet.height(line, 0.0)).sum();
                assert_eq!(above + top.under, gone);
            }
            assert_eq!(reel.moved(top, 1e9, area), reel.last(area));
            let last = reel.last(area);
            assert_eq!(reel.moved(last, 5.0, area), last);
            assert_eq!(reel.moved(last, -1e9, area), Top::default());
            assert!(!Reel::new(&Look::current(560.0), Steps(3), 0).scrolls(area));
            assert!(!Reel::new(&Look::current(560.0), Steps(0), 0).scrolls(area));
        });
    }

    #[test]
    fn the_bar_leads_where_it_shows() {
        with_globals(|| {
            let reel = Reel::new(&Look::current(560.0), Steps(300), 0);
            let area = Rectangle::new(Point::new(10.0, 50.0), Size::new(200.0, 100.0));
            for top in [
                Top::default(),
                Top {
                    line: 100,
                    under: 12.0,
                },
                reel.last(area.size()),
            ] {
                let (rail, thumb) = reel.bar(top, area);
                assert!(thumb.y >= rail.y - 0.1);
                assert!(thumb.y + thumb.height <= rail.y + rail.height + 0.1);
                let back = reel.pulled(thumb.y, top, area);
                assert!(back.line.abs_diff(top.line) <= 1, "{top:?} {back:?}");
            }
            assert_eq!(reel.pulled(-1e9, Top::default(), area), Top::default());
            assert_eq!(
                reel.pulled(1e9, Top::default(), area),
                reel.last(area.size())
            );
        });
    }
}
