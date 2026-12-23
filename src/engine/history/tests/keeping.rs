//! What stays, what goes and when: pinned cards and their order, names, deleted
//! cards that can come back, lives, the last minutes, a history in memory.

use super::*;

const MARKER: &str = "Xq7-unusual-marker";

fn ids(history: &History) -> Vec<CardId> {
    let cards = history.cards().unwrap();
    cards.iter().map(|card| card.id).collect()
}

/// The pinned cards from the left of the hand.
fn pins(bench: &Bench) -> Vec<String> {
    let mut cards = bench.history.cards().unwrap();
    cards.retain(|card| card.pinned);
    cards.sort_by_key(|card| card.place);
    cards.iter().map(|card| bench.text(card.id)).collect()
}

impl Bench {
    /// Copied that many seconds ago.
    fn copied(&mut self, draft: &Draft, ago: i64) -> CardId {
        let arrival = Arrival {
            at: now() - ago,
            ..self.history.arrival()
        };
        let long = Limits {
            lives: same(i64::MAX / 4),
            ..self.limits
        };
        self.history.add(draft, arrival, &long).unwrap()
    }

    fn pinned(&mut self, text: &str) -> CardId {
        let card = self.copy(text);
        assert!(self.history.pin(&[card]).unwrap());
        card
    }
}

#[test]
fn a_deleted_card_can_come_back_for_ten_seconds_and_not_one_more() {
    for is_pinned in [false, true] {
        let mut bench = Bench::new();
        let card = bench.copy(MARKER);
        if is_pinned {
            bench.history.pin(&[card]).unwrap();
        }
        let before = bench.history.cards().unwrap();
        let start = now();
        let limits = bench.limits;
        assert!(bench.history.hide(card, start).unwrap());
        assert!(
            !bench.history.hide(card, start).unwrap(),
            "it is gone already"
        );
        assert!(bench.history.cards().unwrap().is_empty());
        assert!(!bench.history.name(card, Some("a")).unwrap());
        assert!(!bench.history.pin(&[card]).unwrap());
        let next = bench.history.next_expiry(&limits).unwrap();
        assert_eq!(next, Some(start + HIDDEN));

        bench.history.clean(&limits, start + HIDDEN - 1).unwrap();
        assert!(bench.history.show(card).unwrap());
        assert_eq!(bench.history.cards().unwrap(), before, "as it was");

        bench.history.hide(card, start).unwrap();
        bench.history.clean(&limits, start + HIDDEN).unwrap();
        assert!(!bench.history.show(card).unwrap());
        assert!(!bench.is_on_the_disk(MARKER.as_bytes()), "{is_pinned}");
        assert_eq!(bench.history.next_expiry(&limits).unwrap(), None);
    }
}

#[test]
fn a_daemon_that_starts_erases_what_was_waiting() {
    let mut bench = Bench::new();
    let pinned = bench.pinned(MARKER);
    let card = bench.copy(&MARKER.repeat(2));
    let kept = bench.copy("kept");
    for card in [pinned, card] {
        bench.history.hide(card, now()).unwrap();
    }
    assert!(bench.is_on_the_disk(MARKER.as_bytes()));
    // As after kill -9: nothing was tidied up.
    bench.restart();
    assert!(!bench.is_on_the_disk(MARKER.as_bytes()));
    assert_eq!(ids(&bench.history), [kept]);
    assert!(!bench.history.show(card).unwrap() && !bench.history.show(pinned).unwrap());
}

#[test]
fn a_card_can_be_deleted_from_a_full_disk() {
    let mut bench = Bench::new();
    let card = bench.copy(MARKER);
    bench.history.recent.pretend("PRAGMA max_page_count = 1");
    assert!(bench.history.hide(card, now()).unwrap());
    assert!(bench.history.show(card).unwrap());
    assert!(bench.erase(card));
}

#[test]
fn each_kind_of_card_has_its_own_life() {
    let kinds = [
        Draft::of_text("a text".into()),
        Draft::of_text("https://example.org".into()),
        Draft::of_text("#ff7c1e".into()),
        Draft::of_picture("image/png".into(), png(4, 4, [9; 4]), None),
        Draft::of_files(FileList::from_uri_list(b"file:///a")),
    ];
    let lives = Lives {
        texts: 100,
        pictures: 200,
        files: 300,
    };
    let mut bench = Bench::new();
    let limits = Limits {
        lives,
        ..bench.limits
    };
    let start = now();
    for draft in kinds {
        // All at the same second.
        let arrival = Arrival {
            at: start,
            ..bench.history.arrival()
        };
        bench.history.add(&draft, arrival, &bench.limits).unwrap();
    }
    for (after, left) in [(99, 5), (100, 2), (199, 2), (200, 1), (299, 1), (300, 0)] {
        let cards = bench.history.cards().unwrap();
        let all: Vec<&Card> = cards.iter().collect();
        let goes = over(&all, &limits, start + after);
        assert_eq!(all.len() - goes, left, "said {after} s later");
        bench.history.clean(&limits, start + after).unwrap();
        assert_eq!(ids(&bench.history).len(), left, "{after} s later");
        let next = bench.history.next_expiry(&limits).unwrap();
        assert!(next.is_none_or(|next| next > start + after));
    }
}

#[test]
fn nothing_but_the_user_takes_a_pinned_card() {
    let mut bench = Bench::new();
    let pinned = bench.pinned("pinned");
    bench.history.name(pinned, Some("a name")).unwrap();
    let card = bench.history.cards().unwrap().remove(0);
    let one = Limits {
        items: 1,
        total_bytes: 1,
        lives: same(1),
        ..bench.limits
    };
    let far = now() + 400 * 86_400;
    bench.copy("a");
    bench.history.clean(&one, far).unwrap();
    bench.copy("b");
    assert_eq!(bench.history.forget(Some(0), false).unwrap(), 1);
    bench.copy("c");
    assert_eq!(bench.history.forget(None, false).unwrap(), 1);
    // Even with the pinned ones: everything means the history.
    assert_eq!(bench.history.forget(None, true).unwrap(), 0);
    bench.history.erase_hidden().unwrap();
    bench.restart();
    assert_eq!(bench.history.cards().unwrap(), [card]);
    let places = bench.places.clone();
    bench.close();
    assert_eq!(History::forget_closed(&places, Some(0), false).unwrap(), 0);
    let read = History::read(&places).unwrap().unwrap();
    assert_eq!(ids(&read), [pinned]);
    // Windows erases no file that is open.
    drop(read);
    // And then, asked for by name.
    assert_eq!(History::forget_closed(&places, Some(0), true).unwrap(), 1);
}

#[test]
fn the_last_minutes_go_and_nothing_before_them() {
    for count in [0, 1, 200] {
        let mut bench = Bench::new();
        bench.limits.items = 1000;
        let start = now();
        for number in 0..count {
            // One each minute before the start, however long this takes.
            let ago = now() - start + 60 * number + 30;
            let text = format!("{MARKER} {number}");
            bench.copied(&Draft::of_text(text.into()), ago);
        }
        let waiting = bench.copy("deleted a moment ago");
        bench.history.hide(waiting, now()).unwrap();
        let since = start - 15 * 60;
        let expected = usize::min(count as usize, 15);
        assert_eq!(bench.history.forget(Some(since), false).unwrap(), expected);
        let left = bench.history.cards().unwrap();
        assert_eq!(left.len(), count as usize - expected);
        assert!(left.iter().all(|card| card.copied_at < since));
        assert!(!bench.is_on_the_disk(b"deleted a moment ago"));
        assert!(!bench.is_on_the_disk(format!("{MARKER} 0\"").as_bytes()));
        assert_eq!(bench.history.forget(None, false).unwrap(), left.len());
        assert!(!bench.is_on_the_disk(MARKER.as_bytes()));
    }
}

#[test]
fn a_pinned_card_of_that_time_goes_only_when_it_is_said() {
    let mut bench = Bench::new();
    let old = bench.copied(&Draft::of_text("old".into()), 7200);
    bench.history.pin(&[old]).unwrap();
    let pinned = bench.pinned("pinned");
    bench.copy("copy");
    let since = now() - 300;
    assert_eq!(bench.history.forget(Some(since), true).unwrap(), 2);
    assert_eq!(ids(&bench.history), [old]);
    assert!(!bench.history.has(pinned).unwrap());
}

/// Then the file starts again with the others, instead of being changed.
#[test]
fn many_cards_go_and_the_others_stay_as_they_were() {
    let mut bench = Bench::new();
    bench.limits.total_bytes = i64::MAX;
    bench.limits.item_bytes = u64::MAX;
    let picture = Draft::of_picture("image/png".into(), png(500, 400, [7; 4]), None);
    let old = [
        bench.copied(&Draft::of_text(b"old".repeat(500_000)), 7200),
        bench.copied(&picture, 7000),
    ];
    bench.history.name(old[1], Some("a name")).unwrap();
    let before = everything(&bench.history);
    for number in 0..6 {
        let text = format!("{MARKER} {number}").repeat(180_000);
        bench.copied(&Draft::of_text(text.into()), 60);
    }
    // Left by a daemon that was stopped here.
    fs::write(moving(&bench.places.history()), MARKER).unwrap();
    let since = Some(now() - 300);
    assert_eq!(bench.history.forget(since, false).unwrap(), 6);
    assert_eq!(everything(&bench.history), before);
    assert!(!bench.is_on_the_disk(MARKER.as_bytes()));
    assert!(fs::metadata(bench.places.history()).unwrap().len() < 3_000_000);
    // It is written and read as before.
    bench.copy("new");
    bench.restart();
    assert_eq!(everything(&bench.history)[1..], before);
}

#[test]
fn what_would_go_is_known_before_it_goes() {
    let mut bench = Bench::new();
    let old = bench.copied(&Draft::of_text("old".into()), 7200);
    let copy = bench.copy("copy");
    let pinned = bench.pinned("pinned");
    let hidden = bench.copy("hidden");
    bench.history.hide(hidden, now()).unwrap();
    let since = Some(now() - 300);
    for (since, with_pins, expected) in [
        (since, false, [false, true, false, true]),
        (since, true, [false, true, true, true]),
        (None, false, [true, true, false, true]),
        (None, true, [true, true, false, true]),
    ] {
        let goes = |card| bench.history.is_from(card, since, with_pins).unwrap();
        assert_eq!([old, copy, pinned, hidden].map(goes), expected);
    }
}

#[test]
fn a_damaged_file_of_that_time_goes_too() {
    let mut bench = Bench::new();
    bench.copy(MARKER);
    let mut bytes = fs::read(bench.places.history()).unwrap();
    bytes[..40].fill(0);
    fs::write(bench.places.history(), bytes).unwrap();
    bench.restart();
    bench.history.forget(Some(now() + 60), false).unwrap();
    assert!(bench.is_on_the_disk(MARKER.as_bytes()), "it is older");
    bench.history.forget(Some(now() - 60), false).unwrap();
    assert!(!bench.is_on_the_disk(MARKER.as_bytes()));
}

#[test]
fn pinned_cards_have_the_order_that_the_user_gives_them() {
    let mut bench = Bench::new();
    let [a, b, c] = ["a", "b", "c"].map(|text| bench.pinned(text));
    let loose = bench.copy("loose");
    assert_eq!(
        pins(&bench),
        ["a", "b", "c"],
        "the last one beside the copies"
    );
    assert!(bench.history.swap_pins(a, b).unwrap());
    assert!(bench.history.swap_pins(c, a).unwrap());
    assert_eq!(pins(&bench), ["b", "c", "a"]);
    assert!(!bench.history.swap_pins(a, loose).unwrap());
    assert!(!bench.history.swap_pins(CardId(12), a).unwrap());

    // Copied again, taken, deleted and brought back: it does not move.
    bench.copy("c");
    bench.history.renew(b).unwrap();
    bench.history.hide(c, now()).unwrap();
    assert!(!bench.history.swap_pins(c, a).unwrap(), "nobody sees it");
    bench.history.show(c).unwrap();
    bench.restart();
    assert_eq!(pins(&bench), ["b", "c", "a"]);

    // Pinned again, it is new there.
    bench.history.unpin(b).unwrap();
    bench.history.pin(&[b]).unwrap();
    assert_eq!(pins(&bench), ["c", "a", "b"]);
}

#[test]
fn a_name_follows_its_card_and_finds_it() {
    let mut bench = Bench::new();
    let card = bench.copy("12 rue des Lilas");
    assert!(bench.history.name(card, Some("Adresse")).unwrap());
    let name = |bench: &Bench| bench.history.cards().unwrap()[0].name.clone();
    bench.copy("12 rue des Lilas");
    bench.history.pin(&[card]).unwrap();
    bench.history.unpin(card).unwrap();
    bench.restart();
    assert_eq!(name(&bench).as_deref(), Some("Adresse"));
    let index = bench.history.index().unwrap();
    assert!(index.has(card, &Query::read("adresse lilas")));
    assert!(bench.history.name(card, None).unwrap());
    assert_eq!(name(&bench), None);
    assert!(!bench.history.name(CardId(12), Some("a")).unwrap());
}

#[test]
fn the_pinned_cards_of_an_older_version_keep_the_order_of_their_copies() {
    let folder = tempfile::tempdir().unwrap();
    let places = Places::new(folder.path().join("data"), None);
    file_of_0_1_0(&places.history(), 1, &["old"]);
    file_of_0_1_0(&places.pins(), 10, &["first", "second", "third"]);
    // One of the version between the two has some of the columns.
    let between = rusqlite::Connection::open(places.pins()).unwrap();
    let steps = "ALTER TABLE cards ADD COLUMN hidden_at INTEGER;
        ALTER TABLE cards ADD COLUMN taken INTEGER NOT NULL DEFAULT 0;
        ALTER TABLE cards ADD COLUMN page TEXT;
        UPDATE cards SET taken = 1 WHERE id = 10;
        PRAGMA user_version = 2;";
    between.execute_batch(steps).unwrap();
    drop(between);

    let mut bench = Bench::new();
    bench.history = History::open(&places, Home::Disk).unwrap();
    assert_eq!(
        (version(&places.history()), version(&places.pins())),
        (3, 3)
    );
    assert_eq!(pins(&bench), ["first", "second", "third"]);
    let facts = bench.history.pins.facts(CardId(10)).unwrap().unwrap();
    assert!(facts.was_taken, "what was known is kept");
    bench.copy("first");
    assert_eq!(pins(&bench), ["first", "second", "third"]);
}

/// Every card, with what it holds.
fn everything(history: &History) -> Vec<(Card, Option<Content>, Option<Vec<u8>>)> {
    let cards = history.cards().unwrap().into_iter();
    cards
        .map(|card| {
            let content = history.content(card.id).unwrap();
            let thumbnail = history.thumbnail(card.id).unwrap();
            (card, content, thumbnail)
        })
        .collect()
}

/// A history in a session, with a bit of everything in it.
fn full() -> Bench {
    let mut bench = in_a_session();
    bench.copy(MARKER);
    let picture = Draft::of_picture("image/png".into(), png(500, 400, [7; 4]), None);
    bench.add(&picture);
    let named = bench.copy("named");
    bench.history.name(named, Some("a name")).unwrap();
    bench.pinned("pinned");
    bench
}

fn read(places: &Places) -> Vec<(Card, Option<Content>, Option<Vec<u8>>)> {
    everything(&History::read(places).unwrap().unwrap())
}

#[test]
fn a_history_goes_to_memory_and_comes_back_whole() {
    let mut bench = full();
    let hidden = bench.copy("deleted a moment ago");
    bench.history.hide(hidden, now()).unwrap();
    let before = everything(&bench.history);
    let places = bench.places.clone();
    let in_memory = places.history_in_memory().unwrap();

    bench.history.move_to(&places, Home::Memory).unwrap();
    assert_eq!(bench.history.home(), Home::Memory);
    assert_eq!(everything(&bench.history), before);
    assert_eq!(read(&places), before, "the interface finds it");
    assert!(!bench.is_on_the_disk(MARKER.as_bytes()));
    assert!(!places.history().exists() && in_memory.exists());
    assert!(bench.history.show(hidden).unwrap(), "undo goes on");
    bench.erase(hidden);

    // Everything works there, and after a restart in the same session.
    let new = bench.copy("new");
    bench.close();
    bench.history = History::open(&places, Home::Memory).unwrap();
    assert_eq!(bench.history.home(), Home::Memory);
    assert_eq!(ids(&bench.history)[0], new);
    assert!(!bench.is_on_the_disk(b"\"new\""));

    bench.history.move_to(&places, Home::Disk).unwrap();
    bench.history.move_to(&places, Home::Disk).unwrap();
    assert!(places.history().exists() && !in_memory.exists());
    assert_eq!(everything(&bench.history)[1..], before);
    let tag = places.history().with_file_name("CACHEDIR.TAG");
    assert!(tag.exists());
}

/// The daemon is killed at each step of the way to the other home.
#[test]
fn a_move_that_was_stopped_leaves_one_history_with_every_card() {
    for (from, to) in [(Home::Disk, Home::Memory), (Home::Memory, Home::Disk)] {
        for step in 0..3 {
            let mut bench = full();
            let places = bench.places.clone();
            bench.history.move_to(&places, from).unwrap();
            let before = everything(&bench.history);
            let (old, new) = (from.file(&places).unwrap(), to.file(&places).unwrap());
            prepare_folder(&new, to).unwrap();
            match step {
                // Half of the copy is written.
                0 => fs::write(moving(&new), &fs::read(&old).unwrap()[..5000]).unwrap(),
                // The copy has its name, and the old file is still there.
                1 => bench.history.recent.write_to(&new).unwrap(),
                // The old file is being erased.
                _ => {
                    bench.history.recent.write_to(&new).unwrap();
                    fs::write(&old, "").unwrap();
                }
            }
            let what = format!("{from:?}, step {step}");
            assert_eq!(read(&places), before, "for the interface: {what}");
            // The user can have changed their mind before the next start.
            let wanted = if step == 1 { from } else { to };
            bench.close();
            bench.history = History::open(&places, wanted).unwrap();
            assert_eq!(everything(&bench.history), before, "{what}");
            bench.history.move_to(&places, to).unwrap();
            assert_eq!(everything(&bench.history), before, "{what}");
            assert_eq!(read(&places), before, "{what}");
            assert!(!old.exists() && !moving(&new).exists() && !moving(&old).exists());
        }
    }
}

/// Both files are there after a stop. One of them can be damaged.
#[test]
fn the_whole_one_of_two_histories_is_kept() {
    for (damaged, whole) in [(Home::Memory, Home::Disk), (Home::Disk, Home::Memory)] {
        for wanted in [damaged, whole] {
            for zeros in [40, usize::MAX] {
                let mut bench = full();
                let places = bench.places.clone();
                bench.history.move_to(&places, whole).unwrap();
                let before = everything(&bench.history);
                let file = damaged.file(&places).unwrap();
                create_private_folder_of(&file).unwrap();
                bench.history.recent.write_to(&file).unwrap();
                bench.close();
                let mut bytes = fs::read(&file).unwrap();
                let end = zeros.min(bytes.len());
                bytes[..end].fill(0);
                fs::write(&file, bytes).unwrap();

                let what = format!("{damaged:?} is damaged, {wanted:?} is wanted");
                assert_eq!(read(&places), before, "for the interface: {what}");
                // What `tachy forget` does without a daemon.
                let forgotten = History::forget_closed(&places, Some(now() + 60), false);
                assert_eq!(forgotten.unwrap(), 0);
                assert_eq!(read(&places), before, "{what}");

                fs::write(&file, vec![0; 5000]).unwrap();
                bench.history = History::open(&places, wanted).unwrap();
                assert_eq!(everything(&bench.history), before, "{what}");
                assert_eq!(bench.history.rescued(), None);
                assert!(!file.exists());
            }
        }
    }
}

#[test]
fn two_damaged_histories_give_what_each_has_left() {
    let mut bench = in_a_session();
    for number in 0..60 {
        bench.copy(&format!("{number} ").repeat(1500));
    }
    let places = bench.places.clone();
    let files = [places.history(), places.history_in_memory().unwrap()];
    create_private_folder_of(&files[1]).unwrap();
    bench.history.recent.write_to(&files[1]).unwrap();
    bench.close();
    let mut bytes = fs::read(&files[0]).unwrap();
    let third = bytes.len() / 3;
    bytes[2 * third..2 * third + 12_000].fill(0xa5);
    fs::write(&files[0], &bytes).unwrap();
    let alone = {
        let other = tempfile::tempdir().unwrap();
        let places = Places::new(other.path().join("data"), None);
        create_private_folder_of(&places.history()).unwrap();
        fs::write(places.history(), &bytes).unwrap();
        ids(&History::open(&places, Home::Disk).unwrap()).len()
    };
    // Elsewhere, so that other cards are lost.
    let mut bytes = fs::read(&files[1]).unwrap();
    bytes[third / 2..third / 2 + 12_000].fill(0xa5);
    fs::write(&files[1], bytes).unwrap();
    bench.history = History::open(&places, Home::Disk).unwrap();
    let saved = ids(&bench.history).len();
    assert!(alone < saved && saved <= 60, "{alone}, then {saved}");
    assert_eq!(bench.history.rescued(), Some(saved));
}

/// The daemon is killed while it writes zeros over a file.
#[test]
fn a_file_that_was_being_erased_is_never_a_history_again() {
    let mut bench = full();
    let places = bench.places.clone();
    let before = everything(&bench.history);
    let left = [places.history(), places.history_in_memory().unwrap()];
    let left = left.map(|file| file.with_extension("db.erasing"));
    for file in &left {
        create_private_folder_of(file).unwrap();
        fs::write(file, format!("{MARKER} left")).unwrap();
    }
    assert_eq!(read(&places), before);
    bench.close();
    bench.history = History::open(&places, Home::Memory).unwrap();
    assert_eq!(everything(&bench.history), before);
    assert!(left.iter().all(|file| !file.exists()));
    assert!(!bench.is_on_the_disk(format!("{MARKER} left").as_bytes()));

    // The journal of an erased file would change the next one of that name.
    let journal = places.history().with_extension("db-journal");
    fs::write(&journal, MARKER).unwrap();
    bench.history.move_to(&places, Home::Memory).unwrap();
    assert!(!journal.exists());
    fs::write(&journal, MARKER).unwrap();
    bench.history.move_to(&places, Home::Disk).unwrap();
    assert_eq!(everything(&bench.history), before);
    assert!(!fs::read(&journal).is_ok_and(|left| left == MARKER.as_bytes()));
}

#[cfg(unix)]
#[test]
fn a_history_that_cannot_move_stays_where_it_is() {
    use std::os::unix::fs::PermissionsExt;
    let mut bench = full();
    let places = bench.places.clone();
    bench.history.move_to(&places, Home::Memory).unwrap();
    let before = everything(&bench.history);
    let folder = places.history().parent().unwrap().to_path_buf();
    fs::remove_dir_all(&folder).unwrap();
    // A file has the place of the folder.
    fs::write(&folder, "").unwrap();
    assert!(bench.history.move_to(&places, Home::Disk).is_err());
    assert_eq!(bench.history.home(), Home::Memory);
    assert_eq!(everything(&bench.history), before);
    assert_eq!(read(&places), before);

    // The other way: the old file cannot be erased, so there is no second one.
    fs::remove_file(&folder).unwrap();
    bench.history.move_to(&places, Home::Disk).unwrap();
    let allow = |mode| fs::set_permissions(&folder, fs::Permissions::from_mode(mode)).unwrap();
    let file = places.history();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o400)).unwrap();
    allow(0o500);
    let is_refused = fs::write(folder.join("probe"), "").is_err();
    let moved = bench.history.move_to(&places, Home::Memory);
    allow(0o700);
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    // Whoever may write everywhere cannot try this.
    if is_refused {
        assert!(moved.is_err());
        assert_eq!(bench.history.home(), Home::Disk);
        assert!(!places.history_in_memory().unwrap().exists());
        assert_eq!(everything(&bench.history), before);
    }
}

#[test]
fn a_move_takes_the_damaged_files_and_the_unsaved_cards_along() {
    let mut bench = full();
    let places = bench.places.clone();
    let mut bytes = fs::read(places.history()).unwrap();
    bytes[..40].fill(0);
    fs::write(places.history(), bytes).unwrap();
    bench.restart();
    assert!(bench.is_on_the_disk(MARKER.as_bytes()));
    bench.history.recent.pretend("PRAGMA max_page_count = 20");
    let unsaved = bench.add(&Draft::of_text(vec![b'x'; 200_000]));
    assert!(bench.history.refused().is_some());
    bench.history.move_to(&places, Home::Memory).unwrap();
    assert!(!bench.is_on_the_disk(MARKER.as_bytes()));
    assert!(bench.history.refused().is_none());
    assert!(bench.history.recent.has(unsaved).unwrap());
}

#[test]
fn a_new_session_starts_without_the_history_and_with_the_pinned_cards() {
    let mut bench = full();
    let places = bench.places.clone();
    bench.history.move_to(&places, Home::Memory).unwrap();
    bench.close();
    fs::remove_file(places.history_in_memory().unwrap()).unwrap();
    // Before the daemon has started, and after.
    let texts = |history: &History| {
        let cards = history.cards().unwrap();
        cards.into_iter().map(|card| card.face).collect::<Vec<_>>()
    };
    let read = History::read(&places).unwrap().unwrap();
    assert_eq!(texts(&read), [crate::engine::recognise::text("pinned")]);
    bench.history = History::open(&places, Home::Memory).unwrap();
    assert_eq!(texts(&bench.history), texts(&read));
    assert!(!places.history().exists(), "nothing goes on the disk");
}

#[test]
fn a_memory_that_is_full_is_not_called_a_disk() {
    let mut bench = in_a_session();
    let places = bench.places.clone();
    bench.history.move_to(&places, Home::Memory).unwrap();
    bench.history.recent.pretend("PRAGMA max_page_count = 20");
    let arrival = bench.history.arrival();
    let large = Draft::of_text(vec![b'x'; 200_000]);
    let refused = bench.history.add(&large, arrival, &bench.limits);
    assert_eq!(refused, Err(StorageProblem::MemoryFull));
    // Without a session there is no such place.
    let mut bench = Bench::new();
    assert!(bench.history.move_to(&bench.places, Home::Memory).is_err());
    assert_eq!(bench.history.home(), Home::Disk);
}

/// What the disk has beside a text, by its type.
fn formats(history: &History, card: CardId) -> Vec<(String, String)> {
    let formats = history.formats(card).unwrap().into_iter();
    let written = |(name, bytes)| (name, String::from_utf8(bytes).unwrap());
    formats.map(written).collect()
}

fn formatted(text: &str, html: &str) -> Draft {
    Draft {
        formats: vec![("text/html".into(), html.into())],
        ..Draft::of_text(text.into())
    }
}

#[test]
fn the_formatting_of_a_text_lives_and_dies_with_its_card() {
    let mut bench = Bench::new();
    let card = bench.add(&formatted("a text", "<b>first-marker</b>"));
    let html = |words: &str| [("text/html".to_string(), format!("<b>{words}</b>"))];
    let history = &bench.history;
    assert_eq!(formats(history, card), html("first-marker"));
    assert_eq!(bench.text(card), "a text", "and is not taken for it");
    let seen = history.cards().unwrap();
    assert!(seen[0].is_formatted);
    assert_eq!(seen[0].bytes, 6 + 19);

    // The last one that has some wins, and a plain copy takes nothing away.
    assert_eq!(bench.add(&formatted("a text", "<b>second-one</b>")), card);
    assert_eq!(bench.copy("a text"), card);
    assert!(!bench.is_on_the_disk(b"first-marker"));
    assert_eq!(formats(&bench.history, card), html("second-one"));
    assert_eq!(bench.history.cards().unwrap()[0].bytes, 6 + 17);

    assert!(bench.history.pin(&[card]).unwrap());
    bench.restart();
    assert_eq!(formats(&bench.history, card), html("second-one"));
    assert!(bench.erase(card));
    assert!(!bench.is_on_the_disk(b"second-one"));
}
