//! A screen without a display, for the tests: it draws the hand, moves a
//! pointer, presses keys, and gives the messages of the controls back.

use super::{App, Message, Surface};
use iced::advanced::clipboard;
use iced::advanced::renderer::{Headless, Style};
use iced::advanced::widget::Id;
use iced::advanced::widget::operation;
use iced::advanced::widget::operation::{Focusable, Operation, Outcome, focusable};
use iced::event::Status;
use iced::futures::executor::block_on;
use iced::keyboard::{self, Key, Location, Modifiers, key};
use iced::time::{Duration, Instant};
use iced::widget::{container, pin, space, stack};
use iced::{
    Color, Element, Event, Length, Pixels, Point, Rectangle, Renderer, Size, border, mouse, window,
};
use iced_test::runtime::user_interface::{Cache, UserInterface};
use std::cell::RefCell;

thread_local! {
    /// The renderer that every screen of a test uses in turn: a graphics card
    /// gives about thirty of them to one process, and there are more pictures.
    static SPARE: RefCell<Option<Renderer>> = const { RefCell::new(None) };
}

/// Ends with the renderer. Vulkan cannot be left while a thread ends.
pub fn let_go() {
    drop(SPARE.take());
}

fn with_renderer<T>(work: impl FnOnce(&mut Renderer) -> T) -> T {
    let mut renderer = SPARE.take().unwrap_or_else(|| {
        // What the program uses on Linux, and the same on every machine.
        let backend = std::env::var("TACHY_RENDERER").unwrap_or("tiny-skia".into());
        let renderer = Renderer::new(colony_ui::ui_font(), Pixels(16.0), Some(&backend));
        block_on(renderer).expect("this renderer works here")
    });
    let result = work(&mut renderer);
    SPARE.set(Some(renderer));
    result
}

/// Draws something that is not the hand, `scale` pixels for one.
pub fn draw<Message>(view: Element<'_, Message>, size: Size, scale: f32) -> (Size<u32>, Vec<u8>) {
    with_renderer(|renderer| {
        let mut interface = UserInterface::build(view, size, Cache::default(), renderer);
        let (theme, style) = (super::theme(), super::style());
        let style = Style {
            text_color: style.text_color,
        };
        interface.draw(renderer, &theme, &style, mouse::Cursor::Unavailable);
        let pixels = Size::new(
            (size.width * scale).ceil() as u32,
            (size.height * scale).ceil() as u32,
        );
        let background = theme.palette().background;
        (pixels, renderer.screenshot(pixels, scale, background))
    })
}

pub struct Driver {
    pub app: App,
    pub size: Size,
    cache: Option<Cache>,
    cursor: mouse::Cursor,
    /// What the frames believe the time is.
    clock: Instant,
}

/// The hand where the desktop puts it, with the screen of the design behind it,
/// so that both can be compared.
fn screen(app: &App, size: Size) -> Element<'_, Message> {
    if app.surface == Surface::Window {
        return app.view();
    }
    let part = |x: f32, y: f32, width: f32, height: f32, radius: f32, color: Color| {
        let part = container(space()).width(width).height(height);
        let part = part.style(move |_theme| container::Style {
            background: Some(color.into()),
            border: border::rounded(radius),
            ..container::Style::default()
        });
        let part: Element<'_, Message> = pin(part).x(x).y(y).into();
        part
    };
    let wall = Color::from_rgb8(0x1d, 0x24, 0x33);
    let pane = Color::from_rgba8(0x28, 0x31, 0x44, 0.5);
    let line = Color::from_rgb8(0x3a, 0x45, 0x60);
    let mut screen = vec![part(0.0, 0.0, size.width, size.height, 0.0, wall)];
    let wide = size.width / 1160.0;
    for (left, lengths) in [
        (60.0, [300.0, 220.0, 340.0, 180.0, 260.0]),
        (600.0, [240.0, 330.0, 200.0, 300.0, 150.0]),
    ] {
        screen.push(part(left * wide, 40.0, 500.0 * wide, 250.0, 10.0, pane));
        for (row, length) in lengths.into_iter().enumerate() {
            let y = 80.0 + 24.0 * row as f32;
            screen.push(part((left + 26.0) * wide, y, length * wide, 8.0, 4.0, line));
        }
    }
    let band = container(app.view()).height(app.height() as f32);
    stack(screen)
        .push(container(band).align_bottom(Length::Fill))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

impl Driver {
    pub fn new(mut app: App, width: f32, height: f32) -> Self {
        if app.surface != Surface::Window {
            app.surface = Surface::Overlay(Size::new(width, height));
            app.height = app.needed_height();
        }
        let mut driver = Self {
            app,
            size: Size::new(width, height),
            cache: Some(Cache::default()),
            cursor: mouse::Cursor::Unavailable,
            clock: Instant::now(),
        };
        driver.wait(0.0);
        driver
    }

    fn interface<T>(
        &mut self,
        work: impl FnOnce(&mut UserInterface<'_, Message, iced::Theme, Renderer>, &mut Renderer) -> T,
    ) -> T {
        with_renderer(|renderer| {
            let cache = self.cache.take().unwrap_or_default();
            let view = screen(&self.app, self.size);
            let mut interface = UserInterface::build(view, self.size, cache, renderer);
            let result = work(&mut interface, renderer);
            self.cache = Some(interface.into_cache());
            result
        })
    }

    /// Sends events to the controls, then does what they ask for. The tasks are
    /// left out: they would touch the computer. Whether a control took the last
    /// event.
    fn act(&mut self, events: &[Event]) -> bool {
        let cursor = self.cursor;
        let mut messages = Vec::new();
        let taken = self.interface(|interface, renderer| {
            let clipboard = &mut clipboard::Null;
            let (_, statuses) =
                interface.update(events, cursor, renderer, clipboard, &mut messages);
            statuses.last() == Some(&Status::Captured)
        });
        for message in messages {
            let _ = self.app.update(message);
        }
        taken
    }

    /// Lets time go by, frame after frame.
    pub fn wait(&mut self, seconds: f32) {
        let frames = (seconds / 0.016).ceil() as u32;
        for _ in 0..=frames {
            let frame = window::Event::RedrawRequested(self.clock);
            self.act(&[Event::Window(frame)]);
            self.clock += Duration::from_millis(16);
        }
    }

    pub fn point_at(&mut self, x: f32, y: f32) {
        let position = Point::new(x, y);
        self.cursor = mouse::Cursor::Available(position);
        self.act(&[Event::Mouse(mouse::Event::CursorMoved { position })]);
    }

    pub fn hold(&mut self) {
        let button = mouse::Button::Left;
        self.act(&[Event::Mouse(mouse::Event::ButtonPressed(button))]);
    }

    pub fn click(&mut self, x: f32, y: f32) {
        self.point_at(x, y);
        self.hold();
        let button = mouse::Button::Left;
        self.act(&[Event::Mouse(mouse::Event::ButtonReleased(button))]);
    }

    pub fn right_click(&mut self, x: f32, y: f32) {
        self.point_at(x, y);
        let button = mouse::Button::Right;
        self.act(&[Event::Mouse(mouse::Event::ButtonPressed(button))]);
        self.act(&[Event::Mouse(mouse::Event::ButtonReleased(button))]);
        self.wait(0.05);
    }

    /// Something that only the controls hear.
    pub fn tell(&mut self, event: keyboard::Event) {
        self.act(&[Event::Keyboard(event)]);
    }

    pub fn wheel(&mut self, lines: f32) {
        let delta = mouse::ScrollDelta::Lines { x: 0.0, y: lines };
        self.act(&[Event::Mouse(mouse::Event::WheelScrolled { delta })]);
    }

    /// Presses a key: the controls first, then the hand.
    pub fn press(&mut self, key: Key, code: key::Code, modifiers: Modifiers) {
        let text = match &key {
            Key::Character(text) => Some(text.clone()),
            Key::Named(key::Named::Space) => Some(" ".into()),
            _ => None,
        };
        let event = keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: key::Physical::Code(code),
            location: Location::Standard,
            modifiers,
            text,
            repeat: false,
        };
        if !self.act(&[Event::Keyboard(event.clone())]) {
            let _ = self.app.update(Message::Key(event));
        }
    }

    pub fn named(&mut self, key: key::Named, code: key::Code) {
        self.press(Key::Named(key), code, Modifiers::empty());
    }

    pub fn write(&mut self, text: &str) {
        for letter in text.chars() {
            let key = Key::Character(letter.to_string().into());
            self.press(key, key::Code::KeyA, Modifiers::empty());
        }
    }

    /// Goes to the next control, as Tab does.
    pub fn tab(&mut self) {
        let mut operation: Box<dyn Operation<()>> = Box::new(focusable::focus_next());
        self.interface(|interface, renderer| {
            loop {
                interface.operate(renderer, &mut operation::black_box(operation.as_mut()));
                match operation.finish() {
                    Outcome::Chain(next) => operation = next,
                    Outcome::None | Outcome::Some(()) => break,
                }
            }
        });
    }

    /// Puts the keyboard on this control.
    pub fn focus(&mut self, id: &'static str) {
        let mut operation = focusable::focus::<()>(Id::new(id));
        self.interface(|interface, renderer| interface.operate(renderer, &mut operation));
    }

    /// Draws the part of the picture that is seen from close, as the thread does
    /// that no test runs.
    pub fn draw_picture(&mut self) {
        let Some(card) = self.app.close_up.as_ref().map(|open| open.card.id) else {
            return;
        };
        while let Some(zoom) = self.app.picture() {
            zoom.is_busy = false;
            let Some(wish) = zoom.wish() else {
                return;
            };
            let part = zoom.whole.draw(&wish);
            let _ = self.app.update(Message::Drawn(card, part));
        }
    }

    /// Every control the keyboard can reach, with its place, and whether it has
    /// the keyboard.
    pub fn stops(&mut self) -> Vec<(Rectangle, bool)> {
        struct Stops(Vec<(Rectangle, bool)>);
        impl Operation for Stops {
            fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
                operate(self);
            }

            fn focusable(&mut self, _: Option<&Id>, bounds: Rectangle, state: &mut dyn Focusable) {
                self.0.push((bounds, state.is_focused()));
            }
        }
        let mut stops = Stops(Vec::new());
        self.interface(|interface, renderer| interface.operate(renderer, &mut stops));
        stops.0
    }

    /// The screen as pixels, `scale` of them for one.
    pub fn picture(&mut self, scale: f32) -> (Size<u32>, Vec<u8>) {
        let theme = super::theme();
        let cursor = self.cursor;
        let size = Size::new(
            (self.size.width * scale).round() as u32,
            (self.size.height * scale).round() as u32,
        );
        let pixels = self.interface(|interface, renderer| {
            let style = Style {
                text_color: Color::BLACK,
            };
            // What floats has its place after an update only.
            let clipboard = &mut clipboard::Null;
            let _ = interface.update(&[], cursor, renderer, clipboard, &mut Vec::new());
            interface.draw(renderer, &theme, &style, cursor);
            renderer.screenshot(size, scale, theme.palette().background)
        });
        (size, pixels)
    }
}
