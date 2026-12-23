//! What the hand asks of the engine. Each one runs on a thread of its own and
//! comes back as a message, so that nothing holds the window.

use super::Message;
use super::deck::{Detail, Small};
use crate::background;
use crate::engine::control::{self, Request};
use crate::engine::service::{Service, State};
use crate::engine::{CardId, Content, History, Places, StorageProblem};
use crate::i18n::t;
use iced::widget::image::Handle;
use iced::{Size, Task};
use std::io;
use std::thread;
use std::time::Duration;

/// How often the hand asks what is new while it is open.
const ROUND: Duration = Duration::from_millis(700);

/// The cards, then the texts to search in.
pub fn read_cards(places: &Places) -> Task<Message> {
    let (cards, texts) = (places.clone(), places.clone());
    let cards = background::run(move || {
        Message::Read(
            History::read(&cards)
                .and_then(|history| history.map(|history| history.cards()).transpose()),
        )
    });
    let texts = background::run(move || {
        let index = History::read(&texts).and_then(|history| match history {
            Some(history) => history.index(),
            None => Ok(Default::default()),
        });
        Message::Indexed(index)
    });
    cards.chain(texts)
}

pub fn ask(places: &Places, request: Request) -> Task<Message> {
    let places = places.clone();
    background::run(move || Message::Answered(request, control::ask(&places, request)))
}

/// Asks the daemon how it is, now, then again in a moment for as long as the
/// hand is open.
pub fn listen(places: &Places) -> Task<Message> {
    listen_after(places, Duration::ZERO)
}

pub fn listen_later(places: &Places) -> Task<Message> {
    listen_after(places, ROUND)
}

fn listen_after(places: &Places, pause: Duration) -> Task<Message> {
    let places = places.clone();
    background::run(move || {
        thread::sleep(pause);
        Message::Heard(control::ask(&places, Request::Status))
    })
}

/// The small pictures, and the files that are gone.
pub fn read_details(places: &Places, cards: Vec<CardId>) -> Task<Message> {
    if cards.is_empty() {
        return Task::none();
    }
    let places = places.clone();
    background::run(move || {
        let details = History::read(&places).map(|history| {
            let Some(history) = history else {
                return Vec::new();
            };
            let read = |id| Some((id, detail(&history, id)?));
            cards.into_iter().filter_map(read).collect()
        });
        Message::Detailed(details.unwrap_or_default())
    })
}

fn detail(history: &History, id: CardId) -> Option<Detail> {
    if let Some(file) = history.thumbnail(id).ok()? {
        return Some(Detail::Picture(small(&file)));
    }
    Some(match history.content(id).ok()?? {
        Content::Files(files) => Detail::Files {
            lost: files
                .paths()
                .flatten()
                .filter(|path| path.try_exists().is_ok_and(|is_there| !is_there))
                .count(),
        },
        _ => Detail::Picture(None),
    })
}

fn small(file: &[u8]) -> Option<Small> {
    let picture = image::load_from_memory(file).ok()?.into_rgba8();
    let (width, height) = picture.dimensions();
    Some(Small {
        size: Size::new(width as f32, height as f32),
        picture: Handle::from_rgba(width, height, picture.into_raw()),
    })
}

/// Looks at the service, and repairs one that starts another file: Colony may
/// have moved the program.
pub fn look_at_service() -> Task<Message> {
    background::run(|| {
        let state = Service::of_user().and_then(|service| match service.state() {
            State::Outdated => service.install().map(|()| service.state()),
            state => Ok(state),
        });
        Message::Service(state.map_err(told))
    })
}

pub fn start_service() -> Task<Message> {
    background::run(|| {
        let state =
            Service::of_user().and_then(|service| service.install().map(|()| service.state()));
        Message::Service(state.map_err(told))
    })
}

pub fn remove_service() -> Task<Message> {
    background::run(|| {
        let state =
            Service::of_user().and_then(|service| service.remove().map(|()| service.state()));
        Message::Service(state.map_err(told))
    })
}

fn told(error: io::Error) -> String {
    tracing::error!("the service: {error}");
    error.to_string()
}

/// Whether this desktop lets a program follow the clipboard, once it is known
/// that none does.
#[cfg(target_os = "linux")]
pub fn look_at_desktop() -> Task<Message> {
    use crate::engine::clipboard::{self, Support};
    background::run(|| Message::Support(clipboard::support() != Support::NotOffered))
}

#[cfg(not(target_os = "linux"))]
pub fn look_at_desktop() -> Task<Message> {
    Task::none()
}

/// The room on the disk.
pub fn measure(places: &Places) -> Task<Message> {
    let places = places.clone();
    background::run(move || {
        let space = History::read(&places)
            .ok()
            .flatten()
            .and_then(|history| history.space().ok());
        Message::Measured(space)
    })
}

/// The answer to everything when there is no folder for the data of the user.
pub fn nowhere() -> Task<Message> {
    let nothing = StorageProblem::Other(t("no_data_folder").to_string());
    Task::done(Message::Read(Err(nothing)))
}
