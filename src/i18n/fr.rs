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
         \x20 pause [DURÉE]  Arrête l’enregistrement 30s, 10m ou 2h, ou jusqu’à resume\n\
         \x20 skip           Laisse de côté la prochaine copie, et elle seule\n\
         \x20 resume         Reprend l’enregistrement\n\
         \x20 status         Dit ce qui est enregistré, et pourquoi la dernière copie ne l’est pas\n\
         \x20 list           Liste les cartes, la dernière copiée d’abord\n\
         \x20 show ID        Écrit le contenu d’une carte, tel qu’il a été copié\n\
         \x20 take ID        Met une carte dans le presse-papiers\n\
         \x20 collect        Ouvre une pile, à laquelle chaque copie s’ajoute\n\
         \x20 next           Colle la carte suivante de la pile\n\
         \x20 back           Revient d’une carte dans la pile\n\
         \x20 clear          Efface l’historique, sauf les cartes épinglées\n\
         \x20 forget DURÉE   Efface ce qui a été copié depuis 5m, 15m ou 1h\n\n\
         Options\u{a0}:\n\
         \x20 --json         Écrit du JSON (status, list)\n\
         \x20 --content      Ajoute le contenu de chaque carte (list)\n\
         \x20 --notify       Répond par une notification (pause, skip, resume, forget),\n\
         \x20                ou en cas d’échec (collect, next, back)\n\
         \x20 --plain        Laisse de côté la mise en forme du texte (take, next)\n\
         \x20 --stop         Met fin à la pile (collect)\n\
         \x20 --pins         Efface aussi les cartes épinglées de ce moment (forget)\n\
         \x20 -h, --help     Affiche cette aide et quitte\n\
         \x20 -V, --version  Affiche la version et quitte",
    ),
    ("unknown_argument", "Argument inconnu\u{a0}: {arg}"),
    ("argument_missing", "Il manque à {command} {what}."),
    ("argument_time", "une durée comme 30s, 10m ou 2h"),
    (
        "argument_card",
        "le numéro d’une carte, donné par «\u{a0}{bin} list\u{a0}»",
    ),
    (
        "argument_bad",
        "{command}\u{a0}: «\u{a0}{arg}\u{a0}» n’est pas {what}.",
    ),
    ("cli_paused", "L’enregistrement est en pause."),
    (
        "cli_paused_for",
        "L’enregistrement est en pause pour {left}.",
    ),
    (
        "cli_skips",
        "La prochaine copie ne sera pas gardée. La suivante le sera.",
    ),
    ("cli_taken", "La carte est dans le presse-papiers."),
    (
        "cli_collects",
        "Une pile est ouverte\u{a0}: chaque copie s’y ajoute. «\u{a0}{bin} next\u{a0}» les colle une par une, «\u{a0}{bin} collect --stop\u{a0}» y met fin.",
    ),
    (
        "cli_pile_ended",
        "Il n’y a plus de pile. Les cartes restent dans l’historique.",
    ),
    ("cli_pasted", "Collée."),
    ("cli_next", "La carte suivante est dans le presse-papiers."),
    ("pile_over", "La pile est vide."),
    ("pile_left", "Il reste {count} cartes dans la pile."),
    ("tab_next", "À coller ensuite avec {keys}"),
    (
        "tab_next_in_hand",
        "À coller ensuite\u{a0}: Ctrl+N dans {name}",
    ),
    ("tab_open", "Une pile est ouverte"),
    ("tab_open_words", "Chaque copie s’y ajoute"),
    ("tab_coming", "encore en route"),
    ("tab_left_out", "{count} écartées"),
    ("tab_left_out_one", "1 écartée"),
    ("pile_stop", "Finir la pile"),
    ("pile_paste_next", "Coller la suivante (Ctrl+N)"),
    ("pile_copy_next", "Copier la suivante (Ctrl+N)"),
    ("pile_shortcut", "Voir le raccourci"),
    ("pile_waits", "{count} cartes en pile"),
    ("pile_waits_one", "1 carte en pile"),
    ("pile_keys", "{keys} {does} la suivante"),
    ("pile_in_hand", "Ctrl+N dans {name}"),
    ("pastes", "colle"),
    ("copies", "copie"),
    ("pile_left_one", "Il reste 1 carte dans la pile."),
    (
        "cli_show_picture",
        "Cette carte est une image. Envoyez-la dans un fichier\u{a0}: {bin} show {card} > {file}",
    ),
    ("cli_no_cards", "L’historique est vide."),
    ("status_follows", "Suit le presse-papiers par {protocol}."),
    ("status_follows_unknown", "Suit le presse-papiers."),
    (
        "status_other_version",
        "Le service est en version {version}. Redémarrez-le pour passer à {current}.",
    ),
    (
        "status_stopped",
        "Ne suit pas le presse-papiers\u{a0}: rien n’est enregistré.",
    ),
    (
        "status_history_in_memory",
        "L’historique est en mémoire seulement.",
    ),
    (
        "status_last_none",
        "Dernière copie\u{a0}: aucune depuis le démarrage du service",
    ),
    ("status_last_kept", "Dernière copie\u{a0}: gardée, {age}"),
    (
        "status_last_reading",
        "Dernière copie\u{a0}: en train d’arriver, {age}",
    ),
    ("status_last_blank", "Dernière copie\u{a0}: vide, {age}"),
    ("status_cards", "Cartes\u{a0}: {cards} ({size})"),
    (
        "status_pins",
        "Épinglées\u{a0}: {cards} sur {most} ({size})",
    ),
    ("status_openings", "Dernières ouvertures\u{a0}: {times} ms"),
    ("cli_resumed", "L’enregistrement reprend."),
    (
        "cli_cleared",
        "L’historique est vide. Les cartes épinglées sont toujours là.",
    ),
    ("forgot", "{count} cartes effacées pour de bon."),
    ("forgot_one", "1 carte effacée pour de bon."),
    ("forgot_nothing", "Il ne reste aucune carte de ce moment."),
    ("forgot_clipboard", "Le presse-papiers est vide aussi."),
    (
        "forgot_not_clipboard",
        "Le presse-papiers n’a pas été vidé, car l’enregistrement est arrêté\u{a0}: ce qu’il contient peut encore être collé.",
    ),
    (
        "cli_forgot_not_pins",
        "{count} cartes épinglées de ce moment sont toujours là. Ajoutez --pins pour les effacer.",
    ),
    (
        "cli_forgot_not_pins_one",
        "1 carte épinglée de ce moment est toujours là. Ajoutez --pins pour l’effacer.",
    ),
    (
        "cli_not_running",
        "{name} ne suit pas le presse-papiers\u{a0}: son service est arrêté. Démarrez-le dans les préférences, ou avec «\u{a0}{program} daemon\u{a0}».",
    ),
    // What the engine refuses
    (
        "refusal_not_running",
        "{name} ne peut pas le faire\u{a0}: l’enregistrement est arrêté.",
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
        "refusal_too_large",
        "Ce texte dépasse {limit}, la limite d’une carte. Les préférences permettent de l’augmenter.",
    ),
    (
        "refusal_paused",
        "L’enregistrement est déjà en pause\u{a0}: aucune copie n’est lue avant la reprise.",
    ),
    (
        "refusal_nothing_to_undo",
        "Il n’y a plus de carte à faire revenir\u{a0}: les 10 secondes sont passées.",
    ),
    (
        "refusal_no_pile",
        "Aucune pile n’attend\u{a0}: il n’y a rien à coller.",
    ),
    (
        "refusal_pile_coming",
        "La prochaine copie est encore en route. Réessayez dans un instant.",
    ),
    (
        "refusal_pile_at_start",
        "Rien n’a encore été collé de cette pile.",
    ),
    (
        "refusal_no_window",
        "Aucune fenêtre n’a pris la carte, et la pile n’a pas avancé. Cliquez dans la fenêtre, puis réessayez.",
    ),
    (
        "refusal_not_on_this_system",
        "{name} ne suit le presse-papiers que sur Linux pour l’instant.",
    ),
    (
        "storage_disk_full",
        "Le disque est plein. Vos cartes ne risquent rien.",
    ),
    (
        "storage_memory_full",
        "Il n’y a plus de place en mémoire. Vos cartes ne risquent rien.",
    ),
    (
        "storage_read_only",
        "{name} n’a pas le droit d’écrire dans son dossier.",
    ),
    (
        "storage_too_recent",
        "Cet historique vient d’une version plus récente de {name}. Mettez le programme à jour pour le lire.",
    ),
    (
        "storage_lost",
        "Le fichier de l’historique est abîmé ou a disparu. {name} en commence un autre quand l’enregistrement démarre, avec les cartes encore lisibles.",
    ),
    (
        "storage_pins_full",
        "Il n’y a plus de place pour une carte épinglée\u{a0}: la limite est de {count} cartes ou {size}. Détachez-en une d’abord.",
    ),
    (
        "storage_other",
        "L’historique ne fonctionne pas comme prévu. Réessayez dans un instant. Détail\u{a0}: {detail}",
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
        "stop_no_session",
        "La session n’a pas de dossier à elle\u{a0}: XDG_RUNTIME_DIR n’est pas défini. Démarrez {name} depuis le bureau.",
    ),
    (
        "stop_session",
        "Le dossier de la session (XDG_RUNTIME_DIR) est inutilisable\u{a0}: {detail}",
    ),
    // The hand
    ("key_shift", "Maj"),
    ("search_hint", "Tapez pour chercher"),
    ("search_hint_short", "Chercher"),
    ("search_steps", "Trois étapes pour commencer"),
    ("search_not_here", "Tachy ne fonctionne pas ici"),
    ("search_verbatim", "La prochaine touche s’écrit ici"),
    ("search_none", "aucune carte"),
    ("search_one", "1 carte"),
    ("search_many", "{count} cartes"),
    ("hint_paste", "Entrée copie, Maj+Entrée colle"),
    ("hint_paste_first", "Entrée colle, Maj+Entrée copie"),
    (
        "hint_several",
        "Ctrl+clic ou Maj+Droite choisissent plusieurs cartes",
    ),
    (
        "hint_pin",
        "F2 la nomme, Ctrl+Maj+Gauche ou Droite la déplace",
    ),
    ("hint_name", "Entrée garde le nom, Échap ne change rien"),
    ("hint_copy", "Entrée copie"),
    ("hint_steps", "Les flèches déplacent, Entrée valide"),
    ("hint_button", "Entrée active le bouton"),
    ("hint_close", "Échap ferme"),
    (
        "lift_first",
        "1 carte choisie. Maj et une flèche en ajoutent d’autres",
    ),
    ("lift_lines", "Entrée {enter} {count} textes, un par ligne"),
    (
        "lift_spaces",
        "Entrée {enter} {count} textes, séparés par des espaces",
    ),
    (
        "lift_commas",
        "Entrée {enter} {count} textes, séparés par des virgules",
    ),
    (
        "lift_tabs",
        "Entrée {enter} {count} textes, séparés par des tabulations",
    ),
    (
        "lift_one_by_one",
        "Entrée {enter} le 1er des {count} textes, {keys} {does} la suite",
    ),
    (
        "lift_pile",
        "Entrée {enter} la 1re des {count} cartes, {keys} {does} la suite",
    ),
    (
        "lift_to_pile",
        "Entrée ajoute {count} cartes à la pile ouverte",
    ),
    (
        "lift_apart",
        "Entrée {enter} cette carte seule. {count} cartes choisies attendent",
    ),
    (
        "lift_apart_one",
        "Entrée {enter} cette carte seule. 1 carte choisie attend",
    ),
    ("lift_files", "Entrée {enter} {count} fichiers ensemble"),
    ("lift_lost", "{count} introuvables laissés de côté"),
    ("lift_lost_one", "1 introuvable laissé de côté"),
    ("lift_joint", "Séparer autrement (Ctrl+J)"),
    (
        "lift_digit",
        "Des cartes sont choisies\u{a0}: Entrée les prend, Échap annule le choix.",
    ),
    ("lift_no_file", "Plus aucun de ces fichiers n’est là."),
    ("hint_search_end", "Échap finit la recherche"),
    (
        "hint_search",
        "Alt+2 prend la carte 2, Haut agrandit, /image filtre",
    ),
    (
        "hint_search_few",
        "Entrée {does}, Haut agrandit, /image filtre",
    ),
    (
        "hint_filters",
        "/image  /lien  /fichier  /couleur  /épinglée",
    ),
    ("name_lead", "Nom\u{a0}:"),
    ("forget_lead", "Effacer\u{a0}:"),
    ("forget_lead_pins", "Épinglées\u{a0}:"),
    ("forget_5", "5 min"),
    ("forget_15", "15 min"),
    ("forget_60", "1 h"),
    ("forget_all", "Tout, sauf les épinglées"),
    ("forget_all_short", "Tout sauf épinglées"),
    ("forget_not_pins", "Les garder"),
    ("forget_pins_too", "Les effacer aussi"),
    ("forget_enter", "Effacer (Entrée)"),
    ("forget_close", "Fermer (Entrée)"),
    ("forget_cards", "{count} cartes, pour de bon"),
    ("forget_cards_one", "1 carte, pour de bon"),
    ("forget_pins", "{count} cartes épinglées à effacer"),
    ("forget_pins_one", "1 carte épinglée à effacer"),
    ("forget_some", "{count} cartes à effacer"),
    ("forget_some_one", "1 carte à effacer"),
    ("forget_pins_among", "dont {count} épinglées"),
    ("forget_pins_among_one", "dont 1 épinglée"),
    ("forget_pins_kept", "{count} épinglées gardées"),
    ("forget_pins_kept_one", "1 épinglée gardée"),
    ("forget_nothing_else", "rien à effacer"),
    ("forget_kept_all", "Rien n’a été effacé."),
    (
        "forget_only_pins",
        "Seules des cartes épinglées datent de ce moment",
    ),
    (
        "forget_no_card",
        "Aucune carte, mais une copie écartée ou à peine supprimée",
    ),
    ("forget_nothing", "Rien n’a été copié à ce moment"),
    ("forget_choose", "Choisir (Ctrl+H)"),
    ("hand_empty", "Copiez quelque chose, sa carte apparaît ici."),
    (
        "hand_nothing_found",
        "Aucune carte ne contient «\u{a0}{words}\u{a0}». Échap les montre toutes.",
    ),
    (
        "hand_nothing_found_in_starts",
        "Rien trouvé pour «\u{a0}{words}\u{a0}», mais la fin des longs textes n’a pas été lue. Échap montre tout.",
    ),
    (
        "hand_nothing_of_kind",
        "Il n’y a aucune carte de ce genre. Échap les montre toutes.",
    ),
    (
        "hand_cannot_search",
        "Les textes n’ont pas pu être lus\u{a0}: la recherche ne trouve rien. Échap montre toutes les cartes.",
    ),
    ("hand_no_answer", "Tachy est déjà ouvert et ne répond pas."),
    (
        "hand_cannot_open",
        "Tachy n’a pas pu s’ouvrir\u{a0}: le bureau n’a pas affiché sa fenêtre. Réessayez, ou fermez puis rouvrez la session.",
    ),
    (
        "no_data_folder",
        "ce système n’a pas de dossier pour les données de l’utilisateur",
    ),
    ("retry", "Réessayer"),
    ("start", "Démarrer"),
    ("resume", "Reprendre"),
    ("restart", "Redémarrer"),
    ("keep", "La garder"),
    ("understood", "Compris"),
    ("copy", "Copier"),
    ("copy_line", "Copier la ligne"),
    ("copy_command", "Copier la commande"),
    ("copied", "Copié"),
    ("copied_line", "C’est dans le presse-papiers."),
    ("cancel", "Annuler"),
    ("back_to_cards", "Revenir aux cartes (Échap)"),
    ("clear", "Vider"),
    ("delete", "Supprimer"),
    ("delete_cards", "Supprimer {count} cartes"),
    ("delete_cards_one", "Supprimer 1 carte"),
    ("undone", "{count} cartes sont revenues."),
    ("undone_one", "La carte est revenue."),
    (
        "move_only_pins",
        "Seule une carte épinglée se déplace. Ctrl+P épingle celle-ci.",
    ),
    (
        "move_not_in_a_search",
        "La carte épinglée voisine est cachée par la recherche. Échap finit la recherche.",
    ),
    (
        "delete_pinned",
        "Cette carte est épinglée. Appuyez encore sur Maj+Suppr, ou sur la corbeille, pour la supprimer.",
    ),
    (
        "delete_pins_among",
        "{count} de ces cartes sont épinglées. Appuyez encore sur Maj+Suppr, ou sur la corbeille, pour toutes les supprimer.",
    ),
    (
        "delete_pins_among_one",
        "Une de ces cartes est épinglée. Appuyez encore sur Maj+Suppr, ou sur la corbeille, pour toutes les supprimer.",
    ),
    ("sign_look", "Agrandir"),
    ("sign_look_keys", "Agrandir (Haut)"),
    ("sign_back_keys", "Reposer (Bas)"),
    (
        "hint_close_up",
        "Gauche et Droite changent de carte, Bas la repose",
    ),
    (
        "hint_edit",
        "Ctrl+Entrée en fait une nouvelle carte, Échap quitte",
    ),
    ("close_text", "Texte"),
    ("close_letters", "{count} caractères"),
    ("close_formatted", "mise en forme gardée"),
    ("close_from", "probablement depuis {source}"),
    ("close_page", "Page\u{a0}: {address}"),
    ("close_changes", "Nouvelle carte\u{a0}:"),
    (
        "picture_not_shown",
        "Cette image est abîmée, ou trop grande pour être montrée. Vous pouvez toujours la copier et l’enregistrer.",
    ),
    ("zoom_whole", "Entière"),
    ("zoom_full", "100\u{a0}%"),
    ("files_in", "dans {folder}"),
    ("file_folder", "dossier"),
    ("file_unknown", "taille inconnue"),
    ("notation_this", "cette carte"),
    ("change_one_line", "Sur une ligne"),
    ("change_trimmed", "Sans blancs aux bouts"),
    ("change_untracked", "Sans pistage"),
    ("change_quoted", "Protégé pour un terminal"),
    ("act_copy", "Copier (Entrée)"),
    ("act_copy_shift", "Copier (Maj+Entrée)"),
    ("act_copy_plain", "Sans mise en forme (Ctrl+Entrée)"),
    (
        "act_copy_plain_shift",
        "Sans mise en forme (Ctrl+Maj+Entrée)",
    ),
    ("act_edit", "Modifier (Ctrl+E)"),
    ("act_save", "Enregistrer (Ctrl+S)"),
    ("act_open_link", "Ouvrir le lien (Ctrl+O)"),
    ("act_open_page", "Ouvrir sa page (Ctrl+O)"),
    ("act_read_text", "Copier son texte (Ctrl+T)"),
    ("act_annotate", "Annoter (Ctrl+A)"),
    ("act_send", "Envoyer (Ctrl+D)"),
    ("act_show", "Montrer dans son dossier (Ctrl+R)"),
    ("act_name", "Nommer (F2)"),
    ("act_pin_left", "Vers la gauche"),
    ("act_pin_right", "Vers la droite"),
    ("edit_title", "Modifier le texte"),
    ("edit_keep", "En faire une carte (Ctrl+Entrée)"),
    ("edit_undo", "Annuler (Ctrl+Z)"),
    ("edit_redo", "Rétablir (Ctrl+Y)"),
    ("edit_cancel", "Quitter (Échap)"),
    (
        "edit_leaves",
        "Vos changements ne sont encore dans aucune carte. Échap encore une fois les abandonne.",
    ),
    (
        "edit_blank",
        "Il ne reste aucun texte pour en faire une carte.",
    ),
    ("edit_only_text", "Seul un texte peut être modifié."),
    (
        "edit_too_large",
        "Ce texte dépasse {limit}\u{a0}: il peut être lu ici, pas modifié.",
    ),
    (
        "made_card",
        "Une nouvelle carte est faite. Elle est dans le presse-papiers.",
    ),
    (
        "made_card_before",
        "Une carte est faite. Ce que vous avez écrit depuis n’y est pas encore.",
    ),
    ("saved", "Enregistré\u{a0}: {path}"),
    (
        "save_failed",
        "La carte n’est pas enregistrée\u{a0}: {reason}",
    ),
    ("unwritten_disk_full", "le disque est plein."),
    (
        "unwritten_not_allowed",
        "vous n’avez pas le droit d’écrire dans son dossier.",
    ),
    ("unwritten_read_only", "le disque est en lecture seule."),
    ("unwritten_no_folder", "son dossier est introuvable."),
    (
        "unwritten_other",
        "le système l’a refusé. Détail\u{a0}: {detail}",
    ),
    ("save_files", "Ces fichiers sont déjà sur le disque."),
    (
        "open_nothing",
        "Cette carte ne vient d’aucune page connue de Tachy.",
    ),
    (
        "read_only_pictures",
        "Seul le texte d’une image peut être lu.",
    ),
    ("read_going_on", "Lecture du texte de l’image…"),
    ("read_stop", "Arrêter (Échap)"),
    ("preparing", "Préparation des cartes…"),
    (
        "read_install",
        "Il manque tesseract, qui lit le texte des images\u{a0}: {command}",
    ),
    (
        "read_install_yourself",
        "C’est tesseract qui lit le texte des images, et il n’est pas installé. Installez-le avec la langue dont vous avez besoin, puis rouvrez Tachy.",
    ),
    (
        "unread_no_language",
        "tesseract n’a aucune langue pour lire. Installez les données de la vôtre, puis réessayez.",
    ),
    (
        "unread_no_text",
        "Aucun texte n’a été trouvé dans cette image.",
    ),
    (
        "unread_no_picture",
        "Cette image est abîmée, ou trop grande.",
    ),
    (
        "unread_too_long",
        "La lecture a dépassé 20 secondes, elle a été arrêtée.",
    ),
    ("unread_stopped", "La lecture a été arrêtée."),
    (
        "unread_failed",
        "tesseract n’a pas pu lire cette image. Détail\u{a0}: {detail}",
    ),
    (
        "annotate_only_pictures",
        "Seule une image peut être annotée.",
    ),
    (
        "show_only_files",
        "Seuls des fichiers copiés ont un dossier à montrer.",
    ),
    (
        "show_nobody",
        "Ce bureau n’a pas de gestionnaire de fichiers à qui Tachy puisse le demander.",
    ),
    (
        "show_failed",
        "Le gestionnaire de fichiers n’a pas répondu. Les fichiers sont toujours dans la carte.",
    ),
    (
        "program_missing",
        "{program} n’a pas été trouvé. Colony peut l’installer.",
    ),
    (
        "hand_over_failed",
        "{program} n’a pas pris la carte. Elle est toujours dans l’historique.",
    ),
    (
        "open_failed",
        "La page n’a pas pu s’ouvrir\u{a0}: aucun navigateur n’a répondu. Copiez plutôt son adresse.",
    ),
    ("sign_delete_keys", "Supprimer (Maj+Suppr)"),
    ("sign_pin", "Épingler"),
    ("sign_pin_keys", "Épingler (Ctrl+P)"),
    ("sign_unpin", "Détacher"),
    ("sign_unpin_keys", "Détacher (Ctrl+P)"),
    (
        "paste_failed",
        "La carte est dans le presse-papiers, mais n’a pas été collée\u{a0}: une autre fenêtre a le clavier. Collez-la vous-même.",
    ),
    // What the line on the right says
    ("state_stopped", "L’enregistrement est arrêté."),
    ("state_unread", "Les cartes n’ont pas pu être lues."),
    ("state_paused", "En pause\u{a0}: rien n’est enregistré."),
    (
        "state_paused_for",
        "En pause, encore {left}\u{a0}: rien n’est enregistré.",
    ),
    ("state_skips", "La prochaine copie ne sera pas gardée."),
    (
        "state_taken_back",
        "La dernière copie, retirée par son programme, sera effacée dans {left} s.",
    ),
    ("state_deleted", "Carte supprimée, effacée dans {left} s."),
    (
        "state_deleted_many",
        "{count} cartes supprimées, effacées dans {left} s.",
    ),
    (
        "state_not_moved",
        "L’historique n’a pas pu changer de place. {reason}",
    ),
    (
        "state_behind",
        "Tachy ne suit plus le presse-papiers. Redémarrez son service.",
    ),
    ("state_restarting", "Redémarrage…"),
    ("state_deleted_more", "Ctrl+H en efface plusieurs."),
    ("working_forget", "Effacement en cours…"),
    ("working_move", "L’historique change de place…"),
    (
        "state_in_memory",
        "{reason} Les nouvelles restent en mémoire pour cette session.",
    ),
    (
        "state_rescued",
        "Le fichier de l’historique était abîmé. Cartes récupérées\u{a0}: {count}.",
    ),
    (
        "state_not_offered",
        "Rien n’est enregistré\u{a0}: ce bureau ne le permet pas.",
    ),
    (
        "state_preferences_unread",
        "Les préférences sont illisibles\u{a0}: en attendant, Tachy garde davantage de cartes, et plus longtemps.",
    ),
    (
        "state_lock_unknown",
        "Rien n’indique le verrouillage de la session\u{a0}: l’historique ne sera pas vidé.",
    ),
    (
        "state_overdue",
        "Des cartes qui devaient être supprimées sont encore là. {reason}",
    ),
    ("state_no_shortcut", "Aucun raccourci n’ouvre encore Tachy."),
    (
        "not_kept_secret",
        "La dernière copie n’est pas gardée\u{a0}: elle est marquée secrète.",
    ),
    (
        "not_kept_paused",
        "La dernière copie n’est pas gardée\u{a0}: elle date de la pause.",
    ),
    (
        "not_kept_skipped",
        "La dernière copie n’est pas gardée, comme demandé.",
    ),
    (
        "not_kept_deleted",
        "La dernière copie n’a plus de carte\u{a0}: elle a été supprimée.",
    ),
    (
        "not_kept_listed",
        "La dernière copie n’est pas gardée\u{a0}: {program} est sur votre liste.",
    ),
    (
        "not_kept_unknown_program",
        "La dernière copie n’est pas gardée\u{a0}: rien ne dit si son programme est sur votre liste.",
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
    // The first place of the hand, when the last copy has no card
    ("absent_secret", "Copie secrète"),
    ("absent_secret_words", "Ni lue, ni gardée."),
    ("absent_paused", "Pas gardée"),
    ("absent_paused_words", "Elle a été copiée pendant la pause."),
    ("absent_skipped", "Laissée de côté"),
    (
        "absent_skipped_words",
        "Vous avez demandé de ne pas garder cette copie.",
    ),
    ("absent_deleted", "Sans carte"),
    (
        "absent_deleted_words",
        "Sa carte a été supprimée. Pour en avoir une autre, copiez à nouveau.",
    ),
    ("absent_taken_back", "Retirée"),
    (
        "absent_taken_back_words",
        "Son programme a repris cette copie. Elle sera effacée dans {left} s.",
    ),
    ("absent_listed", "Pas lue"),
    (
        "absent_listed_words",
        "{program} est sur votre liste des programmes jamais enregistrés.",
    ),
    (
        "absent_unknown_program_words",
        "Hyprland n’a pas dit quel programme a copié. Il est peut-être sur votre liste.",
    ),
    ("absent_other_kind", "Pas gardée"),
    (
        "absent_other_kind_words",
        "Ce n’est ni un texte, ni une image, ni des fichiers.",
    ),
    ("absent_too_large", "Trop grande"),
    ("absent_too_large_words", "Cette copie dépasse {limit}."),
    ("absent_no_answer", "Jamais arrivée"),
    (
        "absent_no_answer_words",
        "Le programme n’a pas tout envoyé. Copiez à nouveau.",
    ),
    ("absent_storage", "Pas gardée"),
    ("absent_reading", "En route"),
    (
        "absent_reading_words",
        "Le programme envoie encore cette copie.",
    ),
    ("absent_stopped", "Pas enregistré"),
    (
        "absent_stopped_words",
        "Tachy est arrêté\u{a0}: ce que vous copiez n’a pas de carte.",
    ),
    ("absent_behind", "Pas enregistré"),
    (
        "absent_behind_words",
        "Quelque chose a été copié sans que Tachy l’apprenne.",
    ),
    // The cards
    ("kind_text", "texte"),
    ("kind_picture", "image"),
    ("list_pinned", "épinglée"),
    ("kind_lines", "{count} lignes"),
    ("kind_link", "lien"),
    ("kind_colour", "couleur"),
    ("kind_file", "fichier"),
    ("kind_files", "{count} fichiers"),
    ("files_lost", "introuvable"),
    ("files_some_lost", "{count} introuvables"),
    ("files_more", "et {count} autres"),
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
        "{name} démarre avec la session et garde vos copies {duration}, sur cet ordinateur seulement.",
    ),
    (
        "step_start_line",
        "Sans systemd\u{a0}: ajoutez cette ligne à {file}.",
    ),
    (
        "step_start_command",
        "Sans systemd\u{a0}: faites lancer cette commande au début de la session.",
    ),
    ("step_starting", "Démarrage…"),
    ("step_started", "Tachy écoute"),
    ("step_not_here", "Pas sur ce bureau"),
    ("step_not_on_this_system", "Pas sur ce système"),
    (
        "step_shortcut_line",
        "Ce raccourci ouvre Tachy. Copiez la ligne, puis collez-la dans {file}.",
    ),
    (
        "step_shortcut_command",
        "Donnez cette commande à un raccourci du bureau\u{a0}: elle ouvre et ferme Tachy.",
    ),
    ("step_secrets", "Mots de passe"),
    (
        "step_secrets_words",
        "Tachy ne lit pas les mots de passe marqués comme secrets. Certains programmes ne les marquent pas.",
    ),
    ("step_secrets_action", "En savoir plus"),
    ("start_failed", "Tachy n’a pas démarré. {reason}"),
    ("start_see_log", "La raison est peut-être dans {path}."),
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
    (
        "startup_once_line",
        "Tachy tourne pour cette session. Ce bureau ne dit pas à systemd quand une session commence\u{a0}: ajoutez cette ligne à {file} pour les suivantes.",
    ),
    (
        "startup_once_command",
        "Tachy tourne pour cette session. Ce bureau ne dit pas à systemd quand une session commence\u{a0}: faites-lui lancer cette commande pour les suivantes.",
    ),
    ("startup_stopping", "Arrêt…"),
    (
        "history_desc",
        "Ce qui est gardé, et combien de temps. Les cartes épinglées échappent à ces limites.",
    ),
    ("history_hours", "Garder les textes"),
    (
        "history_hours_desc",
        "Les liens et les couleurs aussi. Une carte plus ancienne est supprimée. La reprendre lui redonne tout ce temps.",
    ),
    ("history_picture_hours", "Garder les images"),
    (
        "history_picture_hours_desc",
        "Ce sont elles qui prennent le plus de place.",
    ),
    ("history_file_hours", "Garder les listes de fichiers"),
    (
        "history_file_hours_desc",
        "Tachy garde leurs chemins, jamais les fichiers eux-mêmes.",
    ),
    ("history_items", "Nombre de cartes"),
    ("history_items_desc", "Les plus anciennes partent d’abord."),
    ("history_item_size", "Taille maximale d’une copie"),
    (
        "history_item_size_desc",
        "Une copie plus grande n’est pas gardée, et Tachy le dit.",
    ),
    ("history_total_size", "Taille totale de l’historique"),
    (
        "history_total_size_desc",
        "Les plus anciennes font de la place à une nouvelle.",
    ),
    ("history_memory", "Garder l’historique en mémoire seulement"),
    (
        "history_memory_desc",
        "Rien n’en est écrit sur le disque, et il disparaît à la fin de la session. Les cartes épinglées restent sur le disque.",
    ),
    (
        "history_memory_old",
        "Ce qui était sur le disque est effacé. Avec btrfs, les anciens blocs peuvent rester jusqu’à ce que leur place serve à nouveau, et un instantané les garde tant que vous ne le supprimez pas. La mémoire elle-même peut passer dans le swap, qui est sur le disque sauf avec zram.",
    ),
    (
        "memory_later",
        "Tachy déplacera l’historique quand l’enregistrement démarrera.",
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
        "Sur le disque\u{a0}: {history} pour l’historique. Cartes épinglées\u{a0}: {count} sur {most}, {pins} sur {room}.",
    ),
    (
        "history_space_in_memory",
        "En mémoire\u{a0}: {history} pour l’historique. Cartes épinglées, sur le disque\u{a0}: {count} sur {most}, {pins} sur {room}.",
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
    (
        "privacy_lock_desc",
        "Les cartes épinglées restent. Avec ou sans ce choix, un verrouillage ferme Tachy et met fin aux 10 secondes des cartes supprimées.",
    ),
    ("privacy_pause", "Mettre l’enregistrement en pause"),
    (
        "privacy_pause_desc",
        "Rien n’est lu ni gardé pendant une pause, même si Tachy redémarre entre-temps. Elle finit seule après la durée choisie, ou quand vous y mettez fin.",
    ),
    ("pause_minutes", "10 min"),
    ("pause_hour", "1 h"),
    ("pause_open", "Jusqu’à la reprise"),
    ("privacy_skip", "Une seule copie"),
    (
        "privacy_skip_desc",
        "Pour un mot de passe que son programme ne marque pas\u{a0}: la prochaine copie ne laisse pas de carte, la suivante est gardée comme avant. Une copie vide compte aussi\u{a0}: certains programmes en font une pour vider le presse-papiers.",
    ),
    ("skip", "Ignorer la prochaine"),
    ("privacy_programs", "Programmes jamais enregistrés"),
    (
        "privacy_programs_desc",
        "Rien n’est lu de ce que vous copiez pendant qu’une de leurs fenêtres a le clavier. Tachy suit la fenêtre et ne voit pas quel programme copie vraiment\u{a0}: cette liste ne remplace pas la marque secrète.",
    ),
    (
        "privacy_programs_unknown",
        "Cette liste ne fait rien ici\u{a0}: seul Hyprland indique la fenêtre qui a le clavier.",
    ),
    (
        "privacy_programs_no_answer",
        "Hyprland n’indique pas à Tachy la fenêtre qui a le clavier. Tant qu’un programme est sur cette liste, aucune copie n’est lue. Redémarrer l’enregistrement peut suffire.",
    ),
    ("programs_installed", "Installés\u{a0}:"),
    ("programs_open", "Ouverts\u{a0}:"),
    ("privacy_forget", "Oublier les dernières minutes"),
    (
        "privacy_forget_desc",
        "Efface pour de bon ce que vous avez copié depuis 5 ou 15 minutes, ou depuis une heure. Le presse-papiers est vidé aussi si sa copie est de ce moment, mais pas quand l’enregistrement est arrêté. Un autre historique du presse-papiers, comme celui de votre bureau, garde ses propres copies.",
    ),
    (
        "privacy_stopped",
        "L’enregistrement est arrêté\u{a0}: il n’y a rien à mettre en pause.",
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
        "{name} ne lit pas une copie que son programme marque secrète. KeePassXC et les fenêtres privées de Firefox posent cette marque. {name} ne peut pas reconnaître un mot de passe sans marque et le garde comme un texte\u{a0}: avant de le copier, choisissez «\u{a0}{skip}\u{a0}» ou mettez son programme sur la liste ci-dessus, ou effacez ensuite les dernières minutes.",
    ),
    ("privacy_return", "Quand un programme se ferme"),
    (
        "privacy_return_desc",
        "Ce qu’un programme a copié quitte le presse-papiers quand il se ferme. {name} y remet les images et les fichiers. Il y remet un texte seulement s’il voit que son programme s’est fermé, ce que seul Hyprland lui indique. Un texte qu’un programme ouvert retire, comme le font les gestionnaires de mots de passe, ne revient pas.",
    ),
    ("privacy_taken_back", "Quand un programme reprend un texte"),
    (
        "privacy_taken_back_desc",
        "Bitwarden et d’autres vident le presse-papiers en copiant du vide. Si la copie d’avant était une seule ligne courte, de moins de 5 minutes, ni épinglée ni utilisée, {name} cache sa carte et l’efface 10 secondes plus tard. D’ici là, un bouton permet de la garder.",
    ),
    ("privacy_formats", "Mise en forme des textes"),
    (
        "privacy_formats_desc",
        "{name} garde le HTML et le RTF qui accompagnent un texte, jusqu’à 1 Mo chacun, pour les rendre avec lui. Le HTML d’une page web peut contenir des choses que la page ne montre pas. {name} ne l’affiche jamais, et Ctrl+Entrée prend le texte sans lui.",
    ),
    ("privacy_page", "Copies faites dans un navigateur"),
    (
        "privacy_page_desc",
        "Firefox et les navigateurs issus de Chromium donnent l’adresse complète de la page avec une copie. {name} la garde avec la carte, et l’efface avec elle. La carte agrandie la montre, et Ctrl+O l’ouvre dans votre navigateur.",
    ),
    ("privacy_disk", "Sur le disque"),
    (
        "privacy_disk_desc",
        "Les cartes ne sont pas chiffrées. Les autres utilisateurs de l’ordinateur ne peuvent pas les lire, un programme lancé sous votre compte le peut. Avec btrfs, une carte supprimée peut rester sur le disque jusqu’à ce que sa place serve à nouveau. {name} n’envoie rien\u{a0}: il n’a aucun code de réseau.",
    ),
    (
        "shortcuts_desc",
        "Les raccourcis du bureau pour Tachy, et les touches qui y servent.",
    ),
    ("shortcut_open", "Ouvrir et fermer Tachy"),
    (
        "shortcut_line",
        "{keys}\u{a0}: cette ligne va dans {file}. Tachy ne modifie jamais ce fichier.",
    ),
    (
        "shortcut_command",
        "Donnez cette commande à un raccourci dans les réglages du bureau, {keys} par exemple.",
    ),
    ("shortcut_skip", "Ne pas garder la prochaine copie"),
    ("shortcut_pause", "Mettre en pause pendant 10 minutes"),
    (
        "shortcut_pile",
        "Copier plusieurs fois, puis coller dans le même ordre",
    ),
    (
        "shortcut_pile_desc",
        "Pour un formulaire de plusieurs champs\u{a0}: le premier raccourci ouvre une pile, et chaque copie s’y ajoute. Le second colle la carte suivante dans la fenêtre qui a le clavier. Un onglet en bas de l’écran montre ce qui reste. Des cartes choisies dans Tachy font une pile aussi quand elles ne vont pas ensemble. La pile finit quand elle est vide, ou après 5 minutes sans servir.",
    ),
    (
        "shortcut_pile_elsewhere",
        "Tachy ne colle seul que sur Hyprland. Ici, le second raccourci met la carte dans le presse-papiers et c’est vous qui la collez.",
    ),
    ("shortcut_collect", "{keys} ouvre la pile\u{a0}:"),
    ("shortcut_next", "{keys} colle la carte suivante\u{a0}:"),
    (
        "shortcut_line_too",
        "{keys}\u{a0}: cette ligne va dans le même fichier. Une notification répond au raccourci.",
    ),
    ("shortcut_sharing", "Cacher Tachy d’un écran partagé"),
    (
        "shortcut_sharing_desc",
        "Avec cette ligne, ceux qui regardent votre écran ne voient pas les cartes. Elles manquent aussi sur vos propres captures d’écran.",
    ),
    ("shortcut_enter", "Entrée colle"),
    (
        "shortcut_enter_desc",
        "Entrée, un chiffre et un clic collent alors la carte dans la fenêtre du dessous. Maj+Entrée et Maj+clic la copient seulement. {name} ne colle que sur Hyprland.",
    ),
    ("shortcut_keys", "Dans Tachy"),
    ("keys_letters", "Lettres"),
    ("keys_letters_do", "Chercher, sans majuscules ni accents"),
    ("keys_move", "Gauche, Droite, molette"),
    (
        "keys_move_do",
        "Lever la carte voisine. Page préc. et Page suiv. avancent de cinq. Les cartes épinglées sont à gauche de la dernière copie",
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
    (
        "keys_enter_pastes",
        "Copier la carte levée, fermer, puis la coller dans la fenêtre du dessous",
    ),
    ("keys_paste_copies", "La copier et fermer, sans coller"),
    ("keys_plain", "Ctrl+Entrée"),
    (
        "keys_plain_do",
        "Copier sans la mise en forme du texte\u{a0}: gras, couleurs, liens. Avec Maj en plus, le coller ainsi",
    ),
    (
        "keys_plain_pastes",
        "Coller sans la mise en forme du texte\u{a0}: gras, couleurs, liens. Avec Maj en plus, le copier ainsi seulement",
    ),
    ("keys_lift", "Maj+Gauche, Maj+Droite"),
    (
        "keys_lift_do",
        "Choisir aussi les cartes voisines, pour les prendre ensemble. Leurs numéros donnent l’ordre. Revenir en arrière les enlève du choix",
    ),
    ("keys_lift_one", "Ctrl+Espace, Ctrl+clic"),
    (
        "keys_lift_one_do",
        "Choisir une carte, ou l’enlever du choix. Épingler et supprimer agissent alors sur toutes les cartes choisies",
    ),
    ("keys_joint", "Ctrl+J"),
    (
        "keys_joint_do",
        "Séparer autrement les textes choisis\u{a0}: par lignes, avec des espaces, des virgules ou des tabulations, ou les coller un par un",
    ),
    ("keys_next", "Ctrl+N"),
    (
        "keys_next_do",
        "Coller la carte suivante de la pile, ou la copier là où Tachy ne colle pas seul",
    ),
    ("keys_digit", "1 à 9"),
    (
        "keys_digit_do",
        "Prendre cette carte, selon la place de la touche, tant que rien n’est tapé. Sur un clavier français, é, è et ç prennent donc une carte\u{a0}: tapez sans accent, ou Ctrl+F avant",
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
    ("keys_filters", "/image, /lien"),
    (
        "keys_filters_do",
        "Montrer un seul genre de cartes. Il y a aussi /fichier, /couleur et /épinglée",
    ),
    ("keys_closer", "Haut, Bas, clic droit"),
    (
        "keys_closer_do",
        "Agrandir la carte levée pour tout voir, et la reposer",
    ),
    ("keys_edit", "Ctrl+E"),
    (
        "keys_edit_do",
        "Modifier un texte. Cela fait une nouvelle carte, la première reste",
    ),
    ("keys_save", "Ctrl+S"),
    (
        "keys_save_do",
        "Enregistrer la carte dans le dossier Tachy de vos images ou de vos documents",
    ),
    ("keys_open", "Ctrl+O"),
    (
        "keys_open_do",
        "Ouvrir le lien, ou la page d’où vient la copie",
    ),
    ("keys_read", "Ctrl+T"),
    (
        "keys_read_do",
        "Lire le texte d’une image et en faire une carte. Il faut tesseract",
    ),
    ("keys_annotate", "Ctrl+A"),
    (
        "keys_annotate_do",
        "Dessiner sur une image dans Photogenic, s’il est installé",
    ),
    ("keys_send", "Ctrl+D"),
    (
        "keys_send_do",
        "Envoyer à un autre appareil avec Tetrapod, s’il est installé. Les cartes choisies partent ensemble",
    ),
    ("keys_show", "Ctrl+R"),
    (
        "keys_show_do",
        "Montrer des fichiers copiés dans le gestionnaire de fichiers",
    ),
    ("keys_zoom", "Ctrl++, Ctrl+-, Ctrl+0"),
    (
        "keys_zoom_do",
        "Dans une image agrandie\u{a0}: plus grand, plus petit, entière ou 100\u{a0}%. La molette aussi, et Ctrl+flèches la déplacent",
    ),
    ("keys_pin", "Ctrl+P"),
    (
        "keys_pin_do",
        "Épingler la carte levée ou les cartes choisies, ou les détacher",
    ),
    ("keys_move_pin", "Ctrl+Maj+Gauche, Droite"),
    (
        "keys_move_pin_do",
        "Déplacer une carte épinglée parmi les autres",
    ),
    ("keys_name", "F2"),
    (
        "keys_name_do",
        "Nommer la carte levée. La recherche la trouve par son nom",
    ),
    ("keys_delete", "Maj+Suppr"),
    (
        "keys_delete_do",
        "Supprimer la carte levée ou les cartes choisies. Elles sont effacées après 10 secondes",
    ),
    ("keys_undo", "Ctrl+Z"),
    (
        "keys_undo_do",
        "Faire revenir ce qui a été supprimé en dernier, pendant 10 secondes",
    ),
    ("keys_forget", "Ctrl+H"),
    (
        "keys_forget_do",
        "Effacer les dernières minutes pour de bon, ou tout sauf les cartes épinglées",
    ),
    ("keys_word", "Ctrl+Retour arrière"),
    ("keys_word_do", "Effacer le dernier mot de la recherche"),
    ("keys_tab", "Tab"),
    ("keys_tab_do", "Aller aux boutons. Entrée les active"),
    ("keys_preferences", "Ctrl+,"),
    ("keys_preferences_do", "Ouvrir les préférences"),
    ("keys_escape", "Échap"),
    (
        "keys_escape_do",
        "Reposer la carte agrandie, finir la recherche, annuler le choix des cartes, puis fermer",
    ),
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
