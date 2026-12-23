//! Copied pictures. They come from any program, so their size is checked
//! before they are decoded.

use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageFormat, ImageReader, ImageResult, Limits};
use std::io::Cursor;

pub const PNG: &str = "image/png";
/// The types that Tachy keeps, the best first. A program that offers several
/// makes the others from the first one it was given.
pub const TYPES: [&str; 5] = [PNG, "image/webp", "image/jpeg", "image/gif", "image/bmp"];

/// Of a file of this type.
pub fn extension(mime_type: &str) -> &'static str {
    match mime_type {
        "image/webp" => "webp",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/bmp" => "bmp",
        _ => "png",
    }
}

/// Twice the picture of a card in the mock-up, for the screens that need it.
const WIDTH: f64 = 480.0;
const HEIGHT: f64 = 300.0;
/// What decoding may take in memory. A picture of 1440 by 60 000 fits.
const MEMORY: u64 = 400 * 1024 * 1024;
/// The largest picture that is changed to another type, in pixels.
const MOST_CHANGED: u64 = 40_000_000;

pub struct Look {
    pub size: Option<(u32, u32)>,
    pub thumbnail: Option<Vec<u8>>,
}

/// A damaged picture has no size, and one too large to decode no thumbnail.
pub fn look(bytes: &[u8]) -> Look {
    let size = reader(bytes).into_dimensions().ok();
    let thumbnail = size.and_then(|_| {
        decode(bytes)
            .and_then(|picture| thumbnail(&picture))
            .inspect_err(|error| tracing::info!("no thumbnail: {error}"))
            .ok()
    });
    Look { size, thumbnail }
}

/// The same picture as a PNG, the one type that every program takes. `None` for
/// one that is damaged or so large that nobody would wait for it.
pub fn to_png(bytes: &[u8]) -> Option<Vec<u8>> {
    let (width, height) = reader(bytes).into_dimensions().ok()?;
    if u64::from(width) * u64::from(height) > MOST_CHANGED {
        return None;
    }
    let mut png = Cursor::new(Vec::new());
    decode(bytes)
        .and_then(|picture| picture.write_to(&mut png, ImageFormat::Png))
        .inspect_err(|error| tracing::info!("no PNG of this picture: {error}"))
        .ok()?;
    Some(png.into_inner())
}

fn reader(bytes: &[u8]) -> ImageReader<Cursor<&[u8]>> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .expect("reading from memory does not fail");
    let mut limits = Limits::default();
    limits.max_alloc = Some(MEMORY);
    reader.limits(limits);
    reader
}

/// Its size is looked at first: a small file can hold an enormous picture.
pub fn decode(bytes: &[u8]) -> ImageResult<DynamicImage> {
    reader(bytes).decode()
}

/// Fills the picture of a card. What is too tall keeps its top, where a page or
/// a strip starts. A picture smaller than the card stays as it is.
fn thumbnail(picture: &DynamicImage) -> ImageResult<Vec<u8>> {
    let (width, height) = (f64::from(picture.width()), f64::from(picture.height()));
    let scale = (WIDTH / width).max(HEIGHT / height).min(1.0);
    let part = (
        (WIDTH / scale).min(width).round(),
        (HEIGHT / scale).min(height).round(),
    );
    let left = ((width - part.0) / 2.0).floor();
    let small = picture
        .crop_imm(left as u32, 0, part.0 as u32, part.1 as u32)
        .thumbnail_exact(
            (part.0 * scale).round().max(1.0) as u32,
            (part.1 * scale).round().max(1.0) as u32,
        );

    let mut file = Cursor::new(Vec::new());
    if small.color().has_alpha() && small.to_rgba8().pixels().any(|pixel| pixel[3] < 255) {
        small.to_rgba8().write_to(&mut file, ImageFormat::Png)?;
    } else {
        small
            .to_rgb8()
            .write_with_encoder(JpegEncoder::new_with_quality(&mut file, 85))?;
    }
    Ok(file.into_inner())
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    pub fn png(width: u32, height: u32, colour: [u8; 4]) -> Vec<u8> {
        let mut file = Cursor::new(Vec::new());
        RgbaImage::from_pixel(width, height, Rgba(colour))
            .write_to(&mut file, ImageFormat::Png)
            .unwrap();
        file.into_inner()
    }

    fn size_of(file: &[u8]) -> (u32, u32) {
        image::load_from_memory(file)
            .unwrap()
            .into_rgba8()
            .dimensions()
    }

    #[test]
    fn a_thumbnail_fills_the_card_and_is_never_enlarged() {
        for (size, expected) in [
            ((1920, 1080), (480, 300)),
            ((1080, 1920), (480, 300)),
            ((32, 20), (32, 20)),
            ((1, 1), (1, 1)),
            ((100, 9000), (100, 300)),
            ((9000, 10), (480, 10)),
        ] {
            let look = look(&png(size.0, size.1, [10, 20, 30, 255]));
            assert_eq!(look.size, Some(size));
            assert_eq!(size_of(&look.thumbnail.unwrap()), expected, "{size:?}");
        }
    }

    #[test]
    fn a_tall_picture_shows_its_top() {
        let mut strip = RgbaImage::from_pixel(600, 6000, Rgba([0, 0, 255, 255]));
        for y in 0..380 {
            for x in 0..600 {
                strip.put_pixel(x, y, Rgba([255, 0, 0, 255]));
            }
        }
        let small = thumbnail(&strip.into()).unwrap();
        let small = image::load_from_memory(&small).unwrap().into_rgb8();
        assert!(small.pixels().all(|pixel| pixel[0] > 200 && pixel[2] < 60));
    }

    #[test]
    fn transparency_stays_in_the_thumbnail() {
        let look = look(&png(900, 900, [10, 20, 30, 0]));
        let small = image::load_from_memory(&look.thumbnail.unwrap()).unwrap();
        assert_eq!(small.into_rgba8().get_pixel(5, 5)[3], 0);
    }

    #[test]
    fn a_damaged_or_enormous_picture_has_no_thumbnail() {
        let whole = png(300, 300, [1, 2, 3, 255]);
        let cut = look(&whole[..whole.len() / 2]);
        assert_eq!((cut.size, cut.thumbnail), (Some((300, 300)), None));

        let nothing = look(b"not a picture");
        assert_eq!((nothing.size, nothing.thumbnail), (None, None));

        // A small file that says it is 60 000 by 60 000.
        let mut bomb = png(1, 1, [0; 4]);
        bomb[16..24].copy_from_slice(&[0, 0, 0xea, 0x60, 0, 0, 0xea, 0x60]);
        assert_eq!(look(&bomb).thumbnail, None);
    }

    #[test]
    fn another_type_becomes_a_png() {
        let mut file = Cursor::new(Vec::new());
        RgbaImage::from_pixel(7, 5, Rgba([9, 9, 9, 255]))
            .write_to(&mut file, ImageFormat::Bmp)
            .unwrap();
        let png = to_png(&file.into_inner()).unwrap();
        assert!(png.starts_with(b"\x89PNG"));
        assert_eq!(size_of(&png), (7, 5));
        assert_eq!(to_png(b"nothing"), None);
    }
}
