//! What a card looks like. Lengths are those of the design, where a card is 190
//! by 190 and the raised one 270 by 222.

use super::fit::{fit, measure};
use super::look::{Ink, Look, mix};
use super::press::paint;
use colony_ui::contrast_on;
use colony_ui::fonts::icon_font;
use iced::advanced::graphics::geometry::Fill;
use iced::advanced::image::{FilterMethod, Handle, Image, Renderer as _};
use iced::advanced::renderer::{Quad, Renderer as _};
use iced::advanced::text::{self, Renderer as _};
use iced::widget::canvas::fill::Rule;
use iced::widget::canvas::{LineDash, Path, Stroke, Style};
use iced::{
    Background, Color, Font, Gradient, Pixels, Point, Radians, Rectangle, Renderer, Size, border,
    gradient,
};
use std::borrow::Cow;

/// One card of the hand.
#[derive(Debug, Clone, PartialEq)]
pub struct Leaf<'a> {
    /// The same card has the same key from one frame to the next.
    pub key: u64,
    /// Its place in the hand, from 1.
    pub number: Option<usize>,
    /// Whether it is pinned. `None` for what is not a copy.
    pub pinned: Option<bool>,
    pub face: Face<'a>,
    /// The last line.
    pub note: String,
    /// The last line of the raised card, which has more room.
    pub long_note: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Face<'a> {
    Text(&'a str),
    Link {
        host: &'a str,
        path: &'a str,
    },
    Colour {
        code: &'a str,
        color: Color,
    },
    Picture {
        title: Cow<'a, str>,
        picture: Picture<'a>,
    },
    Files {
        title: String,
        count: usize,
        /// Some of them are not there any more.
        lost: bool,
    },
    /// Something to do, before there are cards.
    Step {
        /// A sign of Font Awesome.
        icon: char,
        title: String,
        words: String,
        action: Option<String>,
    },
    /// The outline of a card that is not there.
    Ghost(Option<String>),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Picture<'a> {
    /// Being read.
    Coming,
    /// Damaged, or too large to be decoded.
    Missing,
    Ready {
        small: &'a Handle,
        /// Of the small picture.
        size: Size,
        /// Of the whole one.
        whole: Size,
    },
}

/// What a card can be asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Body,
    Pin,
    Delete,
}

/// How a card stands at this moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub bounds: Rectangle,
    /// From 0 to 1: how much it has risen.
    pub risen: f32,
    /// From 0 to 1: the pointer is on it.
    pub hover: f32,
    /// The part under the pointer.
    pub under: Option<Part>,
    pub pressed: bool,
    pub chosen: bool,
}

const SIDE: f32 = 18.0;
const INSET: f32 = 16.0;
const RADIUS: f32 = 14.0;
/// The centre of the number, from the corner, and its radius.
const BADGE: f32 = 24.0;
const BADGE_RADIUS: f32 = 13.0;
/// The first letters of a text are this far down.
const FIRST_LINE: f32 = 60.0;
const BODY: f32 = 15.0;
const SMALL_BODY: f32 = 13.0;
const NOTE: f32 = 11.0;
/// The square of a sign that can be pressed.
const SIGN: f32 = 22.0;

/// The height of the raised card. No text is longer, once cut.
const RAISED_HEIGHT: f32 = 222.0;
/// More than the raised card can show.
const MOST_LETTERS: usize = 420;
const MOST_LINES: usize = 12;

const PIN: char = '\u{f08d}';
const TRASH: char = '\u{f2ed}';
const BROKEN: char = '\u{f127}';

/// The place of the signs of a card.
pub fn sign(look: &Look, pose: &Pose, part: Part) -> Rectangle {
    let place = Place::of(look, pose);
    let side = look.px(SIGN);
    let steps = if part == Part::Pin { 1.0 } else { 2.0 };
    Rectangle {
        x: pose.bounds.x + pose.bounds.width - look.px(SIDE - 5.0) - side * steps,
        y: place.note - look.px(4.0) - side / 2.0,
        width: side,
        height: side,
    }
}

/// The part of a card under a point.
pub fn part_at(look: &Look, leaf: &Leaf<'_>, pose: &Pose, point: Point) -> Option<Part> {
    if !pose.bounds.contains(point) {
        return None;
    }
    let signs = [Part::Pin, Part::Delete].into_iter();
    let found = signs
        .filter(|_| leaf.pinned.is_some())
        .find(|part| sign(look, pose, *part).contains(point));
    Some(found.unwrap_or(Part::Body))
}

/// The lines on which the words of a card stand, in the window.
#[derive(Clone, Copy)]
struct Place {
    title: f32,
    note: f32,
    /// Where a picture ends.
    picture: f32,
}

impl Place {
    fn of(look: &Look, pose: &Pose) -> Self {
        let bottom = pose.bounds.y + pose.bounds.height;
        let up = |low: f32, high: f32| bottom - look.px(low + (high - low) * pose.risen);
        Self {
            title: up(38.0, 32.0),
            note: up(20.0, 13.0),
            picture: up(62.0, 56.0),
        }
    }
}

/// Draws a card. `clip` is what can be seen of the hand.
pub fn draw(renderer: &mut Renderer, look: &Look, leaf: &Leaf<'_>, pose: &Pose, clip: Rectangle) {
    // The edge is on the line, half of it outside.
    let Some(seen) = pose.bounds.expand(look.px(3.0)).intersection(&clip) else {
        return;
    };
    let fill = mix(look.card, look.raised, pose.risen.max(0.4 * pose.hover));
    let fill = mix(fill, look.line, 0.3 * pose.hover * pose.risen);
    let mut pen = Pen {
        renderer,
        look,
        ink: look.on(if pose.chosen { look.raised } else { look.card }),
        fill,
        pose,
        place: Place::of(look, pose),
        clip: seen,
    };
    pen.layer(|pen| {
        pen.ground(matches!(leaf.face, Face::Ghost(_)));
        pen.face(leaf);
        pen.note(leaf);
    });
    let is_square = match &leaf.face {
        Face::Picture { .. } => true,
        Face::Colour { color, .. } => color.a < 1.0,
        _ => false,
    };
    if is_square {
        pen.layer(|pen| pen.mat());
    }
    pen.layer(|pen| {
        if let Some(number) = leaf.number {
            pen.badge(number);
        }
        if let Some(pinned) = leaf.pinned {
            pen.signs(pinned);
        }
    });
}

/// Lines are cut after a hyphen, which would leave the "--" of "--locked" alone at
/// the end of a line. An invisible sign keeps the start of such a word whole.
fn with_whole_options(words: &str) -> String {
    const JOINER: char = '\u{2060}';
    let mut joined = String::with_capacity(words.len());
    let mut is_start = true;
    for letter in words.chars() {
        joined.push(letter);
        if is_start && letter == '-' {
            joined.push(JOINER);
        } else {
            is_start = letter.is_whitespace();
        }
    }
    joined
}

/// A line is cut after its indent when its first word is long, which would leave
/// an empty line above it. No-break spaces hold the two together, half as many
/// because a card is narrow.
fn with_held_indent(line: &str) -> String {
    let words = line.trim_start();
    let indent = &line[..line.len() - words.len()];
    let width: usize = indent
        .chars()
        .map(|space| if space == '\t' { 4 } else { 1 })
        .sum();
    "\u{a0}".repeat(width.div_ceil(2)) + words
}

struct Pen<'a> {
    renderer: &'a mut Renderer,
    look: &'a Look,
    ink: Ink,
    fill: Color,
    pose: &'a Pose,
    place: Place,
    clip: Rectangle,
}

/// Where the letters of a line are held.
#[derive(Clone, Copy)]
enum Hold {
    Left(f32),
    Centre(f32),
}

impl Pen<'_> {
    /// Draws above what is there already.
    fn layer(&mut self, draw: impl FnOnce(&mut Pen<'_>)) {
        self.within(self.clip, draw);
    }

    /// The same, in a part of the card. The software renderer cuts a text or a
    /// picture at the edge of its layer only, and only when it is told that it
    /// goes over it: hence the `INFINITE` of the texts.
    fn within(&mut self, clip: Rectangle, draw: impl FnOnce(&mut Pen<'_>)) {
        let (look, ink, fill, pose, place) =
            (self.look, self.ink, self.fill, self.pose, self.place);
        self.renderer.with_layer(clip, |renderer| {
            draw(&mut Pen {
                renderer,
                look,
                ink,
                fill,
                pose,
                place,
                clip,
            });
        });
    }

    /// One line of letters that stand on `base`.
    fn line(&mut self, words: String, font: Font, size: f32, color: Color, hold: Hold, base: f32) {
        let size = self.look.size(size);
        let (x, align_x) = match hold {
            Hold::Left(x) => (x, text::Alignment::Left),
            Hold::Centre(x) => (x, text::Alignment::Center),
        };
        self.renderer.fill_text(
            text::Text {
                content: words,
                bounds: Size::new(f32::INFINITY, size * 1.3),
                size: Pixels(size),
                line_height: text::LineHeight::default(),
                font,
                align_x,
                align_y: iced::alignment::Vertical::Top,
                shaping: text::Shaping::Advanced,
                wrapping: text::Wrapping::None,
            },
            // The letters of JetBrains Mono stand one size below the top.
            Point::new(x, base - size * 1.01),
            color,
            Rectangle::INFINITE,
        );
    }

    fn quad(&mut self, bounds: Rectangle, radius: f32, fill: Color) {
        let quad = Quad {
            bounds,
            border: border::rounded(radius),
            ..Quad::default()
        };
        self.renderer.fill_quad(quad, fill);
    }

    /// A line of a card, shortened in the middle if it is too long.
    fn fitted(&mut self, words: &str, font: Font, size: f32, color: Color, base: f32, room: f32) {
        let words = fit(words, font, self.look.size(size), room, 1);
        let left = Hold::Left(self.left());
        self.line(words, font, size, color, left, base);
    }

    fn left(&self) -> f32 {
        self.pose.bounds.x + self.look.px(SIDE)
    }

    /// The width that words can take.
    fn room(&self) -> f32 {
        (self.pose.bounds.width - 2.0 * self.look.px(SIDE)).max(1.0)
    }

    fn ground(&mut self, is_ghost: bool) {
        let (look, pose) = (self.look, self.pose);
        let radius = look.px(RADIUS);
        if is_ghost {
            let color = mix(look.line, look.accent, pose.risen * 0.6);
            paint(self.renderer, pose.bounds, |frame| {
                let size = frame.size();
                let inner = Size::new(size.width - 2.0, size.height - 2.0);
                let outline =
                    Path::rounded_rectangle(Point::new(1.0, 1.0), inner, border::radius(radius));
                let dashes = [look.px(6.0), look.px(6.0)];
                let stroke = Stroke {
                    line_dash: LineDash {
                        segments: &dashes,
                        offset: 0,
                    },
                    ..Stroke::default().with_color(color).with_width(1.5)
                };
                frame.stroke(&outline, stroke);
            });
            return;
        }
        let quiet = mix(look.line, look.accent, 0.45 * pose.hover);
        let width = 1.0 + (look.px(3.0).round() - 1.0) * pose.risen;
        let width = if look.strong { width.max(1.5) } else { width };
        let quad = Quad {
            bounds: pose.bounds.expand(width / 2.0),
            border: border::rounded(radius)
                .color(mix(quiet, look.accent, pose.risen))
                .width(width),
            ..Quad::default()
        };
        let pressed = if pose.pressed && pose.under == Some(Part::Body) {
            0.14
        } else {
            0.0
        };
        self.renderer
            .fill_quad(quad, mix(self.fill, look.accent, pressed));
    }

    fn face(&mut self, leaf: &Leaf<'_>) {
        match &leaf.face {
            Face::Text(start) => self.text(start),
            Face::Link { host, path } => self.link(host, path),
            Face::Colour { code, color } => self.colour(code, *color),
            Face::Picture { title, picture } => self.picture(title, *picture),
            Face::Files { title, count, lost } => self.files(title, *count, *lost),
            Face::Step {
                icon,
                title,
                words,
                action,
            } => self.step(*icon, title, words, action.as_deref()),
            Face::Ghost(words) => {
                if let Some(words) = words {
                    let top = self.pose.bounds.y + self.look.px(FIRST_LINE - BODY);
                    self.body(words, top, self.place.title);
                }
            }
        }
    }

    fn title(&mut self, title: &str) {
        let (color, size) = if self.pose.chosen {
            (self.ink.heading, 14.0)
        } else {
            (self.ink.text, BODY)
        };
        let room = self.room();
        let font = self.look.typo.bold;
        self.fitted(title, font, size, color, self.place.title, room);
    }

    fn note(&mut self, leaf: &Leaf<'_>) {
        let words = if self.pose.chosen {
            &leaf.long_note
        } else {
            &leaf.note
        };
        let signs = match leaf.pinned {
            None => 0.0,
            Some(pinned) if self.pose.hover > 0.0 || self.pose.chosen || pinned => {
                let count = if self.shows_signs() { 2.0 } else { 1.0 };
                self.look.px(SIGN * count - 4.0)
            }
            Some(_) => 0.0,
        };
        let color = if self.pose.chosen {
            self.ink.muted
        } else {
            self.ink.faint
        };
        let font = self.look.typo.regular;
        let room = self.room() - signs;
        self.fitted(words, font, NOTE, color, self.place.note, room);
    }

    fn text(&mut self, start: &str) {
        let top = self.pose.bounds.y + self.look.px(FIRST_LINE - BODY);
        let bottom = self.place.note - self.look.px(NOTE + 8.0);
        self.body(start, top, bottom);
    }

    /// Words on several lines from `top`, which fade out if `bottom` is not low
    /// enough for them. A long text is written smaller.
    fn body(&mut self, words: &str, top: f32, bottom: f32) {
        let look = self.look;
        let font = look.typo.regular;
        // The words do not move while the card rises.
        let room = self.room();
        let end = words
            .char_indices()
            .nth(MOST_LETTERS)
            .map_or(words.len(), |(index, _)| index);
        let lines = words[..end].lines().take(MOST_LINES);
        let words: Vec<String> = lines.map(with_held_indent).collect();
        let words = with_whole_options(&words.join("\n").replace('\t', "  "));

        let height = bottom - top;
        let taken = |size: f32| measure(&words, font, look.size(size), room).height;
        let is_short = taken(BODY) <= height + 1.0;
        let size = look.size(if is_short { BODY } else { SMALL_BODY });
        let line = size * 1.3;
        let lines = (height / line).floor().max(1.0);
        let shown = Rectangle {
            x: self.pose.bounds.x,
            y: top,
            width: self.pose.bounds.width,
            height: lines * line,
        };
        let goes_on = !is_short && taken(SMALL_BODY) > shown.height + 1.0;
        let color = self.ink.text;
        let Some(clip) = shown.intersection(&self.clip) else {
            return;
        };
        let left = self.left();
        self.within(clip, |pen| {
            pen.renderer.fill_text(
                text::Text {
                    content: words,
                    bounds: Size::new(room, look.px(RAISED_HEIGHT)),
                    size: Pixels(size),
                    line_height: text::LineHeight::default(),
                    font,
                    align_x: text::Alignment::Left,
                    align_y: iced::alignment::Vertical::Top,
                    shaping: text::Shaping::Advanced,
                    wrapping: text::Wrapping::WordOrGlyph,
                },
                Point::new(left, top),
                color,
                Rectangle::INFINITE,
            );
        });
        if goes_on {
            let fill = self.fill;
            let veil = gradient::Linear::new(Radians(std::f32::consts::PI))
                .add_stop(0.0, Color { a: 0.0, ..fill })
                .add_stop(0.9, fill);
            let last = Rectangle {
                x: self.left(),
                y: shown.y + shown.height - 1.6 * line,
                width: room + look.px(4.0),
                height: 1.6 * line + 1.0,
            };
            self.layer(|pen| {
                let quad = Quad {
                    bounds: last,
                    ..Quad::default()
                };
                let veil = Background::Gradient(Gradient::Linear(veil));
                pen.renderer.fill_quad(quad, veil);
            });
        }
    }

    fn link(&mut self, host: &str, path: &str) {
        let look = self.look;
        let bounds = self.pose.bounds;
        let bottom = bounds.y + bounds.height;
        // The three lines of the words, above the last one.
        let (host_line, path_line) = (bottom - look.px(78.0), bottom - look.px(57.0));
        let radius = look.px(16.0);
        let centre = Point::new(
            bounds.x + look.px(20.0) + radius,
            bounds.y
                + look
                    .px(FIRST_LINE)
                    .min(host_line - bounds.y - look.px(38.0)),
        );
        if centre.y > bounds.y + radius {
            self.globe(centre, radius);
        }
        let room = self.room();
        let (title, second) = if self.pose.chosen {
            (self.ink.heading, self.ink.muted)
        } else {
            (self.ink.text, self.ink.muted)
        };
        self.fitted(host, look.typo.bold, BODY, title, host_line, room);
        self.fitted(path, look.typo.regular, 13.0, second, path_line, room);
    }

    fn globe(&mut self, centre: Point, radius: f32) {
        let look = self.look;
        let area = Rectangle {
            x: centre.x - radius - look.px(3.0),
            y: centre.y - radius - look.px(3.0),
            width: 2.0 * (radius + look.px(3.0)),
            height: 2.0 * (radius + look.px(3.0)),
        };
        paint(self.renderer, area, |frame| {
            let middle = frame.center();
            let line = |width: f32| {
                Stroke::default()
                    .with_color(look.link)
                    .with_width(look.px(width))
            };
            frame.stroke(&Path::circle(middle, radius), line(3.0));
            let meridians = Path::new(|path| {
                path.move_to(Point::new(middle.x - radius, middle.y));
                path.line_to(Point::new(middle.x + radius, middle.y));
                for side in [-1.0, 1.0] {
                    path.move_to(Point::new(middle.x, middle.y - radius));
                    path.quadratic_curve_to(
                        Point::new(middle.x + side * radius * 0.75, middle.y),
                        Point::new(middle.x, middle.y + radius),
                    );
                }
            });
            frame.stroke(&meridians, line(2.0));
        });
    }

    /// The part of a card that a picture or a colour takes.
    fn window(&self) -> Rectangle {
        let inset = self.look.px(INSET);
        let bounds = self.pose.bounds;
        Rectangle {
            x: bounds.x + inset,
            y: bounds.y + inset,
            width: (bounds.width - 2.0 * inset).max(1.0),
            height: (self.place.picture - bounds.y - inset).max(1.0),
        }
    }

    fn colour(&mut self, code: &str, color: Color) {
        let window = self.window();
        let radius = self.look.px(8.0);
        if color.a < 1.0 {
            self.chequers(window);
        }
        let quad = Quad {
            bounds: window,
            // It shows on a card of the same colour too.
            border: border::rounded(radius)
                .color(mix(color, contrast_on(self.fill), 0.18))
                .width(1.0),
            ..Quad::default()
        };
        self.renderer
            .with_layer(self.clip, |renderer| renderer.fill_quad(quad, color));
        self.title(code);
    }

    /// What shows through a transparent colour.
    fn chequers(&mut self, window: Rectangle) {
        let side = self.look.px(12.0);
        paint(self.renderer, window, |frame| {
            frame.fill_rectangle(Point::ORIGIN, window.size(), Color::WHITE);
            let squares = Path::new(|path| {
                let (columns, rows) = (window.width / side, window.height / side);
                for row in 0..rows.ceil() as u16 {
                    for column in (row % 2..columns.ceil() as u16).step_by(2) {
                        let at = Point::new(f32::from(column) * side, f32::from(row) * side);
                        let size = Size::new(
                            side.min(window.width - at.x),
                            side.min(window.height - at.y),
                        );
                        path.rectangle(at, size);
                    }
                }
            });
            frame.fill(&squares, Color::from_rgb(0.72, 0.72, 0.72));
        });
    }

    fn picture(&mut self, title: &str, picture: Picture<'_>) {
        let window = self.window();
        let ground = mix(self.fill, self.look.line, 0.6);
        self.quad(window, self.look.px(8.0), ground);
        match picture {
            Picture::Ready { small, size, whole } => {
                let covers = whole.width >= window.width && whole.height >= window.height;
                let scales = (window.width / size.width, window.height / size.height);
                let scale = if covers {
                    scales.0.max(scales.1)
                } else {
                    scales.0.min(scales.1).min(1.0)
                };
                let drawn = Size::new(size.width * scale, size.height * scale);
                let bounds = Rectangle {
                    x: window.x + (window.width - drawn.width) / 2.0,
                    // A page that is cut shows its top.
                    y: window.y + ((window.height - drawn.height) / 2.0).max(0.0),
                    width: drawn.width,
                    height: drawn.height,
                };
                if let Some(clip) = window.intersection(&self.clip) {
                    let image = Image::new(small.clone()).filter_method(FilterMethod::Linear);
                    self.within(clip, |pen| pen.renderer.draw_image(image, bounds, bounds));
                }
            }
            Picture::Missing => {
                let color = mix(ground, self.ink.muted, 0.7);
                let base = window.center_y() + self.look.px(9.0);
                self.sign_at(BROKEN, 26.0, color, window.center_x(), base);
            }
            Picture::Coming => {}
        }
        self.title(title);
    }

    fn sign_at(&mut self, sign: char, size: f32, color: Color, x: f32, base: f32) {
        self.line(
            sign.to_string(),
            icon_font(),
            size,
            color,
            Hold::Centre(x),
            base,
        );
    }

    fn files(&mut self, title: &str, count: usize, lost: bool) {
        let look = self.look;
        let bounds = self.pose.bounds;
        // The stack of the design is 106 high under the edge of the card.
        let room = self.place.title - look.px(BODY) - bounds.y;
        let unit = (look.px(1.0 + 0.22 * self.pose.risen)).min(room / 128.0);
        let sheets = &look.sheets[3 - count.clamp(1, 3)..];
        let first = Point::new(bounds.x + look.px(28.0), bounds.y + 24.0 * unit);
        for (index, color) in sheets.iter().enumerate() {
            let step = index as f32;
            let sheet = Rectangle {
                x: first.x + 14.0 * unit * step,
                y: first.y + 11.0 * unit * step,
                width: 62.0 * unit,
                height: 78.0 * unit,
            };
            let fill = if lost {
                mix(*color, self.fill, 0.55)
            } else {
                *color
            };
            // Each one covers the last.
            self.quad(sheet, 5.0 * unit, fill);
        }
        self.title(title);
    }

    fn step(&mut self, icon: char, title: &str, words: &str, action: Option<&str>) {
        let look = self.look;
        let bounds = self.pose.bounds;
        let color = if self.pose.chosen {
            look.accent_on(look.raised)
        } else {
            self.ink.muted
        };
        let x = bounds.x + look.px(31.0);
        self.sign_at(icon, 20.0, color, x, bounds.y + look.px(42.0));
        let title_color = if self.pose.chosen {
            self.ink.heading
        } else {
            self.ink.text
        };
        let base = bounds.y + look.px(74.0);
        let room = self.room();
        self.fitted(title, look.typo.bold, 14.0, title_color, base, room);

        let top = base + look.px(8.0);
        let end = bounds.y + bounds.height - look.px(14.0);
        let button = look.px(26.0);
        let bottom = if action.is_some() {
            end - button - look.px(6.0)
        } else {
            end
        };
        self.paragraph(words, top, bottom);
        if let Some(action) = action {
            self.button(action, end - button, button);
        }
    }

    /// What a step does, drawn as a button. The whole card is the control.
    fn button(&mut self, label: &str, top: f32, height: f32) {
        let look = self.look;
        let font = look.typo.bold;
        let side = look.px(12.0);
        let label = fit(label, font, look.size(12.0), self.room() - 2.0 * side, 1);
        let width = measure(&label, font, look.size(12.0), f32::INFINITY).width + 2.0 * side;
        let bounds = Rectangle {
            x: self.left(),
            y: top,
            width,
            height,
        };
        let (fill, ink) = if self.pose.chosen {
            (look.accent, contrast_on(look.accent))
        } else {
            (mix(self.fill, look.line, 0.8), self.ink.text)
        };
        self.quad(bounds, height / 2.0, fill);
        let base = bounds.center_y() + look.px(4.5);
        let centre = Hold::Centre(bounds.center_x());
        self.line(label, font, 12.0, ink, centre, base);
    }

    /// Small words between a title and an action.
    fn paragraph(&mut self, words: &str, top: f32, bottom: f32) {
        let look = self.look;
        let font = look.typo.regular;
        let room = self.room();
        // A sentence is never cut: it is written smaller instead.
        let height = |size: f32| measure(words, font, look.size(size), room).height;
        let sizes = [12.0, 11.0, 10.0, 9.0, 8.0];
        let size = sizes
            .into_iter()
            .find(|size| height(*size) <= bottom - top)
            .unwrap_or(8.0);
        self.renderer.fill_text(
            text::Text {
                content: words.to_string(),
                bounds: Size::new(room, look.px(RAISED_HEIGHT)),
                size: Pixels(look.size(size)),
                line_height: text::LineHeight::default(),
                font,
                align_x: text::Alignment::Left,
                align_y: iced::alignment::Vertical::Top,
                shaping: text::Shaping::Advanced,
                wrapping: text::Wrapping::WordOrGlyph,
            },
            Point::new(self.left(), top),
            self.ink.muted,
            Rectangle::INFINITE,
        );
    }

    /// Rounds the corners of a picture, which iced cannot do when it cuts it, and
    /// of the chequers.
    fn mat(&mut self) {
        let window = self.window();
        let (fill, radius) = (self.fill, self.look.px(8.0));
        let area = window.expand(1.0);
        paint(self.renderer, area, |frame| {
            let mat = Path::new(|path| {
                path.rectangle(Point::ORIGIN, area.size());
                path.rounded_rectangle(Point::new(1.0, 1.0), window.size(), radius.into());
            });
            let fill = Fill {
                style: Style::Solid(fill),
                rule: Rule::EvenOdd,
            };
            frame.fill(&mat, fill);
        });
    }

    fn badge(&mut self, number: usize) {
        let look = self.look;
        let bounds = self.pose.bounds;
        let radius = look.px(BADGE_RADIUS);
        let centre = Point::new(
            bounds.x + bounds.width - look.px(BADGE),
            bounds.y + look.px(BADGE),
        );
        let disc = Rectangle {
            x: centre.x - radius,
            y: centre.y - radius,
            width: 2.0 * radius,
            height: 2.0 * radius,
        };
        let fill = mix(look.line, look.accent, self.pose.risen);
        self.quad(disc, radius, fill);
        // After nine there is no key for it.
        let (font, size, color) = match (self.pose.chosen, number) {
            (true, _) => (look.typo.bold, 13.0, contrast_on(look.accent)),
            (_, 1..=9) => (look.typo.bold, 13.0, look.on(look.line).text),
            _ => (look.typo.regular, 11.0, look.on(look.line).faint),
        };
        let size = if number > 99 { 10.0 } else { size };
        let base = centre.y + look.px(size * 0.37);
        self.line(
            number.to_string(),
            font,
            size,
            color,
            Hold::Centre(centre.x),
            base,
        );
    }

    fn shows_signs(&self) -> bool {
        self.pose.hover > 0.0 || self.pose.chosen
    }

    fn signs(&mut self, pinned: bool) {
        let look = self.look;
        let shown = if self.pose.chosen {
            1.0
        } else {
            self.pose.hover
        };
        for (part, sign_of) in [(Part::Pin, PIN), (Part::Delete, TRASH)] {
            let is_on = part == Part::Pin && pinned;
            let strength = if is_on { 1.0 } else { shown };
            if strength == 0.0 {
                continue;
            }
            let area = sign(look, self.pose, part);
            let is_under = self.pose.under == Some(part);
            if is_under {
                let pressed = if self.pose.pressed { 0.4 } else { 0.22 };
                self.quad(area, look.px(6.0), mix(self.fill, look.accent, pressed));
            }
            let color = if is_on {
                look.accent_on(self.fill)
            } else if is_under {
                self.ink.heading
            } else {
                mix(self.fill, self.ink.muted, strength)
            };
            let base = area.center_y() + look.px(4.0);
            self.sign_at(sign_of, 11.0, color, area.center_x(), base);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_start_of_an_option_is_not_cut() {
        assert_eq!(
            with_whole_options("a --b-c - d"),
            "a -\u{2060}-\u{2060}b-c -\u{2060} d"
        );
    }

    #[test]
    fn an_indent_stays_with_its_word() {
        assert_eq!(with_held_indent("    let a = 1;"), "\u{a0}\u{a0}let a = 1;");
        assert_eq!(with_held_indent("\tb  c"), "\u{a0}\u{a0}b  c");
        assert_eq!(with_held_indent("plain"), "plain");
        assert_eq!(with_held_indent(""), "");
    }
}
