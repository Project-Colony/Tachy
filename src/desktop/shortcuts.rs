//! The lines that bind a key to Tachy and that start its daemon, for the
//! desktop in use. Tachy shows them and changes no configuration by itself.

use colony_ui::paths::locate;
use std::path::Path;

/// What Tachy proposes a shortcut for. The keys are free on the desktops looked
/// at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    /// Opens the hand and closes it.
    Toggle,
    Skip,
    /// For ten minutes.
    Pause,
    /// Every copy joins a pile.
    Collect,
    /// Pastes the next card of it.
    Next,
}

impl Shortcut {
    /// Held with Super.
    fn modifier(self) -> &'static str {
        match self {
            Self::Toggle => "Shift",
            Self::Skip | Self::Collect | Self::Next => "Ctrl",
            Self::Pause => "Alt",
        }
    }

    fn key(self) -> char {
        match self {
            Self::Toggle | Self::Skip | Self::Pause => 'V',
            Self::Collect => 'B',
            Self::Next => 'N',
        }
    }

    fn arguments(self) -> &'static [&'static str] {
        match self {
            Self::Toggle => &["toggle"],
            // A shortcut has no terminal to say what became of it.
            Self::Skip => &["skip", "--notify"],
            Self::Pause => &["pause", "10m", "--notify"],
            Self::Collect => &["collect", "--notify"],
            Self::Next => &["next", "--notify"],
        }
    }

    pub fn keys(self) -> String {
        format!("Super+{}+{}", self.modifier(), self.key())
    }
}

/// The name of the surface of the hand, for the rules of a desktop.
pub const NAMESPACE: &str = "tachy";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Desktop {
    HyprlandLua,
    /// Its older configuration file.
    HyprlandConf,
    Sway,
    Niri,
    /// One where shortcuts are set in a window: KDE Plasma, COSMIC.
    Other,
}

impl Desktop {
    pub fn current() -> Self {
        let is_set = |name| std::env::var_os(name).is_some();
        if is_set("HYPRLAND_INSTANCE_SIGNATURE") {
            // `<config>/Colony/Tachy`, two folders below the config root.
            let is_old = locate::config_dir(crate::NAME).is_ok_and(|config| {
                config.ancestors().nth(2).is_some_and(|root| {
                    let folder = root.join("hypr");
                    folder.join("hyprland.conf").exists() && !folder.join("hyprland.lua").exists()
                })
            });
            if is_old {
                Self::HyprlandConf
            } else {
                Self::HyprlandLua
            }
        } else if is_set("SWAYSOCK") {
            Self::Sway
        } else if is_set("NIRI_SOCKET") {
            Self::Niri
        } else {
            Self::Other
        }
    }

    /// The file that holds the keys, as the user would write its name.
    pub fn file(self) -> Option<&'static str> {
        match self {
            Self::HyprlandLua => Some("~/.config/hypr/hyprland.lua"),
            Self::HyprlandConf => Some("~/.config/hypr/hyprland.conf"),
            Self::Sway => Some("~/.config/sway/config"),
            Self::Niri => Some("~/.config/niri/config.kdl"),
            Self::Other => None,
        }
    }

    /// What binds the keys: a line for the file, or the command alone.
    pub fn bind(self, shortcut: Shortcut, program: &Path) -> String {
        let command = format!("{} {}", word(program), shortcut.arguments().join(" "));
        let (modifier, key) = (shortcut.modifier(), shortcut.key());
        match self {
            Self::HyprlandLua => format!(
                "hl.bind(\"SUPER + {} + {key}\", hl.dsp.exec_cmd(\"{}\"))",
                modifier.to_uppercase(),
                in_text(&command)
            ),
            // "#" starts a comment there, even inside a command.
            Self::HyprlandConf => format!(
                "bind = SUPER {}, {key}, exec, {}",
                modifier.to_uppercase(),
                command.replace('#', "##")
            ),
            Self::Sway => {
                let key = key.to_ascii_lowercase();
                format!("bindsym Mod4+{modifier}+{key} exec {command}")
            }
            Self::Niri => {
                let words = shortcut.arguments().iter();
                format!(
                    "Mod+{modifier}+{key} {{ spawn \"{}\"{}; }}",
                    in_text(&program.to_string_lossy()),
                    words.map(|it| format!(" \"{it}\"")).collect::<String>()
                )
            }
            Self::Other => command,
        }
    }

    /// What starts the daemon with the session, where systemd does not.
    pub fn start(self, program: &Path) -> String {
        let command = format!("{} daemon", word(program));
        match self {
            Self::HyprlandLua => format!(
                "hl.on(\"hyprland.start\", function() hl.exec_cmd(\"{}\") end)",
                in_text(&command)
            ),
            Self::HyprlandConf => format!("exec-once = {}", command.replace('#', "##")),
            Self::Sway => format!("exec {command}"),
            Self::Niri => format!(
                "spawn-at-startup \"{}\" \"daemon\"",
                in_text(&program.to_string_lossy())
            ),
            Self::Other => command,
        }
    }

    /// What leaves the hand out of a shared screen, where the desktop can.
    pub fn hide_from_sharing(self) -> Option<String> {
        match self {
            Self::HyprlandLua => Some(format!(
                "hl.layer_rule({{ match = {{ namespace = \"{NAMESPACE}\" }}, no_screen_share = true }})"
            )),
            Self::Niri => Some(format!(
                "layer-rule {{ match namespace=\"^{NAMESPACE}$\"; block-out-from \"screen-capture\"; }}"
            )),
            _ => None,
        }
    }
}

/// A path as one word for a shell.
fn word(path: &Path) -> String {
    let path = path.to_string_lossy();
    let is_plain = |letter: char| letter.is_ascii_alphanumeric() || "/._-+".contains(letter);
    if path.chars().all(is_plain) {
        path.into_owned()
    } else {
        format!("'{}'", path.replace('\'', r"'\''"))
    }
}

/// Inside the double quotes of a configuration file.
fn in_text(text: &str) -> String {
    text.replace('\\', r"\\").replace('"', "\\\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Desktop; 5] = [
        Desktop::HyprlandLua,
        Desktop::HyprlandConf,
        Desktop::Sway,
        Desktop::Niri,
        Desktop::Other,
    ];

    #[test]
    fn each_desktop_gets_its_own_lines() {
        let program = Path::new("/apps/tachy");
        assert_eq!(
            ALL.map(|desktop| desktop.bind(Shortcut::Toggle, program)),
            [
                "hl.bind(\"SUPER + SHIFT + V\", hl.dsp.exec_cmd(\"/apps/tachy toggle\"))",
                "bind = SUPER SHIFT, V, exec, /apps/tachy toggle",
                "bindsym Mod4+Shift+v exec /apps/tachy toggle",
                "Mod+Shift+V { spawn \"/apps/tachy\" \"toggle\"; }",
                "/apps/tachy toggle",
            ]
        );
        assert_eq!(
            ALL.map(|desktop| desktop.bind(Shortcut::Pause, program)),
            [
                "hl.bind(\"SUPER + ALT + V\", hl.dsp.exec_cmd(\"/apps/tachy pause 10m --notify\"))",
                "bind = SUPER ALT, V, exec, /apps/tachy pause 10m --notify",
                "bindsym Mod4+Alt+v exec /apps/tachy pause 10m --notify",
                "Mod+Alt+V { spawn \"/apps/tachy\" \"pause\" \"10m\" \"--notify\"; }",
                "/apps/tachy pause 10m --notify",
            ]
        );
        assert_eq!(
            ALL.map(|desktop| desktop.bind(Shortcut::Next, program)),
            [
                "hl.bind(\"SUPER + CTRL + N\", hl.dsp.exec_cmd(\"/apps/tachy next --notify\"))",
                "bind = SUPER CTRL, N, exec, /apps/tachy next --notify",
                "bindsym Mod4+Ctrl+n exec /apps/tachy next --notify",
                "Mod+Ctrl+N { spawn \"/apps/tachy\" \"next\" \"--notify\"; }",
                "/apps/tachy next --notify",
            ]
        );
        assert_eq!(
            ALL.map(|desktop| desktop.start(program)),
            [
                "hl.on(\"hyprland.start\", function() hl.exec_cmd(\"/apps/tachy daemon\") end)",
                "exec-once = /apps/tachy daemon",
                "exec /apps/tachy daemon",
                "spawn-at-startup \"/apps/tachy\" \"daemon\"",
                "/apps/tachy daemon",
            ]
        );
    }

    #[test]
    fn a_folder_with_spaces_and_quotes_is_still_one_word() {
        let program = Path::new("/home/ada/L'app \"une\"/tachy");
        let line = Desktop::HyprlandLua.bind(Shortcut::Toggle, program);
        assert!(line.contains(r#"exec_cmd("'/home/ada/L'\\''app \"une\"/tachy' toggle")"#));
        let line = Desktop::HyprlandConf.start(Path::new("/a #1/tachy"));
        assert_eq!(line, "exec-once = '/a ##1/tachy' daemon");
    }
}
