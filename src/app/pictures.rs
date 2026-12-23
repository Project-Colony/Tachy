//! Draws the hand in all of its states, without a display. Every run checks that
//! each one can be drawn. To look at them, name a folder that exists:
//!
//! `TACHY_PICTURES=/some/folder cargo test pictures`

use super::demo::{self, OVERLAY, app, opening, refused_copy, with, with_globals};
use super::driver::Driver;
use super::{App, Edit, HISTORY, Message, PRIVACY, SHORTCUTS, Surface};
use crate::engine::StorageProblem;
use crate::engine::control::{NotKept, Refusal, Request, Status, TakenBack};
use crate::engine::history::{self, Space};
use crate::engine::service::State as Service;
use crate::i18n::{Locale, set_locale};
use colony_ui::preferences::Change;
use colony_ui::{FontSize, TextSize, set_reduced_motion};
use iced::keyboard::Modifiers;
use iced::keyboard::key::{Code, Named};
use std::path::PathBuf;

/// The screen of the design.
const WIDTH: f32 = 1160.0;
const HEIGHT: f32 = 560.0;

/// Draws a screen, and saves it when the pictures were asked for.
fn save(driver: &mut Driver, name: &str) -> Vec<u8> {
    let folder = std::env::var_os("TACHY_PICTURES");
    // As large as the picture of the design when someone looks at it.
    let (size, pixels) = driver.picture(if folder.is_some() { 1.5 } else { 1.0 });
    if let Some(folder) = folder {
        let path = PathBuf::from(folder).join(format!("{name}.png"));
        image::save_buffer(
            path,
            &pixels,
            size.width,
            size.height,
            image::ColorType::Rgba8,
        )
        .unwrap();
    }
    pixels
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

/// Opens Preferences on a category, with some of its sections.
fn page(app: App, category: usize, sections: &[&'static str]) -> App {
    let open = [
        Message::TogglePreferences,
        Message::Edit(Edit::Category(category)),
        Message::Measured(Some(Space {
            history: 12_300_000,
            pins: 3_400_000,
            pin_count: 7,
        })),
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
                    taken_back: Some(TakenBack {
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
            Request::Pin(demo::id(2)),
            Err(Refusal::Storage(StorageProblem::PinsFull)),
        );
        shot(with(design(), [pins_full]), "pins-full");
        shot(with(design(), [Message::Restart]), "restarting");
        let old = Refusal::OtherVersion(String::new());
        let old = Message::Answered(Request::Skip, Err(old));
        shot(with(design(), [old]), "other-version");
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
        let clears = with(page(design(), PRIVACY, &[]), [Message::Edit(Edit::Clear)]);
        sized(clears, 1160.0, 760.0, "preferences-privacy-clear");
        sized(
            page(design(), SHORTCUTS, &[]),
            1920.0,
            1080.0,
            "preferences-shortcuts",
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
