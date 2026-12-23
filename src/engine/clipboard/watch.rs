//! Follows the clipboard: one thread hears of each copy, others read them.
//!
//! What the desktop offers belongs to the thread that listens, and so does the
//! next copy. This thread therefore asks for the types and leaves the reading
//! to another one, so that a slow program delays nobody.

use super::choice::{Choice, Wanted, is_blank, is_of_a_tool, is_only_a_picture};
use super::{Support, read, sorted, support_from};
use crate::engine::card::{Content, Draft, FORMATS};
use crate::engine::control::NotKept;
use crate::engine::files::FileList;
use crate::engine::history;
use crate::engine::hyprland::{self, Window};
use crate::engine::origin::{self, Owner};
use crate::engine::page::Page;
use crate::engine::pause::Pause;
use crate::engine::programs;
use std::fs::File;
use std::os::fd::OwnedFd;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::sync_channel;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};
use wl_clipboard_rs::paste::Seat;
use wl_clipboard_rs::watch::{ClipboardEvent, ClipboardType, Offer, Watcher};

/// Copies read at the same time. Each can take the memory of the largest item.
const READERS: usize = 4;
/// The HTML that goes with one picture is short, unless the picture is inside:
/// its start is enough.
const HTML: u64 = 64 * 1024;
/// The formatting of a text is left out when it is larger, in bytes.
const FORMAT: u64 = 1_000_000;
/// Before an empty copy is read once more. XWayland can deliver nothing at
/// first.
const SECOND_TRY: Duration = Duration::from_millis(100);
/// For the thread that listens to take what the desktop has told it.
const MOMENT: Duration = Duration::from_millis(30);
/// For the desktop to say once more what it offers.
const PATIENCE: Duration = Duration::from_secs(2);

/// What the daemon and the threads that watch tell each other.
#[derive(Debug, Default)]
pub struct Shared {
    pausing: Mutex<Pause>,
    /// The largest copy that is read, in bytes.
    pub item_bytes: AtomicU64,
    /// The programs whose copies are not read.
    pub never_kept: Mutex<Vec<String>>,
    /// The number of the last copy.
    newest: AtomicU64,
    /// The types that are on the clipboard since the last thing that was heard.
    heard: Mutex<Vec<String>>,
}

impl Shared {
    pub fn pause(&self) -> MutexGuard<'_, Pause> {
        self.pausing.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The number of the last copy that this thread heard of. The daemon can hear of
    /// it a little later.
    pub fn newest(&self) -> Ticket {
        self.newest.load(Ordering::Acquire)
    }

    fn hear(&self, types: &[String]) {
        *self.heard.lock().unwrap_or_else(PoisonError::into_inner) = types.to_vec();
    }

    /// Waits until the thread that listens has heard of the present copy, for
    /// whoever erases what was copied until now. A busy computer can hold it back.
    pub fn catch_up(&self) {
        // The desktop tells its programs in order, so this answer comes last.
        let Some(present) = super::offered() else {
            return;
        };
        let start = Instant::now();
        // Another copy of the same types looks the same: it has this moment.
        thread::sleep(MOMENT);
        let is_behind = || {
            let heard = self.heard.lock();
            *heard.unwrap_or_else(PoisonError::into_inner) != present
        };
        while is_behind() && start.elapsed() < PATIENCE {
            thread::sleep(MOMENT / 10);
        }
    }

    /// Whether this copy is left out. One copy is enough to end a
    /// [`Pause::NextCopy`], but for the one that was there when the watch
    /// started: it can be from before the user asked.
    fn refusal(&self, is_first: bool) -> Option<NotKept> {
        let mut pause = self.pause();
        if pause.is_on(history::now()) {
            Some(NotKept::Paused)
        } else if *pause == Pause::NextCopy {
            if !is_first {
                *pause = Pause::No;
            }
            Some(NotKept::Skipped)
        } else {
            None
        }
    }
}

/// Whether the window that has the keyboard is one of a program whose copies are
/// not read. When Hyprland does not say which program it is, nothing is read
/// either. Another desktop never says it, and the list does nothing there.
fn listed(shared: &Shared, window: &mut Option<Option<Window>>) -> Option<NotKept> {
    let list = shared.never_kept.lock();
    let list = list.unwrap_or_else(PoisonError::into_inner).clone();
    if list.is_empty() {
        return None;
    }
    let active = match hyprland::ask_for_active_window() {
        Ok(active) => active,
        Err(error) if hyprland::is_here() => {
            tracing::warn!("Hyprland does not say which window copies: {error}");
            return Some(NotKept::Listed(None));
        }
        Err(_) => None,
    };
    let refusal = match active.as_ref().map(Window::program) {
        None => None,
        Some(None) => Some(NotKept::Listed(None)),
        Some(Some(class)) => programs::is_listed(&list, &class)
            .then(|| NotKept::Listed(Some(programs::name_of(&class)))),
    };
    *window = Some(active);
    refusal
}

/// The number of a copy, in the order in which they came.
pub type Ticket = u64;

#[derive(Debug)]
pub enum Watched {
    /// Something was copied.
    Copied {
        ticket: Ticket,
        /// The names of its types, sorted.
        types: Vec<String>,
        watch: Watch,
    },
    /// The content that [`Watch::Reading`] announced.
    Read {
        ticket: Ticket,
        result: Result<Box<Draft>, NotKept>,
        /// The program that had the keyboard at that time.
        owner: Option<Owner>,
    },
    /// The clipboard is empty since then: the program that made the copy has
    /// ended, or it took its copy back.
    Emptied(Instant),
    /// Nothing more will come. The desktop is gone, most often.
    Ended(String),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Watch {
    /// Offered by Tachy, with the number of the offer.
    Own(u64),
    Reading,
    NotKept(NotKept),
}

/// Starts to follow the clipboard. The first report is about what it holds now,
/// which is not read when `left_out` says why.
pub fn start(
    shared: Arc<Shared>,
    left_out: Option<NotKept>,
    report: impl Fn(Watched) + Clone + Send + 'static,
) -> Result<(), Support> {
    let mut watcher = Watcher::new(ClipboardType::Regular, Seat::Unspecified)
        .inspect_err(|error| tracing::error!("cannot follow the clipboard: {error}"))
        .map_err(|error| support_from(&error))?;
    thread::spawn(move || {
        let end = follow(&mut watcher, &shared, left_out.as_ref(), &report);
        report(Watched::Ended(end));
    });
    Ok(())
}

fn follow(
    watcher: &mut Watcher,
    shared: &Arc<Shared>,
    left_out: Option<&NotKept>,
    report: &(impl Fn(Watched) + Clone + Send + 'static),
) -> String {
    let (take_place, free_place) = sync_channel::<()>(READERS);
    let free_place = Arc::new(Mutex::new(free_place));
    for ticket in 1.. {
        let (types, mut offer) = match watcher.next_event() {
            Ok(Some(ClipboardEvent::Changed {
                mime_types, offer, ..
            })) => (mime_types, offer),
            Ok(Some(ClipboardEvent::Cleared { .. })) => {
                shared.hear(&[]);
                report(Watched::Emptied(Instant::now()));
                continue;
            }
            Ok(None) => break,
            Err(error) => return error.to_string(),
        };

        // The names of the types, and nothing else, decide what is read.
        let choice = Choice::of(&types);
        let types = sorted(types);
        let tell = |watch| {
            report(Watched::Copied {
                ticket,
                types: types.clone(),
                watch,
            });
        };
        if let Choice::Own(number) = choice {
            shared.hear(&types);
            tell(Watch::Own(number));
            continue;
        }
        shared.newest.store(ticket, Ordering::Release);
        shared.hear(&types);
        let is_first = ticket == 1;
        let left_out = left_out.filter(|_| is_first).cloned();
        let refusal = shared.refusal(is_first).or(left_out);
        // Asked for before anything is read, and only when it matters.
        let mut window = None;
        let is_read = refusal.is_none() && matches!(choice, Choice::Read(_));
        let refusal = refusal.or_else(|| is_read.then(|| listed(shared, &mut window))?);
        let mut wanted = match (choice, refusal) {
            (Choice::Secret, _) => {
                tell(Watch::NotKept(NotKept::Secret));
                continue;
            }
            (_, Some(refusal)) => {
                tell(Watch::NotKept(refusal));
                continue;
            }
            (Choice::Read(wanted), None) => wanted,
            (Choice::OtherKind | Choice::Own(_), None) => {
                tell(Watch::NotKept(NotKept::OtherKind));
                continue;
            }
        };
        tell(Watch::Reading);

        let pipes = ask_and_choose(&mut offer, &mut wanted);
        let limit = shared.item_bytes.load(Ordering::Relaxed);
        let (report, take_place, free_place) =
            (report.clone(), take_place.clone(), free_place.clone());
        let (types, shared) = (types.clone(), shared.clone());
        thread::spawn(move || {
            let origin = origin::of(window.unwrap_or_else(hyprland::active_window));
            // Waited for here: programs that are stuck must not keep the next
            // event from being heard.
            let _ = take_place.send(());
            // A picture can be made to break its decoder. The next copy must
            // still be read.
            let read = || match pipes.and_then(|pipes| pipes.read(limit)) {
                Err(NotKept::Emptied) => {
                    read_again(&types, &wanted, limit, || shared.newest() == ticket)
                }
                result => result,
            };
            let result = catch_unwind(AssertUnwindSafe(read))
                .unwrap_or(Err(NotKept::OtherKind))
                .map(|draft| Draft {
                    source: origin.source.filter(|_| !is_of_a_tool(&types)),
                    ..draft
                })
                .map(Box::new);
            report(Watched::Read {
                ticket,
                result,
                owner: origin.owner,
            });
            if let Ok(places) = free_place.lock() {
                let _ = places.recv();
            }
        });
    }
    String::from("stopped")
}

/// Asks once more for a copy that came empty. Still empty, it says something:
/// [`NotKept::Emptied`].
fn read_again(
    types: &[String],
    wanted: &Wanted,
    limit: u64,
    is_newest: impl Fn() -> bool,
) -> Result<Draft, NotKept> {
    thread::sleep(SECOND_TRY);
    let mut watcher =
        Watcher::new(ClipboardType::Regular, Seat::Unspecified).map_err(|_| NotKept::Blank)?;
    let cancel = watcher.cancel_handle();
    thread::spawn(move || {
        thread::sleep(PATIENCE);
        cancel.cancel();
    });
    let result = match watcher.next_event() {
        // Types and content are of the same copy, so a secret that came since
        // is not read here.
        Ok(Some(ClipboardEvent::Changed {
            mime_types,
            mut offer,
            ..
        })) if sorted(mime_types.clone()) == types => {
            ask(&mut offer, wanted).and_then(|pipes| pipes.read(limit))
        }
        // It was emptied for good.
        Ok(Some(ClipboardEvent::Cleared { .. })) => Err(NotKept::Emptied),
        _ => return Err(NotKept::Blank),
    };
    // What was read can be a newer copy, which has a number of its own.
    match result {
        _ if !is_newest() => Err(NotKept::Blank),
        // Only a text clears the clipboard.
        Err(NotKept::Emptied) if wanted.text.is_none() => Err(NotKept::Blank),
        result => result,
    }
}

/// What was asked for, in the order in which it is read: a program that sends
/// one answer after the other must not wait for the second.
struct Pipes {
    gnome_files: Option<File>,
    files: Option<File>,
    text: Option<File>,
    html: Option<Format>,
    rtf: Option<Format>,
    picture_name: Option<File>,
    picture: Option<(String, File)>,
    firefox_page: Option<File>,
    chromium_page: Option<File>,
    link: Option<File>,
}

/// The formatting of a text on its way.
struct Format {
    /// What was read of it already.
    start: Vec<u8>,
    /// `None` once it was read to its end.
    rest: Option<File>,
}

impl Format {
    /// Whether it is the HTML of one picture and nothing else. `None` when it does
    /// not come.
    fn is_picture(&mut self) -> Option<bool> {
        let (start, is_cut) = read::start(self.rest.as_mut()?, HTML)?;
        let is_picture = is_only_a_picture(&String::from_utf8_lossy(&start), is_cut);
        self.start = start;
        self.rest.take_if(|_| !is_cut);
        Some(is_picture)
    }

    /// All of it. A copy can do without.
    fn read(mut self) -> Option<Vec<u8>> {
        if let Some(rest) = &mut self.rest {
            let left = FORMAT.checked_sub(self.start.len() as u64)?;
            self.start.extend(read::quickly(rest, left)?);
        }
        Some(self.start).filter(|bytes| !bytes.is_empty())
    }
}

/// `None` for a type that the copy does not have. One that cannot be asked for,
/// without a file descriptor left for example, is not an empty one.
fn receive(offer: &mut Offer<'_>, name: Option<&String>) -> Result<Option<File>, NotKept> {
    let Some(name) = name else {
        return Ok(None);
    };
    match offer.receive(name) {
        Ok(pipe) => Ok(Some(OwnedFd::from(pipe).into())),
        Err(error) => {
            tracing::warn!("cannot ask for {name}: {error}");
            Err(NotKept::NoAnswer)
        }
    }
}

/// Asks for a copy, and for its text or its picture, not both, when it has HTML.
/// `wanted` is then what a second try has to ask for.
fn ask_and_choose(offer: &mut Offer<'_>, wanted: &mut Wanted) -> Result<Pipes, NotKept> {
    let mut pipes = ask(offer, wanted)?;
    if wanted.picture.is_none() {
        return Ok(pipes);
    }
    if let Some(html) = &mut pipes.html {
        // The picture of a text is never asked for: a spreadsheet would draw it
        // for nothing. The text is on its way already, so a quick second copy
        // loses none of the two.
        let is_picture = html.is_picture();
        if is_picture == Some(true) {
            (pipes.text, pipes.html, pipes.rtf) = (None, None, None);
            (wanted.text, wanted.html, wanted.rtf) = (None, None, None);
            pipes.picture = ask_picture(offer, wanted)?;
        } else {
            wanted.picture = None;
            pipes.html.take_if(|_| is_picture.is_none());
        }
    }
    Ok(pipes)
}

/// Asks for everything at once, but for a picture that has HTML beside it.
fn ask(offer: &mut Offer<'_>, wanted: &Wanted) -> Result<Pipes, NotKept> {
    let mut ask = |name: &Option<String>| receive(offer, name.as_ref());
    let format = |pipe: Option<File>| {
        pipe.map(|pipe| Format {
            start: Vec::new(),
            rest: Some(pipe),
        })
    };
    let gnome_files = ask(&wanted.gnome_files)?;
    let files = ask(&wanted.files)?;
    // The first one that is read, when it has to say what the copy is.
    let has_first = wanted.picture.is_some();
    let first = if has_first { ask(&wanted.html)? } else { None };
    let text = ask(&wanted.text)?;
    // A copy can do without this and what follows.
    let html = first.or_else(|| {
        let html = wanted.html.as_ref().filter(|_| !has_first);
        ask(&html.cloned()).unwrap_or_default()
    });
    let mut pipes = Pipes {
        gnome_files,
        files,
        text,
        html: format(html),
        rtf: format(ask(&wanted.rtf).unwrap_or_default()),
        picture_name: ask(&wanted.picture_name).unwrap_or_default(),
        picture: None,
        firefox_page: ask(&wanted.firefox_page).unwrap_or_default(),
        chromium_page: ask(&wanted.chromium_page).unwrap_or_default(),
        link: ask(&wanted.link).unwrap_or_default(),
    };
    if pipes.html.is_none() {
        pipes.picture = ask_picture(offer, wanted)?;
    }
    Ok(pipes)
}

fn ask_picture(offer: &mut Offer<'_>, wanted: &Wanted) -> Result<Option<(String, File)>, NotKept> {
    let pipe = receive(offer, wanted.picture.as_ref())?;
    let name = wanted
        .picture
        .as_ref()
        .map(|name| name.to_ascii_lowercase());
    Ok(name.zip(pipe))
}

impl Pipes {
    fn read(mut self, limit: u64) -> Result<Draft, NotKept> {
        // A program that sends one answer after the other is still at this one.
        let has_begun = (self.html.as_ref()).is_some_and(|html| !html.start.is_empty());
        let html = self.html.take_if(|_| has_begun).and_then(Format::read);
        let draft = self.read_content(limit)?;
        let mut formats = Vec::new();
        if matches!(draft.content, Content::Text(_)) {
            let html = html.or_else(|| self.html.take()?.read());
            let rtf = self.rtf.take().and_then(Format::read);
            let all = FORMATS.into_iter().zip([html, rtf]);
            formats.extend(all.filter_map(|(name, bytes)| Some((name.to_string(), bytes?))));
        }
        let page = self.read_page();
        Ok(Draft {
            page: Some(page).filter(|page| !page.is_empty()),
            formats,
            ..draft
        })
    }

    fn read_content(&mut self, limit: u64) -> Result<Draft, NotKept> {
        // Until something comes that is not empty, or a single zero byte.
        let mut nothing = NotKept::Emptied;
        if let Some(pipe) = &mut self.gnome_files {
            let list = read::all(pipe, limit)?;
            let files = FileList::from_gnome(&list);
            return if files.is_empty() {
                Err(if list.is_empty() {
                    nothing
                } else {
                    NotKept::Blank
                })
            } else {
                Ok(Draft::of_files(files))
            };
        }
        if let Some(pipe) = &mut self.files {
            let list = read::all(pipe, limit)?;
            let files = FileList::from_uri_list(&list);
            if files.has_files() {
                return Ok(Draft::of_files(files));
            }
            if !list.is_empty() {
                nothing = NotKept::Blank;
            }
        }
        if let Some(pipe) = &mut self.text {
            let text = read::all(pipe, limit)?;
            if !is_blank(&String::from_utf8_lossy(&text)) {
                return Ok(Draft::of_text(text));
            }
            if !matches!(text.as_slice(), [] | [0]) {
                nothing = NotKept::Blank;
            }
        }
        if let Some((mime_type, pipe)) = &mut self.picture {
            let name = self
                .picture_name
                .as_mut()
                .and_then(|pipe| read::quickly(pipe, 4096))
                .and_then(|name| file_name(&name));
            let bytes = read::all(pipe, limit)?;
            if !bytes.is_empty() {
                return Ok(Draft::of_picture(mime_type.clone(), bytes, name));
            }
        }
        Err(nothing)
    }

    /// The page of a browser. A copy is kept without it.
    fn read_page(&mut self) -> Page {
        // Of an address in UTF-16, and the words of a link.
        const LONGEST: u64 = 32 * 1024;
        let read = |pipe: &mut Option<File>| read::quickly(pipe.as_mut()?, LONGEST);
        Page {
            address: read(&mut self.firefox_page)
                .and_then(|bytes| Page::of_firefox(&bytes))
                .or_else(|| Page::of_chromium(&read(&mut self.chromium_page)?)),
            title: read(&mut self.link).and_then(|bytes| Page::title_of_link(&bytes)),
        }
    }
}

/// The name that a program suggests for a picture, without any folder.
fn file_name(suggested: &[u8]) -> Option<String> {
    let name = str::from_utf8(suggested).ok()?;
    let name = name.rsplit(['/', '\\']).next()?;
    let name: String = name.chars().filter(|sign| !sign.is_control()).collect();
    let name = name.trim();
    (!name.is_empty() && name.len() <= 255).then(|| name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_suggested_name_has_no_folder() {
        assert_eq!(
            file_name(b"/tmp/../capture-14-07.png\n").as_deref(),
            Some("capture-14-07.png")
        );
        assert_eq!(file_name(b"a\\b.png").as_deref(), Some("b.png"));
        assert_eq!(file_name(b"dir/"), None);
        assert_eq!(file_name(b"\xff"), None);
        assert_eq!(file_name(&[b'a'; 300]), None);
    }
}
