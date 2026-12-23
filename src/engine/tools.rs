//! The other programs that can do something with a card. Each one is optional, and
//! Tachy offers what is there.

use crate::engine::program;
use colony_ui::paths::locate;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tools {
    /// Photogenic, which draws on a picture.
    pub photogenic: Option<PathBuf>,
    /// Tetrapod, which sends to another device.
    pub tetrapod: Option<PathBuf>,
    /// Reads the text of a picture.
    pub tesseract: Option<PathBuf>,
    /// The desktop has a file manager that can be asked to show files.
    pub has_file_manager: bool,
}

impl Tools {
    /// Looks for the programs, and not for the file manager: the desktop knows it.
    pub fn look() -> Self {
        let paths = std::env::var_os("PATH").unwrap_or_default();
        let paths: Vec<PathBuf> = std::env::split_paths(&paths).collect();
        let homes = homes_of_colony();
        Self {
            photogenic: find("photogenic", "Photogenic", &paths, &homes),
            tetrapod: find("tetrapod", "Tetrapod", &paths, &homes),
            tesseract: in_folders("tesseract", &paths),
            has_file_manager: false,
        }
    }
}

/// Where Colony puts its programs, each in a folder of its own: the usual place,
/// and the one where this program is.
fn homes_of_colony() -> Vec<PathBuf> {
    let usual = locate::apps_dir().ok();
    let own = program::path().ok();
    let own = own.and_then(|own| Some(own.parent()?.parent()?.to_path_buf()));
    usual.into_iter().chain(own).collect()
}

fn find(name: &str, repository: &str, paths: &[PathBuf], homes: &[PathBuf]) -> Option<PathBuf> {
    let installed = homes.iter().find_map(|home| {
        // The name of the file on the page of the releases, or that of the program.
        [format!("{name}-linux"), name.to_string()]
            .into_iter()
            .map(|file| home.join(repository).join(file))
            .find(|file| is_program(file))
    });
    in_folders(name, paths).or(installed)
}

fn in_folders(name: &str, folders: &[PathBuf]) -> Option<PathBuf> {
    let files = folders.iter().map(|folder| folder.join(name));
    files.into_iter().find(|file| is_program(file))
}

#[cfg(unix)]
fn is_program(file: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    // Not one in the folder where the desktop started Tachy.
    file.is_absolute()
        && file
            .metadata()
            .is_ok_and(|file| file.is_file() && file.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_program(file: &Path) -> bool {
    file.is_absolute() && file.is_file()
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn a_program_is_found_in_the_path_or_where_colony_puts_it() {
        let folder = tempfile::tempdir().unwrap();
        let place = |path: &str, mode| {
            let file = folder.path().join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(&file, "").unwrap();
            fs::set_permissions(&file, fs::Permissions::from_mode(mode)).unwrap();
            file
        };
        let paths = [folder.path().join("bin"), "".into(), "relative".into()];
        let homes = [folder.path().join("apps")];
        let find = || find("tetrapod", "Tetrapod", &paths, &homes);
        assert_eq!(find(), None);
        place("bin/tetrapod", 0o644);
        assert_eq!(find(), None, "it cannot be started");
        let installed = place("apps/Tetrapod/tetrapod-linux", 0o755);
        assert_eq!(find(), Some(installed));
        let own = place("bin/tetrapod", 0o755);
        assert_eq!(find(), Some(own), "the one that a terminal would start");
    }
}
