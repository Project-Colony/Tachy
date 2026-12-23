//! One database file.
//!
//! It has no write-ahead log: a deleted copy would stay readable there. With
//! `secure_delete` SQLite writes zeros over what it frees. On a file system
//! that never writes in place, btrfs for one, the old blocks can stay on the
//! disk until they are used again.

use super::schema::{self, Age, is_sound, number};
use super::{Arrival, Result, StorageProblem};
use crate::engine::card::{Card, CardId, Content, Draft};
use crate::engine::places::create_private_file;
use crate::engine::settings::Limits;
use rusqlite::{Connection, ErrorCode, OpenFlags, OptionalExtension, Row, params};
use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Read, Write};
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
        Self::of(database, file, Age::Current)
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

    fn of(database: Connection, file: &Path, age: Age) -> Result<Self> {
        schema::look(&database, age)?;
        Ok(Self {
            database,
            file: file.to_path_buf(),
            age,
        })
    }

    /// Takes over every card that can be read in a damaged file. How many.
    fn rescue(&mut self, damaged: &Path) -> usize {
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

    /// The highest identifier or rank in use.
    pub fn last_number(&self) -> Result<i64> {
        self.number("SELECT COALESCE(MAX(MAX(id), MAX(rank)), 0) FROM cards")
    }

    pub fn count(&self) -> Result<usize> {
        Ok(self.number("SELECT COUNT(*) FROM seen")? as usize)
    }

    pub fn space(&self) -> Result<u64> {
        Ok(self.number("SELECT COALESCE(SUM(bytes), 0) FROM seen")? as u64)
    }

    /// When the next card has to go, if they live for this many seconds.
    pub fn next_expiry(&self, seconds: i64) -> Result<Option<i64>> {
        Ok(self.database.query_row(
            "SELECT MIN(MIN(copied_at) + ?1, COALESCE(MIN(hidden_at) + ?2, MIN(copied_at) + ?1))
             FROM cards",
            [seconds, HIDDEN],
            |row| row.get(0),
        )?)
    }

    /// The cards, each with its rank. One that cannot be understood is left out,
    /// and does not hide the others.
    pub fn ranked_cards(&self, pinned: bool) -> Result<Vec<(i64, Card)>> {
        let mut query = self
            .database
            .prepare("SELECT rank, id, copied_at, bytes, source, face, page FROM seen")?;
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
            .query_row(
                "SELECT mime_type, contents.bytes FROM contents JOIN seen ON id = card
                 WHERE card = ?1",
                [card.0],
                |row| Ok(Content::from_stored(row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        Ok(found)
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
        let bytes = content.len() + small.map_or(0, <[u8]>::len);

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
        let changed = self.database.execute(
            "UPDATE cards SET hidden_at = ?2 WHERE id = ?1 AND (hidden_at IS NULL) = (?2 IS NOT NULL)",
            params![card.0, at],
        )?;
        Ok(changed > 0)
    }

    /// Erases what is hidden, without waiting.
    pub fn erase_hidden(&mut self) -> Result<()> {
        let hidden = "DELETE FROM cards WHERE hidden_at IS NOT NULL";
        self.deleting(|cards| Ok(cards.execute(hidden, [])?))?;
        Ok(())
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
        let of_card = match self.age {
            Age::First => "id, rank, copied_at, bytes, source, face, NULL, 0, NULL",
            _ => "id, rank, copied_at, bytes, source, face, hidden_at, taken, page",
        };
        let change = other.database.transaction()?;
        let mut has_content = false;
        for (table, key, columns) in [
            ("cards", "id", of_card),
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
    /// much free room for its journal as the cards take.
    pub fn clear(&mut self) -> Result<()> {
        // Waits for whoever reads. One that never ends is no reason to keep the
        // cards.
        let _ = self.database.execute_batch("BEGIN EXCLUSIVE");
        let emptied = empty(&self.file);
        let _ = self.database.execute_batch("ROLLBACK");
        emptied?;
        *self = Self::started(&self.file)?;
        Ok(())
    }

    /// For the tests that need a full disk, a file of another version or an odd
    /// card. Windows does not let a second connection change the file.
    #[cfg(test)]
    pub fn pretend(&self, sql: &str) {
        self.database.execute_batch(sql).unwrap();
    }
}

const JOURNAL: &str = "PRAGMA journal_mode = TRUNCATE";

fn give_room_back(database: &Connection) -> Result<()> {
    let mut pages = database.prepare("PRAGMA incremental_vacuum")?;
    let mut pages = pages.query([])?;
    // Each step gives back one page.
    while pages.next()?.is_some() {}
    Ok(())
}

/// Writes zeros over the file, then leaves nothing in it.
pub fn empty(file: &Path) -> io::Result<()> {
    let mut file = fs::File::options().write(true).open(file)?;
    let length = file.metadata()?.len();
    let written = io::copy(&mut io::repeat(0).take(length), &mut file)
        .and_then(|_| file.flush())
        .and_then(|()| file.sync_data());
    if let Err(error) = written {
        // A file system that never writes in place has no room for the zeros,
        // which would not cover the cards there either.
        tracing::warn!("the cards are deleted and not written over: {error}");
    }
    file.set_len(0)?;
    file.sync_all()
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
    let expired = change.execute(
        // Hidden after now: the clock was set back since.
        "DELETE FROM cards WHERE copied_at <= ?1 OR hidden_at <= ?2 OR hidden_at > ?3",
        [now - limits.seconds, now - HIDDEN, now],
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
    Ok(expired + over)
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
        bytes: row.get::<_, i64>(3)? as u64,
        source: source
            .map(|source| serde_json::from_str(&source))
            .transpose()
            .map_err(unreadable(4))?,
        page: page
            .map(|page| serde_json::from_str(&page))
            .transpose()
            .map_err(unreadable(6))?,
        face: serde_json::from_str(&face).map_err(unreadable(5))?,
    };
    Ok((row.get(0)?, card))
}
