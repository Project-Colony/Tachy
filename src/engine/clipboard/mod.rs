//! The clipboard of a Wayland desktop, through `ext-data-control` or
//! `wlr-data-control`: the two protocols that let a program without a window
//! follow it.

mod choice;
mod offer;
mod read;
mod watch;

pub use offer::{Prepared, clear, hold, offer, prepare};
pub use watch::{Shared, Watch, Watched, start};

use std::time::Duration;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::{Connection, Dispatch, QueueHandle};
use wl_clipboard_rs::paste::{self, ClipboardType, Seat};

/// The type that marks what Tachy itself offers, followed by a number that
/// tells one offer from the next. It must not look like a text to
/// wl-clipboard-rs, which would then offer it under the names of a text.
const MARK: &str = "application/x-tachy-offer;number=";

/// What the desktop lets Tachy do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Support {
    Ready,
    /// GNOME: no program can follow the clipboard there.
    NotOffered,
    /// No Wayland desktop to talk to.
    NoDesktop,
}

/// Asks the desktop. It reads nothing that was copied.
pub fn support() -> Support {
    match types_now() {
        Some(Err(error)) => support_from(&error),
        Some(Ok(_)) => Support::Ready,
        None => Support::NoDesktop,
    }
}

/// The names of the types on the clipboard, sorted, and nothing of what they
/// hold. `None` when the desktop does not say.
pub fn offered() -> Option<Vec<String>> {
    match types_now()? {
        Ok(types) => Some(sorted(types)),
        Err(paste::Error::ClipboardEmpty | paste::Error::NoMimeType) => Some(Vec::new()),
        Err(_) => None,
    }
}

/// What X11 programs answer questions with, and no content. KWin can add one
/// after the others, so two lists of the same copy can differ by them.
const QUESTIONS: [&str; 4] = ["SAVE_TARGETS", "TARGETS", "MULTIPLE", "TIMESTAMP"];

fn sorted(types: impl IntoIterator<Item = String>) -> Vec<String> {
    let is_content = |name: &String| !QUESTIONS.contains(&name.as_str());
    let types: std::collections::BTreeSet<_> = types.into_iter().filter(is_content).collect();
    types.into_iter().collect()
}

/// Whether these types are those of a card that Tachy holds on the clipboard.
pub fn is_ours(types: &[String]) -> bool {
    types.iter().any(|name| name.starts_with(MARK))
}

/// `None` when the desktop does not answer in time.
fn types_now() -> Option<Result<std::collections::HashSet<String>, paste::Error>> {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let types = paste::get_mime_types(ClipboardType::Regular, Seat::Unspecified);
        let _ = sender.send(types);
    });
    receiver.recv_timeout(Duration::from_secs(2)).ok()
}

/// The names of the two protocols, the preferred one first.
const PROTOCOLS: [(&str, &str); 2] = [
    ("ext_data_control_manager_v1", "ext-data-control"),
    ("zwlr_data_control_manager_v1", "wlr-data-control"),
];

/// The protocol through which wl-clipboard-rs follows the clipboard here.
pub fn protocol() -> Option<&'static str> {
    struct Registry;

    impl Dispatch<WlRegistry, GlobalListContents> for Registry {
        fn event(
            _: &mut Self,
            _: &WlRegistry,
            _: wl_registry::Event,
            _: &GlobalListContents,
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    let connection = Connection::connect_to_env().ok()?;
    let (globals, _queue) = registry_queue_init::<Registry>(&connection).ok()?;
    globals.contents().with_list(|list| {
        PROTOCOLS
            .into_iter()
            .find(|(interface, _)| list.iter().any(|global| global.interface == *interface))
            .map(|(_, name)| name)
    })
}

fn support_from(error: &paste::Error) -> Support {
    match error {
        paste::Error::MissingProtocol { .. } => Support::NotOffered,
        paste::Error::ClipboardEmpty | paste::Error::NoMimeType => Support::Ready,
        _ => Support::NoDesktop,
    }
}
