//! Draws the hand in all of its states, without a display. Every run checks that
//! each one can be drawn. To look at them, name a folder that exists:
//!
//! `TACHY_PICTURES=/some/folder cargo test pictures`

use super::deck::{Detail, Small};
use super::demo::{self, OVERLAY, app, opening, refused_copy, with, with_globals};
use super::driver::{self, Driver};
use super::{App, Edit, HISTORY, Message, PRIVACY, SHORTCUTS, Surface};
use crate::engine::StorageProblem;
use crate::engine::control::{Deleted, HiddenCard, NotKept, Refusal, Request, Status, Windows};
use crate::engine::history::{self, Space};
use crate::engine::programs::Programs;
use crate::engine::search::Words;
use crate::engine::service::State as Service;
use crate::engine::{Card, CardId};
use crate::i18n::{Locale, set_locale};
use crate::ui::zoom::Move;
use colony_ui::preferences::Change;
use colony_ui::{FontSize, TextSize, set_reduced_motion};
use iced::Size;
use iced::keyboard::Modifiers;
use iced::keyboard::key::{Code, Named};
use std::path::PathBuf;

/// The screen of the design.
const WIDTH: f32 = 1160.0;
const HEIGHT: f32 = 560.0;

/// Draws a screen, and saves it when the pictures were asked for.
fn save(driver: &mut Driver, name: &str) -> Vec<u8> {
    let is_wanted = std::env::var_os("TACHY_PICTURES").is_some();
    // As large as the picture of the design when someone looks at it.
    let (size, pixels) = driver.picture(if is_wanted { 1.5 } else { 1.0 });
    keep(&pixels, size, name);
    pixels
}

fn keep(pixels: &[u8], size: Size<u32>, name: &str) {
    if let Some(folder) = std::env::var_os("TACHY_PICTURES") {
        let path = PathBuf::from(folder).join(format!("{name}.png"));
        image::save_buffer(
            path,
            pixels,
            size.width,
            size.height,
            image::ColorType::Rgba8,
        )
        .unwrap();
    }
}

fn sized(app: App, width: f32, height: f32, name: &str) -> Vec<u8> {
    let mut driver = Driver::new(app, width, height);
    driver.wait(0.6);
    save(&mut driver, name)
}

fn shot(app: App, name: &str) -> Vec<u8> {
    sized(app, WIDTH, HEIGHT, name)
}

fn design() -> App {
    app(demo::hand())
}

fn heard(app: App, status: Status) -> App {
    let version = env!("CARGO_PKG_VERSION").into();
    with(app, [Message::Heard(Ok(Status { version, ..status }))])
}

/// The last copy was not kept.
fn refusing(app: App, reason: NotKept) -> App {
    let status = Status {
        last: refused_copy(reason),
        ..Status::default()
    };
    heard(app, status)
}

fn refused(app: App, refusal: Refusal) -> App {
    with(app, [Message::Heard(Err(refusal))])
}

/// Before the first copy, with a service in this state.
fn new_user(service: Service) -> App {
    with(
        opening(OVERLAY),
        [
            Message::Read(Ok(None)),
            Message::Service(Ok(service)),
            Message::Heard(Err(Refusal::NotRunning)),
        ],
    )
}

fn measured(is_in_memory: bool) -> Message {
    Message::Measured(Some(Space {
        history: 12_300_000,
        is_in_memory,
        pins: 3_400_000,
        pin_count: 7,
    }))
}

/// Opens Preferences on a category, with some of its sections.
fn page(app: App, category: usize, sections: &[&'static str]) -> App {
    let open = [
        Message::TogglePreferences,
        Message::Edit(Edit::Category(category)),
        measured(false),
    ];
    let sections = sections.iter().map(|key| Message::Edit(Edit::Section(key)));
    with(app, open.into_iter().chain(sections))
}

#[test]
fn pictures_of_the_design() {
    with_globals(|| {
        shot(design(), "main");
        sized(design(), 1920.0, 1080.0, "main-1920x1080");
        sized(app(demo::full_hand()), 1920.0, 1080.0, "full-1920x1080");
        sized(app(demo::full_hand()), 3440.0, 1440.0, "full-3440x1440");
        for (family, variant, name) in [
            ("stellar_blade", "enya", "main-light-enya"),
            ("parchment", "light", "main-light-parchment"),
            ("catppuccin", "mocha", "main-dark-mocha"),
            ("gruvbox", "dark", "main-dark-gruvbox"),
        ] {
            colony_ui::set_active_theme(family, variant);
            shot(design(), name);
        }
    });
}

#[test]
fn pictures_of_the_cards() {
    with_globals(|| {
        set_reduced_motion(true);
        for raised in 0..demo::full_hand().len() {
            let app = with(
                app(demo::full_hand()),
                [Message::Touch(crate::ui::hand::Touch::Step(
                    raised as i32 - 1,
                ))],
            );
            shot(app, &format!("raised-{:02}", raised + 1));
        }
    });
}

#[test]
fn pictures_of_the_pointer_and_the_keyboard() {
    with_globals(|| {
        let plain = shot(design(), "main");
        let mut seen = vec![plain];
        let mut driver = Driver::new(design(), WIDTH, HEIGHT);
        driver.wait(0.6);
        for (name, x, y) in [
            ("hover-card", 620.0, 440.0),
            ("hover-pin", 706.0, 488.0),
            ("hover-delete", 678.0, 488.0),
            ("hover-raised-delete", 460.0, 510.0),
            ("hover-raised", 380.0, 430.0),
            ("hover-name", 60.0, 280.0),
        ] {
            driver.point_at(x, y);
            driver.wait(0.4);
            seen.push(save(&mut driver, name));
        }
        driver.point_at(620.0, 440.0);
        driver.hold();
        driver.wait(0.4);
        seen.push(save(&mut driver, "pressed-card"));

        let mut driver = Driver::new(design(), WIDTH, HEIGHT);
        driver.wait(0.6);
        driver.tab();
        let _ = driver.app.update(Message::Focused(true));
        seen.push(save(&mut driver, "focus-name"));

        let texts = ["", "cargo", "capture", "colony", "couleur", "xion"];
        let searched = [Message::Indexed(Ok(demo::index(&texts)))];
        let mut driver = Driver::new(with(design(), searched), WIDTH, HEIGHT);
        driver.write("c");
        driver.wait(0.4);
        seen.push(save(&mut driver, "search"));

        for (index, picture) in seen.iter().enumerate() {
            assert!(
                !seen[..index].contains(picture),
                "state {index} looks like another one"
            );
        }
    });
}

#[test]
fn pictures_of_the_movement() {
    with_globals(|| {
        let mut driver = Driver::new(design(), WIDTH, HEIGHT);
        for frame in 0..5 {
            driver.wait(0.03);
            save(&mut driver, &format!("rise-{frame}"));
        }
        driver.wait(0.5);
        driver.named(Named::ArrowRight, Code::ArrowRight);
        driver.wait(0.03);
        save(&mut driver, "between-two-cards");
        let gone = Message::Heard(Err(Refusal::NotRunning));
        let _ = driver.app.update(gone);
        for frame in 0..3 {
            driver.wait(0.03);
            save(&mut driver, &format!("outline-comes-{frame}"));
        }
    });
}

#[test]
fn pictures_of_the_states() {
    with_globals(|| {
        shot(opening(OVERLAY), "loading");
        shot(new_user(Service::Missing), "first-run");
        shot(
            with(new_user(Service::Missing), [Message::Start]),
            "first-run-starting",
        );
        let started = [
            Message::Service(Ok(Service::Active)),
            Message::Read(Ok(Some(vec![demo::text(1, "ce qui était déjà copié")]))),
            Message::Heard(Ok(Status::default())),
        ];
        let starting = with(new_user(Service::Missing), [Message::Start]);
        shot(with(starting, started), "first-run-started");
        shot(new_user(Service::Unsupported), "first-run-no-systemd");
        shot(
            with(new_user(Service::Missing), [Message::Support(false)]),
            "first-run-gnome",
        );
        shot(app(Vec::new()), "empty");
        let failed = Message::Read(Err(StorageProblem::TooRecent));
        shot(with(opening(OVERLAY), [failed]), "error-history");

        let mut no_shortcut = design();
        no_shortcut.lacks_shortcut = true;
        shot(no_shortcut, "no-shortcut");
        let mut files = Driver::new(design(), WIDTH, HEIGHT);
        files.named(Named::End, Code::End);
        files.wait(0.5);
        save(&mut files, "raised-files");
        shot(refused(design(), Refusal::NotRunning), "stopped");
        let taken = Message::Answered(Request::Take(demo::id(2)), Err(Refusal::NotRunning));
        shot(
            with(refused(design(), Refusal::NotRunning), [taken]),
            "stopped-taking",
        );
        let gone = Message::Answered(Request::Take(demo::id(2)), Err(Refusal::NoCard));
        shot(with(design(), [gone]), "card-gone");
        let searched = [Message::Indexed(Ok(demo::index(&[
            "",
            "cargo test --locked",
            "capture",
        ])))];
        let mut driver = Driver::new(with(design(), searched), WIDTH, HEIGHT);
        driver.write("cargo");
        driver.wait(0.5);
        save(&mut driver, "search-found");
        driver.write(" introuvable");
        driver.wait(0.5);
        save(&mut driver, "search-nothing");
        let mut index = demo::index(&["un très long texte"]);
        let words = Words {
            is_cut: true,
            ..Words::default()
        };
        index.add(demo::id(1), &words);
        let _ = driver.app.update(Message::Indexed(Ok(index)));
        driver.wait(0.5);
        save(&mut driver, "search-nothing-in-starts");
    });
}

/// The pinned cards change the places of the others.
fn raise(driver: &mut Driver, card: CardId) -> iced::Task<Message> {
    let place = driver.app.place_of(card.number() as u64).unwrap();
    driver.app.go_to(place)
}

/// The hand with this card seen from close, and what the engine reads of it.
fn close(cards: Vec<Card>, raised: usize, width: f32, height: f32) -> Driver {
    let content = demo::whole(&cards[raised]);
    let id = cards[raised].id;
    let mut driver = Driver::new(app(cards), width, height);
    let _ = raise(&mut driver, id);
    driver.named(Named::ArrowUp, Code::ArrowUp);
    let _ = driver.app.update(Message::Opened(id, Ok(Some(content))));
    driver.wait(0.6);
    driver.draw_picture();
    driver.wait(0.1);
    driver
}

#[test]
fn pictures_of_a_card_seen_from_close() {
    with_globals(|| {
        let hand = demo::full_hand;
        for (raised, name) in [
            (0, "close-line"),
            (1, "close-picture"),
            (3, "close-colour"),
            (6, "close-text"),
            (5, "close-code"),
            (8, "close-link"),
            (11, "close-strip"),
            (15, "close-files"),
        ] {
            save(&mut close(hand(), raised, WIDTH, HEIGHT), name);
        }
        let mut full = close(hand(), 1, WIDTH, HEIGHT);
        let _ = full.app.update(Message::Zoom(Move::ShowFull));
        full.draw_picture();
        full.point_at(560.0, 300.0);
        full.wait(0.3);
        save(&mut full, "close-picture-full");
        let mut lost = close(hand(), 13, WIDTH, HEIGHT);
        save(&mut lost, "close-no-picture");
        save(
            &mut close(hand(), 6, 1920.0, 1080.0),
            "close-text-1920x1080",
        );
        save(
            &mut close(hand(), 1, 3440.0, 1440.0),
            "close-picture-3440x1440",
        );
        save(&mut close(hand(), 6, 640.0, 400.0), "close-text-640x400");
        save(&mut close(hand(), 3, 380.0, 300.0), "close-colour-380x300");
        for (family, variant, name) in [
            ("stellar_blade", "enya", "close-light"),
            ("gruvbox", "dark", "close-gruvbox"),
        ] {
            colony_ui::set_active_theme(family, variant);
            save(&mut close(hand(), 6, WIDTH, HEIGHT), name);
            save(
                &mut close(hand(), 3, WIDTH, HEIGHT),
                &format!("{name}-colour"),
            );
        }
        crate::preferences::Prefs::default().apply();
        set_locale(Locale::En);
        save(&mut close(hand(), 8, WIDTH, HEIGHT), "close-link-en");
        save(&mut close(hand(), 15, WIDTH, HEIGHT), "close-files-en");
        set_locale(Locale::Fr);
        let changes = [
            Change::FontSize(FontSize::Large),
            Change::TextSize(TextSize::XLarge),
        ];
        let large = with(
            design(),
            changes.map(|it| Message::Edit(Edit::Standard(it))),
        );
        drop(large);
        save(&mut close(hand(), 6, WIDTH, HEIGHT), "close-large-text");
        save(&mut close(hand(), 3, 1920.0, 1080.0), "close-large-colour");
        crate::preferences::Prefs::default().apply();
        set_locale(Locale::Fr);

        let mut window = opening(Surface::Window);
        window.desktop = crate::desktop::shortcuts::Desktop::Other;
        let details = demo::details(&hand());
        let read = [Message::Read(Ok(Some(hand()))), Message::Detailed(details)];
        let mut driver = Driver::new(with(window, read), 1160.0, 600.0);
        driver.wait(0.6);
        save(&mut driver, "window-high");
        driver.named(Named::ArrowUp, Code::ArrowUp);
        let content = demo::whole(&hand()[0]);
        let _ = driver
            .app
            .update(Message::Opened(demo::id(1), Ok(Some(content))));
        driver.wait(0.6);
        save(&mut driver, "window-close");
    });
}

#[test]
fn pictures_of_the_way_up_and_down() {
    with_globals(|| {
        let cards = demo::full_hand();
        let content = demo::whole(&cards[6]);
        let mut driver = Driver::new(app(cards), WIDTH, HEIGHT);
        let _ = raise(&mut driver, demo::id(7));
        driver.wait(0.6);
        save(&mut driver, "way-up-0");
        driver.named(Named::ArrowUp, Code::ArrowUp);
        let _ = driver
            .app
            .update(Message::Opened(demo::id(7), Ok(Some(content))));
        for frame in 1..7 {
            driver.wait(0.03);
            save(&mut driver, &format!("way-up-{frame}"));
        }
        driver.wait(0.5);
        driver.named(Named::ArrowRight, Code::ArrowRight);
        for frame in 0..3 {
            driver.wait(0.04);
            save(&mut driver, &format!("way-right-{frame}"));
        }
        driver.wait(0.5);
        driver.named(Named::ArrowDown, Code::ArrowDown);
        for frame in 0..4 {
            driver.wait(0.04);
            save(&mut driver, &format!("way-down-{frame}"));
        }
        driver.wait(0.5);
        save(&mut driver, "way-down-last");
    });
}

#[test]
fn pictures_of_the_editor() {
    with_globals(|| {
        let mut driver = close(demo::full_hand(), 5, WIDTH, HEIGHT);
        let _ = driver.app.update(Message::EditText);
        driver.focus(super::close_up::EDITOR);
        driver.wait(0.2);
        save(&mut driver, "edit");
        driver.write("// été\u{a0}");
        driver.wait(0.1);
        save(&mut driver, "edit-changed");
        driver.named(Named::Escape, Code::Escape);
        driver.wait(0.1);
        save(&mut driver, "edit-asks");
        let made = Status {
            version: env!("CARGO_PKG_VERSION").into(),
            on_clipboard: Some(demo::id(1)),
            ..Status::default()
        };
        let text = driver.app.close_up.as_ref().unwrap().draft.as_ref();
        let request = Request::Make(text.unwrap().text().to_string());
        // More was written since.
        driver.write("fin ");
        let _ = driver
            .app
            .update(Message::Answered(request, Ok(made.clone())));
        driver.wait(0.1);
        save(&mut driver, "edit-made-before");
        let mut cards = demo::full_hand();
        cards.remove(5);
        let _ = driver.app.update(Message::Read(Ok(Some(cards))));
        let _ = driver.app.update(Message::DismissNotice);
        driver.wait(0.3);
        save(&mut driver, "edit-card-gone");
        let text = driver.app.close_up.as_ref().unwrap().draft.as_ref();
        let request = Request::Make(text.unwrap().text().to_string());
        let _ = driver.app.update(Message::Answered(request, Ok(made)));
        let content = demo::whole(&demo::hand()[0]);
        let _ = driver.app.go_to(0);
        let _ = driver
            .app
            .update(Message::Opened(demo::id(1), Ok(Some(content))));
        let _ = driver.app.update(Message::Answered(
            Request::Make(String::new()),
            Ok(Status::default()),
        ));
        driver.wait(0.5);
        save(&mut driver, "edit-made");
    });
}

#[test]
fn pictures_of_the_search() {
    with_globals(|| {
        let indexed = || {
            let cards = demo::full_hand();
            let index = demo::index_of(&cards);
            with(app(cards), [Message::Indexed(Ok(index))])
        };
        let search = |typed: &str, name: &str| {
            let mut driver = Driver::new(indexed(), WIDTH, HEIGHT);
            driver.write(typed);
            // The pictures are read again when the cards change.
            let _ = driver.app.deck.wanted(&[]);
            let details = demo::details(&demo::full_hand());
            let _ = driver.app.update(Message::Detailed(details));
            driver.wait(0.5);
            save(&mut driver, name);
        };
        search("ch", "search-marks");
        search("fourmi", "search-extract");
        search("photo", "search-files");
        search("firefox", "search-source");
        search("colony org", "search-page");
        search("/", "search-filters");
        search("/image", "search-kind");
        search("/épinglée", "search-pinned");
        search("/lien /épinglée", "search-kind-nothing");
        colony_ui::set_active_theme("stellar_blade", "enya");
        search("ch", "search-marks-light");
    });
}

#[test]
fn pictures_of_the_last_copy() {
    with_globals(|| {
        for (reason, name) in [
            (NotKept::Secret, "absent-secret"),
            (NotKept::TooLarge(20_000_000), "absent-too-large"),
            (NotKept::Paused, "absent-paused"),
            (NotKept::Skipped, "absent-skipped"),
            (NotKept::Deleted, "absent-deleted"),
            (
                NotKept::Listed(Some("Un programme au nom long".into())),
                "absent-listed",
            ),
            (NotKept::Listed(None), "absent-unknown-program"),
            (NotKept::OtherKind, "absent-other-kind"),
            (NotKept::NoAnswer, "absent-no-answer"),
            (NotKept::Storage(StorageProblem::ReadOnly), "absent-storage"),
        ] {
            shot(refusing(design(), reason), name);
        }
        let behind = with(design(), [Message::Heard(Ok(Status::default()))]);
        let types = || Message::Offered(Some(vec!["image/png".into()]));
        let mut behind = with(behind, [types(), types()]);
        behind.is_left_behind = true;
        behind.turn = None;
        shot(behind, "absent-behind");
        shot(refusing(app(Vec::new()), NotKept::Secret), "absent-empty");
        let large = Message::Edit(Edit::Standard(Change::TextSize(TextSize::XLarge)));
        let large = with(design(), [large, Message::DismissNotice]);
        shot(refusing(large, NotKept::NoAnswer), "absent-large-text");
        crate::preferences::Prefs::default().apply();
        set_locale(Locale::En);
        shot(refusing(design(), NotKept::NoAnswer), "absent-en");
        set_locale(Locale::Fr);
        colony_ui::set_active_theme("stellar_blade", "enya");
        shot(refusing(design(), NotKept::Secret), "absent-light");
        crate::preferences::Prefs::default().apply();
        set_locale(Locale::Fr);
        let small = refusing(app(demo::full_hand()), NotKept::OtherKind);
        sized(small, 520.0, 420.0, "absent-520x420");
        let wide = refusing(app(demo::full_hand()), NotKept::Secret);
        sized(wide, 1920.0, 1080.0, "absent-1920x1080");
    });
}

#[test]
fn pictures_of_the_line() {
    with_globals(|| {
        let paused = |paused_until| Status {
            paused: true,
            paused_until,
            last: refused_copy(NotKept::Paused),
            ..Status::default()
        };
        shot(heard(design(), paused(None)), "paused");
        let soon = Some(history::now() + 8 * 60);
        shot(heard(design(), paused(soon)), "paused-for");
        let status = Status::default;
        for (status, name) in [
            (
                Status {
                    taken_back: Some(HiddenCard {
                        card: demo::id(9),
                        until: history::now() + 8,
                    }),
                    last: refused_copy(NotKept::Emptied),
                    ..status()
                },
                "taken-back",
            ),
            (
                Status {
                    skips: true,
                    ..status()
                },
                "skips",
            ),
            (
                Status {
                    in_memory: Some(StorageProblem::DiskFull),
                    ..status()
                },
                "disk-full",
            ),
            (
                Status {
                    rescued: Some(37),
                    ..status()
                },
                "rescued",
            ),
        ] {
            shot(heard(design(), status), name);
        }
        let pins_full = Message::Answered(
            Request::Pin(vec![demo::id(2)]),
            Err(Refusal::Storage(StorageProblem::PinsFull)),
        );
        shot(with(design(), [pins_full]), "pins-full");
        shot(with(design(), [Message::Restart]), "restarting");
        let old = Refusal::OtherVersion(String::new());
        let old = Message::Answered(Request::Skip, Err(old));
        shot(with(design(), [old]), "other-version");
    });
}

fn press_with(driver: &mut Driver, letter: &str, code: Code) {
    let key = iced::keyboard::Key::Character(letter.into());
    driver.press(key, code, Modifiers::COMMAND);
    driver.wait(0.5);
}

#[test]
fn pictures_of_the_pinned_cards() {
    with_globals(|| {
        let pins = || app(demo::pinned_hand());
        shot(pins(), "pins");
        sized(pins(), 1920.0, 1080.0, "pins-1920x1080");
        sized(pins(), 520.0, 420.0, "pins-520x420");
        let mut driver = Driver::new(pins(), WIDTH, HEIGHT);
        driver.wait(0.6);
        driver.point_at(60.0, 420.0);
        driver.wait(0.3);
        save(&mut driver, "pins-hover");
        driver.point_at(600.0, 100.0);
        driver.named(Named::Home, Code::Home);
        driver.wait(0.5);
        driver.named(Named::ArrowLeft, Code::ArrowLeft);
        for frame in 0..5 {
            driver.wait(0.03);
            save(&mut driver, &format!("pins-fan-{frame}"));
        }
        driver.wait(0.5);
        save(&mut driver, "pins-fanned");
        let _ = driver.app.go_to(0);
        driver.wait(0.6);
        save(&mut driver, "pins-first");
        driver.named(Named::F2, Code::F2);
        driver.write(", étage 2");
        driver.wait(0.2);
        save(&mut driver, "naming");
        let mut many = demo::hand();
        many.extend((0..100).map(|number| Card {
            pinned: true,
            ..demo::text(200 + number, "un texte épinglé")
        }));
        shot(app(many), "pins-100");
        let only = demo::pinned_hand().split_off(5);
        shot(app(only), "pins-only");
        let lost = refusing(pins(), NotKept::Listed(Some("KeePassXC".into())));
        shot(lost, "pins-listed");
        let index = demo::index_of(&demo::pinned_hand());
        let indexed = with(pins(), [Message::Indexed(Ok(index))]);
        let mut driver = Driver::new(indexed, WIDTH, HEIGHT);
        driver.write("bureau");
        driver.wait(0.5);
        save(&mut driver, "pins-search");
        colony_ui::set_active_theme("stellar_blade", "enya");
        shot(pins(), "pins-light");
        crate::preferences::Prefs::default().apply();
        set_locale(Locale::En);
        let mut driver = Driver::new(pins(), WIDTH, HEIGHT);
        let _ = driver.app.go_to(2);
        driver.wait(0.6);
        save(&mut driver, "pins-en");
        set_locale(Locale::Fr);
        let named = close(demo::pinned_hand(), 5, WIDTH, HEIGHT);
        save(&mut { named }, "close-named");
        let named = close(demo::pinned_hand(), 7, WIDTH, HEIGHT);
        save(&mut { named }, "close-named-colour");
    });
}

#[test]
fn pictures_of_what_is_forgotten() {
    with_globals(|| {
        let deleted = Status {
            on_clipboard: Some(demo::id(1)),
            deleted: Some(Deleted {
                cards: vec![demo::id(2)],
                until: history::now() + 8,
            }),
            ..Status::default()
        };
        let mut left = demo::hand();
        left.remove(1);
        for (width, height) in [(WIDTH, HEIGHT), (700.0, 420.0), (380.0, 300.0)] {
            let read = Message::Read(Ok(Some(left.clone())));
            let gone = with(app(demo::hand()), [read]);
            let name = match width {
                WIDTH => "deleted".to_string(),
                _ => format!("deleted-{width}x{height}"),
            };
            sized(heard(gone, deleted.clone()), width, height, &name);
        }

        let open = |cards, width, height| {
            let mut driver = Driver::new(app(cards), width, height);
            driver.wait(0.6);
            press_with(&mut driver, "h", Code::KeyH);
            driver
        };
        let mut driver = open(demo::pinned_hand(), WIDTH, HEIGHT);
        save(&mut driver, "forget");
        for _ in 0..2 {
            driver.named(Named::ArrowRight, Code::ArrowRight);
        }
        driver.wait(0.5);
        save(&mut driver, "forget-hour");
        let mut recent = demo::pinned_hand();
        for card in &mut recent[7..] {
            card.copied_at = history::now() - 100;
        }
        let mut driver = open(recent, WIDTH, HEIGHT);
        driver.named(Named::Enter, Code::Enter);
        driver.wait(0.6);
        save(&mut driver, "forget-pins");
        driver.named(Named::ArrowRight, Code::ArrowRight);
        driver.wait(0.5);
        save(&mut driver, "forget-pins-too");
        let mut pins = demo::pinned_hand().split_off(5);
        for card in &mut pins[2..] {
            card.copied_at = history::now() - 100;
        }
        let mut driver = open(pins, WIDTH, HEIGHT);
        save(&mut driver, "forget-only-pins");
        driver.named(Named::Enter, Code::Enter);
        driver.wait(0.6);
        save(&mut driver, "forget-only-pins-kept");
        let mut driver = open(demo::hand(), WIDTH, HEIGHT);
        driver.named(Named::Enter, Code::Enter);
        driver.wait(0.1);
        save(&mut driver, "forget-working");
        save(&mut open(demo::hand(), 700.0, 420.0), "forget-700x420");
        save(&mut open(demo::hand(), 380.0, 300.0), "forget-380x300");
        save(
            &mut open(demo::full_hand(), 1920.0, 1080.0),
            "forget-1920x1080",
        );
        save(&mut open(Vec::new(), WIDTH, HEIGHT), "forget-nothing");
        colony_ui::set_active_theme("stellar_blade", "enya");
        save(&mut open(demo::hand(), WIDTH, HEIGHT), "forget-light");
        crate::preferences::Prefs::default().apply();
        set_locale(Locale::En);
        save(&mut open(demo::hand(), WIDTH, HEIGHT), "forget-en");
        set_locale(Locale::Fr);
        let large = Change::TextSize(TextSize::XLarge);
        let large = with(design(), [Message::Edit(Edit::Standard(large))]);
        shot(with(large, [Message::AskToForget]), "forget-large-text");
    });
}

fn png_of(small: &Small) -> Vec<u8> {
    let iced::widget::image::Handle::Rgba { pixels, .. } = &small.picture else {
        panic!("a picture of the demo is made of pixels");
    };
    let (width, height) = (small.size.width as u32, small.size.height as u32);
    let mut file = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_raw(width, height, pixels.to_vec())
        .unwrap()
        .write_to(&mut file, image::ImageFormat::Png)
        .unwrap();
    file.into_inner()
}

#[test]
fn pictures_of_the_pile() {
    use crate::engine::control::PileNow;
    use crate::tab::{self, News};
    with_globals(|| {
        let hand = demo::full_hand();
        let news = |place: Option<usize>, left: usize, left_out: usize| {
            let card = place.map(|place| hand[place].clone());
            let details = demo::details(&hand);
            let sign = |card: &Card| {
                let mut details = details.iter();
                details.find_map(|(id, detail)| match detail {
                    Detail::Picture(Some(small)) if *id == card.id => tab::sign(&png_of(small)),
                    _ => None,
                })
            };
            News {
                pile: PileNow {
                    next: card.as_ref().map(|card| card.id),
                    left,
                    collects: true,
                    left_out,
                },
                card: card.map(|card| (card.clone(), sign(&card))),
                has_shortcut: left != 12,
            }
        };
        let shot = |news: &News, name: &str| {
            let look = tab::look();
            let view = crate::screens::tab(news, &look);
            let (size, pixels) = driver::draw(view, tab::size(), 1.5);
            keep(&pixels, size, name);
            (size, pixels)
        };
        for (place, left, left_out, name) in [
            (None, 0, 0, "tab-empty"),
            (None, 1, 0, "tab-coming"),
            (Some(0), 3, 0, "tab-text"),
            (Some(1), 12, 0, "tab-picture"),
            (Some(8), 4, 1, "tab-link-left-out"),
            (Some(3), 2, 0, "tab-colour"),
            (Some(15), 100, 12, "tab-files-left-out"),
            (None, 0, 1, "tab-only-left-out"),
        ] {
            shot(&news(place, left, left_out), name);
        }
        colony_ui::set_active_theme("stellar_blade", "enya");
        shot(&news(Some(0), 3, 2), "tab-light");
        crate::preferences::Prefs::default().apply();
        set_locale(Locale::En);
        shot(&news(Some(8), 4, 1), "tab-en");
        set_locale(Locale::Fr);
        colony_ui::set_text_size(TextSize::XLarge);
        shot(&news(Some(6), 4, 1), "tab-large-text");
        crate::preferences::Prefs::default().apply();
        set_locale(Locale::Fr);
        let (size, pixels) = shot(&news(Some(1), 12, 0), "tab-picture");
        let row = (size.height / 2 * size.width * 4) as usize;
        let row = &pixels[row..row + (size.width * 4) as usize];
        // The mountains, on both sides of the sun.
        let is_of_the_picture = |pixel: &[u8]| pixel[2] > pixel[0].saturating_add(24);
        let mut places = (row.chunks(4).enumerate()).filter(|(_, pixel)| is_of_the_picture(pixel));
        let (first, last) = (places.next().unwrap().0, places.next_back().unwrap().0);
        let place = tab::look().px(tab::SIGN.width) * 1.5;
        let width = (last - first + 1) as f32;
        assert!((width - place).abs() <= 2.0, "{width} for {place}");

        let waiting = || Status {
            pile: Some(news(Some(0), 3, 0).pile),
            ..Status::default()
        };
        self::shot(heard(design(), waiting()), "pile-waits");
        let mut knows = design();
        knows.knows_next = true;
        self::shot(heard(knows, waiting()), "pile-waits-shortcut");
        for (width, height) in [(700.0, 420.0), (380.0, 300.0)] {
            let name = format!("pile-waits-{width}x{height}");
            sized(heard(design(), waiting()), width, height, &name);
        }
    });
}

#[test]
fn pictures_of_the_lifted_cards() {
    with_globals(|| {
        let lift = |cards: Vec<Card>, places: &[usize], width, height| {
            let ids: Vec<CardId> = places.iter().map(|place| cards[*place].id).collect();
            let mut driver = Driver::new(app(cards), width, height);
            for id in ids {
                let _ = raise(&mut driver, id);
                let space = iced::keyboard::Key::Named(Named::Space);
                driver.press(space, Code::Space, Modifiers::COMMAND);
            }
            driver.wait(0.6);
            driver
        };
        let of_design = |places: &[usize]| lift(demo::hand(), places, WIDTH, HEIGHT);
        save(&mut of_design(&[2]), "lift-one");
        let mut texts = of_design(&[3, 0, 2]);
        save(&mut texts, "lift-texts");
        driver_goes_left(&mut texts);
        save(&mut texts, "lift-beside");
        let mut ways = of_design(&[0, 2]);
        for way in ["spaces", "commas", "tabs", "pile"] {
            press_with(&mut ways, "j", Code::KeyJ);
            save(&mut ways, &format!("lift-{way}"));
        }
        let mut close = of_design(&[0, 2]);
        let _ = raise(&mut close, demo::hand()[3].id);
        close.named(Named::ArrowUp, Code::ArrowUp);
        close.wait(0.6);
        let whole = demo::whole(&demo::hand()[3]);
        let _ = (close.app).update(Message::Opened(demo::hand()[3].id, Ok(Some(whole))));
        close.wait(0.3);
        save(&mut close, "lift-apart");
        for (is_known, name) in [(false, "lift-mixed-new"), (true, "lift-mixed-shortcut")] {
            let mut mixed = of_design(&[1, 0]);
            mixed.app.knows_next = is_known;
            save(&mut mixed, name);
        }
        let mut hint = of_design(&[]);
        hint.app.knows_several = false;
        hint.named(Named::ArrowRight, Code::ArrowRight);
        hint.wait(0.6);
        save(&mut hint, "hint-several");
        save(
            &mut lift(demo::full_hand(), &[14, 15], WIDTH, HEIGHT),
            "lift-files",
        );
        save(
            &mut lift(demo::full_hand(), &[0, 2, 5, 6], 1920.0, 1080.0),
            "lift-1920x1080",
        );
        save(
            &mut lift(demo::hand(), &[0, 2], 700.0, 420.0),
            "lift-700x420",
        );
        save(
            &mut lift(demo::hand(), &[0, 2], 380.0, 300.0),
            "lift-380x300",
        );
        save(
            &mut lift(demo::pinned_hand(), &[5, 6, 0], WIDTH, HEIGHT),
            "lift-pins",
        );
        let mut asks = lift(demo::pinned_hand(), &[5, 6, 0], WIDTH, HEIGHT);
        let delete = iced::keyboard::Key::Named(Named::Delete);
        asks.press(delete, Code::Delete, Modifiers::SHIFT);
        asks.wait(0.1);
        save(&mut asks, "lift-delete-pins");
        colony_ui::set_active_theme("stellar_blade", "enya");
        save(&mut of_design(&[3, 0, 2]), "lift-light");
        crate::preferences::Prefs::default().apply();
        set_locale(Locale::En);
        save(&mut of_design(&[3, 0, 2]), "lift-en");
    });
}

#[test]
fn pictures_of_the_other_programs() {
    use crate::engine::tools::Tools;
    with_globals(|| {
        let tools = Tools {
            photogenic: Some("/p".into()),
            tetrapod: Some("/t".into()),
            tesseract: Some("/r".into()),
            has_file_manager: true,
        };
        let with_tools = |raised, width, height| {
            let mut driver = close(demo::full_hand(), raised, width, height);
            driver.app.tools = tools.clone();
            driver.wait(0.2);
            driver.draw_picture();
            driver.wait(0.1);
            driver
        };
        save(&mut with_tools(1, WIDTH, HEIGHT), "programs-picture");
        save(&mut with_tools(11, WIDTH, HEIGHT), "programs-picture-page");
        save(&mut with_tools(1, 1920.0, 1080.0), "programs-1920x1080");
        save(&mut with_tools(1, 700.0, 600.0), "programs-700x600");
        save(&mut with_tools(15, WIDTH, HEIGHT), "programs-files");
        save(&mut with_tools(8, WIDTH, HEIGHT), "programs-link");
        let mut reading = with_tools(1, WIDTH, HEIGHT);
        reading.app.reading_text = Some(crate::app::errands::Leash::default());
        reading.wait(0.1);
        save(&mut reading, "programs-reading");
        let command = "sudo pacman -S tesseract tesseract-data-fra".to_string();
        let mut missing = with_tools(1, WIDTH, HEIGHT);
        missing.app.tell_how_to_install(Some(command));
        missing.wait(0.1);
        save(&mut missing, "programs-no-tesseract");
        set_locale(Locale::En);
        save(&mut with_tools(1, WIDTH, HEIGHT), "programs-en");
    });
}

fn driver_goes_left(driver: &mut Driver) {
    driver.named(Named::ArrowLeft, Code::ArrowLeft);
    driver.wait(0.5);
}

#[test]
fn pictures_of_the_formatting() {
    with_globals(|| {
        let formatted = || {
            let mut cards = demo::pinned_hand();
            for place in [0, 2, 3, 5] {
                cards[place].is_formatted = true;
            }
            cards
        };
        shot(app(formatted()), "formatted");
        let mut driver = Driver::new(app(formatted()), WIDTH, HEIGHT);
        let _ = raise(&mut driver, demo::pinned_hand()[5].id);
        driver.wait(0.6);
        save(&mut driver, "formatted-pin");
        let mut close = close(formatted(), 0, WIDTH, HEIGHT);
        save(&mut close, "close-formatted");
        close.app.prefs.enter_pastes = true;
        save(&mut close, "close-formatted-enter-pastes");
    });
}

#[test]
fn pictures_of_the_choices() {
    with_globals(|| {
        let change = |change| Message::Edit(Edit::Standard(change));
        let set = |app: App, changes: &[Change]| with(app, changes.iter().map(|it| change(*it)));
        let quiet = |app: App| with(app, [Message::DismissNotice]);
        let largest = [
            Change::FontSize(FontSize::Large),
            Change::TextSize(TextSize::XLarge),
        ];
        let app = quiet(set(design(), &largest));
        shot(app, "large-text");
        sized(design(), 1920.0, 1080.0, "large-text-1920x1080");
        sized(design(), 700.0, 400.0, "large-text-700x400");
        shot(new_user(Service::Missing), "large-text-first-run");
        set_locale(Locale::En);
        shot(
            refused(design(), Refusal::NotRunning),
            "large-text-stopped-en",
        );
        set_locale(Locale::Fr);
        for change in [
            Change::FontSize(FontSize::Small),
            Change::TextSize(TextSize::Small),
        ] {
            shot(quiet(set(design(), &[change])), "small-text");
        }
        crate::preferences::Prefs::default().apply();
        set_locale(Locale::Fr);

        shot(
            quiet(set(design(), &[Change::DyslexiaFont(true)])),
            "dyslexia",
        );
        shot(new_user(Service::Missing), "dyslexia-first-run");
        crate::preferences::Prefs::default().apply();
        shot(
            quiet(set(design(), &[Change::HighContrast(true)])),
            "contrast",
        );
        colony_ui::set_active_theme("stellar_blade", "enya");
        shot(design(), "contrast-light");
        crate::preferences::Prefs::default().apply();

        set_locale(Locale::En);
        shot(design(), "main-en");
        shot(new_user(Service::Missing), "first-run-en");
        shot(page(design(), SHORTCUTS, &[]), "preferences-shortcuts-en");
    });
}

#[test]
fn pictures_of_the_sizes() {
    with_globals(|| {
        for (width, height) in [
            (380.0, 260.0),
            (640.0, 360.0),
            (1366.0, 768.0),
            (3840.0, 2160.0),
        ] {
            let app = app(demo::full_hand());
            sized(app, width, height, &format!("size-{width}x{height}"));
        }
        let stopped = refused(app(demo::full_hand()), Refusal::NotRunning);
        sized(stopped, 520.0, 420.0, "size-520x420-stopped");
        let mut window = opening(Surface::Window);
        window.desktop = crate::desktop::shortcuts::Desktop::Other;
        let hand = demo::full_hand();
        let details = demo::details(&hand);
        let window = with(
            window,
            [Message::Read(Ok(Some(hand))), Message::Detailed(details)],
        );
        sized(window, 1160.0, 330.0, "window");
    });
}

#[test]
fn pictures_of_the_preferences() {
    with_globals(|| {
        let general = page(design(), 0, &[]);
        sized(general, 1160.0, 760.0, "preferences-general");
        sized(
            page(design(), 1, &["theme"]),
            1160.0,
            760.0,
            "preferences-appearance",
        );
        let all = ["vision", "motion", "reading"];
        sized(
            page(design(), 2, &all),
            1160.0,
            760.0,
            "preferences-accessibility",
        );
        sized(
            page(design(), HISTORY, &[]),
            1160.0,
            760.0,
            "preferences-history",
        );
        let mut lowered = design().prefs.history.clone();
        lowered.hours = 1;
        let lowered = with(
            page(design(), HISTORY, &[]),
            [Message::Edit(Edit::Limits(lowered))],
        );
        sized(lowered, 1160.0, 760.0, "preferences-history-lowered");
        sized(
            page(design(), PRIVACY, &[]),
            1160.0,
            760.0,
            "preferences-privacy",
        );
        let paused = Status {
            paused: true,
            paused_until: Some(history::now() + 3590),
            ..Status::default()
        };
        let paused = heard(page(design(), PRIVACY, &[]), paused);
        sized(paused, 1160.0, 760.0, "preferences-privacy-paused");
        let source = demo::program;
        let programs = |windows| {
            Message::Programs(Programs {
                windows,
                open: ["Discord", "Firefox", "Ghostty"].map(source).into(),
                suggested: ["Bitwarden", "Lilypad"].map(source).into(),
                listed: vec![source("KeePassXC")],
            })
        };
        let exclude = |class: &str| Message::Edit(Edit::Exclude(class.into()));
        let listed = || with(page(design(), PRIVACY, &[]), [exclude("keepassxc")]);
        let with_programs = with(listed(), [programs(Windows::Known)]);
        sized(with_programs, 1160.0, 1000.0, "preferences-programs");
        let narrow = with(listed(), [programs(Windows::NotHere)]);
        sized(narrow, 420.0, 900.0, "preferences-programs-unknown");
        let silent = Status {
            windows: Some(Windows::NoAnswer),
            ..Status::default()
        };
        let silent = heard(with(listed(), [programs(Windows::Known)]), silent);
        sized(silent, 1160.0, 1000.0, "preferences-programs-no-answer");
        let memory = with(
            page(design(), HISTORY, &[]),
            [
                Message::Edit(Edit::MemoryOnly(true)),
                Message::Answered(Request::Reload, Ok(Status::default())),
                measured(true),
            ],
        );
        sized(memory, 1160.0, 860.0, "preferences-memory");
        // Nothing moves before the service starts.
        let stopped = refused(page(design(), HISTORY, &[]), Refusal::NotRunning);
        let later = with(stopped, [Message::Edit(Edit::MemoryOnly(true))]);
        sized(later, 1160.0, 860.0, "preferences-memory-later");
        let clears = with(page(design(), PRIVACY, &[]), [Message::Edit(Edit::Clear)]);
        sized(clears, 1160.0, 760.0, "preferences-privacy-clear");
        sized(
            page(design(), SHORTCUTS, &[]),
            1920.0,
            1080.0,
            "preferences-shortcuts",
        );
        let pastes = || {
            let mut app = design();
            app.prefs.enter_pastes = true;
            app
        };
        shot(pastes(), "main-enter-pastes");
        sized(
            page(pastes(), SHORTCUTS, &[]),
            1160.0,
            760.0,
            "preferences-shortcuts-enter-pastes",
        );
        let stopped = refused(page(design(), 0, &[]), Refusal::NotRunning);
        sized(stopped, 1160.0, 760.0, "preferences-general-stopped");
        let once = [Message::Service(Ok(Service::ActiveOnce))];
        let once = with(page(design(), 0, &[]), once);
        sized(once, 3440.0, 1440.0, "preferences-general-once");
        let stopped = refused(page(design(), PRIVACY, &[]), Refusal::NotRunning);
        sized(stopped, 1160.0, 760.0, "preferences-privacy-stopped");
        let mut about = page(design(), 6, &[]);
        about.prefs_path =
            Some("/home/ada/.config/Colony/Tachy/preferences/preferences.json".into());
        sized(about, 1160.0, 760.0, "preferences-about");
        sized(
            page(design(), PRIVACY, &[]),
            420.0,
            560.0,
            "preferences-narrow",
        );

        let mut driver = Driver::new(page(design(), HISTORY, &[]), 1160.0, 760.0);
        for _ in 0..9 {
            driver.tab();
        }
        driver.wait(0.4);
        save(&mut driver, "preferences-focus");
        driver.press(
            iced::keyboard::Key::Named(Named::Escape),
            Code::Escape,
            Modifiers::empty(),
        );
        driver.wait(0.1);
        save(&mut driver, "preferences-closing");

        colony_ui::set_active_theme("stellar_blade", "enya");
        sized(
            page(design(), HISTORY, &[]),
            1160.0,
            760.0,
            "preferences-light",
        );
    });
}
