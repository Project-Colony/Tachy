//! The cards on the disk: the history, and the pinned cards apart from it.
//!
//! The daemon opens both to write. The interface opens them to read, which
//! works without the daemon too.

mod schema;
mod shelf;
#[cfg(test)]
mod tests;

use super::card::{Card, CardId, Content, Draft, Face, TEXT};
use super::places::{Places, create_private_file, create_private_folder_of};
use super::search::{Index, Words};
use super::settings::Limits;
use serde::{Deserialize, Serialize};
pub use shelf::HIDDEN;
use shelf::Shelf;
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Tells backup programs to leave the folder out: a history of one day must not
/// live for months in a backup. <https://bford.info/cachedir/>
const CACHEDIR_TAG: &str = "Signature: 8a477f597d28d172789f06886806bc55\n\
# Tachy keeps the clipboard history here. Backup programs skip this folder.\n";

/// How much of each text the search looks at, in bytes, and how much more of the
/// long ones in all, the last copied first.
const SEARCHED: usize = 100_000;
const SEARCHED_MORE: usize = 20_000_000;

/// For the daemon to start a file.
const STARTING: Duration = Duration::from_millis(500);

/// Pinned cards have no limit of age, and these two, so that a few large ones do
/// not fill the disk in silence.
pub const MOST_PINS: usize = 100;
pub const MOST_PINNED_BYTES: u64 = 500_000_000;

/// How much stays in memory while the disk refuses new cards, in bytes.
const MOST_UNSAVED: i64 = 100_000_000;

/// A text that its program takes back was copied less than this many seconds
/// ago, and is shorter than this many bytes: like a password.
const RECENT: i64 = 300;
const SHORT: usize = 1024;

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
    /// [`MOST_PINS`] or [`MOST_PINNED_BYTES`] is reached.
    PinsFull,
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
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Space {
    pub history: u64,
    pub pins: u64,
    /// How many cards are pinned.
    pub pin_count: usize,
}

pub struct History {
    recent: Shelf,
    pins: Shelf,
    /// New cards that the disk refuses, in the folder of the session, which is
    /// memory. They go to the disk as soon as it takes them.
    unsaved: Option<Shelf>,
    unsaved_file: Option<PathBuf>,
    /// Why there are unsaved cards.
    refused: Option<StorageProblem>,
    /// The files that were damaged, with the time of their last change. They
    /// hold copies too, and go when these would have gone.
    damaged: Vec<(PathBuf, i64)>,
    /// How many cards were read in the damaged file, if there was one.
    rescued: Option<usize>,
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

        let (recent, rescued) = Shelf::open_or_mend(&history, free_name)?;
        let (pins, rescued_pins) = Shelf::open_or_mend(&pins, free_name)?;
        let rescued = match (rescued, rescued_pins) {
            (None, None) => None,
            (cards, pins) => Some(cards.unwrap_or(0) + pins.unwrap_or(0)),
        };

        let last = recent.last_number()?.max(pins.last_number()?);
        let mut history = Self {
            recent,
            pins,
            unsaved: None,
            unsaved_file: places.unsaved(),
            refused: None,
            damaged: damaged_beside(&history),
            rescued,
            last,
        };
        // Stopped between the two halves of a pin.
        for (_, card) in history.pins.ranked_cards(true)? {
            history.recent.delete(card.id)?;
        }
        // Nobody can show them again: whoever could has ended.
        history.recent.erase_hidden()?;
        // Left by a daemon of the same session, on a disk that was full.
        if history.unsaved_file.as_deref().is_some_and(Path::exists) {
            history.unsaved = history.open_unsaved().ok();
            history.refused = history.unsaved.as_ref().map(|_| StorageProblem::DiskFull);
            if let Some(unsaved) = &history.unsaved {
                history.last = history.last.max(unsaved.last_number()?);
            }
            history.save();
        }
        Ok(history)
    }

    fn open_unsaved(&self) -> Result<Shelf> {
        let file = self.unsaved_file.as_deref().ok_or_else(|| {
            StorageProblem::Other("the session has no folder in memory".to_string())
        })?;
        create_private_folder_of(file)?;
        // One of another version is not worth a migration.
        match Shelf::open_or_mend(file, |file| Ok(damaged_unsaved(file))) {
            Err(StorageProblem::TooRecent) => {
                schema::remove(file)?;
                create_private_file(file)?;
                Shelf::started(file)
            }
            opened => opened.map(|(shelf, _)| shelf),
        }
    }

    /// Opens the files again: they were deleted or damaged since.
    pub fn mend(&mut self, places: &Places) -> Result<()> {
        let last = self.last;
        let rescued = self.rescued;
        *self = Self::open(places)?;
        self.last = self.last.max(last);
        // Nobody may have heard of it yet.
        self.rescued = self.rescued.or(rescued);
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
                let unsaved = places.unsaved().filter(|file| file.exists());
                return Ok(Some(Self {
                    recent,
                    pins,
                    // It can go to the disk at any moment.
                    unsaved: unsaved.and_then(|file| Shelf::open(&file).ok().flatten()),
                    unsaved_file: None,
                    refused: None,
                    damaged: Vec::new(),
                    rescued: None,
                    last: 0,
                }));
            }
            // The daemon starts a file, or clears it: it takes a few
            // milliseconds, unless the disk is full.
            if start.elapsed() > STARTING {
                return Ok(None);
            }
            thread::sleep(Duration::from_millis(10));
        }
    }

    /// Reads something of the history, once more when the daemon started the file
    /// again in between: it does to clear it.
    pub fn look<T>(places: &Places, work: impl Fn(&Self) -> Result<T>) -> Result<Option<T>> {
        let start = Instant::now();
        loop {
            let found = Self::read(places)
                .and_then(|history| history.map(|history| work(&history)).transpose());
            match found {
                Err(StorageProblem::Lost) if start.elapsed() < STARTING => {
                    thread::sleep(Duration::from_millis(10));
                }
                found => return found,
            }
        }
    }

    fn shelves(&self) -> impl Iterator<Item = &Shelf> {
        [&self.recent, &self.pins].into_iter().chain(&self.unsaved)
    }

    fn shelves_mut(&mut self) -> impl Iterator<Item = &mut Shelf> {
        [&mut self.recent, &mut self.pins]
            .into_iter()
            .chain(&mut self.unsaved)
    }

    /// The first thing that a shelf finds.
    fn find<T>(&self, look: impl Fn(&Shelf) -> Result<Option<T>>) -> Result<Option<T>> {
        for shelf in self.shelves() {
            if let Some(found) = look(shelf)? {
                return Ok(Some(found));
            }
        }
        Ok(None)
    }

    /// All the cards, the last copied first.
    pub fn cards(&self) -> Result<Vec<Card>> {
        let mut cards = self.pins.ranked_cards(true)?;
        for shelf in [&self.recent].into_iter().chain(&self.unsaved) {
            cards.extend(shelf.ranked_cards(false)?);
        }
        cards.sort_by_key(|(rank, _)| std::cmp::Reverse(*rank));
        // One that is on its way from a file to the other is in both.
        let mut seen = HashSet::new();
        cards.retain(|(_, card)| seen.insert(card.id));
        Ok(cards.into_iter().map(|(_, card)| card).collect())
    }

    pub fn content(&self, card: CardId) -> Result<Option<Content>> {
        self.find(|shelf| shelf.content(card))
    }

    /// A PNG or JPEG file.
    pub fn thumbnail(&self, card: CardId) -> Result<Option<Vec<u8>>> {
        self.find(|shelf| shelf.thumbnail(card))
    }

    /// What the search looks at: the texts, the names of the files, the pages and
    /// the programs.
    ///
    /// shortcut: the end of a text is left out after 20 MB of long texts, a real
    /// index when people keep more of them.
    pub fn index(&self) -> Result<Index> {
        let mut index = Index::default();
        let mut more = SEARCHED_MORE;
        for card in self.cards()? {
            let mut is_cut = false;
            let content = match &card.face {
                Face::Picture { name, .. } => name.clone().unwrap_or_default(),
                Face::Files { .. } => match self.content(card.id)? {
                    Some(Content::Files(files)) => files.names().collect::<Vec<_>>().join("\n"),
                    _ => String::new(),
                },
                Face::Text { .. } | Face::Link { .. } | Face::Colour { .. } => {
                    let most = SEARCHED + more;
                    // One byte more says whether there is more.
                    let start = self.find(|shelf| shelf.start(card.id, TEXT, most + 1))?;
                    let mut start = start.unwrap_or_default();
                    is_cut = start.len() > most;
                    start.truncate(most);
                    more -= start.len().saturating_sub(SEARCHED);
                    String::from_utf8_lossy(&start).into_owned()
                }
            };
            let page = card.page.unwrap_or_default();
            let words = Words {
                content: &content,
                is_cut,
                title: page.title.as_deref().unwrap_or_default(),
                address: page.address.as_deref().unwrap_or_default(),
                source: card.source.as_ref().map_or("", |source| &source.name),
            };
            index.add(card.id, &words);
        }
        Ok(index)
    }

    pub fn space(&self) -> Result<Space> {
        Ok(Space {
            history: self.recent.space()?,
            pins: self.pins.space()?,
            pin_count: self.pins.count()?,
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
    /// the front and leaves its pin. When the disk refuses, the copy stays in
    /// memory and nothing else changes.
    pub fn add(&mut self, draft: &Draft, arrival: Arrival, limits: &Limits) -> Result<CardId> {
        let (mime_type, bytes) = draft.content.stored();
        for shelf in self.shelves_mut() {
            if let Some(card) = shelf.same(mime_type, &bytes)? {
                match shelf.renew(card, arrival, Some(draft)) {
                    Err(StorageProblem::Lost) => return Err(StorageProblem::Lost),
                    // It is there, only not at the front.
                    Err(problem) => tracing::warn!("a card keeps its old place: {problem:?}"),
                    Ok(()) => {}
                }
                return Ok(card);
            }
        }
        let card = CardId(self.number());
        match self.recent.insert(card, draft, arrival, limits) {
            Ok(()) => self.save(),
            Err(StorageProblem::Lost) => return Err(StorageProblem::Lost),
            Err(problem) => {
                tracing::error!("a copy stays in memory: {problem:?}");
                self.keep_in_memory(card, draft, arrival, limits)
                    .map_err(|_| problem.clone())?;
                self.refused = Some(problem);
            }
        }
        Ok(card)
    }

    fn keep_in_memory(
        &mut self,
        card: CardId,
        draft: &Draft,
        arrival: Arrival,
        limits: &Limits,
    ) -> Result<()> {
        if self.unsaved.is_none() {
            self.unsaved = Some(self.open_unsaved()?);
        }
        let limits = Limits {
            total_bytes: limits.total_bytes.min(MOST_UNSAVED),
            ..*limits
        };
        let unsaved = self.unsaved.as_mut().expect("opened above");
        unsaved
            .insert(card, draft, arrival, &limits)
            .inspect_err(|problem| tracing::error!("nor in memory: {problem:?}"))
    }

    /// Why some cards are in memory alone. `None` when all are on the disk.
    pub fn refused(&self) -> Option<&StorageProblem> {
        self.refused.as_ref()
    }

    /// Takes the unsaved cards to the disk, if it accepts them now.
    pub fn save(&mut self) {
        let Some(unsaved) = &mut self.unsaved else {
            return;
        };
        let moved = unsaved.ranked_cards(false).and_then(|cards| {
            cards
                .iter()
                .try_for_each(|(_, card)| unsaved.move_to(&mut self.recent, card.id, None))
        });
        match moved {
            Ok(()) => {
                tracing::info!("the cards that were in memory are on the disk");
                self.drop_unsaved();
            }
            Err(problem) => {
                tracing::info!("the disk still refuses new cards: {problem:?}");
                self.refused = Some(problem);
            }
        }
    }

    fn drop_unsaved(&mut self) {
        self.unsaved = None;
        self.refused = None;
        if let Some(file) = &self.unsaved_file
            && let Err(error) = remove_unsaved(file)
        {
            tracing::error!("cards stay in memory: {error}");
        }
    }

    /// How many cards were read in a damaged file, until this is
    /// [`Self::forget_damage`]d.
    pub fn rescued(&self) -> Option<usize> {
        self.rescued
    }

    pub fn forget_damage(&mut self) {
        self.rescued = None;
    }

    /// A card was taken: it is the last copy again.
    pub fn renew(&mut self, card: CardId) -> Result<()> {
        let arrival = self.arrival();
        self.shelves_mut()
            .try_for_each(|shelf| shelf.renew(card, arrival, None))
    }

    pub fn has(&self, card: CardId) -> Result<bool> {
        let found = self.find(|shelf| Ok(shelf.has(card)?.then_some(())))?;
        Ok(found.is_some())
    }

    /// `false` when there is no such card, for this and the next ones.
    pub fn pin(&mut self, card: CardId) -> Result<bool> {
        if self.pins.has(card)? {
            return Ok(true);
        }
        let Some(facts) = self.find(|shelf| shelf.facts(card))? else {
            return Ok(false);
        };
        let bytes = self.pins.space()? + facts.bytes;
        if self.pins.count()? >= MOST_PINS || bytes > MOST_PINNED_BYTES {
            return Err(StorageProblem::PinsFull);
        }
        for shelf in [&mut self.recent].into_iter().chain(&mut self.unsaved) {
            if shelf.has(card)? {
                shelf.move_to(&mut self.pins, card, None)?;
            }
        }
        self.pins.has(card)
    }

    /// The card goes back to its place, for as long as any other from now on.
    pub fn unpin(&mut self, card: CardId) -> Result<bool> {
        self.pins.move_to(&mut self.recent, card, Some(now()))?;
        self.recent.has(card)
    }

    pub fn delete(&mut self, card: CardId) -> Result<bool> {
        let mut found = false;
        for shelf in self.shelves_mut() {
            found |= shelf.delete(card)?;
        }
        Ok(found)
    }

    /// Hides a card that its program took back, if it could be a password: a
    /// text of one line, short, copied not long ago, that the user neither
    /// pinned nor took. It is erased a few seconds later.
    pub fn take_back(&mut self, card: CardId, now: i64) -> Result<bool> {
        for shelf in [&mut self.recent].into_iter().chain(&mut self.unsaved) {
            let Some(Content::Text(text)) = shelf.content(card)? else {
                continue;
            };
            let is_line = !text.trim_ascii_end().contains(&b'\n') && text.len() < SHORT;
            let facts = shelf.facts(card)?;
            if is_line
                && facts.is_some_and(|facts| !facts.was_taken && facts.copied_at > now - RECENT)
            {
                return shelf.hide(card, Some(now));
            }
        }
        Ok(false)
    }

    /// Shows a hidden card again. `false` when it is erased already.
    pub fn show(&mut self, card: CardId) -> Result<bool> {
        for shelf in self.shelves_mut() {
            if shelf.hide(card, None)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Deletes everything but the pinned cards.
    pub fn clear(&mut self) -> Result<()> {
        self.drop_unsaved();
        self.recent.clear()?;
        for (file, _) in &self.damaged {
            schema::remove(file)?;
        }
        self.damaged.clear();
        Ok(())
    }

    /// The same for whoever knows that no daemon runs. Nothing is created when
    /// nothing was kept.
    pub fn clear_closed(places: &Places) -> Result<()> {
        // First, or opening the history would write these cards on the disk.
        if let Some(unsaved) = places.unsaved() {
            remove_unsaved(&unsaved)?;
        }
        let history = places.history();
        if !is_there(&history)? && damaged_beside(&history).is_empty() {
            return Ok(());
        }
        Self::open(places)?.clear()
    }

    /// Deletes what is over the limits. The history does it by itself when a
    /// copy comes.
    pub fn clean(&mut self, limits: &Limits, now: i64) -> Result<()> {
        let mut done = Ok(());
        self.damaged.retain(|(file, changed_at)| {
            if *changed_at > now - limits.seconds {
                return true;
            }
            // One that cannot be deleted is tried again. The others go all the
            // same.
            let removed = schema::remove(file).map_err(|error| done = Err(error.into()));
            removed.is_err()
        });
        for shelf in [&mut self.recent].into_iter().chain(&mut self.unsaved) {
            shelf.clean(limits, now)?;
        }
        done
    }

    /// When the next card, or the next damaged file, has to go.
    pub fn next_expiry(&self, limits: &Limits) -> Result<Option<i64>> {
        let mut next = self.recent.next_expiry(limits.seconds)?;
        if let Some(unsaved) = &self.unsaved {
            next = [next, unsaved.next_expiry(limits.seconds)?]
                .into_iter()
                .flatten()
                .min();
        }
        let damaged = self.damaged.iter().map(|(_, at)| at + limits.seconds);
        Ok(next.into_iter().chain(damaged).min())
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

/// Where a damaged file of unsaved cards goes. One is enough: it ends with the
/// session.
fn damaged_unsaved(file: &Path) -> PathBuf {
    file.with_extension("damaged")
}

fn remove_unsaved(file: &Path) -> io::Result<()> {
    schema::remove(file).and(schema::remove(&damaged_unsaved(file)))
}

fn is_there(file: &Path) -> Result<bool> {
    Ok(file.try_exists()?)
}

/// The damaged files of the history, with the time of their last change. Those
/// of the pinned cards are not in this list: they are kept.
fn damaged_beside(history: &Path) -> Vec<(PathBuf, i64)> {
    let entries = history
        .parent()
        .and_then(|folder| fs::read_dir(folder).ok());
    let is_damaged = |path: &PathBuf| {
        path.file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("history.db.damaged"))
    };
    let changed_at = |path: PathBuf| {
        let changed = fs::metadata(&path).and_then(|file| file.modified()).ok()?;
        let since = changed.duration_since(UNIX_EPOCH).ok()?;
        Some((path, since.as_secs() as i64))
    };
    let paths = entries.into_iter().flatten().flatten().map(|it| it.path());
    paths.filter(is_damaged).filter_map(changed_at).collect()
}
