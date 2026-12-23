//! What Tachy does, without any window: follows the clipboard, keeps the
//! cards, gives them back.
//!
//! `tachy daemon` ([`daemon`]) is the only one that writes to the databases
//! and to the clipboard. The interface reads the cards through [`History`] and
//! asks the daemon for everything else through [`control::ask`].

pub mod card;
pub mod change;
pub mod control;
pub mod files;
pub mod history;
pub mod notation;
pub mod openings;
pub mod page;
pub mod picture;
pub mod places;
pub mod program;
pub mod programs;
pub mod recognise;
pub mod save;
pub mod search;
pub mod service;
pub mod settings;
pub mod tools;

#[cfg(target_os = "linux")]
pub mod clipboard;
#[cfg(target_os = "linux")]
pub mod daemon;
#[cfg(target_os = "linux")]
pub mod helper;
#[cfg(target_os = "linux")]
mod hyprland;
#[cfg(target_os = "linux")]
mod left_out;
#[cfg(target_os = "linux")]
pub mod lock;
#[cfg(target_os = "linux")]
mod origin;
#[cfg(target_os = "linux")]
pub mod outbox;
#[cfg(target_os = "linux")]
pub mod paste;
#[cfg(target_os = "linux")]
mod pause;
#[cfg(target_os = "linux")]
mod pile;
#[cfg(target_os = "linux")]
pub mod reader;
#[cfg(target_os = "linux")]
pub mod registry;

pub use card::{Card, CardId, Content, Face, Source};
pub use history::{History, StorageProblem};
pub use places::Places;
pub use settings::Settings;
