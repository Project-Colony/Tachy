//! What a card looks like. Lengths are those of the design, where a card is 190
//! by 190 and the raised one 270 by 222.

use super::fit::{self, fit, fit_around, measure};
use super::look::{Ink, Look, mix};
use super::press::paint;
use crate::engine::search::Query;
use crate::i18n::{t, t_with};
use colony_ui::contrast_on;
use colony_ui::fonts::icon_font;
use iced::advanced::graphics::geometry::Fill;
use iced::advanced::image::{FilterMethod, Handle, Image, Renderer as _};
use iced::advanced::renderer::{Quad, Renderer as _};
use iced::advanced::text::{self, Renderer as _};
use iced::widget::canvas::fill::Rule;
use iced::widget::canvas::{LineDash, Path, Stroke, Style};
use iced::{
    Background, Color, Font, Gradient, Pixels, Point, Radians, Rectangle, Renderer, Size, Vector,
    border, gradient,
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
    /// The title and the last line have words of the card, which a search can have
    /// found, and not words of Tachy alone.
    pub has_own_title: bool,
    pub has_own_note: bool,
    /// The one that the user gave to a card that has no title of its own.
    pub name: Option<&'a str>,
    /// It is among those that are about to be erased.
    pub is_going: bool,
    /// The formatting of its text is kept too.
    pub is_formatted: bool,
    /// It is taken with others.
    pub is_lifted: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Face<'a> {
    Text(&'a str),
    Link {
        host: &'a str,
        path: &'a str,
        /// The words that led to it. Can be empty.
        title: &'a str,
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
        /// Of the first ones.
        names: &'a [String],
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
    /// The same, for a copy that was not kept, and why.
    Absent {
        icon: char,
        title: String,
        words: String,
    },
}

impl Face<'_> {
    /// Whether nobody can take it.
    pub fn is_outline(&self) -> bool {
        matches!(self, Self::Ghost(_) | Self::Absent { .. })
    }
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
    /// Brings it closer, or puts it back.
    Look,
    Pin,
    Delete,
}

/// How a card stands at this moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    /// Of the whole card.
    pub bounds: Rectangle,
    /// What can be seen of it: its left edge when it is folded.
    pub shown: Rectangle,
    /// From 0 to 1.
    pub folded: f32,
    /// From 0 to 1: how much it stands out to be erased.
    pub going: f32,
    /// From 0 to 1: how much it stands out to be taken with others.
    pub lifted: f32,
    /// Others are taken together, and Enter leaves this one out.
    pub is_left_out: bool,
    /// How many pinned cards there are, for the one that is above the others.
    pub stack: Option<usize>,
    /// From 0 to 1: how much it has risen.
    pub risen: f32,
    /// From 0 to 1: how close it is.
    pub grown: f32,
    /// Something else shows what it holds.
    pub is_covered: bool,
    /// From 0 to 1: the pointer is on it.
    pub hover: f32,
    /// The part under the pointer.
    pub under: Option<Part>,
    pub pressed: bool,
    pub chosen: bool,
    /// The size of the words of the steps, the same on all of them.
    pub words: f32,
}

const SIDE: f32 = 18.0;
const INSET: f32 = 16.0;
const RADIUS: f32 = 14.0;
/// The centre of the number, from the corner, and its radius.
const BADGE: f32 = 24.0;
const BADGE_RADIUS: f32 = 13.0;
/// The same for the sign of a text that has its formatting, on the left of it.
const FORMAT_RADIUS: f32 = 9.0;
const FORMAT_GAP: f32 = 5.0;
/// The first letters of a text are this far down.
const FIRST_LINE: f32 = 60.0;
const BODY: f32 = 15.0;
const SMALL_BODY: f32 = 13.0;
const NOTE: f32 = 11.0;
/// The square of a sign that can be pressed.
const SIGN: f32 = 22.0;
/// Between the two signs, so that one is not pressed for the other.
const BETWEEN_SIGNS: f32 = 6.0;

/// What the last line of a card needs, from the bottom.
pub const LAST_LINE: f32 = 28.0;

/// The height of the raised card. No text is longer, once cut.
const RAISED_HEIGHT: f32 = 222.0;
/// More than the raised card can show.
const MOST_LETTERS: usize = 420;
const MOST_LINES: usize = 12;

const CLOSER: char = '\u{f077}';
const BACK: char = '\u{f078}';
const PIN: char = '\u{f08d}';
const TRASH: char = '\u{f2ed}';
const PICTURE: char = '\u{f03e}';
/// The letter of a font.
const FORMATTED: char = '\u{f031}';

/// The place of the signs of a card.
pub fn sign(look: &Look, pose: &Pose, part: Part) -> Rectangle {
    let place = Place::of(look, pose);
    let side = look.px(SIGN);
    let before = match part {
        Part::Pin | Part::Body => 0.0,
        Part::Delete => 1.0,
        Part::Look => 2.0,
    };
    let from_right = side + before * (side + look.px(BETWEEN_SIGNS));
    Rectangle {
        x: pose.bounds.x + pose.bounds.width - look.px(SIDE - 5.0) - from_right,
        y: place.note - look.px(4.0) - side / 2.0,
        width: side,
        height: side,
    }
}

/// The lines of a step: its sign, the top of its title, and its button from the
/// bottom.
const STEP_ICON: f32 = 36.0;
const STEP_TITLE: f32 = 46.0;
const STEP_TITLE_SIZE: f32 = 14.0;
const STEP_BUTTON: f32 = 26.0;
const STEP_END: f32 = 14.0;

/// How far under the top of a title its words start.
fn title_height(look: &Look, title: &str, room: f32) -> f32 {
    let size = look.size(STEP_TITLE_SIZE);
    measure(title, look.typo.bold, size, room).height + look.px(4.0)
}

/// The largest size at which the words of every step fit in a card of this size.
/// A sentence is never cut.
pub fn words_of_steps(look: &Look, leaves: &[Leaf<'_>], card: Size) -> f32 {
    let room = (card.width - 2.0 * look.px(SIDE)).max(1.0);
    let fits = |size: f32| {
        leaves.iter().all(|leaf| {
            let Face::Step {
                title,
                words,
                action,
                ..
            } = &leaf.face
            else {
                return true;
            };
            let button = if action.is_some() {
                STEP_BUTTON + 4.0
            } else {
                0.0
            };
            let taken = look.px(STEP_TITLE + STEP_END + button) + title_height(look, title, room);
            let words = measure(words, look.typo.regular, look.size(size), room);
            taken + words.height <= card.height
        })
    };
    let sizes = [12.0, 11.0, 10.0, 9.0];
    sizes.into_iter().find(|size| fits(*size)).unwrap_or(8.0)
}

/// The part of a card under a point.
pub fn part_at(look: &Look, leaf: &Leaf<'_>, pose: &Pose, point: Point) -> Option<Part> {
    if !pose.shown.contains(point) {
        return None;
    }
    if leaf.pinned.is_none() || pose.folded > 0.5 {
        return Some(Part::Body);
    }
    let place = |part| sign(look, pose, part);
    let signs = [Part::Pin, Part::Delete, Part::Look];
    let under = signs.into_iter().find(|part| place(*part).contains(point));
    let all = place(Part::Pin).union(&place(Part::Look));
    match under {
        // Between them, a click means neither the card nor a sign.
        None if all.contains(point) => None,
        None => Some(Part::Body),
        sign => sign,
    }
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

/// Draws a card, with a mark on what was searched for. `clip` is what can be seen
/// of the hand.
pub fn draw(
    renderer: &mut Renderer,
    look: &Look,
    leaf: &Leaf<'_>,
    pose: &Pose,
    query: &Query,
    clip: Rectangle,
) {
    // The edge is on the line, half of it outside.
    let Some(seen) = pose.shown.expand(look.px(3.0)).intersection(&clip) else {
        return;
    };
    let fill = mix(look.card, look.raised, pose.risen.max(0.4 * pose.hover));
    let fill = mix(fill, look.line, 0.3 * pose.hover * pose.risen);
    let mut pen = Pen {
        renderer,
        look,
        // An outline has no ground of its own.
        ink: look.on(match (leaf.face.is_outline(), pose.chosen) {
            (true, _) => look.ground,
            (_, true) => look.raised,
            (_, false) => look.card,
        }),
        fill,
        pose,
        place: Place::of(look, pose),
        query,
        clip: seen,
    };
    pen.layer(|pen| pen.ground(&leaf.face));
    if pose.folded > 0.0 {
        pen.fold(leaf);
        return;
    }
    pen.contents(leaf);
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
    query: &'a Query,
    clip: Rectangle,
}

/// Where the letters of a line are held.
#[derive(Clone, Copy)]
enum Hold {
    Left(f32),
    Centre(f32),
}

impl Pen<'_> {
    /// Everything on the ground of the card.
    fn contents(&mut self, leaf: &Leaf<'_>) {
        let is_covered = self.pose.is_covered;
        self.layer(|pen| {
            if !is_covered {
                pen.face(leaf);
            }
            pen.note(leaf);
        });
        let is_square = !is_covered
            && match &leaf.face {
                Face::Picture { .. } => true,
                Face::Colour { color, .. } => color.a < 1.0,
                _ => false,
            };
        if is_square {
            self.layer(|pen| pen.mat());
        }
        self.layer(|pen| {
            if let Some(number) = leaf.number {
                pen.badge(number);
            }
            if leaf.is_formatted {
                pen.format(leaf.number.is_some());
            }
            if let Some(pinned) = leaf.pinned {
                pen.signs(pinned);
            }
        });
    }

    /// Draws above what is there already.
    fn layer(&mut self, draw: impl FnOnce(&mut Pen<'_>)) {
        self.within(self.clip, draw);
    }

    /// The same, in a part of the card. The software renderer cuts a text or a
    /// picture at the edge of its layer only, and only when it is told that it
    /// goes over it: hence the `INFINITE` of the texts.
    fn within(&mut self, clip: Rectangle, draw: impl FnOnce(&mut Pen<'_>)) {
        let (look, ink, fill, pose, place, query) = (
            self.look, self.ink, self.fill, self.pose, self.place, self.query,
        );
        self.renderer.with_layer(clip, |renderer| {
            draw(&mut Pen {
                renderer,
                look,
                ink,
                fill,
                pose,
                place,
                query,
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
        self.fitted_at(self.left(), words, font, size, color, base, room);
    }

    /// The same for words of Tachy, which nobody searched for.
    fn plain(&mut self, words: &str, font: Font, size: f32, color: Color, base: f32, room: f32) {
        let words = fit(words, font, self.look.size(size), room, 1);
        self.line(words, font, size, color, Hold::Left(self.left()), base);
    }

    #[expect(clippy::too_many_arguments, reason = "a line has all of these")]
    fn fitted_at(
        &mut self,
        left: f32,
        words: &str,
        font: Font,
        size: f32,
        mut color: Color,
        base: f32,
        room: f32,
    ) {
        let letters = self.look.size(size);
        let mut shown = fit(words, font, letters, room, 1);
        let mut marks = self.query.marks(&shown);
        if marks.is_empty()
            && let Some(part) = self.query.marks(words).first()
        {
            shown = fit_around(words, part, font, letters, room);
            marks = self.query.marks(&shown);
        }
        if !marks.is_empty() {
            color = if self.pose.chosen {
                self.ink.heading
            } else {
                self.ink.text
            };
            let places = fit::places(&shown, &marks, font, letters, f32::INFINITY);
            self.marks(&places, Vector::new(left, base - letters * 1.01));
        }
        self.line(shown, font, size, color, Hold::Left(left), base);
    }

    /// What was searched for, marked behind its letters and under them.
    fn marks(&mut self, places: &[Rectangle], at: Vector) {
        let look = self.look;
        let (mark, under) = (look.mark_on(self.fill), look.accent_on(self.fill));
        for place in places {
            let place = *place + at;
            let bar = Rectangle {
                y: place.y + place.height - look.px(1.5),
                height: look.px(1.5),
                ..place
            };
            self.quad(place, 0.0, mark);
            self.quad(bar, 0.0, under);
        }
    }

    fn left(&self) -> f32 {
        self.pose.bounds.x + self.look.px(SIDE)
    }

    /// The width that words can take.
    fn room(&self) -> f32 {
        (self.pose.bounds.width - 2.0 * self.look.px(SIDE)).max(1.0)
    }

    fn ground(&mut self, face: &Face<'_>) {
        let (look, pose) = (self.look, self.pose);
        let radius = look.px(RADIUS);
        if face.is_outline() {
            // One that has something to say stands out a little more.
            let edge = match face {
                Face::Absent { .. } => mix(look.line, self.ink.muted, 0.5),
                _ => look.line,
            };
            let color = mix(edge, look.accent, pose.risen * 0.6);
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
        let width = width.max(1.0 + look.px(1.0) * pose.going.max(pose.lifted));
        let raised = if pose.is_left_out {
            // As thick, or nobody would see where the arrows are.
            mix(self.fill, self.ink.text, 0.55)
        } else {
            look.accent
        };
        let edge = mix(quiet, raised, pose.risen);
        let edge = mix(edge, look.accent, pose.lifted);
        let quad = Quad {
            bounds: pose.shown.expand(width / 2.0),
            border: border::rounded(radius.min(pose.shown.width / 2.0))
                .color(mix(edge, look.error, pose.going))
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
            Face::Text(start) => {
                self.name(leaf);
                self.text(start);
            }
            Face::Link { host, path, title } => {
                self.name(leaf);
                self.link(host, path, title);
            }
            Face::Colour { code, color } => self.colour(code, *color),
            Face::Picture { title, picture } => {
                self.picture(*picture);
                self.title(title, leaf.has_own_title);
            }
            Face::Files {
                title,
                names,
                count,
                lost,
            } => {
                self.files(names, *count, *lost);
                self.title(title, leaf.has_own_title);
            }
            Face::Step {
                icon,
                title,
                words,
                action,
            } => self.step(*icon, title, words, action.as_deref()),
            Face::Absent { icon, title, words } => self.absent(*icon, title, words),
            Face::Ghost(words) => {
                if let Some(words) = words {
                    let top = self.pose.bounds.y + self.look.px(FIRST_LINE - BODY);
                    self.body(words, top, self.place.title);
                }
            }
        }
    }

    /// The name of a card without a title, beside its number.
    fn name(&mut self, leaf: &Leaf<'_>) {
        let Some(name) = leaf.name else {
            return;
        };
        let color = if self.pose.chosen {
            self.ink.heading
        } else {
            self.ink.text
        };
        let mut signs = 0.0;
        if leaf.number.is_some() {
            signs = BADGE + BADGE_RADIUS + 6.0 - SIDE;
        }
        if leaf.is_formatted {
            signs += 2.0 * FORMAT_RADIUS + FORMAT_GAP;
        }
        let signs = self.look.px(signs);
        let base = self.pose.bounds.y + self.look.px(BADGE + 5.0);
        let room = (self.room() - signs).max(1.0);
        self.fitted(name, self.look.typo.bold, SMALL_BODY, color, base, room);
    }

    /// A pinned card on its way to its edge: what it shows fades out. The edge
    /// above the others says how many there are.
    fn fold(&mut self, leaf: &Leaf<'_>) {
        let (look, pose) = (self.look, self.pose);
        let inside = pose.shown.shrink(1.5);
        let veil = (pose.folded * 1.8).min(1.0);
        if veil < 1.0
            && let Some(clip) = inside.intersection(&self.clip)
        {
            let whole = Pose {
                folded: 0.0,
                shown: pose.bounds,
                ..*pose
            };
            self.within(clip, |pen| {
                let mut pen = Pen {
                    renderer: &mut *pen.renderer,
                    pose: &whole,
                    ..*pen
                };
                pen.contents(leaf);
                pen.layer(|pen| {
                    let fill = Color {
                        a: veil,
                        ..pen.fill
                    };
                    pen.quad(inside, look.px(RADIUS), fill);
                });
            });
        }
        let Some(count) = pose.stack.filter(|_| pose.folded > 0.5) else {
            return;
        };
        let shown = (pose.folded - 0.5) * 2.0;
        let color = mix(self.fill, self.ink.text, shown);
        let accent = mix(self.fill, look.accent_on(self.fill), shown);
        let (middle, bottom) = (pose.shown.center_x(), pose.shown.y + pose.shown.height);
        let size = if count > 99 { 10.0 } else { 12.0 };
        let font = look.typo.bold;
        self.layer(|pen| {
            pen.sign_at(PIN, 11.0, accent, middle, pose.shown.y + look.px(28.0));
            let base = bottom - look.px(17.0);
            pen.line(
                count.to_string(),
                font,
                size,
                color,
                Hold::Centre(middle),
                base,
            );
        });
    }

    fn title(&mut self, title: &str, is_own: bool) {
        let (color, size) = if self.pose.chosen {
            (self.ink.heading, 14.0)
        } else {
            (self.ink.text, BODY)
        };
        let room = self.room();
        let font = self.look.typo.bold;
        if is_own {
            self.fitted(title, font, size, color, self.place.title, room);
        } else {
            self.plain(title, font, size, color, self.place.title, room);
        }
    }

    fn note(&mut self, leaf: &Leaf<'_>) {
        // The keys are those of the raised card.
        let words = match (self.pose.under, leaf.pinned, self.pose.chosen) {
            (Some(Part::Look), _, true) if self.pose.grown > 0.5 => t("sign_back_keys"),
            (Some(Part::Look), _, true) => t("sign_look_keys"),
            (Some(Part::Look), _, false) => t("sign_look"),
            (Some(Part::Delete), _, true) => t("sign_delete_keys"),
            (Some(Part::Delete), _, false) => t("delete"),
            (Some(Part::Pin), Some(true), true) => t("sign_unpin_keys"),
            (Some(Part::Pin), Some(true), false) => t("sign_unpin"),
            (Some(Part::Pin), _, true) => t("sign_pin_keys"),
            (Some(Part::Pin), _, false) => t("sign_pin"),
            (_, _, true) => &leaf.long_note,
            (_, _, false) => &leaf.note,
        };
        let signs = match leaf.pinned {
            None => 0.0,
            Some(_) if self.shows_signs() => 3.0 * SIGN + 2.0 * BETWEEN_SIGNS - 4.0,
            Some(true) => SIGN - 4.0,
            Some(false) => 0.0,
        };
        let signs = self.look.px(signs);
        let color = if self.pose.chosen {
            self.ink.muted
        } else {
            self.ink.faint
        };
        let font = self.look.typo.regular;
        let room = self.room() - signs;
        if leaf.has_own_note
            && !matches!(self.pose.under, Some(Part::Look | Part::Pin | Part::Delete))
        {
            self.fitted(words, font, NOTE, color, self.place.note, room);
        } else {
            self.plain(words, font, NOTE, color, self.place.note, room);
        }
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
        let marks = fit::places(&words, &self.query.marks(&words), font, size, room);
        self.within(clip, |pen| {
            pen.marks(&marks, Vector::new(left, top));
            pen.renderer.fill_text(
                text::Text {
                    content: words,
                    bounds: Size::new(room, look.px(RAISED_HEIGHT).max(height)),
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

    /// The site, the words of the link, and the page. A small card has no line for
    /// the page when there are words.
    fn link(&mut self, host: &str, path: &str, title: &str) {
        let look = self.look;
        let bounds = self.pose.bounds;
        let bottom = bounds.y + bounds.height;
        let has_both = !title.is_empty() && !path.is_empty() && self.pose.chosen;
        // The lines of the words, above the last one.
        let up = if has_both { 13.0 } else { 0.0 };
        let (host_line, second_line) = (bottom - look.px(78.0 + up), bottom - look.px(57.0 + up));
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
        let ink = self.ink;
        let first = if self.pose.chosen {
            ink.heading
        } else {
            ink.text
        };
        let regular = look.typo.regular;
        self.fitted(host, look.typo.bold, BODY, first, host_line, room);
        let (second, color) = if title.is_empty() {
            (path, ink.muted)
        } else {
            (title, ink.text)
        };
        self.fitted(second, regular, 13.0, color, second_line, room);
        if has_both {
            let third_line = second_line + look.px(20.0);
            self.fitted(path, regular, 13.0, ink.muted, third_line, room);
        }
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
        self.title(code, true);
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

    fn picture(&mut self, picture: Picture<'_>) {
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
                self.sign_at(PICTURE, 26.0, color, window.center_x(), base);
                self.cross_out(window.center(), ground, color);
            }
            Picture::Coming => {}
        }
    }

    /// A slanted line over a sign, with a gap on both sides of it.
    fn cross_out(&mut self, centre: Point, ground: Color, color: Color) {
        let look = self.look;
        let reach = look.px(18.0);
        let area = Rectangle::new(
            centre - Vector::new(reach, reach),
            Size::new(2.0 * reach, 2.0 * reach),
        );
        self.layer(|pen| {
            paint(pen.renderer, area, |frame| {
                let end = look.px(4.0);
                let slash = Path::line(
                    Point::new(end, end),
                    Point::new(2.0 * reach - end, 2.0 * reach - end),
                );
                for (color, width) in [(ground, 7.0), (color, 2.5)] {
                    let line = Stroke::default()
                        .with_color(color)
                        .with_width(look.px(width));
                    frame.stroke(&slash, line);
                }
            });
        });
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

    fn files(&mut self, names: &[String], count: usize, lost: bool) {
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
        // The raised card has room for them. A single file is named already.
        if self.pose.chosen && count > 1 {
            let behind = 14.0 * unit * (sheets.len() - 1) as f32;
            let left = first.x + behind + 62.0 * unit + look.px(16.0);
            self.names(names, count, left);
        }
    }

    /// The first names of a list, under the number of the card.
    fn names(&mut self, names: &[String], count: usize, left: f32) {
        const SIZE: f32 = 12.0;
        let look = self.look;
        let bounds = self.pose.bounds;
        let room = bounds.x + bounds.width - look.px(SIDE) - left;
        let step = look.px(SIZE * 1.5);
        let top = bounds.y + look.px(BADGE + BADGE_RADIUS) + step;
        let lines = ((self.place.title - look.px(BODY) - top) / step).floor() as usize + 1;
        if room < look.px(40.0) || names.is_empty() {
            return;
        }
        // The last line tells how many are left out.
        let shown = if count <= lines { count } else { lines - 1 };
        let mut lines: Vec<String> = names.iter().take(shown).cloned().collect();
        let left_out = count - lines.len();
        if left_out > 0 {
            lines.push(t_with("files_more", &[("count", &left_out.to_string())]));
        }
        let font = look.typo.regular;
        for (place, line) in lines.iter().enumerate() {
            let base = top + step * place as f32;
            self.fitted_at(left, line, font, SIZE, self.ink.text, base, room);
        }
    }

    /// Why there is no card. The words get smaller before they are cut: they are
    /// all there is to know.
    fn absent(&mut self, icon: char, title: &str, words: &str) {
        let look = self.look;
        let bounds = self.pose.bounds;
        let color = mix(look.ground, look.warning, 0.75);
        let x = bounds.x + look.px(31.0);
        self.sign_at(icon, 18.0, color, x, bounds.y + look.px(STEP_ICON));
        let top = bounds.y + look.px(STEP_TITLE);
        let ink = look.on(look.ground);
        let (bold, regular) = (look.typo.bold, look.typo.regular);
        self.paragraph(title, bold, STEP_TITLE_SIZE, ink.text, top);
        let room = self.room();
        let top = top + title_height(look, title, room);
        let height = self.place.note - look.px(NOTE + 4.0) - top;
        let fits = |size: &f32| measure(words, regular, look.size(*size), room).height <= height;
        let size = [12.0, 11.0, 10.0].into_iter().find(fits).unwrap_or(9.0);
        self.paragraph(words, regular, size, ink.muted, top);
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
        self.sign_at(icon, 20.0, color, x, bounds.y + look.px(STEP_ICON));
        let title_color = if self.pose.chosen {
            self.ink.heading
        } else {
            self.ink.text
        };
        let top = bounds.y + look.px(STEP_TITLE);
        self.paragraph(title, look.typo.bold, STEP_TITLE_SIZE, title_color, top);
        let under = title_height(look, title, self.room());
        let font = look.typo.regular;
        self.paragraph(words, font, self.pose.words, self.ink.muted, top + under);
        if let Some(action) = action {
            let button = look.px(STEP_BUTTON);
            let end = bounds.y + bounds.height - look.px(STEP_END);
            self.button(action, end - button, button);
        }
    }

    /// What a step does, drawn as a button. The whole card is the control.
    fn button(&mut self, label: &str, top: f32, height: f32) {
        let look = self.look;
        let font = look.typo.bold;
        let room = self.room();
        let label = fit(label, font, look.size(12.0), room - 2.0 * look.px(5.0), 1);
        let taken = measure(&label, font, look.size(12.0), f32::INFINITY).width;
        let width = (taken + 2.0 * look.px(12.0)).min(room);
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

    /// Words on as many lines as they need.
    fn paragraph(&mut self, words: &str, font: Font, size: f32, color: Color, top: f32) {
        let look = self.look;
        self.renderer.fill_text(
            text::Text {
                content: words.to_string(),
                bounds: Size::new(self.room(), look.px(RAISED_HEIGHT)),
                size: Pixels(look.size(size)),
                line_height: text::LineHeight::default(),
                font,
                align_x: text::Alignment::Left,
                align_y: iced::alignment::Vertical::Top,
                shaping: text::Shaping::Advanced,
                wrapping: text::Wrapping::WordOrGlyph,
            },
            Point::new(self.left(), top),
            color,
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
        let fill = mix(
            look.line,
            look.accent,
            self.pose.risen.max(self.pose.lifted),
        );
        // Cut out of what is under it, which can have the same colour.
        self.quad(disc.expand(look.px(2.0)), radius + look.px(2.0), self.fill);
        self.quad(disc, radius, fill);
        // After nine there is no key for it.
        let is_on = self.pose.chosen || self.pose.lifted > 0.5;
        let (font, size, color) = match (is_on, number) {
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

    /// Says that the formatting of a text is kept, beside its number.
    fn format(&mut self, has_number: bool) {
        let look = self.look;
        let bounds = self.pose.bounds;
        let radius = look.px(FORMAT_RADIUS);
        let from_right = if has_number {
            BADGE + BADGE_RADIUS + FORMAT_GAP + FORMAT_RADIUS
        } else {
            BADGE
        };
        let centre = Point::new(
            bounds.x + bounds.width - look.px(from_right),
            bounds.y + look.px(BADGE),
        );
        let corner = centre - Vector::new(radius, radius);
        let disc = Rectangle::new(corner, Size::new(2.0 * radius, 2.0 * radius));
        // A colour can be under it.
        self.quad(disc.expand(look.px(2.0)), radius + look.px(2.0), self.fill);
        let color = self.ink.muted;
        self.sign_at(FORMATTED, 10.0, color, centre.x, centre.y + look.px(3.6));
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
        let look_sign = if self.pose.grown > 0.5 { BACK } else { CLOSER };
        for (part, sign_of) in [
            (Part::Pin, PIN),
            (Part::Delete, TRASH),
            (Part::Look, look_sign),
        ] {
            let is_on = part == Part::Pin && pinned;
            let strength = if is_on { 1.0 } else { shown };
            if strength == 0.0 {
                continue;
            }
            // Smaller and lower on a small card, whose title is just above.
            let low = look.px(2.0 * (1.0 - self.pose.risen));
            let area = sign(look, self.pose, part).shrink(low) + Vector::new(0.0, low);
            let is_under = self.pose.under == Some(part);
            // A pin that holds is told by its shape too.
            let plate = match (is_on, is_under, self.pose.pressed) {
                (true, false, _) => Some(look.accent),
                (true, true, false) => Some(mix(look.accent, self.ink.heading, 0.25)),
                (true, true, true) => Some(mix(look.accent, self.ink.heading, 0.45)),
                (false, true, false) => Some(mix(self.fill, look.accent, 0.22)),
                (false, true, true) => Some(mix(self.fill, look.accent, 0.4)),
                (false, false, _) => None,
            };
            if let Some(plate) = plate {
                self.quad(area, look.px(6.0), plate);
            }
            let color = if is_on {
                contrast_on(look.accent)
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
