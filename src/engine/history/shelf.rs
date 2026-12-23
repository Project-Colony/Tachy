//! One database file.
//!
//! It has no write-ahead log: a deleted copy would stay readable there. With
//! `secure_delete` SQLite writes zeros over what it frees. On a file system
//! that never writes in place, btrfs for one, the old blocks can stay on the
//! disk until they are used again.

use super::schema::{self, Age, is_sound, number};
use super::{Arrival, Result, StorageProblem};
use crate::engine::card::{Card, CardId, Content, Draft, Format};
use crate::engine::places::create_private_file;
use crate::engine::settings::{Limits, Lives};
use rusqlite::{Connection, ErrorCode, OpenFlags, OptionalExtension, Row, params};
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// A hidden card can come back for this long, in seconds. Then it is erased.
pub const HIDDEN: i64 = 10;

impl From<rusqlite::Error> for StorageProblem {
    fn from(error: rusqlite::Error) -> Self {
        // The file was moved or deleted while it was open.
        const MOVED: i32 = rusqlite::ffi::SQLITE_READONLY_DBMOVED;
        let is_moved = error
            .sqlite_error()
            .is_some_and(|error| error.extended_code.get() == MOVED);
        // Emptied, and the disk had no room for new tables.
        let is_bare = error.to_string().contains("no such table");
        if is_damaged(&error) || is_moved || is_bare {
            return Self::Lost;
        }
        match error.sqlite_error_code() {
            Some(ErrorCode::DiskFull) => Self::DiskFull,
            Some(ErrorCode::ReadOnly | ErrorCode::CannotOpen | ErrorCode::PermissionDenied) => {
                Self::ReadOnly
            }
            _ => Self::Other(error.to_string()),
        }
    }
}

fn is_damaged(error: &rusqlite::Error) -> bool {
    matches!(
        error.sqlite_error_code(),
        Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase)
    )
}

pub struct Shelf {
    database: Connection,
    file: PathBuf,
    age: Age,
}

#[derive(Debug, Clone, Copy)]
pub struct Facts {
    pub bytes: u64,
    pub copied_at: i64,
    /// The user took it from the hand at least once.
    pub was_taken: bool,
}

impl Shelf {
    /// Opens the file to write, and creates it if needed. A damaged one is
    /// renamed to `aside`, a new one starts, and the cards that can still be
    /// read go there. How many they are, when it was damaged.
    pub fn open_or_mend(
        file: &Path,
        aside: impl FnOnce(&Path) -> io::Result<PathBuf>,
    ) -> Result<(Self, Option<usize>)> {
        create_private_file(file)?;
        let is_sound = connect(file)
            .and_then(|database| is_sound(&database))
            .or_else(|error| {
                if is_damaged(&error) {
                    Ok(false)
                } else {
                    Err(error)
                }
            })?;
        if is_sound {
            schema::migrate(file)?;
            return Ok((Self::started(file)?, None));
        }

        let aside = aside(file)?;
        tracing::warn!("{file:?} is damaged: it is kept as {aside:?}");
        fs::rename(file, &aside)?;
        // What it says of the damaged file must not be done to the new one.
        let _ = fs::remove_file(file.with_extension("db-journal"));
        create_private_file(file)?;
        let mut shelf = Self::started(file)?;
        let rescued = shelf.rescue(&aside);
        tracing::warn!("{rescued} cards were read in it");
        Ok((shelf, Some(rescued)))
    }

    /// Opens a file that exists and has no older version, and prepares it if it
    /// is empty.
    pub fn started(file: &Path) -> Result<Self> {
        let database = connect(file)?;
        if schema::age(&database)? == Age::New {
            schema::start(&database)?;
        }
        Self::of(database, file, Age::CURRENT)
    }

    /// Opens a file that exists, to read it. The connection can write all the
    /// same: SQLite may have to undo what a sudden stop left half done. `None`
    /// when the daemon has not prepared it yet.
    pub fn open(file: &Path) -> Result<Option<Self>> {
        let database = connect(file)?;
        match schema::age(&database)? {
            Age::New => Ok(None),
            age => Self::of(database, file, age).map(Some),
        }
    }

    /// One without cards, which is no file.
    pub fn nothing() -> Result<Self> {
        let database = Connection::open_in_memory()?;
        schema::start(&database)?;
        Self::of(database, Path::new(""), Age::CURRENT)
    }

    fn of(database: Connection, file: &Path, age: Age) -> Result<Self> {
        schema::look(&database, age)?;
        Ok(Self {
            database,
            file: file.to_path_buf(),
            age,
        })
    }

    /// Takes over every card that can be read in a damaged file. How many.
    pub fn rescue(&mut self, damaged: &Path) -> usize {
        let Ok(Some(old)) = Self::open(damaged) else {
            return 0;
        };
        // From both ends: the damage can be in the middle.
        let mut cards = BTreeSet::new();
        for order in ["ASC", "DESC"] {
            let query = format!("SELECT id FROM seen ORDER BY id {order}");
            if let Ok(mut query) = old.database.prepare(&query)
                && let Ok(ids) = query.query_map([], |row| row.get(0))
            {
                cards.extend(ids.map_while(rusqlite::Result::<i64>::ok));
            }
        }
        cards
            .into_iter()
            .map(CardId)
            .filter(|card| match old.copy_to(self, *card, None) {
                Ok(true) => true,
                // A face without anything behind it.
                Ok(false) => self.delete(*card).is_err(),
                Err(problem) => {
                    tracing::warn!("a card of the damaged file is lost: {problem:?}");
                    false
                }
            })
            .count()
    }

    fn number(&self, query: &str) -> Result<i64> {
        number(&self.database, query)
    }

    /// The highest identifier, rank or place in use.
    pub fn last_number(&self) -> Result<i64> {
        self.number("SELECT COALESCE(MAX(MAX(id, rank, COALESCE(place, 0))), 0) FROM cards")
    }

    pub fn count(&self) -> Result<usize> {
        Ok(self.number("SELECT COUNT(*) FROM seen")? as usize)
    }

    pub fn space(&self) -> Result<u64> {
        Ok(self.number("SELECT COALESCE(SUM(bytes), 0) FROM seen")? as u64)
    }

    /// When the next card has to go, with these lives.
    pub fn next_expiry(&self, lives: &Lives) -> Result<Option<i64>> {
        let life = life(lives);
        let query = format!(
            "SELECT MIN(MIN(copied_at + {life}, COALESCE(hidden_at + {HIDDEN}, copied_at + {life})))
             FROM cards"
        );
        Ok(self.database.query_row(&query, [], |row| row.get(0))?)
    }

    /// When the next hidden card is erased.
    pub fn next_erasure(&self) -> Result<Option<i64>> {
        let query = format!("SELECT MIN(hidden_at) + {HIDDEN} FROM cards");
        Ok(self.database.query_row(&query, [], |row| row.get(0))?)
    }

    /// The cards, each with its rank. One that cannot be understood is left out,
    /// and does not hide the others.
    pub fn ranked_cards(&self, pinned: bool) -> Result<Vec<(i64, Card)>> {
        let mut query = self.database.prepare(&format!(
            "SELECT rank, id, copied_at, bytes, source, face, page, name, COALESCE(place, rank),
                 EXISTS (SELECT 1 FROM contents WHERE contents.card = seen.id AND {IS_FORMAT})
                 FROM seen"
        ))?;
        let mut rows = query.query([])?;
        let mut cards = Vec::new();
        while let Some(row) = rows.next()? {
            match card(row, pinned) {
                Ok(card) => cards.push(card),
                Err(error) if is_damaged(&error) => return Err(error.into()),
                Err(error) => tracing::warn!("a card is unreadable: {error}"),
            }
        }
        Ok(cards)
    }

    pub fn content(&self, card: CardId) -> Result<Option<Content>> {
        let found = self
            .database
            .query_row(&format!("{CONTENTS} NOT {IS_FORMAT}"), [card.0], |row| {
                Ok(Content::from_stored(row.get(0)?, row.get(1)?))
            })
            .optional()?;
        Ok(found)
    }

    /// The formatting of a text, if some was copied with it.
    pub fn formats(&self, card: CardId) -> Result<Vec<Format>> {
        let mut query = self.database.prepare(&format!("{CONTENTS} {IS_FORMAT}"))?;
        let formats = query.query_map([card.0], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(formats.collect::<rusqlite::Result<_>>()?)
    }

    /// The first bytes of a content. The rest is not read from the disk.
    pub fn start(&self, card: CardId, mime_type: &str, length: usize) -> Result<Option<Vec<u8>>> {
        let start = self
            .database
            .query_row(
                "SELECT substr(bytes, 1, ?3) FROM contents WHERE card = ?1 AND mime_type = ?2",
                params![card.0, mime_type, length as i64],
                |row| row.get(0),
            )
            .optional()?;
        Ok(start)
    }

    pub fn thumbnail(&self, card: CardId) -> Result<Option<Vec<u8>>> {
        let query = "SELECT bytes FROM thumbnails WHERE card = ?1";
        let found = self.database.query_row(query, [card.0], |row| row.get(0));
        Ok(found.optional()?)
    }

    pub fn has(&self, card: CardId) -> Result<bool> {
        let query = "SELECT EXISTS (SELECT 1 FROM seen WHERE id = ?1)";
        Ok(self.database.query_row(query, [card.0], |row| row.get(0))?)
    }

    /// Of every card.
    pub fn ids(&self) -> Result<Vec<CardId>> {
        let mut query = self.database.prepare("SELECT id FROM seen")?;
        let ids = query.query_map([], |row| row.get(0).map(CardId))?;
        Ok(ids.collect::<rusqlite::Result<_>>()?)
    }

    /// The card with the same content. SQLite knows the length of each content
    /// without reading it, so few are compared.
    pub fn same(&self, mime_type: &str, bytes: &[u8]) -> Result<Option<CardId>> {
        let found = self.database.query_row(
            "SELECT card FROM contents WHERE length(bytes) = ?1 AND mime_type = ?2 AND bytes = ?3",
            params![bytes.len() as i64, mime_type, bytes],
            |row| row.get(0).map(CardId),
        );
        Ok(found.optional()?)
    }

    pub fn insert(
        &mut self,
        card: CardId,
        draft: &Draft,
        arrival: Arrival,
        limits: &Limits,
    ) -> Result<()> {
        let (mime_type, content) = draft.content.stored();
        let small = draft.thumbnail.as_deref();
        let formats: usize = draft.formats.iter().map(|(_, bytes)| bytes.len()).sum();
        let bytes = content.len() + small.map_or(0, <[u8]>::len) + formats;

        let change = self.database.transaction()?;
        change.execute(
            "INSERT INTO cards (id, rank, copied_at, bytes, source, face, page)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                card.0,
                arrival.rank,
                arrival.at,
                bytes as i64,
                draft.source.as_ref().map(json).transpose()?,
                json(&draft.face)?,
                draft.page.as_ref().map(json).transpose()?,
            ],
        )?;
        change.execute(
            "INSERT INTO contents (card, mime_type, bytes) VALUES (?1, ?2, ?3)",
            params![card.0, mime_type, content],
        )?;
        insert_formats(&change, card, &draft.formats)?;
        if let Some(small) = small {
            change.execute(
                "INSERT INTO thumbnails (card, bytes) VALUES (?1, ?2)",
                params![card.0, small],
            )?;
        }
        // Not the time of the arrival: the copy can have taken long to come, and
        // a card that was hidden since still has its seconds.
        delete_over(&change, limits, super::now())?;
        change.commit()?;
        give_room_back(&self.database)
    }

    /// Moves a card to its new place, because its content was copied again or,
    /// without a `draft`, because the user took it. Nothing happens if it is not
    /// here.
    pub fn renew(&mut self, card: CardId, arrival: Arrival, draft: Option<&Draft>) -> Result<()> {
        let source = draft.and_then(|draft| draft.source.as_ref());
        let page = draft.and_then(|draft| draft.page.as_ref());
        self.database.execute(
            "UPDATE cards SET rank = MAX(rank, ?2), copied_at = MAX(copied_at, ?3),
             source = COALESCE(?4, source), page = COALESCE(?5, page),
             taken = taken OR ?6, hidden_at = NULL WHERE id = ?1",
            params![
                card.0,
                arrival.rank,
                arrival.at,
                source.map(json).transpose()?,
                page.map(json).transpose()?,
                draft.is_none(),
            ],
        )?;
        Ok(())
    }

    /// The formatting of the last copy takes the place of the one before.
    pub fn set_formats(&mut self, card: CardId, formats: &[Format]) -> Result<()> {
        let change = self.database.transaction()?;
        let old = format!("DELETE FROM contents WHERE card = ?1 AND {IS_FORMAT}");
        change.execute(&old, [card.0])?;
        insert_formats(&change, card, formats)?;
        change.execute(
            "UPDATE cards SET bytes =
                 (SELECT COALESCE(SUM(length(bytes)), 0) FROM contents WHERE card = ?1)
                 + (SELECT COALESCE(SUM(length(bytes)), 0) FROM thumbnails WHERE card = ?1)
             WHERE id = ?1",
            [card.0],
        )?;
        change.commit()?;
        give_room_back(&self.database)
    }

    /// What the rules about a card need to know.
    pub fn facts(&self, card: CardId) -> Result<Option<Facts>> {
        let query = "SELECT bytes, copied_at, taken FROM seen WHERE id = ?1";
        let facts = self.database.query_row(query, [card.0], |row| {
            Ok(Facts {
                bytes: row.get::<_, i64>(0)? as u64,
                copied_at: row.get(1)?,
                was_taken: row.get(2)?,
            })
        });
        Ok(facts.optional()?)
    }

    /// Hides a card, which [`Self::clean`] erases a little later, or shows it
    /// again. `false` when there is nothing to change.
    pub fn hide(&mut self, card: CardId, at: Option<i64>) -> Result<bool> {
        let change = "UPDATE cards SET hidden_at = ?2
                      WHERE id = ?1 AND (hidden_at IS NULL) = (?2 IS NOT NULL)";
        self.deleting(|cards| Ok(cards.execute(change, params![card.0, at])?))
    }

    /// Erases what is hidden, without waiting.
    pub fn erase_hidden(&mut self) -> Result<()> {
        let hidden = "DELETE FROM cards WHERE hidden_at IS NOT NULL";
        self.deleting(|cards| Ok(cards.execute(hidden, [])?))?;
        Ok(())
    }

    /// The same for what was hidden long enough ago.
    pub fn erase_what_was_hidden(&mut self, now: i64) -> Result<()> {
        self.deleting(|cards| Ok(delete_hidden(cards, now)?))?;
        Ok(())
    }

    /// Deletes every card that was copied, or taken, since that time. How many
    /// were there to see.
    pub fn forget(&mut self, since: i64) -> Result<usize> {
        let seen = "SELECT COUNT(*) FROM seen WHERE copied_at >= ?1";
        let count = self
            .database
            .query_row(seen, [since], |row| row.get::<_, i64>(0))?;
        let bytes = "SELECT COALESCE(SUM(bytes) FILTER (WHERE copied_at >= ?1), 0),
                     SUM(bytes) FILTER (WHERE copied_at < ?1) FROM cards";
        let (going, left): (i64, Option<i64>) = self
            .database
            .query_row(bytes, [since], |row| Ok((row.get(0)?, row.get(1)?)))?;
        let Some(left) = left else {
            self.clear()?;
            return Ok(count as usize);
        };
        // SQLite would write several times what goes, this once what stays.
        if going > MUCH && left < 3 * going {
            match self.start_again_with(since) {
                Ok(()) => return Ok(count as usize),
                Err(problem) => tracing::warn!("the cards go one by one: {problem:?}"),
            }
        }
        let forgotten = "DELETE FROM cards WHERE copied_at >= ?1";
        self.deleting(|cards| Ok(cards.execute(forgotten, [since])?))?;
        Ok(count as usize)
    }

    /// `false` when the card is not here.
    pub fn set_name(&mut self, card: CardId, name: Option<&str>) -> Result<bool> {
        let change = "UPDATE cards SET name = ?2 WHERE id = ?1 AND hidden_at IS NULL";
        Ok(self.database.execute(change, params![card.0, name])? > 0)
    }

    pub fn set_place(&mut self, card: CardId, place: i64) -> Result<()> {
        let change = "UPDATE cards SET place = ?2 WHERE id = ?1";
        self.database.execute(change, [card.0, place])?;
        Ok(())
    }

    /// Gives a place to the cards that were pinned before they had one, in the
    /// order in which they were copied.
    pub fn set_places(&mut self) -> Result<()> {
        let change = "UPDATE cards SET place = rank WHERE place IS NULL";
        self.database.execute(change, [])?;
        Ok(())
    }

    /// Each of the two takes the place of the other. `false` when one is not
    /// here.
    pub fn swap(&mut self, one: CardId, other: CardId) -> Result<bool> {
        let change = self.database.transaction()?;
        let place = |card: CardId| {
            let query = "SELECT place FROM seen WHERE id = ?1";
            let place = change.query_row(query, [card.0], |row| row.get::<_, i64>(0));
            place.optional()
        };
        let (Some(first), Some(second)) = (place(one)?, place(other)?) else {
            return Ok(false);
        };
        let set = "UPDATE cards SET place = ?2 WHERE id = ?1";
        change.execute(set, [one.0, second])?;
        change.execute(set, [other.0, first])?;
        change.commit()?;
        Ok(true)
    }

    /// Leaves only the cards from before that time, in a new file that takes the
    /// place of this one.
    fn start_again_with(&mut self, before: i64) -> Result<()> {
        let fresh = moving(&self.file);
        schema::remove(&fresh)?;
        create_private_file(&fresh)?;
        let mut kept = Self::started(&fresh)?;
        // It is checked and written to the disk at the end.
        kept.database
            .execute_batch("PRAGMA journal_mode = OFF; PRAGMA synchronous = OFF")?;
        let cards: Vec<CardId> = {
            let query = "SELECT id FROM cards WHERE copied_at < ?1";
            let mut query = self.database.prepare(query)?;
            let cards = query.query_map([before], |row| row.get(0).map(CardId))?;
            cards.collect::<rusqlite::Result<_>>()?
        };
        let copied = cards.iter().try_for_each(|card| {
            let is_whole = self.copy_to(&mut kept, *card, None)?;
            // Everything stays as it was, rather than a card less.
            is_whole.then_some(()).ok_or(StorageProblem::Lost)
        });
        drop(kept);
        let ready = copied.and_then(|()| complete(&fresh, cards.len() as i64));
        ready.inspect_err(|_| {
            let _ = schema::remove(&fresh);
        })?;

        // Waits for whoever reads, as in `clear`.
        let _ = self.database.execute_batch("BEGIN EXCLUSIVE");
        self.database = Connection::open_in_memory()?;
        let old = fs::File::options().write(true).open(&self.file);
        let replaced = fs::rename(&fresh, &self.file);
        *self = Self::started(&self.file)?;
        if let Err(error) = replaced {
            let _ = schema::remove(&fresh);
            return Err(error.into());
        }
        // It has no name any more, so nothing is left of it after a sudden stop.
        Ok(old.and_then(|old| schema::empty(&old))?)
    }

    /// Writes all of it in another file, which is on the disk and complete when
    /// this ends well.
    pub fn write_to(&self, file: &Path) -> Result<()> {
        schema::remove(file)?;
        schema::keep(&self.database, file)?;
        complete(file, self.number(COUNT)?)
    }

    /// Whether every card can still be read.
    pub fn is_whole(&self) -> bool {
        is_sound(&self.database).unwrap_or(false)
    }

    /// Moves a card to the other file: written there first, so that a sudden
    /// stop leaves two and never none.
    pub fn move_to(
        &mut self,
        other: &mut Self,
        card: CardId,
        copied_at: Option<i64>,
    ) -> Result<()> {
        self.copy_to(other, card, copied_at)?;
        self.delete(card).inspect_err(|_| {
            // One card, where it was.
            let _ = other.delete(card);
        })?;
        Ok(())
    }

    /// `false` when its content is not here.
    fn copy_to(&self, other: &mut Self, card: CardId, copied_at: Option<i64>) -> Result<bool> {
        let of_card = self.age.columns();
        let change = other.database.transaction()?;
        let mut has_content = false;
        for (table, key, columns) in [
            ("cards", "id", of_card.as_str()),
            ("contents", "card", "card, mime_type, bytes"),
            ("thumbnails", "card", "card, bytes"),
        ] {
            let count = columns.split(',').count();
            let marks = vec!["?"; count].join(", ");
            // Or a card that an earlier try left there would stop this one.
            let write = format!("INSERT OR REPLACE INTO {table} VALUES ({marks})");
            let mut read = self
                .database
                .prepare(&format!("SELECT {columns} FROM {table} WHERE {key} = ?1"))?;
            let mut rows = read.query([card.0])?;
            while let Some(row) = rows.next()? {
                has_content |= table == "contents";
                let values = (0..count)
                    .map(|column| row.get(column))
                    .collect::<rusqlite::Result<Vec<rusqlite::types::Value>>>()?;
                change.execute(&write, rusqlite::params_from_iter(values))?;
            }
        }
        if let Some(copied_at) = copied_at {
            change.execute(
                "UPDATE cards SET copied_at = ?2 WHERE id = ?1",
                [card.0, copied_at],
            )?;
        }
        change.commit()?;
        Ok(has_content)
    }

    /// `false` when the card is not here.
    pub fn delete(&mut self, card: CardId) -> Result<bool> {
        self.deleting(|cards| Ok(cards.execute("DELETE FROM cards WHERE id = ?1", [card.0])?))
    }

    pub fn clean(&mut self, limits: &Limits, now: i64) -> Result<()> {
        self.deleting(|cards| {
            let change = cards.transaction()?;
            let count = delete_over(&change, limits, now)?;
            change.commit()?;
            Ok(count)
        })?;
        Ok(())
    }

    /// Runs what deletes cards and counts them. SQLite copies them to its
    /// journal first. On a full disk, where room is most wanted, the journal
    /// stays in memory instead.
    fn deleting(
        &mut self,
        mut delete: impl FnMut(&mut Connection) -> Result<usize>,
    ) -> Result<bool> {
        let mut attempt = |database: &mut Connection| {
            let count = delete(database)?;
            if count > 0 {
                give_room_back(database)?;
            }
            Ok(count > 0)
        };
        match attempt(&mut self.database) {
            Err(StorageProblem::DiskFull) => {
                self.database
                    .execute_batch("PRAGMA journal_mode = MEMORY")?;
                let done = attempt(&mut self.database);
                self.database.execute_batch(JOURNAL)?;
                done
            }
            done => done,
        }
    }

    /// Deletes every card. The file starts again, because SQLite would need as
    /// much free room for its journal as the cards take, and several times as long.
    pub fn clear(&mut self) -> Result<()> {
        // Waits for whoever reads. One that never ends is no reason to keep the
        // cards.
        let _ = self.database.execute_batch("BEGIN EXCLUSIVE");
        // Windows renames no file that is open.
        self.database = Connection::open_in_memory()?;
        let removed = schema::remove(&self.file);
        create_private_file(&self.file)?;
        *self = Self::started(&self.file)?;
        Ok(removed?)
    }

    /// For the tests that need a full disk, a file of another version or an odd
    /// card. Windows does not let a second connection change the file.
    #[cfg(test)]
    pub fn pretend(&self, sql: &str) {
        self.database.execute_batch(sql).unwrap();
    }
}

/// Tells the formatting of a text from the text: the types of [`FORMATS`].
const IS_FORMAT: &str = "mime_type IN ('text/html', 'text/rtf')";
/// What a card that can be seen holds. A condition follows.
const CONTENTS: &str = "SELECT mime_type, contents.bytes FROM contents JOIN seen ON id = card
                        WHERE card = ?1 AND";

const JOURNAL: &str = "PRAGMA journal_mode = TRUNCATE";
const COUNT: &str = "SELECT COUNT(*) FROM cards";
/// From this many bytes on, it matters how cards are erased.
const MUCH: i64 = 20_000_000;

/// Where a history is written before it takes the place of another one.
pub fn moving(history: &Path) -> PathBuf {
    history.with_extension("db.moving")
}

/// Checks that a new file has this many cards, and has it written to the disk.
fn complete(file: &Path, cards: i64) -> Result<()> {
    let copy = connect(file)?;
    if !is_sound(&copy)? || number(&copy, COUNT)? != cards {
        return Err(StorageProblem::Other(
            "the copy of the history is not whole".into(),
        ));
    }
    drop(copy);
    // Windows wants a file that can be written.
    fs::File::options().write(true).open(file)?.sync_all()?;
    Ok(())
}

fn insert_formats(change: &Connection, card: CardId, formats: &[Format]) -> Result<()> {
    for (mime_type, bytes) in formats {
        change.execute(
            "INSERT INTO contents (card, mime_type, bytes) VALUES (?1, ?2, ?3)",
            params![card.0, mime_type, bytes],
        )?;
    }
    Ok(())
}

fn give_room_back(database: &Connection) -> Result<()> {
    let mut pages = database.prepare("PRAGMA incremental_vacuum")?;
    let mut pages = pages.query([])?;
    // Each step gives back one page.
    while pages.next()?.is_some() {}
    Ok(())
}

pub fn connect(file: &Path) -> rusqlite::Result<Connection> {
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let connection = Connection::open_with_flags(file, flags)?;
    connection.busy_timeout(Duration::from_secs(5))?;
    connection.execute_batch(&format!(
        "{JOURNAL};
         PRAGMA secure_delete = ON;
         PRAGMA temp_store = MEMORY;
         PRAGMA foreign_keys = ON;"
    ))?;
    Ok(connection)
}

/// The card that was just copied stays, whatever its size.
fn delete_over(change: &Connection, limits: &Limits, now: i64) -> rusqlite::Result<usize> {
    // The clock was set back: such a card would stay for too long. An hour is
    // left for a copy that took time to read.
    change.execute(
        "UPDATE cards SET copied_at = ?1 WHERE copied_at > ?1 + 3600",
        [now],
    )?;
    let hidden = delete_hidden(change, now)?;
    let life = life(&limits.lives);
    let expired = change.execute(
        &format!("DELETE FROM cards WHERE copied_at + {life} <= ?1"),
        [now],
    )?;
    let over = change.execute(
        "DELETE FROM cards WHERE id IN (
             SELECT id FROM (
                 SELECT id, ROW_NUMBER() OVER newest AS place, SUM(bytes) OVER newest AS total
                 FROM cards WINDOW newest AS (ORDER BY rank DESC)
             ) WHERE place > ?1 OR (total > ?2 AND place > 1)
         )",
        [limits.items, limits.total_bytes],
    )?;
    Ok(hidden + expired + over)
}

/// One that was hidden after now goes too: the clock was set back since.
fn delete_hidden(cards: &Connection, now: i64) -> rusqlite::Result<usize> {
    let hidden = "DELETE FROM cards WHERE hidden_at <= ?1 OR hidden_at > ?2";
    cards.execute(hidden, [now - HIDDEN, now])
}

/// The life of a card in seconds, by its kind, as SQL. A face that cannot be read
/// is one of a text.
fn life(lives: &Lives) -> String {
    let Lives {
        texts,
        pictures,
        files,
    } = lives;
    format!(
        "CASE CASE WHEN json_valid(face) THEN face ->> '$.kind' END
         WHEN 'picture' THEN {pictures} WHEN 'files' THEN {files} ELSE {texts} END"
    )
}

fn json(value: &impl serde::Serialize) -> Result<String> {
    serde_json::to_string(value).map_err(|error| StorageProblem::Other(error.to_string()))
}

fn card(row: &Row<'_>, pinned: bool) -> rusqlite::Result<(i64, Card)> {
    let unreadable = |column| {
        move |error: serde_json::Error| {
            rusqlite::Error::FromSqlConversionFailure(
                column,
                rusqlite::types::Type::Text,
                error.into(),
            )
        }
    };
    let source: Option<String> = row.get(4)?;
    let face: String = row.get(5)?;
    let page: Option<String> = row.get(6)?;
    let card = Card {
        id: CardId(row.get(1)?),
        copied_at: row.get(2)?,
        pinned,
        place: row.get(8)?,
        name: row.get(7)?,
        bytes: row.get::<_, i64>(3)? as u64,
        source: source
            .map(|source| serde_json::from_str(&source))
            .transpose()
            .map_err(unreadable(4))?,
        page: page
            .map(|page| serde_json::from_str(&page))
            .transpose()
            .map_err(unreadable(6))?,
        is_formatted: row.get(9)?,
        face: serde_json::from_str(&face).map_err(unreadable(5))?,
    };
    Ok((row.get(0)?, card))
}
