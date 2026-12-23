//! `tachy tab`: the tab at the bottom of the screen that shows what the pile gives
//! next. The daemon starts it with a pile, and it ends with the pile. It takes
//! neither the keyboard nor the pointer.

use crate::engine::control::{self, PileNow, Refusal, Request};
use crate::engine::places::Known;
use crate::engine::{Card, History, Places};
use crate::ui::Look;
use crate::{background, screens};
use iced::widget::image::Handle;
use iced::{Element, Size, Task};
use image::GenericImageView;
use image::imageops::FilterType;
use std::thread;
use std::time::{Duration, Instant};

/// How often it asks what comes next.
const ROUND: Duration = Duration::from_millis(150);
/// For a daemon that starts again.
const PATIENCE: Duration = Duration::from_secs(3);
/// Of the design, where the texts have their usual size.
const SIZE: Size = Size::new(470.0, 54.0);
/// The screen is not known here. It has at least this height most often.
const SCREEN: f32 = 1080.0;
/// What stands for the next card.
pub const SIGN: Size = Size::new(46.0, 32.0);
pub const SIGN_RADIUS: f32 = 5.0;

/// What there is to show.
#[derive(Debug, Clone, Default)]
pub struct News {
    pub pile: PileNow,
    /// The next card, and what [`sign`] made of it if it is a picture.
    pub card: Option<(Card, Option<Handle>)>,
    /// A shortcut pastes it.
    pub has_shortcut: bool,
}

#[derive(Debug, Clone)]
pub enum Message {
    /// `None` when there is no pile any more.
    Heard(Option<Box<News>>),
}

pub struct Tab {
    places: Places,
    news: News,
}

impl Tab {
    pub fn boot(places: Places, news: News) -> (Self, Task<Message>) {
        let next = listen(&places, &news);
        (Self { places, news }, next)
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Heard(Some(news)) => {
                self.news = *news;
                listen(&self.places, &self.news)
            }
            Message::Heard(None) => iced::exit(),
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        screens::tab(&self.news, &look())
    }
}

pub fn look() -> Look {
    Look::current(SCREEN)
}

pub fn size() -> Size {
    let look = look();
    Size::new(look.px(SIZE.width), look.px(SIZE.height))
}

/// Waits until there is something else to show.
fn listen(places: &Places, known: &News) -> Task<Message> {
    let (places, known) = (places.clone(), known.clone());
    background::run(move || {
        loop {
            thread::sleep(ROUND);
            let news = look_at(&places, &known);
            let is_new =
                |news: &News| news.pile != known.pile || news.has_shortcut != known.has_shortcut;
            if news.as_ref().is_none_or(is_new) {
                return Message::Heard(news.map(Box::new));
            }
        }
    })
}

/// `None` when there is no pile, or nobody to ask.
pub fn look_at(places: &Places, known: &News) -> Option<News> {
    let start = Instant::now();
    let status = loop {
        match control::ask(places, Request::Status) {
            Err(Refusal::NotRunning) if start.elapsed() < PATIENCE => thread::sleep(ROUND),
            answer => break answer.ok()?,
        }
    };
    let pile = status.pile?;
    let has_shortcut = places.knows(Known::NextShortcut);
    if pile.next == known.pile.next {
        return Some(News {
            pile,
            card: known.card.clone(),
            has_shortcut,
        });
    }
    let read = |history: &History| {
        let Some(card) = pile.next.map(|id| history.card(id)).transpose()?.flatten() else {
            return Ok(None);
        };
        let picture = history.thumbnail(card.id)?;
        Ok(Some((card, picture)))
    };
    let card = History::look(places, read).ok().flatten().flatten();
    Some(News {
        pile,
        card: card.map(|(card, picture)| (card, picture.and_then(|picture| sign(&picture)))),
        has_shortcut,
    })
}

/// How many pixels of a picture there are for one of the design: enough for a sharp
/// screen and large texts.
const FINE: f32 = 3.0;

/// The top of a small picture, in the shape of its place. It is cut here: the
/// software renderer neither cuts a picture that goes over its place nor rounds its
/// corners.
pub fn sign(picture: &[u8]) -> Option<Handle> {
    let picture = image::load_from_memory(picture).ok()?;
    let (width, height) = picture.dimensions();
    let scale = (width as f32 / SIGN.width).min(height as f32 / SIGN.height);
    let part = SIGN * scale;
    let (wide, high) = (part.width.max(1.0) as u32, part.height.max(1.0) as u32);
    let part = picture.crop_imm((width - wide.min(width)) / 2, 0, wide, high);
    let size = SIGN * FINE;
    let (width, height) = (size.width as u32, size.height as u32);
    let part = part.resize_exact(width, height, FilterType::Triangle);
    let mut part = part.into_rgba8();
    let radius = SIGN_RADIUS * FINE;
    for (x, y, pixel) in part.enumerate_pixels_mut() {
        // How far it is in a corner, from the centre of its circle.
        let into = |at: u32, end: f32| {
            let at = at as f32 + 0.5;
            (radius - at).max(at - (end - radius)).max(0.0)
        };
        let outside = into(x, size.width).hypot(into(y, size.height)) - radius;
        let shown = (0.5 - outside).clamp(0.0, 1.0);
        pixel.0[3] = (f32::from(pixel.0[3]) * shown) as u8;
    }
    Some(Handle::from_rgba(width, height, part.into_raw()))
}

#[cfg(target_os = "linux")]
pub use linux::show;

#[cfg(target_os = "linux")]
mod linux {
    use super::{News, PATIENCE, Tab, look_at};
    use crate::desktop::overlay;
    use crate::engine::Places;
    use crate::engine::places::{create_private_file, create_private_folder_of};
    use crate::{cli, preferences};
    use std::cell::RefCell;
    use std::fs::File;
    use std::process::ExitCode;
    use std::thread;
    use std::time::{Duration, Instant};

    /// Shows the tab until the pile is over. It is no failure when there is none,
    /// or when another one shows it.
    pub fn show() -> ExitCode {
        cli::speak_the_chosen_language();
        let Ok(places) = Places::of_user() else {
            return ExitCode::FAILURE;
        };
        let Some(_alone) = be_alone(&places) else {
            return ExitCode::SUCCESS;
        };
        if !overlay::is_offered() {
            // A window would take the keyboard from the one that is pasted in.
            return ExitCode::SUCCESS;
        }
        let prefs = preferences::file_path().map(|path| preferences::load(&path));
        prefs.and_then(Result::ok).unwrap_or_default().apply();
        let Some(news) = look_at(&places, &News::default()) else {
            return ExitCode::SUCCESS;
        };
        let first = RefCell::new(Some((places, news)));
        let boot = move || {
            let (places, news) = first.take().expect("the tab opens once");
            Tab::boot(places, news)
        };
        match overlay::run_tab(boot, super::size()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{error}");
                ExitCode::FAILURE
            }
        }
    }

    /// The one of the last pile can still be on its way out.
    fn be_alone(places: &Places) -> Option<File> {
        let lock = places.tab_lock()?;
        create_private_folder_of(&lock).ok()?;
        let lock = create_private_file(&lock).ok()?;
        let start = Instant::now();
        while lock.try_lock().is_err() {
            if start.elapsed() > PATIENCE {
                return None;
            }
            thread::sleep(Duration::from_millis(50));
        }
        Some(lock)
    }
}

/// Nothing is followed there, so there is no pile.
#[cfg(not(target_os = "linux"))]
pub fn show() -> std::process::ExitCode {
    eprintln!("{}", crate::wording::refusal(&Refusal::NotOnThisSystem));
    std::process::ExitCode::FAILURE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_takes_the_shape_of_its_place() {
        for (width, height) in [(480, 300), (40, 300), (480, 7), (1, 1)] {
            let mut file = std::io::Cursor::new(Vec::new());
            image::RgbaImage::from_pixel(width, height, image::Rgba([9, 8, 7, 255]))
                .write_to(&mut file, image::ImageFormat::Png)
                .unwrap();
            let Some(Handle::Rgba { pixels, width, .. }) = sign(file.get_ref()) else {
                panic!("no picture");
            };
            assert_eq!(width, 138);
            let opacity = |place: usize| pixels[4 * place + 3];
            assert_eq!((opacity(0), opacity(137)), (0, 0), "round corners");
            assert_eq!((opacity(69), opacity(138 * 48)), (255, 255));
        }
        assert!(sign(b"odd").is_none());
    }
}
