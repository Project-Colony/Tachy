//! The file of the running program. Colony installs programs outside `PATH`,
//! so a systemd unit or a keyboard shortcut needs its full path.

use std::env;
use std::io;
use std::path::PathBuf;

/// Linux adds " (deleted)" once an update has replaced the file. The new
/// version is then at the same place.
pub fn path() -> io::Result<PathBuf> {
    let program = env::current_exe()?;
    if !program.exists()
        && let Some(replaced) = program
            .to_str()
            .and_then(|text| text.strip_suffix(" (deleted)"))
    {
        return Ok(replaced.into());
    }
    Ok(program)
}
