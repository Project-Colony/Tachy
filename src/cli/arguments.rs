//! What the command line asks for.

use super::BINARY;
use crate::engine::CardId;
use crate::i18n::{t, t_with};
use std::ffi::OsString;

#[derive(Debug, PartialEq)]
pub enum Command {
    /// `tachy` and `tachy toggle`.
    Window,
    Daemon,
    /// For this many seconds, or without an end.
    Pause(Option<u32>),
    Skip,
    Resume,
    Status {
        json: bool,
    },
    List {
        json: bool,
        content: bool,
    },
    Show(CardId),
    Take(CardId),
    Clear,
    Version,
    Help,
    Unknown(String),
    /// A command that is known, with something missing or wrong after it.
    Wrong(String),
}

pub fn parse(arguments: impl Iterator<Item = OsString>) -> Command {
    let mut words = arguments.map(|word| word.to_string_lossy().into_owned());
    let Some(name) = words.next() else {
        return Command::Window;
    };
    match name.as_str() {
        "-V" | "--version" => return Command::Version,
        "-h" | "--help" => return Command::Help,
        _ => {}
    }
    // Options stand anywhere after the command.
    let (options, mut words): (Vec<_>, Vec<_>) = words.partition(|word| word.starts_with("--"));
    let known: &[&str] = match name.as_str() {
        "status" => &["--json"],
        "list" => &["--json", "--content"],
        _ => &[],
    };
    if let Some(odd) = options.iter().find(|it| !known.contains(&it.as_str())) {
        return Command::Unknown(odd.clone());
    }
    words.reverse();
    let command = match command(&name, &mut words, &options) {
        Ok(command) => command,
        Err(words) => return Command::Wrong(words),
    };
    match (command, words.pop()) {
        (None, _) => Command::Unknown(name),
        (_, Some(extra)) => Command::Unknown(extra),
        (Some(command), None) => command,
    }
}

/// Takes what it needs from the end of `words`. `None` for a name that is not
/// one of a command.
fn command(
    name: &str,
    words: &mut Vec<String>,
    options: &[String],
) -> Result<Option<Command>, String> {
    let has = |option: &str| options.iter().any(|it| it == option);
    let card = |words: &mut Vec<String>| {
        needed(name, words.pop(), "argument_card", |word| word.parse().ok())
    };
    Ok(Some(match name {
        "toggle" => Command::Window,
        "daemon" => Command::Daemon,
        "pause" if words.is_empty() => Command::Pause(None),
        "pause" => {
            let time = needed(name, words.pop(), "argument_time", seconds)?;
            Command::Pause(Some(time))
        }
        "skip" => Command::Skip,
        "resume" => Command::Resume,
        "status" => Command::Status {
            json: has("--json"),
        },
        "list" => Command::List {
            json: has("--json"),
            content: has("--content"),
        },
        "show" => Command::Show(card(words)?),
        "take" => Command::Take(card(words)?),
        "clear" => Command::Clear,
        _ => return Ok(None),
    }))
}

/// Reads what a command cannot do without, or says what it is.
fn needed<T>(
    command: &str,
    word: Option<String>,
    what: &str,
    read: impl FnOnce(&str) -> Option<T>,
) -> Result<T, String> {
    let what = match what {
        "argument_card" => t_with(what, &[("bin", BINARY)]),
        _ => t(what).to_string(),
    };
    let Some(word) = word else {
        let missing = [("command", command), ("what", what.as_str())];
        return Err(t_with("argument_missing", &missing));
    };
    read(&word).ok_or_else(|| {
        let bad = [
            ("command", command),
            ("arg", word.as_str()),
            ("what", what.as_str()),
        ];
        t_with("argument_bad", &bad)
    })
}

/// Longer than this, a pause without an end says better what is wanted.
const LONGEST_PAUSE: u32 = 30 * 86_400;

/// "30s", "10m", "2h" or "1d", in seconds.
fn seconds(word: &str) -> Option<u32> {
    let unit = word.chars().next_back()?;
    let number: u32 = word.strip_suffix(unit)?.parse().ok()?;
    let unit = match unit {
        's' => 1,
        'm' => 60,
        'h' => 3600,
        'd' | 'j' => 86_400,
        _ => return None,
    };
    let seconds = number.checked_mul(unit)?;
    (1..=LONGEST_PAUSE).contains(&seconds).then_some(seconds)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::demo::{id, with_globals};

    fn parsed(line: &str) -> Command {
        parse(line.split(' ').filter(|it| !it.is_empty()).map(Into::into))
    }

    #[test]
    fn only_the_known_arguments_are_accepted() {
        for (line, command) in [
            ("", Command::Window),
            ("toggle", Command::Window),
            ("daemon", Command::Daemon),
            ("pause", Command::Pause(None)),
            ("pause 10m", Command::Pause(Some(600))),
            ("skip", Command::Skip),
            ("resume", Command::Resume),
            ("clear", Command::Clear),
            ("status", Command::Status { json: false }),
            ("status --json", Command::Status { json: true }),
            (
                "list --content --json",
                Command::List {
                    json: true,
                    content: true,
                },
            ),
            ("show 12", Command::Show(id(12))),
            ("take 12", Command::Take(id(12))),
            ("--version", Command::Version),
            ("-V", Command::Version),
            ("--help", Command::Help),
            ("-h", Command::Help),
            ("--nope", Command::Unknown("--nope".into())),
            ("clear now", Command::Unknown("now".into())),
            ("take 12 13", Command::Unknown("13".into())),
            ("clear --json", Command::Unknown("--json".into())),
            ("status --content", Command::Unknown("--content".into())),
        ] {
            assert_eq!(parsed(line), command, "{line}");
        }
        assert_eq!(
            parse([OsString::new()].into_iter()),
            Command::Unknown(String::new())
        );
    }

    #[test]
    fn what_is_missing_or_wrong_is_named() {
        with_globals(|| {
            for (line, words) in [
                ("take", "Il manque à take"),
                ("show x", "«\u{a0}x\u{a0}»"),
                ("pause soon", "«\u{a0}soon\u{a0}»"),
            ] {
                let Command::Wrong(said) = parsed(line) else {
                    panic!("{line} was accepted");
                };
                assert!(said.contains(words), "{said}");
            }
        });
    }

    #[test]
    fn a_time_has_a_unit_and_an_end() {
        assert_eq!(seconds("30s"), Some(30));
        assert_eq!(seconds("2h"), Some(7200));
        assert_eq!(seconds("30d"), Some(2_592_000));
        for odd in ["", "10", "m", "0m", "-5m", "31d", "99999999999h", "1é"] {
            assert_eq!(seconds(odd), None, "{odd}");
        }
    }
}
