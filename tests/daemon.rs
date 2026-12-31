//! The real `tachy daemon` and the real hand, in processes of their own, on a
//! small Wayland desktop that belongs to the test.
#![cfg(target_os = "linux")]

mod desktop;
mod keeping;
mod programs;
mod several;

use desktop::screen::{self, Picture};
use desktop::{Copy, DISPLAY, Desktop, Hyprland, INSTANCE, Protocol, Reply};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};
use tachy::engine::control::{self, NotKept, Refusal, Request, Status};
use tachy::engine::{Card, CardId, Content, Face, History, Places, history};
use tempfile::TempDir;
use wayland_protocols_wlr::layer_shell::v1::server::zwlr_layer_surface_v1::Anchor;

const SECRET: &str = "x-kde-passwordManagerHint";
const TEXT: &str = "text/plain;charset=utf-8";
/// Long enough to be sure that nothing more happens after a copy has gone.
const LATER: Duration = Duration::from_millis(400);

struct World {
    folder: TempDir,
    desktop: Desktop,
    hyprland: Hyprland,
    places: Places,
    daemon: Option<Child>,
}

impl World {
    /// A desktop, without the daemon yet.
    fn quiet(protocol: Protocol) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let runtime = folder.path().join("run");
        fs::create_dir(&runtime).unwrap();
        // No browser opens because of a test: this one writes what it was given.
        let programs = folder.path().join("bin");
        fs::create_dir(&programs).unwrap();
        let opener = programs.join("xdg-open");
        fs::write(
            &opener,
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$HOME/opened\"\n",
        )
        .unwrap();
        fs::set_permissions(&opener, fs::Permissions::from_mode(0o755)).unwrap();
        Self {
            desktop: Desktop::start(&runtime, protocol),
            hyprland: Hyprland::start(&runtime),
            places: Places::new(
                folder.path().join("data/Colony/Tachy"),
                Some(runtime.clone()),
            ),
            folder,
            daemon: None,
        }
    }

    fn new() -> Self {
        let mut world = Self::quiet(Protocol::Ext);
        world.start();
        world
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    fn command(&self, argument: &str) -> Command {
        let mut command = self.program(env!("CARGO_BIN_EXE_tachy"));
        command.arg(argument);
        command
    }

    /// Any program, on this desktop and with these folders only.
    fn program(&self, name: &str) -> Command {
        let mut command = Command::new(name);
        command
            .env_clear()
            .env("LANG", "en_US.UTF-8")
            .env("HOME", self.folder.path())
            .env(
                "PATH",
                format!("{}:/usr/bin:/bin", self.path("bin").display()),
            )
            .env("XDG_CONFIG_HOME", self.path("config"))
            .env("XDG_DATA_HOME", self.path("data"))
            .env("XDG_DATA_DIRS", self.path("share"))
            .env("XDG_RUNTIME_DIR", self.path("run"))
            .env("WAYLAND_DISPLAY", DISPLAY)
            .env("HYPRLAND_INSTANCE_SIGNATURE", INSTANCE)
            .env(
                "DBUS_SYSTEM_BUS_ADDRESS",
                format!("unix:path={}", self.path("bus").display()),
            )
            .stdin(Stdio::null());
        command
    }

    fn start(&mut self) {
        self.start_with(|_| {});
    }

    /// With the variables that a service can have or miss.
    fn start_with(&mut self, change: impl FnOnce(&mut Command)) {
        let mut daemon = self.command("daemon");
        change(&mut daemon);
        self.daemon = Some(daemon.stderr(Stdio::null()).spawn().unwrap());
        until("the daemon answers", || {
            control::ask(&self.places, Request::Status).ok()
        });
    }

    /// As a crash would, so that nothing is tidied up.
    fn stop(&mut self) {
        if let Some(mut daemon) = self.daemon.take() {
            daemon.kill().unwrap();
            daemon.wait().unwrap();
        }
    }

    fn preferences(&self, history: &str) {
        self.all_preferences(&format!(r#"{{"history": {history}}}"#));
    }

    fn all_preferences(&self, json: &str) {
        let folder = self.path("config/Colony/Tachy/preferences");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("preferences.json"), json).unwrap();
    }

    fn ask(&self, request: Request) -> Status {
        control::ask(&self.places, request).unwrap()
    }

    fn last_refused(&self) -> Option<NotKept> {
        self.ask(Request::Status).last_refused().cloned()
    }

    fn look<T>(&self, work: impl Fn(&History) -> history::Result<T>) -> T {
        History::look(&self.places, work).unwrap().unwrap()
    }

    fn cards(&self) -> Vec<Card> {
        self.look(History::cards)
    }

    fn texts(&self) -> Vec<String> {
        self.look(|history| {
            let cards = history.cards()?;
            let text = |card: &Card| {
                Ok(match history.content(card.id)? {
                    Some(Content::Text(text)) => String::from_utf8(text).unwrap(),
                    other => format!("{other:?}"),
                })
            };
            cards.iter().map(text).collect()
        })
    }

    /// Copies, and waits for the card.
    fn copy(&self, copy: Copy) -> Card {
        let before = self.desktop.request_count();
        self.desktop.copy(copy);
        until("the copy is read", || {
            (self.desktop.request_count() > before).then_some(())
        });
        let card = until("the copy is kept", || {
            let status = self.ask(Request::Status);
            status
                .on_clipboard
                .filter(|_| status.last_refused().is_none())
        });
        let cards = self.cards();
        assert_eq!(cards[0].id, card);
        cards.into_iter().next().unwrap()
    }

    /// Copies something that must not be kept, and waits for the reason.
    fn copy_in_vain(&self, copy: Copy) -> NotKept {
        let before = self.last_refused();
        self.desktop.copy(copy);
        let start = Instant::now();
        until("the copy is refused", || {
            // The same reason can still be the one of the copy before.
            let is_late = start.elapsed() > Duration::from_secs(1);
            self.last_refused()
                .filter(|reason| is_late || Some(reason) != before.as_ref())
        })
    }

    fn is_on_the_disk(&self, sample: &str) -> bool {
        fn is_in(folder: &Path, sample: &[u8]) -> bool {
            fs::read_dir(folder).unwrap().any(|entry| {
                let entry = entry.unwrap();
                let kind = entry.file_type().unwrap();
                if kind.is_dir() {
                    return is_in(&entry.path(), sample);
                }
                kind.is_file()
                    && fs::read(entry.path())
                        .unwrap()
                        .windows(sample.len())
                        .any(|part| part == sample)
            })
        }
        is_in(self.folder.path(), sample.as_bytes())
    }
}

impl Drop for World {
    fn drop(&mut self) {
        self.stop();
    }
}

fn until<T>(what: &str, mut found: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(found) = found() {
            return found;
        }
        assert!(start.elapsed() < Duration::from_secs(30), "never: {what}");
        thread::sleep(Duration::from_millis(5));
    }
}

fn bytes(text: impl AsRef<[u8]>) -> Reply {
    Reply::Bytes(text.as_ref().to_vec())
}

fn text(text: &str) -> Copy {
    vec![(TEXT, bytes(text))]
}

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut file = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(width, height, image::Rgba([10, 200, 30, 255]))
        .write_to(&mut file, image::ImageFormat::Png)
        .unwrap();
    file.into_inner()
}

/// A program that has the keyboard, and can be ended.
fn program() -> Child {
    Command::new("sleep").arg("100").spawn().unwrap()
}

fn end(mut program: Child) {
    program.kill().unwrap();
    program.wait().unwrap();
}

#[test]
fn every_kind_of_copy_becomes_a_card() {
    for protocol in [Protocol::Ext, Protocol::Wlr] {
        let mut world = World::quiet(protocol);
        world.start();
        assert!(world.cards().is_empty());

        world.copy(text("cargo test\n--locked\n"));
        world.copy(vec![
            ("SAVE_TARGETS", Reply::Endless),
            ("text/html", bytes("<a>")),
            ("UTF8_STRING", bytes("https://github.com/Project-Colony")),
        ]);
        world.copy(text("#ff7c1e"));
        let list = b"cut\nfile:///home/ada/a%20b.txt\nfile:///home/ada/c";
        world.copy(vec![
            ("text/plain", bytes("/home/ada/a b.txt")),
            ("x-special/gnome-copied-files", bytes(list)),
        ]);
        world.copy(vec![
            ("image/bmp", Reply::Endless),
            ("image/png", bytes(png(64, 32))),
            ("application/x-kde-suggestedfilename", bytes("capture.png")),
        ]);

        let faces: Vec<_> = world.cards().into_iter().map(|card| card.face).collect();
        assert_eq!(
            faces,
            [
                Face::Picture {
                    name: Some("capture.png".into()),
                    size: Some((64, 32))
                },
                Face::Files {
                    count: 2,
                    first: "a b.txt".into()
                },
                Face::Colour {
                    text: "#ff7c1e".into(),
                    rgba: [255, 124, 30, 255]
                },
                Face::Link {
                    host: "github.com".into(),
                    path: "Project-Colony".into()
                },
                Face::Text {
                    start: "cargo test\n--locked".into(),
                    lines: 2,
                    cut: false
                },
            ],
            "{protocol:?}"
        );
        assert_eq!(
            world.desktop.requests(),
            [
                TEXT,
                "UTF8_STRING",
                "text/html",
                TEXT,
                "x-special/gnome-copied-files",
                "application/x-kde-suggestedfilename",
                "image/png"
            ],
            "nothing else is asked for"
        );
        assert_eq!(world.desktop.offers(), 0, "a living program keeps its copy");
    }
}

#[test]
fn a_secret_is_never_read_and_never_comes_back() {
    let world = World::new();
    world.copy(text("ordinary"));
    world.desktop.requests();

    let secret = vec![
        (TEXT, bytes("hunter2-marker")),
        ("image/png", bytes("hunter2-marker")),
        (SECRET, bytes("secret")),
    ];
    assert_eq!(world.copy_in_vain(secret), NotKept::Secret);
    assert_eq!(world.desktop.requests(), Vec::<String>::new());
    assert_eq!(world.ask(Request::Status).on_clipboard, None);

    // The password manager ends, or clears the clipboard. Neither the secret
    // nor what was there before it may return.
    world.desktop.empty();
    thread::sleep(LATER);
    assert!(world.desktop.is_empty());
    assert_eq!(world.desktop.offers(), 0);
    assert_eq!(world.texts(), ["ordinary"]);
    assert!(!world.is_on_the_disk("hunter2-marker"));
}

#[test]
fn a_secret_that_follows_a_slow_copy_wins() {
    let world = World::new();
    let slow = Reply::Slowly(Duration::from_millis(600), b"slow".to_vec());
    world.desktop.copy(vec![(TEXT, slow)]);
    thread::sleep(Duration::from_millis(100));
    let secret = vec![(TEXT, bytes("hunter2")), (SECRET, bytes(""))];
    assert_eq!(world.copy_in_vain(secret), NotKept::Secret);
    world.desktop.empty();

    // The slow copy enters the history, and does not go on the clipboard.
    until("the slow copy is kept", || world.texts().first().cloned());
    thread::sleep(LATER);
    assert_eq!(world.texts(), ["slow"]);
    assert_eq!(world.desktop.offers(), 0);
    let status = world.ask(Request::Status);
    assert_eq!(status.last, None, "nothing is left to say of the secret");
}

#[test]
fn a_copy_stays_after_its_program_has_ended() {
    let world = World::new();
    let editor = program();
    world.hyprland.focus("org.example.Editor", editor.id());
    let card = world.copy(text("  kept as it is\n"));
    assert_eq!(card.source.unwrap().name, "Editor");

    end(editor);
    world.desktop.empty();
    until("the copy is back", || world.desktop.offered());
    for name in ["text/plain;charset=utf-8", "text/plain", "UTF8_STRING"] {
        assert_eq!(world.desktop.paste(name), b"  kept as it is\n", "{name}");
    }
    until("the daemon hears of its own offer", || {
        (world.ask(Request::Status).on_clipboard == Some(card.id)).then_some(())
    });
    assert_eq!(world.cards().len(), 1, "its own offer is not a new copy");

    // Someone empties the clipboard on purpose: Tachy does not insist.
    world.desktop.empty();
    thread::sleep(LATER);
    assert!(world.desktop.is_empty());
}

#[test]
fn a_program_that_takes_its_copy_back_is_obeyed() {
    let world = World::new();
    let manager = program();
    world.hyprland.focus("org.example.Vault", manager.id());
    world.copy(text("unmarked password"));
    world.desktop.empty();
    // Longer than the time a program has to end.
    thread::sleep(Duration::from_millis(2600));
    assert!(world.desktop.is_empty());

    // It ends later: still nothing.
    end(manager);
    thread::sleep(LATER);
    assert_eq!(world.desktop.offers(), 0);
}

/// A tool in a terminal copies, and the terminal is closed.
#[test]
fn a_text_that_outlived_the_window_below_does_not_come_back() {
    let world = World::new();
    let terminal = program();
    world.hyprland.focus("kitty", terminal.id());
    world.copy(text("unmarked password"));
    end(terminal);
    // The copy is still there, so the terminal had not made it.
    thread::sleep(Duration::from_secs(1));
    assert!(!world.desktop.is_empty());
    world.desktop.empty();
    thread::sleep(LATER);
    assert_eq!(world.desktop.offers(), 0);
}

#[test]
fn a_text_of_nobody_does_not_come_back() {
    let world = World::new();
    world.copy(text("unmarked password"));
    world.desktop.empty();
    thread::sleep(LATER);
    assert_eq!(world.desktop.offers(), 0);
    assert_eq!(world.texts(), ["unmarked password"]);
}

#[test]
fn a_picture_that_was_cut_short_does_not_come_back() {
    let world = World::new();
    let whole = png(400, 400);
    world.copy(vec![("image/png", bytes(&whole[..whole.len() / 2]))]);
    world.desktop.empty();
    thread::sleep(LATER);
    assert_eq!(world.desktop.offers(), 0);
}

#[test]
fn a_picture_comes_back_whatever_has_the_keyboard() {
    let world = World::new();
    let terminal = program();
    world.hyprland.focus("kitty", terminal.id());
    let picture = png(20, 20);
    // A screenshot tool copies and ends.
    world.copy(vec![("image/png", bytes(&picture))]);
    world.desktop.empty();
    until("the picture is back", || world.desktop.offered());
    assert_eq!(world.desktop.paste("image/png"), picture);
    end(terminal);
}

#[test]
fn a_program_can_end_while_its_copy_is_read() {
    let world = World::new();
    let slow = Reply::Slowly(Duration::from_millis(300), png(9, 9));
    world.desktop.copy(vec![("image/png", slow)]);
    thread::sleep(Duration::from_millis(100));
    world.desktop.empty();
    until("the picture is back", || world.desktop.offered());
    assert_eq!(world.desktop.paste("image/png"), png(9, 9));
}

#[test]
fn the_end_of_one_program_says_nothing_of_the_next() {
    let world = World::new();
    world.copy(vec![("image/png", bytes(png(9, 9)))]);
    world.desktop.empty();
    // Before Tachy has made up its mind about the picture.
    let manager = program();
    world.hyprland.focus("org.example.Vault", manager.id());
    world.copy(text("unmarked password"));
    world.desktop.empty();
    thread::sleep(LATER);
    assert_eq!(world.desktop.offers(), 0);
    end(manager);
}

/// The program that scripts and Lilypad copy with.
#[test]
fn wl_copy_is_understood() {
    let world = World::new();
    let wl_copy = |arguments: &[&str]| {
        world
            .program("/usr/bin/wl-copy")
            .arg("--foreground")
            .args(arguments)
            .spawn()
    };
    let Ok(plain) = wl_copy(&["ordinary text"]) else {
        println!("SKIPPED: wl-copy is not installed");
        return;
    };
    until("the text is kept", || world.cards().pop());
    assert_eq!(world.texts(), ["ordinary text"]);

    let secret = wl_copy(&["--sensitive", "hunter2-marker"]).unwrap();
    until("the secret is seen", || world.last_refused());
    assert_eq!(world.last_refused(), Some(NotKept::Secret));
    end(secret);
    end(plain);
    thread::sleep(LATER);
    assert!(world.desktop.is_empty());
    assert!(!world.is_on_the_disk("hunter2-marker"));

    // It has the keyboard before it copies, as a window has.
    let last = world
        .program("/bin/sh")
        .args(["-c", "sleep 1; exec /usr/bin/wl-copy --foreground last"])
        .spawn()
        .unwrap();
    world.hyprland.focus("wl-copy", last.id());
    until("the text is kept", || {
        (world.cards().len() == 2).then_some(())
    });
    end(last);
    until("the text is back", || {
        world
            .desktop
            .offered()
            .filter(|types| types.iter().any(|name| name.contains("tachy")))
    });
    assert_eq!(world.desktop.paste("text/plain"), b"last");
}

#[test]
fn a_new_copy_stops_the_return_of_the_old_one() {
    let world = World::new();
    world.copy(vec![("image/png", bytes(png(9, 9)))]);
    // GTK does this: it empties the clipboard just before it copies again.
    world.desktop.empty();
    thread::sleep(Duration::from_millis(20));
    world.copy(text("newer"));
    thread::sleep(LATER);
    assert_eq!(world.desktop.offers(), 0);
}

#[test]
fn blank_copies_are_ignored_and_bring_nothing_back() {
    let world = World::new();
    world.copy(text("before"));
    // How Lilypad, then Bitwarden in a browser, clear the clipboard.
    for (blank, reason) in [
        ("", NotKept::Emptied),
        ("\0", NotKept::Emptied),
        (" \n\t", NotKept::Blank),
    ] {
        world.ask(Request::Take(world.cards()[0].id));
        assert_eq!(world.copy_in_vain(text(blank)), reason);
        world.desktop.empty();
        thread::sleep(LATER);
        assert!(world.desktop.is_empty());
        world.copy(text("before"));
    }
    assert_eq!(
        world.copy_in_vain(vec![("application/x-odd", bytes("x"))]),
        NotKept::OtherKind
    );
    assert_eq!(world.texts(), ["before"]);
}

#[test]
fn a_text_that_its_program_takes_back_goes_with_its_card() {
    let world = World::new();
    world.copy(text("before"));
    for (number, clearing) in ["", "\0"].into_iter().enumerate() {
        let password = format!("hunter2-marker-{number}");
        let card = world.copy(text(&password)).id;
        // An empty copy is read once more, in case it was not ready.
        let asked = world.desktop.request_count();
        assert_eq!(world.copy_in_vain(text(clearing)), NotKept::Emptied);
        assert_eq!(world.desktop.request_count() - asked, 2);

        let status = world.ask(Request::Status);
        assert_eq!(status.taken_back.unwrap().card, card);
        assert_eq!(world.texts(), ["before"], "nobody sees it any more");
        assert_eq!(
            control::ask(&world.places, Request::Take(card)),
            Err(Refusal::NoCard)
        );
    }
    // The other one was hidden first, and is on its way out too.
    let status = world.ask(Request::Status);
    world.ask(Request::Restore(status.taken_back.unwrap().card));
    assert_eq!(world.texts(), ["hunter2-marker-1", "before"]);
    assert_eq!(world.ask(Request::Status).taken_back, None);
    let start = Instant::now();
    while world.is_on_the_disk("hunter2-marker-0") {
        assert!(start.elapsed() < Duration::from_secs(13), "never erased");
        thread::sleep(Duration::from_millis(200));
    }
}

#[test]
fn a_text_that_is_copied_again_is_not_on_its_way_out() {
    let world = World::new();
    world.copy(text("before"));
    world.copy(text("hunter2"));
    assert_eq!(world.copy_in_vain(text("")), NotKept::Emptied);
    assert!(world.ask(Request::Status).taken_back.is_some());
    world.copy(text("hunter2"));
    assert_eq!(world.texts(), ["hunter2", "before"]);
    assert_eq!(world.ask(Request::Status).taken_back, None);
}

/// Out of file descriptors, the daemon cannot ask for anything. That is no reason
/// to believe that the copy is empty.
#[test]
fn a_copy_that_cannot_be_asked_for_is_not_an_empty_one() {
    use rustix::process::{Pid, Resource, Rlimit, getrlimit, prlimit};
    let world = World::new();
    world.copy(text("before"));
    let pid = Pid::from_child(world.daemon.as_ref().unwrap());
    // The daemon has those of this process.
    let usual = getrlimit(Resource::Nofile);
    let limit = |current| {
        let limit = Rlimit { current, ..usual };
        prlimit(Some(pid), Resource::Nofile, limit).unwrap();
    };
    let asked = world.desktop.request_count();
    limit(Some(3));
    world.desktop.copy(text("not asked for"));
    thread::sleep(Duration::from_millis(200));
    limit(usual.current);
    let reason = until("the copy is refused", || world.last_refused());
    assert_eq!(reason, NotKept::NoAnswer);
    assert_eq!(world.desktop.request_count(), asked);
    assert_eq!(world.texts(), ["before"]);
}

#[test]
fn the_end_of_a_secret_takes_no_other_card_along() {
    let world = World::new();
    world.copy(text("before"));
    let secret = vec![(TEXT, bytes("hunter2")), (SECRET, bytes(""))];
    assert_eq!(world.copy_in_vain(secret), NotKept::Secret);
    assert_eq!(world.copy_in_vain(text("")), NotKept::Emptied);
    assert_eq!(world.texts(), ["before"]);

    // Nor does a card that Tachy itself has put on the clipboard.
    let card = world.cards()[0].id;
    world.copy(text("other\nlines"));
    world.ask(Request::Take(card));
    assert_eq!(world.copy_in_vain(text("\0")), NotKept::Emptied);
    assert_eq!(world.cards().len(), 2);
    assert_eq!(world.ask(Request::Status).taken_back, None);
}

#[test]
fn a_copy_that_comes_empty_at_first_is_read_again() {
    let world = World::new();
    world.copy(text("before"));
    world.copy(vec![("UTF8_STRING", Reply::empty_at_first(b"from X11"))]);
    world.copy(vec![("image/png", Reply::empty_at_first(&png(4, 4)))]);
    assert_eq!(world.cards().len(), 3);

    // A secret that comes in between is not read in its place.
    world.desktop.copy(text(""));
    thread::sleep(Duration::from_millis(30));
    // Not the count of all requests: a busy computer can ask for the empty copy late.
    let was_asked = Arc::new(AtomicBool::new(false));
    let password = Reply::EmptyAtFirst(was_asked.clone(), b"hunter2".to_vec());
    let secret = vec![(TEXT, password.clone()), (SECRET, password)];
    world.desktop.copy(secret);
    // The empty copy can be refused in between.
    until("the secret is refused", || {
        (world.last_refused() == Some(NotKept::Secret)).then_some(())
    });
    thread::sleep(LATER);
    assert!(!was_asked.load(Ordering::Relaxed));
    assert_eq!(world.cards().len(), 3);
}

#[test]
fn nothing_goes_on_the_clipboard_when_the_daemon_starts() {
    let mut world = World::new();
    world.copy(vec![("image/png", bytes(png(9, 9)))]);
    world.stop();
    world.desktop.empty();
    world.start();
    thread::sleep(LATER);
    assert!(world.desktop.is_empty());
    assert_eq!(world.desktop.offers(), 0);

    // What was copied before the start is kept all the same.
    world.stop();
    world.desktop.copy(text("already there"));
    world.start();
    until("the present copy is kept", || {
        (world.cards().len() == 2).then_some(())
    });
    assert_eq!(world.texts()[0], "already there");
}

#[test]
fn a_stuck_program_delays_nobody() {
    let world = World::new();
    let stuck = Reply::Half(b"never finished".to_vec());
    world.desktop.copy(vec![(TEXT, stuck.clone())]);
    thread::sleep(Duration::from_millis(50));
    let start = Instant::now();
    world.copy(text("next"));
    assert!(start.elapsed() < Duration::from_secs(1));

    assert_eq!(world.copy_in_vain(vec![(TEXT, stuck)]), NotKept::NoAnswer);
    world.desktop.empty();
    thread::sleep(LATER);
    assert_eq!(world.texts(), ["next"], "half a copy is not a copy");
    assert_eq!(world.desktop.offers(), 0);
}

#[test]
fn programs_that_are_stuck_do_not_stop_the_hand() {
    let world = World::new();
    let first = world.copy(text("first")).id;
    for _ in 0..6 {
        let stuck = Reply::Half(b"never finished".to_vec());
        world.desktop.copy(vec![(TEXT, stuck)]);
        thread::sleep(Duration::from_millis(10));
    }
    let start = Instant::now();
    world.ask(Request::Take(first));
    assert!(start.elapsed() < Duration::from_millis(500));
    assert_eq!(world.desktop.paste(TEXT), b"first");
}

/// The card was on the clipboard, and the hand said that nobody had answered.
#[test]
fn a_desktop_that_is_busy_for_two_seconds_still_gets_the_card() {
    let world = World::new();
    let first = world.copy(text("first")).id;
    world.copy(text("second"));
    let desktop = world.desktop.clone();
    let (begins, has_begun) = std::sync::mpsc::channel();
    let busy = thread::spawn(move || {
        desktop.on_screen(|_| {
            begins.send(()).unwrap();
            thread::sleep(Duration::from_secs(2));
        });
    });
    has_begun.recv().unwrap();
    let status = world.ask(Request::Take(first));
    assert_eq!(status.on_clipboard, Some(first));
    busy.join().unwrap();
    assert_eq!(world.desktop.paste(TEXT), b"first");
}

#[test]
fn a_copy_over_the_limit_is_refused_at_once() {
    let world = World::new();
    world.preferences(r#"{"item_megabytes": 1}"#);
    world.ask(Request::Reload);
    assert_eq!(
        world.copy_in_vain(vec![(TEXT, Reply::Endless)]),
        NotKept::TooLarge(1_000_000)
    );
    world.copy(text("small"));
    assert_eq!(world.texts(), ["small"]);
}

#[test]
fn two_quick_copies_stay_in_order() {
    let world = World::new();
    let slow = Reply::Slowly(Duration::from_millis(200), b"first".to_vec());
    world.desktop.copy(vec![(TEXT, slow)]);
    thread::sleep(Duration::from_millis(20));
    world.desktop.copy(text("second"));
    until("both are kept", || (world.cards().len() == 2).then_some(()));
    assert_eq!(world.texts(), ["second", "first"]);
    let status = world.ask(Request::Status);
    assert_eq!(status.on_clipboard, Some(world.cards()[0].id));
}

/// A script that copies twice: neither is lost.
#[test]
fn copies_five_milliseconds_apart_are_two_cards_in_order() {
    let world = World::new();
    for round in 0..10 {
        world.desktop.copy(text(&format!("{round} first")));
        thread::sleep(Duration::from_millis(5));
        world.desktop.copy(text(&format!("{round} second")));
        until("both are kept", || {
            (world.cards().len() == 2 * (round + 1)).then_some(())
        });
        let texts = world.texts();
        assert_eq!(texts[0], format!("{round} second"));
        assert_eq!(texts[1], format!("{round} first"));
    }
}

#[test]
fn the_page_of_a_browser_is_kept_with_the_copy() {
    let world = World::new();
    let utf16 =
        |text: &str| -> Vec<u8> { text.encode_utf16().flat_map(u16::to_ne_bytes).collect() };
    let link = "https://example.org/a\nUne page";
    let card = world.copy(vec![
        ("text/x-moz-url", bytes(utf16(link))),
        ("text/x-moz-url-priv", bytes(utf16("https://example.org/"))),
        ("text/_moz_htmlcontext", Reply::Endless),
        ("text/plain", bytes("https://example.org/a")),
    ]);
    let page = card.page.unwrap();
    assert_eq!(page.address.as_deref(), Some("https://example.org/"));
    assert_eq!(page.title.as_deref(), Some("Une page"));

    // It never answers for the page: the copy is kept without it.
    let silent = Reply::Half(b"https://".to_vec());
    let card = world.copy(vec![
        ("text/plain", bytes("a word")),
        ("chromium/x-source-url", silent),
    ]);
    assert_eq!(card.page, None);
}

#[test]
fn a_picture_of_another_type_is_offered_as_a_png_too() {
    let world = World::new();
    let mut bmp = std::io::Cursor::new(Vec::new());
    image::load_from_memory(&png(900, 700))
        .unwrap()
        .write_to(&mut bmp, image::ImageFormat::Bmp)
        .unwrap();
    let bmp = bmp.into_inner();
    let card = world.copy(vec![("image/bmp", bytes(&bmp))]).id;
    world.copy(text("newer"));
    world.ask(Request::Take(card));
    assert_eq!(world.desktop.paste("image/bmp"), bmp);
    let made = image::load_from_memory(&world.desktop.paste("image/png")).unwrap();
    assert_eq!((made.width(), made.height()), (900, 700));
}

#[test]
fn a_browser_picture_is_a_picture_and_a_spreadsheet_a_text() {
    let world = World::new();
    let picture = png(30, 10);
    let card = world.copy(vec![
        (
            "text/html",
            bytes(r#"<img src="https://example.org/a.png">"#),
        ),
        ("text/plain", bytes("https://example.org/a.png")),
        ("image/png", bytes(&picture)),
    ]);
    assert!(matches!(card.face, Face::Picture { .. }));

    world.desktop.requests();
    let card = world.copy(vec![
        ("text/html", bytes("<table><td>12</td></table>")),
        ("text/plain", bytes("12")),
        ("image/png", bytes(&picture)),
    ]);
    assert!(matches!(card.face, Face::Text { .. }));
    assert_eq!(world.desktop.requests(), ["text/html", "text/plain"]);

    // The address of the picture is the picture, longer than what is read.
    let inside = format!(
        "<img src=\"data:image/png;base64,{}\">",
        "A".repeat(300_000)
    );
    let card = world.copy(vec![
        ("text/html", bytes(inside)),
        ("text/plain", bytes("data:image/png")),
        ("image/png", bytes(png(31, 10))),
    ]);
    assert!(matches!(card.face, Face::Picture { .. }));
}

#[test]
fn a_card_is_taken_and_goes_to_the_front() {
    let world = World::new();
    let first = world.copy(text("first")).id;
    let files = b"cut\nfile:///home/ada/a%20b";
    let files = world.copy(vec![("x-special/gnome-copied-files", bytes(files))]);
    let last = world.copy(text("last")).id;

    world.ask(Request::Take(last));
    assert_eq!(world.desktop.offers(), 0, "its program offers it already");

    let status = world.ask(Request::Take(first));
    assert_eq!(status.on_clipboard, Some(first));
    assert_eq!(world.desktop.paste("text/plain"), b"first");
    assert_eq!(world.cards()[0].id, first);

    world.ask(Request::Take(files.id));
    assert_eq!(world.desktop.paste("text/plain"), b"/home/ada/a b");
    assert_eq!(
        world.desktop.paste("x-special/gnome-copied-files"),
        b"copy\nfile:///home/ada/a%20b",
        "a cut does not move the files twice"
    );
    assert_eq!(
        world.desktop.paste("text/uri-list"),
        b"file:///home/ada/a%20b\r\n"
    );
    assert_eq!(world.cards().len(), 3);

    let nobody: CardId = serde_json::from_str("7").unwrap();
    for request in [
        Request::Take(nobody),
        Request::Pin(vec![nobody]),
        Request::Delete(vec![nobody]),
    ] {
        let answer = control::ask(&world.places, request);
        assert_eq!(answer, Err(Refusal::NoCard));
    }
}

#[test]
fn a_changed_text_is_a_new_card_and_the_first_one_stays() {
    let world = World::new();
    let first = world.copy(text("two\nlines"));
    let made = world.ask(Request::Make("two lines".into()));
    let card = made.on_clipboard.unwrap();
    assert_ne!(card, first.id);
    assert_eq!(world.texts(), ["two lines", "two\nlines"]);
    assert_eq!(world.desktop.paste(TEXT), b"two lines");
    let cards = world.cards();
    assert_eq!((cards[0].id, &cards[0].source), (card, &None));

    // Nothing changed: the card that has this text comes to the front.
    world.ask(Request::Make("two\nlines".into()));
    assert_eq!(world.texts(), ["two\nlines", "two lines"]);

    // The user asks for it, so a pause does not stop it.
    world.ask(Request::Pause);
    world.ask(Request::Make("during the pause".into()));
    assert_eq!(world.desktop.paste(TEXT), b"during the pause");
    world.ask(Request::Resume);

    // A long one goes through, with signs that take six bytes on the way.
    let long = "\u{1}\"é\n".repeat(400_000);
    world.ask(Request::Make(long.clone()));
    assert_eq!(world.desktop.paste(TEXT), long.as_bytes());

    world.preferences(r#"{"item_megabytes": 1}"#);
    world.ask(Request::Reload);
    let refused = control::ask(&world.places, Request::Make(long));
    assert_eq!(refused, Err(Refusal::TooLarge(1_000_000)));
}

#[test]
fn a_pause_reads_nothing_and_outlives_the_daemon() {
    let mut world = World::new();
    world.copy(vec![("image/png", bytes(png(9, 9)))]);
    assert!(world.ask(Request::Pause).paused);
    world.desktop.requests();
    // The program ends during the pause.
    world.desktop.empty();
    thread::sleep(LATER);
    assert_eq!(world.desktop.offers(), 0);

    assert_eq!(world.copy_in_vain(text("private")), NotKept::Paused);
    world.stop();
    world.start();
    assert!(world.ask(Request::Status).paused);
    assert_eq!(world.copy_in_vain(text("private too")), NotKept::Paused);
    assert_eq!(world.desktop.requests(), Vec::<String>::new());

    assert!(!world.ask(Request::Resume).paused);
    world.copy(text("public"));
    assert_eq!(world.cards().len(), 2);
    world.stop();
    world.start();
    assert!(!world.ask(Request::Status).paused);
}

#[test]
fn a_pause_with_an_end_ends_by_itself_even_after_a_restart() {
    let mut world = World::new();
    let status = world.ask(Request::PauseFor(2));
    let end = status.paused_until.unwrap();
    assert!(status.paused && end > history::now());
    assert_eq!(world.copy_in_vain(text("private")), NotKept::Paused);
    assert_eq!(
        control::ask(&world.places, Request::Skip),
        Err(Refusal::Paused)
    );
    world.stop();
    world.start();
    assert_eq!(world.ask(Request::Status).paused_until, Some(end));
    until("the pause ends", || {
        (!world.ask(Request::Status).paused).then_some(())
    });
    until("nothing is left of it", || {
        (!world.places.paused().exists()).then_some(())
    });
    world.copy(text("public"));
    assert_eq!(world.texts(), ["public"], "nothing of the pause comes in");
}

#[test]
fn one_copy_is_left_out_and_the_next_one_kept() {
    let mut world = World::new();
    world.copy(text("before"));
    assert!(world.ask(Request::Skip).skips);
    // It holds over a restart, which sees the present copy again.
    world.stop();
    world.start();
    until("the present copy is seen", || world.last_refused());
    assert!(world.ask(Request::Status).skips);
    world.desktop.requests();
    assert_eq!(world.copy_in_vain(text("private")), NotKept::Skipped);
    // The reason was the same before.
    until("one copy was enough", || {
        (!world.ask(Request::Status).skips).then_some(())
    });
    assert_eq!(world.desktop.requests(), Vec::<String>::new());
    world.desktop.empty();
    thread::sleep(LATER);
    assert_eq!(world.desktop.offers(), 0);
    world.copy(text("after"));
    assert_eq!(world.texts(), ["after", "before"]);

    assert!(world.ask(Request::Skip).skips);
    assert!(!world.ask(Request::Resume).skips, "it can be called off");
    world.copy(text("kept"));
    assert_eq!(world.cards().len(), 3);
}

impl World {
    /// The daemon that starts sees the copy that is there once more.
    fn restart_and_look(&mut self) -> (Vec<String>, Option<NotKept>) {
        self.stop();
        self.desktop.requests();
        self.start();
        until("the present copy is seen", || {
            (!self.ask(Request::Status).offered.is_empty()).then_some(())
        });
        thread::sleep(LATER);
        assert_eq!(self.desktop.requests(), Vec::<String>::new());
        (self.texts(), self.last_refused())
    }
}

#[test]
fn a_copy_left_out_stays_out_when_the_daemon_starts_again() {
    let mut world = World::new();
    world.copy(text("before"));
    world.ask(Request::Skip);
    assert_eq!(world.copy_in_vain(text("hunter2")), NotKept::Skipped);
    let before = || vec!["before".to_string()];
    // More than once.
    for _ in 0..2 {
        let expected = (before(), Some(NotKept::Skipped));
        assert_eq!(world.restart_and_look(), expected);
    }

    world.ask(Request::Pause);
    assert_eq!(world.copy_in_vain(text("private")), NotKept::Paused);
    world.ask(Request::Resume);
    let expected = (before(), Some(NotKept::Paused));
    assert_eq!(world.restart_and_look(), expected);

    // Copied during a pause that ended while no daemon was there.
    world.ask(Request::PauseFor(1));
    world.stop();
    world.desktop.copy(text("private too"));
    thread::sleep(Duration::from_millis(2100));
    let expected = (before(), Some(NotKept::Paused));
    assert_eq!(world.restart_and_look(), expected);

    // The next copy is an ordinary one, for the next daemon too.
    let card = world.copy(text("after")).id;
    world.stop();
    world.start();
    until("the present copy is known", || {
        let status = world.ask(Request::Status);
        (status.on_clipboard == Some(card)).then_some(())
    });

    // Nothing is left to leave out once the clipboard is empty.
    world.ask(Request::Skip);
    world.copy_in_vain(text("hunter2"));
    world.desktop.empty();
    until("the clipboard is empty", || {
        world.ask(Request::Status).offered.is_empty().then_some(())
    });
    world.stop();
    world.desktop.copy(text("while it was stopped"));
    world.start();
    until("it is kept", || (world.texts().len() == 3).then_some(()));
}

#[test]
fn a_deleted_card_does_not_return_when_the_daemon_starts_again() {
    let mut world = World::new();
    let gone = (Vec::new(), Some(NotKept::Deleted));
    let card = world.copy(text("deleted")).id;
    world.ask(Request::Delete(vec![card]));
    assert_eq!(world.restart_and_look(), gone);

    world.copy(text("cleared"));
    world.ask(Request::Clear);
    assert_eq!(world.restart_and_look(), gone);

    // Cleared before it was a card.
    let slow = Reply::Slowly(Duration::from_millis(300), b"late".to_vec());
    world.desktop.copy(vec![(TEXT, slow)]);
    thread::sleep(Duration::from_millis(100));
    let status = world.ask(Request::Clear);
    assert_eq!(status.last, None, "nothing arrives any more");
    thread::sleep(LATER);
    assert_eq!(world.ask(Request::Status).last, None);
    assert_eq!(world.restart_and_look(), gone);

    // Cleared without a daemon.
    world.copy(text("cleared later"));
    world.stop();
    assert_eq!(run(&world, &["clear"]).0, Some(0));
    assert_eq!(world.restart_and_look(), gone);

    // Its time was over: it does not get a second one.
    world.copy(text("old"));
    rusqlite::Connection::open(world.places.history())
        .unwrap()
        .execute("UPDATE cards SET copied_at = copied_at - 100000", [])
        .unwrap();
    world.ask(Request::Reload);
    assert_eq!(world.restart_and_look(), gone);
}

/// Of a daemon, in hundredths of a second.
fn time_on_a_processor(daemon: &Child) -> u64 {
    let stat = fs::read_to_string(format!("/proc/{}/stat", daemon.id())).unwrap();
    let (_, fields) = stat.rsplit_once(')').unwrap();
    let fields: Vec<_> = fields.split_whitespace().collect();
    [11, 12]
        .map(|field| fields[field].parse::<u64>().unwrap())
        .iter()
        .sum()
}

/// As on a file system that turns read-only after an error.
#[test]
fn a_pause_ends_in_peace_when_its_file_cannot_be_removed() {
    use std::os::unix::fs::PermissionsExt;
    let world = World::new();
    world.ask(Request::PauseFor(1));
    let data = world.path("data/Colony/Tachy");
    let allow = |mode| fs::set_permissions(&data, fs::Permissions::from_mode(mode)).unwrap();
    allow(0o500);
    if fs::write(data.join("probe"), "").is_ok() {
        println!("SKIPPED: this user may write everywhere");
        return;
    }
    until("the pause ends", || {
        (!world.ask(Request::Status).paused).then_some(())
    });
    assert_eq!(world.ask(Request::Status).paused_until, None);
    let daemon = world.daemon.as_ref().unwrap();
    let before = time_on_a_processor(daemon);
    thread::sleep(Duration::from_secs(1));
    let taken = time_on_a_processor(daemon) - before;
    let log = fs::read_to_string(data.join("daemon.log")).unwrap();
    allow(0o700);
    assert!(taken < 20, "{taken} hundredths of a second");
    assert_eq!(log.matches("its file stays").count(), 1, "{log}");
    assert!(world.places.paused().exists());
    world.copy(text("public"));
}

#[test]
fn the_daemon_says_what_it_follows() {
    for (protocol, name) in [
        (Protocol::Ext, "ext-data-control"),
        (Protocol::Wlr, "wlr-data-control"),
    ] {
        let mut world = World::quiet(protocol);
        world.start();
        let status = world.ask(Request::Status);
        assert_eq!(status.protocol, name);
        assert_eq!(status.version, env!("CARGO_PKG_VERSION"));
        assert!(status.offered.is_empty());
        world.copy(vec![
            (TEXT, bytes("a")),
            ("SAVE_TARGETS", Reply::Endless),
            ("text/html", bytes("a")),
        ]);
        assert_eq!(world.ask(Request::Status).offered, ["text/html", TEXT]);
        world.desktop.empty();
        until("the clipboard is empty", || {
            world.ask(Request::Status).offered.is_empty().then_some(())
        });
    }
}

#[test]
fn what_is_deleted_leaves_the_clipboard_too() {
    let world = World::new();
    let pinned = world.copy(text("pinned")).id;
    world.ask(Request::Pin(vec![pinned]));
    let card = world.copy(text("erased-marker")).id;

    // Offered by a living program: it is not for Tachy to take it away.
    world.ask(Request::Delete(vec![card]));
    assert!(!world.desktop.is_empty());
    assert_eq!(world.ask(Request::Status).on_clipboard, None);
    world.desktop.empty();
    thread::sleep(LATER);
    assert!(world.desktop.is_empty(), "a deleted card is not given back");

    let card = world.copy(text("erased-marker")).id;
    world.copy(text("other"));
    world.ask(Request::Take(card));
    world.ask(Request::Clear);
    until("the clipboard is empty", || {
        world.desktop.is_empty().then_some(())
    });
    assert_eq!(world.texts(), ["pinned"]);

    // A pinned card is still there, on the clipboard as well.
    world.ask(Request::Take(pinned));
    world.ask(Request::Clear);
    assert_eq!(world.desktop.paste(TEXT), b"pinned");
}

#[test]
fn clearing_forgets_a_copy_that_is_being_read() {
    let world = World::new();
    let slow = Reply::Slowly(Duration::from_millis(300), b"late-marker".to_vec());
    world.desktop.copy(vec![(TEXT, slow)]);
    thread::sleep(Duration::from_millis(100));
    world.ask(Request::Clear);
    thread::sleep(Duration::from_millis(500));
    assert!(world.cards().is_empty());
    assert!(!world.is_on_the_disk("late-marker"));
}

#[test]
fn preferences_that_cannot_be_read_delete_nothing() {
    let mut world = World::new();
    world.preferences(r#"{"items": 2}"#);
    world.ask(Request::Reload);
    for number in ["1", "2", "3"] {
        world.copy(text(number));
    }
    assert_eq!(world.texts(), ["3", "2"]);

    world.preferences("{ damaged");
    assert!(world.ask(Request::Reload).preferences_unread);
    world.copy(text("4"));
    assert_eq!(world.texts(), ["4", "3"], "the last known choice stays");

    world.stop();
    world.start();
    assert!(world.ask(Request::Status).preferences_unread);
    world.copy(text("5"));
    assert_eq!(world.texts(), ["5", "4", "3"]);

    world.preferences(r#"{"items": 1}"#);
    assert!(!world.ask(Request::Reload).preferences_unread);
    assert_eq!(world.texts(), ["5"], "a new limit counts at once");
}

/// A cache cleaner does this: the folder says that it is a cache.
#[test]
fn recording_goes_on_after_the_history_folder_was_deleted() {
    let world = World::new();
    world.copy(text("before"));
    let folder = world.places.history();
    fs::remove_dir_all(folder.parent().unwrap()).unwrap();
    world.copy(text("after"));
    assert_eq!(world.texts(), ["after"]);
}

#[test]
fn a_card_that_expired_on_the_clipboard_is_not_named() {
    let world = World::new();
    world.copy(text("old"));
    rusqlite::Connection::open(world.places.history())
        .unwrap()
        .execute("UPDATE cards SET copied_at = copied_at - 100000", [])
        .unwrap();
    assert_eq!(world.ask(Request::Reload).on_clipboard, None);
    assert!(world.cards().is_empty());
}

impl World {
    /// Three large cards, and a daemon that cannot write a file larger than a
    /// part of the history they make.
    fn on_a_full_disk(&mut self, part: u64) {
        for letter in ["a", "b", "c"] {
            self.copy(text(&letter.repeat(400_000)));
        }
        self.stop();
        self.desktop.empty();
        let blocks = fs::metadata(self.places.history()).unwrap().len() / 512 / part;
        let daemon = env!("CARGO_BIN_EXE_tachy");
        let limited = format!("trap '' XFSZ; ulimit -f {blocks}; exec '{daemon}' daemon");
        let mut shell = self.program("/bin/sh");
        shell.args(["-c", &limited]).stderr(Stdio::null());
        self.daemon = Some(shell.spawn().unwrap());
        until("the daemon answers", || {
            control::ask(&self.places, Request::Status).ok()
        });
    }
}

/// No file can grow in this daemon, not even the journal that SQLite would fill
/// with the cards to delete.
#[test]
fn the_history_is_cleared_without_room_for_a_journal() {
    let mut world = World::new();
    let pinned = world.copy(text("pinned")).id;
    world.ask(Request::Pin(vec![pinned]));
    world.on_a_full_disk(2);
    world.ask(Request::Clear);
    assert_eq!(world.texts(), ["pinned"]);
}

#[test]
fn a_full_disk_loses_no_copy_and_no_card() {
    let mut world = World::new();
    world.on_a_full_disk(1);
    let new = "n".repeat(300_000);
    let card = world.copy(text(&new)).id;
    let status = world.ask(Request::Status);
    assert!(status.in_memory.is_some());
    assert_eq!(status.last_refused(), None);
    assert_eq!(world.texts().len(), 4);
    let first = world.cards()[3].id;
    world.ask(Request::Take(first));
    world.ask(Request::Take(card));
    assert_eq!(world.desktop.paste(TEXT), new.as_bytes());

    // There is room again, for a daemon that starts then.
    world.stop();
    world.desktop.empty();
    world.start();
    assert_eq!(world.ask(Request::Status).in_memory, None);
    assert!(!world.places.unsaved().unwrap().exists());
    assert_eq!(world.texts()[0], new);
}

#[test]
fn a_history_of_a_later_version_stops_the_daemon_for_good() {
    let mut world = World::new();
    world.stop();
    rusqlite::Connection::open(world.places.history())
        .unwrap()
        .execute_batch("PRAGMA user_version = 99")
        .unwrap();
    let (status, message) = run_to_its_end(world.command("daemon"));
    assert_eq!(status.code(), Some(3), "systemd does not try again");
    assert!(message.contains("more recent version"), "{message}");
}

fn run_to_its_end(mut command: Command) -> (ExitStatus, String) {
    let output = command.stderr(Stdio::piped()).output().unwrap();
    (output.status, String::from_utf8(output.stderr).unwrap())
}

#[test]
fn there_is_one_daemon_at_a_time() {
    let mut world = World::new();
    let (status, message) = run_to_its_end(world.command("daemon"));
    assert_eq!(status.code(), Some(3), "systemd does not try again");
    assert!(message.contains("already"), "{message}");
    world.copy(text("the first one still works"));

    world.stop();
    world.start();
    assert_eq!(world.texts().len(), 1, "a killed daemon leaves no trace");
}

#[test]
fn a_desktop_that_cannot_be_followed_is_named() {
    let world = World::quiet(Protocol::None);
    let (status, message) = run_to_its_end(world.command("daemon"));
    assert_eq!(status.code(), Some(3));
    assert!(message.contains("GNOME"), "{message}");

    let mut elsewhere = world.command("daemon");
    elsewhere.env("WAYLAND_DISPLAY", "nothing-here");
    let (status, message) = run_to_its_end(elsewhere);
    assert_eq!(status.code(), Some(1));
    assert!(message.contains("No Wayland desktop"), "{message}");

    let mut alone = world.command("daemon");
    alone.env_remove("XDG_RUNTIME_DIR");
    let (_, message) = run_to_its_end(alone);
    assert!(message.contains("XDG_RUNTIME_DIR is not set"), "{message}");
}

#[test]
fn the_short_commands_talk_to_the_daemon() {
    let mut world = World::new();
    world.copy(text("a"));
    let run = |world: &World, argument| {
        let output = world.command(argument).output().unwrap();
        (
            output.status.code(),
            String::from_utf8(output.stdout).unwrap(),
        )
    };
    assert_eq!(run(&world, "pause").0, Some(0));
    assert!(world.ask(Request::Status).paused);
    assert_eq!(run(&world, "resume").0, Some(0));
    assert!(!world.ask(Request::Status).paused);
    let (code, message) = run(&world, "clear");
    assert_eq!(code, Some(0));
    assert!(message.contains("history is empty"), "{message}");
    assert!(world.cards().is_empty());

    world.copy(text("b"));
    world.stop();
    let (code, _) = run(&world, "clear");
    assert_eq!(code, Some(0), "it works without the daemon");
    assert!(world.cards().is_empty());
    let (status, message) = run_to_its_end(world.command("pause"));
    assert_eq!(status.code(), Some(1));
    assert!(message.contains("tachy daemon"), "{message}");
}

/// Runs a short command. Its exit code, and what it writes.
fn run(world: &World, arguments: &[&str]) -> (Option<i32>, Vec<u8>) {
    let mut command = world.command(arguments[0]);
    let output = command.args(&arguments[1..]).output().unwrap();
    (output.status.code(), output.stdout)
}

fn json(world: &World, arguments: &[&str]) -> serde_json::Value {
    let (_, said) = run(world, arguments);
    serde_json::from_slice(&said).unwrap()
}

#[test]
fn a_script_can_ask_for_the_state_and_the_cards() {
    let mut world = World::new();
    let odd = b"private-marker \x1b[2J\xff\n".to_vec();
    let first = world.copy(vec![(TEXT, Reply::Bytes(odd.clone()))]).id;
    let picture = png(30, 20);
    let second = world.copy(vec![("image/png", bytes(&picture))]).id;
    world.ask(Request::Pin(vec![second]));

    let status = json(&world, &["status", "--json"]);
    assert_eq!(status["daemon"], "running");
    assert_eq!(status["protocol"], "ext-data-control");
    assert_eq!(status["last_copy"]["result"], "kept");
    assert_eq!(status["last_copy"]["card"], second.number());
    assert_eq!(status["space"]["cards"], 1);
    assert_eq!(status["space"]["pinned_cards"], 1);
    assert_eq!(status["openings_ms"], serde_json::json!([]));
    world.copy_in_vain(vec![(TEXT, bytes("a")), (SECRET, bytes(""))]);
    let status = json(&world, &["status", "--json"]);
    assert_eq!(status["last_copy"]["result"], "not_kept");
    assert_eq!(status["last_copy"]["reason"], "secret");

    // No content unless it is asked for.
    let (code, words) = run(&world, &["list"]);
    let (_, quiet) = run(&world, &["list", "--json"]);
    assert_eq!(code, Some(0));
    for list in [&words, &quiet] {
        assert!(!String::from_utf8_lossy(list).contains("private-marker"));
    }
    let list = json(&world, &["list", "--json"]);
    assert_eq!(list[0]["kind"], "picture");
    assert_eq!(
        (&list[0]["width"], &list[0]["pinned"]),
        (&30.into(), &true.into())
    );
    let list = json(&world, &["list", "--json", "--content"]);
    let text = list[1]["text"].as_str().unwrap();
    assert!(text.starts_with("private-marker"));
    let (_, words) = run(&world, &["list", "--content"]);
    assert!(!words.contains(&0x1b), "nothing for the terminal to obey");

    let number = |card: CardId| card.number().to_string();
    assert_eq!(run(&world, &["show", &number(first)]), (Some(0), odd));
    assert_eq!(run(&world, &["show", &number(second)]), (Some(0), picture));
    assert_eq!(run(&world, &["show", "7"]).0, Some(1));
    assert_eq!(run(&world, &["show", "x"]).0, Some(2));
    assert_eq!(run(&world, &["take", &number(first)]).0, Some(0));
    assert_eq!(world.desktop.paste("text/plain")[..14], *b"private-marker");

    assert_eq!(run(&world, &["pause", "10m"]).0, Some(0));
    assert!(world.ask(Request::Status).paused_until.is_some());
    assert_eq!(run(&world, &["resume"]).0, Some(0));
    assert_eq!(run(&world, &["skip"]).0, Some(0));
    assert!(world.ask(Request::Status).skips);

    // Without the daemon, what is on the disk can still be read.
    world.stop();
    let (code, said) = run(&world, &["status", "--json"]);
    assert_eq!(code, Some(1));
    let status: serde_json::Value = serde_json::from_slice(&said).unwrap();
    assert_eq!(status["daemon"], "stopped");
    assert_eq!(status["space"]["cards"], 1);
    assert_eq!(run(&world, &["show", &number(second)]).0, Some(0));
    assert_eq!(run(&world, &["take", &number(second)]).0, Some(1));
}

/// The daemon of 0.1.0 hangs up on a request that it does not know, and does not
/// say its version.
#[test]
fn a_daemon_of_an_older_version_is_named() {
    let world = World::quiet(Protocol::Ext);
    let socket = world.places.socket().unwrap();
    fs::create_dir_all(socket.parent().unwrap()).unwrap();
    let server = UnixListener::bind(socket).unwrap();
    thread::spawn(move || {
        for stream in server.incoming() {
            let mut stream = stream.unwrap();
            let mut request = String::new();
            // It reads no more of a request than this.
            let start = BufReader::new((&stream).take(1024));
            { start }.read_line(&mut request).unwrap();
            if request == "\"status\"\n" {
                stream.write_all(b"{\"Ok\":{\"paused\":false}}\n").unwrap();
            }
        }
    });
    let (status, message) = run_to_its_end(world.command("skip"));
    assert_eq!(status.code(), Some(1));
    assert!(message.contains("version 0.1.0. Restart it"), "{message}");
    let long = Request::Make("a".repeat(1_000_000));
    let refused = control::ask(&world.places, long);
    assert_eq!(refused, Err(Refusal::OtherVersion(String::new())));
}

#[test]
fn nonsense_on_the_socket_changes_nothing() {
    let world = World::new();
    for nonsense in [&b"\n"[..], b"{}\n", b"\"nothing\"\n", &[b'['; 5000], b""] {
        let mut stream = UnixStream::connect(world.places.socket().unwrap()).unwrap();
        let _ = stream.write_all(nonsense);
        let _ = stream.shutdown(std::net::Shutdown::Write);
        let mut answer = Vec::new();
        let _ = stream.read_to_end(&mut answer);
        assert_eq!(answer, b"");
    }
    world.copy(text("still here"));
}

#[test]
fn the_log_never_holds_a_copy() {
    let mut world = World::new();
    world.copy(text("private-marker"));
    world.copy_in_vain(text(" "));
    world.ask(Request::Clear);
    assert!(!world.is_on_the_disk("private-marker"));
    world.stop();
    let log = fs::read_to_string(world.path("data/Colony/Tachy/daemon.log")).unwrap();
    assert!(log.contains("following the clipboard"), "{log}");
}

#[test]
#[ignore = "started by the next one, with the folder of its own session"]
fn paste_here() {
    use tachy::engine::paste::Target;
    let target = Target::now().unwrap();
    let face = |text: &str| Face::Text {
        start: text.to_string(),
        lines: 1,
        cut: false,
    };
    println!("same window: {:?}", target.paste(&face("a")));
    thread::sleep(Duration::from_millis(1500));
    println!("other window: {:?}", target.paste(&face("a")));
}

#[test]
fn a_paste_goes_to_the_window_that_was_there_or_nowhere() {
    let world = World::quiet(Protocol::Ext);
    world.hyprland.focus("com.mitchellh.ghostty", 1);
    let helper = Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "--nocapture", "paste_here"])
        .env("XDG_RUNTIME_DIR", world.path("run"))
        .env("HYPRLAND_INSTANCE_SIGNATURE", INSTANCE)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    until("the shortcut is sent", || {
        world.hyprland.orders.lock().unwrap().first().cloned()
    });
    *world.hyprland.window.lock().unwrap() =
        r#"{"address": "0x77", "class": "firefox", "pid": 2}"#.to_string();
    let output = helper.wait_with_output().unwrap();
    let output = String::from_utf8(output.stdout).unwrap();
    assert!(output.contains("same window: Ok(())"), "{output}");
    assert!(
        output.contains("other window: Err(WindowChanged)"),
        "{output}"
    );
    assert_eq!(
        *world.hyprland.orders.lock().unwrap(),
        [
            "dispatch hl.dsp.send_shortcut({ mods = \"CTRL SHIFT\", key = \"V\", \
             window = \"address:0x55d1f0\" })"
        ]
    );
}

/// logind and the notifications, on a bus of their own. The program under test
/// finds logind through `DBUS_SYSTEM_BUS_ADDRESS`.
mod bus {
    use super::*;
    use iced::futures::executor::block_on;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    use zbus::{Connection, OwnedObjectPath};

    pub struct Session {
        user: u32,
        locked: bool,
    }

    #[zbus::interface(name = "org.freedesktop.login1.Session")]
    impl Session {
        #[zbus(property)]
        fn user(&self) -> (u32, OwnedObjectPath) {
            let path = format!("/org/freedesktop/login1/user/_{}", self.user);
            (self.user, OwnedObjectPath::try_from(path).unwrap())
        }

        #[zbus(property)]
        fn locked_hint(&self) -> bool {
            self.locked
        }
    }

    /// Keeps what it is asked to show.
    #[derive(Clone, Default)]
    pub struct Notifications(pub Arc<Mutex<Vec<String>>>);

    #[zbus::interface(name = "org.freedesktop.Notifications")]
    impl Notifications {
        #[allow(clippy::too_many_arguments, reason = "the protocol has eight")]
        fn notify(
            &self,
            _program: &str,
            _replaces: u32,
            _icon: &str,
            _title: &str,
            words: String,
            _actions: Vec<String>,
            _hints: HashMap<String, zbus::wire::OwnedVariant>,
            _lasts: i32,
        ) -> u32 {
            self.0.lock().unwrap().push(words);
            1
        }
    }

    /// Keeps the addresses of the files that it is asked to show.
    #[derive(Clone, Default)]
    pub struct FileManager(pub Arc<Mutex<Vec<String>>>);

    #[zbus::interface(name = "org.freedesktop.FileManager1")]
    impl FileManager {
        fn show_items(&self, addresses: Vec<String>, _startup: &str) {
            self.0.lock().unwrap().extend(addresses);
        }
    }

    pub struct Bus {
        pub shown: Notifications,
        pub shown_files: FileManager,
        daemon: Child,
        connection: Connection,
    }

    impl Bus {
        /// `None` where `dbus-daemon` is not installed.
        pub fn start(socket: &Path) -> Option<Self> {
            let address = format!("unix:path={}", socket.display());
            let daemon = Command::new("dbus-daemon")
                .args(["--session", "--nofork", "--nopidfile"])
                .arg(format!("--address={address}"))
                .stderr(Stdio::null())
                .spawn()
                .ok()?;
            // Its file is there a moment before anybody listens.
            until("the bus is there", || UnixStream::connect(socket).ok());
            let shown = Notifications::default();
            let shown_files = FileManager::default();
            let connection = block_on(async {
                zbus::connection::Builder::address(address.as_str())
                    .name("org.freedesktop.login1")
                    .name("org.freedesktop.Notifications")
                    .name("org.freedesktop.FileManager1")
                    .serve_at("/org/freedesktop/Notifications", shown.clone())
                    .serve_at("/org/freedesktop/FileManager1", shown_files.clone())
                    .build()
                    .await
            });
            Some(Self {
                shown,
                shown_files,
                daemon,
                connection: connection.unwrap(),
            })
        }

        pub fn add(&self, session: &str, user: u32) {
            let session = path(session);
            let object = Session {
                user,
                locked: false,
            };
            block_on(self.connection.object_server().at(session, object)).unwrap();
        }

        pub fn set_locked(&self, session: &str, locked: bool) {
            block_on(async {
                let server = self.connection.object_server();
                let session = server.interface::<_, Session>(path(session)).await.unwrap();
                session.get_mut().await.locked = locked;
                let session_now = session.get().await;
                session_now
                    .locked_hint_changed(session.signal_emitter())
                    .await
                    .unwrap();
            });
        }

        /// What `loginctl lock-session` makes logind send.
        pub fn ask_to_lock(&self, session: &str) {
            block_on(self.connection.emit_signal(
                None::<&str>,
                path(session),
                "org.freedesktop.login1.Session",
                "Lock",
                &(),
            ))
            .unwrap();
        }
    }

    fn path(session: &str) -> String {
        format!("/org/freedesktop/login1/session/{session}")
    }

    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.daemon.kill();
            let _ = self.daemon.wait();
        }
    }
}

#[test]
fn a_lock_clears_the_history_if_the_user_wants_it() {
    let mut world = World::quiet(Protocol::Ext);
    let Some(bus) = bus::Bus::start(&world.path("bus")) else {
        assert!(std::env::var_os("CI").is_none(), "dbus-daemon is missing");
        println!("SKIPPED: dbus-daemon is not installed");
        return;
    };
    let me = rustix::process::getuid().as_raw();
    bus.add("_31", me + 1);
    bus.add("_32", me);
    world.start();
    let pinned = world.copy(text("pinned")).id;
    world.ask(Request::Pin(vec![pinned]));
    world.copy(text("a"));

    // Off by default.
    bus.set_locked("_32", true);
    thread::sleep(LATER);
    assert_eq!(world.texts(), ["a", "pinned"]);

    world.preferences(r#"{"clear_on_lock": true}"#);
    assert!(!world.ask(Request::Reload).lock_unknown);
    bus.set_locked("_32", false);
    // Another user of the computer.
    bus.set_locked("_31", true);
    thread::sleep(LATER);
    assert_eq!(world.texts(), ["a", "pinned"]);

    bus.set_locked("_32", true);
    until("the lock clears", || {
        (world.cards().len() == 1).then_some(())
    });
    assert_eq!(world.texts(), ["pinned"]);

    world.copy(text("b"));
    bus.ask_to_lock("_32");
    until("the lock clears", || {
        (world.cards().len() == 1).then_some(())
    });

    drop(bus);
    until("the end of the bus is seen", || {
        world.ask(Request::Status).lock_unknown.then_some(())
    });
}

#[test]
fn a_shortcut_is_answered_by_a_notification() {
    let world = World::new();
    let Some(bus) = bus::Bus::start(&world.path("bus")) else {
        assert!(std::env::var_os("CI").is_none(), "dbus-daemon is missing");
        println!("SKIPPED: dbus-daemon is not installed");
        return;
    };
    let address = format!("unix:path={}", world.path("bus").display());
    let run = |arguments: &[&str]| {
        let mut command = world.command(arguments[0]);
        command.args(&arguments[1..]);
        command.env("DBUS_SESSION_BUS_ADDRESS", &address);
        command.status().unwrap().success()
    };
    assert!(run(&["skip", "--notify"]));
    assert!(run(&["pause", "10m", "--notify"]));
    // It fails, and says so too.
    assert!(!run(&["skip", "--notify"]));
    assert!(run(&["resume"]));
    let shown = bus.shown.0.lock().unwrap();
    let expected = [
        "next copy will not be kept",
        "paused for 10 min",
        "paused already",
    ];
    assert_eq!(shown.len(), expected.len(), "{shown:?}");
    for (shown, expected) in shown.iter().zip(expected) {
        assert!(shown.contains(expected), "{shown}");
    }
}

/// The orange of the raised card.
const ACCENT: [u8; 3] = [0xff, 0x7c, 0x1e];

impl World {
    /// Opens the hand, and waits until it shows its cards.
    fn open_hand(&self) -> Child {
        self.open_hand_with(|_| {})
    }

    fn open_hand_with(&self, change: impl FnOnce(&mut Command)) -> Child {
        let mut hand = self.command("toggle");
        change(&mut hand);
        self.wait_for_hand(hand)
    }

    fn wait_for_hand(&self, mut hand: Command) -> Child {
        let hand = hand.spawn().unwrap();
        until("the hand shows a raised card", || {
            let picture = self.hand()?;
            (picture.count(ACCENT) > 2000).then_some(())
        });
        hand
    }

    /// Presses Escape until the hand is closed: on a busy computer, one of them can
    /// come before the hand has done what was asked of it.
    fn close(&self, mut hand: Child) {
        let status = until("the hand closes", || {
            thread::sleep(LATER);
            let ended = hand.try_wait().unwrap();
            if ended.is_none() && self.hand().is_some() {
                self.press(screen::ESCAPE, false);
            }
            ended
        });
        assert!(status.success(), "{status}");
    }

    fn hand(&self) -> Option<Picture> {
        self.desktop.on_screen(|screen| screen.picture("tachy"))
    }

    fn press(&self, key: u32, with_shift: bool) {
        let held = with_shift.then_some(screen::SHIFT);
        self.desktop.on_screen(|screen| screen.press(key, held));
    }

    fn press_with_control(&self, key: u32) {
        let held = Some(screen::CONTROL);
        self.desktop.on_screen(|screen| screen.press(key, held));
    }
}

/// Saves what the hand shows, when the pictures are asked for as in
/// `src/app/pictures.rs`.
fn save(picture: &Picture, name: &str) {
    if let Some(folder) = std::env::var_os("TACHY_PICTURES") {
        image::save_buffer(
            PathBuf::from(folder).join(name),
            &picture.pixels,
            picture.width,
            picture.height,
            image::ColorType::Rgba8,
        )
        .unwrap();
    }
}

fn ends_well(mut hand: Child) {
    let status = until("the hand closes", || hand.try_wait().unwrap());
    assert!(status.success(), "{status}");
}

#[test]
fn the_hand_gives_the_card_of_a_key_by_its_place() {
    let world = World::new();
    world.copy(text("first"));
    world.copy(text("second"));
    let hand = world.open_hand();

    // The software renderer of iced is opaque: what is above the band stays
    // visible only if the band is all there is.
    thread::sleep(LATER);
    let picture = world.hand().unwrap();
    save(&picture, "real-hand.png");
    assert_eq!((picture.width, picture.height), (screen::WIDTH, 315));
    let sides = [Anchor::Bottom, Anchor::Left, Anchor::Right];
    world.desktop.on_screen(|screen| {
        assert!(screen.is_anchored("tachy", &sides));
        let backdrop = screen.picture("tachy-backdrop").unwrap();
        assert_eq!(backdrop.pixels, [0; 4], "nothing hides the windows");
    });

    // It writes "é" on this keyboard.
    world.press(screen::SECOND_DIGIT, false);
    ends_well(hand);
    assert_eq!(world.desktop.paste(TEXT), b"first");
    assert!(world.hand().is_none());
    let times = json(&world, &["status", "--json"])["openings_ms"].clone();
    println!("opening: {times} ms");
    assert_eq!(times.as_array().unwrap().len(), 1);
}

/// As many cards as a history keeps, and the captures of a day among them.
#[test]
fn the_hand_opens_quickly_on_a_full_history() {
    let world = World::new();
    for number in 0..200u32 {
        if number % 4 == 1 {
            let picture = png(1920, 1000 + number);
            world.copy(vec![("image/png", bytes(picture))]);
        } else {
            let line = format!("line {number} of a text that someone copied\n");
            world.copy(text(&line.repeat(1 + number as usize)));
        }
    }
    let times = || tachy::engine::openings::read(&world.places);
    for count in 1..=5 {
        let hand = world.open_hand();
        until("the pictures are there", || {
            (times().len() == count).then_some(())
        });
        world.press(screen::ESCAPE, false);
        ends_well(hand);
    }
    let times = times();
    println!("opening with 200 cards: {times:?}");
    // Far from what it takes, so that a busy computer does not fail here.
    assert!(
        times.iter().all(|time| *time < Duration::from_secs(3)),
        "{times:?}"
    );
}

#[test]
fn shift_and_enter_paste_in_the_window_below() {
    let world = World::new();
    world.hyprland.focus("firefox", std::process::id());
    world.copy(text("first"));
    world.copy(text("second"));
    let hand = world.open_hand();
    world.press(screen::ENTER, true);
    ends_well(hand);
    assert_eq!(world.desktop.paste(TEXT), b"first");
    let orders = world.hyprland.orders.lock().unwrap();
    assert!(
        orders.iter().any(|order| order.contains("CTRL")),
        "{orders:?}"
    );
}

#[test]
fn enter_pastes_and_shift_enter_copies_when_the_user_wants_it() {
    let world = World::new();
    // The hand is found by the colours of this theme.
    world.all_preferences(
        r#"{"selected_theme": "stellar_blade", "selected_variant": "tachy", "enter_pastes": true}"#,
    );
    world.hyprland.focus("firefox", std::process::id());
    for (shift, pastes) in [(true, 0), (false, 1)] {
        world.copy(text("first"));
        world.copy(text("second"));
        let hand = world.open_hand();
        world.press(screen::ENTER, shift);
        ends_well(hand);
        assert_eq!(world.desktop.paste(TEXT), b"first");
        let orders = world.hyprland.orders.lock().unwrap();
        let count = orders.iter().filter(|it| it.contains("CTRL")).count();
        assert_eq!(count, pastes, "{orders:?}");
    }
}

#[test]
fn the_hand_closes_with_its_shortcut_with_escape_and_with_a_click_beside_it() {
    let world = World::new();
    world.copy(text("first"));

    let hand = world.open_hand();
    let again = world.command("toggle").status().unwrap();
    assert!(again.success());
    ends_well(hand);

    let hand = world.open_hand();
    world.press(screen::ESCAPE, false);
    ends_well(hand);

    let hand = world.open_hand();
    world
        .desktop
        .on_screen(|screen| screen.click("tachy-backdrop"));
    ends_well(hand);
    assert!(world.desktop.offered().is_none(), "nothing was taken");
}

/// A fast mouse moves a thousand times a second, and all of it comes at once after a
/// moment without an answer. On a busy computer, here one processor for all of the
/// hand, the key behind it was lost, Escape too.
#[test]
fn a_key_behind_thousands_of_moves_is_heard() {
    use rustix::process::{Pid, Signal, kill_process};
    let world = World::new();
    world.copy(text("first"));
    for _ in 0..3 {
        let mut hand = world.program("taskset");
        hand.args(["--cpu-list", "0", env!("CARGO_BIN_EXE_tachy"), "toggle"]);
        let hand = world.wait_for_hand(hand);
        let process = Pid::from_child(&hand);
        kill_process(process, Signal::STOP).unwrap();
        world.desktop.on_screen(|screen| {
            screen.rush("tachy", 3000);
            screen.press(screen::ESCAPE, None);
        });
        thread::sleep(LATER);
        kill_process(process, Signal::CONT).unwrap();
        ends_well(hand);
        // Of the hand that has just closed.
        let log = fs::read_to_string(world.path("data/Colony/Tachy/tachy.log")).unwrap();
        assert!(!log.contains("Error sending event"), "{log}");
    }
}

#[test]
fn the_name_opens_preferences_in_a_higher_band() {
    let world = World::new();
    world.copy(text("first"));
    let hand = world.open_hand();
    world.press(screen::TAB, false);
    // iced looks for the next control before the next key.
    thread::sleep(LATER);
    world.press(screen::ENTER, false);
    let page = until("the page opens", || {
        world.hand().filter(|picture| picture.height == 520)
    });
    save(&page, "real-preferences.png");
    world.press(screen::ESCAPE, false);
    until("the cards are back", || {
        world.hand().filter(|picture| picture.height == 315)
    });
    world.press(screen::ESCAPE, false);
    ends_well(hand);
}

/// Opens the hand before anything was copied, and copies the line of the
/// shortcut in it, with a daemon that starts in between or without one.
fn copy_the_line(world: &mut World, follows: bool) -> Child {
    let hand = world.command("toggle").spawn().unwrap();
    until("the first steps show", || {
        (world.hand()?.count(ACCENT) > 500).then_some(())
    });
    if follows {
        world.start();
        // The hand asks for news from time to time.
        thread::sleep(Duration::from_secs(1));
    }
    world.press(screen::SECOND_DIGIT, false);
    thread::sleep(LATER);
    // What iced does on a desktop that lets a window copy.
    world.desktop.copy(text("the line"));
    thread::sleep(LATER);
    world.press(screen::ESCAPE, false);
    until("the hand is gone", || world.hand().is_none().then_some(()));
    // The line went with the window. The program can hold it already.
    world.desktop.end_the_copy();
    hand
}

#[test]
fn a_line_copied_in_the_hand_stays_after_it_with_and_without_the_daemon() {
    for follows in [false, true] {
        let mut world = World::quiet(Protocol::Ext);
        let below = program();
        world.hyprland.focus("kitty", below.id());
        let mut hand = copy_the_line(&mut world, follows);
        until("the line is held", || world.desktop.offered());
        let line = String::from_utf8(world.desktop.paste(TEXT)).unwrap();
        assert!(line.contains("SUPER + SHIFT + V"), "{line}");
        assert!(line.contains("toggle"), "{line}");

        // The user pastes the line, then tries the shortcut.
        let again = world.command("toggle").spawn().unwrap();
        until("the hand opens at the first press", || world.hand());
        thread::sleep(Duration::from_millis(2300));
        assert!(hand.try_wait().unwrap().is_none(), "the line is still held");
        assert!(world.desktop.offered().is_some());
        until("it has the keyboard", || {
            world.hand().filter(|hand| hand.count(ACCENT) > 500)
        });
        world.press(screen::ESCAPE, false);
        ends_well(again);
        world.desktop.copy(text("something else"));
        ends_well(hand);
        end(below);
    }
}

#[test]
fn a_hand_without_a_screen_does_not_keep_the_shortcut_for_itself() {
    let world = World::new();
    world.copy(text("first"));
    world.desktop.on_screen(|screen| screen.is_off = true);
    let mut stuck = world.command("toggle").spawn().unwrap();
    thread::sleep(LATER);
    let closes = world.command("toggle").status().unwrap();
    assert!(closes.success());
    until("the stuck one ends", || stuck.try_wait().unwrap());
    world.desktop.on_screen(|screen| screen.is_off = false);
    let hand = world.open_hand();
    world.press(screen::ESCAPE, false);
    ends_well(hand);
}

#[test]
fn a_hand_that_cannot_open_says_so_and_still_proposes_its_shortcut() {
    let world = World::quiet(Protocol::Ext);
    let marker = world.path("data/Colony/Tachy/shortcut");
    for display in ["", "nothing-here"] {
        let mut nowhere = world.command("toggle");
        nowhere.env("WAYLAND_DISPLAY", display);
        let (status, message) = run_to_its_end(nowhere);
        assert_eq!(status.code(), Some(1), "{message}");
        assert!(message.contains("No Wayland desktop"), "{message}");
    }

    world.desktop.on_screen(|screen| screen.is_off = true);
    let bus = bus::Bus::start(&world.path("bus"));
    let mut shortcut = world.command("toggle");
    let address = format!("unix:path={}", world.path("bus").display());
    shortcut.env("DBUS_SESSION_BUS_ADDRESS", address);
    let (status, message) = run_to_its_end(shortcut);
    assert_eq!(status.code(), Some(1), "{message}");
    assert!(message.contains("could not open"), "{message}");
    if let Some(bus) = bus {
        let shown = bus.shown.0.lock().unwrap();
        assert!(
            matches!(&shown[..], [words] if words.contains("could not open")),
            "{shown:?} {message}"
        );
    }
    assert!(!marker.exists(), "no hand was opened");

    world.desktop.on_screen(|screen| screen.is_off = false);
    let hand = world.command("toggle").spawn().unwrap();
    until("the first steps show", || {
        (world.hand()?.count(ACCENT) > 500).then_some(())
    });
    world.press(screen::ESCAPE, false);
    ends_well(hand);
    assert!(marker.exists(), "the shortcut works");
}

#[test]
fn enter_takes_the_card_that_was_searched_for() {
    let world = World::new();
    world.copy(text("needle"));
    // Texts that take time to read.
    for number in 0..60 {
        let long = format!("{number} {}", "lorem ipsum dolor ".repeat(6000));
        world.copy(text(&long));
    }
    world.copy(text("another card"));
    let hand = world.open_hand();
    for key in [screen::N, screen::E, screen::E, screen::D] {
        world.press(key, false);
    }
    world.press(screen::ENTER, false);
    ends_well(hand);
    assert_eq!(world.desktop.paste(TEXT), b"needle");
}

#[test]
fn a_card_comes_closer_in_a_higher_band_that_does_not_jump() {
    let world = World::new();
    world.copy(text("a text\nof two lines"));
    world.copy(text("second"));
    let hand = world.open_hand();
    thread::sleep(LATER);
    world.press(screen::UP, false);
    let height = |height: u32| world.hand().filter(|picture| picture.height == height);
    until("the band is higher", || height(485));
    thread::sleep(LATER * 2);
    save(&world.hand().unwrap(), "real-close-up.png");
    world.press(screen::DOWN, false);
    let low = until("the band is low again", || height(315));
    // What was at the bottom stays where it was. Letters can be drawn with other
    // greys, and the first rows have the edge of the band.
    let before = world
        .desktop
        .on_screen(|screen| screen.picture_before("tachy"));
    let before = before.unwrap();
    assert_eq!(before.height, 485);
    let pairs = before.bottom(310).iter().zip(low.bottom(310));
    let apart: u64 = pairs.map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
    let apart = apart as f64 / f64::from(310 * before.width);
    assert!(apart < 0.3, "the hand has moved: {apart}");
    world.press(screen::ESCAPE, false);
    ends_well(hand);
}

#[test]
fn a_text_is_edited_with_a_french_keyboard() {
    let world = World::new();
    world.copy(text("fin"));
    world.copy(text("second"));
    let hand = world.open_hand();
    world.press_with_control(screen::E);
    until("the band is higher", || {
        world.hand().filter(|picture| picture.height > 400)
    });
    thread::sleep(LATER * 2);
    world.press(screen::CIRCUMFLEX, false);
    world.press(screen::E, false);
    world.press(screen::CIRCUMFLEX, true);
    world.press(screen::E, false);
    thread::sleep(LATER);
    save(&world.hand().unwrap(), "real-editor.png");
    world.press_with_control(screen::ENTER);
    until("the new card is there", || {
        (world.texts()[0] == "êëfin").then_some(())
    });
    until("it is on the clipboard", || world.desktop.offered());
    assert_eq!(world.desktop.paste(TEXT), "êëfin".as_bytes());
    assert_eq!(world.texts(), ["êëfin", "second", "fin"]);
    // It is put back, then the hand closes.
    world.close(hand);
}

#[test]
fn a_card_is_saved_in_the_folder_of_the_user() {
    let world = World::new();
    fs::create_dir_all(world.path("config")).unwrap();
    let named = "XDG_DOCUMENTS_DIR=\"$HOME/Mes documents\"\n";
    fs::write(world.path("config/user-dirs.dirs"), named).unwrap();
    world.copy(text("some notes\nand more"));
    world.copy(text("second"));
    let hand = world.open_hand();
    for name in ["some notes.txt", "some notes (2).txt"] {
        world.press_with_control(screen::S);
        let file = world.path("Mes documents/Tachy").join(name);
        until("the file is there", || {
            let saved = fs::read(&file).ok()?;
            (saved == b"some notes\nand more").then_some(())
        });
    }
    world.press(screen::ESCAPE, false);
    ends_well(hand);
}

#[test]
fn a_link_opens_in_the_browser_once_the_hand_is_gone() {
    let world = World::new();
    let link = "https://example.org/a?b=1&c=$(id);d#e";
    world.copy(text(link));
    world.copy(vec![
        ("text/plain", bytes("a word")),
        ("chromium/x-source-url", bytes("https://example.org/page")),
    ]);
    world.copy(text("last"));
    let opened = || fs::read_to_string(world.path("opened")).ok();
    let hand = world.open_hand();
    world.press_with_control(screen::O);
    ends_well(hand);
    assert_eq!(opened().as_deref(), Some("https://example.org/page\n"));

    let hand = world.open_hand();
    world.press(screen::RIGHT, false);
    world.press_with_control(screen::O);
    ends_well(hand);
    assert_eq!(
        opened(),
        Some(format!("{link}\n")),
        "whole, and in one piece"
    );
}

/// A page of a comic is one long picture, and a log is one long text.
#[test]
fn large_cards_are_seen_from_close_within_some_memory() {
    let world = World::new();
    let line = "2026-12-23 12:00:00 a line of a long log, with an é\n";
    world.copy(text(&line.repeat(1_000_000 / line.len())));
    world.copy(vec![("image/png", bytes(png(1440, 60_000)))]);
    world.copy(text("last"));
    let hand = world.open_hand();
    let peak = || {
        let status = fs::read_to_string(format!("/proc/{}/status", hand.id())).unwrap();
        let line = status.lines().find_map(|line| line.strip_prefix("VmHWM:"));
        let kilobytes = line.unwrap().trim().trim_end_matches(" kB");
        kilobytes.parse::<u64>().unwrap() / 1024
    };
    let start = peak();
    world.press(screen::UP, false);
    until("the picture shows", || {
        let picture = world.hand()?;
        let is_there = picture.count([10, 200, 30]) > 200_000;
        (picture.height > 400 && is_there).then_some(())
    });
    let picture = peak();
    println!("memory: {start} MiB, then {picture} MiB with the picture");
    assert!(picture < start + 650, "{start} then {picture} MiB");
    save(&world.hand().unwrap(), "real-strip.png");
    world.press(screen::ESCAPE, false);
    thread::sleep(LATER);
    world.press(screen::ESCAPE, false);
    ends_well(hand);
}

#[test]
fn the_longest_text_that_can_be_edited_still_answers() {
    let world = World::new();
    let line = "2026-12-23 12:00:00 a line of a long log, with an é\n";
    let log = line.repeat(1_000_000 / line.len());
    let one_line = "word ".repeat(199_000);
    for long in [log, one_line] {
        world.copy(text(&long));
        world.copy(text("last"));
        let hand = world.open_hand();
        world.press_with_control(screen::E);
        // It comes before the editor is there.
        world.press(screen::E, false);
        // The button that keeps the text is full once something was written.
        until("the editor is there, with the letter", || {
            (world.hand()?.count(ACCENT) > 8_000).then_some(())
        });
        world.press_with_control(screen::ENTER);
        until("the new card is there", || {
            (world.texts()[0].len() > long.len()).then_some(())
        });
        assert!(world.texts()[0] == format!("e{long}"));
        world.close(hand);
        world.ask(Request::Clear);
    }
}
