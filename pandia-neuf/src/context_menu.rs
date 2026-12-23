//! Menu contextuel du clic droit sur la vidéo, façon IINA :
//! modèle pur et testable.
//!
//! Aucune action nouvelle : le menu ne fait que reprendre, par
//! `id`, des éléments déjà construits par
//! [`crate::menus::build_menus`] (libellés, coches, grisés et
//! sous-menus dynamiques réels), donc déjà classés dans le
//! registre `actions::classify_menu_id` et déjà dispatchés par
//! `main.rs` (« zéro action morte »). Un id absent de
//! l'instantané est simplement omis plutôt qu'affiché mort.
//!
//! La géométrie est bornée dans la fenêtre : le panneau
//! s'ouvre au point du clic, décalé vers l'intérieur près des
//! bords, jamais hors écran. La garde d'ouverture refuse
//! l'accueil (pas de média) et toute modale ouverte : le clic
//! droit ne doit ni traverser une modale ni mettre en pause.

use crate::menus::{find_item, Menu, MenuContext, MenuItem};

/// Id du menu contextuel dans la liste des menus (à côté des
/// familles Pandia, Fichier, Lecture…).
pub const CONTEXT_MENU_ID: &str = "contexte";

/// Titre affiché en tête du panneau (accent monochrome côté
/// interface, panda détouré à côté).
pub const CONTEXT_MENU_TITLE: &str = "Pandia";

/// Libellé sentinelle passé au gestionnaire de familles de
/// `main.rs` pour ouvrir le menu contextuel : aucune famille
/// de la barre ne porte ce nom, donc aucun conflit possible.
pub const OPEN_CONTEXT_SENTINEL: &str = "contexte-video";

/// Id du menu contextuel d'une ligne de sidebar (playlist
/// ou historique) dans la liste des menus, à côté du menu
/// contextuel vidéo. Même panneau, même navigation clavier
/// (`menu_nav.rs`), ancre au point du clic droit.
pub const ROW_CONTEXT_MENU_ID: &str = "contexte-ligne";

/// Sentinelle d'ouverture du menu de ligne, même principe
/// que [`OPEN_CONTEXT_SENTINEL`] : le gestionnaire de
/// familles reconstruit un instantané frais (familles
/// incluses, pour le survol de la barre) puis y ajoute le
/// menu de la ligne visée, validée à ce moment-là.
pub const OPEN_ROW_CONTEXT_SENTINEL: &str = "contexte-ligne-ouvrir";

/// Id du menu chemin ouvert en cliquant le panda/titre fin,
/// façon menu de chemin IINA/macOS : fichier en cours,
/// dossiers parents, copie du chemin ou de l'adresse et
/// nouvelle fenêtre. Même panneau ancré que les menus
/// contextuels, aucune pause au clic.
pub const TITLE_PATH_MENU_ID: &str = "contexte-titre";

/// Sentinelle d'ouverture du menu chemin du titre, même
/// principe que les autres menus ancrés.
pub const OPEN_TITLE_PATH_SENTINEL: &str = "contexte-titre-ouvrir";

/// Surface dont vient la ligne visée par le clic droit :
/// sidebar playlist, sidebar/fenêtre historique, ou
/// récents de l'accueil (même liste que l'historique,
/// panneau fermé, aucun média).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    Playlist,
    History,
    Home,
}

impl RowKind {
    /// Panneau (et onglet playlist) qui affiche ces lignes :
    /// playlist = panneau 1 onglet 0, historique = panneau 3.
    /// Tout autre panneau/onglet (chapitres, réglages
    /// rapides, Réglages) n'a pas de menu de ligne.
    pub fn for_panel(panel: i32, tab: i32) -> Option<Self> {
        match (panel, tab) {
            (1, 0) => Some(Self::Playlist),
            (3, _) => Some(Self::History),
            _ => None,
        }
    }

    pub fn title(self) -> &'static str {
        self.title_lang(false)
    }

    pub fn title_lang(self, lang_en: bool) -> &'static str {
        match (self, lang_en) {
            (Self::Playlist, _) => "Playlist",
            (Self::History, true) => "History",
            (Self::History, false) => "Historique",
            (Self::Home, true) => "Recents",
            (Self::Home, false) => "Récents",
        }
    }
}

/// Ligne visée, capturée à l'ouverture : l'empreinte
/// complète de la liste (chemins dans l'ordre) est
/// revérifiée au moment de l'action, car la liste peut
/// bouger menu ouvert (fin de fichier, historique
/// réordonné par une nouvelle lecture). Empreinte seule
/// par chemin insuffisante : deux occurrences du même
/// fichier sont indiscernables, un déplacement entre
/// doublons validerait la mauvaise ligne. Liste changée,
/// même ailleurs = aucune action, plutôt qu'agir sur la
/// mauvaise occurrence (audit conseil 18 déc.).
/// Pourquoi les sous-titres associés sont indisponibles
/// pour cette ligne (raison dite dans le libellé grisé,
/// jamais une entrée morte). `None` dans
/// [`RowSubtitles`] = associés listés (possiblement
/// aucun, voir `NoneFound`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubtitleBlock {
    /// Flux distant : pas de dossier à scanner.
    Stream,
    /// Fichier absent grisé façon IINA.
    Missing,
    /// Audio seul : pas de sous-titres.
    AudioOnly,
    /// Ni vidéo locale ni audio (liste imbriquée…).
    NotVideo,
    /// Dossier réseau (UNC ou lettre mappée) : jamais
    /// scanné sur le thread interface, l'ajout manuel
    /// reste possible.
    Network,
    /// Dossier local scanné : aucun associé.
    NoneFound,
}

impl SubtitleBlock {
    /// Raison courte accolée au libellé grisé.
    pub fn label_reason(self) -> &'static str {
        self.label_reason_lang(false)
    }

    pub fn label_reason_lang(self, lang_en: bool) -> &'static str {
        match (self, lang_en) {
            (Self::Stream, true) => "remote stream",
            (Self::Stream, false) => "flux distant",
            (Self::Missing, true) => "file not found",
            (Self::Missing, false) => "fichier introuvable",
            (Self::AudioOnly, true) => "audio only",
            (Self::AudioOnly, false) => "audio seul",
            (Self::NotVideo, true) => "not a local video",
            (Self::NotVideo, false) => "pas une vidéo locale",
            (Self::Network, true) => "network folder not scanned",
            (Self::Network, false) => "dossier réseau non scanné",
            (Self::NoneFound, true) => "none in folder",
            (Self::NoneFound, false) => "aucun dans le dossier",
        }
    }

    /// L'ajout manuel d'un fichier reste-t-il possible ?
    /// Oui dès que la ligne est une vidéo lisible, dossier
    /// réseau compris (le dialogue choisit, aucun scan).
    pub fn can_add(self) -> bool {
        matches!(self, Self::Network | Self::NoneFound)
    }
}

/// État sous-titres d'une ligne playlist, capturé à
/// l'ouverture du menu (scan du dossier une seule fois,
/// jamais à chaque refresh) et porté par [`RowTarget`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowSubtitles {
    /// Chemins complets des associés, triés.
    pub associated: Vec<String>,
    /// Association externe mémorisée pour ce film
    /// (coche + « mauvais sous-titre »), si elle existe.
    pub memorized: Option<String>,
    /// Blocage des associés, `None` si listés.
    pub block: Option<SubtitleBlock>,
    /// Scan borné dépassé : liste possiblement
    /// incomplète, dit dans le libellé.
    pub truncated: bool,
}

impl Default for RowSubtitles {
    /// Aucun associé connu : parent grisé « aucun dans
    /// le dossier », ajout manuel possible.
    fn default() -> Self {
        Self {
            associated: Vec::new(),
            memorized: None,
            block: Some(SubtitleBlock::NoneFound),
            truncated: false,
        }
    }
}

impl RowSubtitles {
    /// Libellé du parent « Sous-titres associés ».
    pub fn parent_label(&self) -> String {
        self.parent_label_lang(false)
    }

    pub fn parent_label_lang(&self, lang_en: bool) -> String {
        let base = if lang_en {
            "Associated Subtitles"
        } else {
            "Sous-titres associés"
        };
        match self.block {
            Some(SubtitleBlock::NoneFound) if self.truncated => {
                if lang_en {
                    format!("{base} — none found (folder too large, partial scan)")
                } else {
                    format!("{base} — aucun trouvé (dossier trop grand, scan partiel)")
                }
            }
            Some(block) => format!(
                "{base} — {}", block.label_reason_lang(lang_en)),
            None if self.truncated => {
                if lang_en {
                    format!("{base} (folder too large, partial list)")
                } else {
                    format!("{base} (dossier trop grand, liste partielle)")
                }
            }
            None => base.to_string(),
        }
    }

    /// Ajout manuel possible (vidéo lisible, associés
    /// listés ou blocage qui l'autorise).
    pub fn can_add(&self) -> bool {
        self.block.is_none_or(|block| block.can_add())
    }

    /// Cet associé est-il celui mémorisé pour le film ?
    /// Comparaison casse/séparateurs libres (Windows).
    pub fn is_memorized(&self, path: &str) -> bool {
        let norm = |s: &str| s.replace('\\', "/").to_lowercase();
        self.memorized
            .as_deref()
            .is_some_and(|m| norm(m) == norm(path))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowTarget {
    pub kind: RowKind,
    pub index: usize,
    pub identity: String,
    /// Chemins de toute la liste à l'ouverture, dans
    /// l'ordre : l'empreinte revérifiée à l'action.
    pub snapshot: Vec<String>,
    /// Sous-titres de la ligne, capturés à l'ouverture
    /// (playlist seulement ; historique = défaut vide,
    /// son menu ne les propose pas).
    pub subtitles: RowSubtitles,
}

impl RowTarget {
    /// La cible désigne-t-elle toujours la même ligne, dans
    /// le même panneau, liste strictement inchangée ?
    /// `current` est la liste des chemins actuelle, dans
    /// l'ordre.
    pub fn still_valid(
        &self,
        panels: crate::layout::DualPanels,
        playlist_tab: i32,
        current: &[String],
    ) -> bool {
        // Deux sidebars simultanées : la cible reste valide
        // tant que SON panneau est ouvert (playlist onglet
        // Playlist, ou historique), même si l'autre famille
        // est ouverte et focalisée à côté.
        (match self.kind {
            RowKind::Home => !panels.any_open(),
            RowKind::Playlist => {
                panels.playlist_open && playlist_tab == 0
            }
            RowKind::History => panels.settings_panel == 3,
        })
            && current == self.snapshot.as_slice()
            && current.get(self.index).map(String::as_str)
                == Some(self.identity.as_str())
    }
}

/// Action d'un menu de ligne. Aucune action nouvelle :
/// chacune est redispatchée par `main.rs` vers le callback
/// déjà existant de la sidebar (`panel-item` pour lire,
/// `playlist-action` monter/descendre/retirer,
/// `history-remove` retirer), qui revalide panneau et
/// bornes. Zéro action morte par construction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowAction {
    Play,
    PlayNext,
    CopyAddress,
    OpenBrowser,
    MoveUp,
    MoveDown,
    Remove,
    SelectAll,
    RemoveSelected,
    MoveSelectedUp,
    MoveSelectedDown,
    Trash,
    OpenNewWindow,
    ShowExplorer,
    /// Parent du sous-menu des associés (cascade, jamais
    /// dispatché ; grisé avec raison si indisponible).
    SubtitlesParent,
    /// Associé numéro `n` de la liste capturée dans
    /// [`RowTarget`] (id dynamique revérifié au dispatch :
    /// empreinte de liste + fichier encore présent).
    AssociatedSubtitle(usize),
    /// Ajouter un fichier de sous-titres… (dialogue).
    AddSubtitle,
    /// Mauvais sous-titre : retirer l'association
    /// mémorisée, sans supprimer aucun fichier.
    RemoveSubtitle,
    /// Ajouter/retirer des favoris playlist (coché =
    /// déjà favori, même geste que l'étoile au survol).
    Favorite,
}

impl RowAction {
    /// Id de menu ; l'associé dynamique porte son rang
    /// dans la liste capturée (`…sous-titres.2`).
    pub fn id(self) -> String {
        if let Self::AssociatedSubtitle(n) = self {
            return format!("contexte.ligne.sous-titres.{n}");
        }
        self.static_id().to_string()
    }

    fn static_id(self) -> &'static str {
        match self {
            Self::Play => "contexte.ligne.lire",
            Self::PlayNext => "contexte.ligne.jouer-ensuite",
            Self::CopyAddress => "contexte.ligne.copier-adresse",
            Self::OpenBrowser => "contexte.ligne.ouvrir-navigateur",
            Self::MoveUp => "contexte.ligne.monter",
            Self::MoveDown => "contexte.ligne.descendre",
            Self::Remove => "contexte.ligne.retirer",
            Self::SelectAll => "contexte.ligne.tout-selectionner",
            Self::RemoveSelected => "contexte.ligne.retirer-selection",
            Self::MoveSelectedUp => "contexte.ligne.monter-selection",
            Self::MoveSelectedDown => "contexte.ligne.descendre-selection",
            Self::Trash => "contexte.ligne.corbeille",
            Self::OpenNewWindow => "contexte.ligne.nouvelle-fenetre",
            Self::ShowExplorer => "contexte.ligne.explorateur",
            Self::SubtitlesParent => "contexte.ligne.sous-titres",
            Self::AssociatedSubtitle(_) => "contexte.ligne.sous-titres",
            Self::AddSubtitle => "contexte.ligne.sous-titres.ajouter",
            Self::RemoveSubtitle => "contexte.ligne.sous-titres.retirer",
            Self::Favorite => "contexte.ligne.favori",
        }
    }

    pub fn parse(id: &str) -> Option<Self> {
        // Associé dynamique : rang borné dans la liste
        // capturée, revérifié au dispatch.
        if let Some(rest) = id.strip_prefix("contexte.ligne.sous-titres.") {
            if let Ok(n) = rest.parse::<usize>() {
                return Some(Self::AssociatedSubtitle(n));
            }
        }
        [
            Self::Play,
            Self::PlayNext,
            Self::CopyAddress,
            Self::OpenBrowser,
            Self::MoveUp,
            Self::MoveDown,
            Self::Remove,
            Self::SelectAll,
            Self::RemoveSelected,
            Self::MoveSelectedUp,
            Self::MoveSelectedDown,
            Self::Trash,
            Self::OpenNewWindow,
            Self::ShowExplorer,
            Self::SubtitlesParent,
            Self::AddSubtitle,
            Self::RemoveSubtitle,
            Self::Favorite,
        ]
        .into_iter()
        .find(|action| action.static_id() == id)
    }

    /// Raison affichée quand l'entrée grisée est cliquée
    /// (bornes de la playlist), `None` si jamais grisée.
    pub fn disabled_reason(self) -> Option<&'static str> {
        match self {
            Self::MoveUp => {
                Some("Déjà en tête de la liste : rien à monter")
            }
            Self::MoveDown => {
                Some("Déjà en fin de liste : rien à descendre")
            }
            // Lire n'est grisé que pour une entrée
            // absente grisée façon IINA.
            Self::Play => Some(
                "Entrée introuvable ou liste non dépliée : grisée, non lisible, retirable de la liste"),
            Self::PlayNext => Some(
                "Déjà en cours, déjà le suivant, introuvable, ou rien en cours de lecture"),
            Self::CopyAddress => None,
            Self::OpenBrowser => Some(
                "Ouvrir dans le navigateur : adresse http/https seulement"),
            Self::Remove => None,
            Self::Favorite => None,
            Self::SelectAll => Some(
                "Toute la liste est déjà sélectionnée"),
            Self::RemoveSelected => Some(
                "Sélectionnez d’abord des éléments (Ctrl+clic)"),
            Self::MoveSelectedUp => Some(
                "Aucun élément sélectionné ne peut monter"),
            Self::MoveSelectedDown => Some(
                "Aucun élément sélectionné ne peut descendre"),
            Self::Trash => Some(
                "Corbeille impossible pour cette entrée (flux, réseau, fichier absent ou lien) : rien n'a été supprimé"),
            Self::OpenNewWindow => Some(
                "Entrée introuvable : rien à ouvrir dans une nouvelle fenêtre"),
            Self::ShowExplorer => Some(
                "Fichier introuvable ou flux distant : rien à afficher dans l’Explorateur"),
            // La raison précise est dans le libellé grisé
            // (flux, absent, audio seul, réseau, aucun) ;
            // la notice la redit en phrase.
            Self::SubtitlesParent => Some(
                "Sous-titres associés indisponibles pour cette ligne : voir la raison dans le menu"),
            Self::AssociatedSubtitle(_) => None,
            Self::AddSubtitle => Some(
                "Ajout de sous-titres impossible pour cette ligne (flux, fichier absent ou audio seul)"),
            Self::RemoveSubtitle => None,
        }
    }

    pub fn disabled_reason_lang(
        self,
        lang_en: bool,
    ) -> Option<&'static str> {
        if !lang_en {
            return self.disabled_reason();
        }
        match self {
            Self::MoveUp => Some("Already at the top of the list: nothing to move up"),
            Self::MoveDown => Some("Already at the bottom of the list: nothing to move down"),
            Self::Play => Some("Item not found or list not expanded: dimmed, cannot play, can be removed from the list"),
            Self::PlayNext => Some("Already playing, already next, not found, or nothing is playing"),
            Self::CopyAddress => None,
            Self::OpenBrowser => Some("Open in Browser: http/https addresses only"),
            Self::Remove => None,
            Self::SelectAll => Some("The whole list is already selected"),
            Self::RemoveSelected => Some("Select items first (Ctrl+click)"),
            Self::MoveSelectedUp => Some("No selected item can move up"),
            Self::MoveSelectedDown => Some("No selected item can move down"),
            Self::Trash => Some("Cannot move this item to the Trash (stream, network, missing file or link): nothing was deleted"),
            Self::OpenNewWindow => Some("Item not found: nothing to open in a new window"),
            Self::ShowExplorer => Some("File not found or remote stream: nothing to show in Explorer"),
            Self::SubtitlesParent => Some("Associated subtitles unavailable for this item: see the reason in the menu"),
            Self::AssociatedSubtitle(_) => None,
            Self::AddSubtitle => Some("Cannot add subtitles for this item (stream, missing file or audio only)"),
            Self::RemoveSubtitle => None,
            Self::Favorite => None,
        }
    }
}

fn row_item(
    action: RowAction,
    label: &str,
    enabled: bool,
    checked: Option<bool>,
) -> MenuItem {
    MenuItem {
        id: action.id(),
        stable_key: None,
        label: label.to_string(),
        shortcut: None,
        enabled,
        checked,
        submenu: Vec::new(),
        separator: false,
    }
}

/// Menu contextuel d'une ligne playlist façon IINA
/// (cahier §6) : Lire (coché si en cours, grisé
/// « introuvable » si absent), Jouer ensuite (grisé si
/// déjà en cours, déjà le suivant, absent ou rien en
/// cours), Ouvrir dans une nouvelle fenêtre,
/// Monter/Descendre (ou le bloc sélectionné),
/// Retirer de la liste / la sélection, Tout
/// sélectionner, puis selon la nature : flux =
/// Ouvrir dans le navigateur (http/https seulement,
/// grisé avec raison pour rtsp/rtmp) + Copier
/// l'adresse ; sous-titres associés/ajouter/mauvais
/// sous-titre (état capturé à l'ouverture, voir
/// [`RowSubtitles`]) ; fichier local = Afficher dans
/// l'Explorateur + Déplacer dans la corbeille…
/// (grisée avec raison si non éligible, confirmation
/// côté main.rs, jamais définitive).
/// Ligne saisie dans une sélection de plusieurs :
/// Jouer ensuite vise le bloc sélectionné lisible
/// (`play_next_selected` = nombre de candidats et
/// effet réel, calculés par le modèle ; `None` =
/// ligne seule). `None` si la ligne n'existe pas :
/// pas de menu mort.
#[allow(clippy::too_many_arguments)]
pub fn playlist_row_menu(
    index: usize,
    count: usize,
    current: Option<usize>,
    missing: bool,
    selected_count: usize,
    can_move_selected_up: bool,
    can_move_selected_down: bool,
    trash_enabled: bool,
    is_stream: bool,
    play_next_selected: Option<(usize, bool)>,
    browser_enabled: bool,
    subtitles: &RowSubtitles,
) -> Option<Menu> {
    playlist_row_menu_lang(
        index, count, current, missing, selected_count,
        can_move_selected_up, can_move_selected_down,
        trash_enabled, is_stream, play_next_selected,
        browser_enabled, subtitles, false, false)
}

#[allow(clippy::too_many_arguments)]
pub fn playlist_row_menu_lang(
    index: usize,
    count: usize,
    current: Option<usize>,
    missing: bool,
    selected_count: usize,
    can_move_selected_up: bool,
    can_move_selected_down: bool,
    trash_enabled: bool,
    is_stream: bool,
    play_next_selected: Option<(usize, bool)>,
    browser_enabled: bool,
    subtitles: &RowSubtitles,
    favorite: bool,
    lang_en: bool,
) -> Option<Menu> {
    if index >= count {
        return None;
    }
    let can_play_next = match play_next_selected {
        // Bloc sélectionné : le modèle a déjà exclu
        // courant et absentes ; grisé si déjà en place
        // ou aucun candidat.
        Some((_, can)) => can,
        None => !missing
            && current.is_some_and(|cur| index != cur && index != cur + 1),
    };
    let tr = |fr: &'static str, en: &'static str| {
        if lang_en { en } else { fr }
    };
    let play_next_label = match play_next_selected {
        Some((n, _)) if n > 1 => {
            if lang_en {
                format!("Play the {n} Selected Items Next")
            } else {
                format!("Jouer ensuite les {n} éléments sélectionnés")
            }
        }
        Some((1, _)) => tr(
            "Jouer ensuite l’élément sélectionné",
            "Play the Selected Item Next").to_string(),
        _ => tr("Jouer ensuite", "Play Next").to_string(),
    };
    let mut items = vec![
        row_item(
            RowAction::Play,
            if missing { tr("Lire — introuvable", "Play — Not Found") } else { tr("Lire", "Play") },
            !missing,
            Some(current == Some(index)),
        ),
        row_item(
            RowAction::PlayNext,
            &play_next_label,
            can_play_next,
            None,
        ),
        row_item(
            RowAction::OpenNewWindow,
            tr("Ouvrir dans une nouvelle fenêtre", "Open in New Window"),
            !missing,
            None,
        ),
        // Favori aussi au menu (clic droit et
        // Maj+F10) : l'étoile de ligne n'apparaît
        // qu'au survol, le menu rend le geste
        // découvrable et utilisable au clavier.
        // Coché = déjà favori, libellé inverse.
        row_item(
            RowAction::Favorite,
            if favorite {
                tr("Retirer des favoris", "Remove from Favorites")
            } else {
                tr("Ajouter aux favoris", "Add to Favorites")
            },
            true,
            Some(favorite),
        ),
        separator(1),
        // Sélection de plusieurs : Monter/Descendre
        // déplacent tout le bloc d'un pas (équivalent
        // Narrator/clavier du glisser multi-lignes),
        // libellé avec le nombre, grisés seulement si
        // le bloc groupé est déjà au bord visé.
        if selected_count > 1 {
            row_item(
                RowAction::MoveSelectedUp,
                &if lang_en {
                    format!("Move Up the {selected_count} Selected Items")
                } else {
                    format!("Monter les {selected_count} éléments sélectionnés")
                },
                can_move_selected_up,
                None,
            )
        } else {
            row_item(RowAction::MoveUp, tr("Monter", "Move Up"), index > 0, None)
        },
        if selected_count > 1 {
            row_item(
                RowAction::MoveSelectedDown,
                &if lang_en {
                    format!("Move Down the {selected_count} Selected Items")
                } else {
                    format!("Descendre les {selected_count} éléments sélectionnés")
                },
                can_move_selected_down,
                None,
            )
        } else {
            row_item(
                RowAction::MoveDown,
                tr("Descendre", "Move Down"),
                index + 1 < count,
                None,
            )
        },
        separator(2),
        row_item(
            RowAction::Remove,
            tr("Retirer de la liste", "Remove from List"),
            true,
            None,
        ),
        row_item(
            RowAction::RemoveSelected,
            &if lang_en {
                format!("Remove the {selected_count} Selected Items")
            } else {
                format!("Retirer les {selected_count} éléments sélectionnés")
            },
            selected_count > 1,
            None,
        ),
        separator(3),
        row_item(
            RowAction::SelectAll,
            tr("Tout sélectionner", "Select All"),
            selected_count < count,
            None,
        ),
        separator(4),
    ];
    // Sous-titres du film (cahier §6) : associés du même
    // dossier en cascade (coché = mémorisé pour ce film),
    // ou parent grisé avec la raison dans le libellé ;
    // ajout manuel ; « mauvais sous-titre » seulement si
    // une association mémorisée existe à retirer.
    let mut parent = row_item(
        RowAction::SubtitlesParent,
        &subtitles.parent_label_lang(lang_en),
        subtitles.block.is_none() && !subtitles.associated.is_empty(),
        None,
    );
    if parent.enabled {
        parent.submenu = subtitles
            .associated
            .iter()
            .enumerate()
            .map(|(n, path)| {
                let label = path
                    .rsplit(['/', '\\'])
                    .next()
                    .unwrap_or(path.as_str());
                let mut item = row_item(
                    RowAction::AssociatedSubtitle(n),
                    label,
                    true,
                    Some(subtitles.is_memorized(path)),
                );
                // Clé stable = chemin : la sélection du
                // refresh suit le fichier, pas le rang.
                item.stable_key = Some(path.clone());
                item
            })
            .collect();
    }
    items.push(parent);
    items.push(row_item(
        RowAction::AddSubtitle,
        tr("Ajouter un fichier de sous-titres…", "Add Subtitle File…"),
        subtitles.can_add(),
        None,
    ));
    if let Some(memorized) = &subtitles.memorized {
        // Nommer le fichier associé : l'utilisateur sait
        // exactement ce qu'il retire, même si l'associé
        // vient d'un autre dossier (ajout manuel).
        let name = memorized
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(memorized.as_str());
        items.push(row_item(
            RowAction::RemoveSubtitle,
            &if lang_en {
                format!("Remove Subtitle Association ({name})")
            } else {
                format!("Mauvais sous-titre — ne plus associer ({name})")
            },
            true,
            None,
        ));
    }
    items.push(separator(5));
    if is_stream {
        items.push(row_item(
            RowAction::OpenBrowser,
            tr("Ouvrir dans le navigateur", "Open in Browser"),
            browser_enabled,
            None,
        ));
        items.push(row_item(
            RowAction::CopyAddress,
            tr("Copier l’adresse", "Copy Address"),
            true,
            None,
        ));
    } else {
        items.push(row_item(
            RowAction::ShowExplorer,
            tr("Afficher dans l’Explorateur", "Show in Explorer"),
            !missing,
            None,
        ));
        items.push(row_item(
            RowAction::Trash,
            tr("Déplacer dans la corbeille…", "Move to Trash…"),
            trash_enabled,
            None,
        ));
    }
    Some(Menu {
        id: ROW_CONTEXT_MENU_ID.to_string(),
        label: RowKind::Playlist.title_lang(lang_en).to_string(),
        items,
    })
}

/// Menu contextuel d'une ligne d'historique façon IINA
/// (cahier §4) : Ouvrir, Retirer de l'historique
/// (l'entrée seulement, comme le ✕ existant), Déplacer
/// dans la corbeille… (le fichier, confirmation et
/// identité obligatoires côté main.rs). Corbeille
/// grisée avec raison quand l'entrée n'est pas un
/// fichier local éligible. `None` si la ligne n'existe
/// pas.
pub fn history_row_menu(
    index: usize,
    count: usize,
    trash_enabled: bool,
    is_stream: bool,
    browser_enabled: bool,
    title: &str,
) -> Option<Menu> {
    history_row_menu_lang(
        index, count, trash_enabled, is_stream,
        browser_enabled, title, false)
}

pub fn history_row_menu_lang(
    index: usize,
    count: usize,
    trash_enabled: bool,
    is_stream: bool,
    browser_enabled: bool,
    title: &str,
    lang_en: bool,
) -> Option<Menu> {
    if index >= count {
        return None;
    }
    let tr = |fr: &'static str, en: &'static str| {
        if lang_en { en } else { fr }
    };
    // Flux : rien à montrer dans l'Explorateur ni à
    // jeter ; navigateur http/https et copie d'adresse
    // comme la playlist, jamais d'entrée morte.
    let items = if is_stream {
        vec![
            row_item(RowAction::Play, tr("Ouvrir", "Open"), true, None),
            row_item(
                RowAction::OpenNewWindow,
                tr("Ouvrir dans une nouvelle fenêtre", "Open in New Window"),
                true,
                None,
            ),
            row_item(
                RowAction::OpenBrowser,
                tr("Ouvrir dans le navigateur", "Open in Browser"),
                browser_enabled,
                None,
            ),
            row_item(
                RowAction::CopyAddress,
                tr("Copier l’adresse", "Copy Address"),
                true,
                None,
            ),
            separator(1),
            row_item(
                RowAction::Remove,
                tr("Retirer de l’historique", "Remove from History"),
                true,
                None,
            ),
        ]
    } else {
        vec![
            row_item(RowAction::Play, tr("Ouvrir", "Open"), true, None),
            row_item(
                RowAction::OpenNewWindow,
                tr("Ouvrir dans une nouvelle fenêtre", "Open in New Window"),
                true,
                None,
            ),
            row_item(
                RowAction::ShowExplorer,
                tr("Afficher dans l’Explorateur", "Show in Explorer"),
                true,
                None,
            ),
            separator(1),
            row_item(
                RowAction::Remove,
                tr("Retirer de l’historique", "Remove from History"),
                true,
                None,
            ),
            row_item(
                RowAction::Trash,
                tr("Déplacer dans la corbeille…", "Move to Trash…"),
                trash_enabled,
                None,
            ),
        ]
    };
    Some(Menu {
        id: ROW_CONTEXT_MENU_ID.to_string(),
        label: title.to_string(),
        items,
    })
}

/// Menu de ligne selon la sidebar d'origine.
pub fn row_menu(
    kind: RowKind,
    index: usize,
    count: usize,
    current: Option<usize>,
    missing: bool,
    selected_count: usize,
    can_move_selected_up: bool,
    can_move_selected_down: bool,
    trash_enabled: bool,
    is_stream: bool,
    play_next_selected: Option<(usize, bool)>,
    browser_enabled: bool,
    subtitles: &RowSubtitles,
) -> Option<Menu> {
    row_menu_lang(
        kind, index, count, current, missing,
        selected_count, can_move_selected_up,
        can_move_selected_down, trash_enabled, is_stream,
        play_next_selected, browser_enabled, subtitles, false, false)
}

#[allow(clippy::too_many_arguments)]
pub fn row_menu_lang(
    kind: RowKind,
    index: usize,
    count: usize,
    current: Option<usize>,
    missing: bool,
    selected_count: usize,
    can_move_selected_up: bool,
    can_move_selected_down: bool,
    trash_enabled: bool,
    is_stream: bool,
    play_next_selected: Option<(usize, bool)>,
    browser_enabled: bool,
    subtitles: &RowSubtitles,
    favorite: bool,
    lang_en: bool,
) -> Option<Menu> {
    match kind {
        RowKind::Playlist => {
            playlist_row_menu_lang(
                index, count, current, missing, selected_count,
                can_move_selected_up, can_move_selected_down,
                trash_enabled, is_stream,
                play_next_selected, browser_enabled, subtitles,
                favorite, lang_en)
        }
        RowKind::History | RowKind::Home => history_row_menu_lang(
            index, count, trash_enabled, is_stream,
            browser_enabled, kind.title_lang(lang_en), lang_en),
    }
}

/// Le clic droit sur une ligne doit-il ouvrir son menu ?
/// Seulement playlist/historique et aucune modale ouverte :
/// contrairement à la vidéo, aucun média n'est exigé
/// (l'historique s'ouvre depuis l'accueil), et le clic ne
/// met jamais en pause.
pub fn should_open_row_context(
    panel: i32,
    tab: i32,
    modal_open: bool,
) -> Option<RowKind> {
    if modal_open {
        return None;
    }
    RowKind::for_panel(panel, tab)
}

/// Le clic droit sur un récent de l'accueil doit-il
/// ouvrir son menu ? Accueil seul (aucun média), aucune
/// modale : pendant un film les récents sont masqués et
/// un callback périmé n'ouvre rien.
pub fn should_open_home_context(
    has_media: bool,
    modal_open: bool,
) -> bool {
    !has_media && !modal_open
}

/// Cible du menu contextuel ouvert au clavier (Maj+F10 ou
/// touche Menu, convention Windows) : la ligne sélectionnée
/// quand il y en a une, sinon la vidéo en cours, sinon rien
/// (F10 seul garde alors la barre de menus).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyboardContextTarget {
    Home(usize),
    Playlist(usize),
    /// Ligne affichée de la sidebar historique (en-têtes
    /// de groupe compris dans le compte) : le callback de
    /// ligne la convertit en entrée réelle par sa carte,
    /// comme le clic droit.
    History(usize),
    Video,
}

/// Décision pure Maj+F10 / touche Menu. Priorité à la
/// surface visible : récent sélectionné à l'accueil,
/// sélection (ou élément courant) dans la sidebar playlist
/// ouverte, entrée sélectionnée dans la sidebar
/// historique ouverte, puis vidéo panneau fermé seulement.
/// Aucune modale ne doit être ouverte ; sidebar historique
/// sans sélection = aucun menu plutôt qu'un menu vidéo
/// qui suggérerait la mauvaise cible.
#[allow(clippy::too_many_arguments)]
pub fn keyboard_context_target(
    has_media: bool,
    panel: i32,
    tab: i32,
    modal_open: bool,
    home_selected: Option<usize>,
    playlist_selected: Option<usize>,
    playlist_current: Option<usize>,
    history_selected_row: Option<usize>,
) -> Option<KeyboardContextTarget> {
    if modal_open {
        return None;
    }
    if !has_media && panel == 0 {
        return home_selected.map(KeyboardContextTarget::Home);
    }
    if panel == 1 && tab == 0 {
        return playlist_selected
            .or(playlist_current)
            .map(KeyboardContextTarget::Playlist);
    }
    if panel == 3 {
        return history_selected_row
            .map(KeyboardContextTarget::History);
    }
    if panel != 0 {
        return None;
    }
    has_media.then_some(KeyboardContextTarget::Video)
}

/// Ancre clavier bornée dans la fenêtre : près de la ligne
/// visée quand elle est connue, au centre pour la vidéo.
/// Valeurs non finies ou fenêtre minuscule = marge sûre ;
/// la publication du menu borne ensuite le panneau entier.
pub fn keyboard_context_anchor(
    target: KeyboardContextTarget,
    window_w: f32,
    window_h: f32,
    panel_x: f32,
) -> (f32, f32) {
    let sane = |v: f32, fallback: f32| {
        if v.is_finite() && v > 0.0 { v } else { fallback }
    };
    let w = sane(window_w, 560.0);
    let h = sane(window_h, 440.0);
    let clamp = |v: f32, max: f32| v.clamp(8.0, (max - 8.0).max(8.0));
    // x réel du panneau visé (deux sidebars, même côté
    // compris) : l'ancre tombe dans sa colonne, jamais
    // dans la sidebar voisine ni sur la vidéo.
    let panel_x = if panel_x.is_finite() {
        panel_x.clamp(0.0, w)
    } else {
        0.0
    };
    match target {
        KeyboardContextTarget::Home(index) => (
            clamp(64.0, w),
            clamp(176.0 + index as f32 * 32.0, h),
        ),
        KeyboardContextTarget::Playlist(index) => {
            (clamp(panel_x + 48.0, w), clamp(128.0 + index as f32 * 36.0, h))
        }
        KeyboardContextTarget::History(row) => {
            // Recherche et basculeur de groupes au-dessus
            // des lignes : ancre approximative décalée
            // d'autant, bornée comme les autres (la ligne
            // exacte peut être défilée, le menu reste dans
            // la fenêtre).
            (clamp(panel_x + 48.0, w), clamp(192.0 + row as f32 * 36.0, h))
        }
        KeyboardContextTarget::Video => (clamp(w / 2.0, w), clamp(h / 2.0, h)),
    }
}

/// Groupes d'ids repris des menus existants, dans l'ordre
/// d'un menu contextuel de lecteur : lecture, fenêtre,
/// pistes, image, puis capture/inspecteur/préférences. Un
/// séparateur n'est inséré qu'entre deux groupes non vides.
const GROUPS: &[&[&str]] = &[
    &[
        "lecture.pause",
        "lecture.favori",
        "lecture.fichier_suivant",
        "lecture.fichier_precedent",
        "lecture.afficher_heure",
    ],
    &["video.plein_ecran", "video.pip", "video.mode_musique"],
    &["audio.piste", "audio.muet", "sous_titres.piste"],
    &["video.format", "video.rognage"],
    &[
        "lecture.capture",
        "fenetre.inspecteur",
        "pandia.preferences",
    ],
];

fn separator(index: usize) -> MenuItem {
    MenuItem {
        id: format!("contexte.sep.{index}"),
        stable_key: None,
        label: String::new(),
        shortcut: None,
        enabled: false,
        checked: None,
        submenu: Vec::new(),
        separator: true,
    }
}

/// Compose le menu contextuel depuis un instantané de menus
/// déjà construit (même contexte, mêmes coches/grisés que la
/// barre de menus). Les éléments sont clonés tels quels :
/// sous-menus de pistes, format et rognage compris.
pub fn context_menu_from_menus(menus: &[Menu]) -> Menu {
    let mut items: Vec<MenuItem> = Vec::new();
    let mut seen: Vec<&str> = Vec::new();
    let mut separator_index = 0usize;
    for group in GROUPS {
        let mut group_items: Vec<MenuItem> = Vec::new();
        for id in *group {
            if seen.contains(id) {
                continue;
            }
            if let Some(item) = find_item(menus, id) {
                seen.push(id);
                group_items.push(item.clone());
            }
        }
        if group_items.is_empty() {
            continue;
        }
        if !items.is_empty() {
            separator_index += 1;
            items.push(separator(separator_index));
        }
        items.extend(group_items);
    }
    Menu {
        id: CONTEXT_MENU_ID.to_string(),
        label: CONTEXT_MENU_TITLE.to_string(),
        items,
    }
}

/// Menu contextuel directement depuis le contexte de menu.
pub fn build_context_menu(ctx: &MenuContext) -> Menu {
    context_menu_from_menus(&crate::menus::build_menus(ctx))
}

/// Le clic droit doit-il ouvrir le menu ? Seulement avec un
/// média en cours et aucune modale ouverte (rognage, delogo,
/// corbeille, édition, adresse, inspecteur, à propos) : ces
/// modales gardent la main, le menu ne s'empile pas dessus.
pub fn should_open_context(has_media: bool, modal_open: bool) -> bool {
    has_media && !modal_open
}

/// Position du panneau contextuel : au point du clic, bornée
/// dans la fenêtre avec une marge. Près du bord droit ou bas,
/// le panneau est décalé vers l'intérieur (comme les menus
/// natifs) plutôt que coupé ou retourné de l'autre côté du
/// curseur. Panneau plus grand que la fenêtre : plaqué à la
/// marge, il défilera. Toute valeur non finie retombe sur la
/// marge : jamais de panneau perdu hors écran.
pub fn clamp_context_position(
    window_w: f32,
    window_h: f32,
    click_x: f32,
    click_y: f32,
    panel_w: f32,
    panel_h: f32,
    margin: f32,
) -> (f32, f32) {
    let sane = |v: f32, fallback: f32| if v.is_finite() { v } else { fallback };
    let margin = sane(margin, 8.0).max(0.0);
    let window_w = sane(window_w, panel_w + 2.0 * margin).max(0.0);
    let window_h = sane(window_h, panel_h + 2.0 * margin).max(0.0);
    let panel_w = sane(panel_w, 0.0).max(0.0);
    let panel_h = sane(panel_h, 0.0).max(0.0);
    let max_x = (window_w - margin - panel_w).max(margin);
    let max_y = (window_h - margin - panel_h).max(margin);
    (
        sane(click_x, margin).clamp(margin, max_x),
        sane(click_y, margin).clamp(margin, max_y),
    )
}

/// Nature du média visé par le menu chemin du titre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitlePathKind {
    Local,
    Stream,
}

/// Rôle d'une ligne de chemin dans le menu du titre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitlePathEntryKind {
    /// Fichier ou dernier segment du flux, en cours.
    Current,
    /// Dossier parent local, ou préfixe d'adresse ouvrable
    /// dans le navigateur quand le schéma le permet.
    Ancestor,
    /// Dossiers intermédiaires masqués pour borner le menu.
    Ellipsis,
}

/// Une ligne du chemin : libellé déjà nettoyé pour
/// l'affichage, cible exacte gardée à part. Pour un flux,
/// la cible d'un ancêtre ne reprend ni identifiants
/// d'URL, ni requête, ni fragment : rien de secret ne
/// part dans le navigateur par un clic de dossier.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TitlePathEntry {
    pub label: String,
    pub target: String,
    pub kind: TitlePathEntryKind,
}

/// Cible du menu chemin, capturée au clic sur le titre :
/// identité exacte du média en cours et lignes du chemin
/// déjà bornées. Revérifiée à l'action : si le média a
/// changé menu ouvert, aucune action ne vise l'ancien
/// fichier.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TitlePathTarget {
    pub identity: String,
    pub kind: TitlePathKind,
    pub entries: Vec<TitlePathEntry>,
    pub browser_enabled: bool,
}

impl TitlePathTarget {
    pub fn still_valid(&self, current: &str) -> bool {
        !self.identity.is_empty() && self.identity == current.trim()
    }

    pub fn title(&self) -> &'static str {
        self.title_lang(false)
    }

    pub fn title_lang(&self, lang_en: bool) -> &'static str {
        match (self.kind, lang_en) {
            (TitlePathKind::Local, true) => "File Path",
            (TitlePathKind::Local, false) => "Chemin du fichier",
            (TitlePathKind::Stream, true) => "Stream Address",
            (TitlePathKind::Stream, false) => "Adresse du flux",
        }
    }
}

/// Actions du menu chemin du titre, parsées depuis les
/// ids du panneau : zéro action morte, chaque feuille
/// activable est dispatchée par `main.rs`, chaque grisée
/// porte sa raison.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitlePathAction {
    /// Afficher le fichier en cours dans l'Explorateur.
    Reveal,
    /// Ouvrir le dossier parent (ou le préfixe d'adresse)
    /// de la ligne `n` des entrées capturées.
    Ancestor(usize),
    /// Copier le chemin complet ou l'adresse complète,
    /// seulement sur ce geste explicite.
    Copy,
    OpenBrowser,
    NewWindow,
    Ellipsis,
    Info,
}

impl TitlePathAction {
    pub fn id(self) -> String {
        match self {
            Self::Reveal => "contexte.titre.reveler".into(),
            Self::Ancestor(n) => format!("contexte.titre.dossier.{n}"),
            Self::Copy => "contexte.titre.copier".into(),
            Self::OpenBrowser => "contexte.titre.navigateur".into(),
            Self::NewWindow => "contexte.titre.nouvelle-fenetre".into(),
            Self::Ellipsis => "contexte.titre.ellipse".into(),
            Self::Info => "contexte.titre.info".into(),
        }
    }

    pub fn parse(id: &str) -> Option<Self> {
        Some(match id {
            "contexte.titre.reveler" => Self::Reveal,
            "contexte.titre.copier" => Self::Copy,
            "contexte.titre.navigateur" => Self::OpenBrowser,
            "contexte.titre.nouvelle-fenetre" => Self::NewWindow,
            "contexte.titre.ellipse" => Self::Ellipsis,
            "contexte.titre.info" => Self::Info,
            _ => {
                let n = id.strip_prefix("contexte.titre.dossier.")?;
                if n.is_empty()
                    || !n.bytes().all(|b| b.is_ascii_digit())
                {
                    return None;
                }
                Self::Ancestor(n.parse().ok()?)
            }
        })
    }

    pub fn disabled_reason(self) -> Option<&'static str> {
        match self {
            Self::Ancestor(_) => Some(
                "Dossier du flux : ouverture dans le navigateur \
                 http/https seulement",
            ),
            Self::OpenBrowser => Some(
                "Ouvrir dans le navigateur : adresse http/https \
                 seulement",
            ),
            Self::Ellipsis => Some(
                "Dossiers intermédiaires masqués pour garder le \
                 menu lisible",
            ),
            Self::Info => Some("Élément en cours de lecture"),
            Self::Reveal | Self::Copy | Self::NewWindow => None,
        }
    }

    pub fn disabled_reason_lang(
        self,
        lang_en: bool,
    ) -> Option<&'static str> {
        if !lang_en {
            return self.disabled_reason();
        }
        match self {
            Self::Ancestor(_) => Some(
                "Stream folder: opening in the browser is http/https only"),
            Self::OpenBrowser => Some(
                "Open in Browser: http/https addresses only"),
            Self::Ellipsis => Some(
                "Intermediate folders hidden to keep the menu readable"),
            Self::Info => Some("Currently playing item"),
            Self::Reveal | Self::Copy | Self::NewWindow => None,
        }
    }
}

/// Le clic sur le titre doit-il ouvrir le menu chemin ?
/// Seulement avec un média en cours, un chemin connu et
/// aucune modale ouverte, comme le menu contextuel vidéo.
pub fn should_open_title_path(
    has_media: bool,
    modal_open: bool,
    identity: &str,
) -> bool {
    has_media && !modal_open && !identity.trim().is_empty()
}

fn title_label(raw: &str, fallback: &str) -> String {
    crate::menus::clean_menu_label(raw)
        .unwrap_or_else(|| fallback.to_string())
}

/// Borne les lignes du chemin : fichier, parents les plus
/// proches, ellipse dite, racine. Un chemin pathologique
/// à des centaines de dossiers ne produit jamais un menu
/// sans fin.
fn cap_title_entries(
    mut entries: Vec<TitlePathEntry>,
    lang_en: bool,
) -> Vec<TitlePathEntry> {
    const MAX: usize = 20;
    if entries.len() <= MAX {
        return entries;
    }
    let root = entries.pop().expect("entrées non vides");
    entries.truncate(MAX - 2);
    entries.push(TitlePathEntry {
        label: if lang_en { "… intermediate folders hidden" } else { "… dossiers intermédiaires masqués" }.into(),
        target: String::new(),
        kind: TitlePathEntryKind::Ellipsis,
    });
    entries.push(root);
    entries
}

fn local_title_target(identity: &str, lang_en: bool) -> Option<TitlePathTarget> {
    // Chemins d'appareil Windows : jamais un média, jamais
    // proposés à l'Explorateur.
    if identity.starts_with("\\\\.\\") || identity.starts_with("//./") {
        return None;
    }
    // Préfixe étendu : l'affichage montre le chemin
    // ordinaire, les cibles gardent le préfixe exact.
    let (prefix, rest) = if let Some(rest) =
        identity.strip_prefix("\\\\?\\UNC\\")
    {
        ("\\\\?\\UNC\\", rest)
    } else if let Some(rest) = identity.strip_prefix("\\\\?\\") {
        ("\\\\?\\", rest)
    } else {
        ("", identity)
    };
    let unc_extended = prefix == "\\\\?\\UNC\\";
    let windows_like = unc_extended
        || rest.contains('\\')
        || crate::launch::drive_letter_root(rest).is_some()
        || rest.starts_with("\\\\")
        || rest.starts_with("//");
    let sep = if windows_like { '\\' } else { '/' };
    let split = |s: &str| -> Vec<String> {
        if windows_like {
            s.split(['\\', '/'])
                .filter(|part| !part.is_empty())
                .map(str::to_string)
                .collect()
        } else {
            s.split('/')
                .filter(|part| !part.is_empty())
                .map(str::to_string)
                .collect()
        }
    };
    // Racine et composants, sans aucune sonde disque :
    // chemins Windows, UNC, racine Unix et relatifs sont
    // découpés lexicalement, `..` gardé tel quel (un lien
    // symbolique ne doit pas être résolu en douce).
    let (root_label, root_target, components): (
        Option<String>,
        Option<String>,
        Vec<String>,
    ) = if unc_extended || rest.starts_with("\\\\")
        || rest.starts_with("//")
    {
        let parts = split(rest);
        if parts.len() < 2 {
            return None;
        }
        let root = format!("\\\\{}\\{}", parts[0], parts[1]);
        let target = if unc_extended {
            format!("{prefix}{}\\{}", parts[0], parts[1])
        } else {
            root.clone()
        };
        (Some(root), Some(target), parts[2..].to_vec())
    } else if let Some(letter) =
        crate::launch::drive_letter_root(rest)
    {
        let root = format!("{letter}:\\");
        let target = format!("{prefix}{root}");
        (Some(root), Some(target), split(&rest[3..]))
    } else if rest.len() >= 2
        && rest.as_bytes()[0].is_ascii_alphabetic()
        && rest.as_bytes()[1] == b':'
    {
        // `Z:film.mkv` : relatif au dossier courant du
        // lecteur Z, inconnu ici. Fichier seul, aucun
        // dossier parent inventé.
        (None, None, split(&rest[2..]))
    } else if rest.starts_with(['\\', '/']) {
        let root = sep.to_string();
        (Some(root.clone()), Some(format!("{prefix}{root}")),
         split(rest))
    } else {
        (None, None, split(rest))
    };
    if components.is_empty() {
        return None;
    }
    // Cibles cumulatives du plus haut au plus proche, puis
    // lignes affichées du fichier vers la racine, comme le
    // menu de chemin macOS/IINA.
    let mut cumulative: Vec<(String, String)> = Vec::new();
    if let (Some(label), Some(target)) = (&root_label, &root_target) {
        cumulative.push((label.clone(), target.clone()));
    }
    let mut current = root_target.clone().unwrap_or_default();
    for (index, component) in components.iter().enumerate() {
        if index + 1 == components.len() {
            break;
        }
        if current.is_empty() {
            current = component.clone();
        } else if current.ends_with(['\\', '/']) {
            current.push_str(component);
        } else {
            current.push(sep);
            current.push_str(component);
        }
        let label = if component == ".." {
            if lang_en { "Parent Folder (..)" } else { "Dossier parent (..)" }.to_string()
        } else if component == "." {
            if lang_en { "Current Folder (.)" } else { "Dossier courant (.)" }.to_string()
        } else {
            title_label(component, if lang_en { "Unnamed Folder" } else { "Dossier sans nom" })
        };
        cumulative.push((label, current.clone()));
    }
    let file_label = title_label(
        components.last().expect("composants non vides"),
        if lang_en { "Unnamed File" } else { "Fichier sans nom" },
    );
    let mut entries = vec![TitlePathEntry {
        label: file_label,
        target: identity.to_string(),
        kind: TitlePathEntryKind::Current,
    }];
    entries.extend(cumulative.into_iter().rev().map(
        |(label, target)| TitlePathEntry {
            label,
            target,
            kind: TitlePathEntryKind::Ancestor,
        },
    ));
    Some(TitlePathTarget {
        identity: identity.to_string(),
        kind: TitlePathKind::Local,
        entries: cap_title_entries(entries, lang_en),
        browser_enabled: false,
    })
}

/// Décode un segment d'adresse pour l'affichage seulement :
/// `%20` devient un espace, mais `%2F`/`%5C` restent
/// encodés (un séparateur caché ne doit pas dessiner un
/// faux dossier), et le nettoyage des libellés retire
/// contrôles et caractères de direction.
fn stream_segment_label(raw: &str, lang_en: bool) -> String {
    let bytes = raw.as_bytes();
    let mut decoded: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && (bytes[i + 1] as char).is_ascii_hexdigit()
            && (bytes[i + 2] as char).is_ascii_hexdigit()
        {
            let hex = &raw[i + 1..i + 3];
            if let Ok(value) = u8::from_str_radix(hex, 16) {
                if value == b'/' || value == b'\\' {
                    decoded.extend_from_slice(&bytes[i..i + 3]);
                } else {
                    decoded.push(value);
                }
                i += 3;
                continue;
            }
        }
        decoded.push(bytes[i]);
        i += 1;
    }
    title_label(
        &String::from_utf8_lossy(&decoded),
        if lang_en { "Unnamed Segment" } else { "Segment sans nom" },
    )
}

fn stream_title_target(identity: &str, lang_en: bool) -> Option<TitlePathTarget> {
    let (scheme, rest) = identity.split_once("://")?;
    let authority_end = rest
        .find(['/', '?', '#'])
        .unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    // Identifiants d'URL jamais affichés, jamais repris
    // dans une cible d'ancêtre.
    let host = authority.rsplit('@').next().unwrap_or("");
    if host.is_empty() {
        return None;
    }
    let tail = &rest[authority_end..];
    let path = tail
        .strip_prefix('/')
        .unwrap_or("")
        .split(['?', '#'])
        .next()
        .unwrap_or("");
    let segments: Vec<&str> =
        path.split('/').filter(|part| !part.is_empty()).collect();
    let scheme = scheme.to_ascii_lowercase();
    let mut entries: Vec<TitlePathEntry> = Vec::new();
    if let Some(last) = segments.last() {
        entries.push(TitlePathEntry {
            label: stream_segment_label(last, lang_en),
            target: identity.to_string(),
            kind: TitlePathEntryKind::Current,
        });
        // Préfixes parents, du plus proche à l'hôte, sans
        // requête ni fragment.
        for depth in (1..segments.len()).rev() {
            let target = format!(
                "{scheme}://{host}/{}/",
                segments[..depth].join("/")
            );
            entries.push(TitlePathEntry {
                label: stream_segment_label(segments[depth - 1], lang_en),
                target,
                kind: TitlePathEntryKind::Ancestor,
            });
        }
    }
    entries.push(TitlePathEntry {
        label: title_label(host, if lang_en { "Unnamed Host" } else { "Hôte sans nom" }),
        target: format!("{scheme}://{host}/"),
        kind: if segments.is_empty() {
            TitlePathEntryKind::Current
        } else {
            TitlePathEntryKind::Ancestor
        },
    });
    Some(TitlePathTarget {
        identity: identity.to_string(),
        kind: TitlePathKind::Stream,
        entries: cap_title_entries(entries, lang_en),
        browser_enabled: crate::launch::is_browser_url(identity),
    })
}

/// Compose la cible du menu chemin depuis le média en
/// cours. `None` si rien d'affichable honnêtement (vide,
/// chemin d'appareil, UNC sans partage, flux sans hôte,
/// identité démesurée) : l'appelant dit le refus plutôt
/// que d'ouvrir un menu vide ou faux.
pub fn title_path_target(identity: &str) -> Option<TitlePathTarget> {
    title_path_target_lang(identity, false)
}

pub fn title_path_target_lang(
    identity: &str,
    lang_en: bool,
) -> Option<TitlePathTarget> {
    let identity = identity.trim();
    if identity.is_empty() || identity.len() > 65_536 {
        return None;
    }
    if crate::launch::is_stream_url(identity) {
        stream_title_target(identity, lang_en)
    } else {
        local_title_target(identity, lang_en)
    }
}

fn title_item(
    action: TitlePathAction,
    label: String,
    enabled: bool,
    checked: Option<bool>,
    shortcut: Option<&str>,
    stable_key: Option<String>,
) -> MenuItem {
    MenuItem {
        id: action.id(),
        stable_key,
        label,
        shortcut: shortcut.map(str::to_string),
        enabled,
        checked,
        submenu: Vec::new(),
        separator: false,
    }
}

/// Menu chemin du titre depuis la cible capturée : lignes
/// du chemin, puis actions explicites. Le fichier local
/// s'affiche dans l'Explorateur, chaque dossier parent
/// s'y ouvre ; pour un flux, les préfixes http/https
/// s'ouvrent dans le navigateur sans identifiants ni
/// requête, les autres schémas restent grisés avec
/// raison. Copie et nouvelle fenêtre toujours réelles.
pub fn title_path_menu(target: &TitlePathTarget) -> Menu {
    title_path_menu_lang(target, false)
}

pub fn title_path_menu_lang(
    target: &TitlePathTarget,
    lang_en: bool,
) -> Menu {
    let tr = |fr: &'static str, en: &'static str| {
        if lang_en { en } else { fr }
    };
    let mut items: Vec<MenuItem> = Vec::new();
    for (index, entry) in target.entries.iter().enumerate() {
        let item = match entry.kind {
            TitlePathEntryKind::Current => match target.kind {
                TitlePathKind::Local => title_item(
                    TitlePathAction::Reveal,
                    entry.label.clone(),
                    true,
                    Some(true),
                    Some(tr("Explorateur", "Explorer")),
                    Some(entry.target.clone()),
                ),
                TitlePathKind::Stream => title_item(
                    TitlePathAction::Info,
                    entry.label.clone(),
                    false,
                    Some(true),
                    None,
                    None,
                ),
            },
            TitlePathEntryKind::Ancestor => {
                let enabled = match target.kind {
                    TitlePathKind::Local => true,
                    TitlePathKind::Stream => {
                        crate::launch::is_browser_url(&entry.target)
                    }
                };
                title_item(
                    TitlePathAction::Ancestor(index),
                    entry.label.clone(),
                    enabled,
                    None,
                    Some(match target.kind {
                        TitlePathKind::Local => tr("Dossier", "Folder"),
                        TitlePathKind::Stream => tr("Navigateur", "Browser"),
                    }),
                    Some(entry.target.clone()),
                )
            }
            TitlePathEntryKind::Ellipsis => title_item(
                TitlePathAction::Ellipsis,
                entry.label.clone(),
                false,
                None,
                None,
                None,
            ),
        };
        items.push(item);
    }
    items.push(MenuItem {
        id: "contexte.titre.sep.1".into(),
        stable_key: None,
        label: String::new(),
        shortcut: None,
        enabled: false,
        checked: None,
        submenu: Vec::new(),
        separator: true,
    });
    items.push(title_item(
        TitlePathAction::Copy,
        match target.kind {
            TitlePathKind::Local => tr("Copier le chemin complet", "Copy Full Path"),
            TitlePathKind::Stream => tr("Copier l’adresse", "Copy Address"),
        }
        .into(),
        true,
        None,
        None,
        None,
    ));
    if target.kind == TitlePathKind::Stream {
        items.push(title_item(
            TitlePathAction::OpenBrowser,
            tr("Ouvrir dans le navigateur", "Open in Browser").into(),
            target.browser_enabled,
            None,
            None,
            None,
        ));
    }
    items.push(title_item(
        TitlePathAction::NewWindow,
        tr("Ouvrir dans une nouvelle fenêtre", "Open in New Window").into(),
        true,
        None,
        None,
        None,
    ));
    Menu {
        id: TITLE_PATH_MENU_ID.to_string(),
        label: target.title_lang(lang_en).to_string(),
        items,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::{classify_menu_id, MenuActionClass};
    use crate::menus::build_menus;

    fn media_ctx() -> MenuContext {
        MenuContext {
            has_media: true,
            paused: false,
            playlist_count: 3,
            current_playlist_index: Some(1),
            chapter_count: 2,
            video_track_count: 1,
            audio_track_count: 2,
            subtitle_track_count: 2,
            current_audio_track: Some(0),
            current_subtitle_track: Some(1),
            libmpv_available: true,
            ..MenuContext::default()
        }
    }

    fn leaves(items: &[MenuItem], out: &mut Vec<MenuItem>) {
        for item in items {
            if item.separator {
                continue;
            }
            if item.submenu.is_empty() {
                out.push(item.clone());
            } else {
                leaves(&item.submenu, out);
            }
        }
    }

    #[test]
    fn composition_reprend_les_actions_existantes() {
        let menu = build_context_menu(&media_ctx());
        assert_eq!(menu.id, CONTEXT_MENU_ID);
        assert_eq!(menu.label, "Pandia");
        let ids: Vec<&str> = menu
            .items
            .iter()
            .filter(|item| !item.separator)
            .map(|item| item.id.as_str())
            .collect();
        assert_eq!(
            ids,
            [
                "lecture.pause",
                "lecture.favori",
                "lecture.fichier_suivant",
                "lecture.fichier_precedent",
                "lecture.afficher_heure",
                "video.plein_ecran",
                "video.pip",
                "video.mode_musique",
                "audio.piste",
                "audio.muet",
                "sous_titres.piste",
                "video.format",
                "video.rognage",
                "lecture.capture",
                "fenetre.inspecteur",
                "pandia.preferences",
            ]
        );
        // Séparateurs seulement entre groupes : ni en tête,
        // ni en queue, ni doublés, ids uniques.
        assert!(!menu.items.first().unwrap().separator);
        assert!(!menu.items.last().unwrap().separator);
        let mut all_ids: Vec<&str> =
            menu.items.iter().map(|item| item.id.as_str()).collect();
        let total = all_ids.len();
        all_ids.sort_unstable();
        all_ids.dedup();
        assert_eq!(all_ids.len(), total, "id en double dans le menu contextuel");
        // Coches et libellés viennent de l'instantané : pause
        // en lecture, piste audio courante cochée en cascade.
        let pause = find_item(std::slice::from_ref(&menu), "lecture.pause").unwrap();
        assert_eq!(pause.label, "Mettre en pause");
        assert!(pause.enabled);
        let piste = find_item(std::slice::from_ref(&menu), "audio.piste.1").unwrap();
        assert_eq!(piste.checked, Some(true));
    }

    #[test]
    fn zero_action_morte_dans_tous_les_contextes() {
        let plein = media_ctx();
        let contextes = [
            ("sans_media", MenuContext::default()),
            ("media", plein.clone()),
            (
                "musique",
                MenuContext { music_mode: true, ..plein.clone() },
            ),
            (
                "plein_ecran_pause",
                MenuContext { fullscreen: true, paused: true, ..plein.clone() },
            ),
            (
                "sans_piste",
                MenuContext {
                    audio_track_count: 0,
                    subtitle_track_count: 0,
                    playlist_count: 1,
                    ..plein
                },
            ),
        ];
        for (nom, ctx) in contextes {
            let menu = build_context_menu(&ctx);
            // Parents de cascade classés comme tels, jamais
            // dispatchés.
            for item in menu.items.iter().filter(|i| !i.separator) {
                assert!(
                    classify_menu_id(&item.id).is_some(),
                    "{nom} : id non classé {}",
                    item.id
                );
                if !item.submenu.is_empty() {
                    assert_eq!(
                        classify_menu_id(&item.id),
                        Some(MenuActionClass::ParentCascade),
                        "{nom} : parent {} mal classé",
                        item.id
                    );
                }
            }
            // Toute feuille activable est branchée ou
            // dynamique validée : rien de mort au clic.
            let mut feuilles = Vec::new();
            leaves(&menu.items, &mut feuilles);
            assert!(!feuilles.is_empty(), "{nom} : menu vide");
            for leaf in feuilles.iter().filter(|leaf| leaf.enabled) {
                assert!(
                    matches!(
                        classify_menu_id(&leaf.id),
                        Some(
                            MenuActionClass::Branchee
                                | MenuActionClass::Dynamique(_)
                        )
                    ),
                    "{nom} : feuille activable morte {}",
                    leaf.id
                );
            }
        }
    }

    #[test]
    fn id_absent_omis_plutot_que_mort() {
        // Instantané partiel : seuls les ids présents sont
        // repris, aucun séparateur orphelin.
        let menus = build_menus(&media_ctx());
        let partiel: Vec<Menu> = menus
            .into_iter()
            .filter(|menu| menu.id == "lecture")
            .collect();
        let menu = context_menu_from_menus(&partiel);
        let ids: Vec<&str> = menu.items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "lecture.pause",
                "lecture.favori",
                "lecture.fichier_suivant",
                "lecture.fichier_precedent",
                "lecture.afficher_heure",
                "contexte.sep.1",
                "lecture.capture",
            ]
        );
        let vide = context_menu_from_menus(&[]);
        assert!(vide.items.is_empty());
    }

    #[test]
    fn garde_ouverture_media_sans_modale() {
        assert!(should_open_context(true, false));
        assert!(!should_open_context(false, false));
        assert!(!should_open_context(true, true));
        assert!(!should_open_context(false, true));
    }

    #[test]
    fn position_bornee_dans_la_fenetre() {
        // Au centre : le panneau s'ouvre au clic.
        assert_eq!(
            clamp_context_position(1280.0, 720.0, 400.0, 300.0, 340.0, 300.0, 8.0),
            (400.0, 300.0)
        );
        // Bord droit/bas : décalé vers l'intérieur, jamais coupé.
        assert_eq!(
            clamp_context_position(1280.0, 720.0, 1270.0, 710.0, 340.0, 500.0, 8.0),
            (932.0, 212.0)
        );
        // Coin haut-gauche et clic négatif : marge respectée.
        assert_eq!(
            clamp_context_position(1280.0, 720.0, -50.0, 0.0, 340.0, 500.0, 8.0),
            (8.0, 8.0)
        );
        // Petite fenêtre (carré musique) : panneau plaqué à la
        // marge, il défilera dans la hauteur disponible.
        assert_eq!(
            clamp_context_position(300.0, 300.0, 290.0, 290.0, 276.0, 284.0, 8.0),
            (16.0, 8.0)
        );
        // Valeurs aberrantes : repli sur la marge, pas de NaN.
        let (x, y) = clamp_context_position(
            f32::NAN,
            f32::INFINITY,
            f32::NAN,
            f32::NEG_INFINITY,
            340.0,
            500.0,
            f32::NAN,
        );
        assert!(x.is_finite() && y.is_finite());
        assert_eq!((x, y), (8.0, 8.0));
    }

    #[test]
    fn garde_ui_clic_droit_et_overlay_inerte() {
        let ui = include_str!("../ui/app.slint").replace("\r\n", "\n");
        let main = include_str!("main.rs").replace("\r\n", "\n");
        // Clic droit sur la vidéo (zone vidéo, titre, OSC
        // masquée) et sur l'overlay menu ouvert (déplacer le
        // menu) : bouton droit à l'appui seulement, jamais le
        // clic gauche qui met en pause.
        assert!(
            ui.matches("event.button == PointerEventButton.right").count() >= 4,
            "clic droit vidéo non câblé partout"
        );
        for requis in [
            "callback video-context-menu(float, float);",
            "root.video-context-menu(",
            "menu-context",
            "separator-count: root.menu-separator-count;",
            // Panneau fermé totalement inerte : visible
            // retardé après le fondu + enabled gaté, jamais
            // opacity 0 seule (leçon clics du 18 déc.).
            "visible: root.shown;",
            "shown: root.menu-shown;",
            "enabled: root.open;",
            // Clic extérieur : ferme sans pause.
            "clicked => { root.menu-close(); }",
            // Bleu Pandia et panda détouré gardés dans le menu.
            "color: Palette.accent;",
            "panda_transparent.png",
        ] {
            assert!(ui.contains(requis), "garde UI contextuel absente : {requis}");
        }
        for requis in [
            "on_video_context_menu",
            "should_open_context",
            "OPEN_CONTEXT_SENTINEL",
            "context_menu_from_menus",
            "MenuNav::open_context",
            "clamp_context_position",
        ] {
            assert!(main.contains(requis), "câblage contextuel absent : {requis}");
        }
        // Le gestionnaire du clic droit ne met jamais en
        // pause : ni cycle pause, ni video-click.
        let debut = main
            .find("on_video_context_menu")
            .expect("gestionnaire clic droit");
        let zone = &main[debut..(debut + 1400).min(main.len())];
        assert!(!zone.contains("cycle"), "clic droit qui met en pause");
        assert!(!zone.contains("video_click"), "clic droit qui simule un clic gauche");
    }

    #[test]
    fn menu_ligne_playlist_bornes_et_coche() {
        // Ligne du milieu, en cours : Lire coché, Jouer
        // ensuite grisé (déjà en cours), reste actif.
        let menu = playlist_row_menu(
            1, 3, Some(1), false, 2, true, true, true, false, None, false, &RowSubtitles::default()).unwrap();
        assert_eq!(menu.id, ROW_CONTEXT_MENU_ID);
        assert_eq!(menu.label, "Playlist");
        let rows: Vec<(&str, bool)> = menu
            .items
            .iter()
            .filter(|i| !i.separator)
            .map(|i| (i.id.as_str(), i.enabled))
            .collect();
        assert_eq!(
            rows,
            [
                ("contexte.ligne.lire", true),
                ("contexte.ligne.jouer-ensuite", false),
                ("contexte.ligne.nouvelle-fenetre", true),
                ("contexte.ligne.favori", true),
                ("contexte.ligne.monter-selection", true),
                ("contexte.ligne.descendre-selection", true),
                ("contexte.ligne.retirer", true),
                ("contexte.ligne.retirer-selection", true),
                ("contexte.ligne.tout-selectionner", true),
                ("contexte.ligne.sous-titres", false),
                ("contexte.ligne.sous-titres.ajouter", true),
                ("contexte.ligne.explorateur", true),
                ("contexte.ligne.corbeille", true),
            ]
        );
        assert_eq!(menu.items[0].checked, Some(true));
        assert!(RowAction::PlayNext.disabled_reason().is_some());
        // Sélection de 2 : libellés bloc avec le nombre.
        assert_eq!(menu.items[5].label,
            "Monter les 2 éléments sélectionnés");
        assert_eq!(menu.items[6].label,
            "Descendre les 2 éléments sélectionnés");
        // Bloc groupé au bord : grisé avec raison, l'autre
        // sens reste réel ; Jouer ensuite actif (avant le
        // courant, pas déjà le suivant).
        let bord = playlist_row_menu(
            0, 3, Some(2), false, 2, false, true, true, false, None, false, &RowSubtitles::default())
            .unwrap();
        assert!(!bord.items[5].enabled && bord.items[6].enabled);
        assert!(bord.items[1].enabled, "jouer ensuite actif");
        assert!(RowAction::MoveSelectedUp.disabled_reason()
            .is_some_and(|r| r.contains("peut monter")));
        assert!(RowAction::MoveSelectedDown.disabled_reason()
            .is_some_and(|r| r.contains("peut descendre")));
        assert_eq!(
            RowAction::parse("contexte.ligne.monter-selection"),
            Some(RowAction::MoveSelectedUp));
        assert_eq!(
            RowAction::parse("contexte.ligne.descendre-selection"),
            Some(RowAction::MoveSelectedDown));
        assert_eq!(
            RowAction::parse("contexte.ligne.jouer-ensuite"),
            Some(RowAction::PlayNext));
        // Séparateurs entre groupes, ids uniques.
        assert!(!menu.items.first().unwrap().separator);
        assert!(!menu.items.last().unwrap().separator);
        let mut ids: Vec<&str> =
            menu.items.iter().map(|i| i.id.as_str()).collect();
        let total = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), total);
        // Bornes : monter grisé en tête, descendre en queue,
        // Lire non coché si ce n'est pas l'élément en cours.
        let tete = playlist_row_menu(
            0, 3, Some(2), false, 1, true, true, true, false, None, false, &RowSubtitles::default()).unwrap();
        assert_eq!(tete.items[0].checked, Some(false));
        assert!(!tete.items[5].enabled && tete.items[6].enabled);
        // Déjà le suivant : Jouer ensuite grisé.
        let suivant = playlist_row_menu(
            1, 3, Some(0), false, 1, true, true, true, false, None, false, &RowSubtitles::default()).unwrap();
        assert!(!suivant.items[1].enabled);
        let queue = playlist_row_menu(
            2, 3, None, false, 1, true, true, true, false, None, false, &RowSubtitles::default()).unwrap();
        assert!(queue.items[5].enabled && !queue.items[6].enabled);
        assert!(!queue.items[1].enabled, "rien en cours");
        // Élément unique : bornes et jouer ensuite grisés,
        // Lire et Retirer restent réels.
        let seul = playlist_row_menu(
            0, 1, Some(0), false, 1, true, true, true, false, None, false, &RowSubtitles::default()).unwrap();
        assert!(seul.items[0].enabled && seul.items[8].enabled);
        assert!(!seul.items[9].enabled && !seul.items[11].enabled);
        assert!(!seul.items[5].enabled && !seul.items[6].enabled);
        assert!(!seul.items[1].enabled);
        // Flux : Copier l'adresse, ni Explorateur ni
        // corbeille ; corbeille non éligible grisée local.
        let flux = playlist_row_menu(
            2, 3, Some(0), false, 1, true, true, false, true, None, false, &RowSubtitles::default()).unwrap();
        let flux_ids: Vec<&str> = flux.items.iter()
            .filter(|i| !i.separator)
            .map(|i| i.id.as_str()).collect();
        // Flux rtsp/rtmp : navigateur présent mais
        // grisé avec raison, copier reste réel.
        assert!(flux_ids.contains(&"contexte.ligne.ouvrir-navigateur"));
        assert!(flux_ids.contains(&"contexte.ligne.copier-adresse"));
        let navigateur = flux.items.iter()
            .find(|i| i.id == "contexte.ligne.ouvrir-navigateur")
            .unwrap();
        assert!(!navigateur.enabled);
        assert!(RowAction::OpenBrowser.disabled_reason()
            .is_some_and(|r| r.contains("http/https")));
        assert_eq!(
            RowAction::parse("contexte.ligne.ouvrir-navigateur"),
            Some(RowAction::OpenBrowser));
        // Flux http/https : navigateur actif.
        let web = playlist_row_menu(
            2, 3, Some(0), false, 1, true, true, false, true,
            None, true, &RowSubtitles::default()).unwrap();
        assert!(web.items.iter()
            .find(|i| i.id == "contexte.ligne.ouvrir-navigateur")
            .unwrap().enabled);
        // Sélection multiple saisie : Jouer ensuite
        // vise le bloc, libellé avec le nombre de
        // candidats lisibles ; déjà en place = grisé.
        let bloc = playlist_row_menu(
            4, 6, Some(1), false, 3, true, true, true, false,
            Some((3, true)), false, &RowSubtitles::default()).unwrap();
        assert_eq!(bloc.items[1].label,
            "Jouer ensuite les 3 éléments sélectionnés");
        assert!(bloc.items[1].enabled);
        let en_place = playlist_row_menu(
            2, 6, Some(1), false, 3, true, true, true, false,
            Some((3, false)), false, &RowSubtitles::default()).unwrap();
        assert!(!en_place.items[1].enabled);
        let un_candidat = playlist_row_menu(
            4, 6, Some(1), false, 2, true, true, true, false,
            Some((1, true)), false, &RowSubtitles::default()).unwrap();
        assert_eq!(un_candidat.items[1].label,
            "Jouer ensuite l’élément sélectionné");
        assert!(!flux_ids.contains(&"contexte.ligne.explorateur"));
        assert!(!flux_ids.contains(&"contexte.ligne.corbeille"));
        assert!(flux.items[1].enabled, "flux jouable ensuite");
        assert_eq!(
            RowAction::parse("contexte.ligne.copier-adresse"),
            Some(RowAction::CopyAddress));
        let pas_corbeille = playlist_row_menu(
            2, 3, Some(0), false, 1, true, true, false, false, None, false, &RowSubtitles::default()).unwrap();
        assert!(!pas_corbeille.items.last().unwrap().enabled);
        // Ligne inexistante : pas de menu.
        assert!(playlist_row_menu(
            3, 3, None, false, 1, true, true, true, false, None, false, &RowSubtitles::default()).is_none());
        assert!(playlist_row_menu(
            0, 0, None, false, 1, true, true, true, false, None, false, &RowSubtitles::default()).is_none());
    }

    #[test]
    fn menu_ligne_playlist_absente_grisee() {
        // Entrée absente façon IINA : Lire, Jouer ensuite,
        // nouvelle fenêtre, Explorateur et corbeille
        // grisés avec raisons ; monter/descendre/retirer
        // toujours réels.
        let menu = playlist_row_menu(
            1, 3, Some(0), true, 1, true, true, false, false, None, false, &RowSubtitles::default()).unwrap();
        let lire = &menu.items[0];
        assert_eq!(lire.label, "Lire — introuvable");
        assert!(!lire.enabled);
        assert_eq!(lire.checked, Some(false));
        assert!(RowAction::Play.disabled_reason()
            .is_some_and(|r| r.contains("introuvable")));
        assert!(!menu.items[1].enabled, "jouer ensuite grisé");
        assert!(!menu.items[2].enabled, "nouvelle fenêtre grisée");
        assert!(menu.items[5].enabled, "monter actif");
        assert!(menu.items[6].enabled, "descendre actif");
        assert!(menu.items[8].enabled, "retirer toujours actif");
        assert!(!menu.items[13].enabled, "associés grisés");
        assert!(!menu.items[16].enabled, "explorateur grisé");
        assert!(!menu.items[17].enabled, "corbeille grisée");
        for action in [
            RowAction::PlayNext,
            RowAction::OpenNewWindow,
            RowAction::ShowExplorer,
            RowAction::Trash,
        ] {
            assert!(action.disabled_reason().is_some(),
                "grisé sans raison {action:?}");
        }
        assert!(RowAction::Remove.disabled_reason().is_none());
    }

    #[test]
    fn menu_ligne_sous_titres_associes() {
        // Associés listés : parent cascade, coche sur le
        // mémorisé (casse/barres libres), ajout et mauvais
        // sous-titre présents, ids dynamiques parsés.
        let subtitles = RowSubtitles {
            associated: vec![
                r"D:\films\film.srt".into(),
                r"D:\films\film.en.srt".into(),
            ],
            memorized: Some("d:/films/FILM.SRT".into()),
            block: None,
            truncated: false,
        };
        let menu = playlist_row_menu(
            1, 3, Some(0), false, 1, true, true, true, false,
            None, false, &subtitles).unwrap();
        let parent = menu.items.iter()
            .find(|i| i.id == "contexte.ligne.sous-titres").unwrap();
        assert!(parent.enabled);
        assert_eq!(parent.label, "Sous-titres associés");
        assert_eq!(parent.submenu.len(), 2);
        assert_eq!(parent.submenu[0].label, "film.srt");
        assert_eq!(parent.submenu[0].checked, Some(true));
        assert_eq!(parent.submenu[1].checked, Some(false));
        assert_eq!(parent.submenu[1].id,
            "contexte.ligne.sous-titres.1");
        assert_eq!(
            RowAction::parse("contexte.ligne.sous-titres.1"),
            Some(RowAction::AssociatedSubtitle(1)));
        assert_eq!(RowAction::AssociatedSubtitle(1).id(),
            "contexte.ligne.sous-titres.1");
        assert!(menu.items.iter().any(|i|
            i.id == "contexte.ligne.sous-titres.ajouter" && i.enabled));
        let mauvais = menu.items.iter()
            .find(|i| i.id == "contexte.ligne.sous-titres.retirer")
            .unwrap();
        assert_eq!(mauvais.label,
            "Mauvais sous-titre — ne plus associer (FILM.SRT)");
        assert_eq!(RowAction::parse(&mauvais.id),
            Some(RowAction::RemoveSubtitle));
        // Sans association mémorisée : pas d'entrée mauvais.
        let sans = RowSubtitles { memorized: None, ..subtitles.clone() };
        let menu = playlist_row_menu(
            1, 3, Some(0), false, 1, true, true, true, false,
            None, false, &sans).unwrap();
        assert!(!menu.items.iter().any(|i|
            i.id == "contexte.ligne.sous-titres.retirer"));
        // Blocages : parent grisé raison dans le libellé,
        // ajout grisé sauf réseau/aucun, raisons dites.
        for (block, raison, ajout) in [
            (SubtitleBlock::Stream, "flux distant", false),
            (SubtitleBlock::Missing, "fichier introuvable", false),
            (SubtitleBlock::AudioOnly, "audio seul", false),
            (SubtitleBlock::Network, "dossier réseau non scanné", true),
            (SubtitleBlock::NoneFound, "aucun dans le dossier", true),
        ] {
            let state = RowSubtitles {
                block: Some(block), ..RowSubtitles::default()
            };
            let menu = playlist_row_menu(
                1, 3, Some(0), false, 1, true, true, true,
                block == SubtitleBlock::Stream, None, false,
                &state).unwrap();
            let parent = menu.items.iter()
                .find(|i| i.id == "contexte.ligne.sous-titres")
                .unwrap();
            assert!(!parent.enabled && parent.submenu.is_empty());
            assert!(parent.label.contains(raison),
                "raison absente : {}", parent.label);
            assert!(RowAction::SubtitlesParent
                .disabled_reason().is_some());
            let add = menu.items.iter()
                .find(|i| i.id == "contexte.ligne.sous-titres.ajouter")
                .unwrap();
            assert_eq!(add.enabled, ajout, "ajout {block:?}");
            if !ajout {
                assert!(RowAction::AddSubtitle
                    .disabled_reason().is_some());
            }
        }
        // Association mémorisée dont le fichier a disparu
        // (ou ligne absente/réseau) : « mauvais sous-titre »
        // reste proposé pour purger l'association, même
        // parent grisé (audit conseil).
        for block in [SubtitleBlock::NoneFound,
                      SubtitleBlock::Missing,
                      SubtitleBlock::Network] {
            let state = RowSubtitles {
                memorized: Some(r"D:\films\disparu.fr.srt".into()),
                block: Some(block),
                ..RowSubtitles::default()
            };
            let menu = playlist_row_menu(
                1, 3, Some(0), block == SubtitleBlock::Missing,
                1, true, true, true, false, None, false,
                &state).unwrap();
            assert!(menu.items.iter().any(|i|
                i.id == "contexte.ligne.sous-titres.retirer"
                    && i.enabled
                    && i.label.contains("disparu.fr.srt")),
                "purge impossible si fichier disparu : {block:?}");
        }
        // Scan borné dit dans le libellé.
        let tronque = RowSubtitles {
            truncated: true, ..subtitles
        };
        assert!(tronque.parent_label().contains("liste partielle"));
    }

    #[test]
    fn menu_ligne_historique_et_actions_parsees() {
        let menu = history_row_menu(0, 2, true, false, false, "Historique").unwrap();
        assert_eq!(menu.label, "Historique");
        let labels: Vec<&str> = menu
            .items
            .iter()
            .filter(|i| !i.separator)
            .map(|i| i.label.as_str())
            .collect();
        assert_eq!(labels, ["Ouvrir", "Ouvrir dans une nouvelle fenêtre", "Afficher dans l’Explorateur", "Retirer de l’historique", "Déplacer dans la corbeille…"]);
        assert!(menu.items.iter().all(|i| i.separator || i.enabled));
        assert!(history_row_menu(2, 2, true, false, false, "Historique").is_none());
        assert!(history_row_menu(0, 0, true, false, false, "Historique").is_none());
        // Corbeille grisée (flux/absent) avec raison dite,
        // jamais une entrée morte.
        let grise = history_row_menu(0, 1, false, false, false, "Historique").unwrap();
        let trash = grise.items.last().unwrap();
        assert!(!trash.enabled);
        assert!(RowAction::Trash.disabled_reason().is_some());
        assert_eq!(
            RowAction::parse("contexte.ligne.corbeille"),
            Some(RowAction::Trash));
        // Chaque feuille des deux menus se parse en action de
        // ligne redispatchée vers un callback existant :
        // zéro action morte, aucun id étranger.
        for menu in [
            playlist_row_menu(1, 3, None, false, 1, true, true, true, false, None, false, &RowSubtitles::default()).unwrap(),
            history_row_menu(1, 3, false, false, false, "Historique").unwrap(),
        ] {
            for item in menu.items.iter().filter(|i| !i.separator) {
                let action = RowAction::parse(&item.id)
                    .unwrap_or_else(|| panic!("id mort {}", item.id));
                assert_eq!(action.id(), item.id.as_str());
                assert!(item.submenu.is_empty());
                if !item.enabled {
                    assert!(
                        action.disabled_reason().is_some(),
                        "grisé sans raison {}",
                        item.id
                    );
                }
            }
        }
        // Flux : navigateur/copie au lieu d'Explorateur/
        // corbeille ; rtsp grisé avec raison.
        let flux = history_row_menu(
            0, 1, false, true, false, "Récents").unwrap();
        assert_eq!(flux.label, "Récents");
        let labels: Vec<&str> = flux.items.iter()
            .filter(|i| !i.separator)
            .map(|i| i.label.as_str()).collect();
        assert_eq!(labels, ["Ouvrir",
            "Ouvrir dans une nouvelle fenêtre",
            "Ouvrir dans le navigateur", "Copier l’adresse",
            "Retirer de l’historique"]);
        assert!(!flux.items[2].enabled);
        assert!(RowAction::OpenBrowser
            .disabled_reason().is_some());
        assert!(RowAction::parse("lecture.pause").is_none());
        assert!(RowAction::parse("contexte.ligne.inconnu").is_none());
        assert!(RowAction::parse("").is_none());
    }

    #[test]
    fn garde_ouverture_ligne_et_cible_stale() {
        assert_eq!(
            should_open_row_context(1, 0, false),
            Some(RowKind::Playlist)
        );
        assert_eq!(
            should_open_row_context(3, 0, false),
            Some(RowKind::History)
        );
        // Chapitres, réglages rapides, Réglages, fermé : rien.
        for (panel, tab) in [(1, 1), (2, 0), (4, 0), (0, 0)] {
            assert_eq!(should_open_row_context(panel, tab, false), None);
        }
        // Modale ouverte : le clic droit ne traverse pas.
        assert_eq!(should_open_row_context(1, 0, true), None);
        assert_eq!(should_open_row_context(3, 0, true), None);
        // Cible revérifiée à l'action : même panneau, même
        // identité à l'indice, sinon refus (liste bougée
        // menu ouvert, panneau changé, indice sorti).
        let liste = vec![
            "D:/a.mkv".to_string(),
            "D:/film.mkv".to_string(),
            "D:/b.mkv".to_string(),
        ];
        let cible = RowTarget {
            kind: RowKind::Playlist,
            index: 1,
            identity: "D:/film.mkv".into(),
            snapshot: liste.clone(),
            subtitles: RowSubtitles::default(),
        };
        let dual = |playlist_open, settings_panel, focus| {
            crate::layout::DualPanels {
                playlist_open, settings_panel, focus,
            }
        };
        assert!(cible.still_valid(dual(true, 0, 1), 0, &liste));
        // Deux sidebars : réglages ouverts et focalisés à
        // côté, la cible playlist reste valide.
        assert!(cible.still_valid(dual(true, 2, 2), 0, &liste));
        // Liste bougée, même ailleurs : refus.
        let mut bougee = liste.clone();
        bougee.swap(0, 2);
        assert!(!cible.still_valid(dual(true, 0, 1), 0, &bougee));
        assert!(!cible.still_valid(dual(true, 0, 1), 0, &liste[..2]));
        assert!(!cible.still_valid(dual(false, 3, 3), 0, &liste));
        assert!(!cible.still_valid(dual(true, 0, 1), 1, &liste));
        // Doublons du même chemin : un déplacement entre
        // occurrences change l'empreinte dès qu'un autre
        // élément bouge, et un échange de deux occurrences
        // identiques est indiscernable mais sans effet
        // (même fichier, même indice visé).
        let doublons = vec![
            "D:/film.mkv".to_string(),
            "D:/a.mkv".to_string(),
            "D:/film.mkv".to_string(),
        ];
        let cible_doublon = RowTarget {
            kind: RowKind::Playlist,
            index: 2,
            identity: "D:/film.mkv".into(),
            snapshot: doublons.clone(),
            subtitles: RowSubtitles::default(),
        };
        assert!(cible_doublon.still_valid(dual(true, 0, 1), 0, &doublons));
        let retiree = vec!["D:/a.mkv".to_string(), "D:/film.mkv".into()];
        assert!(!cible_doublon.still_valid(dual(true, 0, 1), 0, &retiree));
        let histo = RowTarget {
            kind: RowKind::History,
            index: 0,
            identity: "D:/a.mkv".into(),
            snapshot: liste.clone(),
            subtitles: RowSubtitles::default(),
        };
        assert!(histo.still_valid(dual(false, 3, 3), 0, &liste));
        // Playlist ouverte à côté, historique focalisé ou
        // non : valide tant que l'historique est ouvert.
        assert!(histo.still_valid(dual(true, 3, 1), 0, &liste));
        assert!(!histo.still_valid(dual(true, 0, 1), 0, &liste));
        // Accueil : panneau fermé seulement, aucun média,
        // aucune modale.
        assert!(should_open_home_context(false, false));
        assert!(!should_open_home_context(true, false));
        assert!(!should_open_home_context(false, true));
        // Maj+F10 / touche Menu : ligne sélectionnée
        // d'abord, vidéo ensuite, modale = rien.
        assert_eq!(
            keyboard_context_target(
                false, 0, 0, false, Some(2), None, None, None),
            Some(KeyboardContextTarget::Home(2)));
        assert_eq!(
            keyboard_context_target(
                false, 0, 0, false, None, None, None, None),
            None);
        assert_eq!(
            keyboard_context_target(
                true, 1, 0, false, None, Some(3), Some(1), None),
            Some(KeyboardContextTarget::Playlist(3)));
        assert_eq!(
            keyboard_context_target(
                true, 1, 0, false, None, None, Some(1), None),
            Some(KeyboardContextTarget::Playlist(1)));
        // Historique sidebar : l'entrée sélectionnée
        // (ligne affichée) ouvre son menu, avec ou sans
        // média ; sans sélection, aucun menu, jamais le
        // menu vidéo à la place. Une sélection playlist
        // périmée ne fuit pas dans l'historique.
        assert_eq!(
            keyboard_context_target(
                true, 3, 0, false, None, Some(3), None, Some(4)),
            Some(KeyboardContextTarget::History(4)));
        assert_eq!(
            keyboard_context_target(
                false, 3, 0, false, Some(2), None, None, Some(1)),
            Some(KeyboardContextTarget::History(1)));
        assert_eq!(
            keyboard_context_target(
                true, 3, 0, false, None, Some(3), None, None),
            None);
        assert_eq!(
            keyboard_context_target(
                true, 3, 0, true, None, None, None, Some(1)),
            None);
        assert_eq!(
            keyboard_context_target(
                true, 1, 0, false, None, None, None, Some(1)),
            None);
        assert_eq!(
            keyboard_context_target(
                true, 0, 0, false, None, None, None, Some(1)),
            Some(KeyboardContextTarget::Video));
        assert_eq!(
            keyboard_context_target(
                true, 0, 0, true, None, None, None, None),
            None);
        // Playlist à droite (x 440) : ancre dans sa colonne.
        let (x, y) = keyboard_context_anchor(
            KeyboardContextTarget::Playlist(50), 800.0, 600.0, 440.0);
        assert!(x > 400.0 && x < 800.0 && y <= 592.0);
        // Même côté, réglages internes (x 360) : ancre dans
        // la colonne réglages, pas dans la playlist externe.
        let (x, _) = keyboard_context_anchor(
            KeyboardContextTarget::History(0), 1200.0, 600.0, 360.0);
        assert!(x > 360.0 && x < 720.0);
        // Ancre historique bornée des deux côtés, fenêtre
        // minuscule comprise.
        let (x, y) = keyboard_context_anchor(
            KeyboardContextTarget::History(50), 800.0, 600.0, 0.0);
        assert!(x >= 8.0 && x < 400.0 && y <= 592.0);
        let (x, y) = keyboard_context_anchor(
            KeyboardContextTarget::History(3), 200.0, 150.0, 0.0);
        assert!(x >= 8.0 && x <= 192.0 && y >= 8.0 && y <= 142.0);
        let (x, y) = keyboard_context_anchor(
            KeyboardContextTarget::Video, f32::NAN, f32::INFINITY, f32::NAN);
        assert!(x.is_finite() && y.is_finite());
        let accueil = RowTarget {
            kind: RowKind::Home,
            index: 0,
            identity: "D:/a.mkv".into(),
            snapshot: liste.clone(),
            subtitles: RowSubtitles::default(),
        };
        let dual = |playlist_open, settings_panel, focus| {
            crate::layout::DualPanels {
                playlist_open, settings_panel, focus,
            }
        };
        assert!(accueil.still_valid(dual(false, 0, 0), 0, &liste));
        assert!(!accueil.still_valid(dual(false, 3, 3), 0, &liste));
        assert!(!accueil.still_valid(dual(true, 0, 1), 0, &liste));
    }

    #[test]
    fn menu_chemin_titre_local_windows_unc_relatif() {
        // Disque Windows : fichier coché, parents du plus
        // proche à la racine, cibles exactes, actions
        // explicites, aucun id mort ni grisé sans raison.
        let target = title_path_target(
            r"D:\dev\multimedia\Clayface.mkv").unwrap();
        assert_eq!(target.kind, TitlePathKind::Local);
        assert_eq!(target.title(), "Chemin du fichier");
        let labels: Vec<&str> = target.entries.iter()
            .map(|e| e.label.as_str()).collect();
        assert_eq!(labels,
            ["Clayface.mkv", "multimedia", "dev", "D:\\"]);
        let targets: Vec<&str> = target.entries.iter()
            .map(|e| e.target.as_str()).collect();
        assert_eq!(targets, [
            r"D:\dev\multimedia\Clayface.mkv",
            r"D:\dev\multimedia",
            r"D:\dev",
            "D:\\",
        ]);
        let menu = title_path_menu(&target);
        assert_eq!(menu.id, TITLE_PATH_MENU_ID);
        assert_eq!(menu.label, "Chemin du fichier");
        assert_eq!(menu.items[0].checked, Some(true));
        assert_eq!(menu.items[0].shortcut.as_deref(),
            Some("Explorateur"));
        for item in menu.items.iter().filter(|i| !i.separator) {
            let action = TitlePathAction::parse(&item.id)
                .unwrap_or_else(|| panic!("id mort {}", item.id));
            assert_eq!(action.id(), item.id);
            if !item.enabled {
                assert!(action.disabled_reason().is_some(),
                    "grisé sans raison {}", item.id);
            }
        }
        assert!(menu.items.iter().any(|i|
            i.id == "contexte.titre.copier" && i.enabled
                && i.label == "Copier le chemin complet"));
        assert!(menu.items.iter().any(|i|
            i.id == "contexte.titre.nouvelle-fenetre" && i.enabled));
        assert!(!menu.items.iter().any(|i|
            i.id == "contexte.titre.navigateur"));
        // UNC : racine serveur+partage, jamais le serveur
        // seul ; forme étendue affichée en chemin ordinaire,
        // cible exacte gardée.
        let unc = title_path_target(
            r"\\nas\films\2026\film.mkv").unwrap();
        assert_eq!(unc.entries.last().unwrap().label,
            r"\\nas\films");
        assert_eq!(unc.entries.last().unwrap().target,
            r"\\nas\films");
        let etendu = title_path_target(
            r"\\?\UNC\nas\films\film.mkv").unwrap();
        assert_eq!(etendu.entries.last().unwrap().label,
            r"\\nas\films");
        assert_eq!(etendu.entries.last().unwrap().target,
            r"\\?\UNC\nas\films");
        let disque_etendu = title_path_target(
            r"\\?\D:\films\film.mkv").unwrap();
        assert_eq!(disque_etendu.entries.last().unwrap().label,
            "D:\\");
        assert_eq!(disque_etendu.entries.last().unwrap().target,
            r"\\?\D:\");
        // Relatif : parents lexicaux, `..` dit, fichier seul
        // sans parent inventé, lecteur relatif idem.
        let relatif = title_path_target(
            "../films/film.mkv").unwrap();
        assert_eq!(relatif.entries[1].label, "films");
        assert_eq!(relatif.entries[1].target, "../films");
        assert_eq!(relatif.entries[2].label,
            "Dossier parent (..)");
        assert_eq!(relatif.entries[2].target, "..");
        assert_eq!(title_path_target("film.mkv")
            .unwrap().entries.len(), 1);
        assert_eq!(title_path_target("Z:film.mkv")
            .unwrap().entries.len(), 1);
        // Séparateurs mixtes et racine Unix.
        let mixte = title_path_target(
            r"D:/dev\multimedia/film.mkv").unwrap();
        assert_eq!(mixte.entries[1].target,
            r"D:\dev\multimedia");
        let unix = title_path_target("/home/red/film.mkv")
            .unwrap();
        assert_eq!(unix.entries.last().unwrap().target, "/");
        // Refus honnêtes : vide, appareil, UNC sans partage,
        // racine seule.
        for refuse in ["", "   ", r"\\.\PhysicalDrive0",
                       r"\\nas", "D:\\", "/"] {
            assert!(title_path_target(refuse).is_none(),
                "accepté à tort : {refuse}");
        }
        // Cible périmée : média changé menu ouvert = refus.
        assert!(target.still_valid(r"D:\dev\multimedia\Clayface.mkv"));
        assert!(!target.still_valid(r"D:\dev\multimedia\Autre.mkv"));
        assert!(!target.still_valid(""));
        assert!(should_open_title_path(true, false, "D:/film.mkv"));
        assert!(!should_open_title_path(false, false, "D:/film.mkv"));
        assert!(!should_open_title_path(true, true, "D:/film.mkv"));
        assert!(!should_open_title_path(true, false, "  "));
    }

    #[test]
    fn menu_chemin_titre_flux_sans_identifiants() {
        // Identifiants, requête et fragment jamais dans les
        // libellés ni dans les cibles d'ancêtres ; copie de
        // l'adresse complète seulement sur geste explicite.
        let adresse = "https://user:secret@example.com:8443/videos/Mon%20Film.mkv?token=abc#t=3";
        let target = title_path_target(adresse).unwrap();
        assert_eq!(target.kind, TitlePathKind::Stream);
        assert_eq!(target.title(), "Adresse du flux");
        assert!(target.browser_enabled);
        let labels: Vec<&str> = target.entries.iter()
            .map(|e| e.label.as_str()).collect();
        assert_eq!(labels,
            ["Mon Film.mkv", "videos", "example.com:8443"]);
        for entry in &target.entries {
            for secret in ["user", "secret", "token", "abc"] {
                assert!(!entry.label.contains(secret),
                    "secret affiché : {}", entry.label);
            }
            if entry.kind == TitlePathEntryKind::Ancestor {
                for secret in ["user", "secret", "token", "#"] {
                    assert!(!entry.target.contains(secret),
                        "secret dans la cible : {}", entry.target);
                }
            }
        }
        assert_eq!(target.entries[1].target,
            "https://example.com:8443/videos/");
        assert_eq!(target.entries[2].target,
            "https://example.com:8443/");
        let menu = title_path_menu(&target);
        assert_eq!(menu.label, "Adresse du flux");
        assert!(!menu.items[0].enabled);
        assert!(TitlePathAction::Info.disabled_reason().is_some());
        assert!(menu.items[1].enabled && menu.items[2].enabled);
        assert!(menu.items.iter().any(|i|
            i.id == "contexte.titre.copier" && i.enabled
                && i.label == "Copier l’adresse"));
        assert!(menu.items.iter().any(|i|
            i.id == "contexte.titre.navigateur" && i.enabled));
        // rtsp : ancêtres et navigateur grisés avec raisons,
        // copie et nouvelle fenêtre réelles.
        let rtsp = title_path_target(
            "rtsp://camera.local/live/flux").unwrap();
        assert!(!rtsp.browser_enabled);
        let menu = title_path_menu(&rtsp);
        for item in menu.items.iter().filter(|i| !i.separator) {
            let action = TitlePathAction::parse(&item.id).unwrap();
            if !item.enabled {
                assert!(action.disabled_reason().is_some(),
                    "grisé sans raison {}", item.id);
            }
        }
        assert!(menu.items.iter().any(|i|
            i.id == "contexte.titre.navigateur" && !i.enabled));
        assert!(menu.items.iter().any(|i|
            i.id == "contexte.titre.copier" && i.enabled));
        // Hôte seul, IPv6, séparateur encodé non déguisé.
        let hote = title_path_target("https://example.com")
            .unwrap();
        assert_eq!(hote.entries.len(), 1);
        assert_eq!(hote.entries[0].kind,
            TitlePathEntryKind::Current);
        let ipv6 = title_path_target(
            "http://[::1]:8080/film.mkv").unwrap();
        assert_eq!(ipv6.entries.last().unwrap().label,
            "[::1]:8080");
        let encode = title_path_target(
            "https://example.com/a%2Fb/film.mkv").unwrap();
        assert_eq!(encode.entries[1].label, "a%2Fb");
        assert!(title_path_target("https:///film.mkv").is_none());
    }

    #[test]
    fn menu_chemin_titre_borne_et_libelles_propres() {
        // Chemin très profond : menu borné, ellipse dite et
        // grisée avec raison, racine toujours présente.
        let mut chemin = String::from("D:\\");
        for i in 0..80 {
            chemin.push_str(&format!("dossier{i}\\"));
        }
        chemin.push_str("film.mkv");
        let target = title_path_target(&chemin).unwrap();
        assert_eq!(target.entries.len(), 20);
        assert_eq!(target.entries[0].label, "film.mkv");
        assert_eq!(target.entries[18].kind,
            TitlePathEntryKind::Ellipsis);
        assert_eq!(target.entries[19].label, "D:\\");
        let menu = title_path_menu(&target);
        let ellipse = menu.items.iter()
            .find(|i| i.id == "contexte.titre.ellipse").unwrap();
        assert!(!ellipse.enabled);
        assert!(TitlePathAction::Ellipsis
            .disabled_reason().is_some());
        // Caractères de contrôle/direction retirés des
        // libellés, cible exacte inchangée ; nom très long
        // borné par le nettoyage des menus.
        let sale = "D:\\films\\film\u{202e}gpj.mkv";
        let target = title_path_target(sale).unwrap();
        assert!(!target.entries[0].label.contains('\u{202e}'));
        assert_eq!(target.entries[0].target, sale);
        let long = format!("D:\\{}.mkv", "a".repeat(300));
        let target = title_path_target(&long).unwrap();
        assert!(target.entries[0].label.chars().count() <= 80);
        // Ids étrangers refusés, rang d'ancêtre borné au
        // parse (le dispatch revérifie dans les entrées).
        assert!(TitlePathAction::parse("lecture.pause").is_none());
        assert!(TitlePathAction::parse(
            "contexte.titre.dossier.").is_none());
        assert!(TitlePathAction::parse(
            "contexte.titre.dossier.-1").is_none());
        assert_eq!(TitlePathAction::parse(
            "contexte.titre.dossier.3"),
            Some(TitlePathAction::Ancestor(3)));
    }

    #[test]
    fn garde_ui_menu_chemin_titre() {
        let ui = include_str!("../ui/app.slint").replace("\r\n", "\n");
        let main = include_str!("main.rs").replace("\r\n", "\n");
        for requis in [
            "callback title-path-menu(float, float);",
            "root.title-path-menu(",
            "menu-title-context",
            // Zone panda/titre bornée avant vitesse/épingle,
            // active seulement titre voulu : masquée, aucun
            // clic avalé ; bouton Narrator dépliable.
            "title-touch := TouchArea {",
            "enabled: root.title-wanted;",
            "accessible-expandable: true;",
            "root.menu-open\n                && root.menu-title-context",
            "Chemin du fichier : ",
            // Épingle et vitesse gardées dans la barre.
            "root.tool-clicked(\"pin\")",
            "text: root.speed-shown;",
            // Panda détouré et accent monochrome du panneau menu.
            "separator-count: root.menu-separator-count;",
            "color: Palette.accent;",
        ] {
            assert!(ui.contains(requis),
                "garde UI menu chemin absente : {requis}");
        }
        for requis in [
            "on_title_path_menu",
            "should_open_title_path",
            "OPEN_TITLE_PATH_SENTINEL",
            "open_title_context",
            "TitlePathAction::parse",
            "resolve_title_identity",
            "dispatch_title",
            "is_title_context",
        ] {
            assert!(main.contains(requis),
                "câblage menu chemin absent : {requis}");
        }
        // Le gestionnaire du clic titre ne met jamais en
        // pause et ne simule pas un clic vidéo.
        let debut = main.find("on_title_path_menu")
            .expect("gestionnaire clic titre");
        let zone = &main[debut..(debut + 1800).min(main.len())];
        assert!(!zone.contains("cycle"),
            "clic titre qui met en pause");
        assert!(!zone.contains("video_click"),
            "clic titre qui simule un clic vidéo");
        // Le clic titre ne part pas en pause côté interface :
        // la zone titre appelle le menu chemin, pas video-click.
        let debut = ui.find("title-touch := TouchArea {")
            .expect("zone titre");
        let zone = &ui[debut..(debut + 2600).min(ui.len())];
        assert!(zone.contains("root.title-path-menu("));
        assert!(!zone.contains("root.video-click()"),
            "zone titre qui met en pause");
    }

    #[test]
    fn garde_ui_clic_droit_ligne() {
        let ui = include_str!("../ui/app.slint").replace("\r\n", "\n");
        let main = include_str!("main.rs").replace("\r\n", "\n");
        for requis in [
            "callback row-context-menu(int, float, float);",
            "root.row-context-menu(i,",
            "menu-row-context",
            // Ligne playlist/historique seulement : les autres
            // panneaux gardent leur clic gauche seul.
            "root.playlist-mode || root.history-mode",
        ] {
            assert!(ui.contains(requis), "garde UI ligne absente : {requis}");
        }
        for requis in [
            "on_row_context_menu",
            "should_open_row_context",
            "OPEN_ROW_CONTEXT_SENTINEL",
            "open_row_context",
            "RowAction::parse",
            "still_valid",
            // Redispatch vers les callbacks existants, jamais
            // une seconde implémentation des actions.
            "invoke_playlist_action",
            "invoke_history_remove",
            "invoke_panel_item",
        ] {
            assert!(main.contains(requis), "câblage ligne absent : {requis}");
        }
        // Le gestionnaire du clic droit ligne ne met jamais
        // en pause et ne simule pas un clic gauche de lecture.
        let debut = main
            .find("on_row_context_menu")
            .expect("gestionnaire clic droit ligne");
        let zone = &main[debut..(debut + 1600).min(main.len())];
        assert!(!zone.contains("cycle"), "clic droit ligne qui met en pause");
        assert!(
            !zone.contains("invoke_panel_item"),
            "clic droit ligne qui lit tout de suite"
        );
    }
    #[test]
    fn menus_ligne_et_titre_en_anglais() {
        let subtitles = RowSubtitles {
            associated: vec!["/films/Mon Film.fr.srt".into()],
            memorized: Some("/films/Mon Film.fr.srt".into()),
            block: None,
            truncated: false,
        };
        let menu = playlist_row_menu_lang(
            1, 3, Some(0), false, 2, true, true, true, false,
            Some((2, true)), false, &subtitles, true, true).unwrap();
        assert_eq!(menu.label, "Playlist");
        let labels: Vec<&str> = menu.items.iter()
            .filter(|i| !i.separator)
            .map(|i| i.label.as_str()).collect();
        assert!(labels.contains(&"Play"));
        assert!(labels.contains(&"Play the 2 Selected Items Next"));
        assert!(labels.contains(&"Open in New Window"));
        // Favori déjà coché : libellé inverse au menu.
        assert!(labels.contains(&"Remove from Favorites"));
        let fav = menu.items.iter()
            .find(|i| i.id == "contexte.ligne.favori").unwrap();
        assert_eq!(fav.checked, Some(true));
        assert!(fav.enabled);
        assert_eq!(RowAction::parse("contexte.ligne.favori"),
            Some(RowAction::Favorite));
        // Étoile aussi visible sur la ligne
        // sélectionnée au clavier, pas seulement
        // au survol souris (audit Manus).
        let ui = include_str!("../ui/app.slint");
        assert!(ui.contains(
            "item.favorite || item.selected || pi-touch.has-hover"));
        assert!(labels.contains(&"Move Up the 2 Selected Items"));
        assert!(labels.contains(&"Remove the 2 Selected Items"));
        assert!(labels.contains(&"Select All"));
        assert!(labels.contains(&"Associated Subtitles"));
        assert!(labels.contains(&"Add Subtitle File…"));
        assert!(labels.contains(
            &"Remove Subtitle Association (Mon Film.fr.srt)"));
        assert!(labels.contains(&"Show in Explorer"));
        assert!(labels.contains(&"Move to Trash…"));
        // Nom de fichier utilisateur jamais traduit.
        let parent = menu.items.iter()
            .find(|i| i.id == "contexte.ligne.sous-titres").unwrap();
        assert_eq!(parent.submenu[0].label, "Mon Film.fr.srt");
        assert!(RowAction::MoveUp.disabled_reason_lang(true)
            .unwrap().contains("top of the list"));

        let history = row_menu_lang(
            RowKind::History, 0, 1, None, false, 1, true, true,
            true, true, None, true, &RowSubtitles::default(), false, true)
            .unwrap();
        assert_eq!(history.label, "History");
        let labels: Vec<&str> = history.items.iter()
            .filter(|i| !i.separator)
            .map(|i| i.label.as_str()).collect();
        assert_eq!(labels, ["Open", "Open in New Window",
            "Open in Browser", "Copy Address",
            "Remove from History"]);
        let recents = row_menu_lang(
            RowKind::Home, 0, 1, None, false, 1, true, true,
            true, false, None, false, &RowSubtitles::default(), false, true)
            .unwrap();
        assert_eq!(recents.label, "Recents");

        let target = title_path_target_lang(
            "C:\\Films\\Mon Film.mkv", true).unwrap();
        assert_eq!(target.title_lang(true), "File Path");
        let menu = title_path_menu_lang(&target, true);
        assert_eq!(menu.label, "File Path");
        let labels: Vec<&str> = menu.items.iter()
            .filter(|i| !i.separator)
            .map(|i| i.label.as_str()).collect();
        assert!(labels.contains(&"Mon Film.mkv"));
        assert!(labels.contains(&"Copy Full Path"));
        assert!(labels.contains(&"Open in New Window"));
        assert_eq!(menu.items[0].shortcut.as_deref(), Some("Explorer"));
        assert!(TitlePathAction::Ellipsis.disabled_reason_lang(true)
            .unwrap().contains("Intermediate folders"));
    }

}
