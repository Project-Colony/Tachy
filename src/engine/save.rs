//! Saves what a card holds as a file, in a folder `Tachy` of the pictures or of
//! the documents of the user.

use super::card::Content;
use super::picture;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// In letters, without the extension.
const LONGEST_NAME: usize = 60;

/// Where the desktop keeps the files of the user.
#[derive(Debug, Clone)]
pub struct Folders {
    pub pictures: PathBuf,
    pub documents: PathBuf,
}

impl Folders {
    /// `None` for a user without a home.
    pub fn of_user() -> Option<Self> {
        let variable = |name| std::env::var_os(name).filter(|value| !value.is_empty());
        let home: PathBuf = variable("HOME").or_else(|| variable("USERPROFILE"))?.into();
        let config = variable("XDG_CONFIG_HOME").map_or_else(|| home.join(".config"), Into::into);
        // Linux alone has this file. It names the folders in the language of the
        // user.
        let named = fs::read_to_string(config.join("user-dirs.dirs")).unwrap_or_default();
        let folder = |variable: &str, name: &str| {
            named_folder(&named, variable, &home).unwrap_or_else(|| home.join(name))
        };
        Some(Self {
            pictures: folder("XDG_PICTURES_DIR", "Pictures"),
            documents: folder("XDG_DOCUMENTS_DIR", "Documents"),
        })
    }
}

/// Reads a line `XDG_PICTURES_DIR="$HOME/Images"`.
fn named_folder(file: &str, variable: &str, home: &Path) -> Option<PathBuf> {
    let value = file.lines().rev().find_map(|line| {
        let value = line.trim().strip_prefix(variable)?.trim_start();
        value
            .strip_prefix('=')?
            .trim()
            .strip_prefix('"')?
            .strip_suffix('"')
    })?;
    let folder = match value.strip_prefix("$HOME") {
        Some(rest) => home.join(rest.trim_start_matches('/')),
        None => PathBuf::from(value),
    };
    folder.is_absolute().then_some(folder)
}

/// Writes a new file and never over another. `name` is what the card is called.
/// `None` for a list of files: they are on the disk already.
pub fn save(content: &Content, name: &str, folders: &Folders) -> Option<io::Result<PathBuf>> {
    let (folder, bytes, extension) = match content {
        Content::Text(text) => (&folders.documents, text, "txt"),
        Content::Picture { mime_type, bytes } => {
            (&folders.pictures, bytes, picture::extension(mime_type))
        }
        Content::Files(_) => return None,
    };
    let folder = folder.join(crate::NAME);
    Some(write_new(
        &folder,
        &file_name(name, extension),
        extension,
        bytes,
    ))
}

/// A name that every system takes, without its extension.
pub fn file_name(name: &str, extension: &str) -> String {
    let line = name.lines().map(str::trim).find(|line| !line.is_empty());
    let line = line.unwrap_or_default();
    let stem = match line.rsplit_once('.') {
        Some((stem, end)) if end.eq_ignore_ascii_case(extension) => stem,
        _ => line,
    };
    let is_refused = |sign: char| sign.is_control() || r#"/\:*?"<>|"#.contains(sign);
    let clean: String = stem
        .chars()
        .map(|sign| if is_refused(sign) { ' ' } else { sign })
        .collect();
    let words: Vec<&str> = clean.split_whitespace().collect();
    let short: String = words.join(" ").chars().take(LONGEST_NAME).collect();
    // One that starts with a dot would be hidden.
    let short = short.trim_matches(['.', ' ']);
    if short.is_empty() {
        crate::NAME.to_string()
    } else {
        short.to_string()
    }
}

fn write_new(folder: &Path, stem: &str, extension: &str, bytes: &[u8]) -> io::Result<PathBuf> {
    fs::create_dir_all(folder)?;
    for number in 1..10_000 {
        let name = if number == 1 {
            format!("{stem}.{extension}")
        } else {
            format!("{stem} ({number}).{extension}")
        };
        let path = folder.join(name);
        let mut file = match File::create_new(&path) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            created => created?,
        };
        let written = file.write_all(bytes).and_then(|()| file.sync_all());
        if let Err(error) = written {
            // Half of a picture is worth nothing.
            let _ = fs::remove_file(&path);
            return Err(error);
        }
        return Ok(path);
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

/// A path as people write it, with `~` for their home.
pub fn shown(path: &Path) -> String {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let inside = home.as_ref().and_then(|home| path.strip_prefix(home).ok());
    match inside {
        Some(inside) => format!("~/{}", inside.display()),
        None => path.display().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::files::FileList;

    fn folders(root: &Path) -> Folders {
        Folders {
            pictures: root.join("Images"),
            documents: root.join("Documents"),
        }
    }

    #[test]
    fn a_file_is_never_written_over() {
        let root = tempfile::tempdir().unwrap();
        let folders = folders(root.path());
        let text = |text: &str| Content::Text(text.into());
        let save = |content: &Content, name| save(content, name, &folders).unwrap().unwrap();

        let first = save(&text("one"), "notes");
        let second = save(&text("two"), "notes");
        let third = save(&text("three"), "notes.TXT");
        let folder = root.path().join("Documents").join("Tachy");
        assert_eq!(first, folder.join("notes.txt"));
        assert_eq!(second, folder.join("notes (2).txt"));
        assert_eq!(third, folder.join("notes (3).txt"));
        assert_eq!(fs::read(first).unwrap(), b"one");
        assert_eq!(fs::read(second).unwrap(), b"two");

        let picture = Content::Picture {
            mime_type: "image/jpeg".into(),
            bytes: vec![1, 2],
        };
        let saved = save(&picture, "capture.png");
        let expected = root.path().join("Images/Tachy/capture.png.jpg");
        assert_eq!(saved, expected, "the name keeps what it says");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_that_leads_elsewhere_is_not_followed() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("Documents").join("Tachy");
        fs::create_dir_all(&folder).unwrap();
        let elsewhere = root.path().join("elsewhere");
        std::os::unix::fs::symlink(&elsewhere, folder.join("a.txt")).unwrap();
        let saved = save(&Content::Text(b"x".to_vec()), "a", &folders(root.path()));
        assert_eq!(saved.unwrap().unwrap(), folder.join("a (2).txt"));
        assert!(!elsewhere.exists());
    }

    #[test]
    fn a_list_of_files_and_a_folder_that_cannot_be_are_told_apart() {
        let root = tempfile::tempdir().unwrap();
        let files = Content::Files(FileList::from_uri_list(b"file:///a"));
        assert!(save(&files, "a", &folders(root.path())).is_none());
        fs::write(root.path().join("Documents"), "in the way").unwrap();
        let text = Content::Text(b"x".to_vec());
        assert!(save(&text, "a", &folders(root.path())).unwrap().is_err());
    }

    #[test]
    fn the_first_words_make_a_name_for_every_system() {
        for (name, expected) in [
            ("\n\n cargo test --locked\nmore", "cargo test --locked"),
            ("../../etc/passwd", "etc passwd"),
            ("a/b\\c:d*e?f\"g<h>i|j", "a b c d e f g h i j"),
            ("...", "Tachy"),
            ("", "Tachy"),
            (".hidden", "hidden"),
            ("rapport.txt", "rapport"),
            ("v1.2", "v1.2"),
        ] {
            assert_eq!(file_name(name, "txt"), expected, "{name:?}");
        }
        assert_eq!(file_name(&"é".repeat(200), "txt").chars().count(), 60);
    }

    #[test]
    fn the_folders_have_the_names_that_the_user_gave_them() {
        // On Windows a path needs a drive to be absolute.
        let home = std::env::temp_dir();
        let home = home.as_path();
        let file = "# XDG_PICTURES_DIR=\"$HOME/Old\"\nXDG_PICTURES_DIR=\"$HOME/Images\"\n\
                    XDG_DOCUMENTS_DIR=\"/mnt/docs\"\nXDG_MUSIC_DIR=\"relative\"\n";
        let named = |variable| named_folder(file, variable, home);
        assert_eq!(named("XDG_PICTURES_DIR"), Some(home.join("Images")));
        #[cfg(unix)]
        assert_eq!(named("XDG_DOCUMENTS_DIR"), Some("/mnt/docs".into()));
        assert_eq!(named("XDG_MUSIC_DIR"), None);
        assert_eq!(named("XDG_VIDEOS_DIR"), None);
    }
}
