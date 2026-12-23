//! What the hand does with the keyboard, the pointer and the answers of the
//! daemon. The tasks go to a daemon of the test, or nowhere.

use super::demo::{self, OVERLAY, app, id, opening, with, with_globals};
use super::driver::Driver;
use super::{App, Edit, HISTORY, Message, Tone, Turn, Wanted};
use crate::engine::Places;
use crate::engine::StorageProblem;
use crate::engine::control::{NotKept, Refusal, Request, Status};
use crate::engine::service::State as Service;
use crate::i18n::t;
use crate::preferences;
use crate::preferences::tests::Folder;
use colony_ui::preferences::Change;
use colony_ui::{FontSize, set_reduced_motion};
use iced::keyboard::key::{Code, Named};
use iced::keyboard::{Key, Modifiers};

/// Without motion, everything is in its place after a few frames.
fn on_screen(app: App) -> Driver {
    set_reduced_motion(true);
    let mut driver = Driver::new(app, 1160.0, 560.0);
    driver.wait(0.05);
    driver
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
        let mut driver = on_screen(app(demo::full_hand()));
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
        assert_eq!(driver.app.deck.query(), "GIT");
        assert_eq!(raised(&driver), 3);
        driver.named(Named::Backspace, Code::Backspace);
        assert_eq!(driver.app.deck.query(), "GI");
        // A digit that is typed during a search belongs to it.
        driver.press(Key::Character("&".into()), Code::Digit1, Modifiers::empty());
        assert_eq!(driver.app.deck.query(), "GI&");
        assert!(driver.app.deck.chosen_card().is_none());
        driver.press(
            Key::Named(Named::Backspace),
            Code::Backspace,
            Modifiers::COMMAND,
        );
        assert_eq!(driver.app.deck.query(), "");

        driver.write("xion");
        driver.named(Named::Escape, Code::Escape);
        assert_eq!(driver.app.deck.query(), "");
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
        let delete = |driver: &mut Driver| {
            driver.press(Key::Named(Named::Delete), Code::Delete, Modifiers::SHIFT);
        };
        delete(&mut driver);
        assert_eq!(words(&driver.app), t("delete_pinned"));
        assert_eq!(driver.app.about_to_delete, Some(id(2)));
        // Another card takes the question away.
        driver.named(Named::ArrowRight, Code::ArrowRight);
        assert_eq!(driver.app.about_to_delete, None);
        driver.named(Named::ArrowLeft, Code::ArrowLeft);
        delete(&mut driver);
        assert_eq!(driver.app.about_to_delete, Some(id(2)), "asked again");
        delete(&mut driver);
        assert_eq!(driver.app.about_to_delete, None, "and done");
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
        assert_eq!(app.wanted, Some(Wanted::Card(id(3))));
        assert_eq!(words(&app), t("step_starting"));

        // It cannot start: the reason shows, and nothing is asked again.
        let failed = Message::Service(Err("La raison.".into()));
        let app = with(app, [failed]);
        assert_eq!(words(&app), "La raison.");
        assert_eq!((app.wanted, app.turn), (None, None));

        // Something else was done while it started.
        let mut driver = on_screen(take(app));
        driver.named(Named::ArrowRight, Code::ArrowRight);
        assert_eq!(driver.app.wanted, None);
    });
}

#[test]
fn enter_waits_for_a_search_that_is_not_over() {
    with_globals(|| {
        let mut driver = on_screen(app(demo::hand()));
        driver.write("xion");
        driver.press(Key::Named(Named::Enter), Code::Enter, Modifiers::SHIFT);
        assert_eq!(driver.app.wanted, Some(Wanted::Found { paste: true }));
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

#[test]
fn the_line_says_what_is_wrong_and_nothing_of_an_empty_copy() {
    with_globals(|| {
        let line = |status: Status| {
            let app = with(app(demo::hand()), [Message::Heard(Ok(status))]);
            app.state_line()
        };
        let refused = |reason| Status {
            last_refused: Some(reason),
            ..Status::default()
        };
        assert_eq!(line(Status::default()).words, t("hint_paste"));
        assert_eq!(line(refused(NotKept::Blank)).words, t("hint_paste"));
        assert_eq!(line(refused(NotKept::Secret)).words, t("not_kept_secret"));
        let full = line(refused(NotKept::Storage(StorageProblem::DiskFull)));
        assert_eq!(full.words, t("storage_disk_full"));
        let paused = line(Status {
            paused: true,
            last_refused: Some(NotKept::Paused),
            ..Status::default()
        });
        assert_eq!(paused.words, t("state_paused"));
        assert!(paused.action.is_some());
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
        assert!(driver.app.state_line().action.is_some());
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
        let leaves = driver.app.leaves(0);
        assert_eq!(leaves.len(), 4, "three steps and the card");
        assert_eq!(leaves[3].number, Some(4));

        // Letters have nothing to search in yet.
        driver.write("a");
        assert_eq!(driver.app.deck.query(), "");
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
        assert!(!places.has_shortcut());
        let mut app = app(demo::hand());
        app.places = Some(places.clone());
        app.lacks_shortcut = true;
        let line = app.state_line();
        assert_eq!(line.words, t("state_no_shortcut"));
        let (_, copy) = line.action.unwrap();
        let app = with(app, [copy, Message::DismissNotice]);
        assert_eq!(words(&app), t("hint_paste"));
        assert!(places.has_shortcut(), "and it is not proposed next time");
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
        assert_eq!(lowered.cards, 2, "the two that are older than an hour");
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
    use crate::engine::control;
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
                    Message::Touch(crate::ui::hand::Touch::Pin(3)),
                    Request::Pin(id(4)),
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
                    Request::Delete(id(4)),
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
}
