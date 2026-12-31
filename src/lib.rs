//! Tachy: a clipboard history.
//!
//! [`engine`] does the work and knows nothing of the window. [`cli`] is `tachy
//! daemon` and the short commands. [`app`] is the hand of cards, [`screens`]
//! draws it with the parts of [`ui`], and [`desktop`] puts it over the windows.

pub mod app;
pub mod background;
pub mod cli;
pub mod desktop;
pub mod engine;
pub mod i18n;
pub mod icon;
pub mod logging;
pub mod open;
pub mod preferences;
pub mod screens;
pub mod tab;
pub mod ui;
pub mod wording;

/// The program's name: a proper noun, the same in every language, and the
/// folder its files live in.
pub const NAME: &str = "Tachy";
