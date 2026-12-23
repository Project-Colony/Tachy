//! The programs whose copies are never read: those of the user's list, and those
//! that can go in it.

use super::control::Windows;
#[cfg(target_os = "linux")]
pub use linux::{is_listed, look, name_of};

/// A program that is on the list, or can go there.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Program {
    pub name: String,
    /// What the list has of it.
    pub class: String,
    /// Every class that its windows can have, in small letters. The one of X11 is
    /// often not the one of Wayland.
    pub classes: Vec<String>,
}

impl Program {
    pub fn is_on(&self, list: &[String]) -> bool {
        list.iter().any(|class| self.has(class))
    }

    pub fn has(&self, class: &str) -> bool {
        self.classes.contains(&class.to_lowercase())
    }
}

/// What can be added to the list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Programs {
    /// What this process, which is not the daemon, can know. Without
    /// [`Windows::Known`] nobody can tell which program copies.
    pub windows: Windows,
    /// Those that have a window now, in the order of their names.
    pub open: Vec<Program>,
    /// Password managers that are installed.
    pub suggested: Vec<Program>,
    /// Those of the user's list, for their names.
    pub listed: Vec<Program>,
}

#[cfg(target_os = "linux")]
mod linux {
    use super::{Program, Programs};
    use crate::engine::hyprland::{self, Window};
    use crate::engine::origin::{self, entry_of, value_in};
    use colony_ui::paths::locate::apps_dir;
    use std::collections::BTreeSet;

    /// The content of a .desktop file, by its name.
    type Entries<'a> = &'a dyn Fn(&str) -> Option<String>;

    struct Manager {
        name: &'static str,
        /// The names of its .desktop files, and the classes of its windows. One list
        /// for both, because a window on Wayland takes the name of the file.
        classes: &'static [&'static str],
    }

    const MANAGERS: [Manager; 2] = [
        Manager {
            name: "KeePassXC",
            classes: &["org.keepassxc.KeePassXC", "keepassxc"],
        },
        Manager {
            name: "Bitwarden",
            classes: &["Bitwarden", "bitwarden-desktop", "com.bitwarden.desktop"],
        },
    ];
    /// Lilypad, where Colony installs it. Its windows have no class, so the name of
    /// its file stands for it.
    const LILYPAD: (&str, &str) = ("Lilypad-Vault", "lilypad-linux");

    impl Manager {
        /// As the packages of the distributions write it.
        fn entries(&self, entries: Entries<'_>) -> Vec<String> {
            let small = self.classes.iter().map(|class| class.to_lowercase());
            let names: BTreeSet<String> = (self.classes.iter().map(|class| class.to_string()))
                .chain(small)
                .collect();
            names.iter().filter_map(|name| entries(name)).collect()
        }

        /// This program, with `class` to stand for it on the list.
        fn program(&self, class: &str, entries: Entries<'_>) -> Program {
            let said = self.entries(entries);
            let said = said.iter().filter_map(|it| value_in(it, "StartupWMClass"));
            let known = self.classes.iter().map(|class| class.to_string());
            let classes: BTreeSet<String> = known
                .chain(said)
                .map(|class| class.to_lowercase())
                .collect();
            Program {
                name: self.name.to_string(),
                class: class.to_string(),
                classes: classes.into_iter().collect(),
            }
        }
    }

    pub fn look(list: &[String]) -> Programs {
        Programs {
            windows: hyprland::windows_known(),
            open: programs(
                hyprland::windows()
                    .iter()
                    .flatten()
                    .filter_map(Window::program),
                &entry_of,
            ),
            suggested: suggested(has_lilypad(), &entry_of),
            listed: programs(list.iter().cloned(), &entry_of),
        }
    }

    fn has_lilypad() -> bool {
        apps_dir().is_ok_and(|apps| apps.join(LILYPAD.0).join(LILYPAD.1).exists())
    }

    /// The password managers that are installed, each of them once.
    fn suggested(has_lilypad: bool, entries: Entries<'_>) -> Vec<Program> {
        let installed = MANAGERS.iter().filter(|it| !it.entries(entries).is_empty());
        let classes = installed.map(|it| it.classes[0]);
        let lilypad = has_lilypad.then_some(LILYPAD.1);
        programs(classes.chain(lilypad).map(str::to_string), entries)
    }

    /// The program that has windows of this class.
    fn program_of(class: &str, entries: Entries<'_>) -> Program {
        let managers = MANAGERS.iter().map(|it| it.program(class, entries));
        managers
            .into_iter()
            .find(|program| program.has(class))
            .unwrap_or_else(|| Program {
                name: origin::name_of(class),
                class: class.to_string(),
                classes: vec![class.to_lowercase()],
            })
    }

    pub fn name_of(class: &str) -> String {
        program_of(class, &entry_of).name
    }

    fn programs(classes: impl Iterator<Item = String>, entries: Entries<'_>) -> Vec<Program> {
        let mut programs: Vec<Program> = Vec::new();
        for class in classes {
            // Several windows of a program are one, whatever the size of the letters.
            if !programs.iter().any(|program| program.has(&class)) {
                programs.push(program_of(&class, entries));
            }
        }
        programs.sort_by_key(|program| program.name.to_lowercase());
        programs
    }

    /// Whether a program is on the list, under this class or another one of its own.
    pub fn is_listed(list: &[String], class: &str) -> bool {
        program_of(class, &entry_of).is_on(list)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn list(classes: &[&str]) -> Vec<String> {
            classes.iter().map(|class| class.to_string()).collect()
        }

        /// The .desktop files that the programs come with.
        fn installed(id: &str) -> Option<String> {
            let entry = match id {
                // 2.7.10. Its class on Wayland is the name of the file.
                "org.keepassxc.KeePassXC" => "Name=KeePassXC\nStartupWMClass=keepassxc",
                // Of Flathub, then of the .deb and of Arch Linux.
                "com.bitwarden.desktop" => "Name=Bitwarden\nStartupWMClass=com.bitwarden.desktop",
                "bitwarden" => "Name=Bitwarden\nStartupWMClass=Bitwarden",
                _ => return None,
            };
            Some(format!("[Desktop Entry]\n{entry}\n"))
        }

        #[test]
        fn one_suggestion_stands_for_every_window_of_a_password_manager() {
            let found = suggested(true, &installed);
            let names: Vec<_> = found.iter().map(|it| it.name.as_str()).collect();
            assert_eq!(names, ["Bitwarden", "KeePassXC", "Lilypad"]);
            for (program, classes) in found.iter().zip([
                &["Bitwarden", "bitwarden", "com.bitwarden.desktop"][..],
                &["org.keepassxc.KeePassXC", "keepassxc", "KeePassXC"],
                &["lilypad-linux"],
            ]) {
                for class in classes {
                    let on = list(&[&program.class]);
                    assert!(is_listed(&on, class), "{class} by {}", program.class);
                    // The other way round: added while its window was open.
                    assert!(program.is_on(&list(&[class])), "{class}");
                    assert_eq!(program_of(class, &installed).name, program.name);
                }
                assert!(!is_listed(&list(&[&program.class]), "firefox"));
            }
            assert_eq!(suggested(false, &|_| None), []);
        }

        #[test]
        fn a_class_that_only_the_desktop_file_says_is_known_too() {
            let odd = |id: &str| {
                let entry = "[Desktop Entry]\nName=Bitwarden\nStartupWMClass=bitwarden-electron\n";
                (id == "bitwarden").then(|| entry.to_string())
            };
            let found = suggested(false, &odd);
            assert_eq!(found.len(), 1);
            assert!(found[0].has("Bitwarden-Electron"));
            assert!(program_of("bitwarden-electron", &odd).is_on(&list(&["Bitwarden"])));
        }

        #[test]
        fn a_program_is_on_the_list_by_its_whole_name() {
            let on = list(&["Firefox", "org.keepassxc.KeePassXC"]);
            assert!(is_listed(&on, "firefox") && is_listed(&on, "Firefox"));
            assert!(is_listed(&on, "org.keepassxc.keepassxc"));
            assert!(!is_listed(&on, "firefox-helper") && !is_listed(&on, ""));
            assert!(!is_listed(&[], "firefox"));
        }

        #[test]
        fn a_program_with_several_windows_is_there_once() {
            let classes = [
                "zeta",
                "Alpha",
                "alpha",
                "keepassxc",
                "org.keepassxc.KeePassXC",
            ];
            let names: Vec<_> = programs(classes.into_iter().map(str::to_string), &|_| None)
                .into_iter()
                .map(|it| it.name)
                .collect();
            assert_eq!(names, ["Alpha", "KeePassXC", "Zeta"]);
        }
    }
}
