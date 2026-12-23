//! What Hyprland says of its windows, asked through its socket. Everything here
//! is `None` or an error on another desktop.

use super::control::Windows;
use super::registry::interfaces;
use serde::Deserialize;
use std::ffi::OsStr;
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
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

/// The same for whoever has to know that nobody answered. `None` when no window
/// has it.
pub fn ask_for_active_window() -> io::Result<Option<Window>> {
    // Without a window the answer is an empty object.
    let window: Window = serde_json::from_str(&request("j/activewindow")?)?;
    Ok(Some(window).filter(|window| !window.address.is_empty()))
}

/// Whether this process can know the window that has the keyboard.
pub fn windows_known() -> Windows {
    match ask_for_active_window() {
        Ok(_) => Windows::Known,
        Err(_) if is_here() => Windows::NoAnswer,
        Err(_) => Windows::NotHere,
    }
}

/// Whether the desktop is Hyprland, for whoever got no answer from it. It is, as
/// soon as one thing says so: a service does not always have the variables of the
/// session, or has those of the session before.
pub fn is_here() -> bool {
    /// The same for as long as this process lives.
    static ANNOUNCED: OnceLock<bool> = OnceLock::new();
    let is_said = |name: &str, says: fn(&str) -> bool| {
        std::env::var_os(name).is_some_and(|value| says(&value.to_string_lossy()))
    };
    if is_said("HYPRLAND_INSTANCE_SIGNATURE", |name| !name.is_empty())
        || is_said("XDG_CURRENT_DESKTOP", names_hyprland)
    {
        return true;
    }
    if let Some(is_announced) = ANNOUNCED.get() {
        return *is_announced;
    }
    match interfaces() {
        Some(interfaces) => *ANNOUNCED.get_or_init(|| has_its_protocols(&interfaces)),
        // Nobody can tell.
        None => true,
    }
}

fn names_hyprland(desktops: &str) -> bool {
    let mut desktops = desktops.split(':');
    desktops.any(|name| name.eq_ignore_ascii_case("hyprland"))
}

/// Hyprland announces some that no other desktop has, such as
/// `hyprland_global_shortcuts_manager_v1`.
fn has_its_protocols(interfaces: &[String]) -> bool {
    interfaces.iter().any(|name| name.starts_with("hyprland_"))
}

/// Every open window. `None` on another desktop.
pub fn windows() -> Option<Vec<Window>> {
    serde_json::from_str(&request("j/clients").ok()?).ok()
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

fn open(instance: &Path) -> io::Result<UnixStream> {
    UnixStream::connect(instance.join(".socket.sock"))
}

/// Whether this folder is the one of the Hyprland that made this display. The
/// second line of its lock file says it.
fn shows(instance: &Path, display: &OsStr) -> bool {
    let name = Path::new(display).file_name();
    let lock = fs::read_to_string(instance.join("hyprland.lock")).unwrap_or_default();
    name.is_some() && lock.lines().nth(1).map(OsStr::new) == name
}

/// Reaches the Hyprland that the variable names, or else the one of this
/// display: in a service, the variable can be missing or that of an earlier
/// session.
fn connect() -> io::Result<UnixStream> {
    let missing = || io::Error::from(io::ErrorKind::NotFound);
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").ok_or_else(missing)?;
    let folder = PathBuf::from(runtime).join("hypr");
    let named = std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").filter(|name| !name.is_empty());
    if let Some(stream) = named.and_then(|name| open(&folder.join(name)).ok()) {
        return Ok(stream);
    }
    let display = std::env::var_os("WAYLAND_DISPLAY").ok_or_else(missing)?;
    let instances = fs::read_dir(folder)?.flatten().map(|entry| entry.path());
    instances
        .filter(|instance| shows(instance, &display))
        // One that has crashed leaves its folder.
        .find_map(|instance| open(&instance).ok())
        .ok_or_else(missing)
}

fn request(command: &str) -> io::Result<String> {
    let mut stream = connect()?;
    stream.set_read_timeout(Some(PATIENCE))?;
    stream.set_write_timeout(Some(PATIENCE))?;
    stream.write_all(command.as_bytes())?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer)?;
    Ok(answer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_of_the_present_hyprland_is_found_by_its_display() {
        let folder = tempfile::tempdir().unwrap();
        let shown = |lock: &str, display: &str| {
            fs::write(folder.path().join("hyprland.lock"), lock).unwrap();
            shows(folder.path(), OsStr::new(display))
        };
        assert!(shown("812\nwayland-1\n", "wayland-1"));
        assert!(shown("812\nwayland-1\n", "/run/user/1000/wayland-1"));
        assert!(!shown("812\nwayland-1\n", "wayland-2"));
        assert!(!shown("812\n", "wayland-1") && !shown("812\n", ""));
        assert!(!shown("812\nwayland-1\n", ""));
        assert!(!shows(&folder.path().join("gone"), OsStr::new("wayland-1")));
    }

    #[test]
    fn hyprland_is_known_by_its_name_or_its_protocols() {
        assert!(names_hyprland("Hyprland") && names_hyprland("custom:hyprland"));
        assert!(!names_hyprland("sway") && !names_hyprland(""));
        let list = |names: &[&str]| {
            names
                .iter()
                .map(|name| name.to_string())
                .collect::<Vec<_>>()
        };
        let hyprland = ["wl_seat", "hyprland_toplevel_export_manager_v1"];
        assert!(has_its_protocols(&list(&hyprland)));
        assert!(!has_its_protocols(&list(&[
            "wl_seat",
            "zwlr_layer_shell_v1"
        ])));
    }
}
