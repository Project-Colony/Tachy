//! Tachy: a clipboard history.
//!
//! [`engine`] does the work and knows nothing of the window. [`cli`] is the command line, [`app`] the window.

pub mod app;
pub mod cli;
pub mod engine;
pub mod i18n;
pub mod logging;
pub mod preferences;

/// The program's name: a proper noun, the same in every language, and the
/// folder its files live in.
pub const NAME: &str = "Tachy";
