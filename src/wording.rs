//! What the engine says, in the language of the user: what happened, and what
//! to do about it.

use crate::NAME;
use crate::engine::StorageProblem;
use crate::engine::control::Refusal;
use crate::i18n::{t, t_with};

/// Why something that was asked for is not done.
pub fn refusal(refusal: &Refusal) -> String {
    let key = match refusal {
        Refusal::NotRunning => "refusal_not_running",
        Refusal::NoAnswer => "refusal_no_answer",
        Refusal::NoCard => "refusal_no_card",
        Refusal::NotOnThisSystem => "refusal_not_on_this_system",
        Refusal::Storage(problem) => return storage(problem),
    };
    t_with(key, &[("name", NAME)])
}

pub fn storage(problem: &StorageProblem) -> String {
    match problem {
        StorageProblem::DiskFull => t("storage_disk_full").to_string(),
        StorageProblem::ReadOnly => t_with("storage_read_only", &[("name", NAME)]),
        StorageProblem::TooRecent => t_with("storage_too_recent", &[("name", NAME)]),
        StorageProblem::Other(detail) => t_with("storage_other", &[("detail", detail)]),
    }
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
        Stop::Storage(problem) => return storage(problem),
        Stop::Session(error) => {
            return t_with("stop_session", &[("detail", &error.to_string())]);
        }
    };
    t_with(key, &[("name", NAME)])
}
