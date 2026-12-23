//! Follows the clipboard: one thread hears of each copy, others read them.
//!
//! What the desktop offers belongs to the thread that listens, and so does the
//! next copy. This thread therefore asks for the types and leaves the reading
//! to another one, so that a slow program delays nobody.

use super::choice::{Choice, Wanted, is_blank, is_only_a_picture};
use super::{Support, read, support_from};
use crate::engine::card::Draft;
use crate::engine::control::NotKept;
use crate::engine::files::FileList;
use crate::engine::origin::{self, Owner};
use std::io::Read;
use std::os::fd::AsFd;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::sync_channel;
use std::thread;
use std::time::Instant;
use wl_clipboard_rs::paste::Seat;
use wl_clipboard_rs::watch::{ClipboardEvent, ClipboardType, Offer, Watcher};

/// Copies read at the same time. Each can take the memory of the largest item.
const READERS: usize = 4;
/// The HTML that goes with one picture is short.
const LONGEST_HTML: u64 = 256 * 1024;

/// What the daemon tells the threads that watch.
#[derive(Debug)]
pub struct Shared {
    pub paused: AtomicBool,
    /// The largest copy that is read, in bytes.
    pub item_bytes: AtomicU64,
}

/// The number of a copy, in the order in which they came.
pub type Ticket = u64;

#[derive(Debug)]
pub enum Watched {
    /// Something was copied.
    Copied(Ticket, Watch),
    /// The content that [`Watch::Reading`] announced.
    Read {
        ticket: Ticket,
        result: Result<Draft, NotKept>,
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
/// if anything.
pub fn start(
    shared: Arc<Shared>,
    report: impl Fn(Watched) + Clone + Send + 'static,
) -> Result<(), Support> {
    let mut watcher = Watcher::new(ClipboardType::Regular, Seat::Unspecified)
        .inspect_err(|error| tracing::error!("cannot follow the clipboard: {error}"))
        .map_err(|error| support_from(&error))?;
    thread::spawn(move || {
        let end = follow(&mut watcher, &shared, &report);
        report(Watched::Ended(end));
    });
    Ok(())
}

fn follow(
    watcher: &mut Watcher,
    shared: &Shared,
    report: &(impl Fn(Watched) + Clone + Send + 'static),
) -> String {
    let (take_place, free_place) = sync_channel::<()>(READERS);
    let free_place = Arc::new(std::sync::Mutex::new(free_place));
    for ticket in 1.. {
        let (types, mut offer) = match watcher.next_event() {
            Ok(Some(ClipboardEvent::Changed {
                mime_types, offer, ..
            })) => (mime_types, offer),
            Ok(Some(ClipboardEvent::Cleared { .. })) => {
                report(Watched::Emptied(Instant::now()));
                continue;
            }
            Ok(None) => break,
            Err(error) => return error.to_string(),
        };

        // The names of the types, and nothing else, decide what is read.
        let mut wanted = match Choice::of(&types) {
            Choice::Own(number) => {
                report(Watched::Copied(ticket, Watch::Own(number)));
                continue;
            }
            Choice::Secret => {
                report(Watched::Copied(ticket, Watch::NotKept(NotKept::Secret)));
                continue;
            }
            _ if shared.paused.load(Ordering::Relaxed) => {
                report(Watched::Copied(ticket, Watch::NotKept(NotKept::Paused)));
                continue;
            }
            Choice::OtherKind => {
                report(Watched::Copied(ticket, Watch::NotKept(NotKept::OtherKind)));
                continue;
            }
            Choice::Read(wanted) => wanted,
        };
        report(Watched::Copied(ticket, Watch::Reading));

        if let Some(html) = wanted.html.take() {
            // The picture of a text is never asked for: a spreadsheet would
            // draw it for nothing.
            if is_picture(&mut offer, &html) {
                wanted.text = None;
            } else {
                wanted.picture = None;
            }
        }
        let pipes = ask(&mut offer, &wanted);

        let limit = shared.item_bytes.load(Ordering::Relaxed);
        let (report, take_place, free_place) =
            (report.clone(), take_place.clone(), free_place.clone());
        thread::spawn(move || {
            let origin = origin::now();
            // Waited for here: programs that are stuck must not keep the next
            // event from being heard.
            let _ = take_place.send(());
            // A picture can be made to break its decoder. The next copy must
            // still be read.
            let result = catch_unwind(AssertUnwindSafe(|| pipes.read(limit)))
                .unwrap_or(Err(NotKept::OtherKind))
                .map(|draft| Draft {
                    source: origin.source,
                    ..draft
                });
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

fn is_picture(offer: &mut Offer<'_>, html: &str) -> bool {
    offer
        .receive(html)
        .ok()
        .and_then(|mut pipe| read::quickly(&mut pipe, LONGEST_HTML).ok())
        .is_some_and(|html| is_only_a_picture(&String::from_utf8_lossy(&html)))
}

/// What was asked for, in the order in which it is read: a program that sends
/// one answer after the other must not wait for the second.
struct Pipes<P> {
    gnome_files: Option<P>,
    files: Option<P>,
    text: Option<P>,
    picture_name: Option<P>,
    picture: Option<(String, P)>,
}

fn ask(offer: &mut Offer<'_>, wanted: &Wanted) -> Pipes<impl Read + AsFd + Send + use<>> {
    let mut ask = |name: &Option<String>| {
        let name = name.as_ref()?;
        offer
            .receive(name)
            .inspect_err(|error| tracing::warn!("cannot ask for {name}: {error}"))
            .ok()
    };
    Pipes {
        gnome_files: ask(&wanted.gnome_files),
        files: ask(&wanted.files),
        text: ask(&wanted.text),
        picture_name: ask(&wanted.picture_name),
        picture: ask(&wanted.picture)
            .zip(wanted.picture.as_ref())
            .map(|(pipe, name)| (name.to_ascii_lowercase(), pipe)),
    }
}

impl<P: Read + AsFd> Pipes<P> {
    fn read(mut self, limit: u64) -> Result<Draft, NotKept> {
        if let Some(pipe) = &mut self.gnome_files {
            let files = FileList::from_gnome(&read::all(pipe, limit)?);
            return if files.is_empty() {
                Err(NotKept::Blank)
            } else {
                Ok(Draft::of_files(files))
            };
        }
        if let Some(pipe) = &mut self.files {
            let files = FileList::from_uri_list(&read::all(pipe, limit)?);
            if files.has_files() {
                return Ok(Draft::of_files(files));
            }
        }
        if let Some(pipe) = &mut self.text {
            let text = read::all(pipe, limit)?;
            if !is_blank(&String::from_utf8_lossy(&text)) {
                return Ok(Draft::of_text(text));
            }
        }
        if let Some((mime_type, pipe)) = &mut self.picture {
            let name = self
                .picture_name
                .as_mut()
                .and_then(|pipe| read::quickly(pipe, 4096).ok())
                .and_then(|name| file_name(&name));
            let bytes = read::all(pipe, limit)?;
            if !bytes.is_empty() {
                return Ok(Draft::of_picture(mime_type.clone(), bytes, name));
            }
        }
        Err(NotKept::Blank)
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
