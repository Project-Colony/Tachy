//! French. Same keys as en.rs, written as French rather than translated word
//! for word. A no-break space keeps each colon on the line of the word before
//! it.

pub(super) const STRINGS: &[(&str, &str)] = &[
    // Command line
    (
        "usage",
        "Utilisation\u{a0}: {bin} [COMMANDE]\n\n\
         Commandes\u{a0}:\n\
         \x20 toggle         Ouvre {name}, ou le ferme (comme sans commande)\n\
         \x20 daemon         Suit le presse-papiers jusqu’à la fin de la session\n\
         \x20 pause          Arrête l’enregistrement\n\
         \x20 resume         Reprend l’enregistrement\n\
         \x20 clear          Efface l’historique, sauf les cartes épinglées\n\n\
         Options\u{a0}:\n\
         \x20 -h, --help     Affiche cette aide et quitte\n\
         \x20 -V, --version  Affiche la version et quitte",
    ),
    ("unknown_argument", "Argument inconnu\u{a0}: {arg}"),
    ("cli_paused", "L’enregistrement est en pause."),
    ("cli_resumed", "L’enregistrement reprend."),
    (
        "cli_cleared",
        "L’historique est vide. Les cartes épinglées sont toujours là.",
    ),
    // What the engine refuses
    (
        "refusal_not_running",
        "{name} ne suit pas le presse-papiers\u{a0}: son service est arrêté. Démarrez-le dans les préférences, ou avec «\u{a0}tachy daemon\u{a0}».",
    ),
    (
        "refusal_no_answer",
        "{name} n’a pas eu de réponse à temps. Réessayez dans un instant.",
    ),
    (
        "refusal_no_card",
        "Cette carte n’est plus dans l’historique.",
    ),
    (
        "refusal_not_on_this_system",
        "{name} ne suit le presse-papiers que sur Linux pour l’instant.",
    ),
    (
        "storage_disk_full",
        "Le disque est plein\u{a0}: les nouvelles copies ne sont pas gardées. Vos cartes ne risquent rien.",
    ),
    (
        "storage_read_only",
        "{name} n’a pas le droit d’écrire dans son dossier\u{a0}: les nouvelles copies ne sont pas gardées.",
    ),
    (
        "storage_too_recent",
        "Cet historique vient d’une version plus récente de {name}. Mettez le programme à jour pour le lire.",
    ),
    (
        "storage_other",
        "Impossible de lire ou d’écrire l’historique\u{a0}: {detail}",
    ),
    // Why the daemon stops
    (
        "stop_already_running",
        "{name} suit déjà le presse-papiers.",
    ),
    (
        "stop_not_offered",
        "Ce bureau ne laisse aucun programme suivre le presse-papiers. {name} fonctionne sur Hyprland, et sur les autres bureaux qui ont ext-data-control ou wlr-data-control. GNOME n’a ni l’un ni l’autre.",
    ),
    (
        "stop_no_desktop",
        "Aucun bureau Wayland n’a été trouvé. Démarrez {name} depuis la session.",
    ),
    ("stop_desktop_gone", "Le bureau a fermé la connexion."),
    (
        "stop_session",
        "Le dossier de la session (XDG_RUNTIME_DIR) est inutilisable\u{a0}: {detail}",
    ),
    // The hand
    ("key_shift", "Maj"),
    ("search_hint", "Tapez pour chercher"),
    ("search_steps", "Trois étapes pour commencer"),
    ("search_verbatim", "La prochaine touche s’écrit ici"),
    ("search_none", "aucune carte"),
    ("search_one", "1 carte"),
    ("search_many", "{count} cartes"),
    ("hint_paste", "Entrée copie, Maj+Entrée colle"),
    ("hint_copy", "Entrée copie"),
    ("hint_steps", "Les flèches déplacent, Entrée valide"),
    ("hint_close", "Échap ferme"),
    ("hint_search_end", "Échap finit la recherche"),
    ("hint_page", "Échap revient aux cartes"),
    ("hand_empty", "Copiez quelque chose, sa carte apparaît ici."),
    (
        "hand_nothing_found",
        "Aucune carte ne contient «\u{a0}{words}\u{a0}». Échap les montre toutes.",
    ),
    ("hand_no_answer", "Tachy est déjà ouvert et ne répond pas."),
    (
        "no_data_folder",
        "ce système n’a pas de dossier pour les données de l’utilisateur",
    ),
    ("retry", "Réessayer"),
    ("start", "Démarrer"),
    ("resume", "Reprendre"),
    ("pause", "Mettre en pause"),
    ("copy", "Copier"),
    ("copied", "Copié"),
    ("copied_line", "C’est dans le presse-papiers."),
    ("apply", "Appliquer"),
    ("cancel", "Annuler"),
    ("clear", "Vider"),
    ("delete", "Supprimer"),
    (
        "delete_pinned",
        "Cette carte est épinglée. Refaites-le pour la supprimer.",
    ),
    (
        "paste_failed",
        "La carte est dans le presse-papiers, mais n’a pas été collée\u{a0}: une autre fenêtre a le clavier. Collez-la vous-même.",
    ),
    // What the line on the right says
    (
        "state_stopped",
        "Rien n’est enregistré\u{a0}: Tachy est arrêté.",
    ),
    ("state_unread", "Les cartes n’ont pas pu être lues."),
    ("state_paused", "En pause\u{a0}: rien n’est enregistré."),
    (
        "state_not_offered",
        "Rien n’est enregistré\u{a0}: ce bureau ne le permet pas.",
    ),
    (
        "state_preferences_unread",
        "Les préférences sont illisibles\u{a0}: plus de cartes sont gardées.",
    ),
    (
        "state_lock_unknown",
        "Rien n’indique le verrouillage de la session\u{a0}: l’historique ne sera pas vidé.",
    ),
    (
        "not_kept_secret",
        "La dernière copie n’est pas gardée\u{a0}: elle est marquée secrète.",
    ),
    (
        "not_kept_paused",
        "La dernière copie n’est pas gardée\u{a0}: elle date de la pause.",
    ),
    (
        "not_kept_other_kind",
        "La dernière copie n’est pas gardée\u{a0}: ni texte, ni image, ni fichiers.",
    ),
    (
        "not_kept_too_large",
        "La dernière copie n’est pas gardée\u{a0}: elle dépasse {limit}.",
    ),
    (
        "not_kept_no_answer",
        "La dernière copie n’est pas gardée\u{a0}: son programme ne l’a pas envoyée à temps.",
    ),
    // The cards
    ("kind_text", "texte"),
    ("kind_lines", "{count} lignes"),
    ("kind_link", "lien"),
    ("kind_colour", "couleur"),
    ("kind_file", "fichier"),
    ("kind_files", "{count} fichiers"),
    ("files_lost", "introuvable"),
    ("files_some_lost", "{count} introuvables"),
    ("picture_without_name", "Image"),
    ("picture_damaged", "abîmée"),
    ("age_now", "à l’instant"),
    ("age_minutes", "{count} min"),
    ("age_hours", "{count} h"),
    ("age_days", "{count} j"),
    ("size_bytes", "{number}\u{a0}octets"),
    ("size_kilobytes", "{number}\u{a0}ko"),
    ("size_megabytes", "{number}\u{a0}Mo"),
    ("size_gigabytes", "{number}\u{a0}Go"),
    // The first steps
    ("step_start", "Suivre le presse-papiers"),
    (
        "step_start_words",
        "{name} démarre avec la session et garde vos copies un jour, sur cet ordinateur seulement.",
    ),
    (
        "step_start_line",
        "systemd ne tourne pas ici. Ajoutez cette ligne à {file} pour démarrer avec la session.",
    ),
    (
        "step_start_command",
        "systemd ne tourne pas ici. Faites lancer cette commande par le bureau au début de la session.",
    ),
    ("step_starting", "Démarrage…"),
    ("step_started", "Tachy écoute"),
    ("step_not_here", "Pas sur ce bureau"),
    (
        "step_shortcut_line",
        "Cette touche ouvre la main. Sa ligne va dans {file}.",
    ),
    (
        "step_shortcut_command",
        "Donnez cette commande à un raccourci du bureau\u{a0}: elle ouvre et ferme la main.",
    ),
    ("step_secrets", "Mots de passe"),
    (
        "step_secrets_words",
        "Un secret marqué par son programme n’est pas lu. Certains ne marquent rien.",
    ),
    ("step_secrets_action", "En savoir plus"),
    (
        "start_failed",
        "Tachy n’a pas démarré. La raison est dans son journal, voir À propos dans les préférences.",
    ),
    (
        "service_failed",
        "Impossible de changer le service\u{a0}: {error}",
    ),
    // Preferences, beyond the shared Colony labels
    ("preferences_section_language", "Langue"),
    (
        "preferences_language_desc",
        "La langue de l’interface. Un changement s’applique aussitôt.",
    ),
    ("preferences_language", "Langue de l’interface"),
    (
        "preferences_language_auto_desc",
        "Automatique suit la langue du système.",
    ),
    ("preferences_language_auto", "Automatique"),
    ("preferences_language_en", "English"),
    ("preferences_language_fr", "Français"),
    ("preferences_cat_history", "Historique"),
    ("preferences_cat_privacy", "Confidentialité"),
    ("preferences_cat_shortcuts", "Raccourcis"),
    ("preferences_section_startup", "Démarrage"),
    ("startup_session", "Démarrer avec la session"),
    (
        "startup_session_desc",
        "{name} suit le presse-papiers par un service systemd. Le désactiver arrête aussi l’enregistrement.",
    ),
    ("startup_running", "Tachy suit le presse-papiers."),
    (
        "history_desc",
        "Ce qui est gardé, et combien de temps. Les cartes épinglées échappent à ces limites.",
    ),
    ("history_hours", "Durée"),
    (
        "history_hours_desc",
        "Une carte plus ancienne est supprimée. La reprendre lui redonne tout ce temps.",
    ),
    ("history_items", "Nombre de cartes"),
    ("history_items_desc", "Les plus anciennes partent d’abord."),
    ("history_item_size", "Plus grande copie"),
    (
        "history_item_size_desc",
        "Une copie plus grande n’est pas gardée, et la main le dit.",
    ),
    ("history_total_size", "Place pour toutes"),
    (
        "history_total_size_desc",
        "Les plus anciennes font de la place à une nouvelle.",
    ),
    (
        "history_lowered",
        "{count} cartes dépassent cette limite et seront supprimées.",
    ),
    (
        "history_lowered_one",
        "1 carte dépasse cette limite et sera supprimée.",
    ),
    (
        "history_space",
        "Sur le disque\u{a0}: {history} pour l’historique, {pins} pour les cartes épinglées.",
    ),
    ("duration_hours", "{count} heures"),
    ("duration_hours_one", "1 heure"),
    ("duration_days", "{count} jours"),
    ("duration_days_one", "1 jour"),
    (
        "privacy_desc",
        "Ce que Tachy lit, ce qu’il laisse et ce qu’il oublie.",
    ),
    (
        "privacy_lock",
        "Vider l’historique au verrouillage de la session",
    ),
    ("privacy_lock_desc", "Les cartes épinglées restent."),
    ("privacy_pause", "Enregistrement"),
    (
        "privacy_pause_desc",
        "Une pause dure jusqu’à ce que vous y mettiez fin, même après un redémarrage.",
    ),
    (
        "privacy_paused",
        "En pause\u{a0}: rien n’est enregistré jusqu’à la reprise.",
    ),
    ("privacy_clear", "Vider l’historique"),
    (
        "privacy_clear_desc",
        "Supprime toutes les cartes qui ne sont pas épinglées.",
    ),
    (
        "privacy_clear_sure",
        "Supprimer {count} cartes\u{a0}? Elles ne pourront pas revenir.",
    ),
    (
        "privacy_clear_sure_one",
        "Supprimer 1 carte\u{a0}? Elle ne pourra pas revenir.",
    ),
    (
        "privacy_secrets",
        "{name} ne lit pas une copie que son programme marque secrète. KeePassXC et les fenêtres privées de Firefox posent cette marque. {name} ne peut pas reconnaître un mot de passe sans marque et le garde comme un texte\u{a0}: mettez l’enregistrement en pause avant, ou supprimez sa carte.",
    ),
    ("privacy_disk", "Sur le disque"),
    (
        "privacy_disk_desc",
        "Les cartes ne sont pas chiffrées. Les autres utilisateurs de l’ordinateur ne peuvent pas les lire, un programme lancé sous votre compte le peut. Avec btrfs, une carte supprimée peut rester sur le disque jusqu’à ce que sa place serve à nouveau. {name} n’envoie rien\u{a0}: il n’a aucun code de réseau.",
    ),
    (
        "shortcuts_desc",
        "La touche qui ouvre la main, et celles qui y servent.",
    ),
    ("shortcut_open", "Ouvrir et fermer la main"),
    (
        "shortcut_line",
        "{keys}\u{a0}: cette ligne va dans {file}. Tachy ne modifie jamais ce fichier.",
    ),
    (
        "shortcut_command",
        "Donnez cette commande à un raccourci dans les réglages du bureau, {keys} par exemple.",
    ),
    ("shortcut_sharing", "Cacher la main d’un écran partagé"),
    (
        "shortcut_sharing_desc",
        "Avec cette ligne, ceux qui regardent votre écran ne voient pas les cartes.",
    ),
    ("shortcut_keys", "Dans la main"),
    ("keys_letters", "Lettres"),
    ("keys_letters_do", "Chercher, sans majuscules ni accents"),
    ("keys_move", "Gauche, Droite, molette"),
    (
        "keys_move_do",
        "Lever la carte voisine. Page préc. et Page suiv. avancent de cinq",
    ),
    ("keys_ends", "Début, Fin"),
    ("keys_ends_do", "La dernière copie, et la plus ancienne"),
    ("keys_enter", "Entrée"),
    ("keys_enter_do", "Copier la carte levée et fermer"),
    ("keys_paste", "Maj+Entrée"),
    (
        "keys_paste_do",
        "La même chose, puis coller dans la fenêtre du dessous",
    ),
    ("keys_digit", "1 à 9"),
    (
        "keys_digit_do",
        "Prendre cette carte, selon la place de la touche, tant que rien n’est tapé",
    ),
    ("keys_alt_digit", "Alt+1 à Alt+9"),
    (
        "keys_alt_digit_do",
        "Prendre cette carte, même pendant une recherche",
    ),
    ("keys_verbatim", "Ctrl+F"),
    (
        "keys_verbatim_do",
        "Écrire la touche suivante dans la recherche, même un chiffre",
    ),
    ("keys_pin", "Ctrl+P"),
    ("keys_pin_do", "Épingler la carte levée, ou la détacher"),
    ("keys_delete", "Maj+Suppr"),
    ("keys_delete_do", "Supprimer la carte levée"),
    ("keys_word", "Ctrl+Retour arrière"),
    ("keys_word_do", "Effacer le dernier mot de la recherche"),
    ("keys_tab", "Tab"),
    ("keys_tab_do", "Aller aux boutons, qu’Entrée presse"),
    ("keys_preferences", "Ctrl+,"),
    ("keys_preferences_do", "Ouvrir les préférences"),
    ("keys_escape", "Échap"),
    ("keys_escape_do", "Finir la recherche, puis fermer"),
    (
        "preferences_about_desc",
        "Historique du presse-papiers, pour les textes, les images et les fichiers.",
    ),
    ("preferences_about_version", "Version {version}"),
    (
        "preferences_about_license",
        "Licence\u{a0}: GPL-3.0-or-later",
    ),
    ("preferences_about_source", "Code source\u{a0}: {url}"),
    (
        "preferences_about_file",
        "Fichier de préférences\u{a0}: {path}",
    ),
    ("preferences_about_data", "Cartes\u{a0}: {path}"),
    ("preferences_about_log", "Journal\u{a0}: {path}"),
    (
        "preferences_about_no_folder",
        "aucun, ce système n’a pas de dossier pour lui",
    ),
    (
        "preferences_save_failed",
        "Impossible d’enregistrer les préférences\u{a0}: {error}",
    ),
    (
        "preferences_load_failed",
        "Impossible de lire les préférences enregistrées, les valeurs par défaut sont utilisées\u{a0}: {error}",
    ),
];
