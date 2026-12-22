//! What Tachy does, without any window: follows the clipboard, keeps the
//! cards, gives them back.
//!
//! Nothing here knows of the window.

pub mod card;
pub mod files;
pub mod history;
pub mod picture;
pub mod places;
pub mod recognise;
pub mod search;
pub mod settings;

pub use card::{Card, CardId, Content, Face, Source};
pub use history::{History, StorageProblem};
pub use places::Places;
pub use settings::Settings;
