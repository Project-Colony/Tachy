//! The command line: `tachy daemon`, the short commands and the options.

use crate::engine::control::{self, Refusal, Request};
use crate::engine::service::NO_NEW_TRY;
use crate::engine::{Places, Settings, StorageProblem, program};
use crate::i18n::{self, t, t_with};
use crate::preferences;
use crate::{NAME, wording};
use std::ffi::OsString;
use std::process::ExitCode;

/// What the command line asks for.
#[derive(Debug, PartialEq)]
enum Command {
    /// `tachy` and `tachy toggle`.
    Window,
    Daemon,
    Pause,
    Resume,
    Clear,
    Version,
    Help,
    Unknown(String),
}

fn parse(mut arguments: impl Iterator<Item = OsString>) -> Command {
    let Some(first) = arguments.next() else {
        return Command::Window;
    };
    let command = match first.to_str() {
        Some("toggle") => Command::Window,
        Some("daemon") => Command::Daemon,
        Some("pause") => Command::Pause,
        Some("resume") => Command::Resume,
        Some("clear") => Command::Clear,
        Some("-V" | "--version") => return Command::Version,
        Some("-h" | "--help") => return Command::Help,
        _ => return Command::Unknown(first.to_string_lossy().into_owned()),
    };
    match arguments.next() {
        Some(extra) => Command::Unknown(extra.to_string_lossy().into_owned()),
        None => command,
    }
}

/// The name of the program for a shell.
pub const BINARY: &str = env!("CARGO_PKG_NAME");

/// Exactly `<binary> X.Y.Z`: the release workflow smoke-tests it.
pub const VERSION_LINE: &str = concat!(env!("CARGO_PKG_NAME"), " ", env!("CARGO_PKG_VERSION"));

fn usage() -> String {
    t_with("usage", &[("bin", BINARY), ("name", NAME)])
}

/// Does what the arguments ask. `None` when they ask for the window.
pub fn answer(arguments: impl Iterator<Item = OsString>) -> Option<ExitCode> {
    let command = parse(arguments);
    #[cfg(windows)]
    if command != Command::Window {
        attach_parent_console();
    }
    Some(match command {
        Command::Window => return None,
        Command::Daemon => daemon(),
        Command::Pause => ask(Request::Pause, "cli_paused"),
        Command::Resume => ask(Request::Resume, "cli_resumed"),
        Command::Clear => clear(),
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
    })
}

fn ask(request: Request, done: &str) -> ExitCode {
    speak_the_chosen_language();
    let answer = Places::of_user()
        .map_err(|_| Refusal::NotRunning)
        .and_then(|places| control::ask(&places, request));
    say(answer.map_err(|refusal| told(&refusal)), done)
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
    say(cleared, "cli_cleared")
}

/// Works without the daemon too: the history is still on the disk then.
pub fn clear_history(places: &Places) -> Result<(), String> {
    match control::ask(places, Request::Clear) {
        #[cfg(target_os = "linux")]
        Err(Refusal::NotRunning) => {
            crate::engine::daemon::clear_without_daemon(places).map_err(|stop| wording::stop(&stop))
        }
        Ok(_) => Ok(()),
        Err(refusal) => Err(told(&refusal)),
    }
}

fn say<T>(result: Result<T, String>, done: &str) -> ExitCode {
    match result {
        Ok(_) => {
            println!("{}", t(done));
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

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(arguments: &[&str]) -> Command {
        parse(arguments.iter().map(OsString::from))
    }

    #[test]
    fn only_the_known_arguments_are_accepted() {
        assert_eq!(parsed(&[]), Command::Window);
        assert_eq!(parsed(&["toggle"]), Command::Window);
        assert_eq!(parsed(&["daemon"]), Command::Daemon);
        assert_eq!(parsed(&["pause"]), Command::Pause);
        assert_eq!(parsed(&["resume"]), Command::Resume);
        assert_eq!(parsed(&["clear"]), Command::Clear);
        assert_eq!(parsed(&["--version"]), Command::Version);
        assert_eq!(parsed(&["-V"]), Command::Version);
        assert_eq!(parsed(&["--help"]), Command::Help);
        assert_eq!(parsed(&["-h"]), Command::Help);
        assert_eq!(parsed(&["--nope"]), Command::Unknown("--nope".into()));
        assert_eq!(parsed(&["clear", "now"]), Command::Unknown("now".into()));
        assert_eq!(parsed(&[""]), Command::Unknown(String::new()));
    }
}
