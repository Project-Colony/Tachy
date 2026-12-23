//! A long text to read: its lines wrap, and what was searched for is marked.

use super::fit::{self, measure};
use super::look::Look;
use super::reel::Sheet;
use crate::engine::recognise::{is_shown, with_plain_ends};
use crate::engine::search::Query;
use iced::advanced::Renderer as _;
use iced::advanced::renderer::Quad;
use iced::advanced::text::{self, Renderer as _};
use iced::{Color, Pixels, Rectangle, Renderer, Size, Vector, alignment};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;

/// A line is laid out in parts no longer than this, in bytes: a text of one line
/// can have a million letters.
const LONGEST: usize = 1200;

/// A text ready to be read. Making one of a megabyte takes a few milliseconds.
#[derive(Debug, Clone, Default)]
pub struct Paper {
    text: String,
    lines: Vec<Range<usize>>,
}

impl Paper {
    pub fn new(content: &str) -> Self {
        let content = with_plain_ends(content);
        let mut text = String::with_capacity(content.len());
        for sign in content.chars().filter(|sign| is_shown(*sign)) {
            match sign {
                '\t' => text.push_str("    "),
                sign => text.push(sign),
            }
        }
        let mut lines = Vec::new();
        let mut start = 0;
        for line in text.split('\n') {
            let end = start + line.len();
            let mut from = start;
            while end - from > LONGEST {
                let to = text.floor_char_boundary(from + LONGEST);
                // Between two words, if there are any.
                let to = text[from..to]
                    .rfind(' ')
                    .map_or(to, |space| from + space + 1);
                lines.push(from..to);
                from = to;
            }
            lines.push(from..end);
            start = end + 1;
        }
        Self { text, lines }
    }

    /// How many lines the text has, not counting an end without anything after it.
    pub fn count(&self) -> usize {
        self.text.lines().count()
    }

    /// The first line that has one of the words, or the first line of all.
    pub fn first_with(&self, query: &Query) -> usize {
        if query.words().is_empty() {
            return 0;
        }
        let found = |line: &Range<usize>| !query.marks(&self.text[line.clone()]).is_empty();
        self.lines.iter().position(found).unwrap_or(0)
    }
}

/// How the text is written.
pub struct Written<'a> {
    paper: &'a Paper,
    look: Look,
    query: Query,
    size: f32,
    color: Color,
    /// The heights of the lines that were measured, in this width.
    heights: RefCell<(f32, HashMap<usize, f32>)>,
}

impl<'a> Written<'a> {
    /// On the ground of `look`, in letters of `size`.
    pub fn new(paper: &'a Paper, look: &Look, query: &Query, size: f32) -> Self {
        Self {
            paper,
            query: query.clone(),
            size: look.size(size),
            color: look.on(look.ground).text,
            look: *look,
            heights: RefCell::default(),
        }
    }

    fn line(&self, line: usize) -> &str {
        &self.paper.text[self.paper.lines[line].clone()]
    }

    /// A line without anything is as high as the others.
    fn least(&self) -> f32 {
        self.size * 1.3
    }
}

impl Sheet for Written<'_> {
    fn count(&self) -> usize {
        self.paper.lines.len()
    }

    fn height(&self, line: usize, width: f32) -> f32 {
        let mut heights = self.heights.borrow_mut();
        if heights.0 != width {
            *heights = (width, HashMap::new());
        }
        *heights.1.entry(line).or_insert_with(|| {
            let font = self.look.typo.regular;
            let taken = measure(self.line(line), font, self.size, width);
            taken.height.max(self.least())
        })
    }

    fn place(&self, line: usize) -> f32 {
        let all = self.paper.text.len().max(1) as f32;
        let line = self.paper.lines.get(line);
        line.map_or(1.0, |line| line.start as f32 / all)
    }

    fn draw(&self, renderer: &mut Renderer, line: usize, bounds: Rectangle) {
        let words = self.line(line);
        if words.trim().is_empty() {
            return;
        }
        let look = &self.look;
        let font = look.typo.regular;
        let marks = self.query.marks(words);
        if !marks.is_empty() {
            let (mark, under) = (look.mark_on(look.ground), look.accent_on(look.ground));
            for place in fit::places(words, &marks, font, self.size, bounds.width) {
                let place = place + Vector::new(bounds.x, bounds.y);
                let bar = Rectangle {
                    y: place.y + place.height - look.px(1.5),
                    height: look.px(1.5),
                    ..place
                };
                for (bounds, color) in [(place, mark), (bar, under)] {
                    let quad = Quad {
                        bounds,
                        ..Quad::default()
                    };
                    renderer.fill_quad(quad, color);
                }
            }
        }
        renderer.fill_text(
            text::Text {
                content: words.to_string(),
                bounds: Size::new(bounds.width, bounds.height + 1.0),
                size: Pixels(self.size),
                line_height: text::LineHeight::default(),
                font,
                align_x: text::Alignment::Left,
                align_y: alignment::Vertical::Top,
                shaping: text::Shaping::Advanced,
                wrapping: text::Wrapping::WordOrGlyph,
            },
            bounds.position(),
            self.color,
            // The software renderer cuts a text at the edge of its layer only when
            // it is told that it goes over it.
            Rectangle::INFINITE,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(paper: &Paper) -> Vec<&str> {
        let lines = paper.lines.iter();
        lines.map(|line| &paper.text[line.clone()]).collect()
    }

    #[test]
    fn a_text_keeps_its_lines_and_loses_its_tricks() {
        let paper = Paper::new("one\r\n\n\ttwo\u{202e}\u{1b}[0m\n");
        assert_eq!(lines(&paper), ["one", "", "    two[0m", ""]);
        assert_eq!(lines(&Paper::new("")), [""]);
        assert_eq!(lines(&Paper::new("10 %\r50 %")), ["10 %", "50 %"]);
    }

    #[test]
    fn an_endless_line_is_cut_between_words_or_letters() {
        let words = "word ".repeat(1000);
        let paper = Paper::new(&words);
        assert!(paper.lines.len() >= 4);
        assert!(
            lines(&paper)
                .iter()
                .all(|line| line.ends_with(' ') && line.len() <= LONGEST)
        );
        assert_eq!(lines(&paper).concat(), words);

        let one = "é🦊".repeat(1000);
        let paper = Paper::new(&one);
        assert_eq!(lines(&paper).concat(), one);
        assert!(lines(&paper).iter().all(|line| line.len() <= LONGEST));
    }

    #[test]
    fn it_opens_at_the_first_word_that_was_searched_for() {
        let paper = Paper::new("a\nb\nune FORÊT\nforêt");
        assert_eq!(paper.first_with(&Query::read("foret")), 2);
        assert_eq!(paper.first_with(&Query::read("/image")), 0);
        assert_eq!(paper.first_with(&Query::read("nothing")), 0);
    }
}
