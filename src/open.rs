//! Opens the hand, and does what is left once it is closed.

use crate::app::{self, App, Ending, Message, Setup, SharedEnding, Surface};
use crate::desktop::alone::{self, Claim};
use crate::engine::Places;
use crate::engine::places::Known;
use crate::i18n::t;
use crate::{NAME, background, cli, icon, logging};
#[cfg(target_os = "linux")]
use crate::{
    desktop::backdrop::{Backdrop, Veil},
    desktop::{hand_over, notification, overlay},
    engine::control::{self, Request},
    engine::{clipboard, daemon::Stop, outbox, paste::Target},
    wording,
};
use iced::{Size, Task};
use std::cell::RefCell;
use std::error::Error;
use std::process::ExitCode;
use std::sync::PoisonError;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

/// Whether the hand has nothing more to close: it heard the next one, or it is
/// gone already.
static IS_CLOSING: AtomicBool = AtomicBool::new(false);

/// `tachy` and `tachy toggle`: opens the hand, or closes the one that is open.
/// Only a shortcut says `toggle`.
/// `started` is the moment when the program did.
pub fn hand(by_shortcut: bool, started: Instant) -> ExitCode {
    cli::speak_the_chosen_language();
    #[cfg(target_os = "linux")]
    if !has_desktop() {
        eprintln!("{}", wording::stop(&Stop::NoDesktop));
        return ExitCode::FAILURE;
    }
    let places = Places::of_user().ok();
    let claim = places.as_ref().map_or(Ok(Claim::Alone(None)), alone::claim);
    let place = match claim {
        Ok(Claim::Alone(place)) => place,
        Ok(Claim::Closed) => return ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            return refuse(t("hand_no_answer"));
        }
    };
    // After the claim: the log belongs to the hand that is open.
    logging::init(logging::Log::Window);
    tracing::info!("{}", cli::VERSION_LINE);

    let key = place.as_ref().map(alone::Place::key);
    let next = place.map(hear_the_next);
    let Some((around, beside)) = Around::look() else {
        tracing::error!("the desktop does not show the hand");
        return refuse(t("hand_cannot_open"));
    };
    let ending = SharedEnding::default();
    let (app, tasks) = App::boot(Setup {
        places: places.clone(),
        surface: around.surface(),
        can_paste: around.can_paste(),
        by_shortcut,
        ending: ending.clone(),
        started: Some(started),
    });
    let height = app.height();
    let tasks = Task::batch([tasks, close_when_asked(next), beside, close_at_lock()]);
    // iced asks for the first state through a function that it could call again.
    let first = RefCell::new(Some((app, tasks)));
    let boot = move || first.take().expect("the hand opens once");

    let shown = around.show(boot, height);
    // The process can go on for long, to hold a line that was copied.
    IS_CLOSING.store(true, Ordering::Relaxed);
    if let Some(key) = key {
        key.give_up();
    }
    if let Err(error) = shown {
        tracing::error!("cannot open the hand: {error}");
        return refuse(t("hand_cannot_open"));
    }
    if let Some(places) = places.as_ref().filter(|_| by_shortcut) {
        places.remember(Known::Shortcut);
    }
    let ending = std::mem::take(&mut *ending.lock().unwrap_or_else(PoisonError::into_inner));
    around.finish(ending, places.as_ref());
    ExitCode::SUCCESS
}

/// Says why there is no hand, on the desktop too: a shortcut has no terminal.
fn refuse(words: &'static str) -> ExitCode {
    eprintln!("{words}");
    #[cfg(target_os = "linux")]
    notification::show(words.to_string());
    ExitCode::FAILURE
}

/// Whether there is a desktop to open a window on. iced panics without one.
#[cfg(target_os = "linux")]
fn has_desktop() -> bool {
    let is_set = |name| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    if is_set("WAYLAND_DISPLAY") {
        wayland_client::Connection::connect_to_env().is_ok()
    } else {
        is_set("WAYLAND_SOCKET") || is_set("DISPLAY")
    }
}

/// Waits for the next `tachy toggle`, which closes this hand. One that does not
/// react any more is ended, from its first moment on: it would keep the shortcut
/// and the keyboard for itself.
fn hear_the_next(place: alone::Place) -> Receiver<()> {
    let (sender, receiver) = channel();
    thread::spawn(move || {
        place.wait();
        let _ = sender.send(());
        thread::sleep(Duration::from_secs(2));
        if !IS_CLOSING.load(Ordering::Relaxed) {
            tracing::error!("the hand does not react, it is ended");
            std::process::exit(1);
        }
    });
    receiver
}

fn close_when_asked(next: Option<Receiver<()>>) -> Task<Message> {
    let Some(next) = next else {
        return Task::none();
    };
    background::run(move || next.recv().ok()).and_then(|()| {
        IS_CLOSING.store(true, Ordering::Relaxed);
        Task::done(Message::Leave)
    })
}

/// The cards must not wait behind the lock of the session.
#[cfg(target_os = "linux")]
fn close_at_lock() -> Task<Message> {
    use crate::engine::lock::{self, Lock};
    let (sender, receiver) = channel();
    lock::watch(move |lock| {
        let _ = sender.send(matches!(lock, Lock::Locked));
    });
    // `None` when nobody says it, or not any more.
    background::run(move || receiver.into_iter().find(|is_locked| *is_locked))
        .and_then(|_| Task::done(Message::Locked))
}

#[cfg(not(target_os = "linux"))]
fn close_at_lock() -> Task<Message> {
    Task::none()
}

/// The hand in an ordinary window, on a desktop that has no place over the
/// others.
fn window(boot: impl Fn() -> (App, Task<Message>) + 'static) -> Result<(), Box<dyn Error>> {
    let hand = iced::application(boot, App::update, App::view)
        .title(NAME)
        .theme(|_: &App| app::theme())
        .style(|_: &App, _| app::style())
        .subscription(App::subscription)
        .window(iced::window::Settings {
            size: Size::new(1160.0, 330.0),
            min_size: Some(Size::new(380.0, 260.0)),
            icon: icon::of_the_window(),
            #[cfg(target_os = "linux")]
            platform_specific: iced::window::settings::PlatformSpecific {
                application_id: icon::DESKTOP_ENTRY.to_string(),
                ..Default::default()
            },
            ..iced::window::Settings::default()
        })
        .antialiasing(true)
        .default_font(colony_ui::ui_font());
    let hand = colony_ui::fonts::BYTES
        .into_iter()
        .fold(hand, |hand, font| hand.font(font));
    Ok(hand.run()?)
}

/// What the hand found when it opened.
#[cfg(target_os = "linux")]
struct Around {
    backdrop: Option<Veil>,
    surface: Surface,
    /// The window that had the keyboard.
    target: Option<Target>,
}

#[cfg(target_os = "linux")]
impl Around {
    /// With what ends when the user clicks beside the hand. `None` when the
    /// desktop does not answer.
    fn look() -> Option<(Self, Task<Message>)> {
        let Some(backdrop) = Backdrop::open().ok()? else {
            let around = Self {
                backdrop: None,
                surface: Surface::Window,
                // An ordinary window takes the keyboard from the one below.
                target: None,
            };
            return Some((around, Task::none()));
        };
        let clicks = backdrop.clicks;
        let beside =
            background::run(move || clicks.recv().ok()).and_then(|()| Task::done(Message::Leave));
        let around = Self {
            backdrop: Some(backdrop.veil),
            surface: Surface::Overlay(backdrop.screen),
            target: Target::now(),
        };
        Some((around, beside))
    }

    fn surface(&self) -> Surface {
        self.surface
    }

    fn can_paste(&self) -> bool {
        self.target.is_some()
    }

    fn show(
        &self,
        boot: impl Fn() -> (App, Task<Message>) + 'static,
        height: u32,
    ) -> Result<(), Box<dyn Error>> {
        match self.surface {
            Surface::Overlay(_) => Ok(overlay::run(boot, height)?),
            Surface::Window => window(boot),
        }
    }

    fn finish(self, ending: Ending, places: Option<&Places>) {
        drop(self.backdrop);
        if let Some(places) = places {
            // No daemon has to run for the files of another day to go.
            outbox::clean(places, false);
        }
        if let Some(places) = places.filter(|_| ending.deals)
            && let Err(refusal) = control::ask(places, Request::Next { plain: false })
        {
            tracing::warn!("the first card of the pile is not pasted: {refusal:?}");
            notification::show(wording::refusal(&refusal));
        }
        if let (Some(face), Some(target)) = (ending.paste, self.target)
            && let Err(error) = target.paste(&face)
        {
            tracing::warn!("nothing was pasted: {error:?}");
            notification::show(t("paste_failed").to_string());
        }
        if let Some(address) = ending.page
            && let Err(error) = hand_over::browse(&address)
        {
            tracing::warn!("the page is not opened: {error}");
            notification::show(t("open_failed").to_string());
        }
        // It can last as long as the other program.
        let gift = ending.gift.zip(places.cloned()).map(|(gift, places)| {
            thread::spawn(move || {
                if let Err(words) = gift.give(&places) {
                    notification::show(words);
                }
            })
        });
        // This line went with the window. The daemon does not give it back: it
        // cannot tell this from a program that takes its copy back. So the
        // program stays, without a window, until something else is copied.
        if let Some(text) = ending.copied
            && let Err(error) = clipboard::hold(text)
        {
            tracing::warn!("the line is not on the clipboard any more: {error}");
        }
        if let Some(gift) = gift {
            let _ = gift.join();
        }
    }
}

#[cfg(not(target_os = "linux"))]
struct Around;

#[cfg(not(target_os = "linux"))]
impl Around {
    fn look() -> Option<(Self, Task<Message>)> {
        Some((Self, Task::none()))
    }

    fn surface(&self) -> Surface {
        Surface::Window
    }

    fn can_paste(&self) -> bool {
        false
    }

    fn show(
        &self,
        boot: impl Fn() -> (App, Task<Message>) + 'static,
        _height: u32,
    ) -> Result<(), Box<dyn Error>> {
        window(boot)
    }

    /// Windows and macOS keep what was copied, and nothing is pasted there.
    fn finish(self, _: Ending, _: Option<&Places>) {}
}
