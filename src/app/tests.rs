//! What the hand does with the keyboard, the pointer and the answers of the
//! daemon. The tasks go to a daemon of the test, or nowhere.

mod keeping;
mod lifting;

use super::demo::{self, OVERLAY, app, id, opening, refused_copy, with, with_globals};
use super::driver::Driver;
use super::{App, Edit, HISTORY, How, Message, Tone, Turn, Wanted};
use crate::engine::StorageProblem;
use crate::engine::control::{Became, HiddenCard, LastCopy, NotKept, Refusal, Request, Status};
use crate::engine::history;
use crate::engine::places::Known;
use crate::engine::search::Words;
use crate::engine::service::State as Service;
use crate::engine::{Card, Places};
use crate::i18n::t;
use crate::preferences;
use crate::preferences::tests::Folder;
use crate::ui::faces::Face;
use crate::ui::zoom::Move;
use colony_ui::preferences::Change;
use colony_ui::{FontSize, set_reduced_motion};
use iced::keyboard::key::{Code, Named, Physical};
use iced::keyboard::{self, Key, Location, Modifiers};

/// Without motion, everything is in its place after a few frames.
fn on_screen(app: App) -> Driver {
    set_reduced_motion(true);
    let mut driver = Driver::new(app, 1160.0, 560.0);
    driver.wait(0.05);
    driver
}

/// Every kind of card in the order of the copies: none is pinned.
fn full_hand() -> Vec<Card> {
    let loose = |card| Card {
        pinned: false,
        ..card
    };
    demo::full_hand().into_iter().map(loose).collect()
}

fn raised(driver: &Driver) -> i64 {
    driver.app.deck.chosen_card().unwrap().id.number()
}

fn words(app: &App) -> String {
    app.state_line().words
}

#[test]
fn the_hand_opens_on_the_card_before_the_one_a_paste_gives() {
    with_globals(|| {
        let opened = app(demo::hand());
        assert_eq!(opened.chosen(), 1);

        // The first card is not on the clipboard any more: it is the one to
        // take.
        let emptied = [
            Message::Read(Ok(Some(demo::hand()))),
            Message::Heard(Ok(Status::default())),
        ];
        assert_eq!(with(opening(OVERLAY), emptied).chosen(), 0);

        // In the other order, and once the user has moved.
        let status = Status {
            on_clipboard: Some(id(1)),
            ..Status::default()
        };
        let late = [
            Message::Heard(Ok(status.clone())),
            Message::Read(Ok(Some(demo::hand()))),
        ];
        let mut driver = on_screen(with(opening(OVERLAY), late));
        assert_eq!(raised(&driver), 2);
        driver.named(Named::ArrowRight, Code::ArrowRight);
        let _ = driver.app.update(Message::Heard(Ok(status)));
        assert_eq!(raised(&driver), 3);
    });
}

#[test]
fn keys_move_in_the_hand_and_stop_at_its_ends() {
    with_globals(|| {
        let mut driver = on_screen(app(full_hand()));
        for (key, code, expected) in [
            (Named::ArrowRight, Code::ArrowRight, 3),
            (Named::PageDown, Code::PageDown, 8),
            (Named::ArrowLeft, Code::ArrowLeft, 7),
            (Named::End, Code::End, 17),
            (Named::ArrowRight, Code::ArrowRight, 17),
            (Named::Home, Code::Home, 1),
            (Named::PageUp, Code::PageUp, 1),
        ] {
            driver.named(key, code);
            assert_eq!(raised(&driver), expected, "{key:?}");
        }
        driver.point_at(500.0, 420.0);
        driver.wheel(-2.0);
        assert_eq!(raised(&driver), 3, "the wheel goes down in time");
        driver.wheel(1.0);
        assert_eq!(raised(&driver), 2);
    });
}

#[test]
fn letters_search_and_escape_gives_the_hand_back() {
    with_globals(|| {
        let texts = [
            "",
            "cargo test --locked",
            "capture",
            "github",
            "#ff7c1e",
            "xion",
        ];
        let indexed = Message::Indexed(Ok(demo::index(&texts)));
        let mut driver = on_screen(with(app(demo::hand()), [indexed]));
        driver.write("GIT");
        assert_eq!(driver.app.deck.typed(), "GIT");
        assert_eq!(raised(&driver), 3);
        driver.named(Named::Backspace, Code::Backspace);
        assert_eq!(driver.app.deck.typed(), "GI");
        // A digit that is typed during a search belongs to it.
        driver.press(Key::Character("&".into()), Code::Digit1, Modifiers::empty());
        assert_eq!(driver.app.deck.typed(), "GI&");
        assert!(driver.app.deck.chosen_card().is_none());
        driver.press(
            Key::Named(Named::Backspace),
            Code::Backspace,
            Modifiers::COMMAND,
        );
        assert_eq!(driver.app.deck.typed(), "");

        driver.write("xion");
        driver.named(Named::Escape, Code::Escape);
        assert_eq!(driver.app.deck.typed(), "");
        assert_eq!(raised(&driver), 5, "the card that was found stays raised");
        assert!(!driver.app.is_leaving);
        driver.named(Named::Escape, Code::Escape);
        assert!(driver.app.is_leaving);
    });
}

#[test]
fn a_pinned_card_is_deleted_the_second_time_only() {
    with_globals(|| {
        let mut cards = demo::hand();
        cards[1].pinned = true;
        let mut driver = on_screen(app(cards));
        // From the last copy to the pinned card on its left.
        assert_eq!(raised(&driver), 3);
        driver.named(Named::Home, Code::Home);
        assert_eq!(raised(&driver), 1);
        driver.named(Named::ArrowLeft, Code::ArrowLeft);
        let delete = |driver: &mut Driver| {
            driver.press(Key::Named(Named::Delete), Code::Delete, Modifiers::SHIFT);
        };
        delete(&mut driver);
        assert_eq!(words(&driver.app), t("delete_pinned"));
        assert_eq!(driver.app.about_to_delete, [id(2)]);
        // Another card takes the question away.
        driver.named(Named::ArrowRight, Code::ArrowRight);
        assert_eq!(driver.app.about_to_delete, []);
        driver.named(Named::ArrowLeft, Code::ArrowLeft);
        delete(&mut driver);
        assert_eq!(driver.app.about_to_delete, [id(2)], "asked again");
        delete(&mut driver);
        assert_eq!(driver.app.about_to_delete, [], "and done");
    });
}

#[test]
fn a_click_takes_a_card() {
    with_globals(|| {
        set_reduced_motion(true);
        let mut driver = on_screen(app(demo::hand()));
        driver.click(620.0, 420.0);
        assert_eq!(raised(&driver), 3);
        assert!(!driver.app.is_leaving, "it waits for the daemon");
        let taken = Message::Answered(Request::Take(id(3)), Ok(Status::default()));
        let _ = driver.app.update(taken);
        assert!(driver.app.is_leaving);
    });
}

#[test]
fn a_card_goes_to_the_window_below_only_when_it_was_asked() {
    with_globals(|| {
        let take = |modifiers| {
            let mut driver = on_screen(app(demo::hand()));
            driver.press(Key::Named(Named::Enter), Code::Enter, modifiers);
            let taken = Message::Answered(Request::Take(id(2)), Ok(Status::default()));
            let _ = driver.app.update(taken);
            driver.app.ending().paste.take()
        };
        assert_eq!(take(Modifiers::empty()), None);
        assert_eq!(take(Modifiers::SHIFT), Some(demo::hand()[1].face.clone()));
    });
}

#[test]
fn enter_can_paste_and_shift_enter_copy() {
    with_globals(|| {
        let on_enter = || {
            let mut app = app(demo::hand());
            app.prefs.enter_pastes = true;
            on_screen(app)
        };
        let pastes = |act: &dyn Fn(&mut Driver)| {
            let mut driver = on_enter();
            act(&mut driver);
            driver.app.pastes
        };
        let enter = |modifiers| {
            pastes(&|driver| {
                driver.press(Key::Named(Named::Enter), Code::Enter, modifiers);
            })
        };
        let digit = |modifiers| {
            pastes(&|driver| {
                driver.press(Key::Character("é".into()), Code::Digit2, modifiers);
            })
        };
        assert!(enter(Modifiers::empty()) && enter(Modifiers::COMMAND));
        assert!(!enter(Modifiers::SHIFT) && !enter(Modifiers::COMMAND | Modifiers::SHIFT));
        assert!(digit(Modifiers::empty()) && digit(Modifiers::ALT));
        assert!(!digit(Modifiers::ALT | Modifiers::SHIFT));
        assert!(pastes(&|driver| driver.click(620.0, 420.0)));
        // The button says that it copies.
        assert!(!pastes(&|driver| {
            let _ = driver.app.update(Message::Take { plain: false });
        }));

        assert_eq!(words(&on_enter().app), t("hint_paste_first"));
        // Where nothing can be pasted, the setting changes nothing.
        let mut driver = on_enter();
        driver.app.can_paste = false;
        assert_eq!(words(&driver.app), t("hint_copy"));
        driver.press(Key::Named(Named::Enter), Code::Enter, Modifiers::empty());
        assert!(!driver.app.pastes);
    });
}

#[test]
fn a_card_that_cannot_be_taken_keeps_the_hand_open_and_says_why() {
    with_globals(|| {
        let mut driver = on_screen(app(demo::hand()));
        driver.press(Key::Named(Named::Enter), Code::Enter, Modifiers::SHIFT);
        let refused = Message::Answered(Request::Take(id(2)), Err(Refusal::NoCard));
        let _ = driver.app.update(refused);
        let line = driver.app.state_line();
        assert_eq!(
            (line.tone, line.words.as_str()),
            (Tone::Error, t("refusal_no_card"))
        );
        assert!(!driver.app.is_leaving && !driver.app.pastes);
        // Nothing was asked, so Escape closes at once.
        driver.named(Named::Escape, Code::Escape);
        assert!(driver.app.is_leaving);
    });
}

#[test]
fn a_card_taken_while_the_service_is_stopped_starts_it_first() {
    with_globals(|| {
        let stopped = [
            Message::Service(Ok(Service::Stopped)),
            Message::Heard(Err(Refusal::NotRunning)),
        ];
        let take = |app: App| {
            let refused = Message::Answered(Request::Take(id(3)), Err(Refusal::NotRunning));
            with(app, [refused])
        };
        let app = take(with(app(demo::hand()), stopped));
        assert_eq!(app.turn, Some(Turn::On));
        assert_eq!(app.wanted, Some(Wanted::Request(Request::Take(id(3)))));
        assert_eq!(words(&app), t("step_starting"));

        // It cannot start: the reason shows, and nothing is asked again.
        let failed = Message::Service(Err("La raison.".into()));
        let app = with(app, [failed]);
        assert_eq!(words(&app), "La raison.");
        assert_eq!((&app.wanted, app.turn), (&None, None));

        // Something else was done while it started.
        let mut driver = on_screen(take(app));
        driver.named(Named::ArrowRight, Code::ArrowRight);
        assert_eq!(driver.app.wanted, None);
    });
}

/// The first gesture after an update: the hand opens, and Enter follows while the
/// daemon of the older version gives way.
#[cfg(target_os = "linux")]
#[test]
fn a_card_taken_while_the_daemon_changes_is_taken_from_the_new_one() {
    with_globals(|| {
        let free = || Message::Offered(Some(vec!["text/plain".into()]));
        let old = [Message::Heard(Ok(Status::default())), free()];
        let mut driver = on_screen(with(app(demo::hand()), old));
        assert_eq!(driver.app.turn, Some(Turn::Again));
        driver.press(Key::Named(Named::Enter), Code::Enter, Modifiers::SHIFT);
        let gone = Message::Heard(Err(Refusal::NotRunning));
        let mut app = with(driver.app, [gone]);
        assert_eq!(app.wanted, Some(Wanted::Request(Request::Take(id(2)))));
        assert_eq!(words(&app), t("state_restarting"));
        assert_eq!(absent(&app), None, "nothing is wrong");
        app = with(app, [Message::Service(Ok(Service::Active))]);
        assert_eq!((&app.wanted, app.turn), (&None, None));
        let taken = Message::Answered(Request::Take(id(2)), Ok(current(Status::default())));
        app = with(app, [taken]);
        assert!(app.is_leaving);
        assert!(app.ending().paste.is_some(), "it is still to be pasted");

        // In the other order the older one has the card, and must not end.
        let old = Message::Heard(Ok(Status::default()));
        let mut driver = on_screen(with(super::demo::app(demo::hand()), [old]));
        driver.named(Named::Enter, Code::Enter);
        assert_eq!(with(driver.app, [free()]).turn, None);
    });
}

#[test]
fn a_daemon_that_does_not_know_a_request_can_be_restarted() {
    with_globals(|| {
        let old = Refusal::OtherVersion(String::new());
        let refused = Message::Answered(Request::Skip, Err(old));
        let line = with(app(demo::hand()), [refused]).state_line();
        assert!(line.words.contains("0.1.0"), "{}", line.words);
        assert!(matches!(line.actions[..], [(_, Message::Restart)]));
    });
}

#[test]
fn enter_waits_for_a_search_that_is_not_over() {
    with_globals(|| {
        let mut driver = on_screen(app(demo::hand()));
        driver.write("xion");
        driver.press(Key::Named(Named::Enter), Code::Enter, Modifiers::SHIFT);
        assert_eq!(
            driver.app.wanted,
            Some(Wanted::Found(How {
                paste: true,
                plain: false
            }))
        );
        assert!(!driver.app.pastes, "nothing was asked for yet");
        // Nor is a card deleted that nobody searched for.
        driver.press(Key::Named(Named::Enter), Code::Enter, Modifiers::empty());
        let texts = ["", "cargo", "capture", "github", "#ff7c1e", "xion"];
        let indexed = Message::Indexed(Ok(demo::index(&texts)));
        let _ = driver.app.update(indexed);
        assert_eq!(raised(&driver), 5);
        assert_eq!(driver.app.wanted, None);

        // The texts cannot be read: Enter takes nothing.
        let mut driver = on_screen(app(demo::hand()));
        driver.write("xion");
        driver.named(Named::Enter, Code::Enter);
        let unread = Message::Indexed(Err(StorageProblem::Lost));
        let _ = driver.app.update(unread);
        driver.named(Named::Enter, Code::Enter);
        assert!(driver.app.deck.chosen_card().is_none());
        assert_eq!(driver.app.wanted, None);
    });
}

fn current(status: Status) -> Status {
    Status {
        version: env!("CARGO_PKG_VERSION").into(),
        ..status
    }
}

fn refused(reason: NotKept) -> Status {
    current(Status {
        last: refused_copy(reason),
        ..Status::default()
    })
}

/// What the outline before the cards says, if it is there.
fn absent(app: &App) -> Option<(String, String)> {
    let (leaves, _) = app.leaves(history::now());
    match &leaves[0].face {
        Face::Absent { title, words, .. } => Some((title.clone(), words.clone())),
        _ => None,
    }
}

#[test]
fn a_copy_without_a_card_leaves_its_reason_in_the_first_place() {
    with_globals(|| {
        let hand = |status| with(app(demo::hand()), [Message::Heard(Ok(status))]);
        let titles = [
            (NotKept::Secret, "absent_secret"),
            (NotKept::Paused, "absent_paused"),
            (NotKept::Skipped, "absent_skipped"),
            (NotKept::Deleted, "absent_deleted"),
            (NotKept::OtherKind, "absent_other_kind"),
            (NotKept::TooLarge(20_000_000), "absent_too_large"),
            (NotKept::NoAnswer, "absent_no_answer"),
            (NotKept::Storage(StorageProblem::DiskFull), "absent_storage"),
        ];
        for (reason, title) in titles {
            let app = hand(refused(reason.clone()));
            let (said, words) = absent(&app).unwrap();
            assert_eq!(said, t(title));
            assert!(!words.is_empty(), "{reason:?}");
            // It is said once, and the first real card is the one to take.
            assert_eq!(app.state_line().words, t("hint_paste"));
            let (leaves, raised) = app.leaves(history::now());
            assert_eq!((raised, leaves.len()), (1, 6));
            assert_eq!(leaves[1].number, Some(1));
        }
        assert!(
            absent(&hand(refused(NotKept::TooLarge(20_000_000))))
                .unwrap()
                .1
                .contains("20\u{a0}Mo")
        );
        for reason in [NotKept::Blank, NotKept::Emptied] {
            assert_eq!(absent(&hand(refused(reason))), None);
        }
        assert_eq!(absent(&hand(Status::default())), None);

        // A copy that takes long to come, and one that has just begun.
        let reading = |ago| {
            let last = Some(LastCopy {
                at: history::now() - ago,
                became: Became::Reading,
            });
            absent(&hand(current(Status {
                last,
                ..Status::default()
            })))
        };
        assert_eq!(reading(0), None);
        assert_eq!(reading(5).unwrap().0, t("absent_reading"));

        // Its card was hidden: the first card is not the one that goes.
        let taken_back = Some(HiddenCard {
            card: id(9),
            until: history::now() + 8,
        });
        let taken_back = hand(current(Status {
            taken_back,
            last: refused_copy(NotKept::Emptied),
            ..Status::default()
        }));
        let (title, words) = absent(&taken_back).unwrap();
        assert_eq!(title, t("absent_taken_back"));
        assert!(
            words.ends_with("8 s.") || words.ends_with("7 s."),
            "{words}"
        );
    });
}

#[test]
fn the_outline_takes_no_place_among_the_cards() {
    with_globals(|| {
        let app = with(
            app(demo::hand()),
            [Message::Heard(Ok(refused(NotKept::Secret)))],
        );
        let mut driver = on_screen(app);
        assert_eq!(raised(&driver), 1);
        // A click on it does nothing, a click on the next card takes that one.
        driver.click(100.0, 420.0);
        assert_eq!(raised(&driver), 1);
        driver.click(620.0, 420.0);
        assert_eq!(raised(&driver), 2);
        // The first digit still takes the first card.
        driver.press(Key::Character("&".into()), Code::Digit1, Modifiers::empty());
        assert_eq!(raised(&driver), 1);
        driver.named(Named::ArrowLeft, Code::ArrowLeft);
        assert_eq!(raised(&driver), 1);

        // A search shows what it finds, and nothing else.
        driver.write("cargo");
        assert_eq!(absent(&driver.app), None);

        // Alone, it is all there is to see, and nothing can be taken.
        let empty = with(
            super::demo::app(Vec::new()),
            [Message::Heard(Ok(refused(NotKept::Secret)))],
        );
        assert!(absent(&empty).is_some());
        let mut driver = on_screen(empty);
        driver.named(Named::Enter, Code::Enter);
        assert!(!driver.app.is_leaving);
    });
}

#[test]
fn the_line_says_what_goes_on_and_offers_what_can_be_done() {
    with_globals(|| {
        let line = |status: Status| {
            let app = with(app(demo::hand()), [Message::Heard(Ok(current(status)))]);
            app.state_line()
        };
        let asks = |status: Status| match line(status).actions.pop() {
            Some((_, Message::Ask(request))) => Some(request),
            _ => None,
        };
        assert_eq!(line(Status::default()).words, t("hint_paste"));
        let paused = || Status {
            paused: true,
            last: refused_copy(NotKept::Paused),
            ..Status::default()
        };
        assert_eq!(line(paused()).words, t("state_paused"));
        assert_eq!(asks(paused()), Some(Request::Resume));
        let soon = line(Status {
            paused_until: Some(history::now() + 8 * 60),
            ..paused()
        });
        assert!(soon.words.contains("encore 8 min"), "{}", soon.words);

        let taken_back = || Status {
            taken_back: Some(HiddenCard {
                card: id(9),
                until: history::now() + 8,
            }),
            ..Status::default()
        };
        assert!(line(taken_back()).words.contains("effacée dans "));
        assert_eq!(asks(taken_back()), Some(Request::Restore(id(9))));
        let skips = || Status {
            skips: true,
            ..Status::default()
        };
        assert_eq!(line(skips()).tone, Tone::Quiet);
        assert_eq!(asks(skips()), Some(Request::Resume));
        let full = line(Status {
            in_memory: Some(StorageProblem::DiskFull),
            ..Status::default()
        });
        assert!(full.words.starts_with(t("storage_disk_full")));
        let rescued = Status {
            rescued: Some(12),
            ..Status::default()
        };
        assert_eq!(asks(rescued), Some(Request::Understood));
    });
}

#[test]
fn a_daemon_that_does_not_follow_any_more_is_found_out() {
    with_globals(|| {
        let types = |names: &[&str]| Some(names.iter().map(ToString::to_string).collect());
        let status = || {
            let offered = types(&["text/plain"]).unwrap();
            Ok(current(Status {
                offered,
                ..Status::default()
            }))
        };
        let look = |app, names| {
            let round = [Message::Heard(status()), Message::Offered(types(names))];
            with(app, round)
        };
        let picture: &[&str] = &["image/png"];
        // A copy that comes between the two questions is no reason to worry.
        let mut hand = look(app(demo::hand()), picture);
        assert!(!hand.is_left_behind);
        hand = look(hand, &["text/plain"]);
        hand = look(hand, picture);
        hand = look(hand, &["image/webp"]);
        assert!(!hand.is_left_behind, "each time it was another copy");
        hand = look(hand, &["image/webp"]);
        assert!(hand.is_left_behind);
        assert_eq!(absent(&hand).unwrap().0, t("absent_behind"));
        let line = hand.state_line();
        assert_eq!(line.words, t("state_behind"));
        assert!(matches!(line.actions[..], [(_, Message::Restart)]));

        let hand = with(hand, [Message::Restart]);
        assert_eq!(words(&hand), t("state_restarting"));
        // Nobody says what is on the clipboard: nothing to compare.
        let hand = with(hand, [Message::Service(Ok(Service::Active))]);
        let blind = [Message::Heard(status()), Message::Offered(None)];
        assert!(!with(hand, blind).is_left_behind);
    });
}

#[cfg(target_os = "linux")]
#[test]
fn the_daemon_of_an_older_version_gives_way_when_it_holds_nothing() {
    with_globals(|| {
        let old = || Message::Heard(Ok(Status::default()));
        let offered = |name: &str| Message::Offered(Some(vec![name.to_string()]));
        let hand = || with(app(demo::hand()), [old()]);

        // Restarted, it would lose the copy that Tachy itself holds.
        let ours = offered("application/x-tachy-offer;number=3");
        assert_eq!(with(hand(), [ours]).turn, None);
        let free = || offered("text/plain");
        let mut app = with(hand(), [free()]);
        assert_eq!(app.turn, Some(Turn::Again));
        // Once, or two versions side by side would never stop.
        app = with(app, [Message::Service(Ok(Service::Active)), old(), free()]);
        assert_eq!(app.turn, None);

        // Started by hand, or of this version already.
        let once = Message::Service(Ok(Service::Unsupported));
        assert_eq!(with(hand(), [once, free()]).turn, None);
        let current = Message::Heard(Ok(current(Status::default())));
        assert_eq!(with(hand(), [current, free()]).turn, None);
    });
}

#[test]
fn cards_that_cannot_be_read_can_be_asked_for_again() {
    with_globals(|| {
        let broken = || {
            [
                Message::Read(Err(StorageProblem::ReadOnly)),
                Message::Heard(Err(Refusal::NotRunning)),
            ]
        };
        let mut driver = on_screen(with(opening(OVERLAY), broken()));
        assert!(!driver.app.shows_steps(), "there may be cards");
        assert_eq!(words(&driver.app), t("state_unread"));
        assert!(driver.app.state_line().actions.len() == 1);
        driver.named(Named::Enter, Code::Enter);
        assert_eq!(driver.app.reading, super::Reading::Coming);
        let app = with(driver.app, [Message::Read(Ok(Some(demo::hand())))]);
        assert_eq!(app.deck.found().len(), 5);

        // No card stays under the sentence, where a key could still reach it.
        let app = with(app, broken());
        assert!(app.deck.chosen_card().is_none());
    });
}

/// Before the first copy, on a computer where the service can be started.
fn new_user() -> App {
    let new = [
        Message::Read(Ok(None)),
        Message::Service(Ok(Service::Missing)),
        Message::Heard(Err(Refusal::NotRunning)),
    ];
    with(opening(OVERLAY), new)
}

#[test]
fn the_first_steps_stay_beside_the_first_copy() {
    with_globals(|| {
        let app = with(new_user(), [Message::Start]);
        assert!(app.shows_steps());
        assert_eq!(app.turn, Some(Turn::On));
        // The daemon records what the clipboard holds already.
        let status = Status {
            on_clipboard: Some(id(1)),
            ..Status::default()
        };
        let started = [
            Message::Service(Ok(Service::Active)),
            Message::Heard(Ok(status)),
            Message::Read(Ok(Some(vec![demo::text(1, "already there")]))),
        ];
        let mut driver = on_screen(with(app, started));
        assert_eq!(driver.app.chosen(), 1, "the shortcut is next");
        let (leaves, _) = driver.app.leaves(0);
        assert_eq!(leaves.len(), 4, "three steps and the card");
        assert_eq!(leaves[3].number, Some(4));

        // Letters have nothing to search in yet.
        driver.write("a");
        assert_eq!(driver.app.deck.typed(), "");
        driver.named(Named::Enter, Code::Enter);
        assert_eq!(driver.app.copied, Some(driver.app.toggle_line()));

        // Keys that act on a card leave the steps alone.
        let pin = |driver: &mut Driver| {
            driver.press(Key::Character("p".into()), Code::KeyP, Modifiers::COMMAND);
            driver.app.raised_card().map(|card| card.id)
        };
        assert_eq!(pin(&mut driver), None);
        driver.named(Named::End, Code::End);
        assert_eq!(pin(&mut driver), Some(id(1)));

        // Someone who cleared the history is not new.
        let empty = with(super::demo::app(Vec::new()), []);
        assert!(!empty.shows_steps());
    });
}

#[test]
fn a_desktop_that_cannot_be_followed_gets_an_explanation_and_nothing_to_do() {
    with_globals(|| {
        let app = with(new_user(), [Message::Support(false)]);
        assert_eq!(app.steps().len(), 1);
        assert_eq!(words(&app), t("hint_close"));
        let elsewhere = [
            Message::Read(Ok(None)),
            Message::Heard(Err(Refusal::NotOnThisSystem)),
        ];
        let app = with(opening(super::Surface::Window), elsewhere);
        assert_eq!(app.steps().len(), 1);
    });
}

#[test]
fn the_shortcut_is_proposed_until_its_line_is_copied() {
    with_globals(|| {
        let folder = tempfile::tempdir().unwrap();
        let places = Places::new(folder.path().join("data"), None);
        assert!(!places.knows(Known::Shortcut));
        let mut app = app(demo::hand());
        app.places = Some(places.clone());
        app.lacks_shortcut = true;
        let line = app.state_line();
        assert_eq!(line.words, t("state_no_shortcut"));
        let (_, copy) = line.actions[0].clone();
        let app = with(app, [copy, Message::DismissNotice]);
        assert_eq!(words(&app), t("hint_paste"));
        let is_known = places.knows(Known::Shortcut);
        assert!(is_known, "and it is not proposed next time");
    });
}

#[test]
fn a_line_copied_here_outlives_the_hand_unless_a_card_is_taken() {
    with_globals(|| {
        let copy = || Message::Copy("a line".into());
        for daemon in [Err(Refusal::NotRunning), Ok(Status::default())] {
            let left = [Message::Heard(daemon), copy(), Message::Leave];
            let app = with(app(demo::hand()), left);
            assert_eq!(app.ending().copied.as_deref(), Some("a line"));
        }
        let taken = Message::Answered(Request::Take(id(2)), Ok(Status::default()));
        let app = with(app(demo::hand()), [copy(), taken]);
        assert_eq!(app.ending().copied, None, "the card is on the clipboard");
    });
}

#[test]
fn tab_reaches_the_buttons_and_enter_presses_them() {
    with_globals(|| {
        let paused = Status {
            paused: true,
            ..Status::default()
        };
        let mut driver = on_screen(with(app(demo::hand()), [Message::Heard(Ok(paused))]));
        assert_eq!(driver.stops().len(), 2, "the name, and Resume");
        driver.tab();
        assert_eq!(driver.stops().iter().position(|stop| stop.1), Some(0));
        driver.named(Named::Enter, Code::Enter);
        assert!(driver.app.page.open, "Enter pressed the name");
        assert!(!driver.app.pastes && !driver.app.is_leaving);
        // The name, Close, seven categories, and what the page holds.
        assert!(driver.stops().len() >= 9 + 2, "{:?}", driver.stops());
        driver.named(Named::Escape, Code::Escape);
        assert!(!driver.app.page.open);
    });
}

#[test]
fn everything_can_be_reached_and_is_in_the_window_at_every_size() {
    with_globals(|| {
        set_reduced_motion(true);
        for (width, height) in [(380.0, 260.0), (1160.0, 560.0), (3440.0, 1440.0)] {
            for category in 0..7 {
                let open = [
                    Message::TogglePreferences,
                    Message::Edit(Edit::Category(category)),
                ];
                let mut driver = Driver::new(with(app(demo::hand()), open), width, height);
                driver.wait(0.05);
                for (stop, _) in driver.stops() {
                    assert!(
                        stop.x >= 0.0 && stop.x + stop.width <= width + 1.0,
                        "category {category} at {width}: {stop:?}"
                    );
                }
            }
        }
    });
}

#[test]
fn the_band_asks_for_the_height_it_needs() {
    with_globals(|| {
        let mut driver = on_screen(app(demo::hand()));
        let hand = driver.app.height();
        assert_eq!(hand, 315, "the band of the design, and its edge");
        let _ = driver.app.update(Message::TogglePreferences);
        assert_eq!(driver.app.height(), 520, "a part of the screen still shows");
        let _ = driver.app.update(Message::TogglePreferences);
        assert_eq!(driver.app.height(), hand);

        // A low screen has no room for all of it.
        let low = Driver::new(app(demo::hand()), 1160.0, 260.0);
        assert_eq!(low.app.height(), 260);
    });
}

#[test]
fn the_page_opens_on_general_and_closes_with_its_questions() {
    with_globals(|| {
        let mut app = with(app(demo::hand()), [Message::TogglePreferences]);
        assert!(app.page.open);
        assert_eq!(app.page.category, 0);
        let mut limits = app.prefs.history.clone();
        limits.hours = 1;
        app = with(
            app,
            [
                Message::Edit(Edit::Category(HISTORY)),
                Message::Edit(Edit::Limits(limits)),
            ],
        );
        let lowered = app.page.lowered.clone().unwrap();
        assert_eq!(lowered.cards, 1, "the only text older than an hour");
        let mut files = app.prefs.history.clone();
        (files.hours, files.file_hours) = (24, 1);
        let asked = Message::Edit(Edit::Limits(files));
        app = with(app, [asked]);
        assert_eq!(app.page.lowered.clone().unwrap().cards, 1, "and one list");
        assert_eq!(app.prefs.history.hours, 24, "it waits for a yes");
        app = with(
            app,
            [Message::TogglePreferences, Message::TogglePreferences],
        );
        assert!(app.page.lowered.is_none());
        assert_eq!(app.page.category, 0);
    });
}

#[test]
fn a_change_is_saved_at_once_and_a_broken_file_is_left_alone() {
    with_globals(|| {
        let folder = Folder::new("app-save");
        let path = folder.0.join("preferences").join("preferences.json");
        let mut app = app(demo::hand());
        app.prefs_path = Some(path.clone());

        let change = |change| Message::Edit(Edit::Standard(change));
        app = with(app, [change(Change::FontSize(FontSize::Large))]);
        assert!(app.notice.is_none());
        let theme = Change::Theme {
            family: "gruvbox",
            variant: "dark",
        };
        app = with(app, [change(theme)]);
        assert_eq!(words(&app), t("theme_applied"));
        let saved = preferences::load(&path).unwrap();
        assert_eq!(saved, app.prefs);
        assert_eq!(saved.standard.font_size, FontSize::Large);

        std::fs::write(&path, "{ not json").unwrap();
        app = with(app, [Message::Edit(Edit::ClearOnLock(true))]);
        assert_eq!(app.state_line().tone, Tone::Error);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ not json");
    });
}

/// The same hand with the tasks that iced would run, and a daemon that answers.
#[cfg(target_os = "linux")]
mod with_a_daemon {
    use super::*;
    use crate::engine::card::Draft;
    use crate::engine::files::FileList;
    use crate::engine::history::Home;
    use crate::engine::{CardId, History, Settings, control};
    use iced::Task;
    use iced::futures::StreamExt;
    use iced::futures::executor::block_on;
    use iced_test::runtime::{Action, task};
    use std::sync::{Arc, Mutex};

    type Asked = Arc<Mutex<Vec<Request>>>;

    fn daemon(places: &Places, answer: control::Answer) -> Asked {
        std::fs::create_dir_all(places.socket().unwrap().parent().unwrap()).unwrap();
        let asked = Asked::default();
        let log = asked.clone();
        control::listen(places)
            .unwrap()
            .answer_with(move |request| {
                log.lock().unwrap().push(request);
                answer.clone()
            });
        asked
    }

    /// Runs the task and what comes of it. `true` when it ends the program.
    fn run(app: &mut App, first: Task<Message>) -> bool {
        let mut left = vec![first];
        let mut ends = false;
        while let Some(task) = left.pop() {
            let Some(mut stream) = task::into_stream(task) else {
                continue;
            };
            while let Some(action) = block_on(stream.next()) {
                match action {
                    Action::Output(message) => left.push(app.update(message)),
                    Action::Exit => ends = true,
                    // The task waits for its answer until this is dropped.
                    _ => {}
                }
            }
        }
        ends
    }

    #[test]
    fn what_is_written_while_the_service_starts_is_in_the_card() {
        with_globals(|| {
            for leaves in [false, true] {
                let mut driver = waiting_for_the_service();
                let folder = tempfile::tempdir().unwrap();
                let places = Places::new(folder.path().join("data"), Some(folder.path().into()));
                let asked = daemon(&places, Ok(current(Status::default())));
                driver.app.places = Some(places);
                driver.app.leaves_after = leaves;
                driver.write("bc");
                let whole = written(&driver).to_string();
                assert!(whole.starts_with("abcfn main"));

                let started = driver.app.update(Message::Service(Ok(Service::Active)));
                assert_eq!(run(&mut driver.app, started), leaves);
                assert!(asked.lock().unwrap().contains(&Request::Make(whole)));
                assert!(!driver.app.is_editing());
            }
        });
    }

    #[test]
    fn each_control_asks_the_daemon_for_what_it_says() {
        with_globals(|| {
            set_reduced_motion(true);
            let folder = tempfile::tempdir().unwrap();
            let places = Places::new(folder.path().join("data"), Some(folder.path().into()));
            let asked = daemon(&places, Ok(Status::default()));
            let mut app = app(demo::hand());
            app.places = Some(places);

            let press = |key, code, modifiers| {
                Message::Key(iced::keyboard::Event::KeyPressed {
                    key: Key::Named(key),
                    modified_key: Key::Named(key),
                    physical_key: iced::keyboard::key::Physical::Code(code),
                    location: iced::keyboard::Location::Standard,
                    modifiers,
                    text: None,
                    repeat: false,
                })
            };
            for (message, expected, ends) in [
                (
                    Message::Touch(crate::ui::hand::Touch::Pin(4)),
                    Request::Pin(vec![id(4)]),
                    false,
                ),
                (Message::Ask(Request::Resume), Request::Resume, false),
                (Message::Edit(Edit::AcceptClear), Request::Clear, false),
                (
                    Message::Edit(Edit::ClearOnLock(true)),
                    Request::Reload,
                    false,
                ),
                (
                    press(Named::Delete, Code::Delete, Modifiers::SHIFT),
                    Request::Delete(vec![id(4)]),
                    false,
                ),
                (
                    press(Named::Enter, Code::Enter, Modifiers::empty()),
                    Request::Take(id(4)),
                    true,
                ),
            ] {
                app.deck.replace(demo::hand());
                app.deck.choose(3);
                let task = app.update(message);
                assert_eq!(run(&mut app, task), ends, "{expected:?}");
                assert_eq!(asked.lock().unwrap().drain(..).next(), Some(expected));
            }
        });
    }

    /// A history of these copies, and the hand that shows them. The first two are
    /// lifted, and the last one is seen from close.
    fn beside_two_lifted(places: &Places, seen: Draft) -> (App, Vec<CardId>) {
        let mut history = History::open(places, Home::Disk).unwrap();
        let limits = Settings::default().limits();
        let texts = ["one", "two"].map(|text| Draft::of_text(text.into()));
        let ids: Vec<CardId> = (texts.into_iter().chain([seen]))
            .map(|draft| {
                let arrival = history.arrival();
                history.add(&draft, arrival, &limits).unwrap()
            })
            .collect();
        let mut app = app(history.cards().unwrap());
        app.places = Some(places.clone());
        for card in &ids {
            let _ = app.go_to(app.place_of(card.number() as u64).unwrap());
            if card != &ids[2] {
                let _ = app.lift_raised();
            }
        }
        let _ = app.look_closer();
        (app, ids)
    }

    #[test]
    fn the_buttons_of_a_card_that_is_not_lifted_are_for_it_alone() {
        use crate::app::programs::Errand;
        use crate::desktop::hand_over::Gift;
        with_globals(|| {
            let folder = tempfile::tempdir().unwrap();
            let places = Places::new(folder.path().join("data"), Some(folder.path().into()));
            let asked = daemon(&places, Ok(Status::default()));
            let draft = || Draft::of_text(b"secret of nobody else".to_vec());
            let (_, ids) = beside_two_lifted(&places, draft());
            let seen = ids[2];
            let enter = |modifiers| {
                Message::Key(keyboard::Event::KeyPressed {
                    key: Key::Named(Named::Enter),
                    modified_key: Key::Named(Named::Enter),
                    physical_key: Physical::Code(Code::Enter),
                    location: Location::Standard,
                    modifiers,
                    text: None,
                    repeat: false,
                })
            };
            for (message, expected) in [
                (Message::Take { plain: false }, Request::Take(seen)),
                (Message::Take { plain: true }, Request::TakePlain(seen)),
                // The keys that the buttons name.
                (enter(Modifiers::empty()), Request::Take(seen)),
                (enter(Modifiers::COMMAND), Request::TakePlain(seen)),
                (
                    Message::Touch(crate::ui::hand::Touch::Pin(seen.number() as u64)),
                    Request::Pin(vec![seen]),
                ),
                (
                    Message::Touch(crate::ui::hand::Touch::Delete(seen.number() as u64)),
                    Request::Delete(vec![seen]),
                ),
            ] {
                let (mut app, _) = beside_two_lifted(&places, draft());
                assert_eq!(
                    words(&app),
                    "Entrée copie cette carte seule. 2 cartes choisies attendent"
                );
                let task = app.update(message);
                assert!(app.joined.is_none(), "{expected:?}");
                run(&mut app, task);
                assert_eq!(asked.lock().unwrap().drain(..).next(), Some(expected));
            }

            // What another device would get.
            let send = |lifts_it_too: bool| {
                let (mut app, _) = beside_two_lifted(&places, draft());
                app.tools.tetrapod = Some("/t".into());
                if lifts_it_too {
                    let _ = app.lift_raised();
                }
                let task = app.update(Message::Errand(Errand::Send));
                assert!(run(&mut app, task));
                let Some(Gift::Send { made, .. }) = app.ending().gift.take() else {
                    panic!("nothing is sent");
                };
                let texts = made
                    .into_iter()
                    .map(|(_, bytes)| String::from_utf8(bytes).unwrap());
                texts.collect::<Vec<_>>()
            };
            assert_eq!(send(false), ["secret of nobody else"]);
            assert_eq!(send(true), ["one", "two", "secret of nobody else"]);

            // Its files, although the lifted cards are texts.
            let address = format!("file://{}", folder.path().join("data").display());
            let list = FileList::from_uri_list(address.as_bytes());
            let (mut app, _) = beside_two_lifted(&places, Draft::of_files(list));
            app.tools.has_file_manager = true;
            let task = app.update(Message::Errand(Errand::Show));
            assert!(run(&mut app, task));
            let gift = app.ending().gift.take();
            assert!(matches!(gift, Some(Gift::Show(files)) if files == [address]));
        });
    }
}

/// What the threads read of the raised card, which no test starts.
fn read_whole(driver: &mut Driver) {
    let Some(card) = driver.app.raised_card().cloned() else {
        return;
    };
    let content = demo::whole(&card);
    let _ = driver
        .app
        .update(Message::Opened(card.id, Ok(Some(content))));
    driver.wait(0.05);
    driver.draw_picture();
}

fn seen_from_close(driver: &Driver) -> Option<i64> {
    let open = driver.app.close_up.as_ref()?;
    Some(open.card.id.number())
}

#[test]
fn a_card_comes_closer_and_the_arrows_go_on_from_there() {
    with_globals(|| {
        let mut driver = on_screen(app(full_hand()));
        let low = driver.app.height();
        driver.named(Named::ArrowUp, Code::ArrowUp);
        assert_eq!(seen_from_close(&driver), Some(2));
        // The band has its new height before anything moves.
        assert!(driver.app.height() > low + 100);
        read_whole(&mut driver);
        driver.named(Named::ArrowRight, Code::ArrowRight);
        assert_eq!(seen_from_close(&driver), Some(3));
        read_whole(&mut driver);
        driver.named(Named::ArrowUp, Code::ArrowUp);
        assert_eq!(seen_from_close(&driver), Some(3));

        let high = driver.app.height();
        driver.named(Named::ArrowDown, Code::ArrowDown);
        assert_eq!(seen_from_close(&driver), None);
        assert_eq!(raised(&driver), 3);
        assert_eq!(driver.app.height(), high, "until the card is back");
        driver.wait(0.05);
        assert_eq!(driver.app.height(), low);
        assert!(!driver.app.is_leaving);
    });
}

#[test]
fn escape_puts_back_then_ends_the_search_then_closes() {
    with_globals(|| {
        let cards = full_hand();
        let indexed = Message::Indexed(Ok(demo::index_of(&cards)));
        let mut driver = on_screen(with(app(cards), [indexed]));
        driver.write("fourmi");
        driver.named(Named::ArrowUp, Code::ArrowUp);
        read_whole(&mut driver);
        assert_eq!(seen_from_close(&driver), Some(7));
        let escape = |driver: &mut Driver| driver.named(Named::Escape, Code::Escape);
        escape(&mut driver);
        assert_eq!(seen_from_close(&driver), None);
        assert_eq!(driver.app.deck.typed(), "fourmi");
        escape(&mut driver);
        assert_eq!((driver.app.deck.typed(), raised(&driver)), ("", 7));
        assert!(!driver.app.is_leaving);
        escape(&mut driver);
        assert!(driver.app.is_leaving);
    });
}

#[test]
fn what_is_seen_from_close_follows_the_search() {
    with_globals(|| {
        let cards = full_hand();
        let indexed = Message::Indexed(Ok(demo::index_of(&cards)));
        let mut driver = on_screen(with(app(cards), [indexed]));
        driver.named(Named::ArrowUp, Code::ArrowUp);
        driver.write("fourmi");
        assert_eq!(seen_from_close(&driver), Some(7));
        // The answer for the first one comes late.
        let late = demo::whole(&demo::hand()[0]);
        let _ = driver.app.update(Message::Opened(id(2), Ok(Some(late))));
        let open = driver.app.close_up.as_ref().unwrap();
        assert!(matches!(open.view, super::close_up::View::Coming));
        driver.write(" introuvable");
        assert_eq!(seen_from_close(&driver), None);
        driver.wait(0.05);
        assert!(!driver.app.is_high);
    });
}

#[test]
fn a_right_click_brings_closer_and_puts_back() {
    with_globals(|| {
        let mut driver = on_screen(app(demo::hand()));
        driver.right_click(620.0, 420.0);
        assert_eq!(seen_from_close(&driver), Some(3));
        read_whole(&mut driver);
        // A click in what is shown takes nothing, the button does.
        driver.click(620.0, 250.0);
        assert_eq!(driver.app.wanted, None);
        assert!(!driver.app.is_renewed, "nothing was asked for");
        driver.right_click(620.0, 250.0);
        assert_eq!(seen_from_close(&driver), None);
    });
}

#[test]
fn a_long_text_and_a_tall_picture_have_the_keys_that_scroll() {
    with_globals(|| {
        let mut driver = on_screen(app(full_hand()));
        let _ = driver.app.go_to(6);
        driver.named(Named::ArrowUp, Code::ArrowUp);
        read_whole(&mut driver);
        let before = driver.picture(1.0).1;
        driver.named(Named::PageDown, Code::PageDown);
        assert_eq!(seen_from_close(&driver), Some(7), "the same card");
        assert_ne!(driver.picture(1.0).1, before, "further in its text");
        driver.named(Named::Home, Code::Home);
        assert_eq!(driver.picture(1.0).1, before);

        let _ = driver.app.go_to(11);
        read_whole(&mut driver);
        let place = |driver: &mut Driver| driver.app.picture().unwrap().place();
        let top = place(&mut driver);
        driver.named(Named::PageDown, Code::PageDown);
        assert!(place(&mut driver).y < top.y);
        driver.named(Named::End, Code::End);
        driver.named(Named::Home, Code::Home);
        assert_eq!(place(&mut driver), top);
        assert_eq!(seen_from_close(&driver), Some(12));

        // With nothing to scroll, they go from card to card as before.
        let _ = driver.app.go_to(0);
        read_whole(&mut driver);
        driver.named(Named::PageDown, Code::PageDown);
        assert_eq!(seen_from_close(&driver), Some(6));
    });
}

/// Opens the editor on a text of the hand.
fn editing() -> Driver {
    let mut driver = on_screen(app(full_hand()));
    let _ = driver.app.go_to(5);
    driver.press(Key::Character("e".into()), Code::KeyE, Modifiers::COMMAND);
    assert!(!driver.app.is_editing(), "the text is not there yet");
    read_whole(&mut driver);
    assert!(driver.app.is_editing());
    driver.focus(super::close_up::EDITOR);
    driver
}

fn written(driver: &Driver) -> &str {
    let open = driver.app.close_up.as_ref().unwrap();
    open.draft.as_ref().unwrap().text()
}

#[test]
fn a_text_is_changed_and_nothing_is_lost_without_a_question() {
    with_globals(|| {
        let mut driver = editing();
        let start = written(&driver).to_string();
        // Letters and digits go to the text, and not to the search or the cards.
        driver.write("1é ");
        assert_eq!(written(&driver), format!("1é {start}"));
        assert_eq!(driver.app.deck.typed(), "");
        driver.press(Key::Character("z".into()), Code::KeyW, Modifiers::COMMAND);
        assert_eq!(written(&driver), start);
        driver.press(Key::Character("y".into()), Code::KeyY, Modifiers::COMMAND);
        assert_eq!(written(&driver), format!("1é {start}"));

        let escape = |driver: &mut Driver| driver.named(Named::Escape, Code::Escape);
        escape(&mut driver);
        assert_eq!(words(&driver.app), t("edit_leaves"));
        assert!(driver.app.is_editing());
        // Writing on takes the question away.
        driver.write("x");
        assert_eq!(words(&driver.app), t("hint_edit"));
        escape(&mut driver);
        assert!(driver.app.is_editing(), "asked again");
        escape(&mut driver);
        assert!(!driver.app.is_editing());
        assert_eq!(seen_from_close(&driver), Some(6), "the card is still there");

        // Nothing was written: nothing to ask.
        let mut driver = editing();
        escape(&mut driver);
        assert!(!driver.app.is_editing());
    });
}

#[test]
fn neither_the_wheel_nor_a_click_drops_a_text() {
    with_globals(|| {
        // On the next card, in the editor, on its buttons, on the first line.
        for (x, y) in [
            (20.0, 480.0),
            (600.0, 300.0),
            (600.0, 480.0),
            (700.0, 110.0),
        ] {
            let mut driver = editing();
            driver.write("precious");
            let text = written(&driver).to_string();
            driver.point_at(x, y);
            for _ in 0..5 {
                driver.wheel(-1.0);
            }
            assert_eq!(words(&driver.app), t("hint_edit"), "nothing to answer");
            for _ in 0..2 {
                driver.right_click(x, y);
            }
            assert_eq!(written(&driver), text, "{x}, {y}");
        }
        let mut driver = editing();
        driver.write("precious");
        for _ in 0..3 {
            driver.click(20.0, 480.0);
            assert_eq!(words(&driver.app), t("edit_leaves"));
        }
        assert!(written(&driver).starts_with("precious"));
        assert!(!driver.app.is_renewed, "no card was taken");
        // Escape is the answer.
        driver.named(Named::Escape, Code::Escape);
        assert!(!driver.app.is_editing());

        // Nothing was written: a click does what it says, the wheel still nothing.
        let mut driver = editing();
        driver.point_at(20.0, 480.0);
        driver.wheel(-1.0);
        assert!(driver.app.is_editing());
        driver.right_click(20.0, 480.0);
        assert!(!driver.app.is_editing());
        assert_eq!(seen_from_close(&driver), Some(5));
    });
}

#[test]
fn only_a_question_that_was_seen_has_an_answer() {
    with_globals(|| {
        let mut driver = editing();
        driver.write("precious");
        let quit = |driver: &mut Driver| {
            let _ = driver.app.update(Message::LeaveDraft);
        };
        // A double click on the button.
        quit(&mut driver);
        quit(&mut driver);
        assert!(driver.app.is_editing());
        let long_ago = super::close_up::DOUBLE_CLICK;
        let draft = driver.app.close_up.as_mut().unwrap().draft.as_mut();
        draft.unwrap().asked = iced::time::Instant::now().checked_sub(long_ago);
        // Something else took the place of the question.
        let _ = driver.app.update(Message::Saved(Ok("~/a.txt".into())));
        quit(&mut driver);
        assert_eq!(words(&driver.app), t("edit_leaves"));
        assert!(driver.app.is_editing());
        let draft = driver.app.close_up.as_mut().unwrap().draft.as_mut();
        draft.unwrap().asked = iced::time::Instant::now().checked_sub(long_ago);
        quit(&mut driver);
        assert!(!driver.app.is_editing());

        // A move in the text takes the question away, and a key held down is not
        // two keys.
        let mut driver = editing();
        driver.write("precious");
        driver.named(Named::Escape, Code::Escape);
        driver.named(Named::ArrowRight, Code::ArrowRight);
        assert_eq!(words(&driver.app), t("hint_edit"));
        driver.named(Named::Escape, Code::Escape);
        let held = keyboard::Event::KeyPressed {
            key: Key::Named(Named::Escape),
            modified_key: Key::Named(Named::Escape),
            physical_key: Physical::Code(Code::Escape),
            location: Location::Standard,
            modifiers: Modifiers::empty(),
            text: None,
            repeat: true,
        };
        let _ = driver.app.update(Message::Key(held));
        assert!(driver.app.is_editing());
    });
}

/// The daemon made a card of this text.
fn made(text: &str) -> Message {
    let status = Status {
        on_clipboard: Some(id(99)),
        ..Status::default()
    };
    Message::Answered(Request::Make(text.into()), Ok(current(status)))
}

fn keep(driver: &mut Driver) -> String {
    driver.press(Key::Named(Named::Enter), Code::Enter, Modifiers::COMMAND);
    written(driver).to_string()
}

#[test]
fn what_is_written_while_a_card_is_made_stays() {
    with_globals(|| {
        let mut driver = editing();
        driver.write("a");
        let first = keep(&mut driver);
        driver.write("bc");
        let _ = driver.app.update(made(&first));
        assert!(written(&driver).starts_with("abcfn main"));
        assert_eq!(words(&driver.app), t("made_card_before"));
        assert_eq!(raised(&driver), 6, "the card of the text is still there");
        // It is still asked for before it goes.
        driver.named(Named::Escape, Code::Escape);
        assert!(driver.app.is_editing());
        let second = keep(&mut driver);
        let _ = driver.app.update(made(&second));
        assert!(!driver.app.is_editing());

        // The hand was to close after it: the rest becomes a card first.
        let mut driver = editing();
        driver.write("a");
        let _ = driver.app.update(Message::Leave);
        let first = written(&driver).to_string();
        driver.write("bc");
        let _ = driver.app.update(made(&first));
        assert!(!driver.app.is_leaving);
        let second = written(&driver).to_string();
        let _ = driver.app.update(made(&second));
        assert!(driver.app.is_leaving);
    });
}

/// The card was asked for, and the service is stopped.
fn waiting_for_the_service() -> Driver {
    let mut driver = editing();
    driver.write("a");
    let text = keep(&mut driver);
    let stopped = Message::Answered(Request::Make(text), Err(Refusal::NotRunning));
    let _ = driver.app.update(stopped);
    assert_eq!(driver.app.turn, Some(Turn::On));
    driver
}

#[test]
fn a_text_that_is_dropped_while_the_service_starts_gets_no_card() {
    with_globals(|| {
        let mut driver = waiting_for_the_service();
        assert!(driver.app.wanted.is_some());
        driver.named(Named::Escape, Code::Escape);
        driver.named(Named::Escape, Code::Escape);
        assert!(!driver.app.is_editing());
        assert_eq!(driver.app.wanted, None);
    });
}

#[test]
fn a_card_that_goes_while_it_is_edited_leaves_its_place() {
    with_globals(|| {
        let mut driver = editing();
        driver.write("precious ");
        let mut cards = full_hand();
        cards.remove(5);
        let _ = driver.app.update(Message::Read(Ok(Some(cards))));
        assert!(written(&driver).starts_with("precious "));
        // The next card does not show through.
        let (leaves, chosen) = driver.app.leaves(history::now());
        assert_eq!(leaves[chosen].pinned, None);
        assert_eq!(leaves[chosen].long_note, t("refusal_no_card"));

        driver.named(Named::Escape, Code::Escape);
        driver.named(Named::Escape, Code::Escape);
        assert_eq!((raised(&driver), seen_from_close(&driver)), (7, Some(7)));
        let (leaves, chosen) = driver.app.leaves(history::now());
        assert_eq!(leaves[chosen].pinned, Some(false));
    });
}

#[test]
fn a_picture_that_is_read_twice_keeps_its_place() {
    with_globals(|| {
        let mut driver = on_screen(app(demo::hand()));
        driver.named(Named::ArrowUp, Code::ArrowUp);
        read_whole(&mut driver);
        let _ = driver.app.update(Message::Zoom(Move::ShowFull));
        read_whole(&mut driver);
        assert!(!driver.app.picture().unwrap().is_whole());
    });
}

#[test]
fn a_search_without_result_says_when_it_did_not_read_everything() {
    with_globals(|| {
        let search = |is_cut| {
            let mut index = demo::index_of(&demo::hand());
            let words = Words {
                content: "un texte très long",
                is_cut,
                ..Words::default()
            };
            index.add(id(1), &words);
            let mut driver = on_screen(with(app(demo::hand()), [Message::Indexed(Ok(index))]));
            driver.write("introuvable");
            let (leaves, _) = driver.app.leaves(history::now());
            match &leaves[0].face {
                Face::Ghost(Some(words)) => words.clone(),
                face => panic!("{face:?}"),
            }
        };
        assert!(search(false).starts_with("Aucune carte ne contient"));
        assert!(search(true).contains("la fin des longs textes n’a pas été lue"));
    });
}

#[test]
fn what_is_written_before_the_editor_is_there_goes_into_it() {
    with_globals(|| {
        let mut driver = on_screen(app(full_hand()));
        let _ = driver.app.go_to(5);
        driver.press(Key::Character("e".into()), Code::KeyE, Modifiers::COMMAND);
        driver.write("ab");
        driver.press(Key::Named(Named::Enter), Code::Enter, Modifiers::COMMAND);
        assert!(!driver.app.is_renewed, "nothing was taken");
        assert_eq!(driver.app.deck.typed(), "");
        read_whole(&mut driver);
        // The keyboard is not on the editor yet.
        driver.write("c1");
        assert!(written(&driver).starts_with("abc1fn main"));
        assert_eq!(driver.app.deck.typed(), "");
    });
}

#[test]
fn the_editor_closes_only_once_the_new_card_is_there() {
    with_globals(|| {
        let mut driver = editing();
        driver.write("x");
        let text = written(&driver).to_string();
        driver.press(Key::Named(Named::Enter), Code::Enter, Modifiers::COMMAND);
        assert!(driver.app.is_editing());
        let refused = Message::Answered(
            Request::Make(text.clone()),
            Err(Refusal::Storage(StorageProblem::DiskFull)),
        );
        let _ = driver.app.update(refused);
        assert_eq!(written(&driver), text, "it is still to be kept");
        assert_eq!(words(&driver.app), t("storage_disk_full"));

        // The service is stopped: it starts, then it is asked again.
        let stopped = Message::Answered(Request::Make(text.clone()), Err(Refusal::NotRunning));
        let _ = driver.app.update(stopped);
        let asked = Some(Wanted::Request(Request::Make(text.clone())));
        assert_eq!(
            (&driver.app.wanted, driver.app.turn),
            (&asked, Some(Turn::On))
        );

        let _ = driver.app.update(made(&text));
        assert!(!driver.app.is_editing());
        let mut cards = full_hand();
        cards.insert(0, demo::text(99, "x"));
        let _ = driver.app.update(Message::Read(Ok(Some(cards))));
        assert_eq!((raised(&driver), seen_from_close(&driver)), (99, Some(99)));
        assert_eq!(words(&driver.app), t("made_card"));
    });
}

#[test]
fn a_text_that_was_written_outlives_a_click_beside_the_hand() {
    with_globals(|| {
        let mut driver = editing();
        driver.write("x");
        let _ = driver.app.update(Message::Leave);
        assert!(!driver.app.is_leaving, "its card comes first");
        let text = written(&driver).to_string();
        let _ = driver.app.update(made(&text));
        assert!(driver.app.is_leaving);

        // It cannot be kept: the hand stays, with the text.
        let mut driver = editing();
        driver.write("x");
        let _ = driver.app.update(Message::Leave);
        let refused = Message::Answered(Request::Make(String::new()), Err(Refusal::NoAnswer));
        let _ = driver.app.update(refused);
        assert!(!driver.app.is_leaving && driver.app.is_editing());

        // Nothing was written.
        let mut driver = editing();
        let _ = driver.app.update(Message::Leave);
        assert!(driver.app.is_leaving);
    });
}

#[test]
fn only_a_text_that_is_not_too_long_can_be_edited() {
    with_globals(|| {
        let edit = |driver: &mut Driver| {
            driver.press(Key::Character("e".into()), Code::KeyE, Modifiers::COMMAND);
        };
        let mut driver = on_screen(app(demo::hand()));
        edit(&mut driver);
        assert_eq!(words(&driver.app), t("edit_only_text"));
        assert_eq!(seen_from_close(&driver), None);

        let long: std::sync::Arc<str> = "a b ".repeat(300_000).into();
        let content = super::close_up::Content::Text {
            paper: std::sync::Arc::new(crate::ui::paper::Paper::new(&long)),
            text: long,
            first: 0,
            changes: Vec::new(),
        };
        let _ = driver.app.go_to(0);
        edit(&mut driver);
        let _ = driver.app.update(Message::Opened(id(1), Ok(Some(content))));
        assert!(!driver.app.is_editing());
        assert!(
            words(&driver.app).contains("1\u{a0}Mo"),
            "{}",
            words(&driver.app)
        );
        driver.wait(0.05);
        driver.named(Named::End, Code::End);
        driver.picture(1.0);
    });
}

#[test]
fn a_page_opens_once_the_hand_is_gone() {
    with_globals(|| {
        let open = |driver: &mut Driver| {
            driver.press(Key::Character("o".into()), Code::KeyO, Modifiers::COMMAND);
        };
        let mut driver = on_screen(app(full_hand()));
        open(&mut driver);
        assert_eq!(words(&driver.app), t("open_nothing"));
        assert!(!driver.app.is_leaving);

        let _ = driver.app.go_to(11);
        open(&mut driver);
        assert!(driver.app.is_leaving);
        let page = driver.app.ending().page.take();
        assert_eq!(
            page.as_deref(),
            Some("https://project-colony.example.org/galerie/2026")
        );

        // The whole address of a link is read first.
        let mut driver = on_screen(app(full_hand()));
        let _ = driver.app.go_to(8);
        open(&mut driver);
        assert!(!driver.app.is_leaving);
        let address = "https://example.org/?a=1#b".to_string();
        let _ = driver.app.update(Message::Address(Some(address.clone())));
        assert!(driver.app.is_leaving);
        assert_eq!(driver.app.ending().page.take(), Some(address));
    });
}

#[test]
fn a_search_marks_what_it_finds_and_says_where_it_is() {
    with_globals(|| {
        let note = |typed: &str, card: i64| {
            let cards = demo::full_hand();
            let indexed = Message::Indexed(Ok(demo::index_of(&cards)));
            let mut driver = on_screen(with(app(cards), [indexed]));
            driver.write(typed);
            let (leaves, _) = driver.app.leaves(history::now());
            let leaf = leaves.iter().find(|leaf| leaf.key == card as u64);
            leaf.map(|leaf| (leaf.note.clone(), leaf.has_own_note))
        };
        // It is on the card already.
        assert_eq!(
            note("capture", 2),
            Some(("1920 x 1080, 12 min".into(), false))
        );
        // It is in the name of another file, in an address, in the program.
        assert_eq!(note("photo-07", 16), Some(("photo-07.jpg".into(), true)));
        let address = "https://project-colony.example.org/galerie/2026";
        assert_eq!(note("galerie", 12), Some((address.into(), true)));
        assert!(note("ghostty", 6).unwrap().1);
        assert_eq!(note("inkscape", 4), Some(("Inkscape".into(), true)));
        // "lien" is a word of Tachy on that card, and not of the card.
        assert_eq!(note("lien", 3), None);
        assert_eq!(note("/lien", 3), Some(("lien, 40 min".into(), false)));
        assert!(!note("/couleur ff7", 4).unwrap().1);
        assert_eq!(note("/couleur", 3), None);
        assert!(!note("/épinglée", 7).unwrap().1);
    });
}

/// Everything that can be seen from close, in both languages, with the smallest
/// and the largest letters: each control is on the card, and none on another.
#[test]
fn the_controls_of_a_close_card_never_overlap() {
    use crate::i18n::{Locale, set_locale};
    use colony_ui::TextSize;
    use colony_ui::preferences::Change;
    with_globals(|| {
        let sizes = [
            (FontSize::Small, TextSize::Small),
            (FontSize::Large, TextSize::XLarge),
        ];
        for locale in [Locale::Fr, Locale::En] {
            for (font, text) in sizes {
                for (width, height) in [(1160.0, 560.0), (700.0, 500.0)] {
                    for card in [0, 1, 3, 5, 8, 11, 15] {
                        let changes = [Change::FontSize(font), Change::TextSize(text)];
                        let changes = changes.map(|it| Message::Edit(Edit::Standard(it)));
                        let mut hand = with(app(full_hand()), changes);
                        set_locale(locale);
                        hand.notice = None;
                        set_reduced_motion(true);
                        let mut driver = Driver::new(hand, width, height);
                        let _ = driver.app.go_to(card);
                        driver.named(Named::ArrowUp, Code::ArrowUp);
                        driver.wait(0.05);
                        read_whole(&mut driver);
                        driver.wait(0.05);
                        let what = format!("card {card}, {locale:?} {font:?} on {width}");
                        let stops: Vec<_> = driver.stops().into_iter().map(|it| it.0).collect();
                        for (index, stop) in stops.iter().enumerate() {
                            assert!(
                                stop.x >= 0.0 && stop.x + stop.width <= width,
                                "{what}: {stop:?}"
                            );
                            assert!(stop.y + stop.height <= height, "{what}: {stop:?}");
                            for other in &stops[..index] {
                                let both = stop.shrink(1.0).intersection(&other.shrink(1.0));
                                assert_eq!(both, None, "{what}: {stop:?} on {other:?}");
                            }
                        }
                    }
                }
            }
        }
        set_locale(Locale::Fr);
    });
}
