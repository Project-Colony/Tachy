//! What the user can choose about the history. Saved with the preferences; the
//! daemon reads them again when it is told to.

use serde::{Deserialize, Serialize};

const MEGABYTE: u64 = 1_000_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// How many cards are kept, the pinned ones aside. This is true of the
    /// other limits too.
    pub items: u32,
    pub hours: u32,
    pub item_megabytes: u32,
    pub total_megabytes: u32,
    pub clear_on_lock: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            items: 200,
            hours: 24,
            item_megabytes: 20,
            total_megabytes: 200,
            clear_on_lock: false,
        }
    }
}

impl Settings {
    /// For preferences that cannot be read: what the user chose is not known,
    /// so nothing goes that they may have wanted to keep.
    pub fn cautious() -> Self {
        Self {
            items: 1000,
            hours: 30 * 24,
            total_megabytes: 1000,
            ..Self::default()
        }
    }

    /// The limits as the history counts them. The file can hold any number.
    pub fn limits(&self) -> Limits {
        let total_bytes = u64::from(self.total_megabytes.max(1)) * MEGABYTE;
        Limits {
            items: i64::from(self.items.max(1)),
            seconds: i64::from(self.hours.max(1)) * 3600,
            item_bytes: (u64::from(self.item_megabytes.max(1)) * MEGABYTE).min(total_bytes),
            total_bytes: total_bytes as i64,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub items: i64,
    pub seconds: i64,
    pub item_bytes: u64,
    pub total_bytes: i64,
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
        assert_eq!((limits.items, limits.seconds), (1, 3600));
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
}
