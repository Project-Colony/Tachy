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
    Pause {
        /// `None` without an end.
        seconds: Option<u32>,
        notify: bool,
    },
    Skip {
        notify: bool,
    },
    Resume {
        notify: bool,
    },
    Status {
        json: bool,
    },
    List {
        json: bool,
        content: bool,
    },
    Show(CardId),
    Take {
        card: CardId,
        plain: bool,
    },
    Clear,
    Collect {
        /// Ends the pile instead.
        stop: bool,
        notify: bool,
    },
    Next {
        plain: bool,
        notify: bool,
    },
    Back {
        notify: bool,
    },
    /// Shows the pile. The daemon starts it.
    Tab,
    Forget {
        seconds: u32,
        with_pins: bool,
        notify: bool,
    },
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
        "pause" | "skip" | "resume" | "back" => &["--notify"],
        "next" => &["--plain", "--notify"],
        "collect" => &["--stop", "--notify"],
        "forget" => &["--pins", "--notify"],
        "take" => &["--plain"],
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
        "pause" => Command::Pause {
            seconds: match words.pop() {
                None => None,
                time => Some(needed(name, time, "argument_time", seconds)?),
            },
            notify: has("--notify"),
        },
        "skip" => Command::Skip {
            notify: has("--notify"),
        },
        "resume" => Command::Resume {
            notify: has("--notify"),
        },
        "status" => Command::Status {
            json: has("--json"),
        },
        "list" => Command::List {
            json: has("--json"),
            content: has("--content"),
        },
        "show" => Command::Show(card(words)?),
        "take" => Command::Take {
            card: card(words)?,
            plain: has("--plain"),
        },
        "clear" => Command::Clear,
        "collect" => Command::Collect {
            stop: has("--stop"),
            notify: has("--notify"),
        },
        "next" => Command::Next {
            plain: has("--plain"),
            notify: has("--notify"),
        },
        "back" => Command::Back {
            notify: has("--notify"),
        },
        "tab" => Command::Tab,
        "forget" => Command::Forget {
            seconds: needed(name, words.pop(), "argument_time", seconds)?,
            with_pins: has("--pins"),
            notify: has("--notify"),
        },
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

/// Longer than this, a pause without an end says better what is wanted. No card
/// that is not pinned is older.
const LONGEST: u32 = 30 * 86_400;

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
    (1..=LONGEST).contains(&seconds).then_some(seconds)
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
        let pause = |seconds, notify| Command::Pause { seconds, notify };
        let collect = |stop, notify| Command::Collect { stop, notify };
        let next = |plain, notify| Command::Next { plain, notify };
        let take = |card, plain| Command::Take {
            card: id(card),
            plain,
        };
        let forget = |seconds, with_pins, notify| Command::Forget {
            seconds,
            with_pins,
            notify,
        };
        for (line, command) in [
            ("", Command::Window),
            ("toggle", Command::Window),
            ("daemon", Command::Daemon),
            ("pause", pause(None, false)),
            ("pause 10m", pause(Some(600), false)),
            ("pause 10m --notify", pause(Some(600), true)),
            ("skip", Command::Skip { notify: false }),
            ("skip --notify", Command::Skip { notify: true }),
            ("resume", Command::Resume { notify: false }),
            ("clear", Command::Clear),
            ("collect", collect(false, false)),
            ("collect --stop", collect(true, false)),
            ("collect --notify", collect(false, true)),
            ("next --notify", next(false, true)),
            ("next --plain", next(true, false)),
            ("back --plain", Command::Unknown("--plain".into())),
            ("back", Command::Back { notify: false }),
            ("next 2", Command::Unknown("2".into())),
            ("forget 15m", forget(900, false, false)),
            ("forget --notify 2h --pins", forget(7200, true, true)),
            ("clear --pins", Command::Unknown("--pins".into())),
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
            ("take 12", take(12, false)),
            ("take --plain 12", take(12, true)),
            ("show 12 --plain", Command::Unknown("--plain".into())),
            ("--version", Command::Version),
            ("-V", Command::Version),
            ("--help", Command::Help),
            ("-h", Command::Help),
            ("--nope", Command::Unknown("--nope".into())),
            ("clear now", Command::Unknown("now".into())),
            ("take 12 13", Command::Unknown("13".into())),
            ("clear --json", Command::Unknown("--json".into())),
            ("clear --notify", Command::Unknown("--notify".into())),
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
                ("forget", "Il manque à forget"),
                ("forget all", "«\u{a0}all\u{a0}»"),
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
