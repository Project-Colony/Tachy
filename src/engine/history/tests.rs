use super::*;
use crate::engine::card::Source;
use crate::engine::files::FileList;
use crate::engine::picture::tests::png;
use crate::engine::settings::Settings;
use std::path::PathBuf;
use tempfile::TempDir;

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
            history: History::open(&places).unwrap(),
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

    /// The daemon stops and starts again.
    fn restart(&mut self) {
        // Closed first: two daemons never have the files at once.
        let elsewhere = Places::new(self.folder.path().join("elsewhere"), None);
        self.history = History::open(&elsewhere).unwrap();
        self.history = History::open(&self.places).unwrap();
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

    assert!(bench.history.pin(first).unwrap());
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
    bench.history.pin(pinned).unwrap();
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
    bench.history.pin(pinned).unwrap();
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
    assert_eq!(expiry, Some(start - year + limits.seconds));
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
        seconds: i64::MAX / 4,
        ..bench.limits
    };
    let card = bench.history.add(&draft, arrival, &long).unwrap();
    assert!(bench.history.pin(card).unwrap());
    let last = bench.copy("last");
    assert!(bench.history.pin(card).unwrap(), "twice is not an error");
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
    assert!(!bench.history.pin(CardId(12)).unwrap());
    assert!(!bench.history.unpin(CardId(12)).unwrap());
}

#[test]
fn clearing_leaves_the_pins() {
    let mut bench = Bench::new();
    let pinned = bench.copy("pinned");
    bench.history.pin(pinned).unwrap();
    let gone = bench.copy("gone");
    bench.history.clear().unwrap();
    assert_eq!(bench.texts(), ["pinned"]);
    assert!(!bench.history.delete(gone).unwrap());
    assert!(bench.history.delete(pinned).unwrap());
    assert!(bench.texts().is_empty());

    bench.restart();
    assert_ne!(bench.copy("new"), pinned, "a number is never used twice");
}

#[test]
fn a_reader_goes_on_after_a_clearing() {
    let mut bench = Bench::new();
    bench.copy("gone");
    let reader = History::read(&bench.places).unwrap().unwrap();
    assert_eq!(reader.cards().unwrap().len(), 1);
    bench.history.clear().unwrap();
    assert!(reader.cards().unwrap().is_empty());
    bench.copy("new");
    assert_eq!(reader.cards().unwrap().len(), 1);
}

#[test]
fn a_pin_that_could_not_end_can_be_done_again() {
    let mut bench = Bench::new();
    let card = bench.copy("twice");
    // The two halves of a pin, without the end of it.
    fs::copy(bench.places.history(), bench.places.pins()).unwrap();
    bench.history.pins = Shelf::open(&bench.places.pins()).unwrap().unwrap();
    assert!(bench.history.pin(card).unwrap());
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
    bench.history.pin(pinned).unwrap();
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

    bench.history.pin(card).unwrap();
    assert!(
        !fs::read(bench.places.history())
            .unwrap()
            .windows(sample.len())
            .any(|part| part == sample),
        "a pinned card leaves the history file"
    );
    let shrunk = fs::metadata(bench.places.history()).unwrap().len();
    assert!(shrunk + 90_000 < size, "{shrunk} of {size} bytes are left");

    bench.history.delete(card).unwrap();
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
    bench.history.pin(card).unwrap();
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
    bench.history.pin(pinned).unwrap();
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
    bench.history.recent.pretend("user_version = 99");
    let before = fs::read(bench.places.history()).unwrap();

    assert!(matches!(
        History::open(&bench.places),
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
    bench.history.recent.pretend("max_page_count = 20");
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
    bench.history.delete(card).unwrap();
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
        ..Draft::of_picture(
            "image/png".into(),
            png(2, 2, [0; 4]),
            Some("capture.png".into()),
        )
    });
    bench.history.pin(text).unwrap();

    let index = bench.history.index().unwrap();
    assert_eq!(index.find("bouleaux foret"), [text]);
    assert_eq!(index.find("needle"), [link]);
    assert_eq!(index.find("ete"), [files]);
    assert_eq!(index.find("home"), [], "the folders are not searched");
    assert_eq!(index.find("firefox capt"), [picture]);
    assert_eq!(index.find(".png"), [picture, files]);
    assert_eq!(index.find("").len(), 4);
}

#[test]
fn the_number_of_cards_over_new_limits_is_the_number_that_goes() {
    let mut bench = Bench::new();
    for letter in ["a", "b", "c", "d", "e", "f"] {
        bench.copy(&letter.repeat(100_000));
    }
    let pinned = bench.copy("kept");
    bench.history.pin(pinned).unwrap();
    let later = now() + 3 * 3600;
    let mut limits = bench.limits;
    for change in [
        |limits: &mut Limits| limits.items = 5,
        |limits: &mut Limits| limits.total_bytes = 330_000,
        |limits: &mut Limits| limits.total_bytes = 1,
        |limits: &mut Limits| limits.seconds = 3600,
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
