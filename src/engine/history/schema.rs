//! The tables of a database file, and how the file of an older version becomes
//! one of this version.

use super::shelf::connect;
use super::{Result, StorageProblem};
use crate::engine::places::create_private_file;
use rusqlite::Connection;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

/// `PRAGMA user_version` of the tables below. 1 is the one of Tachy 0.1.0.
const VERSION: i64 = 3;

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
    page TEXT,
    name TEXT,
    place INTEGER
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
";

/// A column of `cards` that came later than Tachy 0.1.0.
struct Later {
    /// The version that added it.
    since: i64,
    name: &'static str,
    kind: &'static str,
    /// What it holds for the cards of an older file.
    default: &'static str,
}

const LATER: [Later; 5] = [
    Later {
        since: 2,
        name: "hidden_at",
        kind: "INTEGER",
        default: "NULL",
    },
    Later {
        since: 2,
        name: "taken",
        kind: "INTEGER NOT NULL DEFAULT 0",
        default: "0",
    },
    Later {
        since: 2,
        name: "page",
        kind: "TEXT",
        default: "NULL",
    },
    Later {
        since: 3,
        name: "name",
        kind: "TEXT",
        default: "NULL",
    },
    Later {
        since: 3,
        name: "place",
        kind: "INTEGER",
        default: "NULL",
    },
];

/// How far a file has come.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Age {
    /// It holds nothing yet.
    New,
    /// The version that made its tables, this one at most.
    Of(i64),
}

impl Age {
    pub const CURRENT: Self = Self::Of(VERSION);

    /// Every column of `cards` in the order of the tables above, with what stands
    /// for those that this file does not have.
    pub fn columns(self) -> String {
        let has = |later: &Later| matches!(self, Self::Of(version) if version >= later.since);
        let later = LATER.iter().map(|later| {
            if has(later) {
                later.name.to_string()
            } else {
                format!("{} AS {}", later.default, later.name)
            }
        });
        let first = ["id", "rank", "copied_at", "bytes", "source", "face"].map(str::to_string);
        first
            .into_iter()
            .chain(later)
            .collect::<Vec<_>>()
            .join(", ")
    }
}

pub fn age(database: &Connection) -> Result<Age> {
    match number(database, "PRAGMA user_version")? {
        0 => Ok(Age::New),
        version @ 1..=VERSION => Ok(Age::Of(version)),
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

/// The same for a file that is not open.
pub fn is_whole(file: &Path) -> bool {
    connect(file)
        .and_then(|database| is_sound(&database))
        .unwrap_or(false)
}

/// Makes the tables of a file that holds nothing.
pub fn start(database: &Connection) -> Result<()> {
    // Has to come before the first table, or a deletion gives no room back to
    // the disk.
    database.execute_batch("PRAGMA auto_vacuum = INCREMENTAL")?;
    Ok(database.execute_batch(&format!(
        "BEGIN IMMEDIATE; {TABLES} PRAGMA user_version = {VERSION}; COMMIT"
    ))?)
}

/// `cards` without the hidden ones, with every column. The interface reads a file
/// of an older version as it is: the daemon alone changes it.
pub fn look(database: &Connection, age: Age) -> Result<()> {
    let columns = age.columns();
    Ok(database.execute_batch(&format!(
        "CREATE TEMP VIEW seen AS
         SELECT * FROM (SELECT {columns} FROM cards) WHERE hidden_at IS NULL"
    ))?)
}

/// Brings the file of an older version to this one. A copy of it stands beside
/// it until the new one has been checked.
pub fn migrate(file: &Path) -> Result<()> {
    let database = connect(file)?;
    let copy = file.with_extension(format!("db.before-{VERSION}"));
    // Left by a change that was stopped. SQLite has undone it or ended it.
    remove(&copy)?;
    let first = match age(&database)? {
        Age::Of(version) if version < VERSION => version,
        _ => return Ok(()),
    };
    let added = LATER.iter().filter(|later| later.since > first);
    let added: String = added
        .map(|later| {
            format!(
                "ALTER TABLE cards ADD COLUMN {} {};",
                later.name, later.kind
            )
        })
        .collect();
    let steps = format!("BEGIN IMMEDIATE; {added} PRAGMA user_version = {VERSION}; COMMIT");

    let count = "SELECT COUNT(*) FROM cards";
    let before = number(&database, count)?;
    // Without room for the copy, the change is still all or nothing.
    let kept = keep(&database, &copy)
        .inspect_err(|problem| tracing::warn!("no copy before the change: {problem:?}"))
        .is_ok();
    let change = || -> Result<()> {
        let done = database.execute_batch(&steps);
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
            "the history of an older version could not be changed".into(),
        ));
    }
    tracing::info!("{before} cards of version {first} were taken over");
    remove(&copy)?;
    Ok(())
}

/// Writes everything in another file.
pub fn keep(database: &Connection, copy: &Path) -> Result<()> {
    create_private_file(copy)?;
    let copy = copy.to_string_lossy();
    database.execute("VACUUM INTO ?1", [copy.as_ref()])?;
    Ok(())
}

/// Of a file that is being erased. Nobody opens it any more.
const ERASING: &str = ".erasing";

/// Leaves nothing of a file that holds copies, nor of its journal. The file takes
/// another name first, or a sudden stop would leave one half full of zeros where
/// the history is looked for. [`finish_erasing`] does the rest then.
pub fn remove(file: &Path) -> io::Result<()> {
    for file in [file, &beside(file, "-journal")] {
        let erasing = beside(file, ERASING);
        erase(&erasing)?;
        match fs::rename(file, &erasing) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            renamed => renamed.and_then(|()| erase(&erasing))?,
        }
    }
    Ok(())
}

/// Erases what a daemon that was stopped left in this folder.
pub fn finish_erasing(folder: &Path) {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let is_left = |file: &PathBuf| file.to_string_lossy().ends_with(ERASING);
    for file in entries.map(|entry| entry.path()).filter(is_left) {
        if let Err(error) = erase(&file) {
            tracing::error!("an erased history is still there: {error}");
        }
    }
}

fn beside(file: &Path, end: &str) -> PathBuf {
    let mut name = file.as_os_str().to_os_string();
    name.push(end);
    name.into()
}

fn erase(file: &Path) -> io::Result<()> {
    let old = fs::File::options().write(true).open(file);
    match old
        .and_then(|old| empty(&old))
        .and_then(|()| fs::remove_file(file))
    {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        done => done,
    }
}

/// Writes zeros over the file, then leaves nothing in it.
pub fn empty(mut file: &fs::File) -> io::Result<()> {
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
