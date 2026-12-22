//! English, the canonical strings. A new key starts here, then goes to fr.rs.

pub(super) const STRINGS: &[(&str, &str)] = &[
    // Command line
    (
        "usage",
        "Usage: {bin} [COMMAND]\n\n\
         Commands:\n\
         \x20 toggle         Open {name}, or close it (the same as no command)\n\
         \x20 daemon         Follow the clipboard until the session ends\n\
         \x20 pause          Stop recording\n\
         \x20 resume         Record again\n\
         \x20 clear          Delete the history, except the pinned cards\n\n\
         Options:\n\
         \x20 -h, --help     Print this help and exit\n\
         \x20 -V, --version  Print the version and exit",
    ),
    ("unknown_argument", "Unknown argument: {arg}"),
    ("cli_paused", "Recording is paused."),
    ("cli_resumed", "Recording again."),
    (
        "cli_cleared",
        "The history is empty. The pinned cards are still there.",
    ),
    // What the engine refuses
    (
        "refusal_not_running",
        "{name} is not following the clipboard: its service is stopped. Start it in Preferences, or with \"tachy daemon\".",
    ),
    (
        "refusal_no_answer",
        "{name} got no answer in time. Try again in a moment.",
    ),
    (
        "refusal_no_card",
        "This card is not in the history any more.",
    ),
    (
        "refusal_not_on_this_system",
        "{name} follows the clipboard on Linux only for now.",
    ),
    (
        "storage_disk_full",
        "The disk is full, so new copies are not kept. The cards you have are safe.",
    ),
    (
        "storage_read_only",
        "{name} is not allowed to write in its folder, so new copies are not kept.",
    ),
    (
        "storage_too_recent",
        "This history was made by a more recent version of {name}. Update the program to read it.",
    ),
    (
        "storage_other",
        "The history cannot be read or written: {detail}",
    ),
    // Why the daemon stops
    (
        "stop_already_running",
        "{name} is following the clipboard already.",
    ),
    (
        "stop_not_offered",
        "This desktop does not let a program follow the clipboard. {name} works on Hyprland, and on the other desktops that have ext-data-control or wlr-data-control. GNOME has neither.",
    ),
    (
        "stop_no_desktop",
        "No Wayland desktop was found. Start {name} from the session.",
    ),
    (
        "stop_desktop_gone",
        "The desktop has closed the connection.",
    ),
    (
        "stop_session",
        "The folder of the session (XDG_RUNTIME_DIR) cannot be used: {detail}",
    ),
    // Sidebar
    ("nav_sections", "Sections"),
    ("nav_home", "Home"),
    (
        "nav_hint",
        "Click {name} to open Preferences, Esc to close it",
    ),
    // Home
    ("home_empty", "Nothing here yet."),
    (
        "home_empty_desc",
        "This version of {name} is an empty base: only Preferences works.",
    ),
    // Preferences, beyond the shared Colony labels
    ("preferences_section_language", "Language"),
    (
        "preferences_language_desc",
        "The language of the interface. A change applies at once.",
    ),
    ("preferences_language", "Interface language"),
    (
        "preferences_language_auto_desc",
        "Automatic follows the language of your system.",
    ),
    ("preferences_language_auto", "Automatic"),
    ("preferences_language_en", "English"),
    ("preferences_language_fr", "Français"),
    (
        "preferences_about_desc",
        "An empty base so far: only Preferences works.",
    ),
    ("preferences_about_version", "Version {version}"),
    ("preferences_about_license", "License: GPL-3.0-or-later"),
    ("preferences_about_source", "Source code: {url}"),
    ("preferences_about_file", "Preferences file: {path}"),
    ("preferences_about_log", "Log file: {path}"),
    (
        "preferences_about_no_folder",
        "none, this system has no folder for it",
    ),
    (
        "preferences_save_failed",
        "Cannot save preferences: {error}",
    ),
    (
        "preferences_load_failed",
        "Cannot read the saved preferences, so the defaults are in use: {error}",
    ),
];
