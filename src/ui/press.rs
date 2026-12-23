//! A control of any shape: it draws itself through a closure, can be reached
//! with Tab, and is pressed with the mouse, Enter or Space.
//!
//! The standard button of iced is a rounded rectangle and cannot be focused.

use super::focus::Focus;
use super::glide::{self, Clock};
use iced::advanced::graphics::geometry::Renderer as _;
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Renderer as _, Shell, Widget, mouse, overlay, renderer};
use iced::keyboard::{self, Key, key::Named};
use iced::time::Duration;
use iced::widget::Id;
use iced::widget::canvas::Frame;
use iced::{
    Color, Element, Event, Length, Padding, Point, Rectangle, Renderer, Size, Theme, Vector, touch,
};
use iced::{alignment, window};

/// What the drawing of a control depends on.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Status {
    /// From 0 to 1: the pointer has been over it long enough.
    pub hover: f32,
    pub pressed: bool,
    /// The keyboard is on it. Not after a click, where a ring would be noise.
    pub focused: bool,
    pub disabled: bool,
}

type Paint<'a> = Box<dyn Fn(&mut Frame, Status) + 'a>;

pub struct Press<'a, Message> {
    content: Element<'a, Message>,
    id: Option<Id>,
    paint: Paint<'a>,
    on_press: Option<Message>,
    width: Length,
    height: Length,
    padding: Padding,
    align_x: alignment::Horizontal,
    align_y: alignment::Vertical,
    flush: f32,
}

impl<'a, Message> Press<'a, Message> {
    pub fn new(
        content: impl Into<Element<'a, Message>>,
        paint: impl Fn(&mut Frame, Status) + 'a,
    ) -> Self {
        Self {
            content: content.into(),
            id: None,
            paint: Box::new(paint),
            on_press: None,
            width: Length::Shrink,
            height: Length::Shrink,
            padding: Padding::ZERO,
            align_x: alignment::Horizontal::Center,
            align_y: alignment::Vertical::Center,
            flush: 0.0,
        }
    }

    /// Goes this far beyond its place on the left, so that its words, which
    /// have a margin, are aligned with the texts around it.
    pub fn flush(mut self, side: f32) -> Self {
        self.flush = side;
        self
    }

    fn whole<'l>(&self, layout: Layout<'l>) -> Layout<'l> {
        if self.flush > 0.0 {
            layout.child(0)
        } else {
            layout
        }
    }

    pub fn id(mut self, id: impl Into<Id>) -> Self {
        self.id = Some(id.into());
        self
    }

    /// The message of a click, of Space and of Enter. Without one, the control
    /// is disabled and the keyboard skips it.
    pub fn on_press(mut self, message: Message) -> Self {
        self.on_press = Some(message);
        self
    }

    pub fn on_press_maybe(mut self, message: Option<Message>) -> Self {
        self.on_press = message;
        self
    }

    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }

    pub fn padding(mut self, padding: impl Into<Padding>) -> Self {
        self.padding = padding.into();
        self
    }

    pub fn align(mut self, x: alignment::Horizontal, y: alignment::Vertical) -> Self {
        self.align_x = x;
        self.align_y = y;
        self
    }
}

#[derive(Debug, Default)]
struct State {
    focus: Focus,
    pressed: bool,
    is_over: bool,
    /// From 0 to 1, on its way to `is_over`.
    hover: f32,
    clock: Clock,
}

impl State {
    fn set_hover<Message>(&mut self, over: bool, shell: &mut Shell<'_, Message>) {
        if self.is_over != over {
            self.is_over = over;
            shell.request_redraw();
        }
    }
}

const LASTS: Duration = Duration::from_millis(150);

impl<Message: Clone> Widget<Message, Theme, Renderer> for Press<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        Size::new(self.width, self.height)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let node = layout::positioned(
            limits,
            self.width,
            self.height,
            self.padding,
            |limits| {
                self.content.as_widget_mut().layout(
                    &mut tree.children[0],
                    renderer,
                    &limits.loose(),
                )
            },
            |content, size| content.align(self.align_x.into(), self.align_y.into(), size),
        );
        if self.flush == 0.0 {
            return node;
        }
        let size = node.size();
        let size = Size::new((size.width - self.flush).max(0.0), size.height);
        let node = node.move_to(Point::new(-self.flush, 0.0));
        layout::Node::with_children(size, vec![node])
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let layout = self.whole(layout);
        let state = tree.state.downcast_mut::<State>();
        if self.on_press.is_some() {
            operation.focusable(self.id.as_ref(), layout.bounds(), &mut state.focus);
        } else {
            state.focus = Focus::default();
        }
        operation.container(self.id.as_ref(), layout.bounds());
        operation.traverse(&mut |operation| {
            self.content.as_widget_mut().operate(
                &mut tree.children[0],
                layout.child(0),
                renderer,
                operation,
            );
        });
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let layout = self.whole(layout);
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout.child(0),
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        let state = tree.state.downcast_mut::<State>();
        let Some(on_press) = &self.on_press else {
            state.pressed = false;
            state.hover = 0.0;
            return;
        };
        if shell.is_event_captured() {
            return;
        }

        let over = cursor.is_over(layout.bounds());
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                state.is_over = over;
                let part = glide::part(state.clock.tick(*now), LASTS);
                let end = f32::from(u8::from(over));
                if glide::step(&mut state.hover, end, part, 0.02) {
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. }) => {
                state.focus.clicked(over);
                if over {
                    state.pressed = true;
                    shell.request_redraw();
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. })
                if state.pressed =>
            {
                state.pressed = false;
                if over {
                    shell.publish(on_press.clone());
                }
                shell.request_redraw();
                shell.capture_event();
            }
            Event::Touch(touch::Event::FingerLost { .. }) => state.pressed = false,
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Named(Named::Enter | Named::Space),
                modifiers,
                repeat: false,
                ..
            }) if state.focus.shows_ring() && modifiers.is_empty() => {
                shell.publish(on_press.clone());
                shell.capture_event();
            }
            _ => state.set_hover(over, shell),
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let layout = self.whole(layout);
        let bounds = layout.bounds();
        if bounds.intersection(viewport).is_none() {
            return;
        }
        let state = tree.state.downcast_ref::<State>();
        let status = Status {
            hover: state.hover,
            pressed: state.pressed && cursor.is_over(bounds),
            focused: state.focus.shows_ring(),
            disabled: self.on_press.is_none(),
        };
        paint(renderer, bounds, |frame| (self.paint)(frame, status));
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout.child(0),
            cursor,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        if self.on_press.is_some() && cursor.is_over(self.whole(layout).bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::None
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let layout = self.whole(layout).child(0);
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, Message: Clone + 'a> From<Press<'a, Message>> for Element<'a, Message> {
    fn from(press: Press<'a, Message>) -> Self {
        Self::new(press)
    }
}

/// Draws paths inside `bounds`.
pub(super) fn paint(renderer: &mut Renderer, bounds: Rectangle, draw: impl FnOnce(&mut Frame)) {
    let mut frame = Frame::new(renderer, bounds.size());
    // The software renderer of iced forgets the thickness of lines when it looks
    // for what changed, and would leave their edges behind. This has the whole
    // area drawn again.
    frame.fill_rectangle(Point::ORIGIN, bounds.size(), Color::TRANSPARENT);
    draw(&mut frame);
    renderer.with_translation(bounds.position() - Point::ORIGIN, |renderer| {
        renderer.draw_geometry(frame.into_geometry());
    });
}
