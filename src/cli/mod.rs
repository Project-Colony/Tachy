//! The command line: `tachy daemon`, the short commands and the options.

mod arguments;
mod report;

#[cfg(target_os = "linux")]
use crate::engine::control::Emptied;
use crate::engine::control::{self, Forgot, Refusal, Request, Windows};
use crate::engine::places::Known;
use crate::engine::service::NO_NEW_TRY;
use crate::engine::{History, Places, Settings, StorageProblem, history, program};
use crate::i18n::{self, t, t_with};
use crate::preferences;
use crate::{NAME, wording};
use arguments::{Command, parse};
use report::Said;
use std::ffi::OsString;
use std::process::ExitCode;

/// The name of the program for a shell.
pub const BINARY: &str = env!("CARGO_PKG_NAME");

/// Exactly `<binary> X.Y.Z`: the release workflow smoke-tests it.
pub const VERSION_LINE: &str = concat!(env!("CARGO_PKG_NAME"), " ", env!("CARGO_PKG_VERSION"));

fn usage() -> String {
    t_with("usage", &[("bin", BINARY), ("name", NAME)])
}

/// What the arguments ask to see.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Window {
    Hand,
    /// What comes next in the pile.
    Tab,
}

/// Does what the arguments ask, unless they ask for a window.
pub fn answer(arguments: impl Iterator<Item = OsString>) -> Result<ExitCode, Window> {
    let command = parse(arguments);
    #[cfg(windows)]
    if command != Command::Window {
        attach_parent_console();
    }
    Ok(match command {
        Command::Window => return Err(Window::Hand),
        Command::Tab => return Err(Window::Tab),
        Command::Daemon => daemon(),
        Command::Pause { seconds, notify } => pause(seconds, notify),
        Command::Skip { notify } => ask(Request::Skip, "cli_skips", notify),
        Command::Resume { notify } => ask(Request::Resume, "cli_resumed", notify),
        Command::Take { card, plain } => {
            let request = if plain {
                Request::TakePlain(card)
            } else {
                Request::Take(card)
            };
            ask(request, "cli_taken", false)
        }
        Command::Status { json } => tell(|places| report::status(places, json)),
        Command::List { json, content } => tell(|places| report::list(places, json, content)),
        Command::Show(card) => tell(|places| report::show(places, card)),
        Command::Clear => clear(),
        Command::Collect { stop: true, notify } => deal(Request::EndPile, notify, |_| {
            t("cli_pile_ended").to_string()
        }),
        Command::Collect { notify, .. } => deal(Request::Collect, notify, |_| {
            t_with("cli_collects", &[("bin", BINARY)])
        }),
        Command::Next { plain, notify } => {
            if notify && let Ok(places) = Places::of_user() {
                // Only a shortcut asks for it.
                places.remember(Known::NextShortcut);
            }
            deal(Request::Next { plain }, notify, |status| {
                let is_pasted = status.windows == Some(Windows::Known);
                let done = t(if is_pasted { "cli_pasted" } else { "cli_next" });
                format!("{done} {}", wording::pile_left(status.pile.as_ref()))
            })
        }
        Command::Back { notify } => deal(Request::Back, notify, |status| {
            wording::pile_left(status.pile.as_ref())
        }),
        Command::Forget {
            seconds,
            with_pins,
            notify,
        } => {
            speak_the_chosen_language();
            say(forget(seconds, with_pins), notify)
        }
        Command::Version => {
            println!("{VERSION_LINE}");
            ExitCode::SUCCESS
        }
        Command::Help => {
            println!("{VERSION_LINE}\n\n{}", usage());
            ExitCode::SUCCESS
        }
        Command::Unknown(argument) => {
            eprintln!(
                "{}\n\n{}",
                t_with("unknown_argument", &[("arg", &argument)]),
                usage()
            );
            ExitCode::from(2)
        }
        Command::Wrong(words) => {
            eprintln!("{words}");
            ExitCode::from(2)
        }
    })
}

fn asked(request: Request) -> Result<control::Status, String> {
    speak_the_chosen_language();
    Places::of_user()
        .map_err(|_| Refusal::NotRunning)
        .and_then(|places| control::ask(&places, request))
        .map_err(|refusal| told(&refusal))
}

fn ask(request: Request, done: &str, notify: bool) -> ExitCode {
    say(asked(request).map(|_| t(done).to_string()), notify)
}

/// Something about the pile, which its tab shows: a notification tells only that
/// it failed.
fn deal(request: Request, notify: bool, done: impl FnOnce(&control::Status) -> String) -> ExitCode {
    let answer = asked(request).map(|status| done(&status));
    let failed = answer.is_err();
    say(answer, notify && failed)
}

fn pause(seconds: Option<u32>, notify: bool) -> ExitCode {
    let Some(seconds) = seconds else {
        return ask(Request::Pause, "cli_paused", notify);
    };
    let left = |_| {
        let left = wording::left(i64::from(seconds));
        t_with("cli_paused_for", &[("left", &left)])
    };
    say(asked(Request::PauseFor(seconds)).map(left), notify)
}

/// Writes what a report says, which can be the bytes of a picture.
fn tell(report: impl FnOnce(&Places) -> Result<Said, String>) -> ExitCode {
    speak_the_chosen_language();
    let said = places().and_then(|places| report(&places));
    match said.and_then(|said| {
        let written = said.write().map_err(|error| error.to_string());
        written.map(|()| said.is_well)
    }) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

/// Why the daemon did not do it, for someone in a terminal.
fn told(refusal: &Refusal) -> String {
    match (refusal, program::path()) {
        (Refusal::NotRunning, Ok(program)) => t_with(
            "cli_not_running",
            &[("name", NAME), ("program", &program.to_string_lossy())],
        ),
        _ => wording::refusal(refusal),
    }
}

fn places() -> Result<Places, String> {
    let missing = || StorageProblem::Other(t("no_data_folder").to_string());
    Places::of_user().map_err(|_| wording::storage(&missing()))
}

fn clear() -> ExitCode {
    speak_the_chosen_language();
    let cleared = places().and_then(|places| clear_history(&places));
    say(cleared.map(|()| t("cli_cleared").to_string()), false)
}

/// Works without the daemon too: the history is still on the disk then.
pub fn clear_history(places: &Places) -> Result<(), String> {
    match control::ask(places, Request::Clear) {
        #[cfg(target_os = "linux")]
        Err(Refusal::NotRunning) => {
            crate::engine::daemon::forget_without_daemon(places, None, false)
                .map(|_| ())
                .map_err(|stop| wording::stop(&stop))
        }
        Ok(_) => Ok(()),
        Err(refusal) => Err(told(&refusal)),
    }
}

fn forget(seconds: u32, with_pins: bool) -> Result<String, String> {
    let places = places()?;
    let since = history::now() - i64::from(seconds);
    let forgot = forget_since(&places, Some(since), with_pins)?;
    let mut words = wording::forgot(&forgot);
    let left = History::look(&places, |history| {
        let cards = history.cards()?.into_iter();
        Ok(cards
            .filter(|card| card.pinned && card.copied_at >= since)
            .count())
    });
    if let Ok(Some(left @ 1..)) = left {
        words.push('\n');
        words.push_str(&wording::cards("cli_forgot_not_pins", left));
    }
    Ok(words)
}

/// Erases what was copied since that time, or everything. It works without the
/// daemon too.
pub fn forget_since(
    places: &Places,
    since: Option<i64>,
    with_pins: bool,
) -> Result<Forgot, String> {
    match control::ask(places, Request::Forget { since, with_pins }) {
        #[cfg(target_os = "linux")]
        Err(Refusal::NotRunning) => {
            crate::engine::daemon::forget_without_daemon(places, since, with_pins)
                .map(|cards| Forgot {
                    cards,
                    clipboard: clipboard_without_daemon(),
                })
                .map_err(|stop| wording::stop(&stop))
        }
        Ok(status) => Ok(status.forgot.unwrap_or_default()),
        Err(refusal) => Err(told(&refusal)),
    }
}

/// Nobody knows how old its copy is, so it stays, and the user has to know.
#[cfg(target_os = "linux")]
fn clipboard_without_daemon() -> Emptied {
    match crate::engine::clipboard::offered() {
        Some(types) if !types.is_empty() => Emptied::StillThere,
        _ => Emptied::NotOfThatTime,
    }
}

/// `notify` is for a shortcut, which has no terminal.
fn say(result: Result<String, String>, notify: bool) -> ExitCode {
    #[cfg(target_os = "linux")]
    if notify {
        let (Ok(words) | Err(words)) = &result;
        crate::desktop::notification::show(words.clone());
    }
    #[cfg(not(target_os = "linux"))]
    let _ = notify;
    match result {
        Ok(words) => {
            println!("{words}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

pub fn speak_the_chosen_language() {
    if let Some(Ok(prefs)) = preferences::file_path().map(|path| preferences::load(&path)) {
        i18n::set_locale(prefs.language.locale());
    }
}

/// The history as the user set it up, read from the file of the preferences.
fn settings() -> Result<Settings, String> {
    preferences::file_path()
        .map_or(Ok(preferences::Prefs::default()), |path| {
            preferences::load(&path)
        })
        .map(|prefs| prefs.history)
}

#[cfg(target_os = "linux")]
fn daemon() -> ExitCode {
    use crate::{engine, logging};

    speak_the_chosen_language();
    let places = match places() {
        Ok(places) => places,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    logging::init(logging::Log::Daemon);
    let stop = engine::daemon::run(&places, Box::new(settings));
    tracing::info!("{stop:?}");
    let reason = wording::stop(&stop);
    tracing::error!("{}{reason}", logging::STOPPED);
    eprintln!("{reason}");
    if stop.is_worth_a_new_try() {
        ExitCode::FAILURE
    } else {
        ExitCode::from(NO_NEW_TRY)
    }
}

#[cfg(not(target_os = "linux"))]
fn daemon() -> ExitCode {
    let _ = settings;
    eprintln!("{}", wording::refusal(&Refusal::NotOnThisSystem));
    ExitCode::from(NO_NEW_TRY)
}

/// A windowed build starts with no console, so the text of `--version`,
/// `--help` or an error would show nowhere even when a terminal started it.
/// This borrows that terminal's console. Output redirected to a file or a pipe
/// still goes there. Not for a normal launch: a process attached to a console
/// ends with it.
#[cfg(windows)]
fn attach_parent_console() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
    }
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;

    // SAFETY: AttachConsole takes a process ID and touches nothing in this
    // process's memory. Its only failure, no console to attach to, is ignored
    // on purpose.
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}
