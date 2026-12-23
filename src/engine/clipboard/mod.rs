//! The clipboard of a Wayland desktop, through `ext-data-control` or
//! `wlr-data-control`: the two protocols that let a program without a window
//! follow it.

mod choice;
mod offer;
mod read;
mod watch;

pub use offer::{clear, hold, offer};
pub use watch::{Shared, Watch, Watched, start};

use std::time::Duration;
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
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(paste::get_mime_types(
            ClipboardType::Regular,
            Seat::Unspecified,
        ));
    });
    match receiver.recv_timeout(Duration::from_secs(2)) {
        Ok(Err(error)) => support_from(&error),
        Ok(Ok(_)) => Support::Ready,
        Err(_) => Support::NoDesktop,
    }
}

fn support_from(error: &paste::Error) -> Support {
    match error {
        paste::Error::MissingProtocol { .. } => Support::NotOffered,
        paste::Error::ClipboardEmpty | paste::Error::NoMimeType => Support::Ready,
        _ => Support::NoDesktop,
    }
}
