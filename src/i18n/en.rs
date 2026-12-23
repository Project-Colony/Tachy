//! English, the canonical strings. A new key starts here, then goes to fr.rs.

pub(super) const STRINGS: &[(&str, &str)] = &[
    // Command line
    (
        "usage",
        "Usage: {bin} [COMMAND]\n\n\
         Commands:\n\
         \x20 toggle         Open {name}, or close it (the same as no command)\n\
         \x20 daemon         Follow the clipboard until the session ends\n\
         \x20 pause [TIME]   Stop recording, for 30s, 10m or 2h, or until resume\n\
         \x20 skip           Leave the next copy out, and no other\n\
         \x20 resume         Record again\n\
         \x20 status         Tell what is recorded, and why the last copy was not\n\
         \x20 list           List the cards, the last copied first\n\
         \x20 show ID        Write what a card holds, as it was copied\n\
         \x20 take ID        Put a card on the clipboard\n\
         \x20 collect        Open a pile, which every copy joins\n\
         \x20 next           Paste the next card of the pile\n\
         \x20 back           Go one step back in the pile\n\
         \x20 clear          Delete the history, except the pinned cards\n\
         \x20 forget TIME    Erase what was copied in the last 5m, 15m or 1h\n\n\
         Options:\n\
         \x20 --json         Write JSON (status, list)\n\
         \x20 --content      Add what each card holds (list)\n\
         \x20 --notify       Answer with a notification (pause, skip, resume, forget),\n\
         \x20                or when it fails (collect, next, back)\n\
         \x20 --plain        Leave the formatting of the text out (take, next)\n\
         \x20 --stop         End the pile (collect)\n\
         \x20 --pins         Erase the pinned cards of that time too (forget)\n\
         \x20 -h, --help     Print this help and exit\n\
         \x20 -V, --version  Print the version and exit",
    ),
    ("unknown_argument", "Unknown argument: {arg}"),
    ("argument_missing", "{command} needs {what}."),
    ("argument_time", "a time such as 30s, 10m or 2h"),
    ("argument_card", "the number of a card, from \"{bin} list\""),
    ("argument_bad", "{command}: \"{arg}\" is not {what}."),
    ("cli_paused", "Recording is paused."),
    ("cli_paused_for", "Recording is paused for {left}."),
    (
        "cli_skips",
        "The next copy will not be kept. The one after it will.",
    ),
    ("cli_taken", "The card is on the clipboard."),
    (
        "cli_collects",
        "A pile is open: every copy joins it. \"{bin} next\" pastes them one after the other, \"{bin} collect --stop\" ends it.",
    ),
    (
        "cli_pile_ended",
        "There is no pile any more. The cards stay in the history.",
    ),
    ("cli_pasted", "Pasted."),
    ("cli_next", "The next card is on the clipboard."),
    ("pile_over", "The pile is empty."),
    ("pile_left", "{count} cards are left in the pile."),
    ("tab_next", "Next to paste with {keys}"),
    ("tab_next_in_hand", "Next to paste: Ctrl+N in {name}"),
    ("tab_open", "A pile is open"),
    ("tab_open_words", "Every copy joins it"),
    ("tab_coming", "still arriving"),
    ("tab_left_out", "{count} left out"),
    ("tab_left_out_one", "1 left out"),
    ("pile_stop", "End the pile"),
    ("pile_paste_next", "Paste the next one (Ctrl+N)"),
    ("pile_copy_next", "Copy the next one (Ctrl+N)"),
    ("pile_shortcut", "See the shortcut"),
    ("pile_waits", "{count} cards in the pile"),
    ("pile_waits_one", "1 card in the pile"),
    ("pile_keys", "{keys} {does} the next one"),
    ("pile_in_hand", "Ctrl+N in {name}"),
    ("pastes", "pastes"),
    ("copies", "copies"),
    ("pile_left_one", "1 card is left in the pile."),
    (
        "cli_show_picture",
        "This card is a picture. Send it to a file: {bin} show {card} > {file}",
    ),
    ("cli_no_cards", "The history is empty."),
    (
        "status_follows",
        "Following the clipboard through {protocol}.",
    ),
    ("status_follows_unknown", "Following the clipboard."),
    (
        "status_other_version",
        "The daemon is version {version}. Restart it to use {current}.",
    ),
    (
        "status_stopped",
        "Not following the clipboard: nothing is recorded.",
    ),
    ("status_history_in_memory", "The history is in memory only."),
    (
        "status_last_none",
        "Last copy: none since the daemon started",
    ),
    ("status_last_kept", "Last copy: kept, {age}"),
    ("status_last_reading", "Last copy: still arriving, {age}"),
    ("status_last_blank", "Last copy: empty, {age}"),
    ("status_cards", "Cards: {cards} ({size})"),
    ("status_pins", "Pinned: {cards} of {most} ({size})"),
    ("status_openings", "Last openings: {times} ms"),
    ("cli_resumed", "Recording again."),
    (
        "cli_cleared",
        "The history is empty. The pinned cards are still there.",
    ),
    ("forgot", "{count} cards erased for good."),
    ("forgot_one", "1 card erased for good."),
    ("forgot_nothing", "No card of that time is left."),
    ("forgot_clipboard", "The clipboard is empty too."),
    (
        "forgot_not_clipboard",
        "The clipboard was not emptied, because recording is stopped: what it holds can still be pasted.",
    ),
    (
        "cli_forgot_not_pins",
        "{count} pinned cards of that time are still there. Add --pins to erase them.",
    ),
    (
        "cli_forgot_not_pins_one",
        "1 pinned card of that time is still there. Add --pins to erase it.",
    ),
    (
        "cli_not_running",
        "{name} is not following the clipboard: its service is stopped. Start it in Preferences, or with \"{program} daemon\".",
    ),
    // What the engine refuses
    (
        "refusal_not_running",
        "{name} cannot do it: recording is stopped.",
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
        "refusal_too_large",
        "This text is larger than {limit}, the limit for one card. Preferences can raise it.",
    ),
    (
        "refusal_paused",
        "Recording is paused already: no copy is read before it resumes.",
    ),
    (
        "refusal_nothing_to_undo",
        "There is no deleted card to bring back any more: the 10 seconds are over.",
    ),
    (
        "refusal_no_pile",
        "No pile is waiting: there is nothing to paste.",
    ),
    (
        "refusal_pile_coming",
        "The next copy is still arriving. Try again in a moment.",
    ),
    (
        "refusal_pile_at_start",
        "Nothing of the pile was pasted yet.",
    ),
    (
        "refusal_no_window",
        "No window took the card, so the pile did not move on. Click in the window, then try again.",
    ),
    (
        "refusal_not_on_this_system",
        "{name} follows the clipboard on Linux only for now.",
    ),
    (
        "storage_disk_full",
        "The disk is full. The cards you have are safe.",
    ),
    (
        "storage_memory_full",
        "There is no room left in memory. The cards you have are safe.",
    ),
    (
        "storage_read_only",
        "{name} is not allowed to write in its folder.",
    ),
    (
        "storage_too_recent",
        "This history was made by a more recent version of {name}. Update the program to read it.",
    ),
    (
        "storage_lost",
        "The history file is damaged or gone. {name} begins a new one when recording starts, with the cards that can still be read.",
    ),
    (
        "storage_pins_full",
        "There is no room for another pinned card: {count} cards or {size} is the limit. Unpin one first.",
    ),
    (
        "storage_other",
        "The history does not work as it should. Try again in a moment. Detail: {detail}",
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
        "stop_no_session",
        "The session has no folder of its own: XDG_RUNTIME_DIR is not set. Start {name} from the desktop.",
    ),
    (
        "stop_session",
        "The folder of the session (XDG_RUNTIME_DIR) cannot be used: {detail}",
    ),
    // The hand
    ("key_shift", "Shift"),
    ("search_hint", "Type to search"),
    ("search_hint_short", "Search"),
    ("search_steps", "Three steps to begin"),
    ("search_not_here", "Tachy does not work here"),
    ("search_verbatim", "The next key is written here"),
    ("search_none", "no card"),
    ("search_one", "1 card"),
    ("search_many", "{count} cards"),
    ("hint_paste", "Enter copies, Shift+Enter pastes"),
    ("hint_paste_first", "Enter pastes, Shift+Enter copies"),
    (
        "hint_several",
        "Ctrl+click or Shift+Right select several cards",
    ),
    ("hint_pin", "F2 names it, Ctrl+Shift+Left or Right moves it"),
    ("hint_name", "Enter keeps the name, Escape changes nothing"),
    ("hint_copy", "Enter copies"),
    ("hint_steps", "Arrows move, Enter does it"),
    ("hint_button", "Enter presses the button"),
    ("hint_close", "Escape closes"),
    (
        "lift_first",
        "1 selected card. Shift and an arrow add others",
    ),
    (
        "lift_lines",
        "Enter {enter} {count} texts, each on its line",
    ),
    (
        "lift_spaces",
        "Enter {enter} {count} texts, with spaces between",
    ),
    (
        "lift_commas",
        "Enter {enter} {count} texts, with commas between",
    ),
    (
        "lift_tabs",
        "Enter {enter} {count} texts, with tabs between",
    ),
    (
        "lift_one_by_one",
        "Enter {enter} the 1st of {count} texts, {keys} {does} the rest",
    ),
    (
        "lift_pile",
        "Enter {enter} the 1st of {count} cards, {keys} {does} the rest",
    ),
    ("lift_to_pile", "Enter adds {count} cards to the open pile"),
    (
        "lift_apart",
        "Enter {enter} this card alone. {count} selected cards wait",
    ),
    (
        "lift_apart_one",
        "Enter {enter} this card alone. 1 selected card waits",
    ),
    ("lift_files", "Enter {enter} {count} files together"),
    ("lift_lost", "{count} are gone and left out"),
    ("lift_lost_one", "1 is gone and left out"),
    ("lift_joint", "Separate differently (Ctrl+J)"),
    (
        "lift_digit",
        "Cards are selected: Enter takes them, Escape clears the selection.",
    ),
    ("lift_no_file", "None of these files is there any more."),
    ("hint_search_end", "Escape ends the search"),
    (
        "hint_search",
        "Alt+2 takes card 2, Up enlarges, /image filters",
    ),
    (
        "hint_search_few",
        "Enter {does}, Up enlarges, /image filters",
    ),
    ("hint_filters", "/image  /link  /file  /colour  /pinned"),
    ("name_lead", "Name:"),
    ("forget_lead", "Erase:"),
    ("forget_lead_pins", "Pinned cards:"),
    ("forget_5", "5 min"),
    ("forget_15", "15 min"),
    ("forget_60", "1 h"),
    ("forget_all", "All but the pinned ones"),
    ("forget_all_short", "All but pinned"),
    ("forget_not_pins", "Keep them"),
    ("forget_pins_too", "Erase them too"),
    ("forget_enter", "Erase (Enter)"),
    ("forget_close", "Close (Enter)"),
    ("forget_cards", "{count} cards, for good"),
    ("forget_cards_one", "1 card, for good"),
    ("forget_pins", "{count} pinned cards to erase"),
    ("forget_pins_one", "1 pinned card to erase"),
    ("forget_some", "{count} cards to erase"),
    ("forget_some_one", "1 card to erase"),
    ("forget_pins_among", "{count} of them pinned"),
    ("forget_pins_among_one", "1 of them pinned"),
    ("forget_pins_kept", "{count} pinned cards kept"),
    ("forget_pins_kept_one", "1 pinned card kept"),
    ("forget_nothing_else", "nothing to erase"),
    ("forget_kept_all", "Nothing was erased."),
    ("forget_only_pins", "Only pinned cards are of that time"),
    (
        "forget_no_card",
        "No card, but a copy left out or just deleted",
    ),
    ("forget_nothing", "Nothing was copied in that time"),
    ("forget_choose", "Choose (Ctrl+H)"),
    ("hand_empty", "Copy something and its card appears here."),
    (
        "hand_nothing_found",
        "No card holds “{words}”. Escape shows them all.",
    ),
    (
        "hand_nothing_found_in_starts",
        "Nothing found for “{words}”, but the end of long texts was not read. Escape shows all.",
    ),
    (
        "hand_nothing_of_kind",
        "There is no card of this kind. Escape shows them all.",
    ),
    (
        "hand_cannot_search",
        "The texts could not be read, so the search finds nothing. Escape shows all the cards.",
    ),
    (
        "hand_no_answer",
        "Tachy is open already and does not answer.",
    ),
    (
        "hand_cannot_open",
        "Tachy could not open: the desktop did not show its window. Try again, or log out and back in.",
    ),
    (
        "no_data_folder",
        "this system has no folder for the data of the user",
    ),
    ("retry", "Try again"),
    ("start", "Start"),
    ("resume", "Resume"),
    ("restart", "Restart"),
    ("keep", "Keep it"),
    ("understood", "OK"),
    ("copy", "Copy"),
    ("copy_line", "Copy the line"),
    ("copy_command", "Copy the command"),
    ("copied", "Copied"),
    ("copied_line", "It is on the clipboard."),
    ("cancel", "Cancel"),
    ("back_to_cards", "Back to the cards (Escape)"),
    ("clear", "Clear"),
    ("delete", "Delete"),
    ("delete_cards", "Delete {count} cards"),
    ("delete_cards_one", "Delete 1 card"),
    ("undone", "{count} cards are back."),
    ("undone_one", "The card is back."),
    (
        "move_only_pins",
        "Only a pinned card can be moved. Ctrl+P pins this one.",
    ),
    (
        "move_not_in_a_search",
        "The pinned card beside this one is hidden by the search. Escape ends the search.",
    ),
    (
        "delete_pinned",
        "This card is pinned. Press Shift+Delete again, or click the bin again, to delete it.",
    ),
    (
        "delete_pins_among",
        "{count} of these cards are pinned. Press Shift+Delete again, or the bin, to delete them all.",
    ),
    (
        "delete_pins_among_one",
        "One of these cards is pinned. Press Shift+Delete again, or the bin, to delete them all.",
    ),
    ("sign_look", "Bring closer"),
    ("sign_look_keys", "Bring closer (Up)"),
    ("sign_back_keys", "Put back (Down)"),
    (
        "hint_close_up",
        "Left and Right change cards, Down puts it back",
    ),
    ("hint_edit", "Ctrl+Enter makes a new card, Escape leaves"),
    ("close_text", "Text"),
    ("close_letters", "{count} characters"),
    ("close_formatted", "formatting kept"),
    ("close_from", "probably from {source}"),
    ("close_page", "Page: {address}"),
    ("close_changes", "New card:"),
    (
        "picture_not_shown",
        "This picture is damaged or too large to be shown. It can still be copied and saved.",
    ),
    ("zoom_whole", "Whole"),
    ("zoom_full", "100 %"),
    ("files_in", "in {folder}"),
    ("file_folder", "folder"),
    ("file_unknown", "size unknown"),
    ("notation_this", "this card"),
    ("change_one_line", "On one line"),
    ("change_trimmed", "Without blank ends"),
    ("change_untracked", "Without tracking"),
    ("change_quoted", "Quoted for a terminal"),
    ("act_copy", "Copy (Enter)"),
    ("act_copy_shift", "Copy (Shift+Enter)"),
    ("act_copy_plain", "Without formatting (Ctrl+Enter)"),
    (
        "act_copy_plain_shift",
        "Without formatting (Ctrl+Shift+Enter)",
    ),
    ("act_edit", "Edit (Ctrl+E)"),
    ("act_save", "Save (Ctrl+S)"),
    ("act_open_link", "Open the link (Ctrl+O)"),
    ("act_open_page", "Open its page (Ctrl+O)"),
    ("act_read_text", "Copy its text (Ctrl+T)"),
    ("act_annotate", "Annotate (Ctrl+A)"),
    ("act_send", "Send (Ctrl+D)"),
    ("act_show", "Show in its folder (Ctrl+R)"),
    ("act_name", "Name (F2)"),
    ("act_pin_left", "Move left"),
    ("act_pin_right", "Move right"),
    ("edit_title", "Edit the text"),
    ("edit_keep", "Make a new card (Ctrl+Enter)"),
    ("edit_undo", "Undo (Ctrl+Z)"),
    ("edit_redo", "Redo (Ctrl+Y)"),
    ("edit_cancel", "Leave (Escape)"),
    (
        "edit_leaves",
        "Your changes are in no card yet. Press Escape again to drop them.",
    ),
    ("edit_blank", "There is no text left to make a card of."),
    ("edit_only_text", "Only a text can be edited."),
    (
        "edit_too_large",
        "This text is larger than {limit}: it can be read here, not edited.",
    ),
    ("made_card", "A new card was made. It is on the clipboard."),
    (
        "made_card_before",
        "A card was made. What you wrote since is not in it yet.",
    ),
    ("saved", "Saved: {path}"),
    ("save_failed", "The card is not saved: {reason}"),
    ("unwritten_disk_full", "the disk is full."),
    (
        "unwritten_not_allowed",
        "you are not allowed to write in its folder.",
    ),
    ("unwritten_read_only", "the disk is read-only."),
    ("unwritten_no_folder", "its folder cannot be found."),
    ("unwritten_other", "the system refused. Detail: {detail}"),
    ("save_files", "These files are on the disk already."),
    (
        "open_nothing",
        "This card comes from no page that Tachy knows.",
    ),
    (
        "read_only_pictures",
        "Only the text of a picture can be read.",
    ),
    ("read_going_on", "Reading the text of the picture…"),
    ("read_stop", "Stop (Escape)"),
    ("preparing", "Preparing the cards…"),
    (
        "read_install",
        "tesseract, which reads the text of pictures, is missing: {command}",
    ),
    (
        "read_install_yourself",
        "tesseract reads the text of pictures, and is not installed. Install it with the language that you need, then open Tachy again.",
    ),
    (
        "unread_no_language",
        "tesseract has no language to read in. Install the data of yours, then try again.",
    ),
    ("unread_no_text", "No text was found in this picture."),
    (
        "unread_no_picture",
        "This picture is damaged, or too large.",
    ),
    (
        "unread_too_long",
        "Reading took more than 20 seconds, so it was stopped.",
    ),
    ("unread_stopped", "Reading was stopped."),
    (
        "unread_failed",
        "tesseract could not read this picture. Detail: {detail}",
    ),
    ("annotate_only_pictures", "Only a picture can be annotated."),
    (
        "show_only_files",
        "Only copied files have a folder to show.",
    ),
    (
        "show_nobody",
        "This desktop has no file manager that Tachy can ask.",
    ),
    (
        "show_failed",
        "The file manager did not answer. The files are still in the card.",
    ),
    (
        "program_missing",
        "{program} was not found. Colony can install it.",
    ),
    (
        "hand_over_failed",
        "{program} did not take the card. It is still in the history.",
    ),
    (
        "open_failed",
        "The page could not be opened: no browser answered. Copy its address instead.",
    ),
    ("sign_delete_keys", "Delete (Shift+Delete)"),
    ("sign_pin", "Pin"),
    ("sign_pin_keys", "Pin (Ctrl+P)"),
    ("sign_unpin", "Unpin"),
    ("sign_unpin_keys", "Unpin (Ctrl+P)"),
    (
        "paste_failed",
        "The card is on the clipboard, but it was not pasted: another window has the keyboard. Paste it yourself.",
    ),
    // What the line on the right says
    ("state_stopped", "Recording is stopped."),
    ("state_unread", "The cards could not be read."),
    ("state_paused", "Paused: nothing is recorded."),
    (
        "state_paused_for",
        "Paused, {left} left: nothing is recorded.",
    ),
    ("state_skips", "The next copy will not be kept."),
    (
        "state_taken_back",
        "The last copy, taken back by its program, will be erased in {left} s.",
    ),
    ("state_deleted", "Card deleted, erased in {left} s."),
    (
        "state_deleted_many",
        "{count} cards deleted, erased in {left} s.",
    ),
    ("state_not_moved", "The history could not move. {reason}"),
    (
        "state_behind",
        "Tachy does not follow the clipboard any more. Start its service again.",
    ),
    ("state_restarting", "Starting again…"),
    ("state_deleted_more", "Ctrl+H erases several."),
    ("working_forget", "Erasing…"),
    ("working_move", "Moving the history…"),
    (
        "state_in_memory",
        "{reason} New ones stay in memory for this session.",
    ),
    (
        "state_rescued",
        "The history file was damaged. Cards saved from it: {count}.",
    ),
    (
        "state_not_offered",
        "Nothing is recorded: this desktop does not allow it.",
    ),
    (
        "state_preferences_unread",
        "The preferences cannot be read. In the meantime Tachy keeps more cards, and for longer.",
    ),
    (
        "state_lock_unknown",
        "Nothing says when the session is locked, so the history will not be cleared then.",
    ),
    (
        "state_overdue",
        "Cards that had to be deleted are still there. {reason}",
    ),
    ("state_no_shortcut", "No shortcut opens Tachy yet."),
    (
        "not_kept_secret",
        "The last copy was not kept: it is marked secret.",
    ),
    (
        "not_kept_paused",
        "The last copy was not kept: it was made during the pause.",
    ),
    (
        "not_kept_skipped",
        "The last copy was not kept, as you asked.",
    ),
    (
        "not_kept_deleted",
        "The last copy has no card any more: it was deleted.",
    ),
    (
        "not_kept_listed",
        "The last copy was not kept: {program} is on your list.",
    ),
    (
        "not_kept_unknown_program",
        "The last copy was not kept: nothing says whether its program is on your list.",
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
    // The first place of the hand, when the last copy has no card
    ("absent_secret", "Secret copy"),
    ("absent_secret_words", "Neither read nor kept."),
    ("absent_paused", "Not kept"),
    ("absent_paused_words", "It was copied during the pause."),
    ("absent_skipped", "Left out"),
    ("absent_skipped_words", "You asked not to keep this copy."),
    ("absent_deleted", "No card"),
    (
        "absent_deleted_words",
        "Its card was deleted. Copy it again to get another one.",
    ),
    ("absent_taken_back", "Taken back"),
    (
        "absent_taken_back_words",
        "Its program took this copy back. It will be erased in {left} s.",
    ),
    ("absent_listed", "Not read"),
    (
        "absent_listed_words",
        "{program} is on your list of programs never kept.",
    ),
    (
        "absent_unknown_program_words",
        "Hyprland did not say which program copied. It could be on your list.",
    ),
    ("absent_other_kind", "Not kept"),
    (
        "absent_other_kind_words",
        "It is neither text, nor a picture, nor files.",
    ),
    ("absent_too_large", "Too large"),
    ("absent_too_large_words", "This copy is over {limit}."),
    ("absent_no_answer", "Never arrived"),
    (
        "absent_no_answer_words",
        "The program did not send all of it. Copy it again.",
    ),
    ("absent_storage", "Not kept"),
    ("absent_reading", "Arriving"),
    (
        "absent_reading_words",
        "The program is still sending this copy.",
    ),
    ("absent_stopped", "Not recorded"),
    (
        "absent_stopped_words",
        "Tachy is stopped: what you copy now gets no card.",
    ),
    ("absent_behind", "Not recorded"),
    (
        "absent_behind_words",
        "Something was copied, and Tachy did not hear of it.",
    ),
    // The cards
    ("kind_text", "text"),
    ("kind_picture", "picture"),
    ("list_pinned", "pinned"),
    ("kind_lines", "{count} lines"),
    ("kind_link", "link"),
    ("kind_colour", "colour"),
    ("kind_file", "file"),
    ("kind_files", "{count} files"),
    ("files_lost", "not there any more"),
    ("files_some_lost", "{count} not there any more"),
    ("files_more", "and {count} more"),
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
        "{name} starts with the session and keeps your copies for {duration}, on this computer only.",
    ),
    (
        "step_start_line",
        "Without systemd: add this line to {file}.",
    ),
    (
        "step_start_command",
        "Without systemd: have your desktop run this command when the session starts.",
    ),
    ("step_starting", "Starting…"),
    ("step_started", "Tachy is listening"),
    ("step_not_here", "Not on this desktop"),
    ("step_not_on_this_system", "Not on this system"),
    (
        "step_shortcut_line",
        "This shortcut opens Tachy. Copy the line, then paste it into {file}.",
    ),
    (
        "step_shortcut_command",
        "Give this command to a shortcut of your desktop: it opens and closes Tachy.",
    ),
    ("step_secrets", "Passwords"),
    (
        "step_secrets_words",
        "Tachy does not read passwords marked as secret. Some programs do not mark them.",
    ),
    ("step_secrets_action", "Learn more"),
    ("start_failed", "Tachy did not start. {reason}"),
    ("start_see_log", "The reason may be in {path}."),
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
    (
        "startup_once_line",
        "Tachy runs for this session. This desktop does not tell systemd when a session starts: add this line to {file} for the next ones.",
    ),
    (
        "startup_once_command",
        "Tachy runs for this session. This desktop does not tell systemd when a session starts: have it run this command for the next ones.",
    ),
    ("startup_stopping", "Stopping…"),
    (
        "history_desc",
        "What is kept, and for how long. Pinned cards are outside these limits.",
    ),
    ("history_hours", "Keep texts for"),
    (
        "history_hours_desc",
        "Links and colours too. An older card is deleted. Taking it starts the time again.",
    ),
    ("history_picture_hours", "Keep pictures for"),
    ("history_picture_hours_desc", "They take the most room."),
    ("history_file_hours", "Keep lists of files for"),
    (
        "history_file_hours_desc",
        "Tachy keeps their paths, never the files themselves.",
    ),
    ("history_items", "Number of cards"),
    ("history_items_desc", "The oldest ones go first."),
    ("history_item_size", "Largest size of a copy"),
    (
        "history_item_size_desc",
        "A larger copy is not kept, and Tachy says so.",
    ),
    ("history_total_size", "Total size of the history"),
    (
        "history_total_size_desc",
        "The oldest ones make room for a new one.",
    ),
    ("history_memory", "Keep the history in memory only"),
    (
        "history_memory_desc",
        "Nothing of it is written on the disk, and it is gone when the session ends. Pinned cards stay on the disk.",
    ),
    (
        "history_memory_old",
        "What was on the disk before is erased. On btrfs the old blocks can stay until their room is used again, and a snapshot keeps them until you delete it. Memory itself can go to the swap, which is on the disk unless it is zram.",
    ),
    (
        "memory_later",
        "Tachy will move the history when recording starts.",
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
        "On the disk: {history} for the history. Pinned cards: {count} out of {most}, {pins} out of {room}.",
    ),
    (
        "history_space_in_memory",
        "In memory: {history} for the history. Pinned cards, on the disk: {count} out of {most}, {pins} out of {room}.",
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
    (
        "privacy_lock_desc",
        "Pinned cards stay. With or without this, a lock closes Tachy and ends the 10 seconds of the deleted cards.",
    ),
    ("privacy_pause", "Pause recording"),
    (
        "privacy_pause_desc",
        "Nothing is read or kept during a pause, even if Tachy starts again in between. It ends by itself after the time you choose, or when you end it.",
    ),
    ("pause_minutes", "10 min"),
    ("pause_hour", "1 h"),
    ("pause_open", "Until I resume"),
    ("privacy_skip", "One copy only"),
    (
        "privacy_skip_desc",
        "For a password that its program does not mark: the next copy leaves no card, the one after it is kept again. An empty copy counts too: some programs make one to clear the clipboard.",
    ),
    ("skip", "Skip the next copy"),
    ("privacy_programs", "Programs never kept"),
    (
        "privacy_programs_desc",
        "Nothing is read of what you copy while one of their windows has the keyboard. Tachy follows the window and cannot see which program really copies, so this list does not replace the secret mark.",
    ),
    (
        "privacy_programs_unknown",
        "This list does nothing here: only Hyprland says which window has the keyboard.",
    ),
    (
        "privacy_programs_no_answer",
        "Hyprland does not tell Tachy which window has the keyboard. As long as a program is on this list, no copy is read. Starting recording again can be enough.",
    ),
    ("programs_installed", "Installed:"),
    ("programs_open", "Open now:"),
    ("privacy_forget", "Forget the last minutes"),
    (
        "privacy_forget_desc",
        "Erases what you copied in the last 5 or 15 minutes, or in the last hour, for good. The clipboard is emptied too if its copy is of that time, but not while recording is stopped. Another clipboard history, such as the one of your desktop, keeps its own copies.",
    ),
    (
        "privacy_stopped",
        "Recording is stopped, so there is nothing to pause.",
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
        "{name} does not read a copy that its program marks as secret. KeePassXC and the private windows of Firefox set this mark. {name} cannot recognise a password that is not marked, and keeps it like any text: choose “{skip}” before you copy it, put its program on the list above, or erase the last minutes afterwards.",
    ),
    ("privacy_return", "When a program closes"),
    (
        "privacy_return_desc",
        "What a program copied leaves the clipboard when it closes. {name} puts pictures and files back. It puts a text back only when it sees that the program behind it has closed, which Hyprland alone tells. A text that an open program takes back, as password managers do, stays gone.",
    ),
    ("privacy_taken_back", "When a program takes a text back"),
    (
        "privacy_taken_back_desc",
        "Bitwarden and others clear the clipboard by copying nothing. If the copy before it was one short line, less than 5 minutes old, that you neither pinned nor used, {name} hides its card and erases it 10 seconds later. Until then, the hand has a button to keep it.",
    ),
    ("privacy_formats", "Formatting of texts"),
    (
        "privacy_formats_desc",
        "{name} keeps the HTML and RTF that come with a text, up to 1 MB each, to give them back with it. The HTML of a web page can hold things that the page does not show. {name} never draws it, and Ctrl+Enter takes the text without it.",
    ),
    ("privacy_page", "Copies from a browser"),
    (
        "privacy_page_desc",
        "Firefox and the browsers built on Chromium give the full address of the page with a copy. {name} keeps it with the card and deletes it with the card. The card shows it from close, and Ctrl+O opens it in your browser.",
    ),
    ("privacy_disk", "On the disk"),
    (
        "privacy_disk_desc",
        "The cards are not encrypted. Other users of this computer cannot read them; a program that runs under your account can. On btrfs, a deleted card can stay on the disk until its room is used again. {name} sends nothing: it has no network code.",
    ),
    (
        "shortcuts_desc",
        "The shortcuts of your desktop for Tachy, and the keys that work in it.",
    ),
    ("shortcut_open", "Open and close Tachy"),
    (
        "shortcut_line",
        "{keys}: this line goes into {file}. Tachy never changes that file.",
    ),
    (
        "shortcut_command",
        "Give this command to a shortcut in the settings of your desktop, {keys} for example.",
    ),
    ("shortcut_skip", "Leave the next copy out"),
    ("shortcut_pause", "Pause for 10 minutes"),
    (
        "shortcut_pile",
        "Copy several times, then paste in the same order",
    ),
    (
        "shortcut_pile_desc",
        "For a form with several fields: the first shortcut opens a pile, and every copy joins it. The second one pastes the next card into the window that has the keyboard. A tab at the bottom of the screen shows what is left. Cards that you select in Tachy make a pile too when they cannot be joined. The pile ends when it is empty, or after 5 minutes without use.",
    ),
    (
        "shortcut_pile_elsewhere",
        "Tachy pastes by itself on Hyprland only. Here, the second shortcut puts the card on the clipboard and you paste it.",
    ),
    ("shortcut_collect", "{keys} opens the pile:"),
    ("shortcut_next", "{keys} pastes the next card:"),
    (
        "shortcut_line_too",
        "{keys}: this line goes into the same file. A notification answers the shortcut.",
    ),
    ("shortcut_sharing", "Hide Tachy from a shared screen"),
    (
        "shortcut_sharing_desc",
        "With this line, whoever watches your screen does not see the cards. They are missing from your own screenshots too.",
    ),
    ("shortcut_enter", "Enter pastes"),
    (
        "shortcut_enter_desc",
        "Enter, a digit and a click then paste the card into the window below. Shift+Enter and Shift+click only copy it. {name} pastes on Hyprland only.",
    ),
    ("shortcut_keys", "In Tachy"),
    ("keys_letters", "Letters"),
    ("keys_letters_do", "Search, without capitals or accents"),
    ("keys_move", "Left, Right, wheel"),
    (
        "keys_move_do",
        "Raise the next card. Page Up and Page Down move by five. The pinned cards are on the left of the last copy",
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
    (
        "keys_enter_pastes",
        "Copy the raised card, close, then paste it into the window below",
    ),
    ("keys_paste_copies", "Copy it and close, without pasting"),
    ("keys_plain", "Ctrl+Enter"),
    (
        "keys_plain_do",
        "Copy without the formatting of the text: bold, colours, links. With Shift too, paste it that way",
    ),
    (
        "keys_plain_pastes",
        "Paste without the formatting of the text: bold, colours, links. With Shift too, only copy it that way",
    ),
    ("keys_lift", "Shift+Left, Shift+Right"),
    (
        "keys_lift_do",
        "Select the neighbouring cards too, to take them together. Their numbers give the order. Going back takes them out of the selection",
    ),
    ("keys_lift_one", "Ctrl+Space, Ctrl+click"),
    (
        "keys_lift_one_do",
        "Select one card, or take it out of the selection. Pinning and deleting then act on all the selected cards",
    ),
    ("keys_joint", "Ctrl+J"),
    (
        "keys_joint_do",
        "Separate the selected texts differently: on lines, with spaces, commas or tabs, or paste them one by one",
    ),
    ("keys_next", "Ctrl+N"),
    (
        "keys_next_do",
        "Paste the next card of the pile, or copy it where Tachy cannot paste by itself",
    ),
    ("keys_digit", "1 to 9"),
    (
        "keys_digit_do",
        "Take this card, by the place of the key, while nothing is typed. On a French keyboard é, è and ç are such keys: type without accents, or press Ctrl+F first",
    ),
    ("keys_alt_digit", "Alt+1 to Alt+9"),
    ("keys_alt_digit_do", "Take this card, during a search too"),
    ("keys_verbatim", "Ctrl+F"),
    (
        "keys_verbatim_do",
        "Write the next key in the search, even a digit",
    ),
    ("keys_filters", "/image, /link"),
    (
        "keys_filters_do",
        "Show one kind of card. There are also /file, /colour and /pinned",
    ),
    ("keys_closer", "Up, Down, right click"),
    (
        "keys_closer_do",
        "Bring the raised card closer to see all of it, and put it back",
    ),
    ("keys_edit", "Ctrl+E"),
    (
        "keys_edit_do",
        "Edit a text. It makes a new card, and the first one stays",
    ),
    ("keys_save", "Ctrl+S"),
    (
        "keys_save_do",
        "Save the card in the Tachy folder of your pictures or documents",
    ),
    ("keys_open", "Ctrl+O"),
    (
        "keys_open_do",
        "Open the link, or the page the copy comes from",
    ),
    ("keys_read", "Ctrl+T"),
    (
        "keys_read_do",
        "Read the text of a picture and make a card of it. This needs tesseract",
    ),
    ("keys_annotate", "Ctrl+A"),
    (
        "keys_annotate_do",
        "Draw on a picture in Photogenic, if it is installed",
    ),
    ("keys_send", "Ctrl+D"),
    (
        "keys_send_do",
        "Send to another device with Tetrapod, if it is installed. The selected cards go together",
    ),
    ("keys_show", "Ctrl+R"),
    ("keys_show_do", "Show copied files in the file manager"),
    ("keys_zoom", "Ctrl++, Ctrl+-, Ctrl+0"),
    (
        "keys_zoom_do",
        "In a picture seen from close: larger, smaller, whole or 100 %. The wheel does it too, and Ctrl+arrows move it",
    ),
    ("keys_pin", "Ctrl+P"),
    (
        "keys_pin_do",
        "Pin the raised card or the selected ones, or unpin them",
    ),
    ("keys_move_pin", "Ctrl+Shift+Left, Right"),
    ("keys_move_pin_do", "Move a pinned card among the others"),
    ("keys_name", "F2"),
    (
        "keys_name_do",
        "Name the raised card. The search finds it by its name",
    ),
    ("keys_delete", "Shift+Delete"),
    (
        "keys_delete_do",
        "Delete the raised card or the selected ones. They are erased after 10 seconds",
    ),
    ("keys_undo", "Ctrl+Z"),
    (
        "keys_undo_do",
        "Bring back what was deleted last, for 10 seconds",
    ),
    ("keys_forget", "Ctrl+H"),
    (
        "keys_forget_do",
        "Erase the last minutes for good, or everything but the pinned cards",
    ),
    ("keys_word", "Ctrl+Backspace"),
    ("keys_word_do", "Erase the last word of the search"),
    ("keys_tab", "Tab"),
    ("keys_tab_do", "Go to the buttons. Enter presses them"),
    ("keys_preferences", "Ctrl+,"),
    ("keys_preferences_do", "Open Preferences"),
    ("keys_escape", "Escape"),
    (
        "keys_escape_do",
        "Put the enlarged card back, end the search, clear the selection, then close",
    ),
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
