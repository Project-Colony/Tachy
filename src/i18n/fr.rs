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
    // Sidebar
    ("nav_sections", "Sections"),
    ("nav_home", "Accueil"),
    (
        "nav_hint",
        "Cliquez sur {name} pour ouvrir les préférences, Échap les ferme",
    ),
    // Home
    ("home_empty", "Rien ici pour l’instant."),
    (
        "home_empty_desc",
        "Cette version de {name} est une base vide\u{a0}: seules les préférences fonctionnent.",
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
    (
        "preferences_about_desc",
        "Une base vide pour l’instant\u{a0}: seules les préférences fonctionnent.",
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
