//! The cards on the disk: the history, and the pinned cards apart from it.
//!
//! The daemon opens both to write. The interface opens them to read, which
//! works without the daemon too.

mod schema;
mod shelf;
#[cfg(test)]
mod tests;

use super::card::{Card, CardId, Content, Draft, Face, Format, TEXT};
use super::places::{Places, create_private_file, create_private_folder_of};
use super::search::{Index, Words};
use super::settings::Limits;
use serde::{Deserialize, Serialize};
pub use shelf::HIDDEN;
use shelf::{Shelf, moving};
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
    /// The history is in memory, and there is no room left for it.
    MemoryFull,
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

/// Where the history is. The pinned cards are always on the disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Home {
    Disk,
    /// The folder of the session: nothing of it is left after a restart.
    Memory,
}

impl Home {
    fn file(self, places: &Places) -> Option<PathBuf> {
        match self {
            Self::Disk => Some(places.history()),
            Self::Memory => places.history_in_memory(),
        }
    }

    fn other(self) -> Self {
        match self {
            Self::Disk => Self::Memory,
            Self::Memory => Self::Disk,
        }
    }

    /// The homes that hold cards. An empty file holds none. The daemon erases the
    /// one that it leaves after it has filled the other, so both are the same for a
    /// moment.
    fn used(places: &Places) -> Vec<Self> {
        let mut homes = vec![Self::Memory, Self::Disk];
        homes.retain(|home| home.is_used(places));
        homes
    }

    fn is_used(self, places: &Places) -> bool {
        self.file(places)
            .and_then(|file| fs::metadata(file).ok())
            .is_some_and(|file| file.len() > 0)
    }
}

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
    /// The history is in the folder of the session, and not on the disk.
    pub is_in_memory: bool,
    pub pins: u64,
    /// How many cards are pinned.
    pub pin_count: usize,
}

pub struct History {
    recent: Shelf,
    pins: Shelf,
    home: Home,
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
        if card.copied_at + limits.lives.of(&card.face) <= now {
            return false;
        }
        place += 1;
        total += card.bytes as i64;
        place <= limits.items && (total <= limits.total_bytes || place == 1)
    };
    cards.len() - cards.iter().filter(is_kept).count()
}

impl History {
    /// For the daemon, which alone writes. The history is opened where its cards
    /// are, and started in `wanted` when there are none.
    pub fn open(places: &Places, wanted: Home) -> Result<Self> {
        let wanted = match wanted {
            Home::Memory if places.history_in_memory().is_none() => Home::Disk,
            wanted => wanted,
        };
        let file_of = |home: Home| home.file(places);
        let folders = [Home::Disk, Home::Memory]
            .map(file_of)
            .into_iter()
            .flatten();
        for file in folders.chain([places.pins()]) {
            schema::finish_erasing(file.parent().expect("it has a name"));
            // Half a copy, left by a move that was stopped.
            remove_old(&moving(&file));
        }
        let is_whole = |home: Home| file_of(home).is_some_and(|file| schema::is_whole(&file));
        let home = match (wanted.is_used(places), wanted.other().is_used(places)) {
            (false, true) => wanted.other(),
            (true, true) if !is_whole(wanted) && is_whole(wanted.other()) => wanted.other(),
            _ => wanted,
        };
        let history = file_of(home).expect("checked above");

        let pins = places.pins();
        create_private_folder_of(&pins)?;
        prepare_folder(&history, home)?;

        let (mut recent, mut rescued) = Shelf::open_or_mend(&history, free_name)?;
        // Not before the one that is open was found whole, or mended with what the
        // other one has.
        if let Some(other) = file_of(home.other()) {
            if rescued.is_some() && home.other().is_used(places) {
                recent.rescue(&other);
                rescued = Some(recent.count()?);
            }
            remove_old(&other);
        }
        let (pins, rescued_pins) = Shelf::open_or_mend(&pins, free_name)?;
        let rescued = match (rescued, rescued_pins) {
            (None, None) => None,
            (cards, pins) => Some(cards.unwrap_or(0) + pins.unwrap_or(0)),
        };

        let last = recent.last_number()?.max(pins.last_number()?);
        let mut history = Self {
            recent,
            pins,
            home,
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
        history.erase_hidden()?;
        if let Err(problem) = history.pins.set_places() {
            tracing::error!("the order of the pinned cards can change: {problem:?}");
        }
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
        *self = Self::open(places, self.home)?;
        self.last = self.last.max(last);
        // Nobody may have heard of it yet.
        self.rescued = self.rescued.or(rescued);
        Ok(())
    }

    /// For the interface. `None` when nothing was ever kept.
    pub fn read(places: &Places) -> Result<Option<Self>> {
        let pins = places.pins();
        if !is_there(&pins)? {
            return Ok(None);
        }
        let start = Instant::now();
        loop {
            let (home, recent) = Self::read_recent(places)?;
            if let (Some(recent), Some(pins)) = (recent, Shelf::open(&pins)?) {
                let unsaved = places.unsaved().filter(|file| file.exists());
                return Ok(Some(Self {
                    recent,
                    pins,
                    home,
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

    /// The history that can be read, or `None` while the daemon prepares it.
    fn read_recent(places: &Places) -> Result<(Home, Option<Shelf>)> {
        let open = |home: Home| {
            let file = home.file(places).expect("it was found there");
            Ok((home, Shelf::open(&file)?))
        };
        match *Home::used(places) {
            [first, second] => match open(first) {
                Err(StorageProblem::Lost) => open(second),
                opened => opened,
            },
            [home] => open(home),
            _ if is_there(&places.history())? => open(Home::Disk),
            // A history in memory ends with the session, and the next one has not
            // started.
            _ => Ok((Home::Disk, Some(Shelf::nothing()?))),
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
                // Between the old file and the new one there is none for a moment,
                // which SQLite calls a file that it may not open.
                Err(StorageProblem::Lost | StorageProblem::ReadOnly)
                    if start.elapsed() < STARTING =>
                {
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

    /// One of them.
    pub fn card(&self, id: CardId) -> Result<Option<Card>> {
        Ok(self.cards()?.into_iter().find(|card| card.id == id))
    }

    pub fn content(&self, card: CardId) -> Result<Option<Content>> {
        self.find(|shelf| shelf.content(card))
    }

    /// The formatting that was copied with a text.
    pub fn formats(&self, card: CardId) -> Result<Vec<Format>> {
        let found = self.find(|shelf| {
            let formats = shelf.formats(card)?;
            Ok((!formats.is_empty()).then_some(formats))
        })?;
        Ok(found.unwrap_or_default())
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
                name: card.name.as_deref().unwrap_or_default(),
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
            is_in_memory: self.home == Home::Memory,
            pins: self.pins.space()?,
            pin_count: self.pins.count()?,
        })
    }
}

/// What only the daemon does.
impl History {
    pub fn home(&self) -> Home {
        self.home
    }

    /// Takes the history to its new home. The old one is erased once the new one
    /// is complete, so a sudden stop leaves one that has every card.
    pub fn move_to(&mut self, places: &Places, home: Home) -> Result<()> {
        if home == self.home {
            return Ok(());
        }
        let old = self.home.file(places).expect("it is open");
        let new = home
            .file(places)
            .ok_or_else(|| StorageProblem::Other("the session has no folder in memory".into()))?;
        prepare_folder(&new, home)?;
        let moving = moving(&new);
        let written = self
            .recent
            .write_to(&moving)
            // An old journal there would be taken for one of the new file.
            .and_then(|()| Ok(schema::remove(&new)?))
            .and_then(|()| Ok(fs::rename(&moving, &new)?))
            .and_then(|()| Shelf::started(&new));
        let shelf = written.inspect_err(|_| {
            for file in [&moving, &new] {
                let _ = schema::remove(file);
            }
        });
        // Closed before its file is erased.
        self.recent = shelf.map_err(|problem| match (home, problem) {
            (Home::Memory, StorageProblem::DiskFull) => StorageProblem::MemoryFull,
            (_, problem) => problem,
        })?;
        if let Err(error) = schema::remove(&old) {
            tracing::error!("the history could not be erased where it was: {error}");
            if let Ok(Some(shelf)) = Shelf::open(&old)
                && shelf.is_whole()
            {
                // Two would not stay the same.
                self.recent = shelf;
                schema::remove(&new)?;
                return Err(error.into());
            }
        }
        self.home = home;
        // Their cards were taken over when they were found damaged.
        self.damaged.retain(|(file, _)| {
            let removed = schema::remove(file);
            removed
                .inspect_err(|error| tracing::error!("a damaged history stays: {error}"))
                .is_err()
        });
        self.save();
        Ok(())
    }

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
                // A plain copy says nothing against the formatting of an older one.
                if !draft.formats.is_empty()
                    && let Err(problem) = shelf.set_formats(card, &draft.formats)
                {
                    tracing::warn!("a card keeps its old formatting: {problem:?}");
                }
                return Ok(card);
            }
        }
        let card = CardId(self.number());
        match self.recent.insert(card, draft, arrival, limits) {
            Ok(()) => self.save(),
            Err(StorageProblem::Lost) => return Err(StorageProblem::Lost),
            Err(StorageProblem::DiskFull) if self.home == Home::Memory => {
                return Err(StorageProblem::MemoryFull);
            }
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

    /// Every card, for whoever would ask [`Self::has`] of many.
    pub fn ids(&self) -> Result<HashSet<CardId>> {
        let mut ids = HashSet::new();
        for shelf in self.shelves() {
            ids.extend(shelf.ids()?);
        }
        Ok(ids)
    }

    /// Whether [`Self::forget`] erases this card. One that is gone already counts.
    pub fn is_from(&self, card: CardId, since: Option<i64>, with_pins: bool) -> Result<bool> {
        let Some(facts) = self.find(|shelf| shelf.facts(card))? else {
            return Ok(true);
        };
        let is_recent = since.is_none_or(|since| facts.copied_at >= since);
        let may_go = !self.pins.has(card)? || (with_pins && since.is_some());
        Ok(is_recent && may_go)
    }

    /// Pins all of them, or none when there is no room for all. `false` when none of
    /// them is there.
    pub fn pin(&mut self, cards: &[CardId]) -> Result<bool> {
        let (mut count, mut bytes) = (self.pins.count()?, self.pins.space()?);
        let mut found = false;
        let mut new = Vec::new();
        for card in cards {
            if self.pins.has(*card)? {
                found = true;
            } else if let Some(facts) = self.find(|shelf| shelf.facts(*card))? {
                count += 1;
                bytes += facts.bytes;
                new.push(*card);
            }
        }
        if !new.is_empty() && (count > MOST_PINS || bytes > MOST_PINNED_BYTES) {
            return Err(StorageProblem::PinsFull);
        }
        for card in new {
            found |= self.pin_one(card)?;
        }
        Ok(found)
    }

    /// `false` when there is no such card, for this and the next ones.
    fn pin_one(&mut self, card: CardId) -> Result<bool> {
        for shelf in [&mut self.recent].into_iter().chain(&mut self.unsaved) {
            if shelf.has(card)? {
                shelf.move_to(&mut self.pins, card, None)?;
            }
        }
        // Beside the last copies, where it comes from.
        let place = self.number();
        self.pins.set_place(card, place)?;
        self.pins.has(card)
    }

    /// Exchanges the places of two pinned cards. `false` when one is not there any
    /// more.
    pub fn swap_pins(&mut self, one: CardId, other: CardId) -> Result<bool> {
        self.pins.swap(one, other)
    }

    /// Gives a name to a card, or takes it away.
    pub fn name(&mut self, card: CardId, name: Option<&str>) -> Result<bool> {
        for shelf in self.shelves_mut() {
            if shelf.set_name(card, name)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The card goes back to its place, for as long as any other from now on.
    pub fn unpin(&mut self, card: CardId) -> Result<bool> {
        self.pins.move_to(&mut self.recent, card, Some(now()))?;
        self.recent.has(card)
    }

    /// Deletes a card, pinned or not. [`Self::show`] brings it back until
    /// [`HIDDEN`] seconds have passed: then it is erased.
    pub fn hide(&mut self, card: CardId, now: i64) -> Result<bool> {
        let mut found = false;
        for shelf in self.shelves_mut() {
            found |= shelf.hide(card, Some(now))?;
        }
        Ok(found)
    }

    /// Erases the hidden cards without waiting.
    pub fn erase_hidden(&mut self) -> Result<()> {
        self.shelves_mut().try_for_each(Shelf::erase_hidden)
    }

    /// Erases what was copied or taken since that time, or everything, and the
    /// pinned cards of that time only `with_pins`. The hidden cards go too. How
    /// many could be seen.
    pub fn forget(&mut self, since: Option<i64>, with_pins: bool) -> Result<usize> {
        self.erase_hidden()?;
        let mut count = 0;
        let Some(since) = since else {
            for shelf in [&self.recent].into_iter().chain(&self.unsaved) {
                count += shelf.count()?;
            }
            self.clear()?;
            return Ok(count);
        };
        for shelf in [&mut self.recent].into_iter().chain(&mut self.unsaved) {
            count += shelf.forget(since)?;
        }
        if with_pins {
            count += self.pins.forget(since)?;
        }
        // Such a file can hold the same cards.
        for (file, _) in self.damaged.iter().filter(|(_, at)| *at >= since) {
            schema::remove(file)?;
        }
        self.damaged.retain(|(_, at)| *at < since);
        if let Some(file) = &self.unsaved_file {
            schema::remove(&damaged_unsaved(file))?;
        }
        Ok(count)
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
    fn clear(&mut self) -> Result<()> {
        self.drop_unsaved();
        self.recent.clear()?;
        for (file, _) in &self.damaged {
            schema::remove(file)?;
        }
        self.damaged.clear();
        Ok(())
    }

    /// [`Self::forget`] for whoever knows that no daemon runs. Nothing is created
    /// when nothing was kept.
    pub fn forget_closed(places: &Places, since: Option<i64>, with_pins: bool) -> Result<usize> {
        // First, or opening the history would write these cards on the disk.
        let mut count = 0;
        if let Some(file) = places.unsaved() {
            if file.exists()
                && let Ok(Some(mut unsaved)) = Shelf::open(&file)
            {
                count = unsaved.forget(since.unwrap_or(0))?;
            }
            schema::remove(&damaged_unsaved(&file))?;
            if since.is_none() {
                schema::remove(&file)?;
            }
        }
        let home = Home::used(places).first().copied();
        let has_damaged = !damaged_beside(&places.history()).is_empty();
        if home.is_none() && !has_damaged && !(with_pins && is_there(&places.pins())?) {
            return Ok(count);
        }
        let mut history = Self::open(places, home.unwrap_or(Home::Disk))?;
        Ok(count + history.forget(since, with_pins)?)
    }

    /// Deletes what is over the limits. The history does it by itself when a
    /// copy comes.
    pub fn clean(&mut self, limits: &Limits, now: i64) -> Result<()> {
        let mut done = Ok(());
        self.damaged.retain(|(file, changed_at)| {
            if changed_at + limits.lives.longest() > now {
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
        self.pins.erase_what_was_hidden(now)?;
        done
    }

    /// When the next card, or the next damaged file, has to go.
    pub fn next_expiry(&self, limits: &Limits) -> Result<Option<i64>> {
        let mut next = vec![
            self.recent.next_expiry(&limits.lives)?,
            self.pins.next_erasure()?,
        ];
        if let Some(unsaved) = &self.unsaved {
            next.push(unsaved.next_expiry(&limits.lives)?);
        }
        let damaged = self.damaged.iter();
        let damaged = damaged.map(|(_, at)| at + limits.lives.longest());
        Ok(next.into_iter().flatten().chain(damaged).min())
    }
}

fn remove_old(file: &Path) {
    if let Err(error) = schema::remove(file) {
        tracing::error!("an old copy of the history stays: {error}");
    }
}

/// Makes the folder of the history. On the disk, backups are told to skip it.
fn prepare_folder(history: &Path, home: Home) -> Result<()> {
    create_private_folder_of(history)?;
    if home == Home::Memory {
        return Ok(());
    }
    let tag = history.with_file_name("CACHEDIR.TAG");
    // Written once: on a full disk, writing it again would empty it.
    if !fs::read(&tag).is_ok_and(|written| written == CACHEDIR_TAG.as_bytes()) {
        fs::write(tag, CACHEDIR_TAG)?;
    }
    Ok(())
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
