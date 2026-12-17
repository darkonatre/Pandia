//! Menus complets de Pandia, modèle pur et testable.
//!
//! Hiérarchies et libellés français repris du cahier des charges
//! `docs/design-iina/menus.md` (inventaire IINA 1.5.2), adaptés à
//! Windows : pas de barre de menus système, raccourcis en `Ctrl`
//! au lieu de `⌘`, Explorateur au lieu du Finder. Aucun asset
//! Apple/IINA : ce module ne produit que des données (libellés,
//! raccourcis affichés, coches, grisés), le rendu est ailleurs.
//!
//! Les entrées impossibles ou hors périmètre (Édition, Plugin,
//! Services macOS, Live Text, sous-titres en ligne…) sont présentes
//! mais grisées honnêtement, jamais simulées comme fonctionnelles.
//!
//! [`build_menus`] dérive tout d'un [`MenuContext`] : sans média,
//! l'essentiel de Lecture/Vidéo/Audio/Sous-titres est grisé ;
//! coches (plein écran, muet, boucle, panneau latéral, PiP, mini…)
//! et en-têtes dynamiques (vitesse, volume, délais) reflètent l'état.

/// Panneau latéral actuellement affiché (un seul à la fois).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sidebar {
    #[default]
    None,
    Playlist,
    Chapters,
    Video,
    Audio,
    Subtitles,
    Plugins,
}

/// Format d'image choisi (menu Vidéo ▸ Format d'image).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AspectRatio {
    #[default]
    Default,
    R4_3,
    R5_4,
    R16_9,
    R16_10,
    R1_1,
    R3_2,
    R2_21_1,
    R2_35_1,
    R2_39_1,
}

/// Rognage choisi (menu Vidéo ▸ Rognage).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Crop {
    #[default]
    None,
    R4_3,
    R5_4,
    R16_9,
    R16_10,
    R1_1,
    R3_2,
    R2_21_1,
    R2_35_1,
    R2_39_1,
    Custom,
}

/// Rotation choisie (menu Vidéo ▸ Rotation).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Rotation {
    #[default]
    Deg0,
    Deg90,
    Deg180,
    Deg270,
}

/// État minimal dont dérivent coches et grisés des menus.
///
/// Les compteurs (`*_count`) alimentent les sous-menus dynamiques
/// (récents, liste de lecture, chapitres, pistes) : à zéro, le
/// sous-menu contient un unique élément grisé « Aucun… » et les
/// actions associées sont grisées. Les indices `current_*`
/// (base 0) cochent l'élément actif du sous-menu correspondant.
#[derive(Clone, Debug, PartialEq)]
pub struct MenuContext {
    pub has_media: bool,
    pub paused: bool,
    pub fullscreen: bool,
    /// Vitesse de lecture (1.0 = normale, bornes IINA 0.25..=16).
    pub speed: f64,
    /// Volume 0..=130 façon IINA.
    pub volume: f64,
    pub muted: bool,
    pub sidebar: Sidebar,
    /// Mini-lecteur actif.
    pub mini: bool,
    /// Incrustation (Picture in Picture) active.
    pub pip: bool,
    /// Mode musique actif (menu Vidéo).
    pub music_mode: bool,
    pub loop_ab: bool,
    pub loop_file: bool,
    pub loop_playlist: bool,
    pub always_on_top: bool,
    pub lock_aspect: bool,
    pub deinterlace: bool,
    pub delogo: bool,
    pub hide_subtitles: bool,
    pub hide_secondary_subtitles: bool,
    pub aspect: AspectRatio,
    pub crop: Crop,
    pub rotation: Rotation,
    pub flip_horizontal: bool,
    pub flip_vertical: bool,
    /// Délai audio en secondes (0 = aucun).
    pub audio_delay_s: f64,
    /// Délai des sous-titres en secondes (0 = aucun).
    pub subtitle_delay_s: f64,
    pub recent_count: usize,
    pub playlist_count: usize,
    pub chapter_count: usize,
    pub video_track_count: usize,
    pub audio_track_count: usize,
    pub subtitle_track_count: usize,
    pub current_playlist_index: Option<usize>,
    pub current_chapter_index: Option<usize>,
    pub current_video_track: Option<usize>,
    pub current_audio_track: Option<usize>,
    pub current_subtitle_track: Option<usize>,
}

impl Default for MenuContext {
    fn default() -> Self {
        Self {
            has_media: false,
            paused: true,
            fullscreen: false,
            speed: 1.0,
            volume: 100.0,
            muted: false,
            sidebar: Sidebar::None,
            mini: false,
            pip: false,
            music_mode: false,
            loop_ab: false,
            loop_file: false,
            loop_playlist: false,
            always_on_top: false,
            lock_aspect: false,
            deinterlace: false,
            delogo: false,
            hide_subtitles: false,
            hide_secondary_subtitles: false,
            aspect: AspectRatio::default(),
            crop: Crop::default(),
            rotation: Rotation::default(),
            flip_horizontal: false,
            flip_vertical: false,
            audio_delay_s: 0.0,
            subtitle_delay_s: 0.0,
            recent_count: 0,
            playlist_count: 0,
            chapter_count: 0,
            video_track_count: 0,
            audio_track_count: 0,
            subtitle_track_count: 0,
            current_playlist_index: None,
            current_chapter_index: None,
            current_video_track: None,
            current_audio_track: None,
            current_subtitle_track: None,
        }
    }
}

/// Un élément de menu (ou séparateur si `separator`).
///
/// `id` est stable et unique dans tout l'arbre : c'est lui que le
/// code d'action branche, jamais le libellé. `checked` vaut `None`
/// pour une action simple, `Some(bool)` pour un interrupteur ou un
/// choix parmi plusieurs. Un élément à `submenu` non vide s'ouvre
/// en cascade ; son `enabled` suit la disponibilité du contenu.
#[derive(Clone, Debug, PartialEq)]
pub struct MenuItem {
    pub id: String,
    pub label: String,
    pub shortcut: Option<String>,
    pub enabled: bool,
    pub checked: Option<bool>,
    pub submenu: Vec<MenuItem>,
    pub separator: bool,
}

impl MenuItem {
    fn new(id: &str, label: impl Into<String>) -> Self {
        Self {
            id: id.to_string(),
            label: label.into(),
            shortcut: None,
            enabled: true,
            checked: None,
            submenu: Vec::new(),
            separator: false,
        }
    }

    fn separator(id: &str) -> Self {
        Self {
            id: id.to_string(),
            label: String::new(),
            shortcut: None,
            enabled: false,
            checked: None,
            submenu: Vec::new(),
            separator: true,
        }
    }

    fn shortcut(mut self, shortcut: &str) -> Self {
        self.shortcut = Some(shortcut.to_string());
        self
    }

    fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    fn checked(mut self, checked: bool) -> Self {
        self.checked = Some(checked);
        self
    }

    fn submenu(mut self, submenu: Vec<MenuItem>) -> Self {
        self.submenu = submenu;
        self
    }

    /// Recherche récursive par `id` dans cet élément et ses sous-menus.
    pub fn find(&self, id: &str) -> Option<&MenuItem> {
        if self.id == id {
            return Some(self);
        }
        self.submenu.iter().find_map(|item| item.find(id))
    }
}

/// Un menu de premier niveau (Pandia, Fichier, Lecture…).
#[derive(Clone, Debug, PartialEq)]
pub struct Menu {
    pub id: String,
    pub label: String,
    pub items: Vec<MenuItem>,
}

impl Menu {
    fn new(id: &str, label: &str, items: Vec<MenuItem>) -> Self {
        Self {
            id: id.to_string(),
            label: label.to_string(),
            items,
        }
    }

    /// Recherche récursive par `id` dans ce menu.
    pub fn find(&self, id: &str) -> Option<&MenuItem> {
        self.items.iter().find_map(|item| item.find(id))
    }
}

/// Recherche un élément par `id` dans tout l'arbre des menus.
pub fn find_item<'a>(menus: &'a [Menu], id: &str) -> Option<&'a MenuItem> {
    menus.iter().find_map(|menu| menu.find(id))
}

/// Nombre français à virgule, sans zéros inutiles (`1,5`, `0,25`).
fn fr_number(value: f64) -> String {
    let mut text = format!("{value:.2}");
    while text.contains('.') && (text.ends_with('0') || text.ends_with('.')) {
        text.pop();
    }
    text.replace('.', ",")
}

/// Sous-menu dynamique numéroté (pistes, chapitres, éléments…) :
/// libellés génériques en attendant les vrais titres fournis par
/// l'appelant, coche sur l'indice courant, placeholder grisé si vide.
fn numbered(
    id_prefix: &str,
    label_prefix: &str,
    empty_label: &str,
    count: usize,
    current: Option<usize>,
) -> Vec<MenuItem> {
    if count == 0 {
        return vec![MenuItem::new(&format!("{id_prefix}.aucun"), empty_label).enabled(false)];
    }
    (0..count)
        .map(|index| {
            MenuItem::new(
                &format!("{id_prefix}.{}", index + 1),
                format!("{label_prefix} {}", index + 1),
            )
            .checked(current == Some(index))
        })
        .collect()
}

/// Ratios partagés par Format d'image et Rognage, dans l'ordre du cahier.
const RATIOS: [(&str, &str); 9] = [
    ("4_3", "4:3"),
    ("5_4", "5:4"),
    ("16_9", "16:9"),
    ("16_10", "16:10"),
    ("1_1", "1:1"),
    ("3_2", "3:2"),
    ("2_21_1", "2.21:1"),
    ("2_35_1", "2.35:1"),
    ("2_39_1", "2.39:1"),
];

fn aspect_of(slug: &str) -> AspectRatio {
    match slug {
        "4_3" => AspectRatio::R4_3,
        "5_4" => AspectRatio::R5_4,
        "16_9" => AspectRatio::R16_9,
        "16_10" => AspectRatio::R16_10,
        "1_1" => AspectRatio::R1_1,
        "3_2" => AspectRatio::R3_2,
        "2_21_1" => AspectRatio::R2_21_1,
        "2_35_1" => AspectRatio::R2_35_1,
        _ => AspectRatio::R2_39_1,
    }
}

fn crop_of(slug: &str) -> Crop {
    match slug {
        "4_3" => Crop::R4_3,
        "5_4" => Crop::R5_4,
        "16_9" => Crop::R16_9,
        "16_10" => Crop::R16_10,
        "1_1" => Crop::R1_1,
        "3_2" => Crop::R3_2,
        "2_21_1" => Crop::R2_21_1,
        "2_35_1" => Crop::R2_35_1,
        _ => Crop::R2_39_1,
    }
}

/// Construit l'arbre complet des menus, dans l'ordre réel de la
/// barre IINA : Pandia · Fichier · Édition · Lecture · Vidéo ·
/// Audio · Sous-titres · Plugin · Fenêtre · Aide.
pub fn build_menus(ctx: &MenuContext) -> Vec<Menu> {
    let media = ctx.has_media;
    vec![
        menu_pandia(),
        menu_fichier(ctx),
        menu_edition(),
        menu_lecture(ctx, media),
        menu_video(ctx, media),
        menu_audio(ctx, media),
        menu_sous_titres(ctx, media),
        menu_plugin(ctx),
        menu_fenetre(ctx),
        menu_aide(),
    ]
}

fn menu_pandia() -> Menu {
    Menu::new(
        "pandia",
        "Pandia",
        vec![
            MenuItem::new("pandia.a_propos", "À propos de Pandia"),
            MenuItem::new(
                "pandia.mises_a_jour",
                "Rechercher des mises à jour…",
            ),
            MenuItem::separator("pandia.sep.1"),
            MenuItem::new("pandia.preferences", "Préférences…").shortcut("Ctrl+,"),
            MenuItem::separator("pandia.sep.2"),
            // Services est propre à macOS : présent, grisé honnêtement.
            MenuItem::new("pandia.services", "Services")
                .enabled(false)
                .submenu(vec![
                    MenuItem::new("pandia.services.aucun", "Aucun service")
                        .enabled(false),
                ]),
            MenuItem::separator("pandia.sep.3"),
            MenuItem::new("pandia.masquer", "Masquer Pandia"),
            MenuItem::new("pandia.masquer_autres", "Masquer les autres").enabled(false),
            MenuItem::new("pandia.tout_afficher", "Tout afficher").enabled(false),
            MenuItem::separator("pandia.sep.4"),
            MenuItem::new("pandia.quitter", "Quitter Pandia").shortcut("Ctrl+Q"),
        ],
    )
}

fn menu_fichier(ctx: &MenuContext) -> Menu {
    let media = ctx.has_media;
    let mut recents = numbered(
        "fichier.recent",
        "Élément récent",
        "Aucun élément récent",
        ctx.recent_count,
        None,
    );
    // Les récents sont des actions, pas des choix : pas de coche.
    for item in &mut recents {
        item.checked = None;
    }
    recents.push(MenuItem::separator("fichier.recent.sep"));
    recents.push(
        MenuItem::new("fichier.recent.vider", "Vider la liste")
            .enabled(ctx.recent_count > 0),
    );
    Menu::new(
        "fichier",
        "Fichier",
        vec![
            MenuItem::new("fichier.ouvrir", "Ouvrir un fichier…").shortcut("Ctrl+O"),
            MenuItem::new(
                "fichier.ouvrir_nouvelle_fenetre",
                "Ouvrir un fichier dans une nouvelle fenêtre…",
            )
            .shortcut("Maj+Ctrl+O"),
            MenuItem::new("fichier.ouvrir_url", "Ouvrir une URL…"),
            MenuItem::new(
                "fichier.ouvrir_url_nouvelle_fenetre",
                "Ouvrir une adresse dans une nouvelle fenêtre…",
            ),
            MenuItem::new("fichier.recent", "Ouvrir l’élément récent")
                .enabled(ctx.recent_count > 0)
                .submenu(recents),
            MenuItem::separator("fichier.sep.1"),
            MenuItem::new(
                "fichier.historique",
                "Voir l’historique de lecture…",
            )
            .shortcut("Maj+Ctrl+H"),
            MenuItem::separator("fichier.sep.2"),
            MenuItem::new(
                "fichier.afficher_explorateur",
                "Afficher le fichier actuel dans l’Explorateur",
            )
            .enabled(media),
            MenuItem::new(
                "fichier.supprimer",
                "Supprimer le fichier en cours",
            )
            .enabled(media),
            MenuItem::new(
                "fichier.sauvegarder_playlist",
                "Sauvegarder la liste de lecture en cours…",
            )
            .enabled(ctx.playlist_count > 0),
            MenuItem::separator("fichier.sep.3"),
            MenuItem::new("fichier.fermer", "Fermer").shortcut("Ctrl+W"),
        ],
    )
}

/// Édition : standard macOS, hors périmètre Pandia (pas de champ
/// texte à éditer) — documenté et entièrement grisé.
fn menu_edition() -> Menu {
    let item = |id: &str, label: &str| MenuItem::new(id, label).enabled(false);
    Menu::new(
        "edition",
        "Édition",
        vec![
            item("edition.annuler", "Annuler").shortcut("Ctrl+Z"),
            item("edition.retablir", "Rétablir").shortcut("Maj+Ctrl+Z"),
            MenuItem::separator("edition.sep.1"),
            item("edition.couper", "Couper").shortcut("Ctrl+X"),
            item("edition.copier", "Copier").shortcut("Ctrl+C"),
            item("edition.coller", "Coller").shortcut("Ctrl+V"),
            item("edition.supprimer", "Supprimer"),
            item("edition.tout_selectionner", "Tout sélectionner").shortcut("Ctrl+A"),
            MenuItem::separator("edition.sep.2"),
            item("edition.transformations", "Transformations").submenu(vec![
                item("edition.transformations.majuscules", "En majuscules"),
                item("edition.transformations.minuscules", "En minuscules"),
                item("edition.transformations.capitale", "En capitale"),
            ]),
            item("edition.parole", "Parole").submenu(vec![
                item("edition.parole.commencer", "Commencer la lecture"),
                item("edition.parole.arreter", "Arrêter la lecture"),
            ]),
        ],
    )
}

fn menu_lecture(ctx: &MenuContext, media: bool) -> Menu {
    let speed = if ctx.speed.is_finite() && ctx.speed > 0.0 {
        ctx.speed
    } else {
        1.0
    };
    Menu::new(
        "lecture",
        "Lecture",
        vec![
            MenuItem::new(
                "lecture.pause",
                if ctx.paused && media {
                    "Lire"
                } else {
                    "Mettre en pause"
                },
            )
            .shortcut("Espace")
            .enabled(media),
            MenuItem::new(
                "lecture.arreter",
                "Arrêter et effacer les listes de lecture",
            )
            .enabled(media || ctx.playlist_count > 0),
            MenuItem::separator("lecture.sep.1"),
            MenuItem::new("lecture.avancer_5s", "Avancer de 5 s").enabled(media),
            MenuItem::new("lecture.image_suivante", "Image suivante").enabled(media),
            MenuItem::new("lecture.reculer_5s", "Reculer de 5 s").enabled(media),
            MenuItem::new("lecture.image_precedente", "Image précédente").enabled(media),
            MenuItem::new("lecture.debut", "Aller au début").enabled(media),
            MenuItem::new("lecture.aller_a", "Aller à…")
                .shortcut("Ctrl+J")
                .enabled(media),
            MenuItem::separator("lecture.sep.2"),
            MenuItem::new(
                "lecture.vitesse",
                format!("Vitesse : {}×", fr_number(speed)),
            )
            .enabled(false),
            MenuItem::new("lecture.vitesse_x2", "Accélérer 2x")
                .enabled(media && speed < 16.0),
            MenuItem::new("lecture.vitesse_x1_1", "Accélérer de 1.1x")
                .enabled(media && speed < 16.0),
            MenuItem::new("lecture.vitesse_0_5", "Ralentir jusqu’à 0.5x")
                .enabled(media && speed > 0.25),
            MenuItem::new("lecture.vitesse_x0_9", "Ralentir de 0.9x")
                .enabled(media && speed > 0.25),
            MenuItem::new(
                "lecture.vitesse_reinitialiser",
                "Réinitialiser la vitesse",
            )
            .enabled(media && (speed - 1.0).abs() > f64::EPSILON),
            MenuItem::separator("lecture.sep.3"),
            MenuItem::new(
                "lecture.capture",
                "Prendre une capture d’écran",
            )
            .shortcut("Maj+Ctrl+S")
            .enabled(media),
            MenuItem::new(
                "lecture.dossier_captures",
                "Ouvrir le dossier des captures d’écran",
            ),
            MenuItem::separator("lecture.sep.4"),
            MenuItem::new("lecture.boucle_ab", "Boucle A-B")
                .enabled(media)
                .checked(ctx.loop_ab),
            MenuItem::new("lecture.boucle_fichier", "Boucle de fichiers")
                .enabled(media)
                .checked(ctx.loop_file),
            MenuItem::separator("lecture.sep.5"),
            MenuItem::new(
                "lecture.panneau_playlist",
                "Afficher le panneau des listes de lecture",
            )
            .checked(ctx.sidebar == Sidebar::Playlist),
            MenuItem::new(
                "lecture.boucle_playlist",
                "Lire la liste de lecture en boucle",
            )
            .enabled(ctx.playlist_count > 0)
            .checked(ctx.loop_playlist),
            MenuItem::new("lecture.playlist", "Liste de lecture")
                .enabled(ctx.playlist_count > 0)
                .submenu(numbered(
                    "lecture.playlist",
                    "Élément",
                    "Aucun élément",
                    ctx.playlist_count,
                    ctx.current_playlist_index,
                )),
            MenuItem::separator("lecture.sep.6"),
            MenuItem::new("lecture.fichier_suivant", "Fichier suivant")
                .enabled(ctx.playlist_count > 1),
            MenuItem::new("lecture.fichier_precedent", "Fichier précédent")
                .enabled(ctx.playlist_count > 1),
            MenuItem::separator("lecture.sep.7"),
            MenuItem::new(
                "lecture.panneau_chapitres",
                "Afficher le panneau des chapitres",
            )
            .enabled(ctx.chapter_count > 0)
            .checked(ctx.sidebar == Sidebar::Chapters),
            MenuItem::new("lecture.chapitres", "Chapitres")
                .enabled(ctx.chapter_count > 0)
                .submenu(numbered(
                    "lecture.chapitres",
                    "Chapitre",
                    "Aucun chapitre",
                    ctx.chapter_count,
                    ctx.current_chapter_index,
                )),
            MenuItem::separator("lecture.sep.8"),
            MenuItem::new("lecture.chapitre_suivant", "Chapitre suivant")
                .enabled(media && ctx.chapter_count > 0),
            MenuItem::new("lecture.chapitre_precedent", "Chapitre précédent")
                .enabled(media && ctx.chapter_count > 0),
        ],
    )
}

fn menu_video(ctx: &MenuContext, media: bool) -> Menu {
    let mut formats = vec![
        MenuItem::new("video.format.defaut", "Défaut")
            .enabled(media)
            .checked(ctx.aspect == AspectRatio::Default),
    ];
    formats.extend(RATIOS.iter().map(|(slug, label)| {
        MenuItem::new(&format!("video.format.{slug}"), *label)
            .enabled(media)
            .checked(ctx.aspect == aspect_of(slug))
    }));
    let mut rognages = vec![
        MenuItem::new("video.rognage.aucun", "Aucun")
            .enabled(media)
            .checked(ctx.crop == Crop::None),
    ];
    rognages.extend(RATIOS.iter().map(|(slug, label)| {
        MenuItem::new(&format!("video.rognage.{slug}"), *label)
            .enabled(media)
            .checked(ctx.crop == crop_of(slug))
    }));
    rognages.push(
        MenuItem::new("video.rognage.personnalise", "Personnalisé…")
            .enabled(media)
            .checked(ctx.crop == Crop::Custom),
    );
    let rotations = [
        ("0", "0°", Rotation::Deg0),
        ("90", "90°", Rotation::Deg90),
        ("180", "180°", Rotation::Deg180),
        ("270", "270°", Rotation::Deg270),
    ]
    .into_iter()
    .map(|(slug, label, value)| {
        MenuItem::new(&format!("video.rotation.{slug}"), label)
            .enabled(media)
            .checked(ctx.rotation == value)
    })
    .collect();
    Menu::new(
        "video",
        "Vidéo",
        vec![
            MenuItem::new("video.panneau", "Afficher le panneau vidéo")
                .checked(ctx.sidebar == Sidebar::Video),
            MenuItem::separator("video.sep.1"),
            MenuItem::new("video.boucler_pistes", "Boucler les pistes vidéo")
                .enabled(media && ctx.video_track_count > 1),
            MenuItem::new("video.piste", "Piste vidéo")
                .enabled(media && ctx.video_track_count > 0)
                .submenu(numbered(
                    "video.piste",
                    "Piste",
                    "Aucune piste vidéo",
                    ctx.video_track_count,
                    ctx.current_video_track,
                )),
            MenuItem::separator("video.sep.2"),
            MenuItem::new("video.taille_moitie", "Taille moitiée").enabled(media),
            MenuItem::new("video.taille_normale", "Taille normale").enabled(media),
            MenuItem::new("video.taille_double", "Taille double").enabled(media),
            MenuItem::new("video.ajuster_ecran", "Ajuster à l’écran").enabled(media),
            MenuItem::separator("video.sep.3"),
            MenuItem::new("video.taille_augmenter", "Augmenter la taille").enabled(media),
            MenuItem::new("video.taille_diminuer", "Diminuer la taille").enabled(media),
            MenuItem::separator("video.sep.4"),
            MenuItem::new("video.pip", "Activer le mode Incrustation (PiP)")
                .enabled(media)
                .checked(ctx.pip),
            MenuItem::new("video.plein_ecran", "Plein écran")
                .enabled(media)
                .checked(ctx.fullscreen),
            MenuItem::new("video.flotter", "Flotter au-dessus")
                .checked(ctx.always_on_top),
            MenuItem::new(
                "video.verrouiller_aspect",
                "Verrouiller l’aspect de la fenêtre",
            )
            .enabled(media)
            .checked(ctx.lock_aspect),
            // Live Text est propre à macOS : présent, grisé honnêtement.
            MenuItem::new("video.texte_temps_reel", "Texte en temps réel")
                .enabled(false),
            MenuItem::separator("video.sep.5"),
            MenuItem::new("video.mode_musique", "Mode musique")
                .enabled(media)
                .checked(ctx.music_mode),
            MenuItem::separator("video.sep.6"),
            MenuItem::new("video.format", "Format d’image")
                .enabled(media)
                .submenu(formats),
            MenuItem::new("video.rognage", "Rognage")
                .enabled(media)
                .submenu(rognages),
            MenuItem::new("video.rotation", "Rotation")
                .enabled(media)
                .submenu(rotations),
            MenuItem::new("video.pivoter", "Pivoter")
                .enabled(media)
                .submenu(vec![
                    MenuItem::new(
                        "video.pivoter.horizontal",
                        "Horizontalement (miroir)",
                    )
                    .enabled(media)
                    .checked(ctx.flip_horizontal),
                    MenuItem::new("video.pivoter.vertical", "Verticalement")
                        .enabled(media)
                        .checked(ctx.flip_vertical),
                ]),
            MenuItem::new("video.desentrelacer", "Désentrelacer")
                .enabled(media)
                .checked(ctx.deinterlace),
            MenuItem::new("video.delogo", "Delogo")
                .enabled(media)
                .checked(ctx.delogo),
            MenuItem::separator("video.sep.7"),
            MenuItem::new("video.filtres", "Filtres vidéo…")
                .shortcut("Maj+Ctrl+F")
                .enabled(media),
            MenuItem::new(
                "video.filtres_enregistres",
                "Filtres vidéos enregistrés",
            )
            .enabled(false)
            .submenu(vec![
                MenuItem::new(
                    "video.filtres_enregistres.aucun",
                    "Aucun filtre enregistré",
                )
                .enabled(false),
            ]),
        ],
    )
}

fn menu_audio(ctx: &MenuContext, media: bool) -> Menu {
    let volume = if ctx.volume.is_finite() {
        ctx.volume.clamp(0.0, 130.0)
    } else {
        100.0
    };
    let delay = if ctx.audio_delay_s.is_finite() {
        ctx.audio_delay_s
    } else {
        0.0
    };
    Menu::new(
        "audio",
        "Audio",
        vec![
            MenuItem::new("audio.panneau", "Afficher le panneau audio")
                .checked(ctx.sidebar == Sidebar::Audio),
            MenuItem::separator("audio.sep.1"),
            MenuItem::new("audio.boucler_pistes", "Boucler les pistes audio")
                .enabled(media && ctx.audio_track_count > 1),
            MenuItem::new("audio.piste", "Piste audio")
                .enabled(media && ctx.audio_track_count > 0)
                .submenu(numbered(
                    "audio.piste",
                    "Piste",
                    "Aucune piste audio",
                    ctx.audio_track_count,
                    ctx.current_audio_track,
                )),
            MenuItem::new(
                "audio.piste_externe",
                "Ajouter une piste audio externe…",
            )
            .enabled(media),
            MenuItem::separator("audio.sep.2"),
            MenuItem::new(
                "audio.volume",
                format!("Volume : {} %", fr_number(volume)),
            )
            .enabled(false),
            MenuItem::new("audio.volume_plus_5", "Volume +5 %")
                .enabled(media && volume < 130.0),
            MenuItem::new("audio.volume_plus_1", "Volume +1 %")
                .enabled(media && volume < 130.0),
            MenuItem::new("audio.volume_moins_5", "Volume −5 %")
                .enabled(media && volume > 0.0),
            MenuItem::new("audio.volume_moins_1", "Volume −1 %")
                .enabled(media && volume > 0.0),
            MenuItem::new("audio.muet", "Couper le son")
                .enabled(media)
                .checked(ctx.muted),
            MenuItem::separator("audio.sep.3"),
            MenuItem::new(
                "audio.delai",
                format!("Délai audio : {} s", fr_number(delay)),
            )
            .enabled(false),
            MenuItem::new("audio.delai_plus_0_5", "+0.5 s").enabled(media),
            MenuItem::new("audio.delai_plus_0_1", "+0.1 s").enabled(media),
            MenuItem::new("audio.delai_moins_0_5", "−0.5 s").enabled(media),
            MenuItem::new("audio.delai_moins_0_1", "−0.1 s").enabled(media),
            MenuItem::new(
                "audio.delai_reinitialiser",
                "Réinitialiser le délai audio",
            )
            .enabled(media && delay.abs() > f64::EPSILON),
            MenuItem::separator("audio.sep.4"),
            MenuItem::new("audio.peripherique", "Périphérique audio")
                .enabled(false)
                .submenu(vec![
                    MenuItem::new(
                        "audio.peripherique.defaut",
                        "Périphérique par défaut",
                    )
                    .enabled(false)
                    .checked(true),
                ]),
            MenuItem::separator("audio.sep.5"),
            MenuItem::new("audio.filtres", "Filtres audio…")
                .shortcut("Maj+Ctrl+G")
                .enabled(media),
            MenuItem::new(
                "audio.filtres_enregistres",
                "Filtres audio enregistrés",
            )
            .enabled(false)
            .submenu(vec![
                MenuItem::new(
                    "audio.filtres_enregistres.aucun",
                    "Aucun filtre enregistré",
                )
                .enabled(false),
            ]),
        ],
    )
}

fn menu_sous_titres(ctx: &MenuContext, media: bool) -> Menu {
    let has_subtitles = media && ctx.subtitle_track_count > 0;
    let delay = if ctx.subtitle_delay_s.is_finite() {
        ctx.subtitle_delay_s
    } else {
        0.0
    };
    // <Aucune> en tête, comme chez IINA, puis les pistes numérotées.
    let mut pistes = vec![
        MenuItem::new("sous_titres.piste.aucune", "<Aucune>")
            .enabled(media)
            .checked(ctx.current_subtitle_track.is_none()),
    ];
    pistes.extend(numbered(
        "sous_titres.piste",
        "Piste",
        "Aucune piste de sous-titres",
        ctx.subtitle_track_count,
        ctx.current_subtitle_track,
    ));
    if ctx.subtitle_track_count == 0 {
        // Pas de placeholder en double : <Aucune> suffit.
        pistes.truncate(1);
    }
    let mut secondaires = vec![
        MenuItem::new("sous_titres.secondaire.aucune", "<Aucune>")
            .enabled(has_subtitles)
            .checked(true),
    ];
    secondaires.extend(
        (0..ctx.subtitle_track_count).map(|index| {
            MenuItem::new(
                &format!("sous_titres.secondaire.{}", index + 1),
                format!("Piste {}", index + 1),
            )
            .enabled(has_subtitles)
            .checked(false)
        }),
    );
    Menu::new(
        "sous_titres",
        "Sous-titres",
        vec![
            MenuItem::new(
                "sous_titres.panneau",
                "Afficher le panneau des sous-titres",
            )
            .checked(ctx.sidebar == Sidebar::Subtitles),
            MenuItem::separator("sous_titres.sep.1"),
            MenuItem::new("sous_titres.boucler", "Boucler les sous-titres")
                .enabled(media && ctx.subtitle_track_count > 1),
            MenuItem::new("sous_titres.piste", "Sous-titres")
                .enabled(media)
                .submenu(pistes),
            MenuItem::new("sous_titres.masquer", "Masquer les sous-titres")
                .enabled(has_subtitles)
                .checked(ctx.hide_subtitles),
            MenuItem::new(
                "sous_titres.secondaire",
                "Sous-titre secondaire",
            )
            .enabled(has_subtitles)
            .submenu(secondaires),
            MenuItem::new(
                "sous_titres.masquer_secondaire",
                "Masquer les sous-titres secondaires",
            )
            .enabled(has_subtitles)
            .checked(ctx.hide_secondary_subtitles),
            MenuItem::new(
                "sous_titres.ajouter_fichier",
                "Ajouter un fichier de sous-titres…",
            )
            .enabled(media),
            MenuItem::separator("sous_titres.sep.2"),
            // Sous-titres en ligne : hors périmètre par défaut, grisés.
            MenuItem::new(
                "sous_titres.chercher_en_ligne",
                "Chercher des sous-titres en ligne…",
            )
            .enabled(false),
            MenuItem::new(
                "sous_titres.chercher_en_ligne_sur",
                "Chercher des sous-titres en ligne sur",
            )
            .enabled(false)
            .submenu(vec![
                MenuItem::new(
                    "sous_titres.chercher_en_ligne_sur.aucune",
                    "Aucune source",
                )
                .enabled(false),
            ]),
            MenuItem::new(
                "sous_titres.sauvegarder_telecharge",
                "Sauvegarder le sous-titre téléchargé…",
            )
            .enabled(false),
            MenuItem::separator("sous_titres.sep.3"),
            MenuItem::new("sous_titres.encodage", "Encodage")
                .enabled(has_subtitles)
                .submenu(vec![
                    MenuItem::new("sous_titres.encodage.auto", "Auto")
                        .enabled(has_subtitles)
                        .checked(true),
                    MenuItem::new("sous_titres.encodage.utf8", "UTF-8")
                        .enabled(has_subtitles)
                        .checked(false),
                    MenuItem::new(
                        "sous_titres.encodage.windows1252",
                        "Windows-1252",
                    )
                    .enabled(has_subtitles)
                    .checked(false),
                ]),
            MenuItem::separator("sous_titres.sep.4"),
            MenuItem::new("sous_titres.taille_augmenter", "Augmenter la taille")
                .enabled(has_subtitles),
            MenuItem::new("sous_titres.taille_diminuer", "Diminuer la taille")
                .enabled(has_subtitles),
            MenuItem::new(
                "sous_titres.taille_reinitialiser",
                "Réinitialiser la taille",
            )
            .enabled(has_subtitles),
            MenuItem::separator("sous_titres.sep.5"),
            MenuItem::new(
                "sous_titres.delai",
                format!("Délai des sous-titres : {} s", fr_number(delay)),
            )
            .enabled(false),
            MenuItem::new("sous_titres.delai_plus_0_5", "+0.5 s").enabled(has_subtitles),
            MenuItem::new("sous_titres.delai_plus_0_1", "+0.1 s").enabled(has_subtitles),
            MenuItem::new("sous_titres.delai_moins_0_5", "−0.5 s").enabled(has_subtitles),
            MenuItem::new("sous_titres.delai_moins_0_1", "−0.1 s").enabled(has_subtitles),
            MenuItem::new("sous_titres.delai_reinitialiser", "Réinitialiser le délai")
                .enabled(has_subtitles && delay.abs() > f64::EPSILON),
            MenuItem::separator("sous_titres.sep.6"),
            MenuItem::new("sous_titres.police", "Police de caractères…")
                .enabled(has_subtitles),
        ],
    )
}

/// Plugin : dynamique chez IINA, hors périmètre Pandia par défaut —
/// documenté pour complétude, entièrement grisé.
fn menu_plugin(ctx: &MenuContext) -> Menu {
    Menu::new(
        "plugin",
        "Plugin",
        vec![
            MenuItem::new("plugin.gerer", "Gérer les plugins").enabled(false),
            MenuItem::new(
                "plugin.panneau",
                "Afficher/Masquer le panneau des plugins",
            )
            .enabled(false)
            .checked(ctx.sidebar == Sidebar::Plugins),
            MenuItem::separator("plugin.sep.1"),
            MenuItem::new("plugin.outil_developpeur", "Outil développeur")
                .enabled(false)
                .submenu(vec![
                    MenuItem::new(
                        "plugin.outil_developpeur.aucun",
                        "Aucun plugin",
                    )
                    .enabled(false),
                ]),
            MenuItem::new(
                "plugin.recharger",
                "Recharger tous les plugins",
            )
            .enabled(false),
        ],
    )
}

fn menu_fenetre(ctx: &MenuContext) -> Menu {
    Menu::new(
        "fenetre",
        "Fenêtre",
        vec![
            MenuItem::new("fenetre.reduire", "Réduire la fenêtre").shortcut("Ctrl+M"),
            MenuItem::new("fenetre.agrandir", "Réduire/agrandir (Zoom)"),
            MenuItem::new("fenetre.mini", "Mini-lecteur").checked(ctx.mini),
            MenuItem::separator("fenetre.sep.1"),
            MenuItem::new("fenetre.inspecteur", "Inspecteur")
                .shortcut("Ctrl+I")
                .enabled(ctx.has_media),
            MenuItem::new("fenetre.journaux", "Affichage des journaux")
                .shortcut("Ctrl+L"),
            MenuItem::separator("fenetre.sep.2"),
            MenuItem::new(
                "fenetre.premier_plan",
                "Tout ramener au premier plan",
            ),
        ],
    )
}

fn menu_aide() -> Menu {
    Menu::new(
        "aide",
        "Aide",
        vec![
            MenuItem::new("aide.aide", "Aide de Pandia").shortcut("F1"),
            MenuItem::new(
                "aide.diagnostic",
                "Copier les informations de diagnostic",
            ),
            MenuItem::separator("aide.sep.1"),
            MenuItem::new(
                "aide.points_forts",
                "Points forts de cette version",
            ),
            MenuItem::separator("aide.sep.2"),
            MenuItem::new("aide.github", "GitHub"),
            MenuItem::new("aide.site", "Site internet"),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn media_ctx() -> MenuContext {
        MenuContext {
            has_media: true,
            paused: false,
            playlist_count: 3,
            chapter_count: 4,
            video_track_count: 1,
            audio_track_count: 2,
            subtitle_track_count: 2,
            current_audio_track: Some(1),
            current_subtitle_track: Some(0),
            current_chapter_index: Some(2),
            ..MenuContext::default()
        }
    }

    fn item<'a>(menus: &'a [Menu], id: &str) -> &'a MenuItem {
        find_item(menus, id).unwrap_or_else(|| panic!("id introuvable : {id}"))
    }

    fn collect_ids(items: &[MenuItem], ids: &mut Vec<String>) {
        for item in items {
            ids.push(item.id.clone());
            collect_ids(&item.submenu, ids);
        }
    }

    #[test]
    fn familles_dans_l_ordre_iina() {
        let menus = build_menus(&MenuContext::default());
        let labels: Vec<&str> = menus.iter().map(|menu| menu.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "Pandia",
                "Fichier",
                "Édition",
                "Lecture",
                "Vidéo",
                "Audio",
                "Sous-titres",
                "Plugin",
                "Fenêtre",
                "Aide"
            ]
        );
    }

    #[test]
    fn ids_uniques_partout() {
        for ctx in [MenuContext::default(), media_ctx()] {
            let menus = build_menus(&ctx);
            let mut ids: Vec<String> = menus.iter().map(|menu| menu.id.clone()).collect();
            for menu in &menus {
                collect_ids(&menu.items, &mut ids);
            }
            let unique: HashSet<&String> = ids.iter().collect();
            assert_eq!(ids.len(), unique.len(), "ids en double : {ids:?}");
        }
    }

    #[test]
    fn sans_media_lecture_grisee_ouverture_active() {
        let menus = build_menus(&MenuContext::default());
        for id in [
            "lecture.pause",
            "lecture.avancer_5s",
            "lecture.vitesse_x2",
            "lecture.capture",
            "lecture.boucle_ab",
            "video.plein_ecran",
            "video.pip",
            "audio.muet",
            "audio.volume_plus_5",
            "sous_titres.ajouter_fichier",
            "fichier.supprimer",
            "fichier.afficher_explorateur",
        ] {
            assert!(!item(&menus, id).enabled, "{id} devrait être grisé");
        }
        for id in [
            "fichier.ouvrir",
            "fichier.ouvrir_url",
            "fichier.historique",
            "pandia.preferences",
            "pandia.quitter",
            "aide.aide",
        ] {
            assert!(item(&menus, id).enabled, "{id} devrait être actif");
        }
    }

    #[test]
    fn avec_media_actions_actives_et_pause_bascule() {
        let mut ctx = media_ctx();
        let menus = build_menus(&ctx);
        assert_eq!(item(&menus, "lecture.pause").label, "Mettre en pause");
        assert!(item(&menus, "lecture.pause").enabled);
        assert!(item(&menus, "video.plein_ecran").enabled);
        assert!(item(&menus, "audio.muet").enabled);
        ctx.paused = true;
        let menus = build_menus(&ctx);
        assert_eq!(item(&menus, "lecture.pause").label, "Lire");
    }

    #[test]
    fn coches_derivees_du_contexte() {
        let mut ctx = media_ctx();
        ctx.fullscreen = true;
        ctx.muted = true;
        ctx.pip = true;
        ctx.mini = true;
        ctx.loop_ab = true;
        ctx.loop_playlist = true;
        ctx.sidebar = Sidebar::Audio;
        ctx.aspect = AspectRatio::R16_9;
        ctx.rotation = Rotation::Deg90;
        let menus = build_menus(&ctx);
        for id in [
            "video.plein_ecran",
            "audio.muet",
            "video.pip",
            "fenetre.mini",
            "lecture.boucle_ab",
            "lecture.boucle_playlist",
            "audio.panneau",
            "video.format.16_9",
            "video.rotation.90",
            "audio.piste.2",
            "sous_titres.piste.1",
            "lecture.chapitres.3",
        ] {
            assert_eq!(item(&menus, id).checked, Some(true), "{id} coché");
        }
        for id in [
            "lecture.boucle_fichier",
            "video.panneau",
            "video.format.defaut",
            "sous_titres.piste.aucune",
        ] {
            assert_eq!(item(&menus, id).checked, Some(false), "{id} décoché");
        }
        // Une action simple n'a pas de coche.
        assert_eq!(item(&menus, "fichier.ouvrir").checked, None);
    }

    #[test]
    fn entetes_vitesse_volume_et_reinitialisations() {
        let mut ctx = media_ctx();
        let menus = build_menus(&ctx);
        assert_eq!(item(&menus, "lecture.vitesse").label, "Vitesse : 1×");
        assert!(!item(&menus, "lecture.vitesse").enabled);
        assert!(!item(&menus, "lecture.vitesse_reinitialiser").enabled);
        assert_eq!(item(&menus, "audio.volume").label, "Volume : 100 %");
        assert!(!item(&menus, "audio.delai_reinitialiser").enabled);

        ctx.speed = 1.5;
        ctx.volume = 130.0;
        ctx.audio_delay_s = 0.5;
        let menus = build_menus(&ctx);
        assert_eq!(item(&menus, "lecture.vitesse").label, "Vitesse : 1,5×");
        assert!(item(&menus, "lecture.vitesse_reinitialiser").enabled);
        assert_eq!(item(&menus, "audio.volume").label, "Volume : 130 %");
        assert!(!item(&menus, "audio.volume_plus_5").enabled);
        assert!(item(&menus, "audio.volume_moins_5").enabled);
        assert_eq!(item(&menus, "audio.delai").label, "Délai audio : 0,5 s");
        assert!(item(&menus, "audio.delai_reinitialiser").enabled);
    }

    #[test]
    fn sous_menus_dynamiques_selon_compteurs() {
        let menus = build_menus(&media_ctx());
        assert_eq!(item(&menus, "lecture.chapitres").submenu.len(), 4);
        assert_eq!(item(&menus, "lecture.playlist").submenu.len(), 3);
        // <Aucune> + 2 pistes.
        assert_eq!(item(&menus, "sous_titres.piste").submenu.len(), 3);
        assert!(item(&menus, "lecture.chapitre_suivant").enabled);
        assert!(item(&menus, "lecture.fichier_suivant").enabled);

        let menus = build_menus(&MenuContext::default());
        assert!(!item(&menus, "lecture.chapitres").enabled);
        assert_eq!(item(&menus, "lecture.chapitres").submenu.len(), 1);
        assert!(!item(&menus, "lecture.chapitres.aucun").enabled);
        assert!(!item(&menus, "lecture.fichier_suivant").enabled);
        assert!(!item(&menus, "fichier.recent").enabled);
        assert!(!item(&menus, "fichier.recent.vider").enabled);
    }

    #[test]
    fn edition_et_plugin_grises_honnetement() {
        let menus = build_menus(&media_ctx());
        for menu_id in ["edition", "plugin"] {
            let menu = menus.iter().find(|menu| menu.id == menu_id).unwrap();
            fn assert_disabled(items: &[MenuItem]) {
                for item in items {
                    assert!(!item.enabled, "{} devrait être grisé", item.id);
                    assert_disabled(&item.submenu);
                }
            }
            assert_disabled(&menu.items);
        }
        // Hors périmètre aussi : sous-titres en ligne, Live Text.
        assert!(!item(&menus, "sous_titres.chercher_en_ligne").enabled);
        assert!(!item(&menus, "video.texte_temps_reel").enabled);
    }

    #[test]
    fn raccourcis_affiches_et_separateurs() {
        let menus = build_menus(&media_ctx());
        assert_eq!(
            item(&menus, "fichier.ouvrir").shortcut.as_deref(),
            Some("Ctrl+O")
        );
        assert_eq!(
            item(&menus, "pandia.preferences").shortcut.as_deref(),
            Some("Ctrl+,")
        );
        assert_eq!(
            item(&menus, "lecture.aller_a").shortcut.as_deref(),
            Some("Ctrl+J")
        );
        fn assert_separators(items: &[MenuItem]) {
            for item in items {
                if item.separator {
                    assert!(item.label.is_empty());
                    assert!(!item.enabled);
                    assert!(item.submenu.is_empty());
                }
                assert_separators(&item.submenu);
            }
        }
        for menu in &menus {
            assert_separators(&menu.items);
        }
    }
}
