//! Where Tachy keeps its files.

use crate::NAME;
use colony_ui::paths::locate;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// What the hand explains until the user knows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Known {
    /// The line of the shortcut that opens the hand was copied, or the shortcut was
    /// used.
    Shortcut,
    /// The same for the one that pastes the next card of a pile.
    NextShortcut,
    /// Several cards were chosen once.
    Several,
}

#[derive(Debug, Clone)]
pub struct Places {
    data: PathBuf,
    /// The folder that ends with the session. `None` without a session.
    session: Option<PathBuf>,
}

impl Places {
    /// The places of this user, found without creating anything.
    pub fn of_user() -> io::Result<Self> {
        let session = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|folder| folder.is_absolute());
        Ok(Self::new(locate::data_dir(NAME)?, session))
    }

    pub fn new(data: PathBuf, session: Option<PathBuf>) -> Self {
        Self {
            data,
            session: session.map(|folder| folder.join(env!("CARGO_PKG_NAME"))),
        }
    }

    /// The history has a folder of its own, which backups leave out.
    pub fn history(&self) -> PathBuf {
        self.data.join("history").join("history.db")
    }

    /// The history of a user who wants nothing of it on the disk.
    pub fn history_in_memory(&self) -> Option<PathBuf> {
        Some(self.session.as_ref()?.join("history.db"))
    }

    /// The pinned cards, outside that folder: they are worth a backup.
    pub fn pins(&self) -> PathBuf {
        self.data.join("pins.db")
    }

    /// The cards that the disk refuses. The folder of the session is in memory.
    pub fn unsaved(&self) -> Option<PathBuf> {
        Some(self.session.as_ref()?.join("unsaved.db"))
    }

    /// This file exists while recording is paused, so that a pause outlives
    /// the daemon.
    pub fn paused(&self) -> PathBuf {
        self.data.join("paused")
    }

    /// This file exists while the clipboard holds something that a daemon must
    /// not read.
    pub fn left_out(&self) -> Option<PathBuf> {
        Some(self.session.as_ref()?.join("left-out"))
    }

    /// The cards that wait to be pasted one after the other.
    pub fn pile(&self) -> Option<PathBuf> {
        Some(self.session.as_ref()?.join("pile"))
    }

    /// The file that the one tab of the pile keeps locked.
    pub fn tab_lock(&self) -> Option<PathBuf> {
        Some(self.session.as_ref()?.join("tab.lock"))
    }

    /// The files that were made of a card for another program.
    pub fn outbox(&self) -> Option<PathBuf> {
        Some(self.session.as_ref()?.join("outbox"))
    }

    /// How long the last hands took to open.
    pub fn openings(&self) -> PathBuf {
        self.data.join("openings")
    }

    /// This file exists once the user knows it.
    fn known(&self, what: Known) -> PathBuf {
        self.data.join(match what {
            Known::Shortcut => "shortcut",
            Known::NextShortcut => "next-shortcut",
            Known::Several => "several",
        })
    }

    /// When nobody can tell, the user is left in peace.
    pub fn knows(&self, what: Known) -> bool {
        self.known(what).try_exists().unwrap_or(true)
    }

    pub fn remember(&self, what: Known) {
        if self.knows(what) {
            return;
        }
        let file = self.known(what);
        let written = create_private_folder_of(&file).and_then(|()| create_private_file(&file));
        if let Err(error) = written {
            tracing::warn!("{what:?} will be explained again: {error}");
        }
    }

    /// The socket that the daemon answers on.
    pub fn socket(&self) -> Option<PathBuf> {
        Some(self.session.as_ref()?.join("control.sock"))
    }

    /// The socket that tells an open hand to close.
    pub fn hand_socket(&self) -> Option<PathBuf> {
        Some(self.session.as_ref()?.join("hand.sock"))
    }

    /// The file that the one open hand keeps locked.
    pub fn hand_lock(&self) -> Option<PathBuf> {
        Some(self.session.as_ref()?.join("hand.lock"))
    }

    /// The file that the one daemon keeps locked.
    pub fn daemon_lock(&self) -> Option<PathBuf> {
        Some(self.session.as_ref()?.join("daemon.lock"))
    }
}

/// Creates the folder of `file`, which other users cannot open.
pub fn create_private_folder_of(file: &Path) -> io::Result<()> {
    let folder = file
        .parent()
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    fs::create_dir_all(folder)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(folder, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Creates `file` if it is missing, and lets nobody else read it.
pub fn create_private_file(file: &Path) -> io::Result<fs::File> {
    let mut options = fs::File::options();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let opened = options.open(file)?;
    #[cfg(unix)]
    {
        // For a file that was there with other rights.
        use std::os::unix::fs::PermissionsExt;
        opened.set_permissions(fs::Permissions::from_mode(0o600))?;
    }
    Ok(opened)
}
