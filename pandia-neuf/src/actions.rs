//! Registre d'actions unique : barre, menus, raccourcis et
//! touches média consomment les mêmes actions ; coches/grisés
//! dérivés de l'état réel, jamais factices.

use crate::state::{MainMode, PlayerState};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    OpenFile,
    OpenUrl,
    PlayPause,
    SeekBack10,
    SeekForward10,
    Previous,
    Next,
    VolumeUp,
    VolumeDown,
    Mute,
    Fullscreen,
    MiniPlayer,
    Pip,
    PlaylistSidebar,
    QuickSettings,
    Settings,
    History,
    Screenshot,
    Quit,
}

impl Action {
    pub const ALL: &'static [Action] = &[
        Action::OpenFile, Action::OpenUrl, Action::PlayPause,
        Action::SeekBack10, Action::SeekForward10, Action::Previous,
        Action::Next, Action::VolumeUp, Action::VolumeDown, Action::Mute,
        Action::Fullscreen, Action::MiniPlayer, Action::Pip,
        Action::PlaylistSidebar, Action::QuickSettings, Action::Settings,
        Action::History, Action::Screenshot, Action::Quit,
    ];

    pub fn label_fr(self) -> &'static str {
        match self {
            Action::OpenFile => "Ouvrir un fichier…",
            Action::OpenUrl => "Ouvrir une adresse…",
            Action::PlayPause => "Lecture / Pause",
            Action::SeekBack10 => "Reculer de 10 s",
            Action::SeekForward10 => "Avancer de 10 s",
            Action::Previous => "Précédent",
            Action::Next => "Suivant",
            Action::VolumeUp => "Volume +",
            Action::VolumeDown => "Volume −",
            Action::Mute => "Couper le son",
            Action::Fullscreen => "Plein écran",
            Action::MiniPlayer => "Mini-lecteur",
            Action::Pip => "Image dans l'image",
            Action::PlaylistSidebar => "Playlist et chapitres",
            Action::QuickSettings => "Réglages rapides",
            Action::Settings => "Réglages…",
            Action::History => "Historique",
            Action::Screenshot => "Capture d'écran",
            Action::Quit => "Quitter",
        }
    }

    pub fn enabled(self, s: &PlayerState) -> bool {
        match self {
            Action::OpenFile | Action::OpenUrl | Action::Settings
            | Action::History | Action::Quit | Action::VolumeUp
            | Action::VolumeDown | Action::Mute => true,
            Action::Fullscreen | Action::Pip | Action::Screenshot => {
                s.has_media && s.mode == MainMode::Video
            }
            _ => s.has_media,
        }
    }

    /// Coche affichée, dérivée de l'état (None = pas de coche).
    pub fn checked(self, s: &PlayerState) -> Option<bool> {
        match self {
            Action::Fullscreen => Some(s.fullscreen),
            Action::MiniPlayer => Some(s.mode == MainMode::Mini),
            Action::Pip => Some(s.mode == MainMode::Pip),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grises_sans_media() {
        let s = PlayerState::new();
        assert!(!Action::PlayPause.enabled(&s));
        assert!(!Action::Fullscreen.enabled(&s));
        assert!(Action::OpenFile.enabled(&s));
    }
    #[test]
    fn coches_reelles() {
        let mut s = PlayerState::new();
        s.open_media("F", false);
        assert_eq!(Action::Fullscreen.checked(&s), Some(false));
        s.fullscreen = true;
        assert_eq!(Action::Fullscreen.checked(&s), Some(true));
        assert_eq!(Action::PlayPause.checked(&s), None);
    }
    #[test]
    fn libelles_fr_non_vides() {
        for a in Action::ALL {
            assert!(!a.label_fr().is_empty());
        }
    }
}

// ---------------------------------------------------------------------
// Registre des actions de menu : zéro action morte.
//
// Chaque id produit par `menus::build_menus` (hors séparateurs) est
// classé ici, et nulle part ailleurs :
// - `Branchee`      : feuille statique, dispatch réel dans main.rs ;
// - `Dynamique`     : feuille à paramètre (piste, chapitre, ratio…),
//                     paramètre validé avant tout dispatch ;
// - `ParentCascade` : ouvre un sous-menu, jamais dispatché ;
// - `Grisee`        : jamais activable, raison honnête affichable.
//
// Le dispatch de main.rs passe par `classify_menu_id` : un id inconnu
// ou grisé ne peut plus tomber sur un « pas encore branché ». Les
// tests ci-dessous inventorient `build_menus` dans plusieurs
// contextes et prouvent qu'aucune feuille activable n'échappe au
// classement branchée/dynamique.
// ---------------------------------------------------------------------

/// Classement d'un id de menu (voir en-tête de section).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuActionClass {
    Branchee,
    Dynamique(DynamicMenuKind),
    ParentCascade,
    Grisee(&'static str),
}

/// Familles d'ids dynamiques : préfixe + paramètre validé.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DynamicMenuKind {
    Recent,
    Playlist,
    Chapitre,
    PisteVideo,
    PisteAudio,
    PeripheriqueAudio,
    PisteSousTitres,
    PisteSecondaire,
    FormatImage,
    Rognage,
    Rotation,
    FiltreVideoEnregistre,
    FiltreAudioEnregistre,
    FiltreVideoSupprimer,
    FiltreAudioSupprimer,
}

impl DynamicMenuKind {
    pub const ALL: &'static [DynamicMenuKind] = &[
        DynamicMenuKind::Recent,
        DynamicMenuKind::Playlist,
        DynamicMenuKind::Chapitre,
        DynamicMenuKind::PisteVideo,
        DynamicMenuKind::PisteAudio,
        DynamicMenuKind::PeripheriqueAudio,
        DynamicMenuKind::PisteSousTitres,
        DynamicMenuKind::PisteSecondaire,
        DynamicMenuKind::FormatImage,
        DynamicMenuKind::Rognage,
        DynamicMenuKind::Rotation,
        // Suppression avant application : son préfixe
        // prolonge celui d'application
        // (`…filtres_enregistres.supprimer.N`).
        DynamicMenuKind::FiltreVideoSupprimer,
        DynamicMenuKind::FiltreAudioSupprimer,
        DynamicMenuKind::FiltreVideoEnregistre,
        DynamicMenuKind::FiltreAudioEnregistre,
    ];

    /// Préfixe d'id, point final compris (`audio.piste.` + `2`).
    pub fn prefix(self) -> &'static str {
        match self {
            DynamicMenuKind::Recent => "fichier.recent.",
            DynamicMenuKind::Playlist => "lecture.playlist.",
            DynamicMenuKind::Chapitre => "lecture.chapitres.",
            DynamicMenuKind::PisteVideo => "video.piste.",
            DynamicMenuKind::PisteAudio => "audio.piste.",
            DynamicMenuKind::PeripheriqueAudio => "audio.peripherique.",
            DynamicMenuKind::PisteSousTitres => "sous_titres.piste.",
            DynamicMenuKind::PisteSecondaire => "sous_titres.secondaire.",
            DynamicMenuKind::FormatImage => "video.format.",
            DynamicMenuKind::Rognage => "video.rognage.",
            DynamicMenuKind::Rotation => "video.rotation.",
            DynamicMenuKind::FiltreVideoEnregistre => "video.filtres_enregistres.",
            DynamicMenuKind::FiltreAudioEnregistre => "audio.filtres_enregistres.",
            DynamicMenuKind::FiltreVideoSupprimer => {
                "video.filtres_enregistres.supprimer."
            }
            DynamicMenuKind::FiltreAudioSupprimer => {
                "audio.filtres_enregistres.supprimer."
            }
        }
    }

    /// Familles à indice 1..=compteur (les autres sont à slug fermé).
    pub fn is_indexed(self) -> bool {
        !matches!(
            self,
            DynamicMenuKind::FormatImage
                | DynamicMenuKind::Rognage
                | DynamicMenuKind::Rotation
        )
    }
}

/// Compteurs réels au moment de l'ouverture du menu : bornes des
/// paramètres dynamiques indexés.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MenuCounts {
    pub recents: usize,
    pub playlist: usize,
    pub chapitres: usize,
    pub pistes_video: usize,
    pub pistes_audio: usize,
    pub peripheriques_audio: usize,
    pub pistes_sous_titres: usize,
    pub filtres_video_enregistres: usize,
    pub filtres_audio_enregistres: usize,
}

impl MenuCounts {
    pub fn from_context(ctx: &crate::menus::MenuContext) -> Self {
        Self {
            recents: ctx.recent_count,
            playlist: ctx.playlist_count,
            chapitres: ctx.chapter_count,
            pistes_video: ctx.video_track_count,
            pistes_audio: ctx.audio_track_count,
            peripheriques_audio: ctx.audio_devices.len(),
            pistes_sous_titres: ctx.subtitle_track_count,
            filtres_video_enregistres: ctx.saved_video_filters.len(),
            filtres_audio_enregistres: ctx.saved_audio_filters.len(),
        }
    }

    fn bound(self, kind: DynamicMenuKind) -> usize {
        match kind {
            DynamicMenuKind::Recent => self.recents,
            DynamicMenuKind::Playlist => self.playlist,
            DynamicMenuKind::Chapitre => self.chapitres,
            DynamicMenuKind::PisteVideo => self.pistes_video,
            DynamicMenuKind::PisteAudio => self.pistes_audio,
            DynamicMenuKind::PeripheriqueAudio => self.peripheriques_audio,
            DynamicMenuKind::PisteSousTitres | DynamicMenuKind::PisteSecondaire => {
                self.pistes_sous_titres
            }
            DynamicMenuKind::FiltreVideoEnregistre
            | DynamicMenuKind::FiltreVideoSupprimer => {
                self.filtres_video_enregistres
            }
            DynamicMenuKind::FiltreAudioEnregistre
            | DynamicMenuKind::FiltreAudioSupprimer => {
                self.filtres_audio_enregistres
            }
            DynamicMenuKind::FormatImage
            | DynamicMenuKind::Rognage
            | DynamicMenuKind::Rotation => usize::MAX,
        }
    }
}

/// Paramètre dynamique validé, prêt à dispatcher.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DynamicParam {
    /// Indice base 1 tel qu'affiché dans le menu (1..=compteur).
    Index(usize),
    /// Slug fermé validé (`16_9`, `defaut`, `90`…).
    Slug(&'static str),
}

const RATIO_SLUGS: &[&str] = &[
    "4_3", "5_4", "16_9", "16_10", "1_1", "3_2", "2_21_1", "2_35_1", "2_39_1",
];
const ROTATION_SLUGS: &[&str] = &["0", "90", "180", "270"];

/// Slugs fermés admis pour une famille à slug (vide si indexée).
fn slug_set(kind: DynamicMenuKind) -> &'static [&'static str] {
    match kind {
        DynamicMenuKind::FormatImage => &[
            "defaut", "4_3", "5_4", "16_9", "16_10", "1_1", "3_2", "2_21_1",
            "2_35_1", "2_39_1",
        ],
        DynamicMenuKind::Rognage => &[
            "aucun", "4_3", "5_4", "16_9", "16_10", "1_1", "3_2", "2_21_1",
            "2_35_1", "2_39_1",
        ],
        DynamicMenuKind::Rotation => ROTATION_SLUGS,
        _ => &[],
    }
}

/// Valeur mpv d'un slug ratio/rotation validé (`16_9` → `16:9`,
/// format par défaut → `-1`, rognage aucun → `no`).
pub fn dynamic_mpv_value(kind: DynamicMenuKind, slug: &str) -> Option<&'static str> {
    let value = match (kind, slug) {
        (DynamicMenuKind::FormatImage, "defaut") => "-1",
        (DynamicMenuKind::Rognage, "aucun") => "no",
        (_, "4_3") => "4:3",
        (_, "5_4") => "5:4",
        (_, "16_9") => "16:9",
        (_, "16_10") => "16:10",
        (_, "1_1") => "1:1",
        (_, "3_2") => "3:2",
        (_, "2_21_1") => "2.21:1",
        (_, "2_35_1") => "2.35:1",
        (_, "2_39_1") => "2.39:1",
        (DynamicMenuKind::Rotation, "0") => "0",
        (DynamicMenuKind::Rotation, "90") => "90",
        (DynamicMenuKind::Rotation, "180") => "180",
        (DynamicMenuKind::Rotation, "270") => "270",
        _ => return None,
    };
    // Un slug ratio n'est valable que pour format/rognage.
    if RATIO_SLUGS.contains(&slug)
        && !matches!(kind, DynamicMenuKind::FormatImage | DynamicMenuKind::Rognage)
    {
        return None;
    }
    Some(value)
}

/// Reconnaît un id dynamique et valide la forme de son paramètre
/// (sans les bornes : voir [`validate_dynamic`]). `None` si l'id
/// n'est pas un id dynamique bien formé : non-numérique, zéro,
/// zéro initial, flottant, slug inconnu… sont rejetés ici.
pub fn parse_dynamic(id: &str) -> Option<(DynamicMenuKind, DynamicParam)> {
    for kind in DynamicMenuKind::ALL {
        let Some(param) = id.strip_prefix(kind.prefix()) else {
            continue;
        };
        if kind.is_indexed() {
            // Canonique strict : chiffres seuls, pas de zéro initial.
            if param.is_empty()
                || !param.bytes().all(|b| b.is_ascii_digit())
                || (param.len() > 1 && param.starts_with('0'))
            {
                // Pas un indice : peut-être un id statique
                // (`…filtres_enregistres.enregistrer`) ou un
                // préfixe plus long (`…supprimer.N`) — on
                // continue au lieu de conclure inconnu.
                continue;
            }
            let Ok(index) = param.parse::<usize>() else {
                continue;
            };
            if index == 0 {
                continue;
            }
            return Some((*kind, DynamicParam::Index(index)));
        }
        let Some(slug) = slug_set(*kind).iter().find(|s| **s == param) else {
            continue;
        };
        return Some((*kind, DynamicParam::Slug(slug)));
    }
    None
}

/// Valide un id dynamique contre les compteurs réels du menu ouvert.
/// Rejette hors bornes (`audio.piste.9` avec 2 pistes) et toute
/// forme invalide, avec une raison affichable.
pub fn validate_dynamic(
    id: &str,
    counts: &MenuCounts,
) -> Result<(DynamicMenuKind, DynamicParam), &'static str> {
    let (kind, param) = parse_dynamic(id).ok_or("Entrée de menu inconnue")?;
    if let DynamicParam::Index(index) = param {
        if index > counts.bound(kind) {
            return Err("Entrée hors de la liste actuelle");
        }
    }
    Ok((kind, param))
}

/// Feuilles statiques branchées : (id, raccourci affiché attendu).
/// Le dispatch réel de chacune est dans main.rs (testé par lecture
/// de sa source : aucun id d'ici sans bras de dispatch).
pub const MENU_BRANCHEES: &[(&str, Option<&str>)] = &[
    ("aide.aide", Some("F1")),
    ("aide.diagnostic", None),
    ("aide.points_forts", None),
    ("audio.boucler_pistes", None),
    ("audio.delai_moins_0_1", None),
    ("audio.delai_moins_0_5", None),
    ("audio.delai_plus_0_1", None),
    ("audio.delai_plus_0_5", None),
    ("audio.delai_reinitialiser", None),
    ("audio.filtres", Some("Maj+Ctrl+G")),
    ("audio.filtres_enregistres.enregistrer", None),
    ("audio.muet", None),
    ("audio.panneau", None),
    ("audio.peripherique.defaut", None),
    ("audio.piste_externe", None),
    ("audio.volume_moins_1", None),
    ("audio.volume_moins_5", None),
    ("audio.volume_plus_1", None),
    ("audio.volume_plus_5", None),
    ("edition.coller", Some("Ctrl+V")),
    ("fenetre.agrandir", None),
    ("fenetre.inspecteur", Some("Ctrl+I")),
    ("fenetre.journaux", Some("Ctrl+L")),
    ("fenetre.mini", None),
    ("fenetre.premier_plan", None),
    ("fenetre.reduire", Some("Ctrl+M")),
    ("fichier.afficher_explorateur", None),
    ("fichier.fermer", Some("Ctrl+W")),
    ("fichier.historique", Some("Maj+Ctrl+H")),
    ("fichier.ouvrir", Some("Ctrl+O")),
    ("fichier.ouvrir_nouvelle_fenetre", Some("Maj+Ctrl+O")),
    ("fichier.ouvrir_url", None),
    ("fichier.ouvrir_url_nouvelle_fenetre", None),
    ("fichier.recent.vider", None),
    ("fichier.sauvegarder_playlist", None),
    ("fichier.supprimer", None),
    ("lecture.afficher_heure", Some("O")),
    ("lecture.aller_a", Some("Ctrl+J")),
    ("lecture.arreter", None),
    ("lecture.avancer_5s", None),
    ("lecture.boucle_ab", None),
    ("lecture.boucle_fichier", None),
    ("lecture.boucle_playlist", None),
    ("lecture.capture", Some("Maj+Ctrl+S")),
    ("lecture.chapitre_precedent", Some("PageUp")),
    ("lecture.chapitre_suivant", Some("PageDown")),
    ("lecture.debut", None),
    ("lecture.dossier_captures", None),
    ("lecture.fichier_precedent", Some("Maj+Gauche")),
    ("lecture.fichier_suivant", Some("Maj+Droite")),
    ("lecture.favori", Some("Ctrl+D")),
    ("lecture.image_precedente", None),
    ("lecture.image_suivante", None),
    ("lecture.panneau_chapitres", None),
    ("lecture.panneau_historique", None),
    ("lecture.panneau_playlist", None),
    ("lecture.pause", Some("Espace")),
    ("lecture.reculer_5s", None),
    ("lecture.vitesse_0_5", None),
    ("lecture.vitesse_reinitialiser", None),
    ("lecture.vitesse_x0_9", None),
    ("lecture.vitesse_x1_1", None),
    ("lecture.vitesse_x2", None),
    ("pandia.a_propos", None),
    ("pandia.masquer", None),
    ("pandia.mises_a_jour", None),
    ("pandia.preferences", Some("Ctrl+,")),
    ("pandia.quitter", Some("Ctrl+Q")),
    ("sous_titres.ajouter_fichier", None),
    ("sous_titres.boucler", None),
    ("sous_titres.delai_moins_0_1", None),
    ("sous_titres.delai_moins_0_5", None),
    ("sous_titres.delai_plus_0_1", None),
    ("sous_titres.delai_plus_0_5", None),
    ("sous_titres.delai_reinitialiser", None),
    ("sous_titres.encodage.auto", None),
    ("sous_titres.encodage.utf8", None),
    ("sous_titres.encodage.windows1252", None),
    ("sous_titres.masquer", None),
    ("sous_titres.masquer_secondaire", None),
    ("sous_titres.panneau", None),
    ("sous_titres.piste.aucune", None),
    ("sous_titres.police", None),
    ("sous_titres.secondaire.aucune", None),
    ("sous_titres.taille_augmenter", None),
    ("sous_titres.taille_diminuer", None),
    ("sous_titres.taille_reinitialiser", None),
    ("video.ajuster_ecran", None),
    ("video.ajuster_fenetre_video", None),
    ("video.boucler_pistes", None),
    ("video.delogo", None),
    ("video.desentrelacer", None),
    ("video.filtres", Some("Maj+Ctrl+F")),
    ("video.filtres_enregistres.enregistrer", None),
    ("video.flotter", None),
    ("video.mode_musique", None),
    ("video.panneau", None),
    ("video.pip", None),
    ("video.pivoter.horizontal", None),
    ("video.pivoter.vertical", None),
    ("video.plein_ecran", None),
    ("video.rognage.personnalise", None),
    ("video.taille_augmenter", None),
    ("video.taille_diminuer", None),
    ("video.taille_double", None),
    ("video.taille_moitie", None),
    ("video.taille_normale", None),
    ("video.verrouiller_aspect", None),
];

const RAISON_ENTETE: &str =
    "En-tête d'information : la valeur affichée se règle par les entrées suivantes";
const RAISON_VIDE: &str = "Liste vide pour le moment : rien à choisir";
const RAISON_EDITION: &str =
    "Édition de texte hors périmètre du lecteur : aucun champ à éditer ici";
const RAISON_PLUGIN: &str = "Plugins hors périmètre par défaut du lecteur";
const RAISON_MACOS: &str = "Fonction propre à macOS, sans équivalent Windows ici";
const RAISON_EN_LIGNE: &str =
    "Sous-titres en ligne hors périmètre par défaut : seulement sur demande explicite";
const RAISON_FILTRES_ENREGISTRES: &str =
    "Aucun filtre enregistré pour le moment : enregistre les filtres actuels d'abord";

/// Feuilles grisées honnêtement, jamais activables :
/// (id, raison, raccourci affiché attendu).
pub const MENU_GRISEES: &[(&str, &str, Option<&str>)] = &[
    ("aide.github", "Aucun dépôt public pour le moment", None),
    ("aide.site", "Aucun site internet pour le moment", None),
    ("audio.delai", RAISON_ENTETE, None),
    ("audio.filtres_enregistres.aucun", RAISON_FILTRES_ENREGISTRES, None),
    ("audio.peripherique.aucun", "Aucun périphérique de sortie détecté pour le moment", None),
    ("audio.piste.aucun", RAISON_VIDE, None),
    ("audio.volume", RAISON_ENTETE, None),
    ("edition.annuler", RAISON_EDITION, Some("Ctrl+Z")),
    ("edition.copier", RAISON_EDITION, Some("Ctrl+C")),
    ("edition.couper", RAISON_EDITION, Some("Ctrl+X")),
    ("edition.parole.arreter", RAISON_EDITION, None),
    ("edition.parole.commencer", RAISON_EDITION, None),
    ("edition.retablir", RAISON_EDITION, Some("Maj+Ctrl+Z")),
    ("edition.supprimer", RAISON_EDITION, None),
    ("edition.tout_selectionner", RAISON_EDITION, Some("Ctrl+A")),
    ("edition.transformations.capitale", RAISON_EDITION, None),
    ("edition.transformations.majuscules", RAISON_EDITION, None),
    ("edition.transformations.minuscules", RAISON_EDITION, None),
    ("fichier.recent.aucun", RAISON_VIDE, None),
    ("lecture.chapitres.aucun", RAISON_VIDE, None),
    ("lecture.playlist.aucun", RAISON_VIDE, None),
    ("lecture.vitesse", RAISON_ENTETE, None),
    ("pandia.masquer_autres", RAISON_MACOS, None),
    ("pandia.services.aucun", RAISON_MACOS, None),
    ("pandia.tout_afficher", RAISON_MACOS, None),
    ("plugin.gerer", RAISON_PLUGIN, None),
    ("plugin.outil_developpeur.aucun", RAISON_PLUGIN, None),
    ("plugin.panneau", RAISON_PLUGIN, None),
    ("plugin.recharger", RAISON_PLUGIN, None),
    ("sous_titres.chercher_en_ligne", RAISON_EN_LIGNE, None),
    ("sous_titres.chercher_en_ligne_sur.aucune", RAISON_EN_LIGNE, None),
    ("sous_titres.delai", RAISON_ENTETE, None),
    ("sous_titres.sauvegarder_telecharge", RAISON_EN_LIGNE, None),
    ("video.filtres_enregistres.aucun", RAISON_FILTRES_ENREGISTRES, None),
    ("video.piste.aucun", RAISON_VIDE, None),
    ("video.texte_temps_reel", RAISON_MACOS, None),
];

/// Parents qui ouvrent un sous-menu (cascade, jamais dispatchés).
pub const MENU_PARENTS_CASCADE: &[&str] = &[
    "menu.pandia", "menu.fichier", "menu.edition", "menu.lecture",
    "menu.video", "menu.audio", "menu.sous_titres", "menu.plugin",
    "menu.fenetre", "menu.aide",
    "audio.filtres_enregistres",
    "audio.filtres_enregistres.supprimer",
    "audio.peripherique",
    "audio.piste",
    "fichier.recent",
    "lecture.chapitres",
    "lecture.playlist",
    "sous_titres.encodage",
    "sous_titres.piste",
    "sous_titres.secondaire",
    "video.filtres_enregistres",
    "video.filtres_enregistres.supprimer",
    "video.format",
    "video.piste",
    "video.pivoter",
    "video.rognage",
    "video.rotation",
];

/// Parents grisés honnêtement : (id, raison). Leur sous-menu ne
/// contient que des feuilles grisées.
pub const MENU_PARENTS_GRISES: &[(&str, &str)] = &[
    ("edition.parole", RAISON_EDITION),
    ("edition.transformations", RAISON_EDITION),
    ("pandia.services", RAISON_MACOS),
    ("plugin.outil_developpeur", RAISON_PLUGIN),
    ("sous_titres.chercher_en_ligne_sur", RAISON_EN_LIGNE),
];

/// Classe un id de menu. `None` = id inconnu du registre (ne doit
/// jamais arriver pour un id produit par `build_menus` : prouvé par
/// les tests d'inventaire). Les séparateurs ne sont pas classés.
pub fn classify_menu_id(id: &str) -> Option<MenuActionClass> {
    if MENU_BRANCHEES.iter().any(|(known, _)| *known == id) {
        return Some(MenuActionClass::Branchee);
    }
    if let Some((_, raison, _)) = MENU_GRISEES.iter().find(|(known, _, _)| *known == id) {
        return Some(MenuActionClass::Grisee(raison));
    }
    if MENU_PARENTS_CASCADE.contains(&id) {
        return Some(MenuActionClass::ParentCascade);
    }
    if let Some((_, raison)) = MENU_PARENTS_GRISES.iter().find(|(known, _)| *known == id) {
        return Some(MenuActionClass::Grisee(raison));
    }
    parse_dynamic(id).map(|(kind, _)| MenuActionClass::Dynamique(kind))
}

/// Raccourci affiché attendu pour un id statique du registre.
/// `None` = id inconnu ou dynamique/parent (sans raccourci) ;
/// `Some(None)` = feuille statique sans raccourci affiché.
pub fn menu_shortcut(id: &str) -> Option<Option<&'static str>> {
    if let Some((_, shortcut)) = MENU_BRANCHEES.iter().find(|(known, _)| *known == id) {
        return Some(*shortcut);
    }
    if let Some((_, _, shortcut)) = MENU_GRISEES.iter().find(|(known, _, _)| *known == id) {
        return Some(*shortcut);
    }
    None
}

/// Analyse « Aller à… » : secondes (`90`, `90,5`), `mm:ss` ou
/// `hh:mm:ss`. Rejette vide, négatif, non-numérique et composantes
/// minutes/secondes ≥ 60 dans les formes à deux-points.
pub fn parse_goto_time(text: &str) -> Option<f64> {
    let text = text.trim().replace(',', ".");
    if text.is_empty() {
        return None;
    }
    let parts: Vec<&str> = text.split(':').collect();
    if parts.len() > 3 {
        return None;
    }
    let mut total = 0.0f64;
    for (i, part) in parts.iter().enumerate() {
        if part.is_empty() {
            return None;
        }
        let value: f64 = part.parse().ok()?;
        if !value.is_finite() || value < 0.0 {
            return None;
        }
        // Minutes/secondes d'une forme mm:ss / hh:mm:ss : < 60,
        // et seule la dernière composante peut être fractionnaire.
        if parts.len() > 1 && i > 0 && value >= 60.0 {
            return None;
        }
        if i + 1 < parts.len() && value.fract() != 0.0 {
            return None;
        }
        total = total * 60.0 + value;
    }
    Some(total)
}

/// Contenu `.m3u` d'une liste de lecture : en-tête
/// `#EXTM3U`, puis pour chaque élément une ligne
/// `#EXTINF:<durée ou -1>,<titre>` quand un titre ou une
/// durée est connu, et le chemin ou l'adresse. La boucle
/// sauvegarde → réouverture garde donc les titres lus à
/// l'import (et ceux affichés dans la sidebar).
/// Assainissement à l'écriture comme à la lecture : un
/// titre ne peut ni injecter de fausse entrée par un saut
/// de ligne, ni réintroduire d'identifiants d'adresse ;
/// les sauts de ligne d'un chemin sont retirés pour ne
/// pas casser le format ; l'adresse elle-même est écrite
/// telle quelle, identifiants compris, sinon le flux ne
/// se rouvrirait pas (c'est le fichier de l'utilisateur,
/// seul le titre affiché est nettoyé). Un chemin relatif
/// commençant
/// par `#` est préfixé `./` pour ne pas être relu comme
/// une directive. Les en-têtes HTTP d'une chaîne
/// (agent, référent) sont réécrits en `#EXTVLCOPT`
/// réassainis, flux http/https seulement.
pub fn playlist_m3u<'a>(
    entries: impl IntoIterator<Item = (
        &'a str, &'a str, Option<f64>, Option<&'a str>,
        Option<&'a str>, &'a crate::launch::HttpHeaders,
    )>,
) -> String {
    let mut out = String::from("#EXTM3U\n");
    for (path, title, duration_secs, group, logo, headers) in entries {
        let clean: String = path.chars()
            .filter(|c| *c != '\n' && *c != '\r').collect();
        if clean.trim().is_empty() {
            continue;
        }
        let title = crate::launch::sanitize_playlist_title(title);
        let duration = duration_secs
            .filter(|d| d.is_finite() && *d > 0.0
                && *d <= crate::launch::MAX_PLAYLIST_DURATION_SECS)
            .map(|d| (d.round() as i64).max(1));
        let group = group
            .and_then(crate::launch::sanitize_playlist_title)
            .map(|g| g.replace('"', "'"));
        let logo = logo.and_then(crate::launch::sanitize_logo_url);
        if title.is_some() || duration.is_some()
            || group.is_some() || logo.is_some() {
            out.push_str(&format!(
                "#EXTINF:{}{}{},{}\n",
                duration.unwrap_or(-1),
                group.as_deref().map(|g| format!(
                    " group-title=\"{g}\"")).unwrap_or_default(),
                logo.as_deref().map(|l| format!(
                    " tvg-logo=\"{l}\"")).unwrap_or_default(),
                title.as_deref().unwrap_or(""),
            ));
        }
        // En-têtes de la chaîne réécrits en directives
        // `#EXTVLCOPT` (forme relue par Pandia et VLC),
        // réassainis, seulement pour un flux http/https :
        // la boucle sauvegarde → réouverture garde l'agent
        // et le référent annoncés par la liste d'origine.
        // C'est le fichier de l'utilisateur, comme
        // l'adresse elle-même ci-dessous.
        if crate::launch::is_http_url(&clean) {
            let headers = headers.sanitized();
            if let Some(ua) = &headers.user_agent {
                out.push_str(&format!("#EXTVLCOPT:http-user-agent={ua}\n"));
            }
            if let Some(referrer) = &headers.referrer {
                out.push_str(&format!("#EXTVLCOPT:http-referrer={referrer}\n"));
            }
        }
        if clean.starts_with('#') {
            out.push_str("./");
        }
        out.push_str(&clean);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod menu_registry_tests {
    use super::*;
    use crate::menus::{
        build_menus, AspectRatio, Crop, Menu, MenuContext, MenuItem, Rotation, Sidebar,
        SubtitleEncoding,
    };
    use std::collections::{HashMap, HashSet};

    fn plein() -> MenuContext {
        MenuContext {
            has_media: true,
            paused: false,
            fullscreen: true,
            speed: 1.5,
            volume: 50.0,
            muted: true,
            playlist_sidebar: Some(Sidebar::Playlist),
            settings_sidebar: Some(Sidebar::Video),
            mini: true,
            pip: true,
            music_mode: true,
            audio_only: true,
            fit_window_available: true,
            loop_ab: true,
            loop_file: true,
            loop_playlist: true,
            always_on_top: true,
            lock_aspect: true,
            deinterlace: true,
            delogo: true,
            hide_subtitles: true,
            hide_secondary_subtitles: true,
            aspect: AspectRatio::R16_9,
            crop: Crop::R16_9,
            rotation: Rotation::Deg90,
            flip_horizontal: true,
            flip_vertical: true,
            audio_delay_s: 0.5,
            subtitle_delay_s: -0.5,
            recent_count: 3,
            playlist_count: 3,
            chapter_count: 4,
            video_track_count: 2,
            audio_track_count: 2,
            subtitle_track_count: 2,
            current_playlist_index: Some(1),
            current_chapter_index: Some(2),
            current_video_track: Some(0),
            current_audio_track: Some(1),
            current_subtitle_track: Some(0),
            current_secondary_subtitle_track: Some(1),
            subtitle_encoding: SubtitleEncoding::Utf8,
            recent_labels: vec![Some("Film récent".into()), None, None],
            playlist_labels: vec![Some("Épisode 1".into()), None, None],
            playlist_missing: vec![false, true, false],
            chapter_labels: vec![Some("Ouverture".into()), None, None, None],
            video_track_labels: vec![Some("HEVC".into()), None],
            audio_track_labels: vec![Some("Français".into()), Some("Anglais".into())],
            subtitle_track_labels: vec![Some("Français".into()), None],
            audio_devices: vec![
                crate::audio_devices::AudioDevice {
                    name: "wasapi/{a}".into(),
                    description: "Haut-parleurs".into(),
                },
                crate::audio_devices::AudioDevice {
                    name: "wasapi/{b}".into(),
                    description: "Casque USB".into(),
                },
            ],
            audio_device_selection:
                crate::audio_devices::AudioDeviceSelection::Device(1),
            can_delete_current_file: true,
            current_favorite: Some(true),
            saved_video_filters: vec![
                crate::saved_filters::SavedFilter {
                    name: "Miroir".into(),
                    chain: "hflip".into(),
                },
                crate::saved_filters::SavedFilter {
                    name: "Double".into(),
                    chain: "hflip,vflip".into(),
                },
            ],
            saved_audio_filters: vec![crate::saved_filters::SavedFilter {
                name: "Nuit".into(),
                chain: "dynaudnorm".into(),
            }],
            current_vf_chain: Some("hflip".into()),
            current_af_chain: Some("dynaudnorm".into()),
            libmpv_available: true,
            inspector_open: true,
            lang_en: false,
        }
    }

    /// Contextes inventoriés : sans média, média complet, plein
    /// écran/pause, extrêmes vitesse/volume/délais, listes à un
    /// élément, listes longues, panneaux latéraux variés.
    fn contextes() -> Vec<(&'static str, MenuContext)> {
        let p = plein();
        vec![
            ("sans_media", MenuContext::default()),
            ("plein", p.clone()),
            ("anglais", MenuContext { lang_en: true, ..p.clone() }),
            ("pause_plein_ecran", MenuContext { paused: true, ..p.clone() }),
            (
                "vitesse_volume_max",
                MenuContext { speed: 16.0, volume: 130.0, ..p.clone() },
            ),
            (
                "vitesse_volume_min",
                MenuContext {
                    speed: 0.25,
                    volume: 0.0,
                    audio_delay_s: 0.0,
                    subtitle_delay_s: 0.0,
                    ..p.clone()
                },
            ),
            (
                "un_seul_element",
                MenuContext {
                    recent_count: 1,
                    playlist_count: 1,
                    chapter_count: 1,
                    video_track_count: 1,
                    audio_track_count: 1,
                    subtitle_track_count: 1,
                    ..p.clone()
                },
            ),
            (
                "listes_longues",
                MenuContext {
                    recent_count: 10,
                    playlist_count: 12,
                    chapter_count: 20,
                    video_track_count: 3,
                    audio_track_count: 5,
                    subtitle_track_count: 6,
                    ..p.clone()
                },
            ),
            (
                "media_sans_pistes",
                MenuContext {
                    recent_count: 0,
                    playlist_count: 1,
                    chapter_count: 0,
                    video_track_count: 0,
                    audio_track_count: 0,
                    subtitle_track_count: 0,
                    current_playlist_index: Some(0),
                    current_chapter_index: None,
                    current_video_track: None,
                    current_audio_track: None,
                    current_subtitle_track: None,
                    current_secondary_subtitle_track: None,
                    ..p.clone()
                },
            ),
            (
                "panneau_audio_encodage_cp1252",
                MenuContext {
                    settings_sidebar: Some(Sidebar::Audio),
                    subtitle_encoding: SubtitleEncoding::Windows1252,
                    ..p.clone()
                },
            ),
            (
                "panneau_sous_titres",
                MenuContext { settings_sidebar: Some(Sidebar::Subtitles), ..p.clone() },
            ),
            // Filtres enregistrés sans média : appliquer et
            // enregistrer grisés, supprimer (local) actif,
            // parents cascade ouverts sur la liste réelle.
            (
                "filtres_sans_media",
                MenuContext { has_media: false, ..p.clone() },
            ),
            // Vidéo hors mode musique/mini/plein écran :
            // seul contexte où le verrou d'aspect, les
            // tailles, l'ajustement à la vidéo et le zoom
            // sont activables (le contexte plein est en
            // musique+mini+plein écran, entrées grisées).
            (
                "video_verrou_aspect",
                MenuContext {
                    music_mode: false,
                    audio_only: false,
                    fullscreen: false,
                    mini: false,
                    pip: false,
                    lock_aspect: true,
                    ..p
                },
            ),
        ]
    }

    fn walk<'a>(items: &'a [MenuItem], out: &mut Vec<&'a MenuItem>) {
        for item in items {
            out.push(item);
            walk(&item.submenu, out);
        }
    }

    fn tous_items(menus: &[Menu]) -> Vec<&MenuItem> {
        let mut out = Vec::new();
        for menu in menus {
            walk(&menu.items, &mut out);
        }
        out
    }

    #[test]
    fn inventaire_zero_action_morte() {
        // Union sur tous les contextes : activable quelque part ?
        let mut activable: HashMap<String, bool> = HashMap::new();
        let mut vus: HashSet<String> = HashSet::new();
        for (nom, ctx) in contextes() {
            let menus = crate::menus::grouped_menus(build_menus(&ctx));
            // Ids uniques hors séparateurs (menus de tête inclus).
            let mut ids: Vec<&str> = menus.iter().map(|m| m.id.as_str()).collect();
            let items = tous_items(&menus);
            ids.extend(items.iter().filter(|i| !i.separator).map(|i| i.id.as_str()));
            let uniques: HashSet<&&str> = ids.iter().collect();
            assert_eq!(ids.len(), uniques.len(), "[{nom}] ids en double");

            for item in items {
                if item.separator {
                    assert!(!item.enabled, "[{nom}] séparateur activable {}", item.id);
                    continue;
                }
                vus.insert(item.id.clone());
                let class = classify_menu_id(&item.id)
                    .unwrap_or_else(|| panic!("[{nom}] id non classé : {}", item.id));
                let feuille = item.submenu.is_empty();
                if item.enabled {
                    *activable.entry(item.id.clone()).or_default() = true;
                    if feuille {
                        assert!(
                            matches!(
                                class,
                                MenuActionClass::Branchee | MenuActionClass::Dynamique(_)
                            ),
                            "[{nom}] feuille activable morte : {} ({class:?})",
                            item.id
                        );
                    } else {
                        assert_eq!(
                            class,
                            MenuActionClass::ParentCascade,
                            "[{nom}] parent activable non cascade : {}",
                            item.id
                        );
                    }
                }
                // Raccourci affiché cohérent avec le registre.
                match menu_shortcut(&item.id) {
                    Some(attendu) => {
                        // Le modèle porte le raccourci affiché :
                        // en anglais, Maj/Espace/Droite/Gauche
                        // sont traduits, le dispatch reste par id.
                        let attendu = attendu.map(|shortcut| {
                            if ctx.lang_en {
                                shortcut
                                    .replace("Maj+Droite", "Shift+Right")
                                    .replace("Maj+Gauche", "Shift+Left")
                                    .replace("Maj+", "Shift+")
                                    .replace("Espace", "Space")
                            } else {
                                shortcut.to_string()
                            }
                        });
                        assert_eq!(
                            item.shortcut.as_deref(),
                            attendu.as_deref(),
                            "[{nom}] raccourci incohérent : {}",
                            item.id
                        );
                    }
                    None => assert!(
                        item.shortcut.is_none(),
                        "[{nom}] raccourci hors registre : {}",
                        item.id
                    ),
                }
            }
        }
        // Une entrée grisée honnêtement n'est activable nulle part,
        // et sa raison est non vide.
        for (id, raison, _) in MENU_GRISEES {
            assert!(!raison.trim().is_empty(), "raison vide : {id}");
            assert!(!activable.get(*id).copied().unwrap_or(false), "grisé activable : {id}");
            assert!(vus.contains(*id), "grisé absent des menus : {id}");
        }
        for (id, raison) in MENU_PARENTS_GRISES {
            assert!(!raison.trim().is_empty(), "raison vide : {id}");
            assert!(!activable.get(*id).copied().unwrap_or(false), "parent grisé activable : {id}");
            assert!(vus.contains(*id), "parent grisé absent des menus : {id}");
        }
        // Aucune entrée du registre n'est périmée.
        for (id, _) in MENU_BRANCHEES {
            assert!(vus.contains(*id), "branchée absente des menus : {id}");
            assert!(activable.get(*id).copied().unwrap_or(false), "branchée jamais activable : {id}");
        }
        for id in MENU_PARENTS_CASCADE {
            assert!(vus.contains(*id), "parent cascade absent : {id}");
            assert!(activable.get(*id).copied().unwrap_or(false), "parent cascade jamais activable : {id}");
        }
    }

    #[test]
    fn registre_sans_doublon_entre_tables() {
        let mut ids: Vec<&str> = Vec::new();
        ids.extend(MENU_BRANCHEES.iter().map(|(id, _)| *id));
        ids.extend(MENU_GRISEES.iter().map(|(id, _, _)| *id));
        ids.extend(MENU_PARENTS_CASCADE.iter().copied());
        ids.extend(MENU_PARENTS_GRISES.iter().map(|(id, _)| *id));
        let uniques: HashSet<&&str> = ids.iter().collect();
        assert_eq!(ids.len(), uniques.len(), "id présent dans deux tables");
        // Aucun id statique ne doit aussi parser comme dynamique.
        for id in &ids {
            assert!(parse_dynamic(id).is_none(), "id statique dynamique : {id}");
        }
    }

    #[test]
    fn parametres_dynamiques_valides_et_bornes() {
        let counts = MenuCounts {
            recents: 3,
            playlist: 3,
            chapitres: 4,
            pistes_video: 2,
            pistes_audio: 2,
            peripheriques_audio: 2,
            pistes_sous_titres: 2,
            filtres_video_enregistres: 2,
            filtres_audio_enregistres: 1,
        };
        // Bornes incluses acceptées.
        for id in [
            "fichier.recent.1",
            "fichier.recent.3",
            "lecture.playlist.3",
            "lecture.chapitres.4",
            "video.piste.2",
            "audio.piste.1",
            "audio.peripherique.2",
            "sous_titres.piste.2",
            "sous_titres.secondaire.2",
            "video.format.defaut",
            "video.format.2_39_1",
            "video.rognage.aucun",
            "video.rognage.16_9",
            "video.rotation.270",
            "video.filtres_enregistres.2",
            "audio.filtres_enregistres.1",
            "video.filtres_enregistres.supprimer.2",
            "audio.filtres_enregistres.supprimer.1",
        ] {
            assert!(validate_dynamic(id, &counts).is_ok(), "devrait valider : {id}");
        }
        // Hors bornes rejetés.
        for id in [
            "fichier.recent.4",
            "lecture.playlist.99",
            "lecture.chapitres.5",
            "video.piste.3",
            "audio.piste.3",
            "audio.peripherique.3",
            "sous_titres.piste.3",
            "sous_titres.secondaire.3",
            "video.filtres_enregistres.3",
            "audio.filtres_enregistres.2",
            "video.filtres_enregistres.supprimer.3",
            "audio.filtres_enregistres.supprimer.2",
        ] {
            assert!(validate_dynamic(id, &counts).is_err(), "hors bornes accepté : {id}");
            // Classé dynamique, mais jamais dispatché sans validation.
            assert!(matches!(
                classify_menu_id(id),
                Some(MenuActionClass::Dynamique(_))
            ));
        }
        // Formes invalides rejetées dès le classement.
        for id in [
            "audio.piste.0",
            "audio.piste.01",
            "audio.piste.-1",
            "audio.piste.+1",
            "audio.piste.1.5",
            "audio.piste.abc",
            "audio.peripherique.0",
            "audio.peripherique.01",
            "audio.piste.",
            "audio.piste. 1",
            "video.format.21_9",
            "video.rognage.personnalise2",
            "video.rotation.45",
            "video.rotation.-90",
            "inconnu.1",
            "",
        ] {
            assert_eq!(parse_dynamic(id), None, "forme invalide acceptée : {id:?}");
            assert!(validate_dynamic(id, &counts).is_err(), "invalide validé : {id:?}");
        }
        // Les placeholders et choix statiques ne sont pas dynamiques.
        for id in [
            "audio.piste.aucun",
            "audio.peripherique.aucun",
            "audio.peripherique.defaut",
            "sous_titres.piste.aucune",
            "sous_titres.secondaire.aucune",
            "video.rognage.personnalise",
            "video.filtres_enregistres.aucun",
            "video.filtres_enregistres.enregistrer",
            "audio.filtres_enregistres.aucun",
            "audio.filtres_enregistres.enregistrer",
            "video.filtres_enregistres.supprimer",
            "audio.filtres_enregistres.supprimer",
        ] {
            assert_eq!(parse_dynamic(id), None, "{id}");
        }
        // Le préfixe long de suppression gagne sur celui
        // d'application, jamais l'inverse.
        assert_eq!(
            parse_dynamic("video.filtres_enregistres.supprimer.1"),
            Some((
                DynamicMenuKind::FiltreVideoSupprimer,
                DynamicParam::Index(1)
            ))
        );
        assert_eq!(
            parse_dynamic("audio.filtres_enregistres.1"),
            Some((
                DynamicMenuKind::FiltreAudioEnregistre,
                DynamicParam::Index(1)
            ))
        );
        // Valeurs mpv des slugs.
        assert_eq!(
            dynamic_mpv_value(DynamicMenuKind::FormatImage, "16_9"),
            Some("16:9")
        );
        assert_eq!(
            dynamic_mpv_value(DynamicMenuKind::FormatImage, "defaut"),
            Some("-1")
        );
        assert_eq!(
            dynamic_mpv_value(DynamicMenuKind::Rognage, "aucun"),
            Some("no")
        );
        assert_eq!(
            dynamic_mpv_value(DynamicMenuKind::Rotation, "90"),
            Some("90")
        );
        assert_eq!(dynamic_mpv_value(DynamicMenuKind::Rotation, "16_9"), None);
        assert_eq!(dynamic_mpv_value(DynamicMenuKind::PisteAudio, "16_9"), None);
    }

    #[test]
    fn dispatch_main_couvre_le_registre() {
        // Garde anti-régression : chaque feuille branchée a un bras
        // de dispatch dans main.rs, chaque famille dynamique y est
        // traitée, et le fallback « pas encore branché » a disparu.
        let main = include_str!("main.rs");
        assert!(
            !main.contains("pas encore branché"),
            "fallback mort encore présent dans main.rs"
        );
        for (id, _) in MENU_BRANCHEES {
            assert!(
                main.contains(&format!("\"{id}\"")),
                "aucun dispatch dans main.rs pour {id}"
            );
        }
        for kind in DynamicMenuKind::ALL {
            assert!(
                main.contains(&format!("DynamicMenuKind::{kind:?}")),
                "famille dynamique non dispatchée : {kind:?}"
            );
        }
        assert!(main.contains("classify_menu_id"), "dispatch sans registre");
        assert!(main.contains("validate_dynamic"), "dispatch dynamique sans validation");
    }

    #[test]
    fn aller_a_et_m3u() {
        assert_eq!(parse_goto_time("90"), Some(90.0));
        assert_eq!(parse_goto_time("1:30"), Some(90.0));
        assert_eq!(parse_goto_time("1:02:03"), Some(3723.0));
        assert_eq!(parse_goto_time(" 0,5 "), Some(0.5));
        assert_eq!(parse_goto_time("2:00.5"), Some(120.5));
        for invalide in ["", "abc", "-5", "1:60", "1:2:3:4", "1:", ":30", "NaN", "inf"] {
            assert_eq!(parse_goto_time(invalide), None, "{invalide:?}");
        }
        assert_eq!(
            playlist_m3u([
                ("/films/a.mkv", "", None, None, None, &crate::launch::HttpHeaders::EMPTY),
                ("https://exemple.test/v", "", None, None, None, &crate::launch::HttpHeaders::EMPTY),
                ("", "Sans chemin", None, None, None, &crate::launch::HttpHeaders::EMPTY),
                ("/films/b
.mkv", "", None, None, None, &crate::launch::HttpHeaders::EMPTY),
            ]),
            "#EXTM3U
/films/a.mkv
https://exemple.test/v
/films/b.mkv
"
        );
    }
    #[test]
    fn m3u_extinf_aller_retour_titres_et_durees() {
        // Sauvegarde puis réouverture : titres (virgules
        // comprises) et durées survivent, durée inconnue
        // écrite -1 et relue inconnue.
        let content = playlist_m3u([
            ("/films/ep1.mkv", "Épisode 1, le début", Some(3723.4), None, None, &crate::launch::HttpHeaders::EMPTY),
            ("https://exemple.test/flux", "Flux direct", None, None, None, &crate::launch::HttpHeaders::EMPTY),
            ("/films/ep2.mkv", "Sans durée", Some(-5.0), None, None, &crate::launch::HttpHeaders::EMPTY),
            ("/films/ep3.mkv", "", Some(60.0), None, None, &crate::launch::HttpHeaders::EMPTY),
            ("/films/ep4.mkv", "Durée absurde", Some(10_000_001.0), None, None, &crate::launch::HttpHeaders::EMPTY),
        ]);
        assert_eq!(content, concat!(
            "#EXTM3U\n",
            "#EXTINF:3723,Épisode 1, le début\n/films/ep1.mkv\n",
            "#EXTINF:-1,Flux direct\nhttps://exemple.test/flux\n",
            "#EXTINF:-1,Sans durée\n/films/ep2.mkv\n",
            "#EXTINF:60,\n/films/ep3.mkv\n",
            // Même borne qu'à l'import : jamais une durée
            // écrite que la réouverture rejetterait.
            "#EXTINF:-1,Durée absurde\n/films/ep4.mkv\n",
        ));
        let entries = crate::launch::parse_playlist_entries(&content, false);
        assert_eq!(entries.len(), 5);
        assert_eq!(entries[0].title.as_deref(),
            Some("Épisode 1, le début"));
        assert_eq!(entries[0].duration_secs, Some(3723.0));
        assert_eq!(entries[1].title.as_deref(), Some("Flux direct"));
        assert_eq!(entries[1].duration_secs, None);
        assert_eq!(entries[2].duration_secs, None);
        assert_eq!(entries[3].title, None);
        assert_eq!(entries[3].duration_secs, Some(60.0));
        assert_eq!(entries[3].display_title(), "ep3");
        assert_eq!(entries[4].duration_secs, None);
    }

    #[test]
    fn m3u_export_assainit_titre_et_chemin() {
        // Un titre piégé ne crée pas de fausse entrée et
        // ne réexporte pas d'identifiants ; un chemin
        // commençant par # reste relisible comme chemin.
        let content = playlist_m3u([
            ("/films/a.mkv",
             "Titre\n#EXTINF:1,Injecté\n/films/evil.mkv", None, None, None, &crate::launch::HttpHeaders::EMPTY),
            ("https://user:secret@exemple.test/v",
             "https://user:secret@exemple.test/v", None, None, None, &crate::launch::HttpHeaders::EMPTY),
            ("#film.mkv", "Dièse", None, None, None, &crate::launch::HttpHeaders::EMPTY),
        ]);
        let entries = crate::launch::parse_playlist_entries(&content, false);
        assert_eq!(entries.len(), 3, "{content}");
        assert_eq!(entries[0].path, "/films/a.mkv");
        // Le titre exporté ne contient pas le secret ;
        // l'adresse complète reste sur sa propre ligne,
        // sinon le flux ne se rouvrirait pas.
        assert!(content.contains(
            "#EXTINF:-1,https://exemple.test/v\n"), "{content}");
        assert_eq!(entries[2].path, "./#film.mkv");
        assert_eq!(entries[2].title.as_deref(), Some("Dièse"));
    }

    #[test]
    fn m3u_iptv_entetes_aller_retour() {
        let headers = crate::launch::HttpHeaders {
            user_agent: Some("Agent A/1.0 (Test, FR)".into()),
            referrer: Some("https://exemple.test/page".into()),
        };
        let content = playlist_m3u([
            ("https://exemple.test/a.m3u8", "Chaîne A", None,
             Some("Sport"), None, &headers),
            ("https://exemple.test/b.m3u8", "Chaîne B", None, None, None, &crate::launch::HttpHeaders::EMPTY),
            // Local : en-têtes jamais exportés.
            ("/films/a.mkv", "Film", None, None, None, &headers),
        ]);
        assert!(content.contains(
            "#EXTVLCOPT:http-user-agent=Agent A/1.0 (Test, FR)\n"),
            "{content}");
        assert!(content.contains(
            "#EXTVLCOPT:http-referrer=https://exemple.test/page\n"),
            "{content}");
        assert_eq!(content.matches("#EXTVLCOPT").count(), 2,
            "une seule chaîne porte des directives : {content}");
        let entries = crate::launch::parse_playlist_entries(&content, false);
        assert_eq!(entries[0].headers, headers);
        assert!(entries[1].headers.is_empty());
        assert!(entries[2].headers.is_empty());
        // Valeur piégée : réassainie à l'export, aucune
        // fausse entrée injectée.
        let piege = crate::launch::HttpHeaders {
            user_agent: Some("Agent\n#EXTINF:1,Injecté".into()),
            referrer: Some("https://user:secret@exemple.test/".into()),
        };
        let content = playlist_m3u([
            ("https://exemple.test/a.m3u8", "Chaîne A", None, None, None, &piege),
        ]);
        assert!(!content.contains("Injecté"), "{content}");
        assert!(!content.contains("secret"), "{content}");
        assert_eq!(
            crate::launch::parse_playlist_entries(&content, false).len(),
            1);
    }

    #[test]
    fn m3u_iptv_groupe_aller_retour() {
        let content = playlist_m3u([
            ("https://exemple.test/chaine.m3u8", "Chaîne, une", None,
             Some("Sport, direct"), None, &crate::launch::HttpHeaders::EMPTY),
        ]);
        assert!(content.contains(
            "#EXTINF:-1 group-title=\"Sport, direct\",Chaîne, une\n"),
            "{content}");
        let entries = crate::launch::parse_playlist_entries(&content, false);
        assert_eq!(entries[0].group.as_deref(), Some("Sport, direct"));
        assert_eq!(entries[0].title.as_deref(), Some("Chaîne, une"));
    }

    #[test]
    fn m3u_iptv_logo_aller_retour_assaini() {
        let content = playlist_m3u([
            ("https://exemple.test/a.m3u8", "Chaîne A", None,
             Some("Sport"), Some("https://exemple.test/logo.png#x"),
             &crate::launch::HttpHeaders::EMPTY),
            ("https://exemple.test/b.m3u8", "Chaîne B", None, None,
             Some("https://user:secret@exemple.test/logo.png"),
             &crate::launch::HttpHeaders::EMPTY),
        ]);
        assert!(content.contains(
            "tvg-logo=\"https://exemple.test/logo.png\""), "{content}");
        assert!(!content.contains("secret"), "{content}");
        let entries = crate::launch::parse_playlist_entries(&content, false);
        assert_eq!(entries[0].logo.as_deref(),
            Some("https://exemple.test/logo.png"));
        assert_eq!(entries[1].logo, None);
    }
}
