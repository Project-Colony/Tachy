//! Opens a page in the browser of the user.

use crate::engine::page::web_address;
use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// For `xdg-open` to say that it cannot. It can also stay as long as the browser.
const PATIENCE: Duration = Duration::from_secs(3);

/// The address is an argument, and no shell reads it. Only one of the web goes
/// through.
pub fn open(address: &str) -> io::Result<()> {
    let address = web_address(address).ok_or(io::ErrorKind::InvalidInput)?;
    let mut opener = Command::new("xdg-open")
        .arg(address)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        // Set for the hand, and not for a program that the browser starts.
        .env_remove("ICED_BACKEND")
        .env_remove("WGPU_BACKEND")
        // It goes on after this program.
        .process_group(0)
        .spawn()?;
    let start = Instant::now();
    while start.elapsed() < PATIENCE {
        if let Some(status) = opener.try_wait()? {
            return if status.success() {
                Ok(())
            } else {
                Err(io::Error::other(format!("xdg-open: {status}")))
            };
        }
        thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}
