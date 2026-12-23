//! The file manager of the desktop, whichever it is, through
//! `org.freedesktop.FileManager1`.

use iced::futures::executor::block_on;
use std::sync::mpsc::channel;
use std::thread;
use std::time::Duration;
use zbus::{Connection, Proxy};

const NAME: &str = "org.freedesktop.FileManager1";
/// The desktop starts it first, sometimes.
const PATIENCE: Duration = Duration::from_secs(8);

/// Waits for the desktop, no longer than `PATIENCE`.
fn ask<T: Send + 'static>(
    question: impl Future<Output = zbus::Result<T>> + Send + 'static,
) -> zbus::Result<T> {
    let (done, answer) = channel();
    thread::spawn(move || done.send(block_on(question)));
    let late = |_| zbus::Error::Failure("no answer".to_string());
    answer.recv_timeout(PATIENCE).map_err(late)?
}

/// Whether there is one, running or not.
pub fn is_there() -> bool {
    let found = ask(async {
        let bus = Connection::session().await?;
        let desktop = zbus::fdo::DBusProxy::new(&bus).await?;
        let known = desktop.list_activatable_names().await?;
        if known.iter().any(|name| name.as_str() == NAME) {
            return Ok(true);
        }
        let running = desktop.list_names().await?;
        Ok(running.iter().any(|name| name.as_str() == NAME))
    });
    found.unwrap_or(false)
}

/// Opens the folders of these files, with the files selected.
pub fn show(addresses: Vec<String>) -> zbus::Result<()> {
    ask(async move {
        let bus = Connection::session().await?;
        let manager = Proxy::new(&bus, NAME, "/org/freedesktop/FileManager1", NAME).await?;
        let none = "";
        manager
            .call_method("ShowItems", &(addresses, none))
            .await
            .map(|_| ())
    })
}
