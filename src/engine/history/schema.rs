//! The tables of a database file, and how the file of an older version becomes
//! one of this version.

use super::shelf::{connect, empty};
use super::{Result, StorageProblem};
use crate::engine::places::create_private_file;
use rusqlite::Connection;
use std::fs;
use std::io;
use std::path::Path;

/// `PRAGMA user_version` of the tables below.
///
/// 1: Tachy 0.1.0. 2: `hidden_at`, `taken` and `page`.
const VERSION: i64 = 2;

/// `contents` can hold several types for a card. Pictures are not in `cards`,
/// so that a list never reads them.
const TABLES: &str = "
CREATE TABLE cards (
    id INTEGER PRIMARY KEY,
    rank INTEGER NOT NULL,
    copied_at INTEGER NOT NULL,
    bytes INTEGER NOT NULL,
    source TEXT,
    face TEXT NOT NULL,
    hidden_at INTEGER,
    taken INTEGER NOT NULL DEFAULT 0,
    page TEXT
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
PRAGMA user_version = 2;
";

const FROM_1: &str = "
ALTER TABLE cards ADD COLUMN hidden_at INTEGER;
ALTER TABLE cards ADD COLUMN taken INTEGER NOT NULL DEFAULT 0;
ALTER TABLE cards ADD COLUMN page TEXT;
PRAGMA user_version = 2;
";

/// How far a file has come.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Age {
    /// It holds nothing yet.
    New,
    /// Of Tachy 0.1.0.
    First,
    Current,
}

pub fn age(database: &Connection) -> Result<Age> {
    match number(database, "PRAGMA user_version")? {
        0 => Ok(Age::New),
        1 => Ok(Age::First),
        VERSION => Ok(Age::Current),
        _ => Err(StorageProblem::TooRecent),
    }
}

pub fn number(database: &Connection, query: &str) -> Result<i64> {
    Ok(database.query_row(query, [], |row| row.get(0))?)
}

pub fn is_sound(database: &Connection) -> rusqlite::Result<bool> {
    let answer: String = database.query_row("PRAGMA quick_check(1)", [], |row| row.get(0))?;
    Ok(answer == "ok")
}

/// Makes the tables of a file that holds nothing.
pub fn start(database: &Connection) -> Result<()> {
    // Has to come before the first table, or a deletion gives no room back to
    // the disk.
    database.execute_batch("PRAGMA auto_vacuum = INCREMENTAL")?;
    Ok(database.execute_batch(&format!("BEGIN IMMEDIATE; {TABLES} COMMIT"))?)
}

/// `cards` without the hidden ones, with the columns that every version has. The
/// interface reads a file of 0.1.0 as it is: the daemon alone changes it.
pub fn look(database: &Connection, age: Age) -> Result<()> {
    let seen = match age {
        Age::First => "SELECT *, 0 AS taken, NULL AS page FROM cards",
        _ => "SELECT * FROM cards WHERE hidden_at IS NULL",
    };
    Ok(database.execute_batch(&format!("CREATE TEMP VIEW seen AS {seen}"))?)
}

/// Brings the file of an older version to this one. A copy of it stands beside
/// it until the new one has been checked.
pub fn migrate(file: &Path) -> Result<()> {
    let database = connect(file)?;
    let copy = file.with_extension("db.before-2");
    // Left by a change that was stopped. SQLite has undone it or ended it.
    remove(&copy)?;
    if age(&database)? != Age::First {
        return Ok(());
    }

    let count = "SELECT COUNT(*) FROM cards";
    let before = number(&database, count)?;
    // Without room for the copy, the change is still all or nothing.
    let kept = keep(&database, &copy)
        .inspect_err(|problem| tracing::warn!("no copy before the change: {problem:?}"))
        .is_ok();
    let change = || -> Result<()> {
        let done = database.execute_batch(&format!("BEGIN IMMEDIATE; {FROM_1} COMMIT"));
        Ok(done.inspect_err(|_| {
            let _ = database.execute_batch("ROLLBACK");
        })?)
    };
    change().or_else(|problem| match problem {
        // The file does not grow, but its journal needs room.
        StorageProblem::DiskFull => {
            database.execute_batch("PRAGMA journal_mode = MEMORY")?;
            change()
        }
        problem => Err(problem),
    })?;
    let is_whole = is_sound(&database)? && number(&database, count)? == before;
    drop(database);
    if kept && !is_whole {
        fs::rename(&copy, file)?;
        return Err(StorageProblem::Other(
            "the history of 0.1.0 could not be changed".into(),
        ));
    }
    tracing::info!("{before} cards of 0.1.0 were taken over");
    remove(&copy)?;
    Ok(())
}

fn keep(database: &Connection, copy: &Path) -> Result<()> {
    create_private_file(copy)?;
    let copy = copy.to_string_lossy();
    database.execute("VACUUM INTO ?1", [copy.as_ref()])?;
    Ok(())
}

/// Leaves nothing of a file that holds copies.
pub fn remove(file: &Path) -> io::Result<()> {
    match empty(file).and_then(|()| fs::remove_file(file)) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        done => done,
    }
}
