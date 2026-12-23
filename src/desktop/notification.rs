//! A word to the user once the hand is closed.

use crate::NAME;
use iced::futures::executor::block_on;
use std::collections::HashMap;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;
use zbus::{Connection, Proxy, Variant};

/// The program is about to end: a service that hangs is not waited for longer.
const PATIENCE: Duration = Duration::from_secs(2);

/// Shows `words`. Without a notification service they are in the log alone.
pub fn show(words: &'static str) {
    let (done, wait) = mpsc::channel();
    thread::spawn(move || {
        let _ = done.send(block_on(notify(words)));
    });
    match wait.recv_timeout(PATIENCE) {
        Ok(Ok(())) => {}
        Ok(Err(error)) => tracing::warn!("no notification: {error}"),
        Err(_) => tracing::warn!("no notification: the service does not answer"),
    }
}

async fn notify(words: &str) -> zbus::Result<()> {
    const SERVICE: &str = "org.freedesktop.Notifications";
    let bus = Connection::session().await?;
    let service = Proxy::new(&bus, SERVICE, "/org/freedesktop/Notifications", SERVICE).await?;
    // Not an array: zbus would send another type.
    let actions: Vec<&str> = Vec::new();
    let hints: HashMap<&str, Variant<'_>> = HashMap::new();
    let notification = (NAME, 0u32, "", NAME, words, actions, hints, -1i32);
    service.call_method("Notify", &notification).await?;
    Ok(())
}
