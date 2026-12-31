//! The other programs, each played by a short script in the folder of the test.

use super::*;

const TESSERACT: &str =
    "[ \"$1\" = --list-langs ] && printf 'List (3):\\neng\\nfra\\nosd\\n' && exit\n";

impl World {
    /// Puts a program at this place, which writes in the home of the test.
    fn install(&self, path: &str, script: &str) {
        let file = self.path(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// What a program wrote, once it has written it all.
    fn written(&self, name: &str) -> Vec<u8> {
        until(name, || fs::read(self.path(name)).ok())
    }

    /// A hand whose raised card is this picture.
    fn open_on(&self, picture: &[u8]) -> Child {
        self.copy(vec![("image/png", bytes(picture))]);
        self.copy(text("newer"));
        let hand = self.open_hand();
        // It looks for the programs while it opens.
        thread::sleep(LATER);
        hand
    }

    /// The files that wait for Tetrapod.
    fn outbox(&self) -> Vec<PathBuf> {
        let folders = fs::read_dir(self.path("run/tachy/outbox"));
        let folders = folders.into_iter().flatten().flatten();
        let files = folders.flat_map(|folder| fs::read_dir(folder.path()).unwrap());
        files.map(|file| file.unwrap().path()).collect()
    }

    /// Whether the program that wrote its number in this file still runs.
    fn still_runs(&self, name: &str) -> bool {
        // The file is there a moment before the number.
        let number: u32 = until(name, || {
            let text = fs::read_to_string(self.path(name)).ok()?;
            text.trim().parse().ok()
        });
        let status = fs::read_to_string(format!("/proc/{number}/stat"));
        status.is_ok_and(|status| !status.contains(") Z "))
    }
}

#[test]
fn the_text_of_a_picture_becomes_a_card() {
    let world = World::new();
    let read = "cat > \"$HOME/got.part\"; echo \"$@\" > \"$HOME/asked\"
                mv \"$HOME/got.part\" \"$HOME/got\"
                printf 'Une affiche\\nde 1900\\n\\n\\014'";
    world.install("bin/tesseract", &format!("{TESSERACT}{read}"));
    let picture = png(300, 200);
    let hand = world.open_on(&picture);
    world.press_with_control(screen::T);
    until("its text has a card", || {
        (world.texts()[0] == "Une affiche\nde 1900").then_some(())
    });
    assert_eq!(world.written("got"), picture);
    let asked = String::from_utf8(world.written("asked")).unwrap();
    assert_eq!(asked, "stdin stdout -l eng+fra\n");
    assert_eq!(world.cards().len(), 3, "the picture stays");
    until("it is on the clipboard", || world.desktop.offered());
    assert_eq!(world.desktop.paste(TEXT), b"Une affiche\nde 1900");
    thread::sleep(LATER);
    world.close(hand);
}

#[test]
fn reading_that_fails_or_finds_nothing_makes_no_card() {
    for script in ["cat > /dev/null; exit 1", "printf ' \\n\\014'", "exec 0<&-"] {
        let world = World::new();
        world.install("bin/tesseract", &format!("{TESSERACT}{script}"));
        let hand = world.open_on(&png(900, 900));
        let before = world.hand().unwrap();
        world.press_with_control(screen::T);
        until("the hand says something", || {
            (world.hand().unwrap() != before).then_some(())
        });
        thread::sleep(LATER);
        assert_eq!(world.cards().len(), 2);
        world.close(hand);
    }
}

#[test]
fn reading_that_never_ends_is_stopped_by_escape_and_with_the_hand() {
    let world = World::new();
    let stuck = "echo $$ > \"$HOME/reader\"; exec sleep 1000";
    world.install("bin/tesseract", &format!("{TESSERACT}{stuck}"));
    let hand = world.open_on(&png(30, 20));
    world.press_with_control(screen::T);
    assert!(world.still_runs("reader"));
    world.press(screen::ESCAPE, false);
    until("the reader is stopped", || {
        (!world.still_runs("reader")).then_some(())
    });
    assert!(world.hand().is_some(), "and the hand is still there");

    fs::remove_file(world.path("reader")).unwrap();
    world.press_with_control(screen::T);
    assert!(world.still_runs("reader"));
    // The shortcut of the hand closes it.
    assert!(world.command("toggle").status().unwrap().success());
    ends_well(hand);
    until("it is stopped again", || {
        (!world.still_runs("reader")).then_some(())
    });
    assert_eq!(world.cards().len(), 2);
}

/// Colony puts its programs outside `PATH`.
#[test]
fn a_picture_goes_to_photogenic_and_comes_back_as_a_copy() {
    let world = World::new();
    let draw = "[ \"$1\" = - ] && cat > \"$HOME/part\" && mv \"$HOME/part\" \"$HOME/drawn\"
                exec sleep 20";
    world.install("data/Colony/apps/Photogenic/photogenic-linux", draw);
    let picture = png(900, 700);
    let hand = world.open_on(&picture);
    let start = Instant::now();
    world.press_with_control(screen::A);
    ends_well(hand);
    assert_eq!(world.written("drawn"), picture);
    assert!(
        start.elapsed() < Duration::from_secs(20),
        "it is not waited for"
    );
    assert_eq!(world.cards().len(), 2);
    let drawn = world.copy(vec![("image/png", bytes(png(901, 700)))]);
    assert!(matches!(drawn.face, Face::Picture { .. }));
    assert_eq!(world.cards().len(), 3);
}

#[test]
fn a_picture_for_tetrapod_is_a_file_for_as_long_as_it_needs_it() {
    let world = World::new();
    // One that runs already takes the names, and the command ends.
    let take = "printf '%s\\n' \"$1\" \"$2\" \"$3\" > \"$HOME/names\"; cat \"$3\" > \"$HOME/sent\"";
    world.install("bin/tetrapod", take);
    let picture = png(40, 30);
    let hand = world.open_on(&picture);
    world.press_with_control(screen::D);
    ends_well(hand);
    assert_eq!(world.written("sent"), picture);
    let outbox = world.outbox();
    let [file] = &outbox[..] else {
        panic!("one file: {outbox:?}");
    };
    let names = String::from_utf8(world.written("names")).unwrap();
    assert_eq!(names, format!("send\n--\n{}\n", file.display()));
    assert_eq!(file.file_name().unwrap(), "Picture 40x30.png");
    assert_eq!(file.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    // It goes with the cards.
    world.ask(Request::Clear);
    assert!(world.outbox().is_empty());

    // This one is the window itself: the file goes with it.
    let stay = "sleep 3.5; cat \"$3\" > \"$HOME/late\"";
    world.install("bin/tetrapod", stay);
    let hand = world.open_on(&picture);
    world.press_with_control(screen::D);
    ends_well(hand);
    assert_eq!(world.written("late"), picture);
    assert!(world.outbox().is_empty());

    // This one takes nothing.
    world.install("bin/tetrapod", "exit 64");
    let hand = world.open_hand();
    thread::sleep(LATER);
    world.press_with_control(screen::D);
    ends_well(hand);
    assert!(world.outbox().is_empty());
}

/// Only the files that Tetrapod gets are written.
#[test]
fn a_key_that_is_pressed_twice_sends_once_and_leaves_no_other_file() {
    let world = World::new();
    world.install("bin/tetrapod", "shift 2; echo \"$#\" >> \"$HOME/sent\"");
    let hand = world.open_on(&png(2000, 1500));
    world.press_with_control(screen::D);
    world.press_with_control(screen::D);
    ends_well(hand);
    assert_eq!(world.written("sent"), b"1\n");
    assert_eq!(world.outbox().len(), 1);
}

#[test]
fn a_hand_without_a_daemon_removes_the_files_of_another_day() {
    let mut world = World::new();
    world.install("bin/tetrapod", "exit 0");
    let hand = world.open_on(&png(40, 30));
    world.stop();
    world.press_with_control(screen::D);
    ends_well(hand);
    let outbox = world.outbox();
    assert_eq!(outbox.len(), 1);
    let folder = fs::File::open(outbox[0].parent().unwrap()).unwrap();
    let long_ago = std::time::SystemTime::now() - Duration::from_secs(4000);
    folder.set_modified(long_ago).unwrap();
    let hand = world.open_hand();
    world.close(hand);
    assert!(world.outbox().is_empty());
}

#[test]
fn lifted_cards_go_to_tetrapod_together() {
    let world = World::new();
    world.install(
        "bin/tetrapod",
        "shift 2; printf '%s\\n' \"$@\" > \"$HOME/names\"",
    );
    fs::write(world.path("a file"), "x").unwrap();
    let list = format!(
        "file://{}/a%20file\nfile:///gone",
        world.folder.path().display()
    );
    world.copy(text("un mot\nde plus"));
    world.copy(vec![("text/uri-list", bytes(list))]);
    world.copy(text("newer"));
    let hand = world.open_hand();
    thread::sleep(LATER);
    world.press(screen::RIGHT, true);
    world.press_with_control(screen::D);
    ends_well(hand);
    let names = String::from_utf8(world.written("names")).unwrap();
    let names: Vec<&str> = names.lines().collect();
    assert_eq!(names.len(), 2, "{names:?}");
    assert_eq!(Path::new(names[0]), world.path("a file"));
    assert!(names[1].ends_with("/un mot.txt"));
    assert_eq!(fs::read(names[1]).unwrap(), b"un mot\nde plus");
}

#[test]
fn files_are_shown_by_the_file_manager_of_the_desktop() {
    let world = World::new();
    let Some(bus) = bus::Bus::start(&world.path("bus")) else {
        assert!(std::env::var_os("CI").is_none(), "dbus-daemon is missing");
        println!("SKIPPED: dbus-daemon is not installed");
        return;
    };
    let address = format!("unix:path={}", world.path("bus").display());
    let address_of = |name: &str| format!("file://{}/{name}", world.folder.path().display());
    fs::write(world.path("here"), "").unwrap();
    let list = format!("{}\n{}", address_of("here"), address_of("gone"));
    world.copy(vec![("text/uri-list", bytes(list))]);
    world.copy(text("newer"));
    let hand = world.open_hand_with(|hand| {
        hand.env("DBUS_SESSION_BUS_ADDRESS", &address);
    });
    thread::sleep(LATER);
    world.press_with_control(screen::R);
    ends_well(hand);
    assert_eq!(*bus.shown_files.0.lock().unwrap(), [address_of("here")]);
}
