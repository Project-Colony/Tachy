//! Opens the hand, and does what is left once it is closed.

use crate::app::{App, Ending, Message, Setup, SharedEnding, Surface};
use crate::desktop::alone::{self, Claim};
use crate::engine::Places;
use crate::i18n::t;
use crate::{NAME, background, cli, logging};
#[cfg(target_os = "linux")]
use crate::{
    desktop::backdrop::{Backdrop, Veil},
    desktop::{notification, overlay},
    engine::{clipboard, paste::Target},
};
use iced::{Size, Task};
use std::cell::RefCell;
use std::error::Error;
use std::process::ExitCode;
use std::sync::PoisonError;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

/// `tachy` and `tachy toggle`: opens the hand, or closes the one that is open.
pub fn hand() -> ExitCode {
    let places = Places::of_user().ok();
    let claim = places.as_ref().map_or(Ok(Claim::Alone(None)), alone::claim);
    let place = match claim {
        Ok(Claim::Alone(place)) => place,
        Ok(Claim::Closed) => return ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{} ({error})", t("hand_no_answer"));
            return ExitCode::FAILURE;
        }
    };
    // After the claim: the log belongs to the hand that is open.
    logging::init(logging::Log::Window);
    tracing::info!("{}", cli::VERSION_LINE);

    let (around, beside) = Around::look();
    let ending = SharedEnding::default();
    let (app, tasks) = App::boot(Setup {
        places,
        surface: around.surface(),
        can_paste: around.can_paste(),
        ending: ending.clone(),
    });
    let height = app.height();
    let tasks = Task::batch([tasks, close_when_asked(place), beside]);
    // iced asks for the first state through a function that it could call again.
    let first = RefCell::new(Some((app, tasks)));
    let boot = move || first.take().expect("the hand opens once");

    let shown = around.show(boot, height);
    if let Err(error) = shown {
        tracing::error!("cannot open the hand: {error}");
        return ExitCode::FAILURE;
    }
    let ending = std::mem::take(&mut *ending.lock().unwrap_or_else(PoisonError::into_inner));
    around.finish(ending);
    ExitCode::SUCCESS
}

/// The next `tachy toggle` closes this hand. One that does not react any more is
/// ended: it would keep the keyboard for itself.
fn close_when_asked(place: Option<alone::Place>) -> Task<Message> {
    static HEARD: AtomicBool = AtomicBool::new(false);
    let Some(place) = place else {
        return Task::none();
    };
    background::run(move || {
        place.wait();
        thread::spawn(|| {
            thread::sleep(Duration::from_secs(2));
            if !HEARD.load(Ordering::Relaxed) {
                tracing::error!("the hand does not react, it is ended");
                std::process::exit(1);
            }
        });
    })
    .map(|()| {
        HEARD.store(true, Ordering::Relaxed);
        Message::Leave
    })
}

/// The hand in an ordinary window, on a desktop that has no place over the
/// others.
fn window(boot: impl Fn() -> (App, Task<Message>) + 'static) -> Result<(), Box<dyn Error>> {
    let hand = iced::application(boot, App::update, App::view)
        .title(NAME)
        .theme(App::theme)
        .style(|app: &App, theme| app.style(theme))
        .subscription(App::subscription)
        .window(iced::window::Settings {
            size: Size::new(1160.0, 330.0),
            min_size: Some(Size::new(380.0, 260.0)),
            #[cfg(target_os = "linux")]
            platform_specific: iced::window::settings::PlatformSpecific {
                application_id: cli::BINARY.to_string(),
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
    /// With what ends when the user clicks beside the hand.
    fn look() -> (Self, Task<Message>) {
        let Some(backdrop) = Backdrop::open() else {
            let around = Self {
                backdrop: None,
                surface: Surface::Window,
                // An ordinary window takes the keyboard from the one below.
                target: None,
            };
            return (around, Task::none());
        };
        let clicks = backdrop.clicks;
        let beside =
            background::run(move || clicks.recv().ok()).and_then(|()| Task::done(Message::Leave));
        let around = Self {
            backdrop: Some(backdrop.veil),
            surface: Surface::Overlay(backdrop.screen),
            target: Target::now(),
        };
        (around, beside)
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

    fn finish(self, ending: Ending) {
        drop(self.backdrop);
        if let (Some(face), Some(target)) = (ending.paste, self.target)
            && let Err(error) = target.paste(&face)
        {
            tracing::warn!("nothing was pasted: {error:?}");
            notification::show(t("paste_failed"));
        }
        // Nobody else keeps this line, so the program stays, without a window,
        // until something else is copied.
        if let Some(text) = ending.copied
            && let Err(error) = clipboard::hold(text)
        {
            tracing::warn!("the line is not on the clipboard any more: {error}");
        }
    }
}

#[cfg(not(target_os = "linux"))]
struct Around;

#[cfg(not(target_os = "linux"))]
impl Around {
    fn look() -> (Self, Task<Message>) {
        (Self, Task::none())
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
    fn finish(self, _: Ending) {}
}
