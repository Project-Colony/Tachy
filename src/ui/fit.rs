//! Shortening a text that does not fit, in the middle: the start of a name and
//! its extension both matter.

use iced::advanced::graphics::text::Paragraph;
use iced::advanced::text::{self, Paragraph as _, Span};
use iced::{Font, Pixels, Rectangle, Size, alignment};
use std::ops::Range;

/// A text as every text of the hand is laid out.
fn laid_out<T>(content: T, font: Font, size: f32, width: f32) -> text::Text<T, Font> {
    text::Text {
        content,
        bounds: Size::new(width, f32::INFINITY),
        size: Pixels(size),
        line_height: text::LineHeight::default(),
        font,
        align_x: text::Alignment::Default,
        align_y: alignment::Vertical::Top,
        shaping: text::Shaping::Advanced,
        wrapping: text::Wrapping::WordOrGlyph,
    }
}

/// The size `content` takes when it wraps at `width`.
pub fn measure(content: &str, font: Font, size: f32, width: f32) -> Size {
    Paragraph::with_text(laid_out(content, font, size, width)).min_bounds()
}

/// Where some parts of `content` are, when it wraps at `width`: one place for
/// each line that a part is on.
pub fn places(
    content: &str,
    parts: &[Range<usize>],
    font: Font,
    size: f32,
    width: f32,
) -> Vec<Rectangle> {
    let mut spans: Vec<Span<'_, (), Font>> = Vec::with_capacity(2 * parts.len() + 1);
    let mut end = 0;
    for part in parts {
        spans.push(Span::new(&content[end..part.start]));
        spans.push(Span::new(&content[part.clone()]));
        end = part.end;
    }
    spans.push(Span::new(&content[end..]));
    let paragraph = Paragraph::with_spans(laid_out(spans.as_slice(), font, size, width));
    let marked = (0..parts.len()).map(|part| 2 * part + 1);
    marked
        .flat_map(|span| paragraph.span_bounds(span))
        .collect()
}

/// `content` on one line of `width`, cut on both sides of `part` when it is too
/// long: the part that matters stays.
pub fn fit_around(content: &str, part: &Range<usize>, font: Font, size: f32, width: f32) -> String {
    /// Letters before it.
    const BEFORE: usize = 8;
    let is_short = |text: &str| measure(text, font, size, f32::INFINITY).width <= width;
    let before = content[..part.start].char_indices().rev();
    let start = before.take(BEFORE).last().map_or(part.start, |(at, _)| at);
    let first = if start > 0 { "…" } else { "" };
    let rest = &content[start..];
    let whole = format!("{first}{rest}");
    if is_short(&whole) {
        return whole;
    }
    let ends: Vec<usize> = rest.char_indices().map(|(at, _)| at).collect();
    let cut = |end: usize| format!("{first}{}…", &rest[..end]);
    let fitting = ends.partition_point(|end| is_short(&cut(*end)));
    cut(ends[fitting.saturating_sub(1)])
}

/// `content` on at most `lines` lines of `width`, with an ellipsis where
/// letters were taken out.
pub fn fit(content: &str, font: Font, size: f32, width: f32, lines: u8) -> String {
    let height = size * 1.3 * f32::from(lines) + 1.0;
    let fits = |text: &str| {
        let taken = measure(text, font, size, width);
        taken.height <= height && taken.width <= width + 0.5
    };
    if fits(content) {
        return content.to_string();
    }

    let letters: Vec<char> = content.chars().collect();
    let shortened = |kept: usize| -> String {
        let end = kept / 3;
        letters[..kept - end]
            .iter()
            .chain(&['…'])
            .chain(&letters[letters.len() - end..])
            .collect()
    };
    // The longest one that fits, found by halving.
    let (mut good, mut bad) = (0, letters.len());
    while bad - good > 1 {
        let middle = (good + bad) / 2;
        if fits(&shortened(middle)) {
            good = middle;
        } else {
            bad = middle;
        }
    }
    shortened(good)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_name_keeps_its_start_and_its_extension() {
        let fit = |name, width| fit(name, Font::DEFAULT, 13.0, width, 1);

        assert_eq!(fit("a.txt", 400.0), "a.txt");
        let long = format!("{}.tar.gz", "holiday-".repeat(20));
        let short = fit(&long, 200.0);
        assert!(short.starts_with("holi") && short.contains('…') && short.ends_with(".gz"));
        assert_eq!(fit("anything", 0.0), "…");
    }

    #[test]
    fn a_line_that_is_too_long_keeps_what_was_searched_for() {
        let line = format!("{}forêt{}", "é".repeat(60), " après".repeat(30));
        let start = 2 * 60;
        let part = start..start + "forêt".len();
        let shown = fit_around(&line, &part, Font::DEFAULT, 13.0, 200.0);
        assert!(shown.starts_with("…éé") && shown.contains("forêt") && shown.ends_with('…'));
        assert!(measure(&shown, Font::DEFAULT, 13.0, f32::INFINITY).width <= 200.0);
        let end = fit_around("a forêt", &(2..8), Font::DEFAULT, 13.0, 200.0);
        assert_eq!(end, "a forêt");
        assert_eq!(fit_around(&line, &part, Font::DEFAULT, 13.0, 0.0), "……");
    }

    #[test]
    fn a_part_that_wraps_has_a_place_on_each_line() {
        let text = "one two three four";
        let whole = places(
            text,
            std::slice::from_ref(&(4..13)),
            Font::DEFAULT,
            13.0,
            1000.0,
        );
        assert_eq!(whole.len(), 1);
        assert!(whole[0].x > 0.0 && whole[0].width > 0.0);
        let width = whole[0].x + whole[0].width / 2.0;
        let cut = places(
            text,
            std::slice::from_ref(&(4..13)),
            Font::DEFAULT,
            13.0,
            width,
        );
        assert_eq!(cut.len(), 2);
        assert!(cut[1].y > cut[0].y && cut[1].x < cut[0].x);
        assert!(places(text, &[], Font::DEFAULT, 13.0, 100.0).is_empty());
    }
}
