//! The files of a card, one on each line. Those that are gone are crossed out.

use super::fit::{fit, fit_around, measure, places};
use super::look::Look;
use super::reel::Sheet;
use crate::engine::files::{Seen, State};
use crate::engine::search::Query;
use crate::i18n::t;
use crate::wording;
use colony_ui::fonts::icon_font;
use iced::advanced::Renderer as _;
use iced::advanced::renderer::Quad;
use iced::advanced::text::{self, Renderer as _};
use iced::{Color, Font, Pixels, Point, Rectangle, Renderer, Size, Vector, alignment};

const LINE: f32 = 26.0;
const SIZE: f32 = 13.0;

const FILE: char = '\u{f15b}';
const FOLDER: char = '\u{f07b}';

pub struct Rows<'a> {
    files: &'a [Seen],
    look: Look,
    query: Query,
    /// They do not come from the same folder, so each line names its own.
    names_folders: bool,
}

impl<'a> Rows<'a> {
    pub fn new(files: &'a [Seen], look: &Look, query: &Query) -> Self {
        Self {
            files,
            look: *look,
            query: query.clone(),
            names_folders: files.windows(2).any(|two| two[0].folder != two[1].folder),
        }
    }

    fn write(&self, renderer: &mut Renderer, words: String, font: Font, color: Color, at: Point) {
        let size = self.look.size(SIZE);
        renderer.fill_text(
            text::Text {
                content: words,
                bounds: Size::new(f32::INFINITY, size * 1.3),
                size: Pixels(size),
                line_height: text::LineHeight::default(),
                font,
                align_x: text::Alignment::Left,
                align_y: alignment::Vertical::Top,
                shaping: text::Shaping::Advanced,
                wrapping: text::Wrapping::None,
            },
            at,
            color,
            Rectangle::INFINITE,
        );
    }
}

/// What a line says on the right.
fn state(file: &Seen) -> String {
    match file.state {
        State::File(bytes) => wording::size(bytes),
        State::Folder => t("file_folder").to_string(),
        State::Gone => t("files_lost").to_string(),
        State::Unknown => t("file_unknown").to_string(),
    }
}

impl Sheet for Rows<'_> {
    fn count(&self) -> usize {
        self.files.len()
    }

    fn height(&self, _: usize, _: f32) -> f32 {
        self.look.px(LINE).round()
    }

    fn place(&self, line: usize) -> f32 {
        line as f32 / self.files.len().max(1) as f32
    }

    fn draw(&self, renderer: &mut Renderer, line: usize, bounds: Rectangle) {
        let look = &self.look;
        let file = &self.files[line];
        let ink = look.on(look.ground);
        let (font, size) = (look.typo.regular, look.size(SIZE));
        let long = |words: &str| measure(words, font, size, f32::INFINITY).width;
        let top = bounds.y + (bounds.height - size * 1.3) / 2.0;
        let is_gone = file.state == State::Gone;

        let icon = if file.state == State::Folder {
            FOLDER
        } else {
            FILE
        };
        let at = Point::new(bounds.x, top);
        self.write(renderer, icon.to_string(), icon_font(), ink.muted, at);

        let state = state(file);
        let end = bounds.x + bounds.width - look.px(8.0);
        let state_left = end - long(&state);
        let color = if is_gone { look.warning } else { ink.muted };
        self.write(renderer, state, font, color, Point::new(state_left, top));

        let left = bounds.x + look.px(24.0);
        let room = (state_left - look.px(16.0) - left).max(1.0);
        let name_room = if self.names_folders { room * 0.6 } else { room };
        let mut name = fit(&file.name, font, size, name_room, 1);
        let mut marks = self.query.marks(&name);
        if marks.is_empty()
            && let Some(part) = self.query.marks(&file.name).first()
        {
            name = fit_around(&file.name, part, font, size, name_room);
            marks = self.query.marks(&name);
        }
        for place in places(&name, &marks, font, size, f32::INFINITY) {
            let bounds = place + Vector::new(left, top);
            let quad = |bounds| Quad {
                bounds,
                ..Quad::default()
            };
            renderer.fill_quad(quad(bounds), look.mark_on(look.ground));
            let under = Rectangle {
                y: bounds.y + bounds.height - look.px(1.5),
                height: look.px(1.5),
                ..bounds
            };
            renderer.fill_quad(quad(under), look.accent_on(look.ground));
        }
        let width = long(&name);
        let color = if is_gone { ink.muted } else { ink.text };
        self.write(renderer, name, font, color, Point::new(left, top));
        if is_gone {
            let line = Quad {
                bounds: Rectangle {
                    x: left,
                    y: top + size * 0.68,
                    width,
                    height: look.px(1.5),
                },
                ..Quad::default()
            };
            renderer.fill_quad(line, color);
        }
        if self.names_folders {
            let from = left + name_room + look.px(12.0);
            let folder = fit(
                &file.folder,
                font,
                size,
                (state_left - look.px(16.0) - from).max(1.0),
                1,
            );
            self.write(renderer, folder, font, ink.muted, Point::new(from, top));
        }
    }
}
