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
//! Le classement branchée / dynamique / grisée de chaque id vit
//! dans le registre `actions::classify_menu_id` (« zéro action de
//! menu morte ») : toute feuille activable y est branchée ou
//! dynamique validée, toute feuille grisée y a une raison.
//!
//! [`build_menus`] dérive tout d'un [`MenuContext`] : sans média,
//! l'essentiel de Lecture/Vidéo/Audio/Sous-titres est grisé ;
//! coches (plein écran, muet, boucle, panneau latéral, PiP, mini…)
//! Les sous-menus dynamiques affichent les libellés réels injectés
//! dans le contexte (titres de pistes/chapitres, noms de fichiers
//! récents/playlist) ; le libellé générique numéroté n'est qu'un
//! repli quand le titre est absent ou vide après nettoyage.
//! et en-têtes dynamiques (vitesse, volume, délais) reflètent l'état.

use crate::audio_devices::{AudioDevice, AudioDeviceSelection};
use crate::saved_filters::{is_current, FilterKind, SavedFilter};

/// Panneau latéral actuellement affiché (un seul à la fois).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sidebar {
    #[default]
    None,
    Playlist,
    Chapters,
    History,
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

/// Encodage des sous-titres choisi (menu Sous-titres ▸ Encodage).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SubtitleEncoding {
    #[default]
    Auto,
    Utf8,
    Windows1252,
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
    /// Deux sidebars simultanées façon IINA : emplacement
    /// Playlist/Chapitres et emplacement famille Réglages,
    /// coches indépendantes (les deux peuvent être cochées
    /// en même temps, chacune son onglet).
    pub playlist_sidebar: Option<Sidebar>,
    pub settings_sidebar: Option<Sidebar>,
    /// Mini-lecteur actif.
    pub mini: bool,
    /// Incrustation (Picture in Picture) active.
    pub pip: bool,
    /// Mode musique actif (menu Vidéo).
    pub music_mode: bool,
    /// Audio seul (pochette comprise) : les actions de
    /// géométrie vidéo n'ont pas de film à viser.
    pub audio_only: bool,
    /// « Ajuster la fenêtre à la vidéo » réellement
    /// possible (layout::fit_available côté appelant :
    /// vidéo connue, hors musique/mini/plein écran).
    pub fit_window_available: bool,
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
    /// Libellés réels des sous-menus dynamiques, alignés par index
    /// sur les compteurs ci-dessus (qui restent l'autorité pour les
    /// ids et les bornes d'actions). `None`, absent, vide ou blanc
    /// = repli générique numéroté. Tout libellé est nettoyé et borné
    /// par [`clean_menu_label`] au moment de construire les menus,
    /// quoi qu'ait fourni l'appelant (libmpv, historique, playlist).
    pub recent_labels: Vec<Option<String>>,
    pub playlist_labels: Vec<Option<String>>,
    /// Entrées playlist absentes grisées façon IINA,
    /// alignées sur `playlist_labels` : grisées dans le
    /// sous-menu Liste de lecture, mention
    /// « introuvable », jamais activables.
    pub playlist_missing: Vec<bool>,
    pub chapter_labels: Vec<Option<String>>,
    pub video_track_labels: Vec<Option<String>>,
    pub audio_track_labels: Vec<Option<String>>,
    pub subtitle_track_labels: Vec<Option<String>>,
    pub current_playlist_index: Option<usize>,
    pub current_chapter_index: Option<usize>,
    pub current_video_track: Option<usize>,
    pub current_audio_track: Option<usize>,
    pub current_subtitle_track: Option<usize>,
    pub current_secondary_subtitle_track: Option<usize>,
    pub subtitle_encoding: SubtitleEncoding,
    /// Périphériques de sortie réels (libmpv
    /// `audio-device-list`, `auto` déjà écarté : il est
    /// représenté par « Par défaut (automatique) ») et
    /// sélection courante déduite de `audio-device`.
    /// Liste vide = aucun périphérique détecté : le menu
    /// garde « Par défaut » activable et un placeholder
    /// grisé honnête.
    pub audio_devices: Vec<AudioDevice>,
    pub audio_device_selection: AudioDeviceSelection,
    /// Fichier en cours éligible à la corbeille (local,
    /// existant, pas un flux) : calculé par l'appelant via
    /// `trash::eligibility`, revérifié au clic et à la
    /// confirmation. Faux = entrée grisée, jamais un clic
    /// qui découvre l'impossibilité après coup.
    pub can_delete_current_file: bool,
    /// Filtres enregistrés (saved_filters.rs) et chaînes
    /// `vf`/`af` courantes relues de libmpv (média en cours
    /// seulement, sinon `None` : aucune coche, rien à
    /// enregistrer). La coche d'un filtre enregistré exige
    /// l'égalité exacte des chaînes. `libmpv_available`
    /// faux = appliquer/enregistrer grisés honnêtement,
    /// supprimer reste possible (magasin local).
    pub saved_video_filters: Vec<SavedFilter>,
    pub saved_audio_filters: Vec<SavedFilter>,
    pub current_vf_chain: Option<String>,
    pub current_af_chain: Option<String>,
    pub libmpv_available: bool,
    /// Fenêtre Inspecteur séparée ouverte (coche Fenêtre >
    /// Inspecteur, bascule Ctrl+I, état vide sans média).
    pub inspector_open: bool,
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
            playlist_sidebar: None,
            settings_sidebar: None,
            mini: false,
            pip: false,
            music_mode: false,
            audio_only: false,
            fit_window_available: false,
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
            recent_labels: Vec::new(),
            playlist_labels: Vec::new(),
            playlist_missing: Vec::new(),
            chapter_labels: Vec::new(),
            video_track_labels: Vec::new(),
            audio_track_labels: Vec::new(),
            subtitle_track_labels: Vec::new(),
            current_playlist_index: None,
            current_chapter_index: None,
            current_video_track: None,
            current_audio_track: None,
            current_subtitle_track: None,
            current_secondary_subtitle_track: None,
            subtitle_encoding: SubtitleEncoding::default(),
            audio_devices: Vec::new(),
            audio_device_selection: AudioDeviceSelection::default(),
            can_delete_current_file: false,
            saved_video_filters: Vec::new(),
            saved_audio_filters: Vec::new(),
            current_vf_chain: None,
            current_af_chain: None,
            libmpv_available: false,
            inspector_open: false,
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
    /// Identité stable à travers les reconstructions du
    /// menu, quand l'`id` de dispatch est positionnel
    /// (périphériques audio : `audio.peripherique.N` change
    /// de cible quand la liste bouge, la clé est le nom
    /// libmpv du périphérique). Sert à restaurer la
    /// sélection sur le même élément après un
    /// rafraîchissement menu ouvert ; jamais affichée.
    pub stable_key: Option<String>,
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
            stable_key: None,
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
            stable_key: None,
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
pub fn fr_number(value: f64) -> String {
    let mut text = format!("{value:.2}");
    while text.contains('.') && (text.ends_with('0') || text.ends_with('.')) {
        text.pop();
    }
    text.replace('.', ",")
}

/// Longueur maximale d'un libellé dynamique, en caractères
/// (suffixe de désambiguïsation des doublons compris).
pub const MAX_MENU_LABEL_CHARS: usize = 80;

/// Nettoie un libellé venu de l'extérieur (métadonnées libmpv,
/// historique, nom de fichier) pour l'affichage en menu : les
/// caractères de contrôle, sauts de ligne et marques de direction
/// Unicode (qui pourraient inverser visuellement le texte) sont
/// remplacés par des espaces, les blancs sont réduits, puis le
/// résultat est borné à [`MAX_MENU_LABEL_CHARS`] caractères avec
/// une ellipse. `None` si rien d'affichable ne reste : l'appelant
/// retombe alors sur le libellé générique numéroté.
pub fn clean_menu_label(raw: &str) -> Option<String> {
    let mut out = String::with_capacity(raw.len().min(256));
    let mut pending_space = false;
    for c in raw.chars() {
        let invisible = c.is_control()
            || matches!(
                c,
                '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}'
                    | '\u{2066}'..='\u{2069}' | '\u{feff}'
            );
        if invisible || c.is_whitespace() {
            pending_space = !out.is_empty();
        } else {
            if pending_space {
                out.push(' ');
                pending_space = false;
            }
            out.push(c);
        }
    }
    if out.is_empty() {
        return None;
    }
    Some(truncate_label(&out, MAX_MENU_LABEL_CHARS))
}

/// Tronque à `max` caractères maximum, ellipse comprise.
fn truncate_label(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let keep = max.saturating_sub(1);
    let mut out: String = text.chars().take(keep).collect();
    while out.ends_with(' ') {
        out.pop();
    }
    out.push('…');
    out
}

/// Table des langues des pistes : (codes, nom français).
///
/// Codes ISO 639-1 (2 lettres) puis ISO 639-2/3 (3 lettres,
/// forme terminologique), plus les variantes bibliographiques
/// ISO 639-2/B encore présentes dans les fichiers (`fre`, `ger`,
/// `chi`…) et quelques anciens codes (`iw`, `in`, `ji`, `sh`,
/// `scc`, `scr`). Le premier code est la forme canonique, celle
/// qui sert à reconnaître les variantes régionales ci-dessous.
/// `mul`/`mis` sont les codes spéciaux ISO « langues multiples »
/// et « autre langue » ; `und`/`zxx` valent absence (voir
/// [`language_label`]).
const LANGUAGES: &[(&[&str], &str)] = &[
    (&["af", "afr"], "Afrikaans"),
    (&["sq", "sqi", "alb"], "Albanais"),
    (&["de", "deu", "ger"], "Allemand"),
    (&["am", "amh"], "Amharique"),
    (&["en", "eng"], "Anglais"),
    (&["ar", "ara"], "Arabe"),
    (&["hy", "hye", "arm"], "Arménien"),
    (&["ast"], "Asturien"),
    (&["az", "aze"], "Azerbaïdjanais"),
    (&["ba", "bak"], "Bachkir"),
    (&["bm", "bam"], "Bambara"),
    (&["eu", "eus", "baq"], "Basque"),
    (&["bn", "ben"], "Bengali"),
    (&["be", "bel"], "Biélorusse"),
    (&["my", "mya", "bur"], "Birman"),
    (&["bs", "bos"], "Bosnien"),
    (&["br", "bre"], "Breton"),
    (&["bg", "bul"], "Bulgare"),
    (&["yue"], "Cantonais"),
    (&["ca", "cat"], "Catalan"),
    (&["ceb"], "Cebuano"),
    (&["zh", "zho", "chi"], "Chinois"),
    (&["si", "sin"], "Cingalais"),
    (&["ko", "kor"], "Coréen"),
    (&["co", "cos"], "Corse"),
    (&["hr", "hrv"], "Croate"),
    (&["ht", "hat"], "Créole haïtien"),
    (&["da", "dan"], "Danois"),
    (&["es", "spa"], "Espagnol"),
    (&["eo", "epo"], "Espéranto"),
    (&["et", "est"], "Estonien"),
    (&["ee", "ewe"], "Éwé"),
    (&["fo", "fao"], "Féroïen"),
    (&["fj", "fij"], "Fidjien"),
    (&["fi", "fin"], "Finnois"),
    (&["fr", "fra", "fre"], "Français"),
    (&["fy", "fry"], "Frison occidental"),
    (&["gd", "gla"], "Gaélique écossais"),
    (&["gl", "glg"], "Galicien"),
    (&["cy", "cym", "wel"], "Gallois"),
    (&["ka", "kat", "geo"], "Géorgien"),
    (&["gu", "guj"], "Goudjarati"),
    (&["el", "ell", "gre"], "Grec"),
    (&["kl", "kal"], "Groenlandais"),
    (&["gn", "grn"], "Guarani"),
    (&["ha", "hau"], "Haoussa"),
    (&["haw"], "Hawaïen"),
    (&["he", "heb", "iw"], "Hébreu"),
    (&["hi", "hin"], "Hindi"),
    (&["hmn"], "Hmong"),
    (&["hu", "hun"], "Hongrois"),
    (&["ig", "ibo"], "Igbo"),
    (&["id", "ind", "in"], "Indonésien"),
    (&["iu", "iku"], "Inuktitut"),
    (&["ga", "gle"], "Irlandais"),
    (&["is", "isl", "ice"], "Islandais"),
    (&["it", "ita"], "Italien"),
    (&["ja", "jpn"], "Japonais"),
    (&["jv", "jav"], "Javanais"),
    (&["kn", "kan"], "Kannada"),
    (&["kk", "kaz"], "Kazakh"),
    (&["km", "khm"], "Khmer"),
    (&["rw", "kin"], "Kinyarwanda"),
    (&["ky", "kir"], "Kirghiz"),
    (&["tlh"], "Klingon"),
    (&["ku", "kur"], "Kurde"),
    (&["lo", "lao"], "Lao"),
    (&["la", "lat"], "Latin"),
    (&["lv", "lav"], "Letton"),
    (&["ln", "lin"], "Lingala"),
    (&["lt", "lit"], "Lituanien"),
    (&["lg", "lug"], "Louganda"),
    (&["lb", "ltz"], "Luxembourgeois"),
    (&["mk", "mkd", "mac"], "Macédonien"),
    (&["ms", "msa", "may"], "Malais"),
    (&["ml", "mal"], "Malayalam"),
    (&["mg", "mlg"], "Malgache"),
    (&["mt", "mlt"], "Maltais"),
    (&["cmn"], "Mandarin"),
    (&["mi", "mri", "mao"], "Maori"),
    (&["mr", "mar"], "Marathi"),
    (&["mn", "mon"], "Mongol"),
    (&["nl", "nld", "dut"], "Néerlandais"),
    (&["ne", "nep"], "Népalais"),
    (&["no", "nor"], "Norvégien"),
    (&["nb", "nob"], "Norvégien (bokmål)"),
    (&["nn", "nno"], "Norvégien (nynorsk)"),
    (&["oc", "oci"], "Occitan"),
    (&["or", "ori"], "Oriya"),
    (&["om", "orm"], "Oromo"),
    (&["os", "oss"], "Ossète"),
    (&["ug", "uig"], "Ouïghour"),
    (&["ur", "urd"], "Ourdou"),
    (&["uz", "uzb"], "Ouzbek"),
    (&["ps", "pus"], "Pachto"),
    (&["pa", "pan"], "Pendjabi"),
    (&["fa", "fas", "per"], "Persan"),
    (&["fil"], "Philippin"),
    (&["pl", "pol"], "Polonais"),
    (&["pt", "por"], "Portugais"),
    (&["qu", "que"], "Quechua"),
    (&["ro", "ron", "rum"], "Roumain"),
    (&["ru", "rus"], "Russe"),
    (&["sah"], "Sakha"),
    (&["sm", "smo"], "Samoan"),
    (&["sc", "srd"], "Sarde"),
    (&["sr", "srp", "scc"], "Serbe"),
    (&["sh", "scr"], "Serbo-croate"),
    (&["sn", "sna"], "Shona"),
    (&["sk", "slk", "slo"], "Slovaque"),
    (&["sl", "slv"], "Slovène"),
    (&["so", "som"], "Somalien"),
    (&["st", "sot"], "Sotho"),
    (&["sv", "swe"], "Suédois"),
    (&["su", "sun"], "Sundanais"),
    (&["sw", "swa"], "Swahili"),
    (&["tg", "tgk"], "Tadjik"),
    (&["tl", "tgl"], "Tagalog"),
    (&["ty", "tah"], "Tahitien"),
    (&["ta", "tam"], "Tamoul"),
    (&["tt", "tat"], "Tatar"),
    (&["cs", "ces", "cze"], "Tchèque"),
    (&["ce", "che"], "Tchétchène"),
    (&["te", "tel"], "Télougou"),
    (&["th", "tha"], "Thaï"),
    (&["bo", "bod", "tib"], "Tibétain"),
    (&["ti", "tir"], "Tigrigna"),
    (&["to", "ton"], "Tongan"),
    (&["ts", "tso"], "Tsonga"),
    (&["tn", "tsn"], "Tswana"),
    (&["tr", "tur"], "Turc"),
    (&["tk", "tuk"], "Turkmène"),
    (&["uk", "ukr"], "Ukrainien"),
    (&["ve", "ven"], "Venda"),
    (&["vi", "vie"], "Vietnamien"),
    (&["wo", "wol"], "Wolof"),
    (&["xh", "xho"], "Xhosa"),
    (&["yi", "yid", "ji"], "Yiddish"),
    (&["yo", "yor"], "Yoruba"),
    (&["zu", "zul"], "Zoulou"),
    (&["mul"], "Langues multiples"),
    (&["mis"], "Autre langue"),
];

/// Variantes régionales ou d'écriture dont la distinction compte
/// pour choisir une piste (doublage/sous-titres), sous la forme
/// « code canonique-suffixe » en minuscules. Un suffixe absent de
/// cette table retombe sur le nom de la langue de base.
const LANGUAGE_VARIANTS: &[(&str, &str)] = &[
    ("de-at", "Allemand (Autriche)"),
    ("de-ch", "Allemand (Suisse)"),
    ("de-de", "Allemand (Allemagne)"),
    ("en-au", "Anglais (Australie)"),
    ("en-ca", "Anglais (Canada)"),
    ("en-gb", "Anglais (Royaume-Uni)"),
    ("en-us", "Anglais (États-Unis)"),
    ("es-419", "Espagnol (Amérique latine)"),
    ("es-es", "Espagnol (Espagne)"),
    ("es-mx", "Espagnol (Mexique)"),
    ("fr-be", "Français (Belgique)"),
    ("fr-ca", "Français (Canada)"),
    ("fr-ch", "Français (Suisse)"),
    ("fr-fr", "Français (France)"),
    ("pt-br", "Portugais (Brésil)"),
    ("pt-pt", "Portugais (Portugal)"),
    ("sr-cyrl", "Serbe (cyrillique)"),
    ("sr-latn", "Serbe (latin)"),
    ("zh-cn", "Chinois simplifié"),
    ("zh-hans", "Chinois simplifié"),
    ("zh-hant", "Chinois traditionnel"),
    ("zh-hk", "Chinois traditionnel"),
    ("zh-tw", "Chinois traditionnel"),
];

/// Nom de langue français pour un code de piste libmpv.
///
/// Insensible à la casse ; les suffixes régionaux ou d'écriture
/// (`fr-FR`, `pt-BR`, `zh-Hans`, séparateur `-` ou `_`) donnent la
/// variante connue de [`LANGUAGE_VARIANTS`] quand elle existe,
/// sinon la langue de base. Un modificateur `@…` ou `.…`
/// (`sr@latin`, `fr.UTF-8`) est ignoré pour la reconnaissance.
/// Code inconnu rendu tel quel, nettoyé (repli honnête : jamais
/// de nom inventé). `und` (indéterminée), `zxx` (aucun contenu
/// linguistique) et vide valent absence.
fn language_label(raw: &str) -> Option<String> {
    let cleaned = clean_menu_label(raw)?;
    let tag = cleaned.to_ascii_lowercase().replace('_', "-");
    let tag = tag.split(['@', '.']).next().unwrap_or(&tag);
    let mut subtags = tag.split('-');
    let primary = subtags.next().unwrap_or("");
    if matches!(primary, "und" | "zxx") {
        return None;
    }
    let Some((codes, name)) = LANGUAGES
        .iter()
        .find(|(codes, _)| codes.contains(&primary))
    else {
        return Some(cleaned);
    };
    if let Some(suffix) = subtags.next() {
        let variant = format!("{}-{suffix}", codes[0]);
        if let Some((_, variant_name)) = LANGUAGE_VARIANTS
            .iter()
            .find(|(key, _)| *key == variant)
        {
            return Some(variant_name.to_string());
        }
    }
    Some(name.to_string())
}

/// Libellé d'une piste (vidéo/audio/sous-titres, secondaire
/// comprise) depuis les champs libmpv `lang` et `title` :
/// « Langue — Titre » si les deux existent et diffèrent, sinon
/// celui qui existe, sinon `None` (repli générique).
pub fn track_menu_label(lang: Option<&str>, title: Option<&str>) -> Option<String> {
    let lang = lang.and_then(language_label);
    let title = title.and_then(clean_menu_label);
    match (lang, title) {
        (Some(lang), Some(title)) => {
            if title.eq_ignore_ascii_case(&lang) {
                Some(lang)
            } else {
                clean_menu_label(&format!("{lang} — {title}"))
            }
        }
        (Some(lang), None) => Some(lang),
        (None, title) => title,
    }
}

/// Nom de fichier propre depuis un chemin local ou une URL :
/// dernier composant (séparateurs `/` et `\\`), requête/fragment
/// d'URL retirés, extension média retirée, `.`/`_` du nom
/// remplacés par des espaces. `None` si rien d'affichable.
pub fn file_menu_label(path: &str) -> Option<String> {
    let without_query = path
        .split(['?', '#'])
        .next()
        .unwrap_or(path)
        .trim_end_matches(['/', '\\']);
    let name = without_query
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(without_query);
    // Seule une extension média/sous-titres connue est retirée :
    // « Film.2024 » garde son année, « Film.mkv » devient « Film ».
    const EXTENSIONS: [&str; 24] = [
        "mkv", "mp4", "m4v", "avi", "mov", "webm", "mpg", "mpeg", "ts", "m2ts",
        "wmv", "flv", "mp3", "flac", "ogg", "oga", "m4a", "wav", "opus", "aac",
        "srt", "ass", "ssa", "vtt",
    ];
    let stem = match name.rsplit_once('.') {
        Some((stem, ext))
            if !stem.is_empty() && EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()) =>
        {
            stem
        }
        _ => name,
    };
    clean_menu_label(&stem.replace(['.', '_'], " "))
}

/// Libellé d'un média récent ou d'un élément de playlist : le
/// titre réel s'il existe et n'est pas simplement le nom de
/// fichier brut, sinon le nom de fichier propre dérivé du
/// chemin, sinon le titre nettoyé, sinon `None`.
pub fn media_menu_label(path: &str, title: Option<&str>) -> Option<String> {
    let file_name = path
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(path);
    if let Some(title) = title.and_then(clean_menu_label) {
        if title != file_name {
            return Some(title);
        }
    }
    file_menu_label(path).or_else(|| title.and_then(clean_menu_label))
}

/// Sous-menu dynamique (pistes, chapitres, éléments…) : libellé
/// réel injecté quand il existe, repli générique numéroté sinon,
/// coche sur l'indice courant, placeholder grisé si vide. Les
/// libellés identiques au sein du sous-menu sont distingués par
/// un suffixe « (1) », « (2) »… pour rester différenciables.
fn numbered(
    id_prefix: &str,
    label_prefix: &str,
    empty_label: &str,
    count: usize,
    current: Option<usize>,
    labels: &[Option<String>],
) -> Vec<MenuItem> {
    numbered_disabled(
        id_prefix, label_prefix, empty_label, count,
        current, labels, &[])
}

/// Même sous-menu numéroté, avec entrées grisées
/// (absentes de la playlist) : libellé suffixé
/// « (introuvable) », jamais activable, coche du
/// courant conservée si c'est lui qui a disparu.
fn numbered_disabled(
    id_prefix: &str,
    label_prefix: &str,
    empty_label: &str,
    count: usize,
    current: Option<usize>,
    labels: &[Option<String>],
    disabled: &[bool],
) -> Vec<MenuItem> {
    if count == 0 {
        return vec![MenuItem::new(&format!("{id_prefix}.aucun"), empty_label).enabled(false)];
    }
    let bases: Vec<String> = (0..count)
        .map(|index| {
            labels
                .get(index)
                .and_then(|label| label.as_deref())
                .and_then(clean_menu_label)
                .unwrap_or_else(|| format!("{label_prefix} {}", index + 1))
        })
        .collect();
    let mut seen: Vec<(String, usize)> = Vec::new();
    bases
        .iter()
        .enumerate()
        .map(|(index, base)| {
            let key = base.to_lowercase();
            let total = bases.iter().filter(|b| b.to_lowercase() == key).count();
            let label = if total > 1 {
                let occurrence = seen
                    .iter_mut()
                    .find(|(k, _)| *k == key)
                    .map(|(_, n)| {
                        *n += 1;
                        *n
                    })
                    .unwrap_or_else(|| {
                        seen.push((key, 1));
                        1
                    });
                let suffix = format!(" ({occurrence})");
                let keep = MAX_MENU_LABEL_CHARS.saturating_sub(suffix.chars().count());
                format!("{}{suffix}", truncate_label(base, keep))
            } else {
                base.clone()
            };
            let absent = disabled.get(index).copied().unwrap_or(false);
            let label = if absent {
                format!("{label} (introuvable)")
            } else {
                label
            };
            MenuItem::new(&format!("{id_prefix}.{}", index + 1), label)
                .enabled(!absent)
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
            // Mise à jour locale façon IINA : choix d'un paquet
            // local vérifié (aucun canal réseau inventé).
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
        &ctx.recent_labels,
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
            // Corbeille façon IINA : confirmation nommant le
            // fichier, déplacement récupérable, jamais de
            // suppression définitive. Activé seulement si le
            // fichier en cours est local et existant
            // (trash::eligibility, revérifié au clic).
            MenuItem::new(
                "fichier.supprimer",
                "Supprimer le fichier en cours…",
            )
            .enabled(ctx.can_delete_current_file),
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

/// Édition : standard macOS. Coller est réel façon IINA
/// (fichiers/chemins/adresse du presse-papiers ouverts
/// comme un dépôt, clipboard.rs) ; le reste suppose un
/// champ texte focalisé et reste grisé honnêtement —
/// dans un champ, Ctrl+C/X/V/A gardent leur sens texte
/// natif, hors menu.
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
            MenuItem::new("edition.coller", "Coller").shortcut("Ctrl+V"),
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
            MenuItem::new("lecture.afficher_heure", "Afficher l'heure")
                .shortcut("O")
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
            .checked(ctx.playlist_sidebar == Some(Sidebar::Playlist)),
            MenuItem::new(
                "lecture.boucle_playlist",
                "Lire la liste de lecture en boucle",
            )
            .enabled(ctx.playlist_count > 0)
            .checked(ctx.loop_playlist),
            MenuItem::new("lecture.playlist", "Liste de lecture")
                .enabled(ctx.playlist_count > 0)
                .submenu(numbered_disabled(
                    "lecture.playlist",
                    "Élément",
                    "Aucun élément",
                    ctx.playlist_count,
                    ctx.current_playlist_index,
                    &ctx.playlist_labels,
                    &ctx.playlist_missing,
                )),
            MenuItem::separator("lecture.sep.6"),
            MenuItem::new("lecture.fichier_suivant", "Fichier suivant")
                .shortcut("Maj+Droite")
                .enabled(ctx.playlist_count > 1),
            MenuItem::new("lecture.fichier_precedent", "Fichier précédent")
                .shortcut("Maj+Gauche")
                .enabled(ctx.playlist_count > 1),
            MenuItem::separator("lecture.sep.7"),
            MenuItem::new(
                "lecture.panneau_chapitres",
                "Afficher le panneau des chapitres",
            )
            .enabled(ctx.chapter_count > 0)
            .checked(ctx.playlist_sidebar == Some(Sidebar::Chapters)),
            MenuItem::new("lecture.chapitres", "Chapitres")
                .enabled(ctx.chapter_count > 0)
                .submenu(numbered(
                    "lecture.chapitres",
                    "Chapitre",
                    "Aucun chapitre",
                    ctx.chapter_count,
                    ctx.current_chapter_index,
                    &ctx.chapter_labels,
                )),
            // Sidebar historique (panneau 3) : même liste
            // groupée/recherchable que la fenêtre séparée
            // Maj+Ctrl+H, en panneau latéral pendant le
            // film comme à l'accueil, sélection clavier
            // comprise. Sans média exigé, comme la fenêtre.
            MenuItem::new(
                "lecture.panneau_historique",
                "Afficher le panneau de l’historique",
            )
            .checked(ctx.settings_sidebar == Some(Sidebar::History)),
            MenuItem::separator("lecture.sep.8"),
            MenuItem::new("lecture.chapitre_suivant", "Chapitre suivant")
                .shortcut("PageDown")
                .enabled(media && ctx.chapter_count > 0),
            MenuItem::new("lecture.chapitre_precedent", "Chapitre précédent")
                .shortcut("PageUp")
                .enabled(media && ctx.chapter_count > 0),
        ],
    )
}

/// Sous-menu « Filtres … enregistrés » (saved_filters.rs) :
/// filtres enregistrés cochés si la chaîne courante leur est
/// exactement égale, séparateur, « Enregistrer les filtres
/// actuels… » (média + libmpv + chaîne non vide seulement),
/// et sous-cascade « Supprimer un filtre enregistré » si la
/// liste n'est pas vide. Liste vide = placeholder grisé
/// honnête. Appliquer exige média + libmpv ; supprimer est
/// un geste local, possible même à l'accueil. Les ids sont
/// positionnels (`.N`, bornés par le registre actions.rs),
/// la clé stable suit le nom du filtre si la liste bouge
/// menu ouvert.
fn saved_filters_submenu(
    ctx: &MenuContext,
    media: bool,
    kind: FilterKind,
) -> Vec<MenuItem> {
    let (prefix, filters, current) = match kind {
        FilterKind::Video => (
            "video.filtres_enregistres",
            &ctx.saved_video_filters,
            ctx.current_vf_chain.as_deref(),
        ),
        FilterKind::Audio => (
            "audio.filtres_enregistres",
            &ctx.saved_audio_filters,
            ctx.current_af_chain.as_deref(),
        ),
    };
    let can_apply = media && ctx.libmpv_available;
    let mut items: Vec<MenuItem> = Vec::new();
    if filters.is_empty() {
        items.push(
            MenuItem::new(&format!("{prefix}.aucun"), "Aucun filtre enregistré")
                .enabled(false),
        );
    } else {
        for (index, filter) in filters.iter().enumerate() {
            let label = clean_menu_label(&filter.name)
                .unwrap_or_else(|| format!("Filtre {}", index + 1));
            let mut item = MenuItem::new(&format!("{prefix}.{}", index + 1), label)
                .enabled(can_apply)
                .checked(is_current(&filter.chain, current));
            item.stable_key = Some(format!("{prefix}:{}", filter.name));
            items.push(item);
        }
    }
    items.push(MenuItem::separator(&format!("{prefix}.sep")));
    let chain_nonempty = current.is_some_and(|c| !c.trim().is_empty());
    items.push(
        MenuItem::new(
            &format!("{prefix}.enregistrer"),
            "Enregistrer les filtres actuels…",
        )
        .enabled(can_apply && chain_nonempty),
    );
    if !filters.is_empty() {
        let deletions: Vec<MenuItem> = filters
            .iter()
            .enumerate()
            .map(|(index, filter)| {
                let label = clean_menu_label(&filter.name)
                    .unwrap_or_else(|| format!("Filtre {}", index + 1));
                let mut item = MenuItem::new(
                    &format!("{prefix}.supprimer.{}", index + 1),
                    label,
                );
                item.stable_key =
                    Some(format!("{prefix}.supprimer:{}", filter.name));
                item
            })
            .collect();
        items.push(
            MenuItem::new(
                &format!("{prefix}.supprimer"),
                "Supprimer un filtre enregistré",
            )
            .submenu(deletions),
        );
    }
    items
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
    // Éditeur de rognage personnalisé (custom_crop.rs) :
    // seulement avec une vraie piste vidéo hors mode musique
    // (il faut les dimensions source), coché quand le
    // rognage courant est un rectangle personnalisé.
    rognages.push(
        MenuItem::new("video.rognage.personnalise", "Personnalisé…")
            .enabled(media && ctx.video_track_count > 0 && !ctx.music_mode)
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
                .checked(ctx.settings_sidebar == Some(Sidebar::Video)),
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
                    &ctx.video_track_labels,
                )),
            MenuItem::separator("video.sep.2"),
            // Géométrie verrouillée en musique (carré 300)
            // et en mini : tailles, ajustement et zoom sont
            // grisés plutôt que morts, le dispatch revérifie.
            MenuItem::new("video.taille_moitie", "Taille moitiée")
                .enabled(media && !ctx.music_mode && !ctx.mini),
            MenuItem::new("video.taille_normale", "Taille normale")
                .enabled(media && !ctx.music_mode && !ctx.mini),
            MenuItem::new("video.taille_double", "Taille double")
                .enabled(media && !ctx.music_mode && !ctx.mini),
            MenuItem::new("video.ajuster_ecran", "Ajuster à l’écran")
                .enabled(media && !ctx.music_mode && !ctx.mini),
            // Fit Window to Video (Layout IINA, cahier §5) :
            // même action que le panneau rapide Mise en
            // page, grisée hors vidéo réelle ou géométrie
            // verrouillée (musique/mini/plein écran), le
            // dispatch revérifie et dit le refus.
            MenuItem::new(
                "video.ajuster_fenetre_video",
                "Ajuster la fenêtre à la vidéo",
            )
            .enabled(
                ctx.fit_window_available
                    && media
                    && !ctx.audio_only
                    && !ctx.music_mode
                    && !ctx.mini
                    && !ctx.fullscreen,
            ),
            MenuItem::separator("video.sep.3"),
            MenuItem::new("video.taille_augmenter", "Augmenter la taille")
                .enabled(media && !ctx.music_mode && !ctx.mini),
            MenuItem::new("video.taille_diminuer", "Diminuer la taille")
                .enabled(media && !ctx.music_mode && !ctx.mini),
            MenuItem::separator("video.sep.4"),
            // Entrée PiP façon IINA, réalisée en mini même
            // fenêtre premier plan (un seul contexte libmpv,
            // voir music_mode::toggle_mini) : toujours
            // activable en lecture, cochée en mini.
            MenuItem::new("video.pip", "Activer le mode Incrustation (PiP)")
                .enabled(media)
                .checked(ctx.pip || ctx.mini),
            // Pas de plein écran depuis le carré musique ;
            // en mini il reste possible (sortie du mini par
            // la géométrie restaurée ensuite).
            MenuItem::new("video.plein_ecran", "Plein écran")
                .enabled(media && !ctx.music_mode)
                .checked(ctx.fullscreen),
            // Musique/mini flottent déjà toujours : le
            // réglage utilisateur est grisé sous la
            // présentation, coché effectif.
            MenuItem::new("video.flotter", "Flotter au-dessus")
                .enabled(!ctx.music_mode && !ctx.mini)
                .checked(ctx.always_on_top || ctx.music_mode || ctx.mini),
            // Verrou d'aspect (aspect_lock.rs) : seulement
            // avec une vraie piste vidéo hors mode musique,
            // coché quand le verrou de session est actif
            // (suspendu en plein écran/mini/audio, pas coupé).
            MenuItem::new(
                "video.verrouiller_aspect",
                "Verrouiller l’aspect de la fenêtre",
            )
            .enabled(media && ctx.video_track_count > 0 && !ctx.music_mode)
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
            // Éditeur de zone delogo (delogo.rs) : seulement
            // avec une vraie piste vidéo hors mode musique
            // (il faut les dimensions source), coché quand un
            // filtre delogo actif est dans la chaîne vf.
            MenuItem::new("video.delogo", "Delogo…")
                .enabled(media && ctx.video_track_count > 0 && !ctx.music_mode)
                .checked(ctx.delogo),
            MenuItem::separator("video.sep.7"),
            MenuItem::new("video.filtres", "Filtres vidéo…")
                .shortcut("Maj+Ctrl+F")
                .enabled(media),
            // Filtres vidéos enregistrés réels
            // (saved_filters.rs) : appliquer/enregistrer/
            // supprimer, coche exacte sur la chaîne vf.
            MenuItem::new(
                "video.filtres_enregistres",
                "Filtres vidéos enregistrés",
            )
            .submenu(saved_filters_submenu(ctx, media, FilterKind::Video)),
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
    // Périphérique de sortie façon IINA : « Par défaut
    // (automatique) » (= libmpv `auto`) toujours activable,
    // puis les périphériques réels avec coche sur le courant
    // et doublons de libellé distingués par `numbered`.
    // Liste vide/indisponible : placeholder grisé honnête,
    // le défaut reste choisissable (et persisté).
    let mut peripheriques = vec![
        MenuItem::new(
            "audio.peripherique.defaut",
            "Par défaut (automatique)",
        )
        .checked(ctx.audio_device_selection == AudioDeviceSelection::Default),
        MenuItem::separator("audio.peripherique.sep"),
    ];
    if ctx.audio_devices.is_empty() {
        peripheriques.push(
            MenuItem::new(
                "audio.peripherique.aucun",
                "Aucun périphérique détecté",
            )
            .enabled(false),
        );
    } else {
        let labels: Vec<Option<String>> = ctx
            .audio_devices
            .iter()
            .map(|device| Some(device.label().to_string()))
            .collect();
        let current = match ctx.audio_device_selection {
            AudioDeviceSelection::Device(index) => Some(index),
            _ => None,
        };
        let mut devices = numbered(
            "audio.peripherique",
            "Périphérique",
            "Aucun périphérique détecté",
            ctx.audio_devices.len(),
            current,
            &labels,
        );
        // Clé stable = nom libmpv : la sélection suit le
        // périphérique, pas la ligne, quand la liste est
        // rafraîchie menu ouvert (ids positionnels).
        for (item, device) in devices.iter_mut().zip(&ctx.audio_devices) {
            item.stable_key = Some(device.name.clone());
        }
        peripheriques.extend(devices);
    }
    Menu::new(
        "audio",
        "Audio",
        vec![
            MenuItem::new("audio.panneau", "Afficher le panneau audio")
                .checked(ctx.settings_sidebar == Some(Sidebar::Audio)),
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
                    &ctx.audio_track_labels,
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
            // Toujours activable, même sans média : le choix
            // s'applique à libmpv et se persiste dans le
            // réglage existant `audio.output_device`.
            MenuItem::new("audio.peripherique", "Périphérique de sortie")
                .submenu(peripheriques),
            MenuItem::separator("audio.sep.5"),
            MenuItem::new("audio.filtres", "Filtres audio…")
                .shortcut("Maj+Ctrl+G")
                .enabled(media),
            // Filtres audio enregistrés réels
            // (saved_filters.rs) : appliquer remplace la
            // chaîne af entière, égaliseur/normalisation
            // compris, dit dans la notice.
            MenuItem::new(
                "audio.filtres_enregistres",
                "Filtres audio enregistrés",
            )
            .submenu(saved_filters_submenu(ctx, media, FilterKind::Audio)),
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
        &ctx.subtitle_track_labels,
    ));
    if ctx.subtitle_track_count == 0 {
        // Pas de placeholder en double : <Aucune> suffit.
        pistes.truncate(1);
    }
    let mut secondaires = vec![
        MenuItem::new("sous_titres.secondaire.aucune", "<Aucune>")
            .enabled(has_subtitles)
            .checked(ctx.current_secondary_subtitle_track.is_none()),
    ];
    if ctx.subtitle_track_count > 0 {
        // Mêmes libellés réels que la piste principale.
        secondaires.extend(
            numbered(
                "sous_titres.secondaire",
                "Piste",
                "Aucune piste de sous-titres",
                ctx.subtitle_track_count,
                ctx.current_secondary_subtitle_track,
                &ctx.subtitle_track_labels,
            )
            .into_iter()
            .map(|item| item.enabled(has_subtitles)),
        );
    }
    Menu::new(
        "sous_titres",
        "Sous-titres",
        vec![
            MenuItem::new(
                "sous_titres.panneau",
                "Afficher le panneau des sous-titres",
            )
            .checked(ctx.settings_sidebar == Some(Sidebar::Subtitles)),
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
                        .checked(ctx.subtitle_encoding == SubtitleEncoding::Auto),
                    MenuItem::new("sous_titres.encodage.utf8", "UTF-8")
                        .enabled(has_subtitles)
                        .checked(ctx.subtitle_encoding == SubtitleEncoding::Utf8),
                    MenuItem::new(
                        "sous_titres.encodage.windows1252",
                        "Windows-1252",
                    )
                    .enabled(has_subtitles)
                    .checked(
                        ctx.subtitle_encoding == SubtitleEncoding::Windows1252,
                    ),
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
            .checked(ctx.settings_sidebar == Some(Sidebar::Plugins)),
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
            MenuItem::new("fenetre.agrandir", "Réduire/agrandir (Zoom)")
                .enabled(!ctx.music_mode && !ctx.mini),
            MenuItem::new("fenetre.mini", "Mini-lecteur").checked(ctx.mini),
            MenuItem::separator("fenetre.sep.1"),
            MenuItem::new("fenetre.inspecteur", "Inspecteur")
                .shortcut("Ctrl+I")
                .checked(ctx.inspector_open),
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
            // Aucun dépôt ni site publics : grisés honnêtement,
            // pas de fausse adresse.
            MenuItem::new("aide.github", "GitHub").enabled(false),
            MenuItem::new("aide.site", "Site internet").enabled(false),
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
            can_delete_current_file: true,
            fit_window_available: true,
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
    fn supprimer_actif_seulement_si_fichier_eligible() {
        // Média local existant : entrée réelle (confirmation
        // + corbeille). Flux ou fichier absent : grisée,
        // même avec un média en cours.
        let menus = build_menus(&media_ctx());
        assert!(item(&menus, "fichier.supprimer").enabled);
        let mut ctx = media_ctx();
        ctx.can_delete_current_file = false;
        let menus = build_menus(&ctx);
        assert!(!item(&menus, "fichier.supprimer").enabled);
        let menus = build_menus(&MenuContext::default());
        assert!(!item(&menus, "fichier.supprimer").enabled);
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
        ctx.settings_sidebar = Some(Sidebar::Audio);
        // Deux sidebars simultanées : la coche playlist
        // coexiste avec la coche réglages rapides.
        ctx.playlist_sidebar = Some(Sidebar::Playlist);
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
            "lecture.panneau_playlist",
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
            "lecture.panneau_chapitres",
            "lecture.panneau_historique",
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
    fn sous_menu_playlist_absente_grisee() {
        let mut ctx = media_ctx();
        ctx.playlist_labels = vec![
            Some("Épisode 1".into()),
            Some("Épisode 2".into()),
            Some("Épisode 3".into()),
        ];
        ctx.playlist_missing = vec![false, true, false];
        ctx.current_playlist_index = Some(0);
        let menus = build_menus(&ctx);
        let liste = item(&menus, "lecture.playlist");
        assert_eq!(liste.submenu.len(), 3);
        assert!(liste.submenu[0].enabled);
        assert_eq!(liste.submenu[0].checked, Some(true));
        // Absente : grisée, mention explicite, pas de coche.
        assert!(!liste.submenu[1].enabled);
        assert_eq!(
            liste.submenu[1].label, "Épisode 2 (introuvable)");
        assert_eq!(liste.submenu[1].checked, Some(false));
        assert!(liste.submenu[2].enabled);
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
        // Coller est la seule entrée Édition réelle
        // (presse-papiers façon IINA), même sans média :
        // c'est le geste d'accueil. Tout le reste du menu
        // Édition et le menu Plugin restent grisés.
        assert!(item(&menus, "edition.coller").enabled);
        let sans_media = build_menus(&MenuContext::default());
        assert!(item(&sans_media, "edition.coller").enabled);
        for menu_id in ["edition", "plugin"] {
            let menu = menus.iter().find(|menu| menu.id == menu_id).unwrap();
            fn assert_disabled(items: &[MenuItem]) {
                for item in items {
                    if item.id != "edition.coller" {
                        assert!(!item.enabled, "{} devrait être grisé", item.id);
                    }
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
    fn grises_honnetes_et_coches_secondaire_encodage() {
        // Zéro action morte : ces entrées restent grisées même
        // avec un média complet (raisons dans actions.rs).
        let mut ctx = media_ctx();
        ctx.current_secondary_subtitle_track = Some(1);
        ctx.subtitle_encoding = SubtitleEncoding::Windows1252;
        let menus = build_menus(&ctx);
        assert!(item(&menus, "pandia.mises_a_jour").enabled);
        for id in [
            "aide.github",
            "aide.site",
        ] {
            assert!(!item(&menus, id).enabled, "{id} devrait rester grisé");
        }
        assert_eq!(
            item(&menus, "sous_titres.secondaire.2").checked,
            Some(true)
        );
        assert_eq!(
            item(&menus, "sous_titres.secondaire.aucune").checked,
            Some(false)
        );
        assert_eq!(
            item(&menus, "sous_titres.encodage.windows1252").checked,
            Some(true)
        );
        assert_eq!(
            item(&menus, "sous_titres.encodage.auto").checked,
            Some(false)
        );
    }

    #[test]
    fn verrou_aspect_video_seulement_et_coche_reelle() {
        // Vidéo en cours : activable, coche = état du verrou.
        let mut ctx = media_ctx();
        let menus = build_menus(&ctx);
        let entry = item(&menus, "video.verrouiller_aspect");
        assert!(entry.enabled);
        assert_eq!(entry.checked, Some(false));
        ctx.lock_aspect = true;
        let menus = build_menus(&ctx);
        let entry = item(&menus, "video.verrouiller_aspect");
        assert!(entry.enabled);
        assert_eq!(entry.checked, Some(true));
        // Accueil : grisé, jamais activable à vide.
        let menus = build_menus(&MenuContext::default());
        assert!(!item(&menus, "video.verrouiller_aspect").enabled);
        // Audio seul (aucune piste vidéo, mode musique) :
        // grisé même avec un média en cours.
        let mut ctx = media_ctx();
        ctx.video_track_count = 0;
        ctx.music_mode = true;
        let menus = build_menus(&ctx);
        assert!(!item(&menus, "video.verrouiller_aspect").enabled);
        // Mode musique sur une vidéo : grisé aussi, la
        // fenêtre ne montre pas la forme du film.
        let mut ctx = media_ctx();
        ctx.music_mode = true;
        let menus = build_menus(&ctx);
        assert!(!item(&menus, "video.verrouiller_aspect").enabled);
    }

    #[test]
    fn ajuster_fenetre_video_grise_hors_video_reelle() {
        // Vidéo connue : activable, libellé Layout IINA.
        let menus = build_menus(&media_ctx());
        let entry = item(&menus, "video.ajuster_fenetre_video");
        assert!(entry.enabled);
        assert_eq!(entry.label, "Ajuster la fenêtre à la vidéo");
        assert_eq!(entry.checked, None);
        // Accueil, audio seul, musique, mini, plein écran,
        // taille vidéo inconnue : grisé, jamais mort.
        let menus = build_menus(&MenuContext::default());
        assert!(!item(&menus, "video.ajuster_fenetre_video").enabled);
        for mutate in [
            |c: &mut MenuContext| c.audio_only = true,
            |c: &mut MenuContext| c.music_mode = true,
            |c: &mut MenuContext| c.mini = true,
            |c: &mut MenuContext| c.fullscreen = true,
            |c: &mut MenuContext| c.fit_window_available = false,
        ] {
            let mut ctx = media_ctx();
            mutate(&mut ctx);
            let menus = build_menus(&ctx);
            assert!(
                !item(&menus, "video.ajuster_fenetre_video").enabled,
                "{ctx:?}"
            );
        }
    }

    #[test]
    fn rognage_personnalise_video_seulement_et_coche_reelle() {
        // Vidéo en cours : éditeur activable, coche seulement
        // quand le rognage courant est personnalisé.
        let mut ctx = media_ctx();
        let menus = build_menus(&ctx);
        let entry = item(&menus, "video.rognage.personnalise");
        assert!(entry.enabled);
        assert_eq!(entry.checked, Some(false));
        ctx.crop = Crop::Custom;
        let menus = build_menus(&ctx);
        let entry = item(&menus, "video.rognage.personnalise");
        assert!(entry.enabled);
        assert_eq!(entry.checked, Some(true));
        // Un rognage ratio coche son ratio, pas Personnalisé.
        ctx.crop = Crop::R16_9;
        let menus = build_menus(&ctx);
        assert_eq!(item(&menus, "video.rognage.16_9").checked, Some(true));
        assert_eq!(
            item(&menus, "video.rognage.personnalise").checked,
            Some(false)
        );
        // Accueil, audio seul et mode musique : grisé (pas de
        // dimensions source à rogner), jamais activable à vide.
        let menus = build_menus(&MenuContext::default());
        assert!(!item(&menus, "video.rognage.personnalise").enabled);
        let mut ctx = media_ctx();
        ctx.video_track_count = 0;
        ctx.music_mode = true;
        let menus = build_menus(&ctx);
        assert!(!item(&menus, "video.rognage.personnalise").enabled);
        let mut ctx = media_ctx();
        ctx.music_mode = true;
        let menus = build_menus(&ctx);
        assert!(!item(&menus, "video.rognage.personnalise").enabled);
    }

    #[test]
    fn delogo_video_seulement_et_coche_reelle() {
        // Vidéo en cours : éditeur activable, coche = delogo
        // actif dans la chaîne vf (contexte lu par main.rs).
        let mut ctx = media_ctx();
        let menus = build_menus(&ctx);
        let entry = item(&menus, "video.delogo");
        assert!(entry.enabled);
        assert_eq!(entry.checked, Some(false));
        ctx.delogo = true;
        let menus = build_menus(&ctx);
        let entry = item(&menus, "video.delogo");
        assert!(entry.enabled);
        assert_eq!(entry.checked, Some(true));
        // Accueil, audio seul et mode musique : grisé (pas de
        // dimensions source), jamais activable à vide, même
        // si un delogo traîne dans la chaîne de session.
        let menus = build_menus(&MenuContext::default());
        assert!(!item(&menus, "video.delogo").enabled);
        let mut ctx = media_ctx();
        ctx.video_track_count = 0;
        ctx.music_mode = true;
        ctx.delogo = true;
        let menus = build_menus(&ctx);
        assert!(!item(&menus, "video.delogo").enabled);
        let mut ctx = media_ctx();
        ctx.music_mode = true;
        let menus = build_menus(&ctx);
        assert!(!item(&menus, "video.delogo").enabled);
    }


    #[test]
    fn musique_grise_geometrie_et_coche_reelle() {
        // Film normal : tailles/plein écran/flotter actifs,
        // mode musique décoché.
        let menus = build_menus(&media_ctx());
        for id in [
            "video.taille_moitie", "video.taille_normale",
            "video.taille_double", "video.ajuster_ecran",
            "video.ajuster_fenetre_video",
            "video.taille_augmenter", "video.taille_diminuer",
            "video.pip", "video.plein_ecran", "video.flotter",
            "fenetre.agrandir", "video.mode_musique",
        ] {
            assert!(item(&menus, id).enabled, "{id} devrait être actif");
        }
        assert_eq!(item(&menus, "video.mode_musique").checked, Some(false));
        // Musique : géométrie et plein écran grisés, PiP
        // (mini suspendu) et sortie musique actifs, flotter
        // coché effectif mais grisé.
        let mut ctx = media_ctx();
        ctx.music_mode = true;
        let menus = build_menus(&ctx);
        for id in [
            "video.taille_moitie", "video.taille_normale",
            "video.taille_double", "video.ajuster_ecran",
            "video.ajuster_fenetre_video",
            "video.taille_augmenter", "video.taille_diminuer",
            "video.plein_ecran", "video.flotter", "fenetre.agrandir",
        ] {
            assert!(!item(&menus, id).enabled, "{id} devrait être grisé");
        }
        assert!(item(&menus, "video.pip").enabled);
        assert!(item(&menus, "video.mode_musique").enabled);
        assert_eq!(item(&menus, "video.mode_musique").checked, Some(true));
        assert_eq!(item(&menus, "video.flotter").checked, Some(true));
        // Mini suspendu : PiP coché, géométrie grisée,
        // plein écran grisé aussi (musique toujours active).
        ctx.mini = true;
        let menus = build_menus(&ctx);
        assert_eq!(item(&menus, "video.pip").checked, Some(true));
        assert_eq!(item(&menus, "fenetre.mini").checked, Some(true));
        assert!(!item(&menus, "video.plein_ecran").enabled);
    }

    #[test]
    fn filtres_enregistres_reels_coche_exacte_et_grises() {
        // Liste vide : placeholder grisé, enregistrer grisé
        // sans chaîne, pas de sous-cascade suppression.
        let menus = build_menus(&media_ctx());
        assert!(item(&menus, "video.filtres_enregistres").enabled);
        assert!(!item(&menus, "video.filtres_enregistres.aucun").enabled);
        assert!(!item(&menus, "video.filtres_enregistres.enregistrer").enabled);
        assert!(find_item(&menus, "video.filtres_enregistres.supprimer").is_none());

        // Média + libmpv + chaînes courantes : appliquer
        // activable, coche sur l'égalité exacte seulement,
        // enregistrer activable, suppression en sous-cascade.
        let mut ctx = media_ctx();
        ctx.libmpv_available = true;
        ctx.saved_video_filters = vec![
            SavedFilter { name: "Miroir".into(), chain: "hflip".into() },
            SavedFilter { name: "Double".into(), chain: "hflip,vflip".into() },
        ];
        ctx.saved_audio_filters = vec![SavedFilter {
            name: "Nuit".into(),
            chain: "dynaudnorm".into(),
        }];
        ctx.current_vf_chain = Some("hflip".into());
        ctx.current_af_chain = Some("@pandia-normalize:dynaudnorm".into());
        let menus = build_menus(&ctx);
        let miroir = item(&menus, "video.filtres_enregistres.1");
        assert!(miroir.enabled);
        assert_eq!(miroir.label, "Miroir");
        assert_eq!(miroir.checked, Some(true));
        assert_eq!(
            item(&menus, "video.filtres_enregistres.2").checked,
            Some(false),
            "chaîne différente : pas de coche approchée"
        );
        assert_eq!(
            item(&menus, "audio.filtres_enregistres.1").checked,
            Some(false),
            "normalisation gérée != filtre enregistré dynaudnorm seul"
        );
        assert!(item(&menus, "video.filtres_enregistres.enregistrer").enabled);
        assert!(item(&menus, "audio.filtres_enregistres.enregistrer").enabled);
        let supprimer = item(&menus, "video.filtres_enregistres.supprimer");
        assert!(supprimer.enabled);
        assert_eq!(supprimer.submenu.len(), 2);
        assert!(item(&menus, "video.filtres_enregistres.supprimer.2").enabled);
        assert_eq!(
            item(&menus, "video.filtres_enregistres.supprimer.2").label,
            "Double"
        );

        // Chaîne courante vide : enregistrer grisé, appliquer
        // reste activable (c'est lui qui pose une chaîne).
        ctx.current_vf_chain = Some(String::new());
        let menus = build_menus(&ctx);
        assert!(!item(&menus, "video.filtres_enregistres.enregistrer").enabled);
        assert!(item(&menus, "video.filtres_enregistres.1").enabled);
        assert_eq!(
            item(&menus, "video.filtres_enregistres.1").checked,
            Some(false)
        );

        // Sans média ou sans libmpv : appliquer/enregistrer
        // grisés honnêtement, supprimer (local) reste actif.
        ctx.current_vf_chain = Some("hflip".into());
        ctx.has_media = false;
        let menus = build_menus(&ctx);
        assert!(!item(&menus, "video.filtres_enregistres.1").enabled);
        assert!(!item(&menus, "video.filtres_enregistres.enregistrer").enabled);
        assert!(item(&menus, "video.filtres_enregistres.supprimer.1").enabled);
        ctx.has_media = true;
        ctx.libmpv_available = false;
        let menus = build_menus(&ctx);
        assert!(!item(&menus, "audio.filtres_enregistres.1").enabled);
        assert!(!item(&menus, "audio.filtres_enregistres.enregistrer").enabled);
        assert!(item(&menus, "audio.filtres_enregistres.supprimer.1").enabled);
    }

    #[test]
    fn libelles_reels_injectes_partout() {
        let mut ctx = media_ctx();
        ctx.recent_count = 2;
        ctx.recent_labels = vec![
            media_menu_label(r"D:\Films\Mon_Film.2024.mkv", Some("Mon_Film.2024.mkv")),
            media_menu_label("/home/x/Autre.mp4", Some("Titre réel")),
        ];
        ctx.playlist_labels = vec![
            media_menu_label("/x/Episode_01.mkv", Some("Episode_01.mkv")),
            media_menu_label("/x/ep2.mkv", Some("Le retour")),
            None,
        ];
        ctx.chapter_labels = vec![
            Some("Ouverture".into()),
            None,
            Some("  ".into()),
            Some("Final".into()),
        ];
        ctx.video_track_labels = vec![track_menu_label(None, Some("HEVC 2160p"))];
        ctx.audio_track_labels = vec![
            track_menu_label(Some("fra"), Some("TrueHD 7.1")),
            track_menu_label(Some("eng"), None),
        ];
        ctx.subtitle_track_labels = vec![
            track_menu_label(Some("fr"), Some("Forcés")),
            track_menu_label(Some("en"), Some("SDH")),
        ];
        let menus = build_menus(&ctx);
        assert_eq!(item(&menus, "fichier.recent.1").label, "Mon Film 2024");
        assert_eq!(item(&menus, "fichier.recent.2").label, "Titre réel");
        assert_eq!(item(&menus, "lecture.playlist.1").label, "Episode 01");
        assert_eq!(item(&menus, "lecture.playlist.2").label, "Le retour");
        // Repli générique seulement si titre absent/vide.
        assert_eq!(item(&menus, "lecture.playlist.3").label, "Élément 3");
        assert_eq!(item(&menus, "lecture.chapitres.1").label, "Ouverture");
        assert_eq!(item(&menus, "lecture.chapitres.2").label, "Chapitre 2");
        assert_eq!(item(&menus, "lecture.chapitres.3").label, "Chapitre 3");
        assert_eq!(item(&menus, "lecture.chapitres.4").label, "Final");
        assert_eq!(item(&menus, "video.piste.1").label, "HEVC 2160p");
        assert_eq!(item(&menus, "audio.piste.1").label, "Français — TrueHD 7.1");
        assert_eq!(item(&menus, "audio.piste.2").label, "Anglais");
        assert_eq!(item(&menus, "sous_titres.piste.1").label, "Français — Forcés");
        assert_eq!(item(&menus, "sous_titres.piste.2").label, "Anglais — SDH");
        // Le secondaire réutilise les mêmes libellés réels.
        assert_eq!(
            item(&menus, "sous_titres.secondaire.1").label,
            "Français — Forcés"
        );
        assert_eq!(
            item(&menus, "sous_titres.secondaire.2").label,
            "Anglais — SDH"
        );
    }

    #[test]
    fn repli_generique_sans_titres() {
        // Aucun libellé injecté : comportement historique inchangé.
        let mut ctx = media_ctx();
        ctx.recent_count = 1;
        let menus = build_menus(&ctx);
        assert_eq!(item(&menus, "fichier.recent.1").label, "Élément récent 1");
        assert_eq!(item(&menus, "lecture.playlist.1").label, "Élément 1");
        assert_eq!(item(&menus, "lecture.chapitres.1").label, "Chapitre 1");
        assert_eq!(item(&menus, "video.piste.1").label, "Piste 1");
        assert_eq!(item(&menus, "audio.piste.2").label, "Piste 2");
        assert_eq!(item(&menus, "sous_titres.secondaire.1").label, "Piste 1");
        // Libellés plus courts que le compteur : repli sur le reste.
        ctx.audio_track_labels = vec![Some("Français".into())];
        let menus = build_menus(&ctx);
        assert_eq!(item(&menus, "audio.piste.1").label, "Français");
        assert_eq!(item(&menus, "audio.piste.2").label, "Piste 2");
        // Langue indéterminée / titre vide = absence.
        assert_eq!(track_menu_label(Some("und"), Some("  ")), None);
        assert_eq!(track_menu_label(None, None), None);
        assert_eq!(
            track_menu_label(Some("fra"), Some("français")),
            Some("Français".to_string()),
            "pas de doublon langue/titre"
        );
    }

    #[test]
    fn doublons_distingues_et_longueur_bornee() {
        let mut ctx = media_ctx();
        ctx.audio_track_count = 3;
        ctx.audio_track_labels = vec![
            track_menu_label(Some("fra"), None),
            track_menu_label(Some("fr"), None),
            track_menu_label(Some("eng"), None),
        ];
        ctx.chapter_count = 2;
        let long = "Chapitre ".repeat(30);
        ctx.chapter_labels = vec![Some(long.clone()), Some(long)];
        let menus = build_menus(&ctx);
        assert_eq!(item(&menus, "audio.piste.1").label, "Français (1)");
        assert_eq!(item(&menus, "audio.piste.2").label, "Français (2)");
        assert_eq!(item(&menus, "audio.piste.3").label, "Anglais");
        for id in ["lecture.chapitres.1", "lecture.chapitres.2"] {
            let label = &item(&menus, id).label;
            assert!(
                label.chars().count() <= MAX_MENU_LABEL_CHARS,
                "{id} borné : {label}"
            );
        }
        assert!(item(&menus, "lecture.chapitres.1").label.ends_with(" (1)"));
        assert!(item(&menus, "lecture.chapitres.2").label.ends_with(" (2)"));
    }

    #[test]
    fn nettoyage_libelles_externes() {
        // Contrôles, sauts de ligne et marques de direction
        // neutralisés ; blancs réduits ; longueur bornée.
        assert_eq!(
            clean_menu_label("  Titre\navec\tcontrôles\u{202e} inversé  ").as_deref(),
            Some("Titre avec contrôles inversé")
        );
        assert_eq!(clean_menu_label(" \n\t "), None);
        let long = clean_menu_label(&"é".repeat(200)).unwrap();
        assert_eq!(long.chars().count(), MAX_MENU_LABEL_CHARS);
        assert!(long.ends_with('…'));
        // Nom de fichier propre : chemins Windows/URL, extension
        // média retirée, année conservée.
        assert_eq!(
            file_menu_label(r"D:\Films\Mon.Film.2024.1080p.mkv").as_deref(),
            Some("Mon Film 2024 1080p")
        );
        assert_eq!(
            file_menu_label("https://exemple.test/a/Bande_annonce.mp4?x=1").as_deref(),
            Some("Bande annonce")
        );
        assert_eq!(file_menu_label("Film.2024").as_deref(), Some("Film 2024"));
        assert_eq!(file_menu_label("/"), None);
        assert_eq!(
            media_menu_label("/x/film.mkv", Some("")).as_deref(),
            Some("film")
        );
    }

    #[test]
    fn table_langues_couverture_et_coherence() {
        // Couverture large exigée : au moins 60 langues.
        assert!(
            LANGUAGES.len() >= 60,
            "table trop petite : {}",
            LANGUAGES.len()
        );
        // Aucun code en double (sinon la première entrée gagne en
        // silence), codes courts en minuscules ASCII, et chaque
        // code de la table se reconnaît lui-même.
        let mut seen = HashSet::new();
        for (codes, name) in LANGUAGES {
            assert!(!name.is_empty());
            for code in *codes {
                assert!(
                    (2..=3).contains(&code.len())
                        && code.bytes().all(|b| b.is_ascii_lowercase()),
                    "code mal formé : {code}"
                );
                assert!(seen.insert(*code), "code en double : {code}");
                assert_eq!(
                    language_label(code).as_deref(),
                    Some(*name),
                    "code {code}"
                );
            }
        }
        // Chaque variante régionale vise une langue de la table et
        // se reconnaît sous sa forme canonique.
        for (key, name) in LANGUAGE_VARIANTS {
            let primary = key.split('-').next().unwrap();
            assert!(
                LANGUAGES.iter().any(|(codes, _)| codes[0] == primary),
                "variante orpheline : {key}"
            );
            assert_eq!(language_label(key).as_deref(), Some(*name), "{key}");
        }
    }

    #[test]
    fn langues_variantes_iso_et_casse() {
        // ISO 639-1, 639-2/T et variantes bibliographiques 639-2/B
        // d'une même langue donnent le même nom français.
        for (codes, name) in [
            (&["fr", "fra", "fre"][..], "Français"),
            (&["en", "eng"][..], "Anglais"),
            (&["de", "deu", "ger"][..], "Allemand"),
            (&["nl", "nld", "dut"][..], "Néerlandais"),
            (&["zh", "zho", "chi"][..], "Chinois"),
            (&["cs", "ces", "cze"][..], "Tchèque"),
            (&["el", "ell", "gre"][..], "Grec"),
            (&["fa", "fas", "per"][..], "Persan"),
            (&["ro", "ron", "rum"][..], "Roumain"),
            (&["sk", "slk", "slo"][..], "Slovaque"),
            (&["eu", "eus", "baq"][..], "Basque"),
            (&["my", "mya", "bur"][..], "Birman"),
            (&["ka", "kat", "geo"][..], "Géorgien"),
            (&["hy", "hye", "arm"][..], "Arménien"),
            (&["mk", "mkd", "mac"][..], "Macédonien"),
            (&["ms", "msa", "may"][..], "Malais"),
            (&["sq", "sqi", "alb"][..], "Albanais"),
            (&["bo", "bod", "tib"][..], "Tibétain"),
            (&["cy", "cym", "wel"][..], "Gallois"),
            (&["is", "isl", "ice"][..], "Islandais"),
            (&["mi", "mri", "mao"][..], "Maori"),
            (&["he", "heb", "iw"][..], "Hébreu"),
            (&["id", "ind", "in"][..], "Indonésien"),
            (&["yi", "yid", "ji"][..], "Yiddish"),
        ] {
            for code in codes {
                assert_eq!(language_label(code).as_deref(), Some(name), "{code}");
            }
        }
        // Insensible à la casse, blancs autour tolérés.
        assert_eq!(language_label("FRA").as_deref(), Some("Français"));
        assert_eq!(language_label(" Fr ").as_deref(), Some("Français"));
        assert_eq!(language_label("eNg").as_deref(), Some("Anglais"));
        // Échantillon hors Europe (noms français).
        for (code, name) in [
            ("ja", "Japonais"),
            ("kor", "Coréen"),
            ("ara", "Arabe"),
            ("hin", "Hindi"),
            ("tha", "Thaï"),
            ("vie", "Vietnamien"),
            ("ukr", "Ukrainien"),
            ("pol", "Polonais"),
            ("tur", "Turc"),
            ("swa", "Swahili"),
            ("yue", "Cantonais"),
            ("cmn", "Mandarin"),
            ("nob", "Norvégien (bokmål)"),
            ("nno", "Norvégien (nynorsk)"),
            ("mul", "Langues multiples"),
        ] {
            assert_eq!(language_label(code).as_deref(), Some(name), "{code}");
        }
    }

    #[test]
    fn langues_suffixes_regionaux_et_repli() {
        // Variantes régionales/d'écriture connues, quelle que soit
        // la forme du code de base (639-1 ou 639-2) et la casse.
        for (tag, name) in [
            ("fr-FR", "Français (France)"),
            ("fr-CA", "Français (Canada)"),
            ("fra-CA", "Français (Canada)"),
            ("fre-BE", "Français (Belgique)"),
            ("pt-BR", "Portugais (Brésil)"),
            ("por-BR", "Portugais (Brésil)"),
            ("Pt-Br", "Portugais (Brésil)"),
            ("pt-PT", "Portugais (Portugal)"),
            ("en-US", "Anglais (États-Unis)"),
            ("eng-GB", "Anglais (Royaume-Uni)"),
            ("es-419", "Espagnol (Amérique latine)"),
            ("spa-MX", "Espagnol (Mexique)"),
            ("de-AT", "Allemand (Autriche)"),
            ("zh-Hans", "Chinois simplifié"),
            ("zho-Hant", "Chinois traditionnel"),
            ("zh-TW", "Chinois traditionnel"),
            ("sr-Latn", "Serbe (latin)"),
            ("sr_Cyrl", "Serbe (cyrillique)"),
            ("pt_BR", "Portugais (Brésil)"),
            ("zh-Hans-CN", "Chinois simplifié"),
        ] {
            assert_eq!(language_label(tag).as_deref(), Some(name), "{tag}");
        }
        // Suffixe sans variante connue : langue de base, pas de
        // région inventée. Modificateur @/. ignoré.
        assert_eq!(language_label("it-IT").as_deref(), Some("Italien"));
        assert_eq!(language_label("ja-JP").as_deref(), Some("Japonais"));
        assert_eq!(language_label("fr-XX").as_deref(), Some("Français"));
        assert_eq!(language_label("sr@latin").as_deref(), Some("Serbe"));
        assert_eq!(language_label("fr.UTF-8").as_deref(), Some("Français"));
        // Code inconnu : repli sur le code brut nettoyé, tel quel.
        assert_eq!(language_label("xyz").as_deref(), Some("xyz"));
        assert_eq!(language_label("xx-YY").as_deref(), Some("xx-YY"));
        assert_eq!(language_label(" Klingon ").as_deref(), Some("Klingon"));
        // Indéterminée / aucun contenu / vide = absence, y compris
        // avec suffixe ou casse différente ; le titre seul reste.
        for absent in ["und", "UND", "und-FR", "zxx", "", "  "] {
            assert_eq!(language_label(absent), None, "{absent:?}");
            assert_eq!(
                track_menu_label(Some(absent), Some("Commentaire")),
                Some("Commentaire".to_string()),
                "{absent:?}"
            );
        }
        // Intégration libellé de piste : variante + titre.
        assert_eq!(
            track_menu_label(Some("pt-BR"), Some("Dublado")),
            Some("Portugais (Brésil) — Dublado".to_string())
        );
        assert_eq!(
            track_menu_label(Some("xyz"), None),
            Some("xyz".to_string())
        );
    }

    #[test]
    fn peripherique_sortie_reel_coche_et_repli() {
        // Sans liste (libmpv indisponible ou aucun
        // périphérique) : parent et défaut activables et
        // cochés, placeholder grisé honnête.
        let menus = build_menus(&MenuContext::default());
        assert!(item(&menus, "audio.peripherique").enabled);
        assert!(item(&menus, "audio.peripherique.defaut").enabled);
        assert_eq!(
            item(&menus, "audio.peripherique.defaut").label,
            "Par défaut (automatique)"
        );
        assert_eq!(
            item(&menus, "audio.peripherique.defaut").checked,
            Some(true)
        );
        assert!(!item(&menus, "audio.peripherique.aucun").enabled);

        // Liste réelle : libellés nettoyés, doublons
        // distingués, coche sur le courant, défaut décoché.
        let mut ctx = media_ctx();
        ctx.audio_devices = vec![
            AudioDevice {
                name: "wasapi/{a}".into(),
                description: "Haut-parleurs\n(Realtek)".into(),
            },
            AudioDevice {
                name: "wasapi/{b}".into(),
                description: "Haut-parleurs (Realtek)".into(),
            },
            AudioDevice {
                name: "wasapi/{c}".into(),
                description: String::new(),
            },
        ];
        ctx.audio_device_selection = AudioDeviceSelection::Device(1);
        let menus = build_menus(&ctx);
        assert_eq!(
            item(&menus, "audio.peripherique.1").label,
            "Haut-parleurs (Realtek) (1)"
        );
        assert_eq!(
            item(&menus, "audio.peripherique.2").label,
            "Haut-parleurs (Realtek) (2)"
        );
        assert_eq!(
            item(&menus, "audio.peripherique.2").checked,
            Some(true)
        );
        assert_eq!(
            item(&menus, "audio.peripherique.1").checked,
            Some(false)
        );
        // Description vide : identifiant affiché, pas inventé.
        assert_eq!(item(&menus, "audio.peripherique.3").label, "wasapi/{c}");
        // Clé stable = nom libmpv, pour restaurer la
        // sélection sur le même périphérique après un
        // rafraîchissement menu ouvert (ids positionnels).
        assert_eq!(
            item(&menus, "audio.peripherique.2").stable_key.as_deref(),
            Some("wasapi/{b}")
        );
        assert_eq!(item(&menus, "audio.peripherique.defaut").stable_key, None);
        assert_eq!(
            item(&menus, "audio.peripherique.defaut").checked,
            Some(false)
        );
        assert!(item(&menus, "audio.peripherique.1").enabled);

        // Courant absent de la liste : aucune fausse coche.
        ctx.audio_device_selection = AudioDeviceSelection::Unknown;
        let menus = build_menus(&ctx);
        for id in [
            "audio.peripherique.defaut",
            "audio.peripherique.1",
            "audio.peripherique.2",
            "audio.peripherique.3",
        ] {
            assert_eq!(item(&menus, id).checked, Some(false), "{id}");
        }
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
