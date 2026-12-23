//! Reads the text of a picture with tesseract, when it is installed.

use super::helper::{self, Leash, Trouble};
use super::picture;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

/// For one picture. Longer is no use to someone who waits.
const LIMIT: Duration = Duration::from_secs(20);
/// Each language takes its time.
///
/// shortcut: with more languages than this the others are left out, a choice in
/// Preferences if someone needs them.
const MOST_LANGUAGES: usize = 5;

/// Why there is no text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unread {
    /// tesseract has no language to read in.
    NoLanguage,
    /// It found none.
    NoText,
    /// Damaged, or too large.
    NoPicture,
    TooLong,
    /// The user did not want it any more.
    Stopped,
    Failed(String),
}

impl From<Trouble> for Unread {
    fn from(trouble: Trouble) -> Self {
        match trouble {
            Trouble::NotStarted(error) => Self::Failed(error.to_string()),
            Trouble::Failed(words) => Self::Failed(words),
            Trouble::TooLong => Self::TooLong,
            Trouble::Stopped => Self::Stopped,
        }
    }
}

/// `first` is the language that is tried before the others, as tesseract names it.
pub fn read(
    tesseract: &Path,
    mime_type: &str,
    picture: Vec<u8>,
    first: &str,
    leash: &Leash,
) -> Result<String, Unread> {
    let start = Instant::now();
    let mut list = Command::new(tesseract);
    list.arg("--list-langs");
    let list = helper::run(list, Vec::new(), LIMIT, leash)?;
    let languages = languages(&String::from_utf8_lossy(&list), first);
    if languages.is_empty() {
        return Err(Unread::NoLanguage);
    }
    // Not every tesseract knows the other types.
    let picture = match mime_type {
        picture::PNG | "image/jpeg" => picture,
        _ => picture::to_png(&picture).ok_or(Unread::NoPicture)?,
    };
    let mut command = Command::new(tesseract);
    command.args(["stdin", "stdout", "-l", &languages.join("+")]);
    let left = LIMIT.saturating_sub(start.elapsed());
    let text = helper::run(command, picture, left, leash)?;
    // Each page ends with a sign that no text has.
    let text = String::from_utf8_lossy(&text).replace('\u{c}', "");
    let text = text.trim_end().trim_start_matches(['\n', '\r']);
    if text.trim().is_empty() {
        return Err(Unread::NoText);
    }
    Ok(text.to_string())
}

/// The installed languages, from what tesseract lists. The first line is a title,
/// and some of the names are no languages.
fn languages(list: &str, first: &str) -> Vec<String> {
    let is_language = |name: &&str| {
        let is_name = |letter: char| letter.is_ascii_alphanumeric() || letter == '_';
        !name.is_empty() && name.chars().all(is_name) && !["osd", "equ", "snum"].contains(name)
    };
    let mut languages: Vec<&str> = list.lines().map(str::trim).filter(is_language).collect();
    languages.sort_by_key(|name| (*name != first, *name != "eng"));
    let languages = languages.into_iter().take(MOST_LANGUAGES);
    languages.map(str::to_string).collect()
}

/// The command that installs a language of tesseract, and tesseract itself when it
/// is missing, on the distributions that are known.
pub fn install_command(language: &str, with_tesseract: bool) -> Option<String> {
    let release = std::fs::read_to_string("/etc/os-release").ok()?;
    install_command_for(&release, language, with_tesseract)
}

fn install_command_for(release: &str, language: &str, with_tesseract: bool) -> Option<String> {
    let value = |key: &str| {
        let mut lines = release.lines();
        let value = lines.find_map(|line| line.strip_prefix(key)?.strip_prefix('='));
        value.unwrap_or_default().trim_matches(['"', '\''])
    };
    // The distribution itself, then those that it comes from.
    let known = std::iter::once(value("ID")).chain(value("ID_LIKE").split_whitespace());
    let mut commands = known.filter_map(|id| {
        let (install, program, data) = match id {
            "arch" => ("sudo pacman -S", "tesseract", "tesseract-data-"),
            "debian" | "ubuntu" => ("sudo apt install", "tesseract-ocr", "tesseract-ocr-"),
            "fedora" => ("sudo dnf install", "tesseract", "tesseract-langpack-"),
            _ => return None,
        };
        let data = format!("{data}{language}");
        Some(if with_tesseract {
            format!("{install} {program} {data}")
        } else {
            format!("{install} {data}")
        })
    });
    commands.next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_language_of_the_user_comes_first() {
        let list = "List of available languages in \"/usr/share/tessdata/\" (6):\n\
                    chi_sim\neng\nfra\nkor\nosd\nscript/Latin\n";
        assert_eq!(languages(list, "fra"), ["fra", "eng", "chi_sim", "kor"]);
        assert_eq!(languages(list, "eng"), ["eng", "chi_sim", "fra", "kor"]);
        assert!(languages("List of available languages (1):\nosd\n", "fra").is_empty());
        let many: String = ('a'..='z').map(|letter| format!("l{letter}\n")).collect();
        assert_eq!(languages(&many, "lz").len(), MOST_LANGUAGES);
    }

    #[test]
    fn each_distribution_has_its_command() {
        for (release, expected) in [
            (
                "NAME=\"Arch Linux\"\nID=arch\n",
                Some("sudo pacman -S tesseract tesseract-data-fra"),
            ),
            (
                "ID=cachyos\nID_LIKE=arch\n",
                Some("sudo pacman -S tesseract tesseract-data-fra"),
            ),
            (
                "ID=linuxmint\nID_LIKE=\"ubuntu debian\"\n",
                Some("sudo apt install tesseract-ocr tesseract-ocr-fra"),
            ),
            (
                "ID=\"fedora\"\n",
                Some("sudo dnf install tesseract tesseract-langpack-fra"),
            ),
            ("ID=nixos\n", None),
            ("", None),
        ] {
            assert_eq!(
                install_command_for(release, "fra", true).as_deref(),
                expected
            );
        }
        for (release, expected) in [
            ("ID=arch", "sudo pacman -S tesseract-data-fra"),
            ("ID=debian", "sudo apt install tesseract-ocr-fra"),
            ("ID=fedora", "sudo dnf install tesseract-langpack-fra"),
        ] {
            let command = install_command_for(release, "fra", false);
            assert_eq!(command.as_deref(), Some(expected), "the language alone");
        }
    }
}
