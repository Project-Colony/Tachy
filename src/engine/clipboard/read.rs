//! Reads what a program sends of its copy. The program can be slow, stuck, or
//! never stop, so there is a limit for the silence, for the whole and for the
//! size. What was not read to its end is never kept.

use crate::engine::control::NotKept;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::Errno;
use std::io::Read;
use std::os::fd::AsFd;
use std::time::{Duration, Instant};

/// Between two pieces.
const SILENCE: Duration = Duration::from_secs(2);
const WHOLE: Duration = Duration::from_secs(20);

/// For a small answer that others wait for.
const QUICK: Duration = Duration::from_millis(500);

pub fn all(pipe: &mut (impl Read + AsFd), limit: u64) -> Result<Vec<u8>, NotKept> {
    whole(within(pipe, limit, SILENCE, WHOLE)?, limit)
}

/// Something small, that a copy can do without.
pub fn quickly(pipe: &mut (impl Read + AsFd), limit: u64) -> Option<Vec<u8>> {
    whole(within(pipe, limit, QUICK, QUICK).ok()?, limit).ok()
}

/// The start of an answer, and whether it goes on after that.
pub fn start(pipe: &mut (impl Read + AsFd), limit: u64) -> Option<(Vec<u8>, bool)> {
    within(pipe, limit, QUICK, QUICK).ok()
}

fn whole((bytes, is_cut): (Vec<u8>, bool), limit: u64) -> Result<Vec<u8>, NotKept> {
    if is_cut {
        Err(NotKept::TooLarge(limit))
    } else {
        Ok(bytes)
    }
}

/// Reads to the end, or until there is more than `limit`.
fn within(
    pipe: &mut (impl Read + AsFd),
    limit: u64,
    silence: Duration,
    whole: Duration,
) -> Result<(Vec<u8>, bool), NotKept> {
    let end = Instant::now() + whole;
    let mut bytes = Vec::new();
    let mut piece = vec![0; 64 * 1024];
    loop {
        let patience = silence.min(end.saturating_duration_since(Instant::now()));
        if !has_more(pipe, patience) {
            return Err(NotKept::NoAnswer);
        }
        match pipe.read(&mut piece) {
            Ok(0) => return Ok((bytes, false)),
            Ok(count) => bytes.extend_from_slice(&piece[..count]),
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return Err(NotKept::NoAnswer),
        }
        if bytes.len() as u64 > limit {
            return Ok((bytes, true));
        }
    }
}

/// Waits for a piece or for the end. `false` when neither came in time.
fn has_more(pipe: &impl AsFd, patience: Duration) -> bool {
    let end = Instant::now() + patience;
    loop {
        let left = end.saturating_duration_since(Instant::now());
        let left = Timespec::try_from(left).expect("a few seconds");
        match poll(&mut [PollFd::new(pipe, PollFlags::IN)], Some(&left)) {
            Err(Errno::INTR) => {}
            Ok(0) | Err(_) => return false,
            Ok(_) => return true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::thread;

    const SHORT: Duration = Duration::from_millis(80);

    fn read(
        limit: u64,
        send: impl FnOnce(std::io::PipeWriter) + Send + 'static,
    ) -> Result<Vec<u8>, NotKept> {
        let (mut reader, writer) = std::io::pipe().unwrap();
        thread::spawn(move || send(writer));
        whole(within(&mut reader, limit, SHORT, SHORT * 4)?, limit)
    }

    #[test]
    fn a_copy_is_read_to_its_end_and_no_further_than_the_limit() {
        let bytes = vec![7; 300_000];
        let sent = bytes.clone();
        assert_eq!(
            read(300_000, move |mut pipe| pipe.write_all(&sent).unwrap()),
            Ok(bytes)
        );
        assert_eq!(read(10, |_| {}), Ok(Vec::new()));
        assert_eq!(
            read(10, |mut pipe| while pipe.write_all(&[1; 4096]).is_ok() {}),
            Err(NotKept::TooLarge(10))
        );
    }

    #[test]
    fn a_program_that_stops_in_the_middle_gives_nothing() {
        assert_eq!(
            read(100, |mut pipe| {
                pipe.write_all(b"half").unwrap();
                thread::sleep(SHORT * 5);
            }),
            Err(NotKept::NoAnswer)
        );
        // Never silent for long, and never done.
        let start = Instant::now();
        let drops = read(1000, |mut pipe| {
            while pipe.write_all(b".").is_ok() {
                thread::sleep(SHORT / 4);
            }
        });
        assert_eq!(drops, Err(NotKept::NoAnswer));
        assert!(start.elapsed() < SHORT * 12);
    }
}
