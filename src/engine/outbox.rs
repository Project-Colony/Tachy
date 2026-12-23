//! Files made of a card for Tetrapod, which sends files only. They are in the
//! folder of the session, which is memory, and nobody else can read them.
//!
//! A Tetrapod that runs already takes the names of the files and answers at once:
//! nothing says when it has sent them. They stay for an hour then. The daemon removes
//! them, or the next hand when no daemon runs.

use super::places::{Places, create_private_file, create_private_folder_of};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const LIFE: Duration = Duration::from_secs(3600);

/// Writes a new file of this name, in a folder of its own.
pub fn write(places: &Places, name: &str, bytes: &[u8]) -> io::Result<PathBuf> {
    let missing = || io::Error::from(io::ErrorKind::NotFound);
    let folder = places.outbox().ok_or_else(missing)?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let now = now.unwrap_or_default().as_nanos();
    let file = folder.join(now.to_string()).join(name);
    create_private_folder_of(&file)?;
    let written = create_private_file(&file).and_then(|mut file| file.write_all(bytes));
    written.inspect_err(|_| remove(&file))?;
    Ok(file)
}

/// Removes a file of [`write`] with its folder.
pub fn remove(file: &Path) {
    let Some(folder) = file.parent() else {
        return;
    };
    let removed = fs::remove_file(file).and_then(|()| fs::remove_dir(folder));
    if let Err(error) = removed
        && error.kind() != io::ErrorKind::NotFound
    {
        tracing::warn!("a file for Tetrapod stays until the session ends: {error}");
    }
}

/// Removes the files whose time is over, or all of them.
pub fn clean(places: &Places, all: bool) {
    let folders = places.outbox().and_then(|folder| fs::read_dir(folder).ok());
    for folder in folders.into_iter().flatten().flatten() {
        let changed = folder.metadata().and_then(|folder| folder.modified());
        let is_over = changed.is_ok_and(|at| at.elapsed().is_ok_and(|age| age > LIFE));
        if !all && !is_over {
            continue;
        }
        let files = fs::read_dir(folder.path()).into_iter().flatten().flatten();
        files.for_each(|file| remove(&file.path()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn a_file_is_private_and_goes_when_its_time_is_over() {
        let folder = tempfile::tempdir().unwrap();
        let places = Places::new(folder.path().join("data"), Some(folder.path().into()));
        clean(&places, true);
        let old = write(&places, "a.png", b"one").unwrap();
        let new = write(&places, "a.png", b"two").unwrap();
        assert_eq!(old.file_name(), new.file_name());
        assert_eq!(fs::read(&new).unwrap(), b"two");
        let mode = |path: &Path| path.metadata().unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&new), mode(new.parent().unwrap())), (0o600, 0o700));

        let long_ago = SystemTime::now() - LIFE - Duration::from_secs(5);
        let folder = fs::File::open(old.parent().unwrap()).unwrap();
        folder.set_modified(long_ago).unwrap();
        clean(&places, false);
        assert!(!old.parent().unwrap().exists() && new.exists());
        clean(&places, true);
        assert_eq!(fs::read_dir(places.outbox().unwrap()).unwrap().count(), 0);
        remove(&new);
    }
}
