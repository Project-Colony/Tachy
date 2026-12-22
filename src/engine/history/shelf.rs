//! One database file.
//!
//! It has no write-ahead log: a deleted copy would stay readable there. With
//! `secure_delete` SQLite writes zeros over what it frees. On a file system
//! that never writes in place, btrfs for one, the old blocks can stay on the
//! disk until they are used again.

use super::{Arrival, Result, StorageProblem};
use crate::engine::card::{Card, CardId, Content, Draft, Source};
use crate::engine::places::create_private_file;
use crate::engine::settings::Limits;
use rusqlite::{Connection, ErrorCode, OpenFlags, OptionalExtension, Row, params};
use std::fs;
use std::io;
use std::path::Path;
use std::time::Duration;

/// `PRAGMA user_version` of the schema below. A later one needs a migration.
const VERSION: i64 = 1;

/// `contents` can hold several types for a card. Pictures are not in `cards`,
/// so that a list never reads them.
const SCHEMA: &str = "
CREATE TABLE cards (
    id INTEGER PRIMARY KEY,
    rank INTEGER NOT NULL,
    copied_at INTEGER NOT NULL,
    bytes INTEGER NOT NULL,
    source TEXT,
    face TEXT NOT NULL
) STRICT;
CREATE TABLE contents (
    card INTEGER NOT NULL REFERENCES cards (id) ON DELETE CASCADE,
    mime_type TEXT NOT NULL,
    bytes BLOB NOT NULL,
    PRIMARY KEY (card, mime_type)
) STRICT;
CREATE TABLE thumbnails (
    card INTEGER PRIMARY KEY REFERENCES cards (id) ON DELETE CASCADE,
    bytes BLOB NOT NULL
) STRICT;
PRAGMA user_version = 1;
";

impl From<rusqlite::Error> for StorageProblem {
    fn from(error: rusqlite::Error) -> Self {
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

pub struct Shelf(Connection);

impl Shelf {
    /// Opens the file to write, and creates it if needed. When it is damaged,
    /// `set_aside` takes it away and a new one starts.
    pub fn open_or(file: &Path, set_aside: impl FnOnce(&Path) -> io::Result<()>) -> Result<Self> {
        create_private_file(file)?;
        let checked = || -> rusqlite::Result<bool> {
            let connection = connect(file)?;
            let answer: String =
                connection.query_row("PRAGMA quick_check(1)", [], |row| row.get(0))?;
            Ok(answer == "ok")
        };
        let is_sound = checked().or_else(|error| match is_damaged(&error) {
            true => Ok(false),
            false => Err(error),
        })?;
        if !is_sound {
            set_aside(file)?;
            // What it says of the damaged file must not be done to the new one.
            let _ = fs::remove_file(file.with_extension("db-journal"));
            create_private_file(file)?;
        }

        let shelf = Self(connect(file)?);
        if shelf.version()? == 0 {
            // Has to come before the first table, or a deletion gives no room
            // back to the disk.
            shelf.0.execute_batch("PRAGMA auto_vacuum = INCREMENTAL")?;
            shelf
                .0
                .execute_batch(&format!("BEGIN IMMEDIATE; {SCHEMA} COMMIT"))?;
        }
        shelf.known()
    }

    /// Opens a file that exists, to read it. The connection can write all the
    /// same: SQLite may have to undo what a sudden stop left half done.
    pub fn open(file: &Path) -> Result<Self> {
        Self(connect(file)?).known()
    }

    fn known(self) -> Result<Self> {
        if self.version()? == VERSION {
            Ok(self)
        } else {
            Err(StorageProblem::TooRecent)
        }
    }

    fn version(&self) -> Result<i64> {
        self.number("PRAGMA user_version")
    }

    fn number(&self, query: &str) -> Result<i64> {
        Ok(self.0.query_row(query, [], |row| row.get(0))?)
    }

    /// The highest identifier or rank in use.
    pub fn last_number(&self) -> Result<i64> {
        self.number("SELECT COALESCE(MAX(MAX(id), MAX(rank)), 0) FROM cards")
    }

    pub fn space(&self) -> Result<u64> {
        Ok(self.number("SELECT COALESCE(SUM(bytes), 0) FROM cards")? as u64)
    }

    pub fn oldest(&self) -> Result<Option<i64>> {
        let oldest = "SELECT MIN(copied_at) FROM cards";
        Ok(self.0.query_row(oldest, [], |row| row.get(0))?)
    }

    pub fn cards(&self, pinned: bool) -> Result<Vec<Card>> {
        let cards = self.ranked_cards(pinned)?;
        Ok(cards.into_iter().map(|(_, card)| card).collect())
    }

    pub fn ranked_cards(&self, pinned: bool) -> Result<Vec<(i64, Card)>> {
        let mut query = self
            .0
            .prepare("SELECT rank, id, copied_at, bytes, source, face FROM cards")?;
        let cards = query.query_map([], |row| card(row, pinned))?;
        Ok(cards.collect::<rusqlite::Result<_>>()?)
    }

    pub fn content(&self, card: CardId) -> Result<Option<Content>> {
        let found = self
            .0
            .query_row(
                "SELECT mime_type, bytes FROM contents WHERE card = ?1",
                [card.0],
                |row| Ok(Content::from_stored(row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        Ok(found)
    }

    /// The first bytes of a content. The rest is not read from the disk.
    pub fn start(&self, card: CardId, mime_type: &str, length: usize) -> Result<Vec<u8>> {
        let start = self
            .0
            .query_row(
                "SELECT substr(bytes, 1, ?3) FROM contents WHERE card = ?1 AND mime_type = ?2",
                params![card.0, mime_type, length as i64],
                |row| row.get(0),
            )
            .optional()?;
        Ok(start.unwrap_or_default())
    }

    pub fn thumbnail(&self, card: CardId) -> Result<Option<Vec<u8>>> {
        let query = "SELECT bytes FROM thumbnails WHERE card = ?1";
        let found = self.0.query_row(query, [card.0], |row| row.get(0));
        Ok(found.optional()?)
    }

    pub fn has(&self, card: CardId) -> Result<bool> {
        let query = "SELECT EXISTS (SELECT 1 FROM cards WHERE id = ?1)";
        Ok(self.0.query_row(query, [card.0], |row| row.get(0))?)
    }

    /// The card with the same content. SQLite knows the length of each content
    /// without reading it, so few are compared.
    pub fn same(&self, mime_type: &str, bytes: &[u8]) -> Result<Option<CardId>> {
        let found = self.0.query_row(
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

        let change = self.0.transaction()?;
        change.execute(
            "INSERT INTO cards (id, rank, copied_at, bytes, source, face)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                card.0,
                arrival.rank,
                arrival.at,
                bytes as i64,
                draft.source.as_ref().map(json).transpose()?,
                json(&draft.face)?,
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
        delete_over(&change, limits, arrival.at)?;
        change.commit()?;
        self.give_room_back()
    }

    /// Moves a card to its new place. Nothing happens if it is not here.
    pub fn renew(&mut self, card: CardId, arrival: Arrival, source: Option<&Source>) -> Result<()> {
        self.0.execute(
            "UPDATE cards SET rank = MAX(rank, ?2), copied_at = MAX(copied_at, ?3),
             source = COALESCE(?4, source) WHERE id = ?1",
            params![
                card.0,
                arrival.rank,
                arrival.at,
                source.map(json).transpose()?
            ],
        )?;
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
        let change = other.0.transaction()?;
        for (table, columns) in [
            ("cards", "id, rank, copied_at, bytes, source, face"),
            ("contents", "card, mime_type, bytes"),
            ("thumbnails", "card, bytes"),
        ] {
            let key = if table == "cards" { "id" } else { "card" };
            let count = columns.split(',').count();
            let marks = vec!["?"; count].join(", ");
            let write = format!("INSERT INTO {table} ({columns}) VALUES ({marks})");
            let mut read = self
                .0
                .prepare(&format!("SELECT {columns} FROM {table} WHERE {key} = ?1"))?;
            let mut rows = read.query([card.0])?;
            while let Some(row) = rows.next()? {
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
        self.delete(card)?;
        Ok(())
    }

    /// `false` when the card is not here.
    pub fn delete(&self, card: CardId) -> Result<bool> {
        let count = self
            .0
            .execute("DELETE FROM cards WHERE id = ?1", [card.0])?;
        if count > 0 {
            self.give_room_back()?;
        }
        Ok(count > 0)
    }

    pub fn clear(&mut self) -> Result<()> {
        self.0.execute("DELETE FROM cards", [])?;
        self.give_room_back()
    }

    pub fn clean(&mut self, limits: &Limits, now: i64) -> Result<()> {
        let change = self.0.transaction()?;
        let count = delete_over(&change, limits, now)?;
        change.commit()?;
        if count > 0 {
            self.give_room_back()?;
        }
        Ok(())
    }

    /// Makes the file as large as it can be: a full disk, for the tests.
    #[cfg(test)]
    pub fn limit_pages(&self, count: u32) {
        let limit = format!("PRAGMA max_page_count = {count}");
        self.0.query_row(&limit, [], |_| Ok(())).unwrap();
    }

    fn give_room_back(&self) -> Result<()> {
        let mut pages = self.0.prepare("PRAGMA incremental_vacuum")?;
        let mut pages = pages.query([])?;
        // Each step gives back one page.
        while pages.next()?.is_some() {}
        Ok(())
    }
}

fn connect(file: &Path) -> rusqlite::Result<Connection> {
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let connection = Connection::open_with_flags(file, flags)?;
    connection.busy_timeout(Duration::from_secs(5))?;
    connection.execute_batch(
        "PRAGMA journal_mode = TRUNCATE;
         PRAGMA secure_delete = ON;
         PRAGMA temp_store = MEMORY;
         PRAGMA foreign_keys = ON;",
    )?;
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
        "DELETE FROM cards WHERE copied_at <= ?1",
        [now - limits.seconds],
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
    let card = Card {
        id: CardId(row.get(1)?),
        copied_at: row.get(2)?,
        pinned,
        bytes: row.get::<_, i64>(3)? as u64,
        source: source
            .map(|source| serde_json::from_str(&source))
            .transpose()
            .map_err(unreadable(4))?,
        face: serde_json::from_str(&face).map_err(unreadable(5))?,
    };
    Ok((row.get(0)?, card))
}
