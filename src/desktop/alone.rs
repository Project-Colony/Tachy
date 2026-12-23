//! One hand at a time: opening a second one closes the first, so the same
//! shortcut opens and closes it.

use crate::engine::Places;
use std::fs::File;
use std::io;
use std::sync::Arc;

pub enum Claim {
    /// This is the only one. It listens to the next one, where there is a folder
    /// for the session.
    Alone(Option<Place>),
    /// Another one was open, and closes now.
    Closed,
}

/// What makes a hand the only one.
#[derive(Clone)]
pub struct Key(Arc<File>);

impl Key {
    /// The next one can open from now on, even if this process goes on.
    pub fn give_up(&self) {
        if let Err(error) = self.0.unlock() {
            tracing::warn!("another hand cannot open yet: {error}");
        }
    }
}

#[cfg(unix)]
pub use unix::{Place, claim};

#[cfg(not(unix))]
pub enum Place {}

#[cfg(not(unix))]
impl Place {
    pub fn key(&self) -> Key {
        match *self {}
    }

    pub fn wait(self) {
        match self {}
    }
}

#[cfg(not(unix))]
pub fn claim(_: &Places) -> io::Result<Claim> {
    Ok(Claim::Alone(None))
}

#[cfg(unix)]
mod unix {
    use super::{Arc, Claim, Key, Places, io};
    use crate::engine::places::{create_private_file, create_private_folder_of};
    use std::fs::{self, TryLockError};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::thread;
    use std::time::{Duration, Instant};

    /// The other one may have started a moment ago, and not listen yet.
    const PATIENCE: Duration = Duration::from_secs(1);

    pub struct Place {
        listener: UnixListener,
        key: Key,
    }

    pub fn claim(places: &Places) -> io::Result<Claim> {
        let (Some(lock), Some(socket)) = (places.hand_lock(), places.hand_socket()) else {
            return Ok(Claim::Alone(None));
        };
        create_private_folder_of(&lock)?;
        let lock = create_private_file(&lock)?;
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::Error(error)) => return Err(error),
            Err(TryLockError::WouldBlock) => {
                let start = Instant::now();
                return loop {
                    match UnixStream::connect(&socket) {
                        Ok(_) => break Ok(Claim::Closed),
                        Err(error) if start.elapsed() > PATIENCE => break Err(error),
                        Err(_) => thread::sleep(Duration::from_millis(20)),
                    }
                };
            }
        }
        // Left by one that did not end well: with the lock, it is nobody's.
        match fs::remove_file(&socket) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        let listener = UnixListener::bind(&socket)?;
        Ok(Claim::Alone(Some(Place {
            listener,
            key: Key(Arc::new(lock)),
        })))
    }

    impl Place {
        pub fn key(&self) -> Key {
            self.key.clone()
        }

        /// Waits for the next hand. The place is free after that: a third one
        /// can open while this one still leaves the screen.
        pub fn wait(self) {
            while let Err(error) = self.listener.accept() {
                tracing::warn!("another hand could not be heard: {error}");
                thread::sleep(PATIENCE);
            }
            self.key.give_up();
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn the_second_closes_the_first_and_the_third_opens() {
        let folder = tempfile::tempdir().unwrap();
        let places = Places::new(folder.path().join("data"), Some(folder.path().join("run")));
        let Claim::Alone(Some(first)) = claim(&places).unwrap() else {
            panic!("nobody was there");
        };
        let first = std::thread::spawn(move || first.wait());
        assert!(matches!(claim(&places).unwrap(), Claim::Closed));
        first.join().unwrap();
        assert!(matches!(claim(&places).unwrap(), Claim::Alone(Some(_))));
    }

    #[test]
    fn a_hand_that_is_closed_leaves_its_place_while_its_process_goes_on() {
        let folder = tempfile::tempdir().unwrap();
        let places = Places::new(folder.path().join("data"), Some(folder.path().join("run")));
        let Claim::Alone(Some(first)) = claim(&places).unwrap() else {
            panic!("nobody was there");
        };
        let key = first.key();
        std::thread::spawn(move || first.wait());
        key.give_up();
        assert!(matches!(claim(&places).unwrap(), Claim::Alone(Some(_))));
    }

    #[test]
    fn without_a_session_the_hand_still_opens() {
        let folder = tempfile::tempdir().unwrap();
        let places = Places::new(folder.path().join("data"), None);
        assert!(matches!(claim(&places).unwrap(), Claim::Alone(None)));
    }
}
