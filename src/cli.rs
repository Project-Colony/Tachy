//! The command line.

use crate::NAME;
use crate::i18n::t_with;
use std::ffi::OsString;
use std::process::ExitCode;

/// What the command line asks for.
#[derive(Debug, PartialEq)]
enum Command {
    Window,
    Version,
    Help,
    Unknown(String),
}

fn parse(mut arguments: impl Iterator<Item = OsString>) -> Command {
    let Some(first) = arguments.next() else {
        return Command::Window;
    };
    match first.to_str() {
        Some("-V" | "--version") => Command::Version,
        Some("-h" | "--help") => Command::Help,
        _ => Command::Unknown(first.to_string_lossy().into_owned()),
    }
}

/// Exactly `<binary> X.Y.Z`: the release workflow smoke-tests it.
pub const VERSION_LINE: &str = concat!(env!("CARGO_PKG_NAME"), " ", env!("CARGO_PKG_VERSION"));

fn usage() -> String {
    t_with("usage", &[("bin", env!("CARGO_PKG_NAME")), ("name", NAME)])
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
        assert_eq!(parsed(&["--version"]), Command::Version);
        assert_eq!(parsed(&["-V"]), Command::Version);
        assert_eq!(parsed(&["--help"]), Command::Help);
        assert_eq!(parsed(&["-h"]), Command::Help);
        assert_eq!(parsed(&["--nope"]), Command::Unknown("--nope".into()));
        assert_eq!(parsed(&[""]), Command::Unknown(String::new()));
    }
}
