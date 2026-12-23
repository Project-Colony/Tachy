//! The cards on the disk: the history, and the pinned cards apart from it.
//!
//! The daemon opens both to write. The interface opens them to read, which
//! works without the daemon too.

mod shelf;
#[cfg(test)]
mod tests;

use super::card::{Card, CardId, Content, Draft, Face, TEXT};
use super::places::{Places, create_private_folder_of};
use super::search::Index;
use super::settings::Limits;
use serde::{Deserialize, Serialize};
use shelf::Shelf;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Tells backup programs to leave the folder out: a history of one day must not
/// live for months in a backup. <https://bford.info/cachedir/>
const CACHEDIR_TAG: &str = "Signature: 8a477f597d28d172789f06886806bc55\n\
# Tachy keeps the clipboard history here. Backup programs skip this folder.\n";

/// How much of each text the search looks at, in bytes.
const SEARCHED: usize = 100_000;

/// Why a card cannot be read or written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StorageProblem {
    DiskFull,
    ReadOnly,
    /// A later version of Tachy made this file.
    TooRecent,
    /// The file is damaged, or it is gone. Opening the history again mends it.
    Lost,
    Other(String),
}

impl From<io::Error> for StorageProblem {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Self::DiskFull,
            io::ErrorKind::ReadOnlyFilesystem | io::ErrorKind::PermissionDenied => Self::ReadOnly,
            io::ErrorKind::NotFound => Self::Lost,
            _ => Self::Other(error.to_string()),
        }
    }
}

pub type Result<T> = std::result::Result<T, StorageProblem>;

/// When a copy came, and its place in the order of the cards. Two copies can be
/// read at the same time, and the first to come is not always the first to end.
#[derive(Debug, Clone, Copy)]
pub struct Arrival {
    pub at: i64,
    rank: i64,
}

/// The room the cards take, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Space {
    pub history: u64,
    pub pins: u64,
}

pub struct History {
    recent: Shelf,
    pins: Shelf,
    /// The last number given to a card or to an arrival.
    last: i64,
}

/// Seconds since 1970.
pub fn now() -> i64 {
    since_1970().as_secs() as i64
}

fn since_1970() -> Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
}

/// How many of these cards, the last copied first and none of them pinned, the
/// daemon deletes under `limits`: the same rule as in the shelf.
pub fn over(cards: &[&Card], limits: &Limits, now: i64) -> usize {
    let mut total = 0;
    let mut place = 0;
    let is_kept = |card: &&&Card| {
        if card.copied_at <= now - limits.seconds {
            return false;
        }
        place += 1;
        total += card.bytes as i64;
        place <= limits.items && (total <= limits.total_bytes || place == 1)
    };
    cards.len() - cards.iter().filter(is_kept).count()
}

impl History {
    /// For the daemon, which alone writes.
    pub fn open(places: &Places) -> Result<Self> {
        let (history, pins) = (places.history(), places.pins());
        create_private_folder_of(&pins)?;
        create_private_folder_of(&history)?;
        let tag = history.with_file_name("CACHEDIR.TAG");
        // Written once: on a full disk, writing it again would empty it.
        if !fs::read(&tag).is_ok_and(|written| written == CACHEDIR_TAG.as_bytes()) {
            fs::write(tag, CACHEDIR_TAG)?;
        }

        let recent = Shelf::open_or(&history, |file| {
            // It holds one day, and must not outlive it under another name.
            tracing::warn!("the history is damaged and starts again");
            fs::remove_file(file)
        })?;
        let pins = Shelf::open_or(&pins, |file| {
            let aside = free_name(file)?;
            tracing::warn!("the pinned cards are damaged: they are kept in {aside:?}");
            fs::rename(file, aside)
        })?;

        let last = recent.last_number()?.max(pins.last_number()?);
        let mut history = Self { recent, pins, last };
        // Stopped between the two halves of a pin.
        for card in history.pins.cards(true)? {
            history.recent.delete(card.id)?;
        }
        Ok(history)
    }

    /// Opens the files again: they were deleted or damaged since.
    pub fn mend(&mut self, places: &Places) -> Result<()> {
        let last = self.last;
        *self = Self::open(places)?;
        self.last = self.last.max(last);
        Ok(())
    }

    /// For the interface. `None` when nothing was ever kept.
    pub fn read(places: &Places) -> Result<Option<Self>> {
        let (history, pins) = (places.history(), places.pins());
        if !(is_there(&history)? && is_there(&pins)?) {
            return Ok(None);
        }
        let start = Instant::now();
        loop {
            if let (Some(recent), Some(pins)) = (Shelf::open(&history)?, Shelf::open(&pins)?) {
                return Ok(Some(Self {
                    recent,
                    pins,
                    last: 0,
                }));
            }
            // The daemon starts a file, or clears it: it takes a few
            // milliseconds, unless the disk is full.
            if start.elapsed() > Duration::from_millis(500) {
                return Ok(None);
            }
            thread::sleep(Duration::from_millis(10));
        }
    }

    /// All the cards, the last copied first.
    pub fn cards(&self) -> Result<Vec<Card>> {
        let mut cards = self.pins.ranked_cards(true)?;
        cards.extend(self.recent.ranked_cards(false)?);
        cards.sort_by_key(|(rank, _)| std::cmp::Reverse(*rank));
        Ok(cards.into_iter().map(|(_, card)| card).collect())
    }

    pub fn content(&self, card: CardId) -> Result<Option<Content>> {
        match self.recent.content(card)? {
            None => self.pins.content(card),
            found => Ok(found),
        }
    }

    /// A PNG or JPEG file.
    pub fn thumbnail(&self, card: CardId) -> Result<Option<Vec<u8>>> {
        match self.recent.thumbnail(card)? {
            None => self.pins.thumbnail(card),
            found => Ok(found),
        }
    }

    /// What the search looks at: the texts, the names of the files and of the
    /// programs.
    ///
    /// shortcut: the first 100 000 bytes of each text, a real index when people
    /// keep thousands of cards.
    pub fn index(&self) -> Result<Index> {
        let mut index = Index::default();
        for card in self.cards()? {
            let shelf = if card.pinned {
                &self.pins
            } else {
                &self.recent
            };
            let mut words = match &card.face {
                Face::Picture { name, .. } => name.clone().unwrap_or_default(),
                Face::Files { .. } => match shelf.content(card.id)? {
                    Some(Content::Files(files)) => files.names().collect::<Vec<_>>().join("\n"),
                    _ => String::new(),
                },
                Face::Text { .. } | Face::Link { .. } | Face::Colour { .. } => {
                    let start = shelf.start(card.id, TEXT, SEARCHED)?;
                    String::from_utf8_lossy(&start).into_owned()
                }
            };
            if let Some(source) = &card.source {
                words.push('\n');
                words.push_str(&source.name);
            }
            index.add(card.id, &words);
        }
        Ok(index)
    }

    pub fn space(&self) -> Result<Space> {
        Ok(Space {
            history: self.recent.space()?,
            pins: self.pins.space()?,
        })
    }
}

/// What only the daemon does.
impl History {
    /// Takes the next place in the order of the cards.
    pub fn arrival(&mut self) -> Arrival {
        Arrival {
            at: now(),
            rank: self.number(),
        }
    }

    /// Later than any number given before, even after a restart and when the
    /// clock goes back.
    fn number(&mut self) -> i64 {
        self.last = (self.last + 1).max(since_1970().as_millis() as i64);
        self.last
    }

    /// Keeps a copy. The same content as a card that exists moves this card to
    /// the front and leaves its pin.
    pub fn add(&mut self, draft: &Draft, arrival: Arrival, limits: &Limits) -> Result<CardId> {
        let (mime_type, bytes) = draft.content.stored();
        for shelf in [&mut self.pins, &mut self.recent] {
            if let Some(card) = shelf.same(mime_type, &bytes)? {
                shelf.renew(card, arrival, draft.source.as_ref())?;
                return Ok(card);
            }
        }
        let card = CardId(self.number());
        self.recent.insert(card, draft, arrival, limits)?;
        Ok(card)
    }

    /// A card was taken: it is the last copy again.
    pub fn renew(&mut self, card: CardId) -> Result<()> {
        let arrival = self.arrival();
        self.recent.renew(card, arrival, None)?;
        self.pins.renew(card, arrival, None)
    }

    pub fn has(&self, card: CardId) -> Result<bool> {
        Ok(self.recent.has(card)? || self.pins.has(card)?)
    }

    /// `false` when there is no such card, for this and the next two.
    pub fn pin(&mut self, card: CardId) -> Result<bool> {
        self.recent.move_to(&mut self.pins, card, None)?;
        self.pins.has(card)
    }

    /// The card goes back to its place, for as long as any other from now on.
    pub fn unpin(&mut self, card: CardId) -> Result<bool> {
        self.pins.move_to(&mut self.recent, card, Some(now()))?;
        self.recent.has(card)
    }

    pub fn delete(&mut self, card: CardId) -> Result<bool> {
        Ok(self.recent.delete(card)? | self.pins.delete(card)?)
    }

    /// Deletes everything but the pinned cards.
    pub fn clear(&mut self) -> Result<()> {
        self.recent.clear()
    }

    /// Deletes what is over the limits. The history does it by itself when a
    /// copy comes.
    pub fn clean(&mut self, limits: &Limits, now: i64) -> Result<()> {
        self.recent.clean(limits, now)
    }

    /// When the oldest card has to go.
    pub fn next_expiry(&self, limits: &Limits) -> Result<Option<i64>> {
        let oldest = self.recent.oldest()?;
        Ok(oldest.map(|copied_at| copied_at + limits.seconds))
    }
}

/// Where a damaged file goes, beside those that were damaged before it.
fn free_name(file: &Path) -> io::Result<PathBuf> {
    let mut aside = file.with_extension("db.damaged");
    let mut number = 2;
    while aside.try_exists()? {
        aside = file.with_extension(format!("db.damaged-{number}"));
        number += 1;
    }
    Ok(aside)
}

fn is_there(file: &Path) -> Result<bool> {
    Ok(file.try_exists()?)
}
