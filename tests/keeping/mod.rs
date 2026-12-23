//! What the daemon and the hand do to keep and to forget.

use super::*;
use tachy::engine::control::{Deleted, Emptied, Windows};

impl World {
    /// Makes the clock of the hidden cards go on.
    fn let_ten_seconds_go(&self) {
        for file in [self.places.history(), self.places.pins()] {
            let database = rusqlite::Connection::open(file).unwrap();
            let later = "UPDATE cards SET hidden_at = hidden_at - 10";
            database.execute(later, []).unwrap();
        }
        self.ask(Request::Reload);
    }

    /// The same for the time of a copy.
    fn age(&self, card: CardId, seconds: i64) {
        for file in [self.places.history(), self.places.pins()] {
            let database = rusqlite::Connection::open(file).unwrap();
            let older = "UPDATE cards SET copied_at = copied_at - ?2 WHERE id = ?1";
            database.execute(older, [card.number(), seconds]).unwrap();
        }
    }

    fn is_in_the_data(&self, sample: &str) -> bool {
        let files = [self.places.history(), self.places.pins()];
        files.iter().any(|file| {
            let content = fs::read(file).unwrap_or_default();
            content
                .windows(sample.len())
                .any(|part| part == sample.as_bytes())
        })
    }

    fn is_emptied(&self) {
        until("the clipboard is empty", || {
            self.desktop.is_empty().then_some(())
        });
    }
}

fn forget(seconds: i64, with_pins: bool) -> Request {
    Request::Forget {
        since: Some(history::now() - seconds),
        with_pins,
    }
}

#[test]
fn a_deleted_card_comes_back_or_is_erased_ten_seconds_later() {
    let world = World::new();
    let card = world.copy(text("erased-marker")).id;
    let status = world.ask(Request::Delete(vec![card]));
    let Deleted { cards, until: end } = status.deleted.unwrap();
    assert_eq!(cards, [card]);
    assert!((8..=10).contains(&(end - history::now())));
    assert!(world.cards().is_empty());
    // Its program still offers it, and it counts as the copy again.
    let status = world.ask(Request::Undo);
    assert_eq!((status.deleted, status.on_clipboard), (None, Some(card)));
    assert_eq!(world.texts(), ["erased-marker"]);
    let nothing = control::ask(&world.places, Request::Undo);
    assert_eq!(nothing, Err(Refusal::NothingToUndo));

    world.ask(Request::Delete(vec![card]));
    world.let_ten_seconds_go();
    assert!(!world.is_on_the_disk("erased-marker"));
    assert_eq!(
        control::ask(&world.places, Request::Undo),
        Err(Refusal::NoCard)
    );
}

#[test]
fn the_last_deleted_card_comes_back_first() {
    let world = World::new();
    let cards = ["a", "b", "c"].map(|letter| world.copy(text(letter)).id);
    world.ask(Request::Pin(vec![cards[0]]));
    for card in cards {
        world.ask(Request::Delete(vec![card]));
    }
    let deleted = |status: Status| status.deleted.map(|deleted| deleted.cards[0]);
    assert_eq!(deleted(world.ask(Request::Status)), Some(cards[2]));
    // One of them is copied again: there is nothing left to undo about it.
    world.copy(text("c"));
    assert_eq!(deleted(world.ask(Request::Undo)), Some(cards[0]));
    assert_eq!(world.texts(), ["c", "b"]);
    assert_eq!(deleted(world.ask(Request::Undo)), None);
    assert_eq!(world.texts(), ["c", "b", "a"]);
    assert!(world.cards()[2].pinned, "it comes back as it was");
}

#[test]
fn undo_gives_back_the_clipboard_unless_something_was_copied_since() {
    let world = World::new();
    let card = world.copy(text("one")).id;
    world.copy(text("two"));
    world.ask(Request::Take(card));
    assert_eq!(world.desktop.paste(TEXT), b"one");
    world.ask(Request::Delete(vec![card]));
    world.is_emptied();
    world.ask(Request::Undo);
    until("the card is offered again", || world.desktop.offered());
    assert_eq!(world.desktop.paste(TEXT), b"one");

    world.ask(Request::Delete(vec![card]));
    world.is_emptied();
    world.copy(text("three"));
    world.ask(Request::Undo);
    thread::sleep(LATER);
    assert!(
        world.desktop.offered().is_none(),
        "the last copy stays there"
    );
    assert_eq!(world.texts(), ["three", "one", "two"]);
}

#[test]
fn a_card_that_was_waiting_is_erased_when_the_daemon_starts_again() {
    let mut world = World::new();
    let pinned = world.copy(text("pinned-marker")).id;
    world.ask(Request::Pin(vec![pinned]));
    let card = world.copy(text("erased-marker")).id;
    world.ask(Request::Delete(vec![card]));
    world.ask(Request::Delete(vec![pinned]));
    // This is a kill -9.
    world.stop();
    assert!(world.is_in_the_data("erased-marker"));
    world.start();
    for marker in ["erased-marker", "pinned-marker"] {
        assert!(!world.is_on_the_disk(marker), "{marker}");
    }
    assert!(world.cards().is_empty());
}

#[test]
fn forgetting_takes_the_clipboard_and_leaves_what_is_older() {
    let world = World::new();
    let old = world.copy(text("old")).id;
    world.age(old, 3600);
    world.copy(text("recent-marker"));
    let status = world.ask(forget(300, false));
    let forgot = status.forgot.unwrap();
    assert_eq!((forgot.cards, forgot.clipboard), (1, Emptied::Yes));
    // The program that made the copy still runs: its copy goes all the same.
    world.is_emptied();
    assert_eq!(world.texts(), ["old"]);
    assert!(!world.is_on_the_disk("recent-marker"));
    assert!(world.ask(Request::Status).forgot.is_none(), "said once");

    // A secret has no card, and is of that time too.
    let secret = vec![(TEXT, bytes("hunter2")), (SECRET, bytes(""))];
    world.copy_in_vain(secret);
    let forgot = world.ask(forget(300, false)).forgot.unwrap();
    assert_eq!((forgot.cards, forgot.clipboard), (0, Emptied::Yes));
    world.is_emptied();
}

#[test]
fn forgetting_leaves_the_clipboard_to_an_older_or_a_pinned_card() {
    let world = World::new();
    let card = world.copy(text("pinned")).id;
    world.ask(Request::Pin(vec![card]));
    let forgot = world.ask(forget(300, false)).forgot.unwrap();
    assert_eq!(
        (forgot.cards, forgot.clipboard),
        (0, Emptied::NotOfThatTime)
    );
    let everything = Request::Forget {
        since: None,
        with_pins: false,
    };
    let forgot = world.ask(everything).forgot.unwrap();
    assert_eq!(forgot.clipboard, Emptied::NotOfThatTime);
    assert!(!world.desktop.is_empty());
    let forgot = world.ask(forget(300, true)).forgot.unwrap();
    assert_eq!((forgot.cards, forgot.clipboard), (1, Emptied::Yes));
    world.is_emptied();
}

#[test]
fn a_copy_that_arrives_while_the_last_minutes_go_does_not_come_in_after() {
    let world = World::new();
    world.copy(text("before"));
    let slow = Reply::Slowly(Duration::from_millis(300), b"late-marker".to_vec());
    world.desktop.copy(vec![(TEXT, slow)]);
    thread::sleep(Duration::from_millis(100));
    world.ask(forget(300, false));
    world.is_emptied();
    thread::sleep(Duration::from_millis(500));
    assert!(world.cards().is_empty());
    assert!(!world.is_on_the_disk("late-marker"));
    // The next one is kept as before.
    world.copy(text("after"));
    assert_eq!(world.texts(), ["after"]);
}

/// The daemon can hear of a copy after the request that erases it.
#[test]
fn a_copy_made_just_before_the_last_minutes_go_does_not_come_in_after() {
    let world = World::new();
    for round in 0..40 {
        world.desktop.copy(text(&format!("late-marker {round}")));
        thread::sleep(Duration::from_millis(round % 5));
        world.ask(forget(300, false));
        thread::sleep(Duration::from_millis(60));
        assert_eq!(world.texts(), Vec::<String>::new(), "round {round}");
        world.is_emptied();
    }
    world.copy(text("after"));
    assert_eq!(world.texts(), ["after"]);
}

#[test]
fn the_clipboard_is_emptied_before_the_cards_are_erased() {
    let world = World::new();
    world.copy(text("password"));
    // It stands for the seconds that a large history takes.
    let reader = rusqlite::Connection::open(world.places.history()).unwrap();
    reader.execute_batch("BEGIN IMMEDIATE").unwrap();
    let places = world.places.clone();
    let asked = thread::spawn(move || control::ask(&places, forget(300, false)));
    world.is_emptied();
    assert!(!asked.is_finished() && world.cards().len() == 1);
    reader.execute_batch("ROLLBACK").unwrap();
    let forgot = asked.join().unwrap().unwrap().forgot.unwrap();
    assert_eq!((forgot.cards, forgot.clipboard), (1, Emptied::Yes));
    assert!(world.cards().is_empty());
}

#[test]
fn a_text_that_is_written_again_is_not_a_deleted_card_any_more() {
    let world = World::new();
    let card = world.copy(text("same")).id;
    world.copy(text("other"));
    world.ask(Request::Delete(vec![card]));
    let status = world.ask(Request::Make("same".into()));
    assert_eq!((status.deleted, status.on_clipboard), (None, Some(card)));
    assert_eq!(world.texts(), ["same", "other"]);
    let nothing = control::ask(&world.places, Request::Undo);
    assert_eq!(nothing, Err(Refusal::NothingToUndo));
}

#[test]
fn a_daemon_killed_at_any_moment_of_a_move_keeps_every_card() {
    let mut world = World::new();
    for number in 0..10 {
        let large = format!("{number}").repeat(300_000);
        world.copy(vec![(TEXT, bytes(large))]);
    }
    let pinned = world.cards()[3].id;
    world.ask(Request::Pin(vec![pinned]));
    let count = |world: &World| world.cards().len();
    for round in 0..24 {
        let is_in_memory = round % 2 == 0;
        let preferences = format!(r#"{{"memory_only": {is_in_memory}}}"#);
        world.preferences(&preferences);
        let places = world.places.clone();
        let asked = thread::spawn(move || control::ask(&places, Request::Reload));
        thread::sleep(Duration::from_micros(round * 2_300));
        world.stop();
        let _ = asked.join();
        assert_eq!(count(&world), 10, "for the hand, round {round}");
        // What a daemon does that cannot read them.
        if round % 3 == 0 {
            world.preferences("{ not json");
            world.start();
            assert_eq!(count(&world), 10, "without preferences, round {round}");
            world.stop();
            world.preferences(&preferences);
        }
        world.start();
        assert_eq!(count(&world), 10, "round {round}");
        assert_eq!(world.places.history().exists(), !is_in_memory);
    }
}

#[test]
fn the_last_minutes_can_be_erased_from_a_terminal_with_or_without_the_daemon() {
    let mut world = World::new();
    let old = world.copy(text("old")).id;
    world.age(old, 3600);
    let pinned = world.copy(text("pinned")).id;
    world.ask(Request::Pin(vec![pinned]));
    world.copy(text("a"));
    let said = |world: &World, arguments: &[&str]| {
        let (code, said) = run(world, arguments);
        assert_eq!(code, Some(0));
        String::from_utf8(said).unwrap()
    };
    let words = said(&world, &["forget", "15m"]);
    assert!(
        words.contains("1 card erased") && words.contains("--pins"),
        "{words}"
    );
    assert_eq!(world.texts(), ["pinned", "old"]);
    world.is_emptied();

    world.copy(text("b"));
    world.stop();
    let words = said(&world, &["forget", "15m", "--pins"]);
    assert!(
        words.contains("2 cards erased") && words.contains("can still be pasted"),
        "{words}"
    );
    assert_eq!(world.texts(), ["old"]);
    // Nobody knew how old the copy on the clipboard was. It gets no new card.
    let gone = (vec!["old".to_string()], Some(NotKept::Deleted));
    assert_eq!(world.restart_and_look(), gone);
    world.stop();
    world.desktop.empty();
    assert!(!said(&world, &["forget", "15m"]).contains("clipboard"));
    assert_eq!(run(&world, &["forget"]).0, Some(2));
}

#[test]
fn a_program_of_the_list_is_never_asked_for_anything() {
    let mut world = World::quiet(Protocol::Ext);
    world.preferences(r#"{"never_kept": ["Bitwarden"]}"#);
    world.start();
    let vault = program();
    let listed = NotKept::Listed(Some("Bitwarden".into()));
    // Hyprland does not write it with the same capitals.
    world.hyprland.focus("bitwarden", vault.id());
    let copy = || {
        vec![
            (TEXT, bytes("hunter2-marker")),
            ("text/html", bytes("hunter2-marker")),
            ("image/png", bytes("hunter2-marker")),
        ]
    };
    assert_eq!(world.copy_in_vain(copy()), listed);
    assert_eq!(world.desktop.requests(), Vec::<String>::new());

    // The window changes and the daemon starts again: still nothing.
    world.hyprland.focus("firefox", vault.id());
    assert_eq!(world.restart_and_look(), (Vec::new(), Some(listed)));
    assert_eq!(world.desktop.requests(), Vec::<String>::new());
    assert!(!world.is_on_the_disk("hunter2-marker"));

    let card = world.copy(text("from another window"));
    assert_eq!(card.source.unwrap().name, "Firefox");
    // Nobody is told which program it was: nothing is read either.
    world.desktop.requests();
    world
        .hyprland
        .is_silent
        .store(true, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(world.copy_in_vain(copy()), NotKept::Listed(None));
    assert_eq!(world.desktop.requests(), Vec::<String>::new());
    end(vault);
}

/// A systemd service has the variables that the session gave it, if it did.
#[test]
fn the_daemon_finds_hyprland_without_its_variable_or_with_an_old_one() {
    for old in [None, Some("an-earlier-session")] {
        let mut world = World::quiet(Protocol::Ext);
        world.preferences(r#"{"never_kept": ["Bitwarden"]}"#);
        let vault = program();
        world.hyprland.focus("bitwarden", vault.id());
        world.start_with(|daemon| {
            daemon.env_remove("HYPRLAND_INSTANCE_SIGNATURE");
            daemon.envs(old.map(|old| ("HYPRLAND_INSTANCE_SIGNATURE", old)));
        });
        let listed = NotKept::Listed(Some("Bitwarden".into()));
        assert_eq!(world.copy_in_vain(text("hunter2-marker")), listed);
        assert_eq!(world.desktop.requests(), Vec::<String>::new());
        let status = world.ask(Request::Status);
        assert_eq!(status.windows, Some(Windows::Known));
        end(vault);
    }
}

#[test]
fn nothing_is_read_while_hyprland_cannot_be_reached() {
    let not_named: fn(&mut Command) = |daemon| {
        daemon.env_remove("HYPRLAND_INSTANCE_SIGNATURE");
        daemon.env("XDG_CURRENT_DESKTOP", "Hyprland");
    };
    for change in [|_: &mut Command| {}, not_named] {
        let mut world = World::quiet(Protocol::Ext);
        world.preferences(r#"{"never_kept": ["Bitwarden"]}"#);
        // It has crashed: its socket is there, and nobody listens.
        let folder = world.path("run/hypr").join(INSTANCE);
        fs::remove_file(folder.join(".socket.sock")).unwrap();
        drop(UnixListener::bind(folder.join(".socket.sock")).unwrap());
        world.start_with(change);
        let copy = world.copy_in_vain(text("hunter2-marker"));
        assert_eq!(copy, NotKept::Listed(None));
        assert_eq!(world.desktop.requests(), Vec::<String>::new());
        let status = world.ask(Request::Status);
        assert_eq!(status.windows, Some(Windows::NoAnswer));
        // Without a list there is nothing to know.
        world.preferences("{}");
        world.ask(Request::Reload);
        world.copy(text("kept"));
    }
}

#[test]
fn the_list_stops_no_copy_on_another_desktop() {
    let mut world = World::quiet(Protocol::Ext);
    world.preferences(r#"{"never_kept": ["Bitwarden"]}"#);
    fs::remove_dir_all(world.path("run/hypr")).unwrap();
    world.start_with(|daemon| {
        daemon.env_remove("HYPRLAND_INSTANCE_SIGNATURE");
        daemon.env("XDG_CURRENT_DESKTOP", "sway");
    });
    world.copy(text("kept"));
    let status = world.ask(Request::Status);
    assert_eq!(status.windows, Some(Windows::NotHere));
}

/// The windows of iced have no class, those of Lilypad among them.
#[test]
fn a_program_without_a_class_is_on_the_list_by_its_file() {
    let world = World::new();
    let vault = program();
    // It is this very program until it has started.
    let file = until("the program runs", || {
        let file = fs::read_link(format!("/proc/{}/exe", vault.id())).ok()?;
        (file != std::env::current_exe().unwrap()).then_some(file)
    });
    let file = file.file_name().unwrap().to_str().unwrap().to_string();
    world.hyprland.focus("", vault.id());
    let source = world.copy(text("kept")).source.unwrap();
    assert_eq!(source.class, file);
    world.preferences(&format!(r#"{{"never_kept": ["{file}"]}}"#));
    world.ask(Request::Reload);
    assert!(matches!(
        world.copy_in_vain(text("not read")),
        NotKept::Listed(Some(_))
    ));
    // Off the list, it is kept again.
    world.preferences("{}");
    world.ask(Request::Reload);
    world.copy(text("read again"));
    end(vault);
}

#[test]
fn a_history_in_memory_writes_no_copy_on_the_disk() {
    let mut world = World::new();
    world.copy(text("before-marker"));
    let pinned = world.copy(text("pinned")).id;
    world.ask(Request::Pin(vec![pinned]));
    world.preferences(r#"{"memory_only": true}"#);
    let status = world.ask(Request::Reload);
    assert!(status.has_history_in_memory && status.not_moved.is_none());
    assert!(!world.is_in_the_data("before-marker") && !world.places.history().exists());
    world.copy(text("after-marker"));
    assert!(!world.is_in_the_data("after-marker"));
    assert_eq!(world.texts(), ["after-marker", "pinned", "before-marker"]);
    let status = json(&world, &["status", "--json"]);
    assert_eq!(status["history_in_memory"], true);

    // The daemon crashes in the same session.
    world.stop();
    assert_eq!(
        world.texts().len(),
        3,
        "the hand reads it without the daemon"
    );
    world.start();
    assert_eq!(world.texts(), ["after-marker", "pinned", "before-marker"]);

    // Without preferences that can be read, nothing moves.
    fs::write(
        world.path("config/Colony/Tachy/preferences/preferences.json"),
        "{ not json",
    )
    .unwrap();
    world.stop();
    world.start();
    assert!(world.ask(Request::Status).has_history_in_memory);

    // The user cleared it with the daemon stopped, then wants the disk back.
    world.stop();
    assert_eq!(run(&world, &["clear"]).0, Some(0));
    world.preferences("{}");
    world.start();
    world.copy(text("on the disk"));
    assert!(world.is_in_the_data("on the disk"));
    assert!(!world.places.history_in_memory().unwrap().exists());
    assert_eq!(world.texts(), ["on the disk", "pinned"]);
}

#[test]
fn a_history_that_cannot_go_back_to_the_disk_says_so_and_tries_again() {
    let mut world = World::quiet(Protocol::Ext);
    world.preferences(r#"{"memory_only": true}"#);
    world.start();
    world.copy(text("kept"));
    let folder = world.places.history();
    let folder = folder.parent().unwrap();
    // A file is in the way.
    let _ = fs::remove_dir_all(folder);
    fs::write(folder, "").unwrap();
    world.preferences("{}");
    let status = world.ask(Request::Reload);
    assert!(status.not_moved.is_some() && status.has_history_in_memory);
    assert_eq!(world.texts(), ["kept"]);
    fs::remove_file(folder).unwrap();
    let status = world.ask(Request::Reload);
    assert!(status.not_moved.is_none() && !status.has_history_in_memory);
    assert_eq!(world.texts(), ["kept"]);
}

#[test]
fn a_shorter_life_for_pictures_leaves_the_texts() {
    let world = World::new();
    let old = world.copy(text("old text")).id;
    let picture = world.copy(vec![("image/png", bytes(png(9, 9)))]).id;
    for card in [old, picture] {
        world.age(card, 7200);
    }
    world.copy(text("last"));
    world.preferences(r#"{"hours": 24, "picture_hours": 1, "file_hours": 24}"#);
    world.ask(Request::Reload);
    assert_eq!(world.texts(), ["last", "old text"]);
}

#[test]
fn a_card_gets_a_name_and_a_pinned_one_a_place() {
    let world = World::new();
    let [a, b] = ["a", "b"].map(|letter| {
        let card = world.copy(text(letter)).id;
        world.ask(Request::Pin(vec![card]));
        card
    });
    world.ask(Request::Name(a, "  Une\nadresse ".into()));
    world.ask(Request::SwapPins(a, b));
    let cards = world.cards();
    let card = |id| cards.iter().find(|card| card.id == id).unwrap();
    assert_eq!(card(a).name.as_deref(), Some("Une adresse"));
    assert!(card(b).place < card(a).place);
    world.ask(Request::Name(a, " ".into()));
    assert!(world.cards().iter().all(|card| card.name.is_none()));
    let gone = control::ask(&world.places, Request::SwapPins(a, a));
    assert!(gone.is_ok(), "nothing changes");
}

#[test]
fn a_lock_closes_the_hand_and_ends_the_time_of_the_deleted_cards() {
    let mut world = World::quiet(Protocol::Ext);
    let Some(bus) = bus::Bus::start(&world.path("bus")) else {
        assert!(std::env::var_os("CI").is_none(), "dbus-daemon is missing");
        println!("SKIPPED: dbus-daemon is not installed");
        return;
    };
    bus.add("_32", rustix::process::getuid().as_raw());
    world.start();
    world.copy(text("kept"));
    let card = world.copy(text("erased-marker")).id;
    world.ask(Request::Delete(vec![card]));
    let hand = world.open_hand();
    thread::sleep(LATER);
    bus.set_locked("_32", true);
    ends_well(hand);
    until("the deleted card is erased", || {
        (!world.is_on_the_disk("erased-marker")).then_some(())
    });
    assert_eq!(world.texts(), ["kept"], "the clearing at lock is off");
    let nothing = control::ask(&world.places, Request::Undo);
    assert_eq!(nothing, Err(Refusal::NothingToUndo));
}

#[test]
fn a_card_is_deleted_brought_back_and_named_from_the_hand() {
    let world = World::new();
    world.copy(text("first"));
    world.copy(text("second"));
    let hand = world.open_hand();
    let count = |cards: usize| {
        until("the cards change", || {
            (world.cards().len() == cards).then_some(())
        });
        // For the hand to hear of it.
        thread::sleep(LATER);
    };
    world.press(screen::DELETE, true);
    count(1);
    save(&world.hand().unwrap(), "real-deleted.png");
    world.press_with_control(screen::Z);
    count(2);
    assert_eq!(world.texts(), ["second", "first"]);

    world.press(screen::F2, false);
    for key in [screen::E, screen::N, screen::D] {
        world.press(key, false);
    }
    thread::sleep(LATER);
    world.press(screen::ENTER, false);
    let name = until("the card has its name", || world.cards()[1].name.clone());
    assert_eq!(name, "end");

    // The line of the last minutes, and its answer.
    thread::sleep(LATER);
    world.press_with_control(screen::H);
    thread::sleep(LATER);
    save(&world.hand().unwrap(), "real-forget.png");
    world.press(screen::ENTER, false);
    count(0);
    world.is_emptied();
    world.press(screen::ESCAPE, false);
    ends_well(hand);
}
