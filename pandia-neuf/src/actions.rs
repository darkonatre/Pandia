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
// Chaque id produit par `menus::build_menus` (menu unique plat
// façon Nami, hors séparateurs) est classé ici, et nulle part
// ailleurs. S'y ajoutent les ids dispatchés hors menu
// (`DISPATCH_HORS_MENU` : touches média, Ctrl+D), absents du
// menu mais gardés ce module-ci :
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
    PisteSousTitres,
    PisteSecondaire,
}

impl DynamicMenuKind {
    pub const ALL: &'static [DynamicMenuKind] = &[
        DynamicMenuKind::Recent,
        DynamicMenuKind::PisteSousTitres,
        DynamicMenuKind::PisteSecondaire,
    ];

    /// Préfixe d'id, point final compris
    /// (`sous_titres.piste.` + `2`).
    pub fn prefix(self) -> &'static str {
        match self {
            DynamicMenuKind::Recent => "fichier.recent.",
            DynamicMenuKind::PisteSousTitres => "sous_titres.piste.",
            DynamicMenuKind::PisteSecondaire => "sous_titres.secondaire.",
        }
    }
}

/// Compteurs réels au moment de l'ouverture du menu : bornes des
/// paramètres dynamiques indexés.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MenuCounts {
    pub recents: usize,
    pub pistes_sous_titres: usize,
}

impl MenuCounts {
    pub fn from_context(ctx: &crate::menus::MenuContext) -> Self {
        Self {
            recents: ctx.recent_count,
            pistes_sous_titres: ctx.subtitle_track_count,
        }
    }

    fn bound(self, kind: DynamicMenuKind) -> usize {
        match kind {
            DynamicMenuKind::Recent => self.recents,
            DynamicMenuKind::PisteSousTitres
            | DynamicMenuKind::PisteSecondaire => {
                self.pistes_sous_titres
            }
        }
    }
}

/// Paramètre dynamique validé, prêt à dispatcher.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DynamicParam {
    /// Indice base 1 tel qu'affiché dans le menu (1..=compteur).
    Index(usize),
}

/// Reconnaît un id dynamique et valide la forme de son
/// paramètre (sans les bornes : voir
/// [`validate_dynamic`]). `None` si l'id n'est pas un id
/// dynamique bien formé : non-numérique, zéro, zéro
/// initial, flottant… sont rejetés ici.
pub fn parse_dynamic(id: &str) -> Option<(DynamicMenuKind, DynamicParam)> {
    for kind in DynamicMenuKind::ALL {
        let Some(param) = id.strip_prefix(kind.prefix()) else {
            continue;
        };
        // Canonique strict : chiffres seuls, pas de zéro initial.
        if param.is_empty()
            || !param.bytes().all(|b| b.is_ascii_digit())
            || (param.len() > 1 && param.starts_with('0'))
        {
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
    let DynamicParam::Index(index) = param;
    if index > counts.bound(kind) {
        return Err("Entrée hors de la liste actuelle");
    }
    Ok((kind, param))
}

/// Feuilles statiques branchées du menu unique plat :
/// (id, raccourci affiché attendu). Le dispatch réel de
/// chacune est dans main.rs (testé par lecture de sa
/// source : aucun id d'ici sans bras de dispatch).
pub const MENU_BRANCHEES: &[(&str, Option<&str>)] = &[
    ("fichier.ouvrir", Some("Ctrl+O")),
    ("fichier.ouvrir_nouvelle_fenetre", Some("Maj+Ctrl+O")),
    ("fichier.ouvrir_url", Some("Ctrl+U")),
    ("fichier.recent.vider", None),
    ("fenetre.inspecteur", Some("Ctrl+I")),
    ("fenetre.mini", Some("Maj+Ctrl+M")),
    ("lecture.boucle_ab", None),
    ("lecture.capture", None),
    ("lecture.image_precedente", None),
    ("lecture.image_suivante", None),
    ("lecture.panneau_playlist", Some("Maj+Ctrl+P")),
    ("lecture.pause", Some("Espace")),
    ("pandia.preferences", Some("Ctrl+,")),
    ("pandia.raccourcis", Some("Maj+Ctrl+K")),
    ("panneau.reglages_rapides", Some("Maj+Ctrl+S")),
    ("sous_titres.ajouter_fichier", None),
    ("sous_titres.masquer", None),
    ("sous_titres.masquer_secondaire", None),
    ("sous_titres.piste.aucune", None),
    ("sous_titres.secondaire.aucune", None),
    ("video.flotter", None),
    ("video.plein_ecran", Some("F11")),
];

/// Ids dispatchés hors menu, conservés tels quels ce
/// module-ci : touches média et SMTC (suivant,
/// précédent, stop, avance/retour 5 s) et Ctrl+D favori
/// passent par le même dispatch que le menu. Ils ne
/// sont plus dans le menu (absents de Nami) ; leurs
/// moteurs seront purgés ou gardés aux modules
/// suivants, pas ici.
pub const DISPATCH_HORS_MENU: &[(&str, Option<&str>)] = &[
    ("fichier.fermer", Some("Ctrl+W")),
    ("lecture.avancer_5s", None),
    ("lecture.favori", Some("Ctrl+D")),
    ("lecture.fichier_precedent", Some("Maj+Gauche")),
    ("lecture.fichier_suivant", Some("Maj+Droite")),
    ("lecture.reculer_5s", None),
];

const RAISON_VIDE: &str = "Liste vide pour le moment : rien à choisir";

/// Feuilles grisées honnêtement, jamais activables :
/// (id, raison, raccourci affiché attendu).
pub const MENU_GRISEES: &[(&str, &str, Option<&str>)] = &[
    ("fichier.recent.aucun", RAISON_VIDE, None),
];

/// Parents qui ouvrent un sous-menu (cascade, jamais dispatchés).
pub const MENU_PARENTS_CASCADE: &[&str] = &[
    "fichier.recent",
    "sous_titres.piste",
    "sous_titres.secondaire",
];

/// Parents grisés honnêtement : (id, raison). Leur sous-menu ne
/// contient que des feuilles grisées.
pub const MENU_PARENTS_GRISES: &[(&str, &str)] = &[];

/// Classe un id de menu. `None` = id inconnu du registre (ne doit
/// jamais arriver pour un id produit par `build_menus` : prouvé par
/// les tests d'inventaire). Les séparateurs ne sont pas classés.
pub fn classify_menu_id(id: &str) -> Option<MenuActionClass> {
    if MENU_BRANCHEES.iter().any(|(known, _)| *known == id)
        || DISPATCH_HORS_MENU.iter().any(|(known, _)| *known == id)
    {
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
    if let Some((_, shortcut)) = MENU_BRANCHEES
        .iter()
        .chain(DISPATCH_HORS_MENU)
        .find(|(known, _)| *known == id)
    {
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
/// `#EXTINF:<durée ou -1>,<titre>` quand un titre ou
/// une durée est connu, et le chemin ou l'adresse.
/// La boucle sauvegarde → réouverture garde donc les
/// titres lus à l'import (et ceux affichés dans la
/// sidebar). Aucun attribut IPTV n'est réécrit
/// (groupe, logo, en-têtes HTTP supprimés le
/// 24 déc. 2026, absents de Nami).
/// Assainissement à l'écriture comme à la lecture :
/// un titre ne peut ni injecter de fausse entrée par
/// un saut de ligne, ni réintroduire d'identifiants
/// d'adresse ; les sauts de ligne d'un chemin sont
/// retirés pour ne pas casser le format ; l'adresse
/// elle-même est écrite telle quelle, identifiants
/// compris, sinon le flux ne se rouvrirait pas
/// (c'est le fichier de l'utilisateur, seul le titre
/// affiché est nettoyé). Un chemin relatif commençant
/// par `#` est préfixé `./` pour ne pas être relu
/// comme une directive.
pub fn playlist_m3u<'a>(
    entries: impl IntoIterator<Item = (
        &'a str, &'a str, Option<f64>,
    )>,
) -> String {
    let mut out = String::from("#EXTM3U\n");
    for (path, title, duration_secs) in entries {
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
        if title.is_some() || duration.is_some() {
            out.push_str(&format!(
                "#EXTINF:{},{}\n",
                duration.unwrap_or(-1),
                title.as_deref().unwrap_or(""),
            ));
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
            let menus = build_menus(&ctx);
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
        ids.extend(DISPATCH_HORS_MENU.iter().map(|(id, _)| *id));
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
            pistes_sous_titres: 2,
        };
        // Bornes incluses acceptées.
        for id in [
            "fichier.recent.1",
            "fichier.recent.3",
            "sous_titres.piste.2",
            "sous_titres.secondaire.2",
        ] {
            assert!(validate_dynamic(id, &counts).is_ok(), "devrait valider : {id}");
        }
        // Hors bornes rejetés, mais classés dynamiques :
        // jamais dispatchés sans validation.
        for id in [
            "fichier.recent.4",
            "sous_titres.piste.3",
            "sous_titres.secondaire.3",
        ] {
            assert!(validate_dynamic(id, &counts).is_err(), "hors bornes accepté : {id}");
            assert!(matches!(
                classify_menu_id(id),
                Some(MenuActionClass::Dynamique(_))
            ));
        }
        // Formes invalides et familles supprimées du menu
        // (playlist, chapitres, pistes vidéo/audio,
        // périphérique, format, rognage, rotation, filtres
        // enregistrés) rejetées dès le classement.
        for id in [
            "sous_titres.piste.0",
            "sous_titres.piste.01",
            "sous_titres.piste.-1",
            "sous_titres.piste.+1",
            "sous_titres.piste.1.5",
            "sous_titres.piste.abc",
            "sous_titres.piste.",
            "sous_titres.piste. 1",
            "lecture.playlist.1",
            "lecture.chapitres.1",
            "video.piste.1",
            "audio.piste.1",
            "audio.peripherique.1",
            "video.format.16_9",
            "video.rognage.16_9",
            "video.rotation.90",
            "video.filtres_enregistres.1",
            "inconnu.1",
            "",
        ] {
            assert_eq!(parse_dynamic(id), None, "forme invalide acceptée : {id:?}");
            assert!(validate_dynamic(id, &counts).is_err(), "invalide validé : {id:?}");
        }
        // Les placeholders et choix statiques ne sont pas dynamiques.
        for id in [
            "fichier.recent.aucun",
            "fichier.recent.vider",
            "sous_titres.piste.aucune",
            "sous_titres.secondaire.aucune",
        ] {
            assert_eq!(parse_dynamic(id), None, "{id}");
        }
        assert_eq!(
            parse_dynamic("sous_titres.secondaire.1"),
            Some((
                DynamicMenuKind::PisteSecondaire,
                DynamicParam::Index(1)
            ))
        );
    }

    #[test]
    fn dispatch_main_couvre_le_registre() {
        // Garde anti-régression, égalité exacte dans les
        // deux sens : les bras statiques du dispatch
        // Branchee de main.rs sont exactement le registre
        // (22 feuilles du menu plat + 6 hors menu), sans
        // doublon ni bras orphelin inatteignable derrière
        // classify_menu_id. Chaque famille dynamique y
        // est traitée, et le fallback « pas encore
        // branché » a disparu.
        let main = include_str!("main.rs").replace("\r\n", "\n");
        assert!(
            !main.contains("pas encore branché"),
            "fallback mort encore présent dans main.rs"
        );
        let debut = main
            .find("Some(MenuActionClass::Branchee) => match id.as_str()")
            .expect("dispatch Branchee absent");
        let fin = main[debut..]
            .find("// Registre et dispatch ont divergé")
            .map(|i| debut + i)
            .expect("fallback dispatch absent");
        // Bras à indentation exacte de 20 espaces, motif
        // entre guillemets (continuations « | "id" »
        // comprises) : les chaînes des corps de bras,
        // plus indentées, ne sont jamais comptées.
        let mut bras: Vec<&str> = Vec::new();
        for ligne in main[debut..fin].lines() {
            let Some(reste) = ligne.strip_prefix("                    ")
            else {
                continue;
            };
            if reste.starts_with(' ') {
                continue;
            }
            let motif = reste.strip_prefix("| ").unwrap_or(reste);
            if !motif.starts_with('"') {
                continue;
            }
            for morceau in motif.split('"').skip(1).step_by(2) {
                if morceau.contains('.') {
                    bras.push(morceau);
                }
            }
        }
        let mut registre: Vec<&str> = MENU_BRANCHEES
            .iter()
            .chain(DISPATCH_HORS_MENU)
            .map(|(id, _)| *id)
            .collect();
        bras.sort_unstable();
        registre.sort_unstable();
        let mut sans_doublon = bras.clone();
        sans_doublon.dedup();
        assert_eq!(
            bras.len(),
            sans_doublon.len(),
            "bras de dispatch en double : {bras:?}"
        );
        assert_eq!(
            bras, registre,
            "bras du dispatch != registre (orphelin ou manquant)"
        );
        for kind in DynamicMenuKind::ALL {
            assert!(
                main.contains(&format!("DynamicMenuKind::{kind:?}")),
                "famille dynamique non dispatchée : {kind:?}"
            );
        }
        assert!(main.contains("classify_menu_id"), "dispatch sans registre");
        assert!(main.contains("validate_dynamic"), "dispatch dynamique sans validation");
        // Anciens bras purgés : rejetés à la porte, sans
        // exécution partielle possible.
        for ancien in [
            "lecture.arreter",
            "video.delogo",
            "aide.aide",
            "pandia.a_propos",
            "fichier.sauvegarder_playlist",
        ] {
            assert_eq!(classify_menu_id(ancien), None, "{ancien}");
        }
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
                ("/films/a.mkv", "", None),
                ("https://exemple.test/v", "", None),
                ("", "Sans chemin", None),
                ("/films/b
.mkv", "", None),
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
            ("/films/ep1.mkv", "Épisode 1, le début", Some(3723.4)),
            ("https://exemple.test/flux", "Flux direct", None),
            ("/films/ep2.mkv", "Sans durée", Some(-5.0)),
            ("/films/ep3.mkv", "", Some(60.0)),
            ("/films/ep4.mkv", "Durée absurde", Some(10_000_001.0)),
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
             "Titre\n#EXTINF:1,Injecté\n/films/evil.mkv", None),
            ("https://user:secret@exemple.test/v",
             "https://user:secret@exemple.test/v", None),
            ("#film.mkv", "Dièse", None),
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
    fn m3u_export_sans_attribut_iptv() {
        // IPTV supprimée (24 déc. 2026) : l'export
        // n'écrit ni groupe, ni logo, ni directive
        // d'en-tête HTTP, seulement titre et durée.
        let content = playlist_m3u([
            ("https://exemple.test/a.m3u8", "Chaîne A", None),
            ("/films/a.mkv", "Film", Some(60.0)),
        ]);
        assert_eq!(content, concat!(
            "#EXTM3U\n",
            "#EXTINF:-1,Chaîne A\nhttps://exemple.test/a.m3u8\n",
            "#EXTINF:60,Film\n/films/a.mkv\n"));
        for absent in [
            concat!("group-", "title"),
            concat!("tvg-", "logo"),
            concat!("#EXT", "VLCOPT"),
            concat!("#KODI", "PROP"),
        ] {
            assert!(!content.contains(absent),
                "attribut IPTV exporté : {absent}");
        }
    }
}
