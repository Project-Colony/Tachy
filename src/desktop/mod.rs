//! What the hand needs of the desktop around it: a place over the other
//! windows, one hand at a time, a notification, the browser, the lines of its
//! configuration.

pub mod alone;
pub mod shortcuts;

#[cfg(target_os = "linux")]
pub mod backdrop;
#[cfg(target_os = "linux")]
pub mod browser;
#[cfg(target_os = "linux")]
pub mod notification;
#[cfg(target_os = "linux")]
pub mod overlay;
