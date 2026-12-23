//! What the hand asks of the engine. Each one runs on a thread of its own and
//! comes back as a message, so that nothing holds the window.

use super::deck::{Detail, READY, Small};
use super::lift::Joint;
use super::programs::Errand;
#[cfg(target_os = "linux")]
use super::programs::copy_command;
use super::{Message, close_up};
#[cfg(target_os = "linux")]
use super::{Notice, Tone};
#[cfg(target_os = "linux")]
use crate::desktop::hand_over::Gift;
use crate::engine::change::Change;
use crate::engine::control::{self, Answer, Refusal, Request};
use crate::engine::files::FileList;
use crate::engine::page::web_address;
use crate::engine::save::{self, Folders};
use crate::engine::search::Query;
use crate::engine::service::{Service, State};
use crate::engine::tools::Tools;
use crate::engine::{Card, CardId, Content, Face, History, Places, StorageProblem, openings};
use crate::i18n::{t, t_with};
use crate::logging::{self, Log};
use crate::ui::paper::Paper;
use crate::ui::zoom::{Whole, Wish};
use crate::{background, cli, wording};
use iced::widget::image::Handle;
use iced::{Size, Task};
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, SystemTime};

/// How often the hand asks what is new while it is open.
const ROUND: Duration = Duration::from_millis(700);

/// More names of files than a card can show.
const NAMES: usize = 12;
/// For a daemon to answer once systemd has started it.
const START: Duration = Duration::from_secs(4);

/// What the first picture of the hand needs, read while the letters are loaded.
pub struct Early {
    pub cards: Result<Option<Vec<Card>>, StorageProblem>,
    pub answer: Answer,
    /// The small pictures of the first cards.
    pub pictures: Vec<(CardId, Detail)>,
}

/// How many small pictures one thread decodes.
const PICTURES: usize = 4;

pub fn read_early(places: &Places) -> Receiver<Early> {
    let places = places.clone();
    let (sender, receiver) = channel();
    thread::spawn(move || {
        let early = thread::scope(|scope| {
            let answer = scope.spawn(|| control::ask(&places, Request::Status));
            let cards = History::look(&places, History::cards);
            let first: Vec<CardId> = cards
                .iter()
                .flatten()
                .flatten()
                .take(READY + 2)
                .filter(|card| matches!(card.face, Face::Picture { .. }))
                .map(|card| card.id)
                .collect();
            let threads: Vec<_> = first
                .chunks(PICTURES)
                .map(|cards| {
                    let (places, cards) = (&places, cards.to_vec());
                    scope.spawn(move || details(places, &cards))
                })
                .collect();
            let pictures = threads.into_iter().filter_map(|thread| thread.join().ok());
            Early {
                pictures: pictures.flatten().collect(),
                answer: answer.join().unwrap_or(Err(Refusal::NoAnswer)),
                cards,
            }
        });
        let _ = sender.send(early);
    });
    receiver
}

/// The cards, then the texts to search in.
pub fn read_cards(places: &Places) -> Task<Message> {
    let cards = places.clone();
    let cards = background::run(move || Message::Read(History::look(&cards, History::cards)));
    cards.chain(read_texts(places))
}

pub fn read_texts(places: &Places) -> Task<Message> {
    let places = places.clone();
    background::run(move || {
        let index = History::look(&places, History::index);
        Message::Indexed(index.map(Option::unwrap_or_default))
    })
}

pub fn ask(places: &Places, request: Request) -> Task<Message> {
    let places = places.clone();
    background::run(move || {
        let answer = control::ask(&places, request.clone());
        Message::Answered(request, answer)
    })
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

/// Looks at the names of the types on the clipboard, and not at what they hold.
#[cfg(target_os = "linux")]
pub fn look_at_clipboard() -> Task<Message> {
    use crate::engine::clipboard;
    background::run(|| Message::Offered(clipboard::offered()))
}

#[cfg(not(target_os = "linux"))]
pub fn look_at_clipboard() -> Task<Message> {
    Task::none()
}

/// The small pictures, and the files that are gone.
pub fn read_details(places: &Places, cards: Vec<CardId>) -> Task<Message> {
    if cards.is_empty() {
        return Task::none();
    }
    let places = places.clone();
    background::run(move || Message::Detailed(details(&places, &cards)))
}

fn details(places: &Places, cards: &[CardId]) -> Vec<(CardId, Detail)> {
    let details = History::look(places, |history| {
        let read = |id: &CardId| Some((*id, detail(history, *id)?));
        Ok(cards.iter().filter_map(read).collect())
    });
    details.ok().flatten().unwrap_or_default()
}

fn detail(history: &History, id: CardId) -> Option<Detail> {
    if let Some(file) = history.thumbnail(id).ok()? {
        return Some(Detail::Picture(small(&file)));
    }
    Some(match history.content(id).ok()?? {
        Content::Files(files) => Detail::Files {
            names: files.names().take(NAMES).collect(),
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

/// The cards that are brought closer, one after the other. A large picture takes
/// hundreds of megabytes while it is decoded, and an arrow that is held down goes
/// over many of them.
#[derive(Debug, Clone, Default)]
pub struct Queue(Arc<Line>);

#[derive(Debug, Default)]
struct Line {
    /// The number of the last one that was asked for.
    last: AtomicU64,
    decodes: Mutex<()>,
}

/// The place of one card in it.
struct Ticket {
    line: Arc<Line>,
    number: u64,
}

impl Queue {
    /// Nobody waits any more for those that came before.
    fn join(&self) -> Ticket {
        Ticket {
            line: self.0.clone(),
            number: self.0.last.fetch_add(1, Ordering::Relaxed) + 1,
        }
    }
}

impl Ticket {
    /// Waits until no other picture is decoded. `None` when another card was asked
    /// for meanwhile.
    fn turn(&self) -> Option<MutexGuard<'_, ()>> {
        let turn = self.line.decodes.lock();
        let turn = turn.unwrap_or_else(PoisonError::into_inner);
        (self.line.last.load(Ordering::Relaxed) == self.number).then_some(turn)
    }
}

/// All that a card holds, with the first place of what was searched for.
pub fn read_whole(places: &Places, queue: &Queue, card: &Card, query: Query) -> Task<Message> {
    let (places, ticket, id) = (places.clone(), queue.join(), card.id);
    let is_picture = matches!(card.face, Face::Picture { .. });
    let read = background::run(move || {
        // The others are small, and a list of files can wait for a network folder.
        let _turn = if is_picture {
            Some(ticket.turn()?)
        } else {
            None
        };
        let content = History::look(&places, |history| history.content(id));
        let content = content.map(|content| content.flatten().map(|it| opened(it, &query)));
        Some(Message::Opened(id, content))
    });
    read.and_then(Task::done)
}

fn opened(content: Content, query: &Query) -> close_up::Content {
    match content {
        Content::Text(bytes) => {
            let text: Arc<str> = String::from_utf8_lossy(&bytes).into();
            let paper = Paper::new(&text);
            close_up::Content::Text {
                first: paper.first_with(query),
                paper: Arc::new(paper),
                changes: Change::ALL
                    .into_iter()
                    .filter(|change| change.of(&text).is_some())
                    .collect(),
                text,
            }
        }
        Content::Picture { bytes, .. } => {
            Whole::decode(&bytes).map_or(close_up::Content::NoPicture, close_up::Content::Picture)
        }
        Content::Files(files) => close_up::Content::Files(files.seen()),
    }
}

/// The pixels of a part of a picture.
pub fn draw_part(card: CardId, whole: Whole, wish: Wish) -> Task<Message> {
    background::run(move || Message::Drawn(card, whole.draw(&wish)))
}

/// Writes a card in a new file of the user.
pub fn save(places: &Places, card: CardId, name: String) -> Task<Message> {
    let places = places.clone();
    background::run(move || {
        let content = match History::look(&places, |history| history.content(card)) {
            Ok(content) => content.flatten(),
            Err(problem) => return Message::Saved(Err(wording::storage(&problem))),
        };
        let folders = Folders::of_user();
        let saved = match (content, folders) {
            (Some(content), Some(folders)) => save::save(&content, &name, &folders),
            (None, _) => return Message::Saved(Err(t("refusal_no_card").to_string())),
            (_, None) => None,
        };
        let saved = saved.unwrap_or_else(|| Err(io::ErrorKind::NotFound.into()));
        Message::Saved(match saved {
            Ok(path) => Ok(save::shown(&path)),
            Err(error) => {
                tracing::error!("a card is not saved: {error}");
                Err(wording::unwritten(&error))
            }
        })
    })
}

/// Looks for the programs that can do something with a card.
#[cfg(target_os = "linux")]
pub fn look_at_tools() -> Task<Message> {
    let programs = background::run(Tools::look);
    programs.then(|tools| {
        let known = Task::done(Message::Tools(tools.clone()));
        // The desktop takes longer to answer.
        let all = background::run(move || {
            Message::Tools(Tools {
                has_file_manager: crate::desktop::file_manager::is_there(),
                ..tools
            })
        });
        known.chain(all)
    })
}

#[cfg(not(target_os = "linux"))]
pub fn look_at_tools() -> Task<Message> {
    Task::none()
}

#[cfg(target_os = "linux")]
pub use crate::engine::helper::Leash;

/// No program works for Tachy there.
#[cfg(not(target_os = "linux"))]
#[derive(Debug, Clone, Default)]
pub struct Leash(());

#[cfg(not(target_os = "linux"))]
impl Leash {
    pub fn stop(&self) {}
}

/// The languages of tesseract.
#[cfg(target_os = "linux")]
fn language() -> &'static str {
    match crate::i18n::locale() {
        crate::i18n::Locale::En => "eng",
        crate::i18n::Locale::Fr => "fra",
    }
}

/// The command that installs tesseract here. `None` when nobody knows it.
#[cfg(target_os = "linux")]
pub fn how_to_install_a_reader() -> Option<String> {
    crate::engine::reader::install_command(language(), true)
}

#[cfg(not(target_os = "linux"))]
pub fn how_to_install_a_reader() -> Option<String> {
    None
}

/// Reads the text of a picture.
#[cfg(target_os = "linux")]
pub fn read_text(places: &Places, card: CardId, tesseract: PathBuf, leash: Leash) -> Task<Message> {
    use crate::engine::reader::{self, Unread};
    let places = places.clone();
    let read = move |leash: &Leash| {
        let refuse = |words: String| Notice {
            words,
            tone: Tone::Warning,
            actions: Vec::new(),
        };
        let content = content_of(&places, card).map_err(refuse)?;
        let Content::Picture { mime_type, bytes } = content else {
            return Err(refuse(wording::unread(&Unread::NoPicture)));
        };
        let text = reader::read(&tesseract, &mime_type, bytes, language(), leash);
        text.map_err(|reason| {
            let command = (reason == Unread::NoLanguage)
                .then(|| reader::install_command(language(), false))
                .flatten();
            Notice {
                actions: Vec::from_iter(command.map(copy_command)),
                ..refuse(wording::unread(&reason))
            }
        })
    };
    background::run(move || {
        let text = read(&leash);
        Message::HasRead((!leash.is_stopped()).then_some(text))
    })
}

#[cfg(not(target_os = "linux"))]
pub fn read_text(_: &Places, _: CardId, _: PathBuf, _: Leash) -> Task<Message> {
    Task::none()
}

#[cfg(target_os = "linux")]
fn content_of(places: &Places, card: CardId) -> Result<Content, String> {
    let content = History::look(places, |history| history.content(card));
    let content = content.map_err(|problem| wording::storage(&problem))?;
    content
        .flatten()
        .ok_or_else(|| t("refusal_no_card").to_string())
}

/// Reads what another program is to get, each card with what it is called.
#[cfg(target_os = "linux")]
pub fn prepare(
    places: &Places,
    errand: Errand,
    cards: Vec<(CardId, String)>,
    tools: Tools,
) -> Task<Message> {
    let places = places.clone();
    background::run(move || Message::Ready(gift(&places, errand, &cards, tools)))
}

#[cfg(not(target_os = "linux"))]
pub fn prepare(_: &Places, _: Errand, _: Vec<(CardId, String)>, _: Tools) -> Task<Message> {
    Task::none()
}

#[cfg(target_os = "linux")]
fn gift(
    places: &Places,
    errand: Errand,
    cards: &[(CardId, String)],
    tools: Tools,
) -> Result<Gift, String> {
    use crate::engine::picture;
    let missing = || t("lift_no_file").to_string();
    let mut files = FileList::default();
    let mut made = Vec::new();
    for (card, name) in cards {
        let (extension, bytes) = match (errand, content_of(places, *card)?) {
            (_, Content::Files(list)) => {
                files.join(list.still_there());
                continue;
            }
            (Errand::Annotate, Content::Picture { mime_type, bytes }) => {
                // Photogenic reads these two and PNG.
                let is_read = ["image/jpeg", "image/webp"].contains(&&*mime_type);
                let picture = if is_read || mime_type == picture::PNG {
                    Some(bytes)
                } else {
                    picture::to_png(&bytes)
                };
                return Ok(Gift::Annotate {
                    photogenic: tools.photogenic.unwrap_or_default(),
                    picture: picture.ok_or_else(|| t("unread_no_picture").to_string())?,
                });
            }
            (_, Content::Picture { mime_type, bytes }) => (picture::extension(&mime_type), bytes),
            (_, Content::Text(text)) => ("txt", text),
        };
        let name = save::file_name(name, extension);
        made.push((format!("{name}.{extension}"), bytes));
    }
    if errand == Errand::Show {
        let files = files.into_addresses();
        return (!files.is_empty())
            .then_some(Gift::Show(files))
            .ok_or_else(missing);
    }
    let files: Vec<PathBuf> = files.paths().flatten().collect();
    if files.is_empty() && made.is_empty() {
        return Err(missing());
    }
    Ok(Gift::Send {
        tetrapod: tools.tetrapod.unwrap_or_default(),
        files,
        made,
    })
}

/// Makes one copy of several cards: texts, or lists of files.
pub fn join(places: &Places, cards: Vec<CardId>, joint: Joint) -> Task<Message> {
    let places = places.clone();
    background::run(move || {
        let read = |history: &History| {
            let contents = cards.iter().map(|card| history.content(*card));
            contents.collect::<Result<Vec<_>, _>>()
        };
        let contents = History::look(&places, read).map_err(|error| wording::storage(&error));
        let contents = contents.map(Option::unwrap_or_default);
        Message::Joined(contents.and_then(|contents| joined(contents, joint)))
    })
}

fn joined(contents: Vec<Option<Content>>, joint: Joint) -> Result<Request, String> {
    let mut texts = Vec::new();
    let mut files = FileList::default();
    for content in contents {
        match content.ok_or_else(|| t("refusal_no_card").to_string())? {
            Content::Text(text) => texts.push(String::from_utf8_lossy(&text).into_owned()),
            Content::Files(list) => files.join(list.still_there()),
            Content::Picture { .. } => {}
        }
    }
    if !texts.is_empty() {
        Ok(Request::Make(joint.join(&texts)))
    } else if files.is_empty() {
        Err(t("lift_no_file").to_string())
    } else {
        Ok(Request::MakeFiles(files.to_uri_list()))
    }
}

/// The address of a link, whole.
pub fn read_address(places: &Places, card: CardId) -> Task<Message> {
    let places = places.clone();
    background::run(move || {
        let content = History::look(&places, |history| history.content(card));
        Message::Address(match content.ok().flatten().flatten() {
            Some(Content::Text(text)) => web_address(&String::from_utf8_lossy(&text)),
            _ => None,
        })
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

/// Starts the service, and waits until the daemon answers.
pub fn start_service(places: &Places) -> Task<Message> {
    let places = places.clone();
    background::run(move || {
        let start = SystemTime::now();
        let state =
            Service::of_user().and_then(|service| service.install().map(|()| service.state()));
        Message::Service(
            state
                .map_err(told)
                .and_then(|state| until_it_answers(&places, start, state)),
        )
    })
}

/// Has systemd start the daemon again. When only a daemon of another version
/// should be replaced, the service has to start this very program, or the next
/// daemon would be of the same version as the last.
pub fn restart_service(places: &Places, only_ours: bool) -> Task<Message> {
    let places = places.clone();
    background::run(move || {
        let start = SystemTime::now();
        let state = Service::of_user().and_then(|service| {
            if !only_ours || service.starts_this_program() {
                service.restart()?;
            }
            Ok(service.state())
        });
        Message::Service(
            state
                .map_err(told)
                .and_then(|state| until_it_answers(&places, start, state)),
        )
    })
}

fn until_it_answers(places: &Places, start: SystemTime, state: State) -> Result<State, String> {
    while control::ask(places, Request::Status) == Err(Refusal::NotRunning) {
        if start.elapsed().is_ok_and(|elapsed| elapsed > START) {
            return Err(why_not_started(start));
        }
        thread::sleep(Duration::from_millis(20));
    }
    Ok(state)
}

/// Keeps how long this opening took, for `tachy status`.
pub fn keep_opening(places: &Places, took: Duration) -> Task<Message> {
    let places = places.clone();
    background::run(move || {
        if let Err(error) = openings::add(&places, took) {
            tracing::warn!("the time of this opening is not kept: {error}");
        }
    })
    .discard()
}

/// The daemon says it in its log.
fn why_not_started(start: SystemTime) -> String {
    let log = Log::Daemon.path().unwrap_or_default();
    let reason = logging::reason_to_stop(&log, start)
        .unwrap_or_else(|| t_with("start_see_log", &[("path", &log.to_string_lossy())]));
    t_with("start_failed", &[("reason", &reason)])
}

/// Deletes the history, with or without the daemon.
pub fn clear(places: &Places) -> Task<Message> {
    let places = places.clone();
    background::run(move || Message::Cleared(cli::clear_history(&places)))
}

/// Erases the last minutes for good, with or without the daemon.
pub fn forget(places: &Places, since: Option<i64>, with_pins: bool) -> Task<Message> {
    let places = places.clone();
    background::run(move || Message::Forgot(cli::forget_since(&places, since, with_pins)))
}

/// Looks for the programs that can go on the list of those never kept.
#[cfg(target_os = "linux")]
pub fn look_at_programs(list: Vec<String>) -> Task<Message> {
    background::run(move || Message::Programs(crate::engine::programs::look(&list)))
}

#[cfg(not(target_os = "linux"))]
pub fn look_at_programs(_: Vec<String>) -> Task<Message> {
    Task::none()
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
    t_with("service_failed", &[("error", &error.to_string())])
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
        Message::Measured(History::look(&places, History::space).ok().flatten())
    })
}

/// The answer to everything when there is no folder for the data of the user.
pub fn nowhere() -> Task<Message> {
    let nothing = StorageProblem::Other(t("no_data_folder").to_string());
    Task::done(Message::Read(Err(nothing)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_decoded_one_at_a_time_and_only_the_last_one() {
        let queue = Queue::default();
        let first = queue.join();
        let turn = first.turn();
        assert!(turn.is_some());
        // The arrow is held while the first one is decoded.
        let others: Vec<Ticket> = (0..5).map(|_| queue.join()).collect();
        assert!(first.line.decodes.try_lock().is_err());
        let waiting: Vec<_> = others
            .into_iter()
            .map(|ticket| thread::spawn(move || ticket.turn().is_some()))
            .collect();
        drop(turn);
        let decoded = waiting.into_iter().map(|thread| thread.join().unwrap());
        assert_eq!(
            decoded.collect::<Vec<_>>(),
            [false, false, false, false, true]
        );
        assert!(first.turn().is_none());
    }
}
