//! A picture seen from close: how large it is shown, which part of it, and the
//! pixels of that part, made at the size at which they are seen.

use crate::engine::picture;
use iced::widget::image::Handle;
use iced::{Point, Rectangle, Size, Vector};
use image::{DynamicImage, GenericImageView, RgbImage, RgbaImage, imageops};
use std::fmt;
use std::sync::Arc;

/// All the pixels, once. The largest pictures take hundreds of megabytes.
#[derive(Clone)]
pub enum Whole {
    Opaque(Arc<RgbImage>),
    WithOpacity(Arc<RgbaImage>),
}

impl Whole {
    /// `None` for a damaged picture, and for one that would take too much memory.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let picture = picture::decode(bytes)
            .inspect_err(|error| tracing::info!("this picture is not shown: {error}"))
            .ok()?;
        Some(if picture.color().has_alpha() {
            Self::WithOpacity(Arc::new(picture.into_rgba8()))
        } else {
            Self::Opaque(Arc::new(picture.into_rgb8()))
        })
    }

    fn size(&self) -> (u32, u32) {
        match self {
            Self::Opaque(pixels) => pixels.dimensions(),
            Self::WithOpacity(pixels) => pixels.dimensions(),
        }
    }

    /// The pixels of a part. It takes from one millisecond to some hundreds, for
    /// a picture that is shown whole and is very large.
    pub fn draw(&self, wish: &Wish) -> Part {
        let Wish {
            corner: (x, y),
            size: (width, height),
            drawn,
        } = *wish;
        let is_smaller = drawn != (width, height);
        let pixels = match self {
            Self::Opaque(pixels) => {
                let part = pixels.view(x, y, width, height);
                DynamicImage::from(if is_smaller {
                    imageops::thumbnail(&*part, drawn.0, drawn.1)
                } else {
                    part.to_image()
                })
            }
            Self::WithOpacity(pixels) => {
                let part = pixels.view(x, y, width, height);
                DynamicImage::from(if is_smaller {
                    imageops::thumbnail(&*part, drawn.0, drawn.1)
                } else {
                    part.to_image()
                })
            }
        };
        Part {
            place: wish.place(),
            density: drawn.0 as f32 / width as f32,
            pixels: Handle::from_rgba(drawn.0, drawn.1, pixels.into_rgba8().into_raw()),
        }
    }
}

impl fmt::Debug for Whole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Whole({:?})", self.size())
    }
}

/// A part of the picture to draw, in its own pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wish {
    corner: (u32, u32),
    size: (u32, u32),
    /// How many pixels are enough for it.
    drawn: (u32, u32),
}

impl Wish {
    fn place(&self) -> Rectangle {
        Rectangle {
            x: self.corner.0 as f32,
            y: self.corner.1 as f32,
            width: self.size.0 as f32,
            height: self.size.1 as f32,
        }
    }
}

/// The pixels of a part.
#[derive(Debug, Clone)]
pub struct Part {
    pub pixels: Handle,
    /// In the pixels of the picture.
    place: Rectangle,
    /// How many of its pixels there are for one of the picture, 1 at most.
    density: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Scale {
    /// All of it, and no larger than it is.
    Whole,
    Free(f32),
}

/// What the pointer and the keyboard do to the picture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Move {
    /// The room it has now.
    Room(Size),
    /// This many times larger, around a point of the room or its middle.
    Closer {
        times: f32,
        at: Option<Point>,
    },
    Drag(Vector),
    /// Up or down by a part of the room.
    Page(f32),
    Top,
    Bottom,
    ShowWhole,
    /// One pixel for one.
    ShowFull,
    /// From one of the two to the other, around the same.
    Toggle(Option<Point>),
}

/// As far as one can go.
const LARGEST: f32 = 16.0;
/// More pixels than are seen, so that they stay sharp when they are made
/// smaller.
const SHARP: f32 = 1.5;
/// The part that is drawn goes this far beyond what is seen, on each side.
const MARGIN: f32 = 0.15;

#[derive(Debug, Clone)]
pub struct Zoom {
    pub whole: Whole,
    size: Size,
    room: Size,
    scale: Scale,
    /// The point of the picture that is in the middle of the room.
    centre: Point,
    part: Option<Part>,
    /// A part is being drawn.
    pub is_busy: bool,
}

impl Zoom {
    pub fn new(whole: Whole) -> Self {
        let (width, height) = whole.size();
        let size = Size::new(width as f32, height as f32);
        Self {
            whole,
            size,
            room: Size::ZERO,
            scale: Scale::Whole,
            centre: Point::new(size.width / 2.0, size.height / 2.0),
            part: None,
            is_busy: false,
        }
    }

    pub fn room(&self) -> Size {
        self.room
    }

    pub fn is_whole(&self) -> bool {
        self.scale == Scale::Whole
    }

    /// How large the picture is shown, 1 for one pixel on one.
    pub fn scale(&self) -> f32 {
        match self.scale {
            Scale::Whole => self.whole_scale(),
            Scale::Free(scale) => scale,
        }
    }

    fn whole_scale(&self) -> f32 {
        let across = self.room.width / self.size.width;
        let down = self.room.height / self.size.height;
        across.min(down).clamp(f32::MIN_POSITIVE, 1.0)
    }

    /// Where all of the picture is, in the room.
    pub fn place(&self) -> Rectangle {
        self.on_room(Rectangle::with_size(self.size))
    }

    fn on_room(&self, part: Rectangle) -> Rectangle {
        let scale = self.scale();
        Rectangle {
            x: self.room.width / 2.0 + (part.x - self.centre.x) * scale,
            y: self.room.height / 2.0 + (part.y - self.centre.y) * scale,
            width: part.width * scale,
            height: part.height * scale,
        }
    }

    /// The pixels to show, and where in the room.
    pub fn shown(&self) -> Option<(&Handle, Rectangle)> {
        let part = self.part.as_ref()?;
        Some((&part.pixels, self.on_room(part.place)))
    }

    /// Whether there is more of it than the room shows.
    pub fn goes_on(&self) -> bool {
        let place = self.place();
        place.width > self.room.width + 0.5 || place.height > self.room.height + 0.5
    }

    pub fn apply(&mut self, change: Move) {
        let middle = Point::new(self.room.width / 2.0, self.room.height / 2.0);
        match change {
            Move::Room(room) => self.set_room(room),
            Move::Closer { times, at } => {
                let least = self.whole_scale().min(1.0);
                let scale = (self.scale() * times).clamp(least, LARGEST);
                self.set_scale(scale, at.unwrap_or(middle));
                if self.scale() <= least {
                    self.scale = Scale::Whole;
                }
            }
            Move::Drag(by) => self.shift(by),
            Move::Page(part) => self.shift(Vector::new(0.0, -part * self.room.height)),
            Move::Top => self.centre.y = 0.0,
            Move::Bottom => self.centre.y = self.size.height,
            Move::ShowWhole => self.scale = Scale::Whole,
            Move::ShowFull => self.set_scale(1.0, middle),
            Move::Toggle(at) if self.is_whole() => self.set_scale(1.0, at.unwrap_or(middle)),
            Move::Toggle(_) => self.scale = Scale::Whole,
        }
        self.hold();
    }

    fn set_room(&mut self, room: Size) {
        let is_first = self.room == Size::ZERO;
        self.room = room;
        // Whole, a long strip would be a thread: it opens on its top.
        let across = (room.width / self.size.width).min(1.0);
        let is_strip = self.whole_scale() * 3.0 < across;
        if is_first && is_strip {
            self.scale = Scale::Free(across);
            self.centre.y = 0.0;
        }
    }

    /// The point under `at` stays there.
    fn set_scale(&mut self, scale: f32, at: Point) {
        let from_middle = at - Point::new(self.room.width / 2.0, self.room.height / 2.0);
        let before = self.scale();
        self.centre = self.centre + from_middle * (1.0 / before) - from_middle * (1.0 / scale);
        self.scale = Scale::Free(scale);
    }

    fn shift(&mut self, by: Vector) {
        self.centre -= by * (1.0 / self.scale());
    }

    /// No further than the edges, and in the middle where there is room left.
    fn hold(&mut self) {
        let scale = self.scale();
        let held = |centre: f32, size: f32, room: f32| {
            let half = room / scale / 2.0;
            if 2.0 * half >= size {
                size / 2.0
            } else {
                centre.clamp(half, size - half)
            }
        };
        self.centre = Point::new(
            held(self.centre.x, self.size.width, self.room.width),
            held(self.centre.y, self.size.height, self.room.height),
        );
    }

    /// The part to draw, when the one that is there is not enough.
    pub fn wish(&self) -> Option<Wish> {
        if self.is_busy || self.room.width < 1.0 || self.room.height < 1.0 {
            return None;
        }
        let scale = self.scale();
        let seen = Size::new(self.room.width / scale, self.room.height / scale);
        let all = Rectangle::with_size(self.size);
        let around = |margin: f32| {
            let size = Size::new(seen.width * margin, seen.height * margin);
            let corner = self.centre - Vector::new(size.width / 2.0, size.height / 2.0);
            Rectangle::new(corner, size).intersection(&all)
        };
        let density = (scale * SHARP).min(1.0);
        let seen = around(1.0)?;
        if let Some(part) = &self.part
            && seen.is_within(&part.place.expand(0.01))
            && (density * 0.99..density * 2.5).contains(&part.density)
        {
            return None;
        }
        let wide = around(1.0 + 2.0 * MARGIN)?;
        let (x, y) = (wide.x.floor(), wide.y.floor());
        let size = (
            ((wide.x + wide.width).ceil().min(self.size.width) - x).max(1.0),
            ((wide.y + wide.height).ceil().min(self.size.height) - y).max(1.0),
        );
        let drawn = |length: f32| (length * density).round().max(1.0) as u32;
        Some(Wish {
            corner: (x as u32, y as u32),
            size: (size.0 as u32, size.1 as u32),
            drawn: (drawn(size.0), drawn(size.1)),
        })
    }

    pub fn set_part(&mut self, part: Part) {
        self.is_busy = false;
        self.part = Some(part);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    /// The left half red, the right half blue.
    fn picture(width: u32, height: u32) -> Zoom {
        let pixels = RgbImage::from_fn(width, height, |x, _| {
            if x < width / 2 {
                Rgb([255, 0, 0])
            } else {
                Rgb([0, 0, 255])
            }
        });
        let mut zoom = Zoom::new(Whole::Opaque(Arc::new(pixels)));
        zoom.apply(Move::Room(Size::new(800.0, 400.0)));
        zoom
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn a_picture_opens_whole_and_is_never_enlarged_by_itself() {
        let large = picture(1600, 1600);
        assert!(large.is_whole() && close(large.scale(), 0.25) && !large.goes_on());
        assert_eq!(
            large.place(),
            Rectangle::new(Point::new(200.0, 0.0), Size::new(400.0, 400.0))
        );
        let small = picture(20, 10);
        assert!(close(small.scale(), 1.0));
        assert_eq!(small.place().position(), Point::new(390.0, 195.0));
    }

    #[test]
    fn a_strip_opens_on_its_top_as_wide_as_the_room() {
        let mut strip = picture(1000, 20_000);
        assert!(!strip.is_whole() && close(strip.scale(), 0.8));
        assert_eq!(strip.place().y, 0.0);
        strip.apply(Move::Page(0.5));
        assert!(close(strip.place().y, -200.0));
        strip.apply(Move::Bottom);
        let place = strip.place();
        assert!(close(place.y + place.height, 400.0));
        strip.apply(Move::Page(1.0));
        assert_eq!(strip.place(), place, "no further than the end");
        strip.apply(Move::Top);
        assert_eq!(strip.place().y, 0.0);
    }

    #[test]
    fn the_point_under_the_pointer_stays_there() {
        let mut zoom = picture(1600, 1600);
        let at = Point::new(300.0, 300.0);
        let under = |zoom: &Zoom| {
            let place = zoom.place();
            (
                (at.x - place.x) / place.width,
                (at.y - place.y) / place.height,
            )
        };
        let before = under(&zoom);
        zoom.apply(Move::Closer {
            times: 8.0,
            at: Some(at),
        });
        let after = under(&zoom);
        assert!(close(before.0, after.0) && close(before.1, after.1));
        assert!(close(zoom.scale(), 2.0) && zoom.goes_on());

        // Back to the start, whatever the wheel does.
        zoom.apply(Move::Closer {
            times: 0.001,
            at: Some(at),
        });
        assert!(zoom.is_whole());
        zoom.apply(Move::Closer {
            times: 1e9,
            at: None,
        });
        assert!(close(zoom.scale(), LARGEST));
        zoom.apply(Move::Drag(Vector::new(1e9, 1e9)));
        assert_eq!(zoom.place().position(), Point::ORIGIN);
        zoom.apply(Move::Toggle(Some(at)));
        assert!(zoom.is_whole());
        zoom.apply(Move::Toggle(Some(at)));
        assert!(close(zoom.scale(), 1.0));
    }

    #[test]
    fn only_what_is_seen_is_drawn_and_only_once() {
        let mut zoom = picture(1600, 1600);
        let wish = zoom.wish().unwrap();
        assert_eq!((wish.corner, wish.size), ((0, 0), (1600, 1600)));
        assert_eq!(wish.drawn, (600, 600), "no more pixels than it takes");
        let part = zoom.whole.draw(&wish);
        zoom.set_part(part);
        assert_eq!(zoom.wish(), None);
        let (_, place) = zoom.shown().unwrap();
        assert_eq!(place, zoom.place());

        zoom.apply(Move::ShowFull);
        let wish = zoom.wish().unwrap();
        assert_eq!(wish.size, wish.drawn, "pixel for pixel");
        assert!(wish.size.0 < 1100 && wish.size.1 < 600, "{wish:?}");
        zoom.set_part(zoom.whole.draw(&wish));
        assert_eq!(zoom.wish(), None);
        zoom.apply(Move::Drag(Vector::new(30.0, 0.0)));
        assert_eq!(zoom.wish(), None, "the margin is enough");
        zoom.apply(Move::Drag(Vector::new(300.0, 0.0)));
        assert!(zoom.wish().is_some());
        zoom.is_busy = true;
        assert_eq!(zoom.wish(), None, "one at a time");
    }

    #[test]
    fn a_part_has_the_pixels_of_its_place() {
        let mut zoom = picture(1600, 1600);
        zoom.apply(Move::ShowFull);
        zoom.apply(Move::Drag(Vector::new(1e9, 0.0)));
        let part = zoom.whole.draw(&zoom.wish().unwrap());
        assert_eq!(part.place.x, 0.0);
        let Handle::Rgba { pixels, width, .. } = part.pixels else {
            panic!("not pixels");
        };
        assert_eq!(pixels[..4], [255, 0, 0, 255]);
        let end = 4 * (width as usize - 1);
        assert_eq!(pixels[end..end + 4], [0, 0, 255, 255]);
    }
}
