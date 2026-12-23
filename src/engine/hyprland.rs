//! What Hyprland says of its windows, asked through its socket. Everything here
//! is `None` or an error on another desktop.

use serde::Deserialize;
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

const PATIENCE: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Window {
    pub address: String,
    pub class: String,
    pub pid: i32,
}

impl Window {
    /// What names its program: the class, or the file of the program for one that
    /// gives no class. The windows of iced have none unless their program asks.
    pub fn program(&self) -> Option<String> {
        if !self.class.is_empty() {
            return Some(self.class.clone());
        }
        let program = std::fs::read_link(format!("/proc/{}/exe", self.pid)).ok()?;
        Some(program.file_name()?.to_string_lossy().into_owned())
    }
}

/// The window that has the keyboard.
pub fn active_window() -> Option<Window> {
    ask_for_active_window().ok().flatten()
}

/// The same for whoever has to know that Hyprland did not answer. `None` without
/// a window, and on another desktop.
pub fn ask_for_active_window() -> io::Result<Option<Window>> {
    let answer = match request("j/activewindow") {
        Ok(answer) => answer,
        Err(error) if is_absent(&error) => return Ok(None),
        Err(error) => return Err(error),
    };
    // Without a window the answer is an empty object.
    let window: Window = serde_json::from_str(&answer)?;
    Ok(Some(window).filter(|window| !window.address.is_empty()))
}

/// Every open window. `None` on another desktop.
pub fn windows() -> Option<Vec<Window>> {
    serde_json::from_str(&request("j/clients").ok()?).ok()
}

/// Whether nobody is there to answer.
fn is_absent(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
    )
}

/// Presses a shortcut in `window`, wherever the keyboard is.
pub fn send_shortcut(window: &Window, modifiers: &str, key: &str) -> io::Result<()> {
    // It goes into a line of code.
    let is_address = window
        .address
        .strip_prefix("0x")
        .is_some_and(|digits| digits.bytes().all(|digit| digit.is_ascii_hexdigit()));
    if !is_address {
        return Err(io::ErrorKind::InvalidInput.into());
    }

    let address = &window.address;
    let lua = format!(
        "dispatch hl.dsp.send_shortcut({{ mods = \"{modifiers}\", key = \"{key}\", \
         window = \"address:{address}\" }})"
    );
    if request(&lua)?.starts_with("ok") {
        return Ok(());
    }
    // A configuration in the older language takes the older command.
    let older = format!("dispatch sendshortcut {modifiers},{key},address:{address}");
    let answer = request(&older)?;
    if answer.starts_with("ok") {
        Ok(())
    } else {
        Err(io::Error::other(answer))
    }
}

/// The socket is there on Hyprland alone.
fn socket() -> Option<PathBuf> {
    let runtime = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
    let instance = std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE")?;
    Some(runtime.join("hypr").join(instance).join(".socket.sock"))
}

fn request(command: &str) -> io::Result<String> {
    let socket = socket().ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
    let mut stream = UnixStream::connect(socket)?;
    stream.set_read_timeout(Some(PATIENCE))?;
    stream.set_write_timeout(Some(PATIENCE))?;
    stream.write_all(command.as_bytes())?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer)?;
    Ok(answer)
}
