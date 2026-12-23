//! Texts with their formatting, and several cards at once.

use super::*;
use std::sync::atomic::Ordering::Relaxed;

const HTML: &str = "text/html";
const RTF: &str = "text/rtf";
/// Every name under which a program asks for a plain text.
const PLAIN: [&str; 5] = [TEXT, "text/plain", "UTF8_STRING", "STRING", "TEXT"];

fn formatted(text: &str, html: &str) -> Copy {
    vec![
        (HTML, bytes(html)),
        (RTF, bytes(format!("{{\\rtf1 {text}}}"))),
        ("text/plain", bytes(text)),
    ]
}

#[test]
fn a_text_is_given_back_with_its_formatting_or_without() {
    let world = World::new();
    let card = world.copy(formatted("bold", "<b>bold</b>"));
    assert!(card.is_formatted);
    assert_eq!(world.desktop.requests(), ["text/plain", HTML, RTF]);
    world.copy(text("newer"));

    world.ask(Request::Take(card.id));
    assert_eq!(world.desktop.paste(HTML), b"<b>bold</b>");
    assert_eq!(world.desktop.paste(RTF), b"{\\rtf1 bold}");
    for name in PLAIN {
        assert_eq!(world.desktop.paste(name), b"bold", "{name}");
    }

    // It is there already, and has to change all the same.
    world.ask(Request::TakePlain(card.id));
    let types = world.desktop.offered().unwrap();
    assert!(
        !types.iter().any(|name| name == HTML || name == RTF),
        "{types:?}"
    );
    assert_eq!(world.desktop.paste(TEXT), b"bold");
    let offers = world.desktop.offers();
    world.ask(Request::TakePlain(card.id));
    assert_eq!(world.desktop.offers(), offers, "nothing to change");
    world.ask(Request::Take(card.id));
    assert_eq!(world.desktop.paste(HTML), b"<b>bold</b>");

    // Its own offers are no new copies.
    assert_eq!(world.texts(), ["bold", "newer"]);
}

#[test]
fn the_formatting_comes_back_with_a_program_that_has_ended() {
    let world = World::new();
    let editor = program();
    world.hyprland.focus("org.example.Editor", editor.id());
    world.copy(formatted("kept", "<i>kept</i>"));
    end(editor);
    world.desktop.empty();
    until("the copy is back", || world.desktop.offered());
    assert_eq!(world.desktop.paste(HTML), b"<i>kept</i>");
    assert_eq!(world.desktop.paste("text/plain"), b"kept");
}

#[test]
fn formatting_that_does_not_come_costs_a_moment_and_no_card() {
    let world = World::new();
    let large = "x".repeat(1_000_001);
    for (number, html) in [
        Reply::Half(b"<b>".to_vec()),
        Reply::Endless,
        bytes(large),
        bytes(""),
    ]
    .into_iter()
    .enumerate()
    {
        let words = format!("text {number}");
        let start = Instant::now();
        let card = world.copy(vec![(HTML, html), (TEXT, bytes(&words))]);
        assert!(!card.is_formatted, "{number}");
        assert!(start.elapsed() < Duration::from_secs(2), "{number}");
        assert_eq!(world.texts()[0], words);
    }
    // As large as it can be.
    let large = "x".repeat(1_000_000);
    let card = world.copy(vec![(HTML, bytes(&large)), (TEXT, bytes("large"))]);
    assert!(card.is_formatted && card.bytes == 1_000_005);
}

/// The HTML tells that it is a text, and its start was read by then.
#[test]
fn the_formatting_of_a_spreadsheet_is_whole() {
    let world = World::new();
    let table = format!("<table>{}</table>", "<td>12</td>".repeat(20_000));
    let card = world.copy(vec![
        (HTML, bytes(&table)),
        (TEXT, bytes("12")),
        ("image/png", bytes(png(30, 10))),
    ]);
    assert!(card.is_formatted);
    assert_eq!(world.desktop.requests(), [HTML, TEXT]);
    world.copy(text("newer"));
    world.ask(Request::Take(card.id));
    assert!(world.desktop.paste(HTML) == table.as_bytes());

    // The HTML of a picture is no formatting.
    let card = world.copy(vec![
        (HTML, bytes("<img src=a>")),
        (TEXT, bytes("https://example.org/a.png")),
        ("image/png", bytes(png(31, 10))),
    ]);
    assert!(!card.is_formatted);
}

impl World {
    fn next(&self) -> Result<Status, Refusal> {
        control::ask(&self.places, Request::Next { plain: false })
    }

    /// Makes a pile of these cards, whose first one a `next` pastes.
    fn pile_to_paste(&self, cards: &[CardId]) -> Status {
        self.ask(Request::Pile {
            cards: cards.to_vec(),
            plain: false,
            pastes: true,
        })
    }

    /// What was on the clipboard at each of these pastes, in order.
    fn pasted(&self, count: usize) -> Vec<String> {
        until("everything is pasted", || {
            let pasted = self.hyprland.pasted.lock().unwrap();
            (pasted.len() >= count).then(|| pasted.clone())
        })
    }

    /// From now on, each shortcut that Tachy sends reads the clipboard as a window
    /// does: a moment later.
    fn read_what_is_pasted(&self) {
        self.read_what_is_pasted_after(60);
    }

    /// The same with a window that is busy for so many milliseconds.
    fn read_what_is_pasted_after(&self, busy: u64) {
        let desktop = self.desktop.clone();
        *self.hyprland.pastes.lock().unwrap() = Some(Box::new(move || {
            thread::sleep(Duration::from_millis(busy));
            let text = desktop.paste_any();
            String::from_utf8_lossy(&text).into_owned()
        }));
    }
}

#[test]
fn a_pile_is_pasted_in_the_order_of_the_copies() {
    let world = World::new();
    world.hyprland.focus("firefox", std::process::id());
    world.read_what_is_pasted();
    world.copy(text("before"));
    assert_eq!(world.next(), Err(Refusal::NoPile));

    let status = world.ask(Request::Collect);
    let pile = status.pile.unwrap();
    assert_eq!((pile.left, pile.collects), (0, true));
    for word in ["one", "two", "one"] {
        world.copy(text(word));
        thread::sleep(Duration::from_millis(200));
    }
    let secret = vec![(TEXT, bytes("hunter2-marker")), (SECRET, bytes(""))];
    assert_eq!(world.copy_in_vain(secret), NotKept::Secret);
    assert_eq!(world.copy_in_vain(text("")), NotKept::Emptied);
    let pile = world.ask(Request::Status).pile.unwrap();
    assert_eq!((pile.left, pile.left_out), (3, 1));
    // The order of the cards, which has every text once.
    assert_eq!(world.texts(), ["one", "two", "before"]);

    let lefts: Vec<_> = (0..3)
        .map(|_| world.next().unwrap().pile.map(|pile| pile.left))
        .collect();
    assert_eq!(lefts, [Some(2), Some(1), None]);
    assert_eq!(world.pasted(3), ["one", "two", "one"]);
    assert_eq!(world.next(), Err(Refusal::NoPile));
    assert_eq!(
        world.desktop.paste(TEXT),
        b"one",
        "the last one stays there"
    );
    assert_eq!(world.texts(), ["one", "two", "before"], "none became new");
    let orders = world.hyprland.orders.lock().unwrap();
    assert!(orders.iter().all(|order| order.contains("0x55d1f0")));
}

#[test]
fn quick_orders_wait_until_the_window_has_read_each_card() {
    for busy in [60, 400, 1000] {
        let world = World::new();
        world.hyprland.focus("firefox", std::process::id());
        world.read_what_is_pasted_after(busy);
        let cards = ["one", "two", "three"].map(|word| world.copy(text(word)).id);
        let status = world.pile_to_paste(&cards);
        assert_eq!(status.on_clipboard, Some(cards[0]), "ready for Ctrl+V too");
        thread::scope(|scope| {
            for _ in 0..3 {
                scope.spawn(|| world.next().unwrap());
                thread::sleep(Duration::from_millis(15));
            }
        });
        assert_eq!(world.pasted(3), ["one", "two", "three"], "{busy} ms");
    }
}

/// As Wine does: it takes each copy at once, and pastes that.
#[test]
fn a_window_that_never_asks_does_not_hold_the_pile() {
    let world = World::new();
    world.hyprland.focus("game.exe", std::process::id());
    let cards = ["one", "two"].map(|word| world.copy(text(word)).id);
    world.pile_to_paste(&cards);
    let start = Instant::now();
    world.next().unwrap();
    assert!(start.elapsed() < Duration::from_secs(1), "nobody waits");
    let pile = world.ask(Request::Status).pile.unwrap();
    assert_eq!((pile.left, pile.next), (1, Some(cards[1])));
    world.next().unwrap();
    assert_eq!(world.ask(Request::Status).pile, None);
}

#[test]
fn a_program_that_never_reads_holds_no_other() {
    let world = World::new();
    let large = "x".repeat(2_000_000);
    let card = world.copy(text(&large));
    world.copy(text("newer"));
    world.ask(Request::Take(card.id));
    let _stuck = world.desktop.ask_and_never_read(TEXT);
    assert_eq!(world.desktop.paste(TEXT).len(), large.len());
}

#[test]
fn a_pile_is_pasted_without_its_formatting_on_demand() {
    let world = World::new();
    let cards = ["one", "two", "three"]
        .map(|word| world.copy(formatted(word, &format!("<b>{word}</b>"))).id);
    let has_html = |world: &World| {
        let types = world.desktop.offered().unwrap();
        types.iter().any(|name| name == HTML)
    };
    world.hyprland.focus("firefox", std::process::id());
    world.pile_to_paste(&cards);
    assert!(has_html(&world));
    control::ask(&world.places, Request::Next { plain: true }).unwrap();
    assert!(!has_html(&world));
    world.next().unwrap();
    assert_eq!(world.desktop.paste(HTML), b"<b>two</b>");
    world.ask(Request::EndPile);

    world.ask(Request::Pile {
        cards: cards.to_vec(),
        plain: true,
        pastes: false,
    });
    for word in ["one", "two", "three"] {
        assert!(!has_html(&world));
        assert_eq!(world.desktop.paste(TEXT), word.as_bytes());
        let _ = world.next();
    }
}

/// Three copies wait already when the user chooses other cards in the hand.
#[test]
fn cards_that_are_chosen_join_the_pile_that_is_open() {
    let world = World::new();
    world.hyprland.focus("firefox", std::process::id());
    world.read_what_is_pasted();
    let old = ["old", "older"].map(|word| world.copy(text(word)).id);
    world.ask(Request::Collect);
    world.copy(text("one"));
    world.copy(text("two"));
    let offers = world.desktop.offers();
    let status = world.ask(Request::Pile {
        cards: old.to_vec(),
        plain: false,
        pastes: false,
    });
    let pile = status.pile.unwrap();
    assert_eq!((pile.left, pile.collects), (4, true));
    assert_eq!(world.desktop.offers(), offers, "the clipboard stays");
    world.copy(text("three"));
    for _ in 0..5 {
        world.next().unwrap();
    }
    assert_eq!(world.pasted(5), ["one", "two", "old", "older", "three"]);
}

#[test]
fn a_window_that_is_gone_holds_the_pile() {
    let world = World::new();
    let cards = ["one", "two"].map(|word| world.copy(text(word)).id);
    world.pile_to_paste(&cards);
    // Nothing has the keyboard.
    assert_eq!(world.next(), Err(Refusal::NoWindow));
    // The window closes while the card is on its way.
    world.hyprland.focus("firefox", std::process::id());
    world.hyprland.refuses.store(true, Relaxed);
    assert_eq!(world.next(), Err(Refusal::NoWindow));
    let pile = world.ask(Request::Status).pile.unwrap();
    assert_eq!((pile.left, pile.next), (2, Some(cards[0])));
    world.hyprland.refuses.store(false, Relaxed);
    world.read_what_is_pasted();
    world.next().unwrap();
    world.next().unwrap();
    assert_eq!(world.pasted(2), ["one", "two"]);

    // One step back, after the end too.
    let pile = world.ask(Request::Back).pile.unwrap();
    assert_eq!((pile.left, pile.next), (1, Some(cards[1])));
    world.next().unwrap();
    assert_eq!(world.pasted(3), ["one", "two", "two"]);
}

#[test]
fn a_pile_outlives_the_daemon_and_not_a_lock_nor_a_clearing() {
    let mut world = World::new();
    world.hyprland.focus("firefox", std::process::id());
    world.ask(Request::Collect);
    world.copy(text("one"));
    world.copy(text("two"));
    world.stop();
    world.start();
    // The copy that is there was counted already.
    until("the present copy is known", || {
        world.ask(Request::Status).on_clipboard
    });
    let pile = world.ask(Request::Status).pile.unwrap();
    assert_eq!((pile.left, pile.collects), (2, true));
    world.copy(text("three"));
    assert_eq!(world.ask(Request::Status).pile.unwrap().left, 3);

    let last = world.cards()[0].id;
    world.ask(Request::Delete(vec![last]));
    assert_eq!(world.ask(Request::Status).pile.unwrap().left, 2);
    world.ask(Request::Undo);
    assert_eq!(world.ask(Request::Status).pile.unwrap().left, 3);
    // Everything of it goes, and it still takes what comes.
    let status = world.ask(Request::Clear);
    assert_eq!(status.pile.unwrap().left, 0);
    world.copy(text("four"));
    assert_eq!(world.ask(Request::Status).pile.unwrap().left, 1);
    assert_eq!(world.ask(Request::EndPile).pile, None);
    assert!(!world.path("run/tachy/pile").exists());
    assert_eq!(
        control::ask(&world.places, Request::Back),
        Err(Refusal::NoPile)
    );
}

#[test]
fn a_slow_copy_keeps_its_place_in_the_pile() {
    let world = World::new();
    world.hyprland.focus("firefox", std::process::id());
    world.read_what_is_pasted();
    world.copy(text("before"));
    world.ask(Request::Collect);
    let slow = Reply::Slowly(Duration::from_millis(500), b"slow".to_vec());
    world.desktop.copy(vec![(TEXT, slow)]);
    thread::sleep(Duration::from_millis(100));
    world.desktop.copy(text("quick"));
    until("the quick one is kept", || {
        (world.cards().len() == 2).then_some(())
    });
    assert_eq!(world.next(), Err(Refusal::PileComing));
    until("the slow one is kept", || {
        (world.cards().len() == 3).then_some(())
    });
    world.next().unwrap();
    world.next().unwrap();
    assert_eq!(world.pasted(2), ["slow", "quick"]);
}

#[test]
fn elsewhere_the_pile_only_fills_the_clipboard() {
    let mut world = World::quiet(Protocol::Wlr);
    fs::remove_dir_all(world.path("run/hypr")).unwrap();
    world.start_with(|daemon| {
        daemon.env_remove("HYPRLAND_INSTANCE_SIGNATURE");
        daemon.env("XDG_CURRENT_DESKTOP", "sway");
    });
    let cards = ["one", "two"].map(|word| world.copy(text(word)).id);
    // The first one is there, and the user pastes it.
    world.ask(Request::Pile {
        cards: cards.to_vec(),
        plain: false,
        pastes: false,
    });
    assert_eq!(world.desktop.paste_any(), b"one");
    world.next().unwrap();
    assert_eq!(world.desktop.paste_any(), b"two");
    assert_eq!(world.next(), Err(Refusal::NoPile));
}

#[test]
fn the_commands_of_the_pile_say_what_is_left() {
    let world = World::new();
    world.hyprland.focus("firefox", std::process::id());
    let say = |arguments: &[&str]| {
        let output = world.command(arguments[0]).args(&arguments[1..]).output();
        let output = output.unwrap();
        let said = [output.stdout, output.stderr].concat();
        (output.status.success(), String::from_utf8(said).unwrap())
    };
    let is = |(is_well, said): (bool, String), well, words: &str| {
        assert!(is_well == well && said.contains(words), "{said}");
    };
    is(say(&["next"]), false, "No pile");
    is(say(&["collect"]), true, "every copy joins it");
    is(say(&["back"]), false, "Nothing of the pile");
    world.copy(text("one"));
    world.copy(text("two"));
    is(say(&["status"]), true, "2 cards are left in the pile");
    is(say(&["next"]), true, "Pasted. 1 card is left");
    is(say(&["back"]), true, "2 cards are left");
    let pile = json(&world, &["status", "--json"])["pile"].clone();
    assert_eq!(
        (&pile["left"], &pile["collects"]),
        (&2.into(), &true.into())
    );
    is(say(&["collect", "--stop"]), true, "no pile any more");
    is(say(&["next"]), false, "No pile");
    world.ask(Request::Pause);
    is(say(&["collect"]), false, "paused");
}

/// The tab is a program of its own, which the daemon starts.
#[test]
fn a_tab_shows_the_pile_for_as_long_as_there_is_one() {
    let world = World::new();
    world.hyprland.focus("firefox", std::process::id());
    world.ask(Request::Collect);
    // Its surface has the name of the hand.
    let shown = until("the tab is there", || world.hand());
    save(&shown, "real-tab-empty.png");
    assert!((470..700).contains(&shown.width) && shown.height < 80);
    world.desktop.on_screen(|screen| {
        assert!(screen.is_anchored("tachy", &[Anchor::Bottom]));
        assert!(!screen.is_exclusive("tachy"), "the keyboard stays below");
    });
    let changes =
        |what: &str, before: &Picture| until(what, || world.hand().filter(|now| now != before));
    world.copy(text("the first of the pile"));
    let shown = changes("the tab shows the first card", &shown);
    save(&shown, "real-tab.png");
    world.next().unwrap();
    until("the tab is gone", || world.hand().is_none().then_some(()));

    // The next pile has one too, even right after.
    let card = world.cards()[0].id;
    world.pile_to_paste(&[card, card]);
    until("the tab is back", || world.hand());
    world.ask(Request::EndPile);
    world.ask(Request::Collect);
    thread::sleep(Duration::from_secs(1));
    until("the tab of the new pile is there", || world.hand());
    world.ask(Request::EndPile);
    until("the tab is gone for good", || {
        world.hand().is_none().then_some(())
    });
}

#[test]
fn cards_deleted_together_come_back_with_one_undo() {
    let world = World::new();
    let cards = ["one", "two", "three"].map(|word| world.copy(text(word)).id);
    world.ask(Request::Pin(vec![cards[0], cards[1]]));
    let status = world.ask(Request::Delete(vec![cards[2], cards[0]]));
    assert_eq!(status.deleted.unwrap().cards, [cards[2], cards[0]]);
    assert_eq!(world.texts(), ["two"]);
    let status = world.ask(Request::Undo);
    assert_eq!(status.deleted, None);
    assert_eq!(
        status.on_clipboard,
        Some(cards[2]),
        "its program has it still"
    );
    assert_eq!(world.texts(), ["three", "two", "one"]);
    let pinned = |world: &World| {
        let cards = world.cards().into_iter();
        cards.map(|card| card.pinned).collect::<Vec<_>>()
    };
    assert_eq!(pinned(&world), [false, true, true]);

    // One of them is copied again: the undo brings the other one only.
    world.ask(Request::Delete(vec![cards[2], cards[1]]));
    world.copy(text("three"));
    let status = world.ask(Request::Status);
    assert_eq!(status.deleted.unwrap().cards, [cards[1]]);
    world.ask(Request::Undo);
    world.ask(Request::Unpin(cards.to_vec()));
    assert_eq!(pinned(&world), [false; 3]);
    let nobody: CardId = "1".parse().unwrap();
    let missing = control::ask(&world.places, Request::Delete(vec![nobody]));
    assert_eq!(missing, Err(Refusal::NoCard));
}

#[test]
fn texts_are_taken_together_from_the_hand() {
    let world = World::new();
    world.hyprland.focus("firefox", std::process::id());
    for word in ["one\n", "two", "three"] {
        world.copy(text(word));
    }
    let hand = world.open_hand();
    // From the second card to the third.
    world.press(screen::RIGHT, true);
    world.press(screen::ENTER, false);
    ends_well(hand);
    assert_eq!(world.desktop.paste(TEXT), b"two\none\n");
    assert_eq!(world.texts()[0], "two\none\n", "it has a card of its own");
    assert_eq!(world.cards().len(), 4);
    assert!(world.hyprland.orders.lock().unwrap().is_empty());
}

#[test]
fn a_text_and_a_picture_become_a_pile_from_the_hand() {
    let world = World::new();
    world.hyprland.focus("firefox", std::process::id());
    world.copy(text("one"));
    world.copy(vec![("image/png", bytes(png(20, 20)))]);
    world.copy(text("three"));
    let hand = world.open_hand();
    world.press(screen::RIGHT, true);
    // Shift+Enter pastes the first one, and no other.
    world.press(screen::ENTER, true);
    ends_well(hand);
    assert_eq!(world.desktop.paste("image/png"), png(20, 20));
    assert_eq!(world.hyprland.orders.lock().unwrap().len(), 1);
    let pile = world.ask(Request::Status).pile.unwrap();
    assert_eq!((pile.left, pile.collects), (1, false));
    world.next().unwrap();
    assert_eq!(world.desktop.paste_any(), b"one");
}

/// Without a line in the configuration of the desktop.
#[test]
fn a_pile_is_made_and_pasted_with_the_hand_alone() {
    let world = World::new();
    world.hyprland.focus("firefox", std::process::id());
    world.read_what_is_pasted();
    for word in ["three", "two"] {
        world.copy(text(word));
    }
    world.copy(vec![("image/png", bytes(png(20, 20)))]);
    world.copy(text("newer"));
    let hand = world.open_hand();
    world.press(screen::RIGHT, true);
    world.press(screen::RIGHT, true);
    world.press(screen::ENTER, false);
    ends_well(hand);
    // The user pastes this one.
    assert_eq!(world.desktop.paste("image/png"), png(20, 20));
    assert!(world.hyprland.orders.lock().unwrap().is_empty());
    assert_eq!(world.ask(Request::Status).pile.unwrap().left, 2);
    for (word, left) in [("two", Some(1)), ("three", None)] {
        let hand = world.open_hand();
        // It has to hear of the pile.
        thread::sleep(LATER);
        world.press_with_control(screen::N);
        ends_well(hand);
        assert_eq!(world.pasted(1).pop().unwrap(), word);
        world.hyprland.pasted.lock().unwrap().clear();
        let pile = world.ask(Request::Status).pile;
        assert_eq!(pile.map(|pile| pile.left), left);
    }
}

/// The hand and the tab name the shortcut from then on.
#[test]
fn the_shortcut_of_the_next_card_is_known_once_it_was_used() {
    use tachy::engine::places::Known;
    let world = World::new();
    let run = |arguments: &[&str]| {
        let mut command = world.command("next");
        command.args(arguments).output().unwrap()
    };
    run(&[]);
    assert!(!world.places.knows(Known::NextShortcut), "from a terminal");
    run(&["--notify"]);
    assert!(world.places.knows(Known::NextShortcut));
}

#[test]
fn files_are_taken_together_without_those_that_are_gone() {
    let world = World::new();
    fs::write(world.path("a"), "").unwrap();
    fs::write(world.path("b"), "").unwrap();
    let list = |names: &[&str]| {
        let root = world.folder.path().display();
        let files = names.iter().map(|name| format!("\nfile://{root}/{name}"));
        let list = format!("copy{}", files.collect::<String>());
        vec![("x-special/gnome-copied-files", bytes(list))]
    };
    world.copy(list(&["b", "gone"]));
    world.copy(list(&["a", "b"]));
    world.copy(text("newer"));
    let hand = world.open_hand();
    world.press(screen::RIGHT, true);
    world.press(screen::ENTER, false);
    ends_well(hand);
    let root = world.folder.path().display();
    let expected = format!("file://{root}/a\r\nfile://{root}/b\r\n");
    assert_eq!(world.desktop.paste("text/uri-list"), expected.as_bytes());
}
