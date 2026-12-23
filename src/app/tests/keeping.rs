//! What the hand does to keep and to forget: pinned cards, names, undo, the last
//! minutes, the lock.

use super::{on_screen, words};
use crate::app::demo::{self, OVERLAY, app, id, opening, refused_copy, with, with_globals};
use crate::app::driver::Driver;
use crate::app::forget::{Answer, Span};
use crate::app::{App, Edit, Message, PRIVACY, Tone};
use crate::engine::Card;
use crate::engine::control::{
    Deleted, Emptied, Forgot, NotKept, Refusal, Request, Status, Windows,
};
use crate::engine::history;
use crate::engine::programs::Programs;
use crate::i18n::t;
use iced::keyboard::key::{Code, Named};
use iced::keyboard::{Key, Modifiers};

const CTRL: Modifiers = Modifiers::COMMAND;

fn raised(driver: &Driver) -> i64 {
    driver.app.raised_card().unwrap().id.number()
}

fn control(driver: &mut Driver, letter: &str, code: Code) {
    driver.press(Key::Character(letter.into()), code, CTRL);
}

/// Two pinned cards, 12 then 11, before the five of the design. 11 was copied two
/// minutes ago, 12 a day ago.
fn with_pins() -> Vec<Card> {
    let pin = |number, place, ago, text| Card {
        copied_at: history::now() - ago,
        pinned: true,
        place,
        ..demo::text(number, text)
    };
    let mut cards = demo::hand();
    cards.push(pin(11, 200, 120, "12 rue des Lilas"));
    cards.push(pin(12, 100, 86_400, "FR76 3000"));
    cards
}

fn status(status: Status) -> Message {
    Message::Heard(Ok(Status {
        version: env!("CARGO_PKG_VERSION").into(),
        ..status
    }))
}

#[test]
fn pinned_cards_are_edges_that_fan_out_when_they_are_reached() {
    with_globals(|| {
        let mut driver = on_screen(app(with_pins()));
        // The first copy is on the clipboard, so the next one is raised.
        assert_eq!(raised(&driver), 2);
        let numbers = |app: &App| -> Vec<Option<usize>> {
            let (leaves, _) = app.leaves(history::now());
            leaves.iter().map(|leaf| leaf.number).collect()
        };
        let expected = [None, None, Some(1), Some(2), Some(3), Some(4), Some(5)];
        assert_eq!(numbers(&driver.app), expected);

        // A click on the edge raises the card and does not take it.
        driver.click(40.0, 420.0);
        assert!([11, 12].contains(&raised(&driver)));
        assert_eq!(words(&driver.app), t("hint_pin"));
        driver.named(Named::Home, Code::Home);
        assert_eq!(raised(&driver), 1);
        driver.named(Named::ArrowLeft, Code::ArrowLeft);
        assert_eq!(raised(&driver), 11);
        driver.named(Named::ArrowLeft, Code::ArrowLeft);
        driver.named(Named::ArrowLeft, Code::ArrowLeft);
        assert_eq!(raised(&driver), 12, "the end");

        // The digits are those of the last copies.
        driver.press(Key::Character("&".into()), Code::Digit1, Modifiers::empty());
        assert_eq!(raised(&driver), 1);
        // Fanned out, a click takes a pinned card as any other.
        driver.named(Named::ArrowLeft, Code::ArrowLeft);
        driver.wait(0.05);
        driver.click(100.0, 420.0);
        assert_eq!(raised(&driver), 12);
    });
}

#[test]
fn the_outline_of_a_lost_copy_stands_after_the_pinned_cards() {
    with_globals(|| {
        let lost = || {
            status(Status {
                last: refused_copy(NotKept::Listed(Some("KeePassXC".into()))),
                ..Status::default()
            })
        };
        let hand = with(app(with_pins()), [lost()]);
        let (leaves, chosen) = hand.leaves(history::now());
        assert!(leaves[2].face.is_outline() && !leaves[1].face.is_outline());
        assert_eq!(
            leaves[chosen].key,
            hand.raised_card().unwrap().id.number() as u64
        );

        // Without any copy left, beside the pinned cards.
        let pins = with_pins().split_off(5);
        let hand = with(app(pins), [lost()]);
        let (leaves, chosen) = hand.leaves(history::now());
        assert!(leaves[2..].iter().all(|leaf| leaf.face.is_outline()));
        assert_eq!((chosen, leaves[chosen].key), (1, 11));
    });
}

#[test]
fn a_pinned_card_moves_one_step_at_a_time() {
    with_globals(|| {
        let mut driver = on_screen(app(with_pins()));
        let step = |driver: &mut Driver, key, code| {
            driver.press(Key::Named(key), code, CTRL | Modifiers::SHIFT);
        };
        step(&mut driver, Named::ArrowLeft, Code::ArrowLeft);
        assert_eq!(words(&driver.app), t("move_only_pins"));
        let _ = driver.app.go_to(1);
        step(&mut driver, Named::ArrowRight, Code::ArrowRight);
        assert!(!driver.app.is_moving_pin, "a copy is not a place for it");
        step(&mut driver, Named::ArrowLeft, Code::ArrowLeft);
        assert!(driver.app.is_moving_pin, "the next step waits");

        let mut cards = with_pins();
        (cards[5].place, cards[6].place) = (100, 200);
        let _ = driver.app.update(Message::Read(Ok(Some(cards))));
        assert!(!driver.app.is_moving_pin);
        assert_eq!((driver.app.chosen(), raised(&driver)), (0, 11));

        step(&mut driver, Named::ArrowRight, Code::ArrowRight);
        assert!(driver.app.is_moving_pin);
        let refused = Message::Answered(Request::SwapPins(id(11), id(12)), Err(Refusal::NoAnswer));
        let _ = driver.app.update(refused);
        assert!(!driver.app.is_moving_pin);
    });
}

#[test]
fn a_name_is_written_in_the_place_of_the_search() {
    with_globals(|| {
        let mut driver = on_screen(app(demo::hand()));
        driver.named(Named::F2, Code::F2);
        driver.write("été & 2");
        let typed = |driver: &Driver| driver.app.naming.as_ref().unwrap().typed.clone();
        assert_eq!(typed(&driver), "été & 2");
        assert_eq!(driver.app.deck.typed(), "", "nothing is searched for");
        driver.press(Key::Named(Named::Backspace), Code::Backspace, CTRL);
        assert_eq!(typed(&driver), "été & ");
        driver.wheel(-3.0);
        driver.named(Named::ArrowRight, Code::ArrowRight);
        assert_eq!(raised(&driver), 2, "the card stays");
        driver.named(Named::Escape, Code::Escape);
        assert!(driver.app.naming.is_none() && !driver.app.is_leaving);

        // The name shows, and is there to be changed.
        let mut cards = demo::hand();
        for card in &mut cards {
            card.name = Some("adresse".into());
        }
        let mut driver = on_screen(app(cards));
        let (leaves, _) = driver.app.leaves(history::now());
        assert_eq!(leaves[0].name, Some("adresse"));
        assert!(leaves[1].name.is_none() && leaves[1].note.contains("1920 x 1080"));
        assert!(leaves[3].note.contains("#ff7c1e") && leaves[4].note.contains("3 fichiers"));
        driver.named(Named::F2, Code::F2);
        assert_eq!(typed(&driver), "adresse");
        // A click elsewhere ends it, and takes no card.
        driver.click(620.0, 420.0);
        assert!(driver.app.naming.is_none() && !driver.app.is_leaving);
        assert_eq!(raised(&driver), 2);
    });
}

#[test]
fn a_deleted_card_can_come_back_and_rises_then() {
    with_globals(|| {
        let mut left = demo::hand();
        left.remove(1);
        let deleted = Status {
            on_clipboard: Some(id(1)),
            deleted: Some(Deleted {
                cards: vec![id(2)],
                until: history::now() + 8,
            }),
            ..Status::default()
        };
        let messages = [Message::Read(Ok(Some(left))), status(deleted)];
        let mut hand = with(app(demo::hand()), messages);
        assert_eq!(hand.raised_card().unwrap().id, id(3), "the next one");
        let line = hand.state_line();
        assert!(
            line.words.contains("8 s") || line.words.contains("7 s"),
            "{}",
            line.words
        );
        assert!(matches!(
            line.actions[..],
            [(_, Message::Ask(Request::Undo))]
        ));

        let back = Message::Answered(Request::Undo, Ok(Status::default()));
        hand = with(hand, [back, Message::Read(Ok(Some(demo::hand())))]);
        assert_eq!(hand.raised_card().unwrap().id, id(2));
        assert_eq!(words(&hand), t("undone_one"));

        let nothing = Message::Answered(Request::Undo, Err(Refusal::NothingToUndo));
        assert_eq!(with(hand, [nothing]).state_line().tone, Tone::Error);
    });
}

/// The last chance to bring a card back cannot be left out for want of room.
#[test]
fn the_button_that_brings_a_card_back_is_on_every_screen() {
    use crate::i18n::{Locale, set_locale};
    with_globals(|| {
        for locale in [Locale::Fr, Locale::En] {
            for (width, height) in [(380.0, 300.0), (700.0, 420.0), (1160.0, 560.0)] {
                set_locale(locale);
                let deleted = |deleted| {
                    status(Status {
                        on_clipboard: Some(id(1)),
                        deleted,
                        last: refused_copy(NotKept::Secret),
                        ..Status::default()
                    })
                };
                let hidden = Deleted {
                    cards: vec![id(9)],
                    until: history::now() + 8,
                };
                let count = |last: Message| {
                    let hand = with(app(demo::hand()), [last]);
                    Driver::new(hand, width, height).stops().len()
                };
                assert_eq!(count(deleted(None)), 1, "the name alone");
                assert_eq!(count(deleted(Some(hidden))), 2, "{locale:?}, {width}");
            }
        }
    });
}

fn forgetting(cards: Vec<Card>) -> Driver {
    let mut driver = on_screen(app(cards));
    control(&mut driver, "h", Code::KeyH);
    driver
}

fn going(driver: &Driver) -> Vec<u64> {
    let (leaves, _) = driver.app.leaves(history::now());
    let going = leaves.iter().filter(|leaf| leaf.is_going);
    going.map(|leaf| leaf.key).collect()
}

#[test]
fn the_cards_of_the_last_minutes_stand_out_before_they_go() {
    with_globals(|| {
        // Copied 3 min, 12 min, 40 min, 1 h and 2 h ago.
        let mut driver = forgetting(demo::hand());
        assert_eq!(raised(&driver), 1);
        for (steps, expected) in [
            (0, vec![1]),
            (1, vec![1, 2]),
            (1, vec![1, 2, 3]),
            (1, vec![1, 2, 3, 4, 5]),
            (1, vec![1, 2, 3, 4, 5]),
        ] {
            for _ in 0..steps {
                driver.named(Named::ArrowRight, Code::ArrowRight);
            }
            assert_eq!(going(&driver), expected);
            let count = expected.len().to_string();
            assert!(
                words(&driver.app).starts_with(&count),
                "{}",
                words(&driver.app)
            );
        }
        // Letters and the wheel do nothing here.
        driver.write("a");
        driver.wheel(-2.0);
        assert_eq!(driver.app.deck.typed(), "");
        driver.named(Named::Escape, Code::Escape);
        assert!(driver.app.forgetting.is_none() && !driver.app.is_leaving);
        assert_eq!(going(&driver), Vec::<u64>::new());

        // Enter does it, once.
        control(&mut driver, "h", Code::KeyH);
        driver.named(Named::Enter, Code::Enter);
        assert!(driver.app.forgetting.is_none());
        let forgot = Forgot {
            cards: 1,
            clipboard: Emptied::Yes,
        };
        let _ = driver.app.update(Message::Forgot(Ok(forgot)));
        let line = words(&driver.app);
        assert!(line.contains(t("forgot_one")) && line.contains(t("forgot_clipboard")));

        // A click on a card is no answer, and takes no card.
        control(&mut driver, "h", Code::KeyH);
        driver.click(620.0, 420.0);
        assert!(driver.app.forgetting.is_none() && !driver.app.is_leaving);
    });
}

#[test]
fn pinned_cards_go_only_after_a_question() {
    with_globals(|| {
        let mut driver = forgetting(with_pins());
        assert_eq!(going(&driver), [1], "11 is of that time too, and stays");
        driver.named(Named::Enter, Code::Enter);
        assert!(driver.app.forgetting.is_some(), "it asks");
        let kept = || format!("{}, {}", t("forget_some_one"), t("forget_pins_kept_one"));
        assert_eq!(words(&driver.app), kept());
        assert_eq!(raised(&driver), 11, "the card in question is seen");
        assert_eq!(going(&driver), [1]);
        driver.named(Named::ArrowRight, Code::ArrowRight);
        assert_eq!(going(&driver), [11, 1]);
        let among = t("forget_pins_among_one");
        assert_eq!(words(&driver.app), format!("2 cartes à effacer, {among}"));
        driver.named(Named::ArrowLeft, Code::ArrowLeft);
        assert_eq!(going(&driver), [1]);
        assert_eq!(words(&driver.app), kept());
        driver.named(Named::Enter, Code::Enter);
        assert!(driver.app.forgetting.is_none());

        // Everything never means the pinned cards, and does not ask.
        let mut driver = forgetting(with_pins());
        let everything = Message::Answer(Answer::Span(Span::Everything));
        let _ = driver.app.update(everything);
        assert_eq!(going(&driver), [1, 2, 3, 4, 5]);
        driver.named(Named::Enter, Code::Enter);
        assert!(driver.app.forgetting.is_none());
    });
}

#[test]
fn keeping_the_only_cards_of_that_time_closes_the_line() {
    with_globals(|| {
        let ask = || {
            let mut cards = with_pins();
            cards.remove(0);
            let mut driver = forgetting(cards);
            assert_eq!(words(&driver.app), t("forget_only_pins"));
            driver.named(Named::Enter, Code::Enter);
            driver
        };
        let mut driver = ask();
        let (nothing, _) = driver.app.state_line().actions[0];
        assert_eq!(
            nothing, "forget_close",
            "it erases nothing and does not say so"
        );
        driver.named(Named::Enter, Code::Enter);
        assert!(driver.app.forgetting.is_none() && driver.app.working.is_none());
        assert_eq!(words(&driver.app), t("forget_kept_all"));

        let mut driver = ask();
        driver.named(Named::ArrowRight, Code::ArrowRight);
        assert_eq!(words(&driver.app), t("forget_pins_one"));
        let (erase, _) = driver.app.state_line().actions[0];
        assert_eq!(erase, "forget_enter");
        driver.named(Named::Enter, Code::Enter);
        assert_eq!(words(&driver.app), t("working_forget"));
    });
}

#[test]
fn a_long_work_is_said_until_it_is_done() {
    with_globals(|| {
        let mut driver = forgetting(demo::hand());
        driver.named(Named::Enter, Code::Enter);
        // The daemon has no time for the question of every moment.
        let _ = driver.app.update(Message::Heard(Err(Refusal::NoAnswer)));
        assert_eq!(words(&driver.app), t("working_forget"));
        assert!(driver.app.status().is_some());
        let forgot = Forgot {
            cards: 1,
            clipboard: Emptied::Yes,
        };
        let _ = driver.app.update(Message::Forgot(Ok(forgot)));
        assert!(words(&driver.app).starts_with(t("forgot_one")));

        // Without a daemon the hand does it, and may not end before.
        let stopped = Message::Heard(Err(Refusal::NotRunning));
        let hand = with(
            app(demo::hand()),
            [stopped, Message::AskToForget, Message::Forget],
        );
        let hand = with(hand, [Message::Leave]);
        assert!(!hand.is_leaving);
        let left = Forgot {
            cards: 1,
            clipboard: Emptied::StillThere,
        };
        let hand = with(hand, [Message::Forgot(Ok(left))]);
        assert!(hand.is_leaving);
        let hand = with(app(demo::hand()), [Message::Forgot(Ok(left))]);
        let line = hand.state_line();
        assert_eq!(line.tone, Tone::Warning, "it can still be pasted");
        assert!(line.words.ends_with(t("forgot_not_clipboard")));

        let moves = [
            Message::TogglePreferences,
            Message::Edit(Edit::MemoryOnly(true)),
        ];
        let hand = with(app(demo::hand()), moves);
        assert_eq!(words(&hand), t("working_move"));
        let hand = with(
            hand,
            [Message::Answered(Request::Reload, Err(Refusal::NoAnswer))],
        );
        assert_eq!(hand.state_line().tone, Tone::Error);
    });
}

#[test]
fn the_page_opens_the_line_with_the_key_that_it_names() {
    with_globals(|| {
        let page = [
            Message::TogglePreferences,
            Message::Edit(Edit::Category(PRIVACY)),
        ];
        let mut driver = Driver::new(with(app(demo::hand()), page.clone()), 1160.0, 800.0);
        control(&mut driver, "h", Code::KeyH);
        assert!(driver.app.forgetting.is_some() && !driver.app.page.open);
        // There is no line before the first copy.
        let new = Message::Read(Ok(None));
        let mut driver = Driver::new(with(opening(OVERLAY), [new]), 1160.0, 800.0);
        driver.app = with(driver.app, page);
        control(&mut driver, "h", Code::KeyH);
        assert!(driver.app.page.open);
    });
}

#[test]
fn the_hint_of_a_search_names_no_card_that_has_no_number() {
    with_globals(|| {
        let mut driver = on_screen(app(with_pins()));
        let index = Message::Indexed(Ok(demo::index_of(&with_pins())));
        let _ = driver.app.update(index);
        driver.write("lilas");
        assert_eq!(driver.app.deck.found().len(), 1);
        assert_eq!(
            words(&driver.app),
            "Entrée copie, Haut agrandit, /image filtre"
        );
        let _ = driver.app.update(Message::ClearSearch);
        driver.write("o");
        assert!(driver.app.deck.found().len() - driver.app.deck.pins() > 1);
        assert_eq!(words(&driver.app), t("hint_search"));
    });
}

#[test]
fn a_pinned_card_does_not_jump_over_one_that_the_search_hides() {
    with_globals(|| {
        let mut cards = with_pins();
        // From the left: 12, 11, 13.
        cards.push(Card {
            pinned: true,
            place: 300,
            ..demo::text(13, "FR76 4000")
        });
        let mut driver = on_screen(app(cards.clone()));
        let _ = driver
            .app
            .update(Message::Indexed(Ok(demo::index_of(&cards))));
        driver.write("fr76");
        let _ = driver.app.go_to(0);
        assert_eq!(raised(&driver), 12);
        let _ = driver.app.update(Message::MovePin(1));
        assert!(!driver.app.is_moving_pin);
        assert_eq!(words(&driver.app), t("move_not_in_a_search"));
        // Those that the filter shows are all of them.
        let _ = driver.app.update(Message::ClearSearch);
        driver.write("/pinned ");
        let _ = driver.app.go_to(0);
        let _ = driver.app.update(Message::MovePin(1));
        assert!(driver.app.is_moving_pin);
    });
}

#[test]
fn a_name_and_a_place_can_be_given_without_the_keyboard() {
    with_globals(|| {
        let mut driver = on_screen(app(with_pins()));
        let _ = driver.app.go_to(0);
        assert!(!driver.app.can_move_pin(-1) && driver.app.can_move_pin(1));
        let _ = driver.app.update(Message::Name);
        assert!(driver.app.naming.is_some());
        // A copy has no place to go.
        let _ = driver.app.go_to(3);
        assert!(!driver.app.can_move_pin(-1) && !driver.app.can_move_pin(1));
    });
}

#[test]
fn there_can_be_nothing_to_forget_but_a_copy_without_a_card() {
    with_globals(|| {
        let mut old = demo::hand();
        old.remove(0);
        let mut driver = forgetting(old.clone());
        assert_eq!(words(&driver.app), t("forget_nothing"));
        driver.named(Named::Enter, Code::Enter);
        assert!(driver.app.forgetting.is_some(), "there is nothing to do");

        let secret = status(Status {
            last: refused_copy(NotKept::Secret),
            ..Status::default()
        });
        let _ = driver.app.update(secret);
        assert_eq!(words(&driver.app), t("forget_no_card"));
        driver.named(Named::Enter, Code::Enter);
        assert!(driver.app.forgetting.is_none());
        // No card at all.
        let mut driver = forgetting(Vec::new());
        assert_eq!(words(&driver.app), t("forget_nothing"));
        driver.named(Named::Enter, Code::Enter);
    });
}

#[test]
fn a_lock_closes_the_hand_and_pastes_nothing() {
    with_globals(|| {
        let mut driver = on_screen(app(demo::hand()));
        driver.press(Key::Named(Named::Enter), Code::Enter, Modifiers::SHIFT);
        assert!(driver.app.pastes);
        // The card is on the clipboard, and the lock comes before the paste.
        let taken = Message::Answered(Request::Take(id(2)), Ok(Status::default()));
        let _ = driver.app.update(taken);
        let _ = driver.app.update(Message::Locked);
        assert!(driver.app.is_leaving);
        assert!(driver.app.ending().paste.is_none());
    });
}

#[test]
fn programs_go_on_the_list_and_leave_it() {
    with_globals(|| {
        let source = demo::program;
        let programs = Programs {
            windows: Windows::Known,
            open: vec![source("Firefox"), source("Bitwarden")],
            suggested: vec![source("Bitwarden")],
            listed: Vec::new(),
        };
        let mut hand = with(
            app(demo::hand()),
            [
                Message::TogglePreferences,
                Message::Edit(Edit::Category(PRIVACY)),
                Message::Programs(programs),
            ],
        );
        let add = |class: &str| Message::Edit(Edit::Exclude(class.into()));
        hand = with(hand, [add("bitwarden"), add("firefox"), add("bitwarden")]);
        assert_eq!(hand.prefs.history.never_kept, ["firefox", "bitwarden"]);
        let taken = Message::Edit(Edit::Include("firefox".into()));
        hand = with(hand, [taken]);
        assert_eq!(hand.prefs.history.never_kept, ["bitwarden"]);
    });
}

#[test]
fn a_new_home_that_waits_for_the_service_is_announced() {
    with_globals(|| {
        let stopped = Message::Heard(Err(Refusal::NotRunning));
        let change = Message::Edit(Edit::MemoryOnly(true));
        let hand = with(app(demo::hand()), [stopped, change]);
        assert!(hand.prefs.history.memory_only);
        assert_eq!(words(&hand), t("memory_later"));
        let running = with(app(demo::hand()), [Message::Edit(Edit::MemoryOnly(true))]);
        assert!(running.notice.is_none());
    });
}

/// With the smallest and the largest letters, in both languages.
#[test]
fn every_answer_of_the_line_is_in_the_window_and_none_on_another() {
    use crate::i18n::{Locale, set_locale};
    use colony_ui::preferences::Change;
    use colony_ui::{FontSize, TextSize};
    with_globals(|| {
        let sizes = [
            (FontSize::Small, TextSize::Small),
            (FontSize::Large, TextSize::XLarge),
        ];
        for (font, text) in sizes {
            for locale in [Locale::En, Locale::Fr] {
                for (width, height) in [(380.0, 300.0), (640.0, 400.0), (1160.0, 560.0)] {
                    let change = |change| Message::Edit(Edit::Standard(change));
                    let mut hand = app(with_pins());
                    let changes = [Change::FontSize(font), Change::TextSize(text)];
                    hand = with(hand, changes.map(change));
                    set_locale(locale);
                    hand = with(hand, [Message::DismissNotice, Message::AskToForget]);
                    // The first question, then the one about the pinned cards.
                    for answers in [4, 2] {
                        let mut driver = Driver::new(hand, width, height);
                        driver.wait(0.05);
                        let stops: Vec<_> = driver.stops().into_iter().map(|it| it.0).collect();
                        let what = format!("{answers} answers at {width}, {font:?}, {locale:?}");
                        // The name, the answers, and the button.
                        assert_eq!(stops.len(), answers + 2, "{what}");
                        for (index, stop) in stops.iter().enumerate() {
                            let is_in = stop.x >= 0.0 && stop.x + stop.width <= width + 1.0;
                            assert!(is_in, "{what}: {stop:?}");
                            for other in &stops[..index] {
                                let both = stop.intersection(other);
                                let is_apart =
                                    both.is_none_or(|it| it.width < 1.0 || it.height < 1.0);
                                assert!(is_apart, "{what}: {stop:?} on {other:?}");
                            }
                        }
                        hand = with(driver.app, [Message::Forget]);
                    }
                }
                crate::preferences::Prefs::default().apply();
            }
        }
    });
}
