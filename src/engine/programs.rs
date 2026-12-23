//! The programs whose copies are never read: those of the user's list, and those
//! that can go in it.

use super::card::Source;
#[cfg(target_os = "linux")]
pub use linux::{is_listed, look};

/// What can be added to the list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Programs {
    /// The desktop says which window has the keyboard. Without that the list does
    /// nothing.
    pub are_known: bool,
    /// Those that have a window now, in the order of their names.
    pub open: Vec<Source>,
    /// Password managers that are installed.
    pub suggested: Vec<Source>,
    /// Those of the user's list, for their names.
    pub listed: Vec<Source>,
}

#[cfg(target_os = "linux")]
mod linux {
    use super::{Programs, Source};
    use crate::engine::hyprland::{self, Window};
    use crate::engine::origin::{entry_of, name_of, value_in};
    use colony_ui::paths::locate::apps_dir;
    use std::collections::BTreeSet;

    /// A .desktop file, and the class of the windows when the file does not say it.
    const MANAGERS: [(&str, &str); 4] = [
        ("org.keepassxc.KeePassXC", "org.keepassxc.KeePassXC"),
        ("bitwarden", "Bitwarden"),
        ("bitwarden-desktop", "Bitwarden"),
        ("com.bitwarden.desktop", "Bitwarden"),
    ];
    /// Lilypad, where Colony installs it. Its windows have no class, so the name of
    /// its file stands for it.
    const LILYPAD: (&str, &str) = ("Lilypad-Vault", "lilypad-linux");

    pub fn look(list: &[String]) -> Programs {
        let windows = hyprland::windows();
        Programs {
            are_known: windows.is_some(),
            open: sources(windows.iter().flatten().filter_map(Window::program)),
            suggested: sources(managers()),
            listed: sources(list.iter().cloned()),
        }
    }

    fn managers() -> impl Iterator<Item = String> {
        let lilypad = apps_dir()
            .ok()
            .filter(|apps| apps.join(LILYPAD.0).join(LILYPAD.1).exists())
            .map(|_| LILYPAD.1.to_string());
        let others = MANAGERS.into_iter().filter_map(|(id, class)| {
            let entry = entry_of(id)?;
            Some(value_in(&entry, "StartupWMClass").unwrap_or_else(|| class.to_string()))
        });
        lilypad.into_iter().chain(others)
    }

    fn sources(classes: impl Iterator<Item = String>) -> Vec<Source> {
        // Several windows of a program are one, whatever the size of the letters.
        let mut seen = BTreeSet::new();
        let mut sources: Vec<Source> = classes
            .filter(|class| seen.insert(class.to_lowercase()))
            .map(|class| Source {
                name: name_of(&class),
                class,
            })
            .collect();
        sources.sort_by_key(|source| source.name.to_lowercase());
        sources
    }

    /// Whether a program is on the list. Hyprland and the .desktop files do not always
    /// write the same capitals.
    pub fn is_listed(list: &[String], class: &str) -> bool {
        let class = class.to_lowercase();
        list.iter().any(|listed| listed.to_lowercase() == class)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_program_is_on_the_list_by_its_whole_name() {
            let list = [
                "Bitwarden".to_string(),
                "org.keepassxc.KeePassXC".to_string(),
            ];
            assert!(is_listed(&list, "bitwarden") && is_listed(&list, "Bitwarden"));
            assert!(is_listed(&list, "org.keepassxc.keepassxc"));
            assert!(!is_listed(&list, "bitwarden-helper") && !is_listed(&list, ""));
            assert!(!is_listed(&[], "bitwarden"));
        }

        #[test]
        fn a_program_with_several_windows_is_there_once() {
            let classes = ["zeta", "Alpha", "alpha", "zeta"].map(str::to_string);
            let names: Vec<_> = sources(classes.into_iter())
                .into_iter()
                .map(|it| it.name)
                .collect();
            assert_eq!(names, ["Alpha", "Zeta"]);
        }
    }
}
