//! Hears when the session is locked, from logind. A locker says it in the
//! `LockedHint` of the session (DMS, KDE and GNOME do), and `loginctl
//! lock-session` asks for it with the signal `Lock`.

use iced::futures::StreamExt;
use iced::futures::executor::block_on;
use std::collections::HashMap;
use std::thread;
use zbus::proxy::{Builder, CacheProperties};
use zbus::{Connection, MatchRule, Message, MessageStream, OwnedObjectPath, Proxy, Variant};

const LOGIND: &str = "org.freedesktop.login1";
const SESSION: &str = "org.freedesktop.login1.Session";
const SESSIONS: &str = "/org/freedesktop/login1/session";

#[derive(Debug)]
pub enum Lock {
    /// From now on, a lock is seen.
    Watching,
    Locked,
    /// Nobody says it on this system, or not any more.
    Unknown(String),
}

pub fn watch(report: impl Fn(Lock) + Send + 'static) {
    thread::spawn(move || {
        let end = block_on(listen(&report));
        let reason = end.map_or_else(|error| error.to_string(), |()| "the bus has closed".into());
        report(Lock::Unknown(reason));
    });
}

async fn listen(report: &impl Fn(Lock)) -> zbus::Result<()> {
    let bus = Connection::system().await?;
    // The sessions of everyone: a systemd user service is in none itself, and
    // the session can be replaced by another while the daemon runs.
    let rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(LOGIND)
        .path_namespace(SESSIONS)
        .build()?;
    let mut signals = MessageStream::for_match_rule(rule, &bus, None).await?;
    report(Lock::Watching);
    while let Some(signal) = signals.next().await {
        let signal = signal?;
        if says_locked(&signal) && is_ours(&bus, &signal).await? {
            report(Lock::Locked);
        }
    }
    Ok(())
}

fn says_locked(signal: &Message) -> bool {
    let header = signal.header();
    let interface = header.interface().map(|name| name.as_str());
    match header.member().map(|name| name.as_str()) {
        Some("Lock") => interface == Some(SESSION),
        Some("PropertiesChanged") => {
            let body = signal.body();
            let changed: zbus::Result<(&str, HashMap<&str, Variant<'_>>, Vec<&str>)> =
                body.deserialize();
            changed.is_ok_and(|(interface, changed, _)| {
                interface == SESSION
                    && matches!(changed.get("LockedHint"), Some(Variant::Bool(true)))
            })
        }
        _ => false,
    }
}

/// Another user of the computer can lock their own session.
async fn is_ours(bus: &Connection, signal: &Message) -> zbus::Result<bool> {
    let header = signal.header();
    let Some(path) = header.path() else {
        return Ok(false);
    };
    let session: Proxy<'_> = Builder::new(bus)
        .destination(LOGIND)
        .path(path)
        .interface(SESSION)
        .cache_properties(CacheProperties::No)
        .build()
        .await?;
    let user: zbus::Result<(u32, OwnedObjectPath)> = session.get_property("User").await;
    match user {
        Ok((user, _)) => Ok(user == rustix::process::getuid().as_raw()),
        // The session has ended since.
        Err(error) => {
            tracing::warn!("cannot tell whose session was locked: {error}");
            Ok(false)
        }
    }
}
