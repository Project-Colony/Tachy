//! What the user can choose about the history. Saved with the preferences; the
//! daemon reads them again when it is told to.

use super::card::Face;
use super::history::Home;
use serde::{Deserialize, Serialize};

const MEGABYTE: u64 = 1_000_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Written")]
pub struct Settings {
    /// How many cards are kept, the pinned ones aside. This is true of the
    /// other limits too.
    pub items: u32,
    /// How long a text, a link or a colour lives.
    pub hours: u32,
    pub picture_hours: u32,
    pub file_hours: u32,
    pub item_megabytes: u32,
    pub total_megabytes: u32,
    pub clear_on_lock: bool,
    /// The history is in the folder of the session, which is memory.
    pub memory_only: bool,
    /// The programs whose copies are not read, as the desktop calls their
    /// windows.
    pub never_kept: Vec<String>,
}

/// What the file says. Anything can be missing, and Tachy 0.1.0 had one duration
/// for every card.
#[derive(Deserialize)]
#[serde(default)]
struct Written {
    items: u32,
    hours: u32,
    picture_hours: Option<u32>,
    file_hours: Option<u32>,
    item_megabytes: u32,
    total_megabytes: u32,
    clear_on_lock: bool,
    memory_only: bool,
    never_kept: Vec<String>,
}

impl Default for Written {
    fn default() -> Self {
        Self {
            items: 200,
            hours: 24,
            picture_hours: None,
            file_hours: None,
            item_megabytes: 20,
            total_megabytes: 200,
            clear_on_lock: false,
            memory_only: false,
            never_kept: Vec::new(),
        }
    }
}

impl From<Written> for Settings {
    fn from(written: Written) -> Self {
        Self {
            items: written.items,
            hours: written.hours,
            picture_hours: written.picture_hours.unwrap_or(written.hours),
            file_hours: written.file_hours.unwrap_or(written.hours),
            item_megabytes: written.item_megabytes,
            total_megabytes: written.total_megabytes,
            clear_on_lock: written.clear_on_lock,
            memory_only: written.memory_only,
            never_kept: written.never_kept,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Written::default().into()
    }
}

impl Settings {
    /// For preferences that cannot be read: what the user chose is not known,
    /// so nothing goes that they may have wanted to keep.
    pub fn cautious() -> Self {
        Self {
            items: 1000,
            hours: 30 * 24,
            picture_hours: 30 * 24,
            file_hours: 30 * 24,
            total_megabytes: 1000,
            ..Self::default()
        }
    }

    pub fn home(&self) -> Home {
        if self.memory_only {
            Home::Memory
        } else {
            Home::Disk
        }
    }

    /// The limits as the history counts them. The file can hold any number.
    pub fn limits(&self) -> Limits {
        let total_bytes = u64::from(self.total_megabytes.max(1)) * MEGABYTE;
        let seconds = |hours: u32| i64::from(hours.max(1)) * 3600;
        Limits {
            items: i64::from(self.items.max(1)),
            lives: Lives {
                texts: seconds(self.hours),
                pictures: seconds(self.picture_hours),
                files: seconds(self.file_hours),
            },
            item_bytes: (u64::from(self.item_megabytes.max(1)) * MEGABYTE).min(total_bytes),
            total_bytes: total_bytes as i64,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub items: i64,
    pub lives: Lives,
    pub item_bytes: u64,
    pub total_bytes: i64,
}

/// How long the cards of each kind live, in seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lives {
    /// Links and colours are texts too.
    pub texts: i64,
    pub pictures: i64,
    pub files: i64,
}

impl Lives {
    pub fn of(&self, face: &Face) -> i64 {
        match face {
            Face::Picture { .. } => self.pictures,
            Face::Files { .. } => self.files,
            Face::Text { .. } | Face::Link { .. } | Face::Colour { .. } => self.texts,
        }
    }

    pub fn longest(&self) -> i64 {
        self.texts.max(self.pictures).max(self.files)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn odd_numbers_make_usable_limits() {
        let settings: Settings = serde_json::from_str(
            r#"{"items": 0, "hours": 0, "item_megabytes": 50, "total_megabytes": 10}"#,
        )
        .unwrap();
        let limits = settings.limits();
        assert_eq!((limits.items, limits.lives.longest()), (1, 3600));
        assert_eq!(limits.item_bytes, 10_000_000, "one item fits in the total");
        assert!(!settings.clear_on_lock);
    }

    #[test]
    fn the_file_can_hold_a_part_of_the_settings() {
        assert_eq!(
            serde_json::from_str::<Settings>("{}").unwrap(),
            Settings::default()
        );
    }

    #[test]
    fn the_one_duration_of_0_1_0_is_that_of_every_kind() {
        let read = |text| serde_json::from_str::<Settings>(text).unwrap();
        let old = read(r#"{"items": 200, "hours": 168, "clear_on_lock": true}"#);
        assert_eq!(
            (old.hours, old.picture_hours, old.file_hours),
            (168, 168, 168)
        );
        let new = Settings {
            picture_hours: 1,
            memory_only: true,
            never_kept: vec!["Bitwarden".into()],
            ..old
        };
        assert_eq!(read(&serde_json::to_string(&new).unwrap()), new);
    }
}
