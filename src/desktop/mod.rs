//! What the hand needs of the desktop around it: a place over the other
//! windows, one hand at a time, a notification, the other programs, the lines of
//! its configuration.

pub mod alone;
pub mod shortcuts;

#[cfg(target_os = "linux")]
pub mod backdrop;
#[cfg(target_os = "linux")]
pub mod file_manager;
#[cfg(target_os = "linux")]
pub mod hand_over;
#[cfg(target_os = "linux")]
pub mod notification;
#[cfg(target_os = "linux")]
pub mod overlay;

/// There are no cards to give elsewhere.
#[cfg(not(target_os = "linux"))]
pub mod hand_over {
    #[derive(Debug, Clone)]
    pub enum Gift {}
}
