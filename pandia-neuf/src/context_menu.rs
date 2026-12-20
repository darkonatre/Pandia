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

/// Titre affiché en tête du panneau (bleu Pandia côté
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

/// Sidebar dont vient la ligne visée par le clic droit.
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
            (3, _) => Some(Self::History),
            _ => None,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Playlist => "Playlist",
            Self::History => "Historique",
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
        match self {
            Self::Stream => "flux distant",
            Self::Missing => "fichier introuvable",
            Self::AudioOnly => "audio seul",
            Self::NotVideo => "pas une vidéo locale",
            Self::Network => "dossier réseau non scanné",
            Self::NoneFound => "aucun dans le dossier",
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
        match self.block {
            Some(SubtitleBlock::NoneFound) if self.truncated => {
                "Sous-titres associés — aucun trouvé (dossier trop grand, scan partiel)"
                    .to_string()
            }
            Some(block) => format!(
                "Sous-titres associés — {}", block.label_reason()),
            None if self.truncated => {
                "Sous-titres associés (dossier trop grand, liste partielle)"
                    .to_string()
            }
            None => "Sous-titres associés".to_string(),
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
        panel: i32,
        tab: i32,
        current: &[String],
    ) -> bool {
        RowKind::for_panel(panel, tab) == Some(self.kind)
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
    let play_next_label = match play_next_selected {
        Some((n, _)) if n > 1 => {
            format!("Jouer ensuite les {n} éléments sélectionnés")
        }
        Some((1, _)) => "Jouer ensuite l’élément sélectionné".to_string(),
        _ => "Jouer ensuite".to_string(),
    };
    let mut items = vec![
        row_item(
            RowAction::Play,
            if missing { "Lire — introuvable" } else { "Lire" },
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
            "Ouvrir dans une nouvelle fenêtre",
            !missing,
            None,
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
                &format!(
                    "Monter les {selected_count} éléments sélectionnés"),
                can_move_selected_up,
                None,
            )
        } else {
            row_item(RowAction::MoveUp, "Monter", index > 0, None)
        },
        if selected_count > 1 {
            row_item(
                RowAction::MoveSelectedDown,
                &format!(
                    "Descendre les {selected_count} éléments sélectionnés"),
                can_move_selected_down,
                None,
            )
        } else {
            row_item(
                RowAction::MoveDown,
                "Descendre",
                index + 1 < count,
                None,
            )
        },
        separator(2),
        row_item(
            RowAction::Remove,
            "Retirer de la liste",
            true,
            None,
        ),
        row_item(
            RowAction::RemoveSelected,
            &format!(
                "Retirer les {selected_count} éléments sélectionnés"),
            selected_count > 1,
            None,
        ),
        separator(3),
        row_item(
            RowAction::SelectAll,
            "Tout sélectionner",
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
        &subtitles.parent_label(),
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
        "Ajouter un fichier de sous-titres…",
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
            &format!("Mauvais sous-titre — ne plus associer ({name})"),
            true,
            None,
        ));
    }
    items.push(separator(5));
    if is_stream {
        items.push(row_item(
            RowAction::OpenBrowser,
            "Ouvrir dans le navigateur",
            browser_enabled,
            None,
        ));
        items.push(row_item(
            RowAction::CopyAddress,
            "Copier l’adresse",
            true,
            None,
        ));
    } else {
        items.push(row_item(
            RowAction::ShowExplorer,
            "Afficher dans l’Explorateur",
            !missing,
            None,
        ));
        items.push(row_item(
            RowAction::Trash,
            "Déplacer dans la corbeille…",
            trash_enabled,
            None,
        ));
    }
    Some(Menu {
        id: ROW_CONTEXT_MENU_ID.to_string(),
        label: RowKind::Playlist.title().to_string(),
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
) -> Option<Menu> {
    if index >= count {
        return None;
    }
    Some(Menu {
        id: ROW_CONTEXT_MENU_ID.to_string(),
        label: RowKind::History.title().to_string(),
        items: vec![
            row_item(RowAction::Play, "Ouvrir", true, None),
            row_item(
                RowAction::OpenNewWindow,
                "Ouvrir dans une nouvelle fenêtre",
                true,
                None,
            ),
            row_item(
                RowAction::ShowExplorer,
                "Afficher dans l’Explorateur",
                true,
                None,
            ),
            separator(1),
            row_item(
                RowAction::Remove,
                "Retirer de l’historique",
                true,
                None,
            ),
            row_item(
                RowAction::Trash,
                "Déplacer dans la corbeille…",
                trash_enabled,
                None,
            ),
        ],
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
    match kind {
        RowKind::Playlist => {
            playlist_row_menu(
                index, count, current, missing, selected_count,
                can_move_selected_up, can_move_selected_down,
                trash_enabled, is_stream,
                play_next_selected, browser_enabled, subtitles)
        }
        RowKind::History => history_row_menu(index, count, trash_enabled),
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

/// Groupes d'ids repris des menus existants, dans l'ordre
/// d'un menu contextuel de lecteur : lecture, fenêtre,
/// pistes, image, puis capture/inspecteur/préférences. Un
/// séparateur n'est inséré qu'entre deux groupes non vides.
const GROUPS: &[&[&str]] = &[
    &[
        "lecture.pause",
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::{classify_menu_id, MenuActionClass};
    use crate::menus::{build_menus, Sidebar};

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
            sidebar: Sidebar::None,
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
            "show-panda: root.menu-context;",
            // Panneau fermé totalement inerte : visible
            // retardé après le fondu + enabled gaté, jamais
            // opacity 0 seule (leçon clics du 18 déc.).
            "visible: root.shown;",
            "shown: root.menu-shown;",
            "enabled: root.open;",
            // Clic extérieur : ferme sans pause.
            "clicked => { root.menu-close(); }",
            // Bleu Pandia et panda détouré gardés dans le menu.
            "color: #3b9bff;",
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
        assert_eq!(menu.items[4].label,
            "Monter les 2 éléments sélectionnés");
        assert_eq!(menu.items[5].label,
            "Descendre les 2 éléments sélectionnés");
        // Bloc groupé au bord : grisé avec raison, l'autre
        // sens reste réel ; Jouer ensuite actif (avant le
        // courant, pas déjà le suivant).
        let bord = playlist_row_menu(
            0, 3, Some(2), false, 2, false, true, true, false, None, false, &RowSubtitles::default())
            .unwrap();
        assert!(!bord.items[4].enabled && bord.items[5].enabled);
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
        assert!(!tete.items[4].enabled && tete.items[5].enabled);
        // Déjà le suivant : Jouer ensuite grisé.
        let suivant = playlist_row_menu(
            1, 3, Some(0), false, 1, true, true, true, false, None, false, &RowSubtitles::default()).unwrap();
        assert!(!suivant.items[1].enabled);
        let queue = playlist_row_menu(
            2, 3, None, false, 1, true, true, true, false, None, false, &RowSubtitles::default()).unwrap();
        assert!(queue.items[4].enabled && !queue.items[5].enabled);
        assert!(!queue.items[1].enabled, "rien en cours");
        // Élément unique : bornes et jouer ensuite grisés,
        // Lire et Retirer restent réels.
        let seul = playlist_row_menu(
            0, 1, Some(0), false, 1, true, true, true, false, None, false, &RowSubtitles::default()).unwrap();
        assert!(seul.items[0].enabled && seul.items[7].enabled);
        assert!(!seul.items[8].enabled && !seul.items[10].enabled);
        assert!(!seul.items[4].enabled && !seul.items[5].enabled);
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
        assert!(menu.items[4].enabled, "monter actif");
        assert!(menu.items[5].enabled, "descendre actif");
        assert!(menu.items[7].enabled, "retirer toujours actif");
        assert!(!menu.items[12].enabled, "associés grisés");
        assert!(!menu.items[15].enabled, "explorateur grisé");
        assert!(!menu.items[16].enabled, "corbeille grisée");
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
        let menu = history_row_menu(0, 2, true).unwrap();
        assert_eq!(menu.label, "Historique");
        let labels: Vec<&str> = menu
            .items
            .iter()
            .filter(|i| !i.separator)
            .map(|i| i.label.as_str())
            .collect();
        assert_eq!(labels, ["Ouvrir", "Ouvrir dans une nouvelle fenêtre", "Afficher dans l’Explorateur", "Retirer de l’historique", "Déplacer dans la corbeille…"]);
        assert!(menu.items.iter().all(|i| i.separator || i.enabled));
        assert!(history_row_menu(2, 2, true).is_none());
        assert!(history_row_menu(0, 0, true).is_none());
        // Corbeille grisée (flux/absent) avec raison dite,
        // jamais une entrée morte.
        let grise = history_row_menu(0, 1, false).unwrap();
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
            history_row_menu(1, 3, false).unwrap(),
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
        assert!(cible.still_valid(1, 0, &liste));
        // Liste bougée, même ailleurs : refus.
        let mut bougee = liste.clone();
        bougee.swap(0, 2);
        assert!(!cible.still_valid(1, 0, &bougee));
        assert!(!cible.still_valid(1, 0, &liste[..2]));
        assert!(!cible.still_valid(3, 0, &liste));
        assert!(!cible.still_valid(1, 1, &liste));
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
        assert!(cible_doublon.still_valid(1, 0, &doublons));
        let retiree = vec!["D:/a.mkv".to_string(), "D:/film.mkv".into()];
        assert!(!cible_doublon.still_valid(1, 0, &retiree));
        let histo = RowTarget {
            kind: RowKind::History,
            index: 0,
            identity: "D:/a.mkv".into(),
            snapshot: liste.clone(),
            subtitles: RowSubtitles::default(),
        };
        assert!(histo.still_valid(3, 0, &liste));
        assert!(!histo.still_valid(1, 0, &liste));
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
}
