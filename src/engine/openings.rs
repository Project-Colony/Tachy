//! How long the last hands took to open, for `tachy status`: from the start of
//! the program to the cards on the screen.

use super::places::{Places, create_private_file, create_private_folder_of};
use std::fs;
use std::io;
use std::time::Duration;

const KEPT: usize = 20;

/// The last ones, the newest at the end. A file that is missing or odd has none.
pub fn read(places: &Places) -> Vec<Duration> {
    let text = fs::read_to_string(places.openings()).unwrap_or_default();
    let times = text.lines().filter_map(|line| line.parse().ok());
    times.map(Duration::from_millis).collect()
}

pub fn add(places: &Places, took: Duration) -> io::Result<()> {
    let mut times = read(places);
    times.push(took);
    let first = times.len().saturating_sub(KEPT);
    let text: String = times[first..]
        .iter()
        .map(|time| format!("{}\n", time.as_millis()))
        .collect();
    let file = places.openings();
    create_private_folder_of(&file)?;
    create_private_file(&file)?;
    fs::write(file, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_twenty_are_kept() {
        let folder = tempfile::tempdir().unwrap();
        let places = Places::new(folder.path().join("data"), None);
        assert!(read(&places).is_empty());
        for time in 0..25 {
            add(&places, Duration::from_millis(time)).unwrap();
        }
        let times = read(&places);
        assert_eq!(times.len(), KEPT);
        assert_eq!(times.first(), Some(&Duration::from_millis(5)));
        assert_eq!(times.last(), Some(&Duration::from_millis(24)));

        fs::write(places.openings(), "12\nodd\n\n-4\n30").unwrap();
        assert_eq!(read(&places).len(), 2);
    }
}
