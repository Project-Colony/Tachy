//! The icon of the program, for its window and its notifications. `build.rs` gives it
//! to the Windows program.

use iced::window;
use image::{ImageFormat, RgbaImage};

/// The name of the entry that Colony writes in the menu of the desktop. On Wayland a
/// window brings no icon: the desktop takes the one of the entry of this name.
#[cfg(target_os = "linux")]
pub const DESKTOP_ENTRY: &str = "colony-tachy";

const PNG: &[u8] = include_bytes!("../assets/icons/icon.png");
/// Enough for a list of windows on a dense screen.
const SIDE: u32 = 128;

/// `None` is a file that cannot be read: nothing waits for an icon.
pub fn pixels() -> Option<RgbaImage> {
    let icon = image::load_from_memory_with_format(PNG, ImageFormat::Png).ok()?;
    Some(image::imageops::thumbnail(&icon.to_rgba8(), SIDE, SIDE))
}

/// What Windows, macOS and X11 show for the window.
pub fn of_the_window() -> Option<window::Icon> {
    window::icon::from_rgba(pixels()?.into_raw(), SIDE, SIDE).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_can_be_read() {
        let pixels = pixels().unwrap();
        assert_eq!(pixels.get_pixel(0, 0).0[3], 0, "nothing in the corner");
        assert_eq!(pixels.get_pixel(SIDE / 2, SIDE / 2).0[3], 255);
        assert!(of_the_window().is_some());
    }
}
