//! Pastes a card by itself, on Hyprland only: it can press a shortcut in a
//! window. Elsewhere the card stays on the clipboard for the user to paste.

use super::card::Face;
use super::hyprland::{self, Window};

/// Their Ctrl+V does something else, and Ctrl+Shift+V pastes.
const TERMINALS: [&str; 9] = [
    "com.mitchellh.ghostty",
    "kitty",
    "foot",
    "footclient",
    "Alacritty",
    "org.kde.konsole",
    "org.wezfurlong.wezterm",
    "org.gnome.Ptyxis",
    "org.gnome.Console",
];

/// The window that will get the card: the one that had the keyboard when the
/// hand was opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target(Window);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PasteError {
    /// Another window has the keyboard now, or the window is closed. Nothing
    /// was pasted there.
    WindowChanged,
    Refused(String),
}

impl Target {
    /// `None` when Tachy cannot paste by itself on this desktop.
    pub fn now() -> Option<Self> {
        hyprland::active_window().map(Self)
    }

    /// The same for whoever has to paste: an error on Hyprland when no window has
    /// the keyboard, or when it does not say which one.
    pub fn that_has_the_keyboard() -> Result<Option<Self>, PasteError> {
        match hyprland::ask_for_active_window() {
            Ok(Some(window)) => Ok(Some(Self(window))),
            Err(_) if !hyprland::is_here() => Ok(None),
            Ok(None) | Err(_) => Err(PasteError::WindowChanged),
        }
    }

    /// Call it once the card is on the clipboard and the hand is closed.
    pub fn paste(&self, face: &Face) -> Result<(), PasteError> {
        let same = hyprland::active_window().filter(|window| window.address == self.0.address);
        if same.is_none() {
            return Err(PasteError::WindowChanged);
        }
        self.press(face)
    }

    /// The same without asking who has the keyboard now.
    pub fn press(&self, face: &Face) -> Result<(), PasteError> {
        hyprland::send_shortcut(&self.0, modifiers(&self.0.class, face), "V")
            .map_err(|error| PasteError::Refused(error.to_string()))
    }
}

/// A terminal takes a picture with Ctrl+V: this shortcut goes to the program
/// inside it, which can read the clipboard.
fn modifiers(class: &str, face: &Face) -> &'static str {
    let is_terminal = TERMINALS
        .iter()
        .any(|known| known.eq_ignore_ascii_case(class));
    if is_terminal && !matches!(face, Face::Picture { .. }) {
        "CTRL SHIFT"
    } else {
        "CTRL"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_terminal_takes_text_with_shift_and_pictures_without() {
        let text = crate::engine::recognise::text("a");
        let picture = Face::Picture {
            name: None,
            size: None,
        };
        assert_eq!(modifiers("com.mitchellh.ghostty", &text), "CTRL SHIFT");
        assert_eq!(modifiers("alacritty", &text), "CTRL SHIFT");
        assert_eq!(modifiers("kitty", &picture), "CTRL");
        assert_eq!(modifiers("firefox", &text), "CTRL");
        assert_eq!(modifiers("kitty-panel", &text), "CTRL");
    }
}
