//! Menu du clic droit sur la vidéo : même liste plate
//! unique que le bouton « Menu », façon Nami (règle
//! n°1, valeurs et liste d'entrées seules, aucun code
//! ni asset GPL copié).
//!
//! Aucune action nouvelle : le menu reprend tel quel
//! l'instantané construit par
//! [`crate::menus::build_menus`] (mêmes entrées, même
//! ordre, mêmes coches, grisés, raccourcis et
//! sous-menus récents/sous-titres), donc déjà classé
//! dans le registre `actions::classify_menu_id` et déjà
//! dispatché par `main.rs` (« zéro action morte »).
//! Seuls l'identifiant interne et l'ancre changent :
//! le panneau s'ouvre au point du clic, borné dans la
//! fenêtre, décalé vers l'intérieur près des bords.
//! La garde d'ouverture refuse seulement toute modale
//! ouverte : à l'état vide comme en lecture, le clic
//! droit donne la même liste que le bouton « Menu »
//! (entrées média grisées), sans jamais mettre en pause
//! ni traverser une modale.

use crate::menus::{Menu, MenuContext, MenuItem};

/// Id du menu du clic droit dans la liste des menus (à
/// côté du menu unique du bouton « Menu », même liste).
pub const CONTEXT_MENU_ID: &str = "contexte";

/// Titre affiché en tête du panneau (accent monochrome côté
/// interface, panda détouré à côté).
pub const CONTEXT_MENU_TITLE: &str = "Menu";

/// Libellé sentinelle passé au gestionnaire de menu de
/// `main.rs` pour ouvrir le menu du clic droit : le bouton
/// « Menu » ne porte pas ce nom, aucun conflit possible.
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

/// Surface dont vient la ligne visée par le clic droit :
/// sidebar playlist ou sidebar/fenêtre historique.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    Playlist,
    History,
}

impl RowKind {
    /// Panneau (et onglet playlist) qui affiche ces lignes :
    /// playlist = panneau 1 onglet 0, historique = panneau 3.
    /// Tout autre panneau/onglet (chapitres, réglages
    /// rapides, Réglages) n'a pas de menu de ligne.
    pub fn for_panel(panel: i32, tab: i32) -> Option<Self> {
        match (panel, tab) {
            (1, 0) => Some(Self::Playlist),
            (1, 2) => Some(Self::History),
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
            RowKind::Playlist => {
                panels.playlist_open && playlist_tab == 0
            }
            RowKind::History => {
                panels.playlist_open && playlist_tab == 2
            }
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
    /// Ajouter la ligne d'historique à la playlist
    /// façon Nami, sans lancer la lecture.
    AddToPlaylist,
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
            Self::AddToPlaylist => "contexte.ligne.ajouter-playlist",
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
            Self::AddToPlaylist,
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
            Self::AddToPlaylist => None,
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
            Self::AddToPlaylist => None,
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
        label: label.to_string(),
        shortcut: None,
        enabled,
        checked,
        submenu: Vec::new(),
        separator: false,
    }
}

/// Menu contextuel d'une ligne playlist façon Nami
/// (règle n°1) : exactement Lire, Retirer de la liste,
/// Afficher dans l'Explorateur. `None` si la ligne
/// n'existe pas : pas de menu mort. Les paramètres
/// hérités des anciennes entrées sont ignorés le
/// temps que leurs moteurs soient purgés un par un.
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
    _current: Option<usize>,
    missing: bool,
    _selected_count: usize,
    _can_move_selected_up: bool,
    _can_move_selected_down: bool,
    _trash_enabled: bool,
    is_stream: bool,
    _play_next_selected: Option<(usize, bool)>,
    _browser_enabled: bool,
    _subtitles: &RowSubtitles,
    _favorite: bool,
    lang_en: bool,
) -> Option<Menu> {
    if index >= count {
        return None;
    }
    let tr = |fr: &'static str, en: &'static str| {
        if lang_en { en } else { fr }
    };
    // Exactement les trois entrées Nami, dans son
    // ordre, sans séparateur : Lire, Retirer de la
    // liste, Afficher dans l'Explorateur. Les autres
    // gestes (jouer ensuite, monter, favori,
    // sous-titres, corbeille…) n'ont plus d'entrée de
    // menu de ligne, règle n°1 ; leurs moteurs restent
    // pour leurs autres surfaces ou purge ultérieure.
    // Absent/flux : Lire et Explorateur grisés avec
    // raison dite, Retirer toujours possible.
    let items = vec![
        row_item(
            RowAction::Play,
            if missing {
                tr("Lire — introuvable", "Play — Not Found")
            } else {
                tr("Lire", "Play")
            },
            !missing,
            None,
        ),
        row_item(
            RowAction::Remove,
            tr("Retirer de la liste", "Remove from List"),
            true,
            None,
        ),
        row_item(
            RowAction::ShowExplorer,
            tr("Afficher dans l’Explorateur", "Show in Explorer"),
            !missing && !is_stream,
            None,
        ),
    ];
    Some(Menu {
        id: ROW_CONTEXT_MENU_ID.to_string(),
        label: RowKind::Playlist.title_lang(lang_en).to_string(),
        items,
    })
}

/// Menu contextuel d'une ligne d'historique façon
/// Nami (règle n°1) : exactement Lire, Ajouter à la
/// playlist, Retirer de l'historique. `None` si la
/// ligne n'existe pas.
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
    _trash_enabled: bool,
    _is_stream: bool,
    _browser_enabled: bool,
    title: &str,
    lang_en: bool,
) -> Option<Menu> {
    if index >= count {
        return None;
    }
    let tr = |fr: &'static str, en: &'static str| {
        if lang_en { en } else { fr }
    };
    // Exactement les trois entrées Nami, dans son
    // ordre, sans séparateur : Lire, Ajouter à la
    // playlist, Retirer de l'historique. Nouvelle
    // fenêtre, Explorateur, navigateur, copie et
    // corbeille n'ont plus d'entrée de menu de ligne,
    // règle n°1.
    let items = vec![
        row_item(RowAction::Play, tr("Lire", "Play"), true, None),
        row_item(
            RowAction::AddToPlaylist,
            tr("Ajouter à la playlist", "Add to Playlist"),
            true,
            None,
        ),
        row_item(
            RowAction::Remove,
            tr("Retirer de l’historique", "Remove from History"),
            true,
            None,
        ),
    ];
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
        RowKind::History => history_row_menu_lang(
            index, count, trash_enabled, is_stream,
            browser_enabled, kind.title_lang(lang_en), lang_en),
    }
}

/// Le clic droit sur une ligne doit-il ouvrir son menu ?
/// Seulement playlist/historique et aucune modale ouverte :
/// contrairement à la vidéo, aucun média n'est exigé
/// (l'historique s'ouvre sans média), et le clic ne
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

/// Cible du menu contextuel ouvert au clavier (Maj+F10 ou
/// touche Menu, convention Windows) : la ligne sélectionnée
/// quand il y en a une, sinon la surface du lecteur
/// (vidéo en cours ou état vide, même liste plate).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyboardContextTarget {
    Playlist(usize),
    /// Ligne affichée de la sidebar historique (en-têtes
    /// de groupe compris dans le compte) : le callback de
    /// ligne la convertit en entrée réelle par sa carte,
    /// comme le clic droit.
    History(usize),
    Video,
}

/// Décision pure Maj+F10 / touche Menu. Priorité à la
/// surface visible : sélection (ou élément courant)
/// dans la sidebar playlist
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
    playlist_selected: Option<usize>,
    playlist_current: Option<usize>,
    history_selected_row: Option<usize>,
) -> Option<KeyboardContextTarget> {
    if modal_open {
        return None;
    }
    if panel == 1 && tab == 0 {
        return playlist_selected
            .or(playlist_current)
            .map(KeyboardContextTarget::Playlist);
    }
    if panel == 1 && tab == 2 {
        return history_selected_row
            .map(KeyboardContextTarget::History);
    }
    if panel != 0 {
        return None;
    }
    // État vide compris : même liste que le bouton
    // « Menu », entrées média grisées. `has_media` ne
    // sert plus qu'aux surfaces de ligne ci-dessus.
    let _ = has_media;
    Some(KeyboardContextTarget::Video)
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

/// Compose le menu du clic droit depuis un instantané
/// déjà construit : exactement la liste plate du bouton
/// « Menu » (mêmes entrées, ordre, coches, grisés,
/// raccourcis et sous-menus), seul l'identifiant interne
/// distingue l'ancre au point du clic. Instantané vide
/// ou sans le menu unique : menu vide, jamais inventé.
pub fn context_menu_from_menus(menus: &[Menu]) -> Menu {
    let items = menus
        .iter()
        .find(|menu| menu.id == "menu")
        .map(|menu| menu.items.clone())
        .unwrap_or_default();
    Menu {
        id: CONTEXT_MENU_ID.to_string(),
        label: CONTEXT_MENU_TITLE.to_string(),
        items,
    }
}

/// Menu du clic droit directement depuis le contexte.
pub fn build_context_menu(ctx: &MenuContext) -> Menu {
    context_menu_from_menus(&crate::menus::build_menus(ctx))
}

/// Le clic droit doit-il ouvrir le menu ? Toujours, sauf
/// modale ouverte (corbeille, édition,
/// adresse) : ces modales gardent la main, le menu ne
/// s'empile pas dessus. À l'état vide, la même liste
/// plate s'ouvre avec ses entrées média grisées, comme
/// par le bouton « Menu ».
pub fn should_open_context(modal_open: bool) -> bool {
    !modal_open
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::{classify_menu_id, MenuActionClass};
    use crate::menus::{build_menus, find_item};

    fn media_ctx() -> MenuContext {
        MenuContext {
            has_media: true,
            paused: false,
            subtitle_track_count: 2,
            current_subtitle_track: Some(1),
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
    fn composition_meme_liste_que_le_bouton_menu() {
        // Clic droit et bouton « Menu » : entrées, ordre,
        // coches, grisés et raccourcis strictement égaux.
        let ctx = media_ctx();
        let bouton = build_menus(&ctx);
        let menu = build_context_menu(&ctx);
        assert_eq!(menu.id, CONTEXT_MENU_ID);
        assert_eq!(menu.label, "Menu");
        assert_eq!(menu.items, bouton[0].items);
        let ids: Vec<&str> = menu
            .items
            .iter()
            .filter(|item| !item.separator)
            .map(|item| item.id.as_str())
            .collect();
        assert_eq!(ids.first(), Some(&"lecture.pause"));
        assert_eq!(ids.last(), Some(&"pandia.preferences"));
        assert!(!ids.contains(&"lecture.favori"));
        // Séparateurs ni en tête, ni en queue, ids uniques.
        assert!(!menu.items.first().unwrap().separator);
        assert!(!menu.items.last().unwrap().separator);
        let mut all_ids: Vec<&str> =
            menu.items.iter().map(|item| item.id.as_str()).collect();
        let total = all_ids.len();
        all_ids.sort_unstable();
        all_ids.dedup();
        assert_eq!(all_ids.len(), total, "id en double dans le menu");
        // Coches et libellés viennent de l'instantané.
        let pause = find_item(std::slice::from_ref(&menu), "lecture.pause").unwrap();
        assert_eq!(pause.label, "Mettre en pause");
        assert!(pause.enabled);
        let piste =
            find_item(std::slice::from_ref(&menu), "sous_titres.piste.2").unwrap();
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
                    subtitle_track_count: 0,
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
    fn instantane_sans_menu_unique_vide() {
        // Instantané sans le menu unique : rien d'inventé.
        let vide = context_menu_from_menus(&[]);
        assert!(vide.items.is_empty());
        assert_eq!(vide.label, "Menu");
    }

    #[test]
    fn garde_ouverture_sans_modale_etat_vide_compris() {
        // État vide comme en lecture : seule une modale
        // ouverte refuse le menu du clic droit.
        assert!(should_open_context(false));
        assert!(!should_open_context(true));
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
        // Exactement les trois entrées Nami, dans son
        // ordre, sans séparateur ni coche, quels que
        // soient sélection, courant et sous-titres.
        let menu = playlist_row_menu(
            1, 3, Some(1), false, 2, true, true, true, false, None, false, &RowSubtitles::default()).unwrap();
        assert_eq!(menu.id, ROW_CONTEXT_MENU_ID);
        assert_eq!(menu.label, "Playlist");
        let rows: Vec<(&str, &str, bool)> = menu.items.iter()
            .map(|i| (i.id.as_str(), i.label.as_str(), i.enabled))
            .collect();
        assert_eq!(rows, [
            ("contexte.ligne.lire", "Lire", true),
            ("contexte.ligne.retirer", "Retirer de la liste", true),
            ("contexte.ligne.explorateur",
             "Afficher dans l’Explorateur", true),
        ]);
        assert!(menu.items.iter()
            .all(|i| !i.separator && i.checked.is_none()
                && i.submenu.is_empty()));
        // Flux : Explorateur grisé avec raison, Lire et
        // Retirer réels, aucune entrée navigateur/copie.
        let flux = playlist_row_menu(
            2, 3, Some(0), false, 1, true, true, false, true, None, true, &RowSubtitles::default()).unwrap();
        assert!(flux.items[0].enabled && flux.items[1].enabled);
        assert!(!flux.items[2].enabled);
        assert!(RowAction::ShowExplorer.disabled_reason()
            .is_some_and(|r| r.contains("Explorateur")));
        // Ligne inexistante : pas de menu.
        assert!(playlist_row_menu(
            3, 3, None, false, 1, true, true, true, false, None, false, &RowSubtitles::default()).is_none());
        assert!(playlist_row_menu(
            0, 0, None, false, 1, true, true, true, false, None, false, &RowSubtitles::default()).is_none());
    }

    #[test]
    fn menu_ligne_playlist_absente_grisee() {
        // Entrée absente : Lire et Explorateur grisés
        // avec raisons, Retirer toujours réel.
        let menu = playlist_row_menu(
            1, 3, Some(0), true, 1, true, true, false, false, None, false, &RowSubtitles::default()).unwrap();
        assert_eq!(menu.items.len(), 3);
        assert_eq!(menu.items[0].label, "Lire — introuvable");
        assert!(!menu.items[0].enabled);
        assert!(menu.items[1].enabled, "retirer toujours actif");
        assert!(!menu.items[2].enabled, "explorateur grisé");
        for action in [RowAction::Play, RowAction::ShowExplorer] {
            assert!(action.disabled_reason().is_some(),
                "grisé sans raison {action:?}");
        }
        assert!(RowAction::Remove.disabled_reason().is_none());
    }

    #[test]
    fn menu_ligne_sous_titres_associes() {
        // Règle n°1 : plus aucune entrée sous-titres au
        // menu de ligne playlist, même associés présents
        // et mémorisés ; le modèle RowSubtitles reste
        // pour la purge de son moteur.
        let subtitles = RowSubtitles {
            associated: vec![r"D:\films\film.srt".into()],
            memorized: Some(r"D:\films\film.srt".into()),
            block: None,
            truncated: false,
        };
        let menu = playlist_row_menu(
            1, 3, Some(0), false, 1, true, true, true, false,
            None, false, &subtitles).unwrap();
        assert_eq!(menu.items.len(), 3);
        assert!(menu.items.iter().all(|i|
            !i.id.contains("sous-titres")));
    }

    #[test]
    fn menu_ligne_historique_et_actions_parsees() {
        // Exactement les trois entrées Nami historique.
        let menu = history_row_menu(0, 2, true, false, false, "Historique").unwrap();
        assert_eq!(menu.label, "Historique");
        let labels: Vec<&str> = menu.items.iter()
            .map(|i| i.label.as_str()).collect();
        assert_eq!(labels, ["Lire", "Ajouter à la playlist",
            "Retirer de l’historique"]);
        assert!(menu.items.iter()
            .all(|i| i.enabled && !i.separator));
        assert_eq!(
            RowAction::parse("contexte.ligne.ajouter-playlist"),
            Some(RowAction::AddToPlaylist));
        assert!(history_row_menu(2, 2, true, false, false, "Historique").is_none());
        assert!(history_row_menu(0, 0, true, false, false, "Historique").is_none());
        // Flux : mêmes trois entrées, aucune navigateur,
        // copie, Explorateur ni corbeille.
        let flux = history_row_menu(
            0, 1, false, true, false, "Récents").unwrap();
        assert_eq!(flux.items.len(), 3);
        // Chaque feuille des deux menus se parse en
        // action redispatchée : zéro action morte.
        for menu in [
            playlist_row_menu(1, 3, None, false, 1, true, true, true, false, None, false, &RowSubtitles::default()).unwrap(),
            history_row_menu(1, 3, false, false, false, "Historique").unwrap(),
        ] {
            for item in &menu.items {
                let action = RowAction::parse(&item.id)
                    .unwrap_or_else(|| panic!("id mort {}", item.id));
                assert_eq!(action.id(), item.id.as_str());
                if !item.enabled {
                    assert!(action.disabled_reason().is_some(),
                        "grisé sans raison {}", item.id);
                }
            }
        }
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
            should_open_row_context(1, 2, false),
            Some(RowKind::History)
        );
        // Chapitres, réglages rapides, Réglages, fermé : rien.
        for (panel, tab) in [(1, 1), (2, 0), (4, 0), (0, 0)] {
            assert_eq!(should_open_row_context(panel, tab, false), None);
        }
        // Modale ouverte : le clic droit ne traverse pas.
        assert_eq!(should_open_row_context(1, 0, true), None);
        assert_eq!(should_open_row_context(1, 2, true), None);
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
        assert!(!cible.still_valid(dual(false, 2, 2), 0, &liste));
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
        assert!(histo.still_valid(dual(true, 0, 1), 2, &liste));
        // Playlist ouverte à côté, historique focalisé ou
        // non : valide tant que l'historique est ouvert.
        assert!(histo.still_valid(dual(true, 2, 2), 2, &liste));
        assert!(!histo.still_valid(dual(true, 0, 1), 0, &liste));
        assert!(!histo.still_valid(dual(false, 0, 0), 2, &liste));
        // État vide sans média, panneau fermé : Maj+F10
        // vise la surface du lecteur, même liste plate
        // que le bouton « Menu ».
        assert_eq!(
            keyboard_context_target(
                false, 0, 0, false, None, None, None),
            Some(KeyboardContextTarget::Video));
        assert_eq!(
            keyboard_context_target(
                true, 1, 0, false, Some(3), Some(1), None),
            Some(KeyboardContextTarget::Playlist(3)));
        assert_eq!(
            keyboard_context_target(
                true, 1, 0, false, None, Some(1), None),
            Some(KeyboardContextTarget::Playlist(1)));
        // Historique sidebar : l'entrée sélectionnée
        // (ligne affichée) ouvre son menu, avec ou sans
        // média ; sans sélection, aucun menu, jamais le
        // menu vidéo à la place. Une sélection playlist
        // périmée ne fuit pas dans l'historique.
        assert_eq!(
            keyboard_context_target(
                true, 1, 2, false, Some(3), None, Some(4)),
            Some(KeyboardContextTarget::History(4)));
        assert_eq!(
            keyboard_context_target(
                false, 1, 2, false, None, None, Some(1)),
            Some(KeyboardContextTarget::History(1)));
        assert_eq!(
            keyboard_context_target(
                true, 1, 2, false, Some(3), None, None),
            None);
        assert_eq!(
            keyboard_context_target(
                true, 1, 2, true, None, None, Some(1)),
            None);
        assert_eq!(
            keyboard_context_target(
                true, 1, 0, false, None, None, Some(1)),
            None);
        assert_eq!(
            keyboard_context_target(
                true, 0, 0, false, None, None, Some(1)),
            Some(KeyboardContextTarget::Video));
        assert_eq!(
            keyboard_context_target(
                true, 0, 0, true, None, None, None),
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
    fn menus_ligne_en_anglais() {
        // Trois entrées Nami en anglais, playlist et
        // historique, aucun libellé hérité.
        let menu = playlist_row_menu_lang(
            1, 3, Some(0), false, 2, true, true, true, false,
            Some((2, true)), false, &RowSubtitles::default(),
            true, true).unwrap();
        assert_eq!(menu.label, "Playlist");
        let labels: Vec<&str> = menu.items.iter()
            .map(|i| i.label.as_str()).collect();
        assert_eq!(labels,
            ["Play", "Remove from List", "Show in Explorer"]);
        // Étoile favori toujours sur la ligne
        // sélectionnée au clavier, pas seulement au
        // survol souris (audit Manus) : surface ligne
        // gardée, entrée menu retirée règle n°1.
        let ui = include_str!("../ui/app.slint");
        assert!(ui.contains(
            "item.favorite || item.selected || pi-touch.has-hover"));
        let history = row_menu_lang(
            RowKind::History, 0, 1, None, false, 1, true, true,
            true, true, None, true, &RowSubtitles::default(), false, true)
            .unwrap();
        assert_eq!(history.label, "History");
        let labels: Vec<&str> = history.items.iter()
            .map(|i| i.label.as_str()).collect();
        assert_eq!(labels, ["Play", "Add to Playlist",
            "Remove from History"]);
    }

    #[test]
    fn garde_absence_menu_chemin_titre() {
        // Menu chemin du titre absent de la référence :
        // purgé partout, le titre ne fait que glisser la
        // fenêtre, clic droit et double-clic gardés.
        let ui = include_str!("../ui/app.slint");
        let main = include_str!("main.rs");
        let nav = include_str!("menu_nav.rs");
        for absent in [
            concat!("title-path", "-menu"),
            concat!("menu-title", "-context"),
            concat!("on_title", "_path_menu"),
            concat!("open_title", "_context"),
            concat!("Title", "Path"),
            concat!("contexte", ".titre."),
        ] {
            assert!(!ui.contains(absent), "UI: {absent}");
            assert!(!main.contains(absent), "main: {absent}");
            assert!(!nav.contains(absent), "nav: {absent}");
        }
        assert!(ui.contains("root.caption-pressed("));
        assert!(ui.contains("root.video-double-click();"));
    }
}
