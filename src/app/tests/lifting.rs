//! Several cards at once.

use super::{on_screen, words};
use crate::app::demo::{self, app, id, with, with_globals};
use crate::app::driver::Driver;
use crate::app::lift::Joint;
use crate::app::{Message, Tone};
use crate::engine::Card;
use crate::engine::control::{Deleted, Request, Status};
use crate::engine::history;
use crate::i18n::{t, t_with};
use iced::keyboard::key::{Code, Named};
use iced::keyboard::{self, Key, Modifiers};

const CTRL: Modifiers = Modifiers::COMMAND;
const SHIFT: Modifiers = Modifiers::SHIFT;

fn press(driver: &mut Driver, key: Named, code: Code, modifiers: Modifiers) {
    driver.press(Key::Named(key), code, modifiers);
}

fn right(driver: &mut Driver, modifiers: Modifiers) {
    press(driver, Named::ArrowRight, Code::ArrowRight, modifiers);
}

fn left(driver: &mut Driver, modifiers: Modifiers) {
    press(driver, Named::ArrowLeft, Code::ArrowLeft, modifiers);
}

fn lifted(driver: &Driver) -> Vec<i64> {
    let lifted = driver.app.lifted().iter();
    lifted.map(|card| card.number()).collect()
}

/// The number on each card, for those that have one.
fn badges(driver: &Driver) -> Vec<(u64, usize)> {
    let (leaves, _) = driver.app.leaves(history::now());
    let badges = leaves.iter().map(|leaf| (leaf.key, leaf.number));
    badges.filter_map(|(key, it)| Some((key, it?))).collect()
}

/// The hand of the design with these cards lifted.
fn with_lifted(cards: Vec<Card>, ids: &[i64]) -> Driver {
    let index = demo::index_of(&cards);
    let app = with(app(cards), [Message::Indexed(Ok(index))]);
    let mut driver = on_screen(app);
    for number in ids {
        let place = driver.app.place_of(*number as u64).unwrap();
        let _ = driver.app.go_to(place);
        press(&mut driver, Named::Space, Code::Space, CTRL);
    }
    driver
}

#[test]
fn shift_and_the_arrows_lift_and_put_back_as_a_selection_does() {
    with_globals(|| {
        // The second card is raised.
        let mut driver = on_screen(app(demo::hand()));
        right(&mut driver, SHIFT);
        assert_eq!(lifted(&driver), [2, 3]);
        right(&mut driver, SHIFT);
        assert_eq!(lifted(&driver), [2, 3, 4]);
        left(&mut driver, SHIFT);
        assert_eq!(lifted(&driver), [2, 3]);
        // Without Shift, only the raised card changes.
        right(&mut driver, Modifiers::empty());
        right(&mut driver, Modifiers::empty());
        press(&mut driver, Named::Space, Code::Space, CTRL);
        assert_eq!(lifted(&driver), [2, 3, 5]);
        // At the end of the hand nothing is lifted twice.
        right(&mut driver, SHIFT);
        assert_eq!(lifted(&driver), [2, 3, 5]);
        assert_eq!(badges(&driver), [(2, 1), (3, 2), (5, 3)]);
        // It puts one back from the middle, and the others close up.
        let _ = driver.app.go_to(2);
        press(&mut driver, Named::Space, Code::Space, CTRL);
        assert_eq!(badges(&driver), [(2, 1), (5, 2)]);
    });
}

#[test]
fn the_order_outlives_a_search_and_the_end_of_a_card() {
    with_globals(|| {
        let mut driver = with_lifted(demo::hand(), &[4, 1, 3]);
        assert_eq!(badges(&driver), [(1, 2), (3, 3), (4, 1)]);
        driver.write("cargo");
        assert_eq!(badges(&driver), [(1, 2)], "the others are hidden");
        assert_eq!(lifted(&driver), [4, 1, 3]);
        let mut cards = demo::hand();
        cards.remove(0);
        let _ = driver.app.update(Message::Read(Ok(Some(cards))));
        press(&mut driver, Named::Escape, Code::Escape, Modifiers::empty());
        assert_eq!(badges(&driver), [(3, 2), (4, 1)]);
    });
}

#[test]
fn escape_ends_the_search_then_puts_the_cards_back_then_closes() {
    with_globals(|| {
        let mut driver = with_lifted(demo::hand(), &[1, 3]);
        press(
            &mut driver,
            Named::ArrowUp,
            Code::ArrowUp,
            Modifiers::empty(),
        );
        assert!(driver.app.close_up.is_some());
        let mut escape = || {
            press(&mut driver, Named::Escape, Code::Escape, Modifiers::empty());
            (
                driver.app.close_up.is_some(),
                driver.app.lifted().len(),
                driver.app.is_leaving,
            )
        };
        assert_eq!(escape(), (false, 2, false));
        assert_eq!(escape(), (false, 0, false));
        assert_eq!(escape(), (false, 0, true));
    });
}

#[test]
fn the_line_says_what_enter_does_with_them() {
    with_globals(|| {
        let line = |ids: &[i64]| words(&with_lifted(demo::full_hand(), ids).app);
        let of = |key: &str, count: &str| t_with(key, &[("count", count)]);
        assert_eq!(line(&[3]), t("lift_first"));
        assert_eq!(line(&[1, 3, 4]), of("lift_lines", "3"));
        assert_eq!(line(&[2, 1]), of("lift_pile", "2"), "a picture and a text");
        assert_eq!(line(&[2, 11]), of("lift_pile", "2"), "two pictures");
        assert_eq!(line(&[5, 1]), of("lift_pile", "2"), "files and a text");
        assert_eq!(line(&[5, 15]), of("lift_files", "4"));
        // Two of the twelve are gone.
        let lost = format!("{}, {}", of("lift_files", "10"), of("lift_lost", "2"));
        assert_eq!(line(&[16]), t("lift_first"));
        assert_eq!(line(&[16, 5]), lost.replace("10", "13"));
    });
}

#[test]
fn the_way_to_join_texts_is_chosen_and_kept() {
    with_globals(|| {
        let mut driver = with_lifted(demo::hand(), &[1, 3]);
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("preferences.json");
        driver.app.prefs_path = Some(file.clone());
        for joint in [Joint::Space, Joint::Comma, Joint::Tab, Joint::OneByOne] {
            driver.press(Key::Character("j".into()), Code::KeyJ, CTRL);
            assert_eq!(driver.app.prefs.joint, joint);
            assert_eq!(crate::preferences::load(&file).unwrap().joint, joint);
        }
        // Nothing to join: the key does nothing.
        let mut driver = with_lifted(demo::hand(), &[1, 2]);
        driver.press(Key::Character("j".into()), Code::KeyJ, CTRL);
        assert_eq!(driver.app.prefs.joint, Joint::Line);
    });
}

#[test]
fn a_digit_does_not_take_one_card_among_the_lifted() {
    with_globals(|| {
        let mut driver = with_lifted(demo::hand(), &[1, 3]);
        driver.press(Key::Character("&".into()), Code::Digit1, Modifiers::empty());
        assert_eq!(words(&driver.app), t("lift_digit"));
        assert_eq!(lifted(&driver), [1, 3]);
    });
}

#[test]
fn control_and_a_click_lift_a_card() {
    with_globals(|| {
        let mut driver = on_screen(app(demo::hand()));
        let modifiers = |driver: &mut Driver, keys| {
            driver.tell(keyboard::Event::ModifiersChanged(keys));
        };
        modifiers(&mut driver, CTRL);
        driver.click(620.0, 440.0);
        assert_eq!(lifted(&driver), [3]);
        driver.wait(0.5);
        driver.click(100.0, 440.0);
        assert_eq!(lifted(&driver), [3, 1]);
        modifiers(&mut driver, Modifiers::empty());
        assert!(!driver.app.is_leaving);
    });
}

/// The bin of a card that is not lifted is for this card.
#[test]
fn a_sign_of_another_card_leaves_the_lifted_ones_alone() {
    with_globals(|| {
        let mut driver = with_lifted(demo::hand(), &[1, 3]);
        let place = driver.app.place_of(4).unwrap();
        let _ = driver.app.go_to(place);
        assert_eq!(driver.app.targets_of_raised(), [id(4)]);
        assert_eq!(driver.app.targets(), [id(1), id(3)], "for the keys");
        let _ = driver.app.go_to(driver.app.place_of(3).unwrap());
        assert_eq!(driver.app.targets_of_raised(), [id(1), id(3)]);
    });
}

#[test]
fn pinned_cards_among_them_are_deleted_the_second_time() {
    with_globals(|| {
        let mut driver = with_lifted(demo::full_hand(), &[1, 2, 7]);
        press(&mut driver, Named::Delete, Code::Delete, SHIFT);
        let line = driver.app.state_line();
        assert_eq!(line.words, t_with("delete_pins_among", &[("count", "2")]));
        assert_eq!(line.tone, Tone::Warning);
        // Another card is lifted since: it is another question.
        press(&mut driver, Named::Space, Code::Space, CTRL);
        press(&mut driver, Named::Space, Code::Space, CTRL);
        press(&mut driver, Named::Delete, Code::Delete, SHIFT);
        assert_eq!(driver.app.about_to_delete.len(), 3);
        press(&mut driver, Named::Delete, Code::Delete, SHIFT);
        assert!(driver.app.about_to_delete.is_empty());
    });
}

#[test]
fn cards_that_were_deleted_together_come_back_together() {
    with_globals(|| {
        let mut left = demo::hand();
        left.drain(..2);
        let heard = Message::Heard(Ok(Status {
            version: env!("CARGO_PKG_VERSION").into(),
            deleted: Some(Deleted {
                cards: vec![id(1), id(2)],
                until: history::now() + 8,
            }),
            ..Status::default()
        }));
        let driver = with_lifted(demo::hand(), &[1, 2]);
        let app = with(driver.app, [Message::Read(Ok(Some(left))), heard]);
        assert!(app.lifted().is_empty());
        let line = app.state_line();
        assert!(
            line.words.starts_with("2 cartes supprimées"),
            "{}",
            line.words
        );
        let back = Message::Answered(Request::Undo, Ok(Status::default()));
        let app = with(app, [back, Message::Read(Ok(Some(demo::hand())))]);
        assert_eq!(words(&app), "2 cartes sont revenues.");
        assert_eq!(app.raised_card().unwrap().id, id(1));
    });
}
