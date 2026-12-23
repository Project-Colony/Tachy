//! A pause of the recording. It is written in a file, so that a daemon that
//! starts again still knows it.

use super::places::{create_private_file, create_private_folder_of};
use std::fs;
use std::io;
use std::path::Path;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Pause {
    #[default]
    No,
    /// Until someone ends it.
    Open,
    /// Until this time, in seconds since 1970.
    Until(i64),
    /// The next copy is left out, and that is all.
    NextCopy,
}

const UNTIL: &str = "until ";
const NEXT_COPY: &str = "next copy";

impl Pause {
    /// What the file says. An empty one is a pause without an end: Tachy 0.1.0
    /// knew no other.
    pub fn read(file: &Path, now: i64) -> Self {
        let text = match fs::read_to_string(file) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Self::No,
            // When nobody can tell, not recording is the safe answer.
            Err(_) => return Self::Open,
        };
        let text = text.trim();
        if text == NEXT_COPY {
            return Self::NextCopy;
        }
        match text.strip_prefix(UNTIL).map(str::parse) {
            Some(Ok(end)) if end > now => Self::Until(end),
            Some(Ok(_)) => Self::No,
            _ => Self::Open,
        }
    }

    pub fn write(self, file: &Path) -> io::Result<()> {
        let text = match self {
            Self::No => {
                return match fs::remove_file(file) {
                    Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                    removed => removed,
                };
            }
            Self::Open => String::new(),
            Self::Until(end) => format!("{UNTIL}{end}\n"),
            Self::NextCopy => format!("{NEXT_COPY}\n"),
        };
        create_private_folder_of(file)?;
        create_private_file(file)?;
        fs::write(file, text)
    }

    /// Whether nothing at all is recorded at this time.
    pub fn is_on(self, now: i64) -> bool {
        match self {
            Self::Open => true,
            Self::Until(end) => now < end,
            Self::No | Self::NextCopy => false,
        }
    }

    pub fn end(self) -> Option<i64> {
        match self {
            Self::Until(end) => Some(end),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pause_is_the_same_after_a_restart() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("data").join("paused");
        assert_eq!(Pause::read(&file, 100), Pause::No);
        for pause in [Pause::Until(160), Pause::NextCopy, Pause::Open, Pause::No] {
            pause.write(&file).unwrap();
            assert_eq!(Pause::read(&file, 100), pause);
        }
        Pause::No.write(&file).unwrap();

        // Over while no daemon was there.
        Pause::Until(160).write(&file).unwrap();
        assert_eq!(Pause::read(&file, 160), Pause::No);
        // Of 0.1.0, of a later version, or damaged: a pause in all cases.
        for text in ["", "until", "until soon", "something else"] {
            fs::write(&file, text).unwrap();
            assert_eq!(Pause::read(&file, 100), Pause::Open, "{text:?}");
        }
    }
}
