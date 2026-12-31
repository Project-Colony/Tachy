//! A word to the user once the hand is closed.

use crate::{NAME, icon};
use iced::futures::executor::block_on;
use std::collections::HashMap;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;
use zbus::{Connection, Proxy, Variant};

/// The program is about to end: a service that hangs is not waited for longer.
const PATIENCE: Duration = Duration::from_secs(2);

/// Shows `words`. Without a notification service they are in the log alone.
pub fn show(words: String) {
    let (done, wait) = mpsc::channel();
    thread::spawn(move || {
        let _ = done.send(block_on(notify(&words)));
    });
    match wait.recv_timeout(PATIENCE) {
        Ok(Ok(())) => {}
        Ok(Err(error)) => tracing::warn!("no notification: {error}"),
        Err(_) => tracing::warn!("no notification: the service does not answer"),
    }
}

/// Its size, the length of a row, whether it has transparency, the bits of a colour,
/// how many colours there are, then the pixels.
fn icon() -> Option<(&'static str, Variant<'static>)> {
    let pixels = icon::pixels()?;
    let (width, height) = (pixels.width() as i32, pixels.height() as i32);
    let icon = (width, height, 4 * width, true, 8, 4, pixels.into_raw());
    Some(("image-data", icon.into()))
}

async fn notify(words: &str) -> zbus::Result<()> {
    const SERVICE: &str = "org.freedesktop.Notifications";
    let bus = Connection::session().await?;
    let service = Proxy::new(&bus, SERVICE, "/org/freedesktop/Notifications", SERVICE).await?;
    // Not an array: zbus would send another type.
    let actions: Vec<&str> = Vec::new();
    let hints: HashMap<&str, Variant<'_>> = icon().into_iter().collect();
    let notification = (NAME, 0u32, "", NAME, words, actions, hints, -1i32);
    service.call_method("Notify", &notification).await?;
    Ok(())
}
