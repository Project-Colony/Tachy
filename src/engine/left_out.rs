//! Whether the present copy has to be left alone: it was not kept on purpose, or
//! its card was deleted. A daemon that starts sees that copy once more, and only
//! this file tells it. It ends with the session, as the copy does.

use super::control::NotKept;
use super::places::{Places, create_private_file, create_private_folder_of};
use std::fs;
use std::io;

/// Why, or `None` when the copy can be read.
pub fn read(places: &Places) -> Option<NotKept> {
    match fs::read(places.left_out()?) {
        // It could not be written to its end, or a later version wrote it.
        Ok(reason) => Some(serde_json::from_slice(&reason).unwrap_or(NotKept::Skipped)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        // When nobody can tell, not reading is the safe answer.
        Err(_) => Some(NotKept::Skipped),
    }
}

pub fn write(places: &Places, reason: Option<&NotKept>) {
    let Some(file) = places.left_out() else {
        return;
    };
    let written = match reason {
        Some(reason) => create_private_folder_of(&file)
            .and_then(|()| create_private_file(&file))
            .and_then(|_| fs::write(&file, serde_json::to_vec(reason)?)),
        None => match fs::remove_file(&file) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            removed => removed,
        },
    };
    if let Err(error) = written {
        tracing::error!("the next daemon may not know what to do with this copy: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reason_that_cannot_be_read_is_still_a_refusal() {
        let folder = tempfile::tempdir().unwrap();
        let places = Places::new(folder.path().join("data"), Some(folder.path().into()));
        assert_eq!(read(&places), None);
        for reason in [NotKept::Paused, NotKept::Deleted] {
            write(&places, Some(&reason));
            assert_eq!(read(&places), Some(reason));
        }
        for text in ["", "\"something else\""] {
            fs::write(places.left_out().unwrap(), text).unwrap();
            assert_eq!(read(&places), Some(NotKept::Skipped), "{text:?}");
        }
        for _ in 0..2 {
            write(&places, None);
            assert_eq!(read(&places), None);
        }
    }
}
