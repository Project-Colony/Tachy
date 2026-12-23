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
    // The hand
    ("key_shift", "Shift"),
    ("search_hint", "Type to search"),
    ("search_steps", "Three steps to begin"),
    ("search_verbatim", "The next key is written here"),
    ("search_none", "no card"),
    ("search_one", "1 card"),
    ("search_many", "{count} cards"),
    ("hint_paste", "Enter copies, Shift+Enter pastes"),
    ("hint_copy", "Enter copies"),
    ("hint_steps", "Arrows move, Enter does it"),
    ("hint_close", "Escape closes"),
    ("hint_search_end", "Escape ends the search"),
    ("hint_page", "Escape goes back to the cards"),
    ("hand_empty", "Copy something and its card appears here."),
    (
        "hand_nothing_found",
        "No card holds “{words}”. Escape shows them all.",
    ),
    (
        "hand_no_answer",
        "Tachy is open already and does not answer.",
    ),
    (
        "no_data_folder",
        "this system has no folder for the data of the user",
    ),
    ("retry", "Try again"),
    ("start", "Start"),
    ("resume", "Resume"),
    ("pause", "Pause"),
    ("copy", "Copy"),
    ("copied", "Copied"),
    ("copied_line", "It is on the clipboard."),
    ("apply", "Apply"),
    ("cancel", "Cancel"),
    ("clear", "Clear"),
    ("delete", "Delete"),
    (
        "delete_pinned",
        "This card is pinned. Do it once more to delete it.",
    ),
    (
        "paste_failed",
        "The card is on the clipboard, but it was not pasted: another window has the keyboard. Paste it yourself.",
    ),
    // What the line on the right says
    ("state_stopped", "Nothing is recorded: Tachy is stopped."),
    ("state_unread", "The cards could not be read."),
    ("state_paused", "Paused: nothing is recorded."),
    (
        "state_not_offered",
        "Nothing is recorded: this desktop does not allow it.",
    ),
    (
        "state_preferences_unread",
        "The preferences cannot be read, so more cards are kept.",
    ),
    (
        "state_lock_unknown",
        "Nothing says when the session is locked, so the history will not be cleared then.",
    ),
    (
        "not_kept_secret",
        "The last copy was not kept: it is marked secret.",
    ),
    (
        "not_kept_paused",
        "The last copy was not kept: it was made during the pause.",
    ),
    (
        "not_kept_other_kind",
        "The last copy was not kept: it is neither text, nor a picture, nor files.",
    ),
    (
        "not_kept_too_large",
        "The last copy was not kept: it is larger than {limit}.",
    ),
    (
        "not_kept_no_answer",
        "The last copy was not kept: its program did not send it in time.",
    ),
    // The cards
    ("kind_text", "text"),
    ("kind_lines", "{count} lines"),
    ("kind_link", "link"),
    ("kind_colour", "colour"),
    ("kind_file", "file"),
    ("kind_files", "{count} files"),
    ("files_lost", "not there any more"),
    ("files_some_lost", "{count} not there any more"),
    ("picture_without_name", "Picture"),
    ("picture_damaged", "damaged"),
    ("age_now", "now"),
    ("age_minutes", "{count} min"),
    ("age_hours", "{count} h"),
    ("age_days", "{count} d"),
    ("size_bytes", "{number} bytes"),
    ("size_kilobytes", "{number} kB"),
    ("size_megabytes", "{number} MB"),
    ("size_gigabytes", "{number} GB"),
    // The first steps
    ("step_start", "Follow the clipboard"),
    (
        "step_start_words",
        "{name} starts with the session and keeps your copies for a day, on this computer only.",
    ),
    (
        "step_start_line",
        "systemd is not running here. Add this line to {file} to start with the session.",
    ),
    (
        "step_start_command",
        "systemd is not running here. Have your desktop run this command when the session starts.",
    ),
    ("step_starting", "Starting…"),
    ("step_started", "Tachy is listening"),
    ("step_not_here", "Not on this desktop"),
    (
        "step_shortcut_line",
        "This key opens the hand. Its line goes into {file}.",
    ),
    (
        "step_shortcut_command",
        "Give this command to a shortcut of your desktop: it opens and closes the hand.",
    ),
    ("step_secrets", "Passwords"),
    (
        "step_secrets_words",
        "A secret that its program marks is not read. Some programs mark nothing.",
    ),
    ("step_secrets_action", "Learn more"),
    (
        "start_failed",
        "Tachy did not start. The reason is in its log, see About in Preferences.",
    ),
    ("service_failed", "The service cannot be changed: {error}"),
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
    ("preferences_cat_history", "History"),
    ("preferences_cat_privacy", "Privacy"),
    ("preferences_cat_shortcuts", "Shortcuts"),
    ("preferences_section_startup", "Startup"),
    ("startup_session", "Start with the session"),
    (
        "startup_session_desc",
        "{name} follows the clipboard as a systemd service. Turning this off stops the recording too.",
    ),
    ("startup_running", "Tachy follows the clipboard."),
    (
        "history_desc",
        "What is kept, and for how long. Pinned cards are outside these limits.",
    ),
    ("history_hours", "Duration"),
    (
        "history_hours_desc",
        "A card that is older is deleted. Taking it gives it a new day.",
    ),
    ("history_items", "Number of cards"),
    ("history_items_desc", "The oldest ones go first."),
    ("history_item_size", "Largest copy"),
    (
        "history_item_size_desc",
        "A larger copy is not kept, and the hand says so.",
    ),
    ("history_total_size", "Room for all of them"),
    (
        "history_total_size_desc",
        "The oldest ones make room for a new one.",
    ),
    (
        "history_lowered",
        "{count} cards are over this limit and will be deleted.",
    ),
    (
        "history_lowered_one",
        "1 card is over this limit and will be deleted.",
    ),
    (
        "history_space",
        "On the disk: {history} for the history, {pins} for the pinned cards.",
    ),
    ("duration_hours", "{count} hours"),
    ("duration_hours_one", "1 hour"),
    ("duration_days", "{count} days"),
    ("duration_days_one", "1 day"),
    (
        "privacy_desc",
        "What Tachy reads, what it leaves alone and what it forgets.",
    ),
    (
        "privacy_lock",
        "Clear the history when the session is locked",
    ),
    ("privacy_lock_desc", "Pinned cards stay."),
    ("privacy_pause", "Recording"),
    (
        "privacy_pause_desc",
        "A pause lasts until you end it, even after a restart.",
    ),
    (
        "privacy_paused",
        "Paused: nothing is recorded until you resume.",
    ),
    ("privacy_clear", "Clear the history"),
    (
        "privacy_clear_desc",
        "Deletes every card that is not pinned.",
    ),
    (
        "privacy_clear_sure",
        "Delete {count} cards? They cannot come back.",
    ),
    (
        "privacy_clear_sure_one",
        "Delete 1 card? It cannot come back.",
    ),
    (
        "privacy_secrets",
        "{name} does not read a copy that its program marks as secret. KeePassXC and the private windows of Firefox set this mark. {name} cannot recognise a password that is not marked, and keeps it like any text: pause the recording before, or delete its card.",
    ),
    ("privacy_disk", "On the disk"),
    (
        "privacy_disk_desc",
        "The cards are not encrypted. Other users of this computer cannot read them; a program that runs under your account can. On btrfs, a deleted card can stay on the disk until its room is used again. {name} sends nothing: it has no network code.",
    ),
    (
        "shortcuts_desc",
        "The key that opens the hand, and those that work in it.",
    ),
    ("shortcut_open", "Open and close the hand"),
    (
        "shortcut_line",
        "{keys}: this line goes into {file}. Tachy never changes that file.",
    ),
    (
        "shortcut_command",
        "Give this command to a shortcut in the settings of your desktop, {keys} for example.",
    ),
    ("shortcut_sharing", "Hide the hand from a shared screen"),
    (
        "shortcut_sharing_desc",
        "With this line, whoever watches your screen does not see the cards.",
    ),
    ("shortcut_keys", "In the hand"),
    ("keys_letters", "Letters"),
    ("keys_letters_do", "Search, without capitals or accents"),
    ("keys_move", "Left, Right, wheel"),
    (
        "keys_move_do",
        "Raise the next card. Page Up and Page Down move by five",
    ),
    ("keys_ends", "Home, End"),
    ("keys_ends_do", "The last copy, and the oldest one"),
    ("keys_enter", "Enter"),
    ("keys_enter_do", "Copy the raised card and close"),
    ("keys_paste", "Shift+Enter"),
    (
        "keys_paste_do",
        "The same, then paste it into the window below",
    ),
    ("keys_digit", "1 to 9"),
    (
        "keys_digit_do",
        "Take this card, by the place of the key, while nothing is typed",
    ),
    ("keys_alt_digit", "Alt+1 to Alt+9"),
    ("keys_alt_digit_do", "Take this card, during a search too"),
    ("keys_verbatim", "Ctrl+F"),
    (
        "keys_verbatim_do",
        "Write the next key in the search, even a digit",
    ),
    ("keys_pin", "Ctrl+P"),
    ("keys_pin_do", "Pin the raised card, or unpin it"),
    ("keys_delete", "Shift+Delete"),
    ("keys_delete_do", "Delete the raised card"),
    ("keys_word", "Ctrl+Backspace"),
    ("keys_word_do", "Erase the last word of the search"),
    ("keys_tab", "Tab"),
    ("keys_tab_do", "Go to the buttons, which Enter presses"),
    ("keys_preferences", "Ctrl+,"),
    ("keys_preferences_do", "Open Preferences"),
    ("keys_escape", "Escape"),
    ("keys_escape_do", "End the search, then close"),
    (
        "preferences_about_desc",
        "Clipboard history for text, pictures and files.",
    ),
    ("preferences_about_version", "Version {version}"),
    ("preferences_about_license", "License: GPL-3.0-or-later"),
    ("preferences_about_source", "Source code: {url}"),
    ("preferences_about_file", "Preferences file: {path}"),
    ("preferences_about_data", "Cards: {path}"),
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
