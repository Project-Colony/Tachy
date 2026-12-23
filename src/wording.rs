//! What the engine says, in the language of the user: what happened, and what
//! to do about it.

use crate::NAME;
use crate::engine::StorageProblem;
use crate::engine::control::{Emptied, Forgot, NotKept, PileNow, Refusal};
use crate::engine::history::{MOST_PINNED_BYTES, MOST_PINS};
use crate::i18n::{Locale, locale, t, t_with};
use std::io;

/// Why something that was asked for is not done.
pub fn refusal(refusal: &Refusal) -> String {
    let key = match refusal {
        Refusal::NotRunning => "refusal_not_running",
        Refusal::NoAnswer => "refusal_no_answer",
        Refusal::NoCard => "refusal_no_card",
        Refusal::Paused => "refusal_paused",
        Refusal::NothingToUndo => "refusal_nothing_to_undo",
        Refusal::NoPile => "refusal_no_pile",
        Refusal::PileComing => "refusal_pile_coming",
        Refusal::PileAtStart => "refusal_pile_at_start",
        Refusal::NoWindow => "refusal_no_window",
        Refusal::NotOnThisSystem => "refusal_not_on_this_system",
        Refusal::Storage(problem) => return storage(problem),
        Refusal::TooLarge(limit) => {
            return t_with("refusal_too_large", &[("limit", &size(*limit))]);
        }
        Refusal::OtherVersion(version) => return other_version(version),
    };
    t_with(key, &[("name", NAME)])
}

/// The daemon of an older version runs until it starts again.
pub fn other_version(version: &str) -> String {
    // The only version that does not say its own.
    let version = if version.is_empty() { "0.1.0" } else { version };
    let current = env!("CARGO_PKG_VERSION");
    let versions = [("version", version), ("current", current)];
    t_with("status_other_version", &versions)
}

pub fn storage(problem: &StorageProblem) -> String {
    match problem {
        StorageProblem::DiskFull => t("storage_disk_full").to_string(),
        StorageProblem::MemoryFull => t("storage_memory_full").to_string(),
        StorageProblem::ReadOnly => t_with("storage_read_only", &[("name", NAME)]),
        StorageProblem::TooRecent => t_with("storage_too_recent", &[("name", NAME)]),
        StorageProblem::Lost => t_with("storage_lost", &[("name", NAME)]),
        StorageProblem::PinsFull => t_with(
            "storage_pins_full",
            &[
                ("count", &MOST_PINS.to_string()),
                ("size", &size(MOST_PINNED_BYTES)),
            ],
        ),
        StorageProblem::Other(detail) => t_with("storage_other", &[("detail", detail)]),
    }
}

/// Why a file is not written. It goes on a sentence that says which one.
pub fn unwritten(error: &io::Error) -> String {
    use io::ErrorKind as Kind;
    let key = match error.kind() {
        Kind::StorageFull | Kind::QuotaExceeded => "unwritten_disk_full",
        Kind::PermissionDenied => "unwritten_not_allowed",
        Kind::ReadOnlyFilesystem => "unwritten_read_only",
        Kind::NotFound | Kind::NotADirectory => "unwritten_no_folder",
        _ => return t_with("unwritten_other", &[("detail", &error.to_string())]),
    };
    t(key).to_string()
}

/// Why a picture gives no text.
#[cfg(target_os = "linux")]
pub fn unread(reason: &crate::engine::reader::Unread) -> String {
    use crate::engine::reader::Unread;
    let key = match reason {
        Unread::NoLanguage => "unread_no_language",
        Unread::NoText => "unread_no_text",
        Unread::NoPicture => "unread_no_picture",
        Unread::TooLong => "unread_too_long",
        Unread::Stopped => "unread_stopped",
        Unread::Failed(detail) => return t_with("unread_failed", &[("detail", detail)]),
    };
    t(key).to_string()
}

/// Why `tachy daemon` stopped.
#[cfg(target_os = "linux")]
pub fn stop(stop: &crate::engine::daemon::Stop) -> String {
    use crate::engine::daemon::Stop;
    let key = match stop {
        Stop::AlreadyRunning => "stop_already_running",
        Stop::NotOffered => "stop_not_offered",
        Stop::NoDesktop => "stop_no_desktop",
        Stop::DesktopGone(_) => "stop_desktop_gone",
        Stop::NoSession => "stop_no_session",
        Stop::Storage(problem) => return storage(problem),
        Stop::Session(error) => {
            return t_with("stop_session", &[("detail", &error.to_string())]);
        }
    };
    t_with(key, &[("name", NAME)])
}

/// Why the last copy has no card. `None` when there is nothing to tell: an
/// empty copy is how a program forgets what it had copied.
pub fn not_kept(reason: &NotKept) -> Option<String> {
    let key = match reason {
        NotKept::Blank | NotKept::Emptied => return None,
        NotKept::Storage(problem) => return Some(storage(problem)),
        NotKept::TooLarge(limit) => {
            return Some(t_with("not_kept_too_large", &[("limit", &size(*limit))]));
        }
        NotKept::Listed(Some(name)) => {
            return Some(t_with("not_kept_listed", &[("program", name)]));
        }
        NotKept::Listed(None) => "not_kept_unknown_program",
        NotKept::Secret => "not_kept_secret",
        NotKept::Paused => "not_kept_paused",
        NotKept::Skipped => "not_kept_skipped",
        NotKept::Deleted => "not_kept_deleted",
        NotKept::OtherKind => "not_kept_other_kind",
        NotKept::NoAnswer => "not_kept_no_answer",
    };
    Some(t(key).to_string())
}

/// The same in the few words that the first place of the hand has room for,
/// under a title.
pub fn absent(reason: &NotKept) -> String {
    let key = match reason {
        NotKept::Blank | NotKept::Emptied => return String::new(),
        NotKept::Storage(problem) => return storage(problem),
        NotKept::TooLarge(limit) => {
            return t_with("absent_too_large_words", &[("limit", &size(*limit))]);
        }
        NotKept::Listed(Some(name)) => {
            return t_with("absent_listed_words", &[("program", name)]);
        }
        NotKept::Listed(None) => "absent_unknown_program_words",
        NotKept::Secret => "absent_secret_words",
        NotKept::Paused => "absent_paused_words",
        NotKept::Skipped => "absent_skipped_words",
        NotKept::Deleted => "absent_deleted_words",
        NotKept::OtherKind => "absent_other_kind_words",
        NotKept::NoAnswer => "absent_no_answer_words",
    };
    t(key).to_string()
}

/// How long a pause still lasts, rounded up so that it never says zero.
pub fn left(seconds: i64) -> String {
    let minutes = seconds.max(1).cast_unsigned().div_ceil(60);
    let (hours, minutes) = (minutes / 60, minutes % 60);
    let count = |key: &str, count: u64| t_with(key, &[("count", &count.to_string())]);
    match (hours, minutes) {
        (0, minutes) => count("age_minutes", minutes),
        (hours, 0) => count("age_hours", hours),
        (hours, minutes) => format!("{} {minutes:02}", count("age_hours", hours)),
    }
}

/// "1 day" or "12 hours".
pub fn duration(hours: u32) -> String {
    let (key, count) = if hours.is_multiple_of(24) {
        ("duration_days", hours / 24)
    } else {
        ("duration_hours", hours)
    };
    if count == 1 {
        t(&format!("{key}_one")).to_string()
    } else {
        t_with(key, &[("count", &count.to_string())])
    }
}

/// What is gone for good, and whether the clipboard is empty too.
pub fn forgot(forgot: &Forgot) -> String {
    let mut words = match forgot.cards {
        0 => t("forgot_nothing").to_string(),
        count => cards("forgot", count),
    };
    let clipboard = match forgot.clipboard {
        Emptied::Yes => "forgot_clipboard",
        Emptied::StillThere => "forgot_not_clipboard",
        Emptied::NotOfThatTime => return words,
    };
    words.push(' ');
    words.push_str(t(clipboard));
    words
}

/// "1 card" or "12 cards", in a sentence of its own.
pub fn cards(key: &str, cards: usize) -> String {
    if cards == 1 {
        t(&format!("{key}_one")).to_string()
    } else {
        t_with(key, &[("count", &cards.to_string())])
    }
}

/// How much of the pile is left to paste.
pub fn pile_left(pile: Option<&PileNow>) -> String {
    match pile.map_or(0, |pile| pile.left) {
        0 => t("pile_over").to_string(),
        left => cards("pile_left", left),
    }
}

/// How long ago, as short as a card needs it.
pub fn age(seconds: i64) -> String {
    let (key, count) = match seconds {
        ..60 => return t("age_now").to_string(),
        60..3600 => ("age_minutes", seconds / 60),
        3600..86_400 => ("age_hours", seconds / 3600),
        _ => ("age_days", seconds / 86_400),
    };
    t_with(key, &[("count", &count.to_string())])
}

/// A number of bytes, "3.4 MB" or "3,4 Mo".
pub fn size(bytes: u64) -> String {
    let (unit, key) = match bytes {
        ..1_000 => (1, "size_bytes"),
        1_000..1_000_000 => (1_000, "size_kilobytes"),
        1_000_000..1_000_000_000 => (1_000_000, "size_megabytes"),
        _ => (1_000_000_000, "size_gigabytes"),
    };
    // One decimal under ten, and none for a round number.
    let tenths = (bytes * 10 + unit / 2) / unit;
    let number = if unit == 1 || tenths >= 100 || tenths.is_multiple_of(10) {
        (tenths / 10).to_string()
    } else {
        let mark = match locale() {
            Locale::En => '.',
            Locale::Fr => ',',
        };
        format!("{}{mark}{}", tenths / 10, tenths % 10)
    };
    t_with(key, &[("number", &number)])
}

/// A number with a space or a comma between the thousands.
pub fn number(number: usize) -> String {
    let digits = number.to_string();
    let separator = match locale() {
        Locale::Fr => '\u{202f}',
        Locale::En => ',',
    };
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3 * 3);
    for (place, digit) in digits.chars().enumerate() {
        if place > 0 && (digits.len() - place).is_multiple_of(3) {
            grouped.push(separator);
        }
        grouped.push(digit);
    }
    grouped
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::demo::with_globals;
    use crate::i18n::set_locale;

    #[test]
    fn a_file_that_is_not_written_has_a_reason_that_can_be_read() {
        with_globals(|| {
            use io::ErrorKind as Kind;
            for (kind, reason) in [
                (Kind::StorageFull, "le disque est plein."),
                (Kind::QuotaExceeded, "le disque est plein."),
                (
                    Kind::PermissionDenied,
                    "vous n’avez pas le droit d’écrire dans son dossier.",
                ),
                (Kind::ReadOnlyFilesystem, "le disque est en lecture seule."),
                (Kind::NotFound, "son dossier est introuvable."),
                (Kind::NotADirectory, "son dossier est introuvable."),
            ] {
                assert_eq!(unwritten(&kind.into()), reason);
            }
            assert!(unwritten(&io::Error::other("a reason")).contains("a reason"));
        });
    }

    #[test]
    fn ages_and_sizes_are_short_and_in_the_language_of_the_user() {
        with_globals(|| {
            let ages = [0, 59, 60, 3599, 3600, 86_399, 86_400, 900_000];
            assert_eq!(
                ages.map(age),
                [
                    "à l’instant",
                    "à l’instant",
                    "1 min",
                    "59 min",
                    "1 h",
                    "23 h",
                    "1 j",
                    "10 j"
                ]
            );
            // The clock went back.
            assert_eq!(age(-5), "à l’instant");
            assert_eq!(
                [-3, 1, 60, 61, 3599, 3600, 3660, 86_400].map(left),
                [
                    "1 min", "1 min", "1 min", "2 min", "1 h", "1 h", "1 h 01", "24 h"
                ]
            );
            let sizes = [0, 999, 1_000, 3_440_000, 20_000_000, 1_500_000_000];
            assert_eq!(
                sizes.map(|bytes| size(bytes).replace('\u{a0}', " ")),
                [
                    "0 octets",
                    "999 octets",
                    "1 ko",
                    "3,4 Mo",
                    "20 Mo",
                    "1,5 Go"
                ]
            );
            set_locale(Locale::En);
            assert_eq!(size(3_440_000), "3.4 MB");
            assert_eq!(age(180), "3 min");
        });
    }
}
