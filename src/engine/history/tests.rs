mod keeping;

use super::*;
use crate::engine::card::Source;
use crate::engine::files::FileList;
use crate::engine::page::Page;
use crate::engine::picture::tests::png;
use crate::engine::search::Query;
use crate::engine::settings::{Lives, Settings};
use std::path::PathBuf;
use tempfile::TempDir;

fn same(seconds: i64) -> Lives {
    Lives {
        texts: seconds,
        pictures: seconds,
        files: seconds,
    }
}

struct Bench {
    folder: TempDir,
    places: Places,
    history: History,
    limits: Limits,
}

impl Bench {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let places = Places::new(folder.path().join("data"), None);
        Self {
            history: History::open(&places, Home::Disk).unwrap(),
            limits: Settings::default().limits(),
            places,
            folder,
        }
    }

    fn add(&mut self, draft: &Draft) -> CardId {
        let arrival = self.history.arrival();
        self.history.add(draft, arrival, &self.limits).unwrap()
    }

    fn copy(&mut self, text: &str) -> CardId {
        self.add(&Draft::of_text(text.into()))
    }

    /// The daemon ends: two of them never have the files at once, and Windows
    /// deletes none that is open.
    fn close(&mut self) {
        let elsewhere = Places::new(self.folder.path().join("elsewhere"), None);
        self.history = History::open(&elsewhere, Home::Disk).unwrap();
    }

    /// The daemon stops and starts again.
    fn restart(&mut self) {
        self.close();
        self.history = History::open(&self.places, Home::Disk).unwrap();
    }

    /// Deletes a card for good. `false` when it is not there.
    fn erase(&mut self, card: CardId) -> bool {
        let is_there = self.history.hide(card, now()).unwrap();
        self.history.erase_hidden().unwrap();
        is_there
    }

    fn texts(&self) -> Vec<String> {
        let cards = self.history.cards().unwrap();
        cards.iter().map(|card| self.text(card.id)).collect()
    }

    fn text(&self, card: CardId) -> String {
        match self.history.content(card).unwrap() {
            Some(Content::Text(text)) => String::from_utf8(text).unwrap(),
            other => panic!("not a text: {other:?}"),
        }
    }

    fn files(&self) -> Vec<PathBuf> {
        let mut files = Vec::new();
        let mut folders = vec![self.folder.path().join("data")];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    files.push(path);
                }
            }
        }
        files
    }

    fn is_on_the_disk(&self, bytes: &[u8]) -> bool {
        self.files().iter().any(|file| {
            let content = fs::read(file).unwrap();
            content.windows(bytes.len()).any(|part| part == bytes)
        })
    }
}

#[test]
fn cards_come_back_as_they_were_copied() {
    let mut bench = Bench::new();
    let text = b"  spaces \r\n\0 and \xff bytes\n".to_vec();
    let first = bench.add(&Draft {
        source: Some(Source {
            name: "Ghostty".into(),
            class: "com.mitchellh.ghostty".into(),
        }),
        ..Draft::of_text(text.clone())
    });
    let files = FileList::from_gnome(b"cut\nfile:///home/ada/%FF%20b\nfile:///c");
    let second = bench.add(&Draft::of_files(files.clone()));
    let bytes = png(600, 400, [1, 2, 3, 255]);
    let third = bench.add(&Draft::of_picture(
        "image/png".into(),
        bytes.clone(),
        Some("a.png".into()),
    ));
    bench.restart();

    let history = &bench.history;
    let cards = history.cards().unwrap();
    assert_eq!(
        cards.iter().map(|card| card.id).collect::<Vec<_>>(),
        [third, second, first]
    );
    assert_eq!(
        cards[0].face,
        Face::Picture {
            name: Some("a.png".into()),
            size: Some((600, 400))
        }
    );
    assert_eq!(cards[2].source.as_ref().unwrap().name, "Ghostty");
    assert_eq!(history.content(first).unwrap(), Some(Content::Text(text)));
    assert_eq!(
        history.content(second).unwrap(),
        Some(Content::Files(files))
    );
    assert_eq!(
        history.content(third).unwrap(),
        Some(Content::Picture {
            mime_type: "image/png".into(),
            bytes
        })
    );
    assert!(history.thumbnail(third).unwrap().is_some());
    assert_eq!(history.thumbnail(first).unwrap(), None);
    assert_eq!(
        history.space().unwrap().history,
        cards.iter().map(|card| card.bytes).sum::<u64>()
    );
}

#[test]
fn the_same_copy_goes_to_the_front_and_keeps_its_pin() {
    let mut bench = Bench::new();
    let first = bench.copy("one");
    bench.copy("two");
    bench.copy("one\n");
    assert_eq!(bench.copy("one"), first);
    assert_eq!(bench.texts(), ["one", "one\n", "two"]);

    assert!(bench.history.pin(&[first]).unwrap());
    bench.copy("three");
    assert_eq!(bench.texts(), ["three", "one", "one\n", "two"]);
    assert_eq!(bench.copy("one"), first);
    let cards = bench.history.cards().unwrap();
    assert_eq!(cards.len(), 4);
    assert!(cards[0].id == first && cards[0].pinned);
    // The bytes of a picture and of a text can be equal.
    bench.add(&Draft::of_picture("image/png".into(), b"two".into(), None));
    assert_eq!(bench.history.cards().unwrap().len(), 5);
}

#[test]
fn a_copy_that_took_time_to_read_keeps_its_place() {
    let mut bench = Bench::new();
    let slow = bench.history.arrival();
    bench.copy("quick");
    let draft = Draft::of_text("slow".into());
    bench.history.add(&draft, slow, &bench.limits).unwrap();
    assert_eq!(bench.texts(), ["quick", "slow"]);

    // An old copy that ends late does not send its card back.
    let late = bench.history.arrival();
    bench.copy("slow");
    bench.copy("last");
    bench.copy("slow");
    bench.history.add(&draft, late, &bench.limits).unwrap();
    assert_eq!(bench.texts(), ["slow", "last", "quick"]);
}

#[test]
fn the_limits_take_the_oldest_and_leave_the_pins() {
    let mut bench = Bench::new();
    bench.limits.items = 3;
    let pinned = bench.copy("pinned");
    bench.history.pin(&[pinned]).unwrap();
    for text in ["1", "2", "3", "4", "5"] {
        bench.copy(text);
    }
    assert_eq!(bench.texts(), ["5", "4", "3", "pinned"]);

    bench.limits.items = 100;
    bench.limits.total_bytes = 10;
    bench.copy("123456");
    assert_eq!(bench.texts(), ["123456", "5", "4", "3", "pinned"]);
    bench.copy("abcdef");
    assert_eq!(bench.texts(), ["abcdef", "pinned"]);
    bench.copy("larger than all of it");
    assert_eq!(bench.texts(), ["larger than all of it", "pinned"]);
}

#[test]
fn a_card_goes_when_its_time_is_over() {
    let mut bench = Bench::new();
    let pinned = bench.copy("pinned");
    bench.history.pin(&[pinned]).unwrap();
    let old = bench.copy("old");
    let start = bench.history.cards().unwrap()[0].copied_at;
    let limits = bench.limits;
    let expiry = bench.history.next_expiry(&limits).unwrap().unwrap();
    assert_eq!(expiry, start + 24 * 3600);

    bench.history.clean(&limits, expiry - 1).unwrap();
    assert_eq!(bench.texts(), ["old", "pinned"]);
    bench.history.clean(&limits, expiry).unwrap();
    assert_eq!(bench.texts(), ["pinned"]);
    assert_eq!(bench.history.next_expiry(&limits).unwrap(), None);
    assert!(!bench.history.has(old).unwrap());

    // The clock was a year ahead when this one was copied.
    bench.copy("future");
    let year = 365 * 24 * 3600;
    bench.history.clean(&limits, start - year).unwrap();
    let expiry = bench.history.next_expiry(&limits).unwrap();
    assert_eq!(expiry, Some(start - year + limits.lives.longest()));
}

#[test]
fn a_card_unpinned_after_a_long_time_does_not_vanish_at_once() {
    let mut bench = Bench::new();
    let arrival = Arrival {
        at: now() - 40 * 24 * 3600,
        ..bench.history.arrival()
    };
    let draft = Draft::of_picture("image/png".into(), png(500, 500, [9; 4]), None);
    let long = Limits {
        lives: same(i64::MAX / 4),
        ..bench.limits
    };
    let card = bench.history.add(&draft, arrival, &long).unwrap();
    assert!(bench.history.pin(&[card]).unwrap());
    let last = bench.copy("last");
    assert!(bench.history.pin(&[card]).unwrap(), "twice is not an error");
    let content = bench.history.content(card).unwrap();
    assert_eq!(content.as_ref(), Some(&draft.content));
    assert!(bench.history.unpin(card).unwrap());
    bench.history.clean(&bench.limits.clone(), now()).unwrap();

    let cards = bench.history.cards().unwrap();
    assert_eq!(
        cards.iter().map(|card| card.id).collect::<Vec<_>>(),
        [last, card]
    );
    assert_eq!(bench.history.content(card).unwrap(), content);
    assert_eq!(bench.history.thumbnail(card).unwrap(), draft.thumbnail);
    assert!(!bench.history.pin(&[CardId(12)]).unwrap());
    assert!(!bench.history.unpin(CardId(12)).unwrap());
}

#[test]
fn clearing_leaves_the_pins() {
    let mut bench = Bench::new();
    let pinned = bench.copy("pinned");
    bench.history.pin(&[pinned]).unwrap();
    let gone = bench.copy("gone");
    bench.history.clear().unwrap();
    assert_eq!(bench.texts(), ["pinned"]);
    assert!(!bench.erase(gone));
    assert!(bench.erase(pinned));
    assert!(bench.texts().is_empty());

    bench.restart();
    assert_ne!(bench.copy("new"), pinned, "a number is never used twice");
}

#[test]
fn a_reader_goes_on_after_a_clearing() {
    let mut bench = Bench::new();
    let count = |bench: &Bench| {
        let cards = History::look(&bench.places, History::cards);
        cards.unwrap().unwrap().len()
    };
    bench.copy("gone");
    assert_eq!(count(&bench), 1);
    bench.history.clear().unwrap();
    assert_eq!(count(&bench), 0);
    bench.copy("new");
    assert_eq!(count(&bench), 1);
}

/// Windows renames no file that is open.
#[cfg(unix)]
#[test]
fn a_reader_that_was_there_before_a_clearing_reads_again() {
    let mut bench = Bench::new();
    bench.copy("gone");
    let reader = History::read(&bench.places).unwrap().unwrap();
    assert_eq!(reader.cards().unwrap().len(), 1);
    bench.history.clear().unwrap();
    assert_eq!(reader.cards(), Err(StorageProblem::Lost));
}

/// The hand reads while the daemon erases: it waits for the new file. Windows
/// removes no file that someone reads.
#[cfg(unix)]
#[test]
fn a_reader_that_comes_during_a_clearing_waits_for_its_end() {
    let mut bench = Bench::new();
    let places = bench.places.clone();
    let is_over = std::sync::atomic::AtomicBool::new(false);
    let read = || {
        while !is_over.load(std::sync::atomic::Ordering::Relaxed) {
            History::look(&places, History::cards).unwrap();
        }
    };
    std::thread::scope(|scope| {
        let readers = [scope.spawn(read), scope.spawn(read), scope.spawn(read)];
        // Between the old file and the new one there is a moment without any.
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(3) {
            let begun = Instant::now();
            bench.copy("a text");
            bench.history.forget(None, false).unwrap();
            // Without a pause, nobody would find a moment to read. A slow disk makes
            // the reader slow too.
            thread::sleep(begun.elapsed().max(Duration::from_millis(10)));
        }
        is_over.store(true, std::sync::atomic::Ordering::Relaxed);
        for reader in readers {
            reader.join().unwrap();
        }
    });
}

#[test]
fn a_pin_that_could_not_end_can_be_done_again() {
    let mut bench = Bench::new();
    let card = bench.copy("twice");
    // The two halves of a pin, without the end of it.
    fs::copy(bench.places.history(), bench.places.pins()).unwrap();
    bench.history.pins = Shelf::open(&bench.places.pins()).unwrap().unwrap();
    assert!(bench.history.pin(&[card]).unwrap());
    let cards = bench.history.cards().unwrap();
    assert_eq!(cards.len(), 1);
    assert!(cards[0].pinned);
    assert_eq!(bench.texts(), ["twice"]);
}

#[test]
fn files_that_hold_nothing_yet_are_no_error() {
    let folder = tempfile::tempdir().unwrap();
    let places = Places::new(folder.path().join("data"), None);
    for file in [places.history(), places.pins()] {
        create_private_folder_of(&file).unwrap();
        fs::write(file, "").unwrap();
    }
    assert!(History::read(&places).unwrap().is_none());
}

/// Windows does not delete a file that is open.
#[cfg(unix)]
#[test]
fn a_history_whose_folder_was_deleted_starts_again() {
    let mut bench = Bench::new();
    let pinned = bench.copy("pinned");
    bench.history.pin(&[pinned]).unwrap();
    bench.copy("before");
    fs::remove_dir_all(bench.places.history().parent().unwrap()).unwrap();

    let draft = Draft::of_text("after".into());
    let arrival = bench.history.arrival();
    let limits = bench.limits;
    let added = bench.history.add(&draft, arrival, &limits);
    assert_eq!(added, Err(StorageProblem::Lost));
    bench.history.mend(&bench.places).unwrap();
    bench.history.add(&draft, arrival, &limits).unwrap();
    assert_eq!(bench.texts(), ["after", "pinned"]);
    let read = History::read(&bench.places).unwrap().unwrap();
    assert_eq!(read.cards().unwrap().len(), 2);
}

#[test]
fn nothing_deleted_can_be_found_in_the_files() {
    let mut bench = Bench::new();
    let sample = b"Xq7-unusual-marker";
    let long = [&sample[..], &[b'.'; 100_000], sample].concat();
    let card = bench.add(&Draft::of_text(long.clone()));
    let kept = bench.copy("kept");
    assert!(bench.is_on_the_disk(sample));
    let size = fs::metadata(bench.places.history()).unwrap().len();

    bench.history.pin(&[card]).unwrap();
    assert!(
        !fs::read(bench.places.history())
            .unwrap()
            .windows(sample.len())
            .any(|part| part == sample),
        "a pinned card leaves the history file"
    );
    let shrunk = fs::metadata(bench.places.history()).unwrap().len();
    assert!(shrunk + 90_000 < size, "{shrunk} of {size} bytes are left");

    bench.erase(card);
    assert!(!bench.is_on_the_disk(sample));
    bench.add(&Draft::of_text(long));
    bench.history.clear().unwrap();
    assert!(!bench.is_on_the_disk(sample));
    assert!(!bench.history.has(kept).unwrap());
}

#[test]
fn backups_are_told_to_skip_the_history_and_not_the_pins() {
    let bench = Bench::new();
    let tag = bench.places.history().with_file_name("CACHEDIR.TAG");
    let tag = fs::read(tag).unwrap();
    // The 43 bytes that restic, borg and tar compare.
    assert_eq!(&tag[..43], b"Signature: 8a477f597d28d172789f06886806bc55");
    let history = bench.places.history();
    assert!(!bench.places.pins().starts_with(history.parent().unwrap()));
}

#[cfg(unix)]
#[test]
fn nobody_else_can_read_the_files() {
    use std::os::unix::fs::PermissionsExt;
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    let mut bench = Bench::new();
    // Someone, or a backup, gave them other rights.
    for file in [bench.places.history(), bench.places.pins()] {
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
        fs::set_permissions(file.parent().unwrap(), fs::Permissions::from_mode(0o755)).unwrap();
    }
    bench.restart();
    let card = bench.copy("a");
    bench.history.pin(&[card]).unwrap();
    bench.copy("b");

    for file in bench.files() {
        if file.file_name().unwrap() != "CACHEDIR.TAG" {
            assert_eq!(mode(&file), 0o600, "{}", file.display());
        }
        assert_eq!(mode(file.parent().unwrap()), 0o700);
    }
}

#[test]
fn a_stop_in_the_middle_of_a_pin_leaves_one_card() {
    let mut bench = Bench::new();
    let card = bench.copy("both");
    fs::copy(bench.places.history(), bench.places.pins()).unwrap();
    bench.restart();
    let cards = bench.history.cards().unwrap();
    assert_eq!(cards.len(), 1);
    assert!(cards[0].id == card && cards[0].pinned);
}

#[test]
fn a_damaged_file_does_not_stop_the_program() {
    let mut bench = Bench::new();
    let pinned = bench.copy("pinned");
    bench.history.pin(&[pinned]).unwrap();
    bench.copy("history");
    fs::write(bench.places.history(), "not a database at all").unwrap();
    bench.restart();
    assert_eq!(bench.texts(), ["pinned"], "the pins do not depend on it");
    bench.copy("again");

    let pins = bench.places.pins();
    let mut damaged = fs::read(&pins).unwrap();
    damaged.truncate(5000);
    fs::write(&pins, &damaged).unwrap();
    bench.restart();
    assert_eq!(bench.texts(), ["again"]);
    assert_eq!(
        fs::read(pins.with_extension("db.damaged")).unwrap(),
        damaged,
        "what can still be saved of the pins is kept"
    );
    fs::write(&pins, "damaged again").unwrap();
    bench.restart();
    assert_eq!(
        fs::read(pins.with_extension("db.damaged")).unwrap(),
        damaged,
        "and the next damage does not replace it"
    );
    assert!(pins.with_extension("db.damaged-2").exists());
}

#[test]
fn a_history_of_a_later_version_is_left_alone() {
    let mut bench = Bench::new();
    bench.copy("later");
    bench.history.recent.pretend("PRAGMA user_version = 99");
    let before = fs::read(bench.places.history()).unwrap();

    assert!(matches!(
        History::open(&bench.places, Home::Disk),
        Err(StorageProblem::TooRecent)
    ));
    assert!(matches!(
        History::read(&bench.places),
        Err(StorageProblem::TooRecent)
    ));
    assert_eq!(fs::read(bench.places.history()).unwrap(), before);
}

#[test]
fn a_full_disk_refuses_the_copy_and_keeps_the_others() {
    let mut bench = Bench::new();
    bench.copy("before");
    bench.history.recent.pretend("PRAGMA max_page_count = 20");
    let arrival = bench.history.arrival();
    let large = Draft::of_text(vec![b'x'; 200_000]);
    assert_eq!(
        bench.history.add(&large, arrival, &bench.limits),
        Err(StorageProblem::DiskFull)
    );
    assert_eq!(bench.texts(), ["before"]);
    bench.copy("after");
    assert_eq!(bench.texts(), ["after", "before"]);
}

#[test]
fn the_interface_reads_while_the_daemon_writes() {
    let folder = tempfile::tempdir().unwrap();
    let nowhere = Places::new(folder.path().join("nothing"), None);
    assert!(History::read(&nowhere).unwrap().is_none());
    assert!(!folder.path().join("nothing").exists());

    let mut bench = Bench::new();
    let reader = History::read(&bench.places).unwrap().unwrap();
    let card = bench.copy("one");
    assert_eq!(reader.cards().unwrap().len(), 1);
    bench.erase(card);
    assert_eq!(reader.cards().unwrap().len(), 0);
}

#[test]
fn the_search_looks_at_everything_that_names_a_card() {
    let mut bench = Bench::new();
    let text = bench.copy("Une forêt\nde bouleaux");
    let link = bench.copy("https://example.org/a?page=needle");
    let files = bench.add(&Draft::of_files(FileList::from_uri_list(
        b"file:///home/ada/a.txt\nfile:///home/ada/%C3%A9t%C3%A9.png",
    )));
    let picture = bench.add(&Draft {
        source: Some(Source {
            name: "Firefox".into(),
            class: "firefox".into(),
        }),
        page: Some(Page {
            address: Some("https://ada.example/".into()),
            title: Some("Gallery".into()),
        }),
        ..Draft::of_picture(
            "image/png".into(),
            png(2, 2, [0; 4]),
            Some("capture.png".into()),
        )
    });
    bench.history.pin(&[text]).unwrap();

    let index = bench.history.index().unwrap();
    let find = |typed| {
        let query = Query::read(typed);
        let cards = [picture, files, link, text].into_iter();
        cards
            .filter(|card| index.has(*card, &query))
            .collect::<Vec<_>>()
    };
    assert_eq!(find("bouleaux foret"), [text]);
    assert_eq!(find("needle"), [link]);
    assert_eq!(find("ete"), [files]);
    assert_eq!(find("home"), [], "the folders are not searched");
    assert_eq!(find("firefox capt"), [picture]);
    assert_eq!(find("gallery"), [picture], "the words of the page");
    assert_eq!(find("ada.example"), [picture], "and its address");
    assert_eq!(find(".png"), [picture, files]);
    assert_eq!(find("").len(), 4);
}

#[test]
fn the_number_of_cards_over_new_limits_is_the_number_that_goes() {
    let mut bench = Bench::new();
    for letter in ["a", "b", "c", "d", "e", "f"] {
        bench.copy(&letter.repeat(100_000));
    }
    let pinned = bench.copy("kept");
    bench.history.pin(&[pinned]).unwrap();
    let later = now() + 3 * 3600;
    let mut limits = bench.limits;
    for change in [
        |limits: &mut Limits| limits.items = 5,
        |limits: &mut Limits| limits.total_bytes = 330_000,
        |limits: &mut Limits| limits.total_bytes = 1,
        |limits: &mut Limits| limits.lives = same(3600),
    ] {
        change(&mut limits);
        let cards = bench.history.cards().unwrap();
        let loose: Vec<&Card> = cards.iter().filter(|card| !card.pinned).collect();
        let expected = over(&loose, &limits, later);
        assert!(expected > 0);
        bench.history.clean(&limits, later).unwrap();
        let left = bench.history.cards().unwrap().len();
        assert_eq!(cards.len() - left, expected, "{limits:?}");
    }
    assert_eq!(bench.texts(), ["kept"]);
}

/// The tables of Tachy 0.1.0, word for word.
const OF_0_1_0: &str = "
PRAGMA auto_vacuum = INCREMENTAL;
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

/// Writes a file as 0.1.0 did, with one text for each word.
fn file_of_0_1_0(file: &Path, first: i64, words: &[&str]) {
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let database = rusqlite::Connection::open(file).unwrap();
    database.execute_batch(OF_0_1_0).unwrap();
    for (place, word) in words.iter().enumerate() {
        let id = first + place as i64;
        let face = format!(r#"{{"kind":"text","start":"{word}","lines":1,"cut":false}}"#);
        let source = r#"{"name":"Ghostty","class":"com.mitchellh.ghostty"}"#;
        database
            .execute(
                "INSERT INTO cards VALUES (?1, ?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![id, now(), word.len() as i64, source, face],
            )
            .unwrap();
        database
            .execute(
                "INSERT INTO contents VALUES (?1, ?2, ?3)",
                rusqlite::params![id, TEXT, word.as_bytes()],
            )
            .unwrap();
    }
}

fn version(file: &Path) -> i64 {
    let database = rusqlite::Connection::open(file).unwrap();
    database
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .unwrap()
}

#[test]
fn a_search_reads_long_texts_to_their_end_or_says_that_it_did_not() {
    let mut bench = Bench::new();
    let long = |megabytes: usize, end: &str| ".".repeat(megabytes * 1_000_000) + end;
    let first = bench.copy(&long(11, "oldest"));
    let second = bench.copy(&long(1, "newest"));
    let has = |bench: &Bench, card, word| {
        let index = bench.history.index().unwrap();
        (index.has(card, &Query::read(word)), index.has_unread_ends())
    };
    assert_eq!(has(&bench, first, "oldest"), (true, false));
    assert_eq!(has(&bench, second, "newest"), (true, false));

    let third = bench.copy(&long(11, "last"));
    assert_eq!(has(&bench, third, "last"), (true, true));
    assert_eq!(has(&bench, first, "oldest"), (false, true));
}

#[test]
fn a_user_of_0_1_0_keeps_every_card() {
    let folder = tempfile::tempdir().unwrap();
    let places = Places::new(folder.path().join("data"), None);
    let (history, pins) = (places.history(), places.pins());
    file_of_0_1_0(&history, 1, &["old", "older"]);
    file_of_0_1_0(&pins, 10, &["pinned"]);

    // The interface can open before the daemon does. It changes nothing.
    let read = History::read(&places).unwrap().unwrap();
    let before = read.cards().unwrap();
    assert_eq!(before.len(), 3);
    let (index, older) = (read.index().unwrap(), Query::read("older"));
    let found = before.iter().filter(|card| index.has(card.id, &older));
    assert_eq!(found.count(), 1);
    assert_eq!(version(&history), 1);

    for _ in 0..2 {
        let mut opened = History::open(&places, Home::Disk).unwrap();
        assert_eq!((version(&history), version(&pins)), (3, 3));
        assert_eq!(opened.cards().unwrap(), before);
        let old = before.iter().find(|card| !card.pinned).unwrap().id;
        let text = Some(Content::Text(b"older".to_vec()));
        assert_eq!(opened.content(old).unwrap(), text);
        // What is new works on it.
        assert!(opened.take_back(old, now()).unwrap());
        assert!(opened.show(old).unwrap());
    }
    for file in [&history, &pins] {
        let copy = file.with_extension("db.before-3");
        assert!(!copy.exists(), "no second copy of the cards stays");
    }
}

#[test]
fn a_change_of_version_that_was_stopped_is_done_again() {
    let folder = tempfile::tempdir().unwrap();
    let places = Places::new(folder.path().join("data"), None);
    file_of_0_1_0(&places.history(), 1, &["old"]);
    file_of_0_1_0(&places.pins(), 10, &["pinned"]);
    // Stopped after half of the copy was written.
    let copy = places.history().with_extension("db.before-3");
    fs::write(&copy, "half").unwrap();
    let opened = History::open(&places, Home::Disk).unwrap();
    assert_eq!(opened.cards().unwrap().len(), 2);
    assert!(!copy.exists());
}

#[test]
fn the_cards_of_a_damaged_file_are_saved_as_far_as_they_can_be() {
    let mut bench = Bench::new();
    let texts: Vec<_> = (0..60)
        .map(|number| format!("{number} ").repeat(1500))
        .collect();
    for text in &texts {
        bench.copy(text);
    }
    let size = fs::metadata(bench.places.history()).unwrap().len() as usize;
    let mut bytes = fs::read(bench.places.history()).unwrap();
    // A few pages in the middle.
    bytes[size / 2..size / 2 + 12_000].fill(0xa5);
    fs::write(bench.places.history(), &bytes).unwrap();
    bench.restart();

    let saved = bench.history.rescued().unwrap();
    let cards = bench.history.cards().unwrap();
    assert_eq!(cards.len(), saved);
    assert!((30..60).contains(&saved), "{saved} of 60 cards");
    for card in &cards {
        assert!(bench.history.content(card.id).unwrap().is_some());
    }
    bench.history.forget_damage();
    assert_eq!(bench.history.rescued(), None);

    // The file itself lives as long as its cards would have.
    let aside = bench.places.history().with_extension("db.damaged");
    assert_eq!(fs::read(&aside).unwrap(), bytes);
    let soon = now() + bench.limits.lives.longest();
    let limits = bench.limits;
    bench.history.clean(&limits, soon - 60).unwrap();
    assert!(aside.exists());
    assert!(bench.history.next_expiry(&limits).unwrap().unwrap() <= soon);
    bench.history.clean(&limits, soon + 60).unwrap();
    assert!(!aside.exists());
}

#[test]
fn clearing_takes_the_damaged_file_too() {
    let mut bench = Bench::new();
    bench.copy("Xq7-unusual-marker");
    let mut bytes = fs::read(bench.places.history()).unwrap();
    bytes[..40].fill(0);
    fs::write(bench.places.history(), bytes).unwrap();
    bench.restart();
    assert_eq!(bench.history.rescued(), Some(0));
    assert!(bench.is_on_the_disk(b"Xq7-unusual-marker"));
    bench.history.clear().unwrap();
    assert!(!bench.is_on_the_disk(b"Xq7-unusual-marker"));
}

#[test]
fn one_unreadable_card_hides_no_other() {
    let mut bench = Bench::new();
    bench.copy("good");
    let bad = bench.copy("bad");
    let odd = format!("UPDATE cards SET face = '{{' WHERE id = {}", bad.0);
    bench.history.recent.pretend(&odd);
    assert_eq!(bench.texts(), ["good"]);
}

/// A history in a session, whose folder is in memory.
fn in_a_session() -> Bench {
    let mut bench = Bench::new();
    let session = bench.folder.path().join("run");
    fs::create_dir(&session).unwrap();
    bench.places = Places::new(bench.folder.path().join("data"), Some(session));
    bench.restart();
    bench
}

#[test]
fn a_copy_that_the_disk_refuses_stays_in_memory_until_there_is_room() {
    let mut bench = in_a_session();
    bench.copy("before");
    let full = "PRAGMA max_page_count = 20";
    bench.history.recent.pretend(full);
    let large = Draft::of_text(vec![b'x'; 200_000]);
    let card = bench.add(&large);
    assert_eq!(bench.history.refused(), Some(&StorageProblem::DiskFull));
    let unsaved = bench.places.unsaved().unwrap();
    assert!(unsaved.exists());

    // The interface shows it like any other, and it can be taken.
    let read = History::read(&bench.places).unwrap().unwrap();
    let cards = read.cards().unwrap();
    assert_eq!((cards.len(), cards[0].id), (2, card));
    assert!(read.content(card).unwrap().is_some());
    // Windows deletes no file that someone reads.
    drop(read);
    assert_eq!(bench.add(&large), card, "the same copy is the same card");
    bench.history.renew(card).unwrap();

    // Still no room, then some.
    bench.history.save();
    assert!(bench.history.refused().is_some());
    bench
        .history
        .recent
        .pretend("PRAGMA max_page_count = 100000");
    bench.history.save();
    assert_eq!(bench.history.refused(), None);
    assert!(!unsaved.exists());
    let cards = bench.history.cards().unwrap();
    assert_eq!((cards.len(), cards[0].id), (2, card));

    // The daemon ends while the disk is full: the next one finds it.
    bench.history.recent.pretend(full);
    let other = bench.add(&Draft::of_text(vec![b'y'; 200_000]));
    bench.restart();
    assert!(bench.history.recent.has(other).unwrap());
    assert!(!unsaved.exists());
}

#[test]
fn what_is_in_memory_can_be_deleted_and_cleared() {
    let mut bench = in_a_session();
    bench.history.recent.pretend("PRAGMA max_page_count = 20");
    let large = |letter: u8| Draft::of_text(vec![letter; 200_000]);
    let card = bench.add(&large(b'x'));
    assert!(bench.erase(card));
    assert!(bench.history.cards().unwrap().is_empty());
    bench.add(&large(b'y'));
    bench.history.clear().unwrap();
    assert!(!bench.places.unsaved().unwrap().exists());
    assert_eq!(bench.history.refused(), None);
}

#[test]
fn only_what_could_be_a_password_goes_when_its_program_takes_it_back() {
    let mut bench = Bench::new();
    let is_taken = |bench: &mut Bench, card, at| bench.history.take_back(card, at).unwrap();

    let two_lines = bench.copy("two\nlines");
    let long = bench.copy(&"a".repeat(1024));
    let files = bench.add(&Draft::of_files(FileList::from_uri_list(b"file:///a")));
    let used = bench.copy("used");
    bench.history.renew(used).unwrap();
    let pinned = bench.copy("pinned");
    bench.history.pin(&[pinned]).unwrap();
    let old = bench.copy("old");
    for (card, at) in [
        (two_lines, now()),
        (long, now()),
        (files, now()),
        (used, now()),
        (pinned, now()),
        (old, now() + RECENT),
    ] {
        assert!(!is_taken(&mut bench, card, at), "{card:?}");
    }
    assert_eq!(bench.history.cards().unwrap().len(), 6);

    let password = bench.copy("hunter2-marker\n");
    assert!(is_taken(&mut bench, password, now()));
    assert!(!bench.history.has(password).unwrap());
    assert_eq!(bench.history.content(password).unwrap(), None);
    assert_eq!(bench.history.cards().unwrap().len(), 6);
    // Its program copies it again: it is an ordinary copy.
    assert_eq!(bench.copy("hunter2-marker\n"), password);
    assert!(bench.history.has(password).unwrap());

    assert!(is_taken(&mut bench, password, now()));
    let limits = bench.limits;
    let due = bench.history.next_expiry(&limits).unwrap().unwrap();
    assert!((now()..=now() + HIDDEN).contains(&due), "{due}");
    bench.history.clean(&limits, now() + HIDDEN - 2).unwrap();
    assert!(bench.history.show(password).unwrap(), "not erased yet");
    assert!(is_taken(&mut bench, password, now()));
    bench.history.clean(&limits, now() + HIDDEN).unwrap();
    assert!(!bench.history.show(password).unwrap());
    assert!(!bench.is_on_the_disk(b"hunter2-marker"));
}

#[test]
fn a_daemon_that_starts_erases_what_was_hidden() {
    let mut bench = Bench::new();
    let card = bench.copy("hunter2-marker");
    bench.history.take_back(card, now()).unwrap();
    assert!(bench.is_on_the_disk(b"hunter2-marker"));
    bench.restart();
    assert!(!bench.is_on_the_disk(b"hunter2-marker"));
}

#[test]
fn pinned_cards_have_a_limit_of_their_own() {
    let mut bench = Bench::new();
    for number in 0..MOST_PINS {
        let card = bench.copy(&number.to_string());
        assert!(bench.history.pin(&[card]).unwrap());
    }
    let card = bench.copy("one more");
    assert_eq!(bench.history.pin(&[card]), Err(StorageProblem::PinsFull));
    assert!(bench.history.has(card).unwrap());
    let first = bench.history.cards().unwrap().last().unwrap().id;
    assert!(bench.history.pin(&[first]).unwrap(), "it is pinned already");
    bench.history.unpin(first).unwrap();
    assert!(bench.history.pin(&[card]).unwrap());

    // The room they take counts too.
    bench.history.unpin(card).unwrap();
    bench.history.pins.pretend(&format!(
        "UPDATE cards SET bytes = {} WHERE id = (SELECT MIN(id) FROM cards)",
        MOST_PINNED_BYTES - 10
    ));
    assert_eq!(bench.history.pin(&[card]), Err(StorageProblem::PinsFull));
}

#[test]
fn the_page_of_a_copy_lives_and_dies_with_its_card() {
    let mut bench = Bench::new();
    let page = Page {
        address: Some("https://example.org/a-page".into()),
        title: None,
    };
    let draft = Draft {
        page: Some(page.clone()),
        ..Draft::of_text("a word".into())
    };
    let card = bench.add(&draft);
    assert_eq!(bench.history.cards().unwrap()[0].page, Some(page.clone()));
    // Copied again from elsewhere: the last page known stays.
    bench.copy("a word");
    bench.history.pin(&[card]).unwrap();
    assert_eq!(bench.history.cards().unwrap()[0].page, Some(page));
    bench.erase(card);
    assert!(!bench.is_on_the_disk(b"a-page"));
}

#[test]
fn a_slow_copy_leaves_a_hidden_card_its_time() {
    let mut bench = Bench::new();
    // It began to arrive before the other one was hidden.
    let slow = Arrival {
        at: now() - 3,
        ..bench.history.arrival()
    };
    let password = bench.copy("hunter2");
    assert!(bench.history.take_back(password, now()).unwrap());
    let draft = Draft::of_text("slow".into());
    bench.history.add(&draft, slow, &bench.limits).unwrap();
    assert!(bench.history.show(password).unwrap());
}

#[test]
fn a_closed_history_is_cleared_to_its_last_file() {
    let folder = tempfile::tempdir().unwrap();
    let nowhere = Places::new(folder.path().join("nothing"), None);
    assert_eq!(History::forget_closed(&nowhere, None, false).unwrap(), 0);
    assert!(!folder.path().join("nothing").exists());

    let marker = b"Xq7-unusual-marker";
    for has_history in [true, false] {
        let mut bench = in_a_session();
        bench.history.recent.pretend("PRAGMA max_page_count = 20");
        bench.add(&Draft::of_text(marker.repeat(12_000)));
        let unsaved = bench.places.unsaved().unwrap();
        fs::write(unsaved.with_extension("damaged"), marker).unwrap();
        let history = bench.places.history();
        bench.close();
        fs::write(history.with_extension("db.damaged"), marker).unwrap();
        if !has_history {
            fs::remove_file(&history).unwrap();
        }
        History::forget_closed(&bench.places, None, false).unwrap();
        for file in [&unsaved, &unsaved.with_extension("damaged")] {
            assert!(!file.exists(), "{file:?}, {has_history}");
        }
        assert!(!bench.is_on_the_disk(marker));
    }
}

/// Or the daemon would try again without an end.
#[cfg(unix)]
#[test]
fn a_damaged_file_that_cannot_be_deleted_is_an_error() {
    use std::os::unix::fs::PermissionsExt;
    let mut bench = Bench::new();
    fs::write(bench.places.history(), "not a database at all").unwrap();
    bench.restart();
    let folder = bench.places.history();
    let folder = folder.parent().unwrap();
    let allow = |mode| fs::set_permissions(folder, fs::Permissions::from_mode(mode)).unwrap();
    allow(0o500);
    // Whoever may write everywhere cannot try this.
    let is_refused = fs::write(folder.join("probe"), "").is_err();
    let limits = bench.limits;
    let cleaned = bench
        .history
        .clean(&limits, now() + limits.lives.longest() + 1);
    allow(0o700);
    if is_refused {
        assert_eq!(cleaned, Err(StorageProblem::ReadOnly));
        let later = now() + limits.lives.longest() + 1;
        bench.history.clean(&limits, later).unwrap();
        assert_eq!(bench.history.next_expiry(&limits).unwrap(), None);
    }
}
