//! The first place of the hand when the last copy has no card: an outline that
//! says why, and nothing of what was copied.

use super::{App, Reading};
use crate::engine::control::{Became, NotKept, Refusal};
use crate::i18n::{t, t_with};
use crate::ui::faces::{Face, Leaf};
use crate::wording;

/// A copy arrives in a few milliseconds. Only one that takes longer than this
/// many seconds is worth a word.
const SLOW: i64 = 1;

const KEY: u64 = u64::MAX - 200;

impl App {
    /// `now` is in seconds since 1970. `None` when the last copy has its card,
    /// and when the cards of a search are shown.
    pub(super) fn absent(&self, now: i64) -> Option<Leaf<'static>> {
        if self.reading != Reading::Here || self.shows_steps() || !self.deck.typed().is_empty() {
            return None;
        }
        let say = |icon, title: &str, words: String, at: Option<i64>| {
            let age = at.map_or_else(String::new, |at| wording::age(now - at));
            Some(Leaf {
                key: KEY,
                number: None,
                pinned: None,
                face: Face::Absent {
                    icon,
                    title: t(title).to_string(),
                    words,
                },
                note: age.clone(),
                long_note: age,
                has_own_title: false,
                has_own_note: false,
                name: None,
                is_going: false,
                is_lifted: false,
                is_formatted: false,
            })
        };
        let status = match self.daemon.as_ref()? {
            Ok(status) => status,
            // On its way: the line at the top says it.
            Err(Refusal::NotRunning) if self.turn.is_some() => return None,
            Err(Refusal::NotRunning) if !self.not_offered => {
                let words = t("absent_stopped_words").to_string();
                return say('\u{f1e6}', "absent_stopped", words, None);
            }
            Err(_) => return None,
        };
        if self.is_left_behind {
            let words = t("absent_behind_words").to_string();
            return say('\u{f127}', "absent_behind", words, None);
        }

        if let Some(taken) = &status.taken_back {
            let words = t_with(
                "absent_taken_back_words",
                &[("left", &erased_in(taken.until, now))],
            );
            return say('\u{f0e2}', "absent_taken_back", words, None);
        }

        let last = status.last.as_ref()?;
        let reason = match &last.became {
            Became::Refused(reason) => reason,
            Became::Reading if now - last.at > SLOW => {
                let words = t("absent_reading_words").to_string();
                return say('\u{f252}', "absent_reading", words, Some(last.at));
            }
            Became::Reading | Became::Kept(_) => return None,
        };
        let (icon, title) = match reason {
            NotKept::Blank | NotKept::Emptied => return None,
            NotKept::Secret => ('\u{f023}', "absent_secret"),
            NotKept::Paused => ('\u{f04c}', "absent_paused"),
            NotKept::Skipped => ('\u{f051}', "absent_skipped"),
            NotKept::Deleted => ('\u{f1f8}', "absent_deleted"),
            NotKept::Listed(_) => ('\u{f05e}', "absent_listed"),
            NotKept::OtherKind => ('\u{f059}', "absent_other_kind"),
            NotKept::TooLarge(_) => ('\u{f5cd}', "absent_too_large"),
            NotKept::NoAnswer => ('\u{f252}', "absent_no_answer"),
            NotKept::Storage(_) => ('\u{f0a0}', "absent_storage"),
        };
        say(icon, title, wording::absent(reason), Some(last.at))
    }
}

/// The seconds that are left to bring a hidden card back.
pub(super) fn erased_in(until: i64, now: i64) -> String {
    (until - now).max(1).to_string()
}
