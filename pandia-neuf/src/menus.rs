//! Menu unique plat de Pandia, modèle pur et testable.
//!
//! Règle n°1 (24 déc. 2026) : copier Nami au maximum,
//! valeurs, comportement et liste d'entrées seuls, sans
//! copier code ni assets GPL. Il n'y a ni barre de menus
//! ni familles : le bouton « Menu » et le clic droit sur
//! la vidéo ouvrent la même liste plate, dans l'ordre
//! relevé chez Nami, sous-menus seulement pour les
//! fichiers récents et les pistes de sous-titres
//! (principale et secondaire), déjà existants. Toute
//! entrée absente de cette liste est supprimée du menu
//! sans demander ; ses moteurs éventuels sont purgés
//! aux modules suivants, pas ici. Couleurs monochromes
//! Pandia, libellés français (anglais si l'interface
//! l'est), aucun asset copié.
//!
//! Le classement branchée / dynamique / grisée de chaque
//! id vit dans le registre `actions::classify_menu_id`
//! (« zéro action de menu morte ») : toute feuille
//! activable y est branchée ou dynamique validée, toute
//! feuille grisée y a une raison. [`build_menus`] dérive
//! tout d'un [`MenuContext`] : sans média, lecture,
//! sous-titres, capture et boucle sont grisés ; coches
//! (plein écran, premier plan, mini, boucle A-B,
//! affichage des sous-titres, panneaux) reflètent
//! l'état. Les sous-menus dynamiques affichent les
//! libellés réels injectés dans le contexte ; le
//! libellé générique numéroté n'est qu'un repli quand le
//! titre est absent ou vide après nettoyage.

use crate::audio_devices::{AudioDevice, AudioDeviceSelection};
use crate::saved_filters::SavedFilter;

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
    /// Média en cours déjà favori playlist (`None` sans
    /// média) : coche et libellé Lecture/clic droit.
    pub current_favorite: Option<bool>,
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
    /// Interface en anglais : seuls les libellés des menus
    /// changent, jamais les ids, actions, coches, grisés,
    /// raccourcis réels ni noms fournis par l'utilisateur.
    pub lang_en: bool,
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
            current_favorite: None,
            saved_video_filters: Vec::new(),
            saved_audio_filters: Vec::new(),
            current_vf_chain: None,
            current_af_chain: None,
            libmpv_available: false,
            inspector_open: false,
            lang_en: false,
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
const LANGUAGES: &[(&[&str], &str, &str)] = &[
    (&["af", "afr"], "Afrikaans", "Afrikaans"),
    (&["sq", "sqi", "alb"], "Albanais", "Albanian"),
    (&["de", "deu", "ger"], "Allemand", "German"),
    (&["am", "amh"], "Amharique", "Amharic"),
    (&["en", "eng"], "Anglais", "English"),
    (&["ar", "ara"], "Arabe", "Arabic"),
    (&["hy", "hye", "arm"], "Arménien", "Armenian"),
    (&["ast"], "Asturien", "Asturian"),
    (&["az", "aze"], "Azerbaïdjanais", "Azerbaijani"),
    (&["ba", "bak"], "Bachkir", "Bashkir"),
    (&["bm", "bam"], "Bambara", "Bambara"),
    (&["eu", "eus", "baq"], "Basque", "Basque"),
    (&["bn", "ben"], "Bengali", "Bengali"),
    (&["be", "bel"], "Biélorusse", "Belarusian"),
    (&["my", "mya", "bur"], "Birman", "Burmese"),
    (&["bs", "bos"], "Bosnien", "Bosnian"),
    (&["br", "bre"], "Breton", "Breton"),
    (&["bg", "bul"], "Bulgare", "Bulgarian"),
    (&["yue"], "Cantonais", "Cantonese"),
    (&["ca", "cat"], "Catalan", "Catalan"),
    (&["ceb"], "Cebuano", "Cebuano"),
    (&["zh", "zho", "chi"], "Chinois", "Chinese"),
    (&["si", "sin"], "Cingalais", "Sinhala"),
    (&["ko", "kor"], "Coréen", "Korean"),
    (&["co", "cos"], "Corse", "Corsican"),
    (&["hr", "hrv"], "Croate", "Croatian"),
    (&["ht", "hat"], "Créole haïtien", "Haitian Creole"),
    (&["da", "dan"], "Danois", "Danish"),
    (&["es", "spa"], "Espagnol", "Spanish"),
    (&["eo", "epo"], "Espéranto", "Esperanto"),
    (&["et", "est"], "Estonien", "Estonian"),
    (&["ee", "ewe"], "Éwé", "Ewe"),
    (&["fo", "fao"], "Féroïen", "Faroese"),
    (&["fj", "fij"], "Fidjien", "Fijian"),
    (&["fi", "fin"], "Finnois", "Finnish"),
    (&["fr", "fra", "fre"], "Français", "French"),
    (&["fy", "fry"], "Frison occidental", "Western Frisian"),
    (&["gd", "gla"], "Gaélique écossais", "Scottish Gaelic"),
    (&["gl", "glg"], "Galicien", "Galician"),
    (&["cy", "cym", "wel"], "Gallois", "Welsh"),
    (&["ka", "kat", "geo"], "Géorgien", "Georgian"),
    (&["gu", "guj"], "Goudjarati", "Gujarati"),
    (&["el", "ell", "gre"], "Grec", "Greek"),
    (&["kl", "kal"], "Groenlandais", "Greenlandic"),
    (&["gn", "grn"], "Guarani", "Guarani"),
    (&["ha", "hau"], "Haoussa", "Hausa"),
    (&["haw"], "Hawaïen", "Hawaiian"),
    (&["he", "heb", "iw"], "Hébreu", "Hebrew"),
    (&["hi", "hin"], "Hindi", "Hindi"),
    (&["hmn"], "Hmong", "Hmong"),
    (&["hu", "hun"], "Hongrois", "Hungarian"),
    (&["ig", "ibo"], "Igbo", "Igbo"),
    (&["id", "ind", "in"], "Indonésien", "Indonesian"),
    (&["iu", "iku"], "Inuktitut", "Inuktitut"),
    (&["ga", "gle"], "Irlandais", "Irish"),
    (&["is", "isl", "ice"], "Islandais", "Icelandic"),
    (&["it", "ita"], "Italien", "Italian"),
    (&["ja", "jpn"], "Japonais", "Japanese"),
    (&["jv", "jav"], "Javanais", "Javanese"),
    (&["kn", "kan"], "Kannada", "Kannada"),
    (&["kk", "kaz"], "Kazakh", "Kazakh"),
    (&["km", "khm"], "Khmer", "Khmer"),
    (&["rw", "kin"], "Kinyarwanda", "Kinyarwanda"),
    (&["ky", "kir"], "Kirghiz", "Kyrgyz"),
    (&["tlh"], "Klingon", "Klingon"),
    (&["ku", "kur"], "Kurde", "Kurdish"),
    (&["lo", "lao"], "Lao", "Lao"),
    (&["la", "lat"], "Latin", "Latin"),
    (&["lv", "lav"], "Letton", "Latvian"),
    (&["ln", "lin"], "Lingala", "Lingala"),
    (&["lt", "lit"], "Lituanien", "Lithuanian"),
    (&["lg", "lug"], "Louganda", "Ganda"),
    (&["lb", "ltz"], "Luxembourgeois", "Luxembourgish"),
    (&["mk", "mkd", "mac"], "Macédonien", "Macedonian"),
    (&["ms", "msa", "may"], "Malais", "Malay"),
    (&["ml", "mal"], "Malayalam", "Malayalam"),
    (&["mg", "mlg"], "Malgache", "Malagasy"),
    (&["mt", "mlt"], "Maltais", "Maltese"),
    (&["cmn"], "Mandarin", "Mandarin"),
    (&["mi", "mri", "mao"], "Maori", "Māori"),
    (&["mr", "mar"], "Marathi", "Marathi"),
    (&["mn", "mon"], "Mongol", "Mongolian"),
    (&["nl", "nld", "dut"], "Néerlandais", "Dutch"),
    (&["ne", "nep"], "Népalais", "Nepali"),
    (&["no", "nor"], "Norvégien", "Norwegian"),
    (&["nb", "nob"], "Norvégien (bokmål)", "Norwegian Bokmål"),
    (&["nn", "nno"], "Norvégien (nynorsk)", "Norwegian Nynorsk"),
    (&["oc", "oci"], "Occitan", "Occitan"),
    (&["or", "ori"], "Oriya", "Oriya"),
    (&["om", "orm"], "Oromo", "Oromo"),
    (&["os", "oss"], "Ossète", "Ossetian"),
    (&["ug", "uig"], "Ouïghour", "Uyghur"),
    (&["ur", "urd"], "Ourdou", "Urdu"),
    (&["uz", "uzb"], "Ouzbek", "Uzbek"),
    (&["ps", "pus"], "Pachto", "Pashto"),
    (&["pa", "pan"], "Pendjabi", "Punjabi"),
    (&["fa", "fas", "per"], "Persan", "Persian"),
    (&["fil"], "Philippin", "Filipino"),
    (&["pl", "pol"], "Polonais", "Polish"),
    (&["pt", "por"], "Portugais", "Portuguese"),
    (&["qu", "que"], "Quechua", "Quechua"),
    (&["ro", "ron", "rum"], "Roumain", "Romanian"),
    (&["ru", "rus"], "Russe", "Russian"),
    (&["sah"], "Sakha", "Sakha"),
    (&["sm", "smo"], "Samoan", "Samoan"),
    (&["sc", "srd"], "Sarde", "Sardinian"),
    (&["sr", "srp", "scc"], "Serbe", "Serbian"),
    (&["sh", "scr"], "Serbo-croate", "Serbo-Croatian"),
    (&["sn", "sna"], "Shona", "Shona"),
    (&["sk", "slk", "slo"], "Slovaque", "Slovak"),
    (&["sl", "slv"], "Slovène", "Slovenian"),
    (&["so", "som"], "Somalien", "Somali"),
    (&["st", "sot"], "Sotho", "Southern Sotho"),
    (&["sv", "swe"], "Suédois", "Swedish"),
    (&["su", "sun"], "Sundanais", "Sundanese"),
    (&["sw", "swa"], "Swahili", "Swahili"),
    (&["tg", "tgk"], "Tadjik", "Tajik"),
    (&["tl", "tgl"], "Tagalog", "Tagalog"),
    (&["ty", "tah"], "Tahitien", "Tahitian"),
    (&["ta", "tam"], "Tamoul", "Tamil"),
    (&["tt", "tat"], "Tatar", "Tatar"),
    (&["cs", "ces", "cze"], "Tchèque", "Czech"),
    (&["ce", "che"], "Tchétchène", "Chechen"),
    (&["te", "tel"], "Télougou", "Telugu"),
    (&["th", "tha"], "Thaï", "Thai"),
    (&["bo", "bod", "tib"], "Tibétain", "Tibetan"),
    (&["ti", "tir"], "Tigrigna", "Tigrinya"),
    (&["to", "ton"], "Tongan", "Tongan"),
    (&["ts", "tso"], "Tsonga", "Tsonga"),
    (&["tn", "tsn"], "Tswana", "Tswana"),
    (&["tr", "tur"], "Turc", "Turkish"),
    (&["tk", "tuk"], "Turkmène", "Turkmen"),
    (&["uk", "ukr"], "Ukrainien", "Ukrainian"),
    (&["ve", "ven"], "Venda", "Venda"),
    (&["vi", "vie"], "Vietnamien", "Vietnamese"),
    (&["wo", "wol"], "Wolof", "Wolof"),
    (&["xh", "xho"], "Xhosa", "Xhosa"),
    (&["yi", "yid", "ji"], "Yiddish", "Yiddish"),
    (&["yo", "yor"], "Yoruba", "Yoruba"),
    (&["zu", "zul"], "Zoulou", "Zulu"),
    (&["mul"], "Langues multiples", "Multiple Languages"),
    (&["mis"], "Autre langue", "Other Language"),
];

/// Variantes régionales ou d'écriture dont la distinction compte
/// pour choisir une piste (doublage/sous-titres), sous la forme
/// « code canonique-suffixe » en minuscules. Un suffixe absent de
/// cette table retombe sur le nom de la langue de base.
const LANGUAGE_VARIANTS: &[(&str, &str, &str)] = &[
    ("de-at", "Allemand (Autriche)", "German (Austria)"),
    ("de-ch", "Allemand (Suisse)", "German (Switzerland)"),
    ("de-de", "Allemand (Allemagne)", "German (Germany)"),
    ("en-au", "Anglais (Australie)", "English (Australia)"),
    ("en-ca", "Anglais (Canada)", "English (Canada)"),
    ("en-gb", "Anglais (Royaume-Uni)", "English (United Kingdom)"),
    ("en-us", "Anglais (États-Unis)", "English (United States)"),
    ("es-419", "Espagnol (Amérique latine)", "Spanish (Latin America)"),
    ("es-es", "Espagnol (Espagne)", "Spanish (Spain)"),
    ("es-mx", "Espagnol (Mexique)", "Spanish (Mexico)"),
    ("fr-be", "Français (Belgique)", "French (Belgium)"),
    ("fr-ca", "Français (Canada)", "French (Canada)"),
    ("fr-ch", "Français (Suisse)", "French (Switzerland)"),
    ("fr-fr", "Français (France)", "French (France)"),
    ("pt-br", "Portugais (Brésil)", "Portuguese (Brazil)"),
    ("pt-pt", "Portugais (Portugal)", "Portuguese (Portugal)"),
    ("sr-cyrl", "Serbe (cyrillique)", "Serbian (Cyrillic)"),
    ("sr-latn", "Serbe (latin)", "Serbian (Latin)"),
    ("zh-cn", "Chinois simplifié", "Simplified Chinese"),
    ("zh-hans", "Chinois simplifié", "Simplified Chinese"),
    ("zh-hant", "Chinois traditionnel", "Traditional Chinese"),
    ("zh-hk", "Chinois traditionnel", "Traditional Chinese"),
    ("zh-tw", "Chinois traditionnel", "Traditional Chinese"),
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
#[cfg(test)]
fn language_label(raw: &str) -> Option<String> {
    language_label_lang(raw, false)
}

fn language_label_lang(raw: &str, lang_en: bool) -> Option<String> {
    let cleaned = clean_menu_label(raw)?;
    let tag = cleaned.to_ascii_lowercase().replace('_', "-");
    let tag = tag.split(['@', '.']).next().unwrap_or(&tag);
    let mut subtags = tag.split('-');
    let primary = subtags.next().unwrap_or("");
    if matches!(primary, "und" | "zxx") {
        return None;
    }
    let Some((codes, name_fr, name_en)) = LANGUAGES
        .iter()
        .find(|(codes, _, _)| codes.contains(&primary))
    else {
        return Some(cleaned);
    };
    if let Some(suffix) = subtags.next() {
        let variant = format!("{}-{suffix}", codes[0]);
        if let Some((_, variant_fr, variant_en)) = LANGUAGE_VARIANTS
            .iter()
            .find(|(key, _, _)| *key == variant)
        {
            return Some(
                if lang_en { variant_en } else { variant_fr }.to_string(),
            );
        }
    }
    Some(if lang_en { name_en } else { name_fr }.to_string())
}

/// Libellé d'une piste (vidéo/audio/sous-titres, secondaire
/// comprise) depuis les champs libmpv `lang` et `title` :
/// « Langue — Titre » si les deux existent et diffèrent, sinon
/// celui qui existe, sinon `None` (repli générique).
pub fn track_menu_label(lang: Option<&str>, title: Option<&str>) -> Option<String> {
    track_menu_label_lang(lang, title, false)
}

/// Même libellé de piste, nom de langue dans la langue de
/// l'interface ; le titre fourni par le fichier n'est jamais
/// traduit.
pub fn track_menu_label_lang(
    lang: Option<&str>,
    title: Option<&str>,
    lang_en: bool,
) -> Option<String> {
    let lang = lang.and_then(|raw| language_label_lang(raw, lang_en));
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
/// Le titre stocké n'est-il que le nom de fichier (avec ou
/// sans extension, points ou espaces) ? L'historique garde
/// parfois le stem brut « Spider-Man.Brand.New.Day.2026… »
/// sans `.mkv` : sans cette reconnaissance, l'état vide le
/// prenait pour un vrai titre et l'affichait tel quel
/// (capture Redouane 22 déc.). Comparaison normalisée :
/// minuscules, séparateurs `.`/`_`/espaces retirés.
fn title_is_file_name(path: &str, title: &str) -> bool {
    fn norm(s: &str) -> String {
        s.chars()
            .filter(|c| !matches!(c, '.' | '_' | ' ' | '-'))
            .flat_map(|c| c.to_lowercase())
            .collect()
    }
    let file_name = path
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(path);
    let stem = file_name.rsplit_once('.').map(|(s, _)| s).unwrap_or(file_name);
    let t = norm(title);
    !t.is_empty() && (t == norm(file_name) || t == norm(stem))
}

pub fn media_menu_label(path: &str, title: Option<&str>) -> Option<String> {
    // Comparaison sur le titre brut : le nettoyage tronque
    // les longs noms de release et fausserait la détection.
    if let Some(raw) = title {
        if !title_is_file_name(path, raw) {
            if let Some(title) = clean_menu_label(raw) {
                return Some(title);
            }
        }
    }
    file_menu_label(path).or_else(|| title.and_then(clean_menu_label))
}

/// Titre propre de l'état vide (règle 3, mieux qu'IINA qui
/// montre le nom brut) : libellé média nettoyé, puis queue
/// technique de release coupée au premier marqueur connu
/// (langue, résolution, source, codec…). Le titre réel
/// d'un média (différent du nom de fichier) n'est jamais
/// tronqué : « Multi » dans un vrai titre reste. Année et
/// épisode SxxExx, avant le marqueur, sont conservés.
/// Jeton durée collée au nom (« 1h48min », « 108min »,
/// « 2h05 ») : forme stricte chiffres + h/min pour ne
/// jamais couper un vrai mot du titre.
fn is_duration_token(low: &str) -> bool {
    let core = low.strip_suffix("min").unwrap_or(low);
    match core.split_once('h') {
        Some((h, rest)) => !h.is_empty()
            && h.chars().all(|c| c.is_ascii_digit())
            && (rest.is_empty()
                || rest.chars().all(|c| c.is_ascii_digit())),
        None => low.ends_with("min")
            && core.len() >= 2
            && core.chars().all(|c| c.is_ascii_digit()),
    }
}

pub fn clean_media_label(path: &str, title: Option<&str>) -> Option<String> {
    let label = media_menu_label(path, title)?;
    let from_file = title
        .map(|t| title_is_file_name(path, t))
        .unwrap_or(true);
    if !from_file {
        // Titre libmpv dérivé du fichier (« Clayface 2026
        // 1h48min », capture 23 déc. 15 h) : la durée
        // collée en queue part, le reste du vrai titre
        // n'est jamais tronqué.
        let mut tokens: Vec<&str> = label.split(' ').collect();
        while tokens.len() > 1
            && is_duration_token(
                &tokens[tokens.len() - 1].to_ascii_lowercase())
        {
            tokens.pop();
        }
        return clean_menu_label(&tokens.join(" ")).or(Some(label));
    }
    const MARKERS: &[&str] = &[
        "multi", "vff", "vf", "vostfr", "vo", "truefrench", "french",
        "webrip", "web", "bluray", "bdrip", "brrip", "hdrip", "dvdrip",
        "hdtv", "remux", "av1", "x264", "x265", "h264", "h265", "hevc",
        "eac3", "ac3", "dts", "aac", "10bits", "10bit", "hdr", "hdr10",
        "dolby", "atmos", "repack", "proper", "internal", "limited",
        "dual", "ddp2", "ddp5", "dd5", "cr", "amzn", "nf", "dsnp",
    ];
    let mut kept: Vec<&str> = Vec::new();
    for token in label.split(' ') {
        let low = token.to_ascii_lowercase();
        let resolution = low.len() >= 4
            && low.ends_with('p')
            && low[..low.len() - 1].chars().all(|c| c.is_ascii_digit());
        // Durée collée au nom (« 1h48min », « 108min »,
        // « 2h05 ») : queue technique, jamais dans le
        // titre (capture Redouane 23 déc. 2026, barre
        // haute « Clayface 2026 1h48min » façon pas
        // IINA). Forme stricte chiffres + h/min pour ne
        // jamais couper un vrai mot du titre.
        let duration_token = is_duration_token(&low);
        let head = low.split('-').next().unwrap_or(&low);
        if !kept.is_empty()
            && (resolution || duration_token || MARKERS.contains(&low.as_str()) || MARKERS.contains(&head))
        {
            break;
        }
        kept.push(token);
    }
    clean_menu_label(&kept.join(" ")).or(Some(label))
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
    lang_en: bool,
) -> Vec<MenuItem> {
    numbered_disabled(
        id_prefix, label_prefix, empty_label, count,
        current, labels, &[], lang_en)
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
    lang_en: bool,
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
                if lang_en {
                    format!("{label} (not found)")
                } else {
                    format!("{label} (introuvable)")
                }
            } else {
                label
            };
            MenuItem::new(&format!("{id_prefix}.{}", index + 1), label)
                .enabled(!absent)
                .checked(current == Some(index))
        })
        .collect()
}

/// Libellé anglais d'un élément statique, par id stable.
/// `None` = libellé dynamique ou déjà universel, traité par
/// [`translate_menu_item_en`] ou laissé tel quel (nom de
/// fichier ou de piste fourni par l'utilisateur).
fn menu_label_en(id: &str) -> Option<&'static str> {
    Some(match id {
        "fichier.ouvrir" => "Open File…",
        "fichier.ouvrir_url" => "Open URL…",
        "fichier.ouvrir_nouvelle_fenetre" => "Open in New Window…",
        "fichier.recent" => "Recent Files",
        "fichier.recent.vider" => "Clear List",
        "sous_titres.ajouter_fichier" => "Add Subtitle…",
        "sous_titres.piste" => "Subtitle",
        "sous_titres.piste.aucune" | "sous_titres.secondaire.aucune" => "<None>",
        "sous_titres.secondaire" => "Secondary Subtitle",
        "sous_titres.masquer" => "Show Subtitles",
        "sous_titres.masquer_secondaire" => "Show Secondary Subtitles",
        "panneau.reglages_rapides" => "Quick Settings",
        "lecture.panneau_playlist" => "Playlist",
        "video.plein_ecran" => "Full Screen",
        "video.flotter" => "Always on Top",
        "fenetre.mini" => "Mini Player",
        "lecture.capture" => "Take Screenshot",
        "lecture.boucle_ab" => "A-B Loop",
        "lecture.image_suivante" => "Next Frame",
        "lecture.image_precedente" => "Previous Frame",
        "fenetre.inspecteur" => "Media Info",
        "pandia.raccourcis" => "Keyboard Shortcuts",
        "pandia.preferences" => "Preferences…",
        _ => return None,
    })
}

/// Traduit un élément et sa cascade en anglais, par id et
/// modèles dynamiques exacts seulement. Les libellés fournis
/// par l'utilisateur ou le fichier restent intacts.
fn translate_menu_item_en(item: &mut MenuItem) {
    if let Some(label) = menu_label_en(&item.id) {
        item.label = label.to_string();
    } else {
        let id = item.id.as_str();
        let label = item.label.as_str();
        let translated = match id {
            "lecture.pause" => Some(
                if label == "Lire" { "Play" } else { "Pause" }.to_string(),
            ),
            _ => None,
        };
        if let Some(translated) = translated {
            item.label = translated;
        }
    }
    if let Some(shortcut) = &mut item.shortcut {
        *shortcut = shortcut
            .replace("Maj+Droite", "Shift+Right")
            .replace("Maj+Gauche", "Shift+Left")
            .replace("Maj+", "Shift+")
            .replace("Espace", "Space");
    }
    for child in &mut item.submenu {
        translate_menu_item_en(child);
    }
}

fn translate_menus_en(menus: &mut [Menu]) {
    // Le menu unique garde son libellé « Menu », identique
    // dans les deux langues ; seules les entrées changent.
    for menu in menus {
        for item in &mut menu.items {
            translate_menu_item_en(item);
        }
    }
}


/// Sous-menu des fichiers récents : libellés réels,
/// séparateur, « Vider la liste » (grisé si vide). Les
/// récents sont des actions, pas des choix : pas de coche.
fn recents_submenu(ctx: &MenuContext) -> Vec<MenuItem> {
    let mut recents = numbered(
        "fichier.recent",
        if ctx.lang_en { "Recent Item" } else { "Élément récent" },
        if ctx.lang_en { "No Recent Items" } else { "Aucun élément récent" },
        ctx.recent_count,
        None,
        &ctx.recent_labels,
        ctx.lang_en,
    );
    for item in &mut recents {
        item.checked = None;
    }
    recents.push(MenuItem::separator("fichier.recent.sep"));
    recents.push(
        MenuItem::new("fichier.recent.vider", "Vider la liste")
            .enabled(ctx.recent_count > 0),
    );
    recents
}

/// Sous-menu des pistes de sous-titres, principale ou
/// secondaire : « <Aucune> » en tête, puis les pistes
/// numérotées aux libellés réels, coche sur la courante.
/// Sans piste, « <Aucune> » seul, pas de placeholder en
/// double.
fn subtitle_tracks_submenu(
    ctx: &MenuContext,
    media: bool,
    secondary: bool,
) -> Vec<MenuItem> {
    let (prefix, current, enabled) = if secondary {
        (
            "sous_titres.secondaire",
            ctx.current_secondary_subtitle_track,
            media && ctx.subtitle_track_count > 0,
        )
    } else {
        (
            "sous_titres.piste",
            ctx.current_subtitle_track,
            media,
        )
    };
    let mut pistes = vec![
        MenuItem::new(&format!("{prefix}.aucune"), "<Aucune>")
            .enabled(enabled)
            .checked(current.is_none()),
    ];
    if ctx.subtitle_track_count > 0 {
        pistes.extend(
            numbered(
                prefix,
                if ctx.lang_en { "Track" } else { "Piste" },
                if ctx.lang_en {
                    "No Subtitle Tracks"
                } else {
                    "Aucune piste de sous-titres"
                },
                ctx.subtitle_track_count,
                current,
                &ctx.subtitle_track_labels,
                ctx.lang_en,
            )
            .into_iter()
            .map(|item| item.enabled(enabled)),
        );
    }
    pistes
}

/// Construit le menu unique plat, dans l'ordre relevé
/// chez Nami : lecture/pause, ouverture (fichier, URL,
/// nouvelle fenêtre, récents), sous-titres (ajout,
/// piste, secondaire, affichage), réglages rapides,
/// playlist, plein écran, toujours au premier plan,
/// mini-lecteur, capture, boucle A-B, image suivante et
/// précédente, infos média, raccourcis, préférences.
/// Le bouton « Menu » et le clic droit vidéo affichent
/// exactement cette liste (voir `context_menu.rs`) ;
/// géométrie Pandia actuelle gardée (rayons 8/4,
/// aucune dimension de menu publiée chez Nami).
/// Raccourcis affichés alignés Nami quand ils existent
/// sans conflit : Ctrl+O, Ctrl+U, Ctrl+I,
/// Maj+Ctrl+K/S/P/M, Ctrl+,, F11.
pub fn build_menus(ctx: &MenuContext) -> Vec<Menu> {
    let media = ctx.has_media;
    let has_subtitles = media && ctx.subtitle_track_count > 0;
    let mut items = vec![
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
        MenuItem::separator("menu.sep.1"),
        MenuItem::new("fichier.ouvrir", "Ouvrir un fichier…")
            .shortcut("Ctrl+O"),
        MenuItem::new("fichier.ouvrir_url", "Ouvrir une URL…")
            .shortcut("Ctrl+U"),
        MenuItem::new(
            "fichier.ouvrir_nouvelle_fenetre",
            "Ouvrir dans une nouvelle fenêtre…",
        )
        .shortcut("Maj+Ctrl+O"),
        MenuItem::new("fichier.recent", "Fichiers récents")
            .enabled(ctx.recent_count > 0)
            .submenu(recents_submenu(ctx)),
        MenuItem::separator("menu.sep.2"),
        MenuItem::new(
            "sous_titres.ajouter_fichier",
            "Ajouter un sous-titre…",
        )
        .enabled(media),
        MenuItem::new("sous_titres.piste", "Sous-titre")
            .enabled(media)
            .submenu(subtitle_tracks_submenu(ctx, media, false)),
        MenuItem::new(
            "sous_titres.secondaire",
            "Sous-titre secondaire",
        )
        .enabled(has_subtitles)
        .submenu(subtitle_tracks_submenu(ctx, media, true)),
        // Affichage basculé, coché = affiché (le dispatch
        // existant inverse la visibilité libmpv).
        MenuItem::new(
            "sous_titres.masquer",
            "Afficher les sous-titres",
        )
        .enabled(has_subtitles)
        .checked(!ctx.hide_subtitles),
        MenuItem::new(
            "sous_titres.masquer_secondaire",
            "Afficher les sous-titres secondaires",
        )
        .enabled(has_subtitles)
        .checked(!ctx.hide_secondary_subtitles),
        MenuItem::separator("menu.sep.3"),
        MenuItem::new(
            "panneau.reglages_rapides",
            "Réglages rapides",
        )
        .shortcut("Maj+Ctrl+S")
        .checked(ctx.settings_sidebar.is_some()),
        MenuItem::new("lecture.panneau_playlist", "Playlist")
            .shortcut("Maj+Ctrl+P")
            .checked(ctx.playlist_sidebar == Some(Sidebar::Playlist)),
        MenuItem::separator("menu.sep.4"),
        // Pas de plein écran depuis le carré musique ; en
        // mini il reste possible.
        MenuItem::new("video.plein_ecran", "Plein écran")
            .shortcut("F11")
            .enabled(media && !ctx.music_mode)
            .checked(ctx.fullscreen),
        // Musique/mini flottent déjà toujours : le réglage
        // utilisateur est grisé sous la présentation,
        // coché effectif.
        MenuItem::new(
            "video.flotter",
            "Toujours au premier plan",
        )
        .enabled(!ctx.music_mode && !ctx.mini)
        .checked(ctx.always_on_top || ctx.music_mode || ctx.mini),
        MenuItem::new("fenetre.mini", "Mini-lecteur")
            .shortcut("Maj+Ctrl+M")
            .checked(ctx.mini),
        MenuItem::separator("menu.sep.5"),
        MenuItem::new(
            "lecture.capture",
            "Prendre une capture d’écran",
        )
        .enabled(media),
        MenuItem::new("lecture.boucle_ab", "Boucle A-B")
            .enabled(media)
            .checked(ctx.loop_ab),
        MenuItem::new("lecture.image_suivante", "Image suivante")
            .enabled(media),
        MenuItem::new(
            "lecture.image_precedente",
            "Image précédente",
        )
        .enabled(media),
        MenuItem::separator("menu.sep.6"),
        MenuItem::new("fenetre.inspecteur", "Infos média")
            .shortcut("Ctrl+I")
            .checked(ctx.inspector_open),
        MenuItem::new("pandia.raccourcis", "Raccourcis clavier")
            .shortcut("Maj+Ctrl+K"),
        MenuItem::new("pandia.preferences", "Préférences…")
            .shortcut("Ctrl+,"),
    ];
    let mut menus = vec![Menu::new("menu", "Menu", std::mem::take(&mut items))];
    if ctx.lang_en {
        translate_menus_en(&mut menus);
    }
    menus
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
    fn menu_unique_plat_ordre_nami() {
        // Un seul menu, liste plate dans l'ordre relevé
        // chez Nami, séparateurs entre groupes. Aucune
        // famille, aucun parent hors récents/sous-titres.
        let menus = build_menus(&media_ctx());
        assert_eq!(menus.len(), 1);
        assert_eq!(menus[0].id, "menu");
        assert_eq!(menus[0].label, "Menu");
        let ids: Vec<&str> = menus[0]
            .items
            .iter()
            .filter(|item| !item.separator)
            .map(|item| item.id.as_str())
            .collect();
        assert_eq!(
            ids,
            [
                "lecture.pause",
                "fichier.ouvrir",
                "fichier.ouvrir_url",
                "fichier.ouvrir_nouvelle_fenetre",
                "fichier.recent",
                "sous_titres.ajouter_fichier",
                "sous_titres.piste",
                "sous_titres.secondaire",
                "sous_titres.masquer",
                "sous_titres.masquer_secondaire",
                "panneau.reglages_rapides",
                "lecture.panneau_playlist",
                "video.plein_ecran",
                "video.flotter",
                "fenetre.mini",
                "lecture.capture",
                "lecture.boucle_ab",
                "lecture.image_suivante",
                "lecture.image_precedente",
                "fenetre.inspecteur",
                "pandia.raccourcis",
                "pandia.preferences",
            ]
        );
        for entry in &menus[0].items {
            if !entry.submenu.is_empty() {
                assert!(
                    matches!(
                        entry.id.as_str(),
                        "fichier.recent"
                            | "sous_titres.piste"
                            | "sous_titres.secondaire"
                    ),
                    "parent hors Nami : {}",
                    entry.id
                );
            }
        }
        // Entrées supprimées du menu (absentes de Nami) :
        // familles Édition/Plugin/Aide, Services, Masquer,
        // favori, aller à, heure, tailles de fenêtre…
        for absent in [
            "edition.coller",
            "plugin.gerer",
            "aide.aide",
            "pandia.services",
            "pandia.masquer",
            "pandia.a_propos",
            "pandia.quitter",
            "lecture.favori",
            "lecture.aller_a",
            "lecture.afficher_heure",
            "video.taille_normale",
            "video.format",
            "audio.piste",
            "fichier.historique",
            "fichier.supprimer",
            "lecture.playlist",
            "lecture.chapitres",
        ] {
            assert!(
                find_item(&menus, absent).is_none(),
                "{absent} ne doit plus être dans le menu"
            );
        }
    }

    #[test]
    fn menus_anglais_sans_toucher_aux_noms_utilisateur() {
        let mut ctx = media_ctx();
        ctx.lang_en = true;
        ctx.paused = true;
        ctx.recent_count = 2;
        ctx.recent_labels = vec![Some("Mon film".into()), None];
        let menus = build_menus(&ctx);
        assert_eq!(menus[0].label, "Menu");
        for (id, expected) in [
            ("lecture.pause", "Play"),
            ("fichier.ouvrir", "Open File…"),
            ("fichier.ouvrir_url", "Open URL…"),
            ("fichier.recent", "Recent Files"),
            ("fichier.recent.2", "Recent Item 2"),
            ("sous_titres.ajouter_fichier", "Add Subtitle…"),
            ("sous_titres.piste", "Subtitle"),
            ("sous_titres.piste.aucune", "<None>"),
            ("sous_titres.masquer", "Show Subtitles"),
            ("panneau.reglages_rapides", "Quick Settings"),
            ("lecture.panneau_playlist", "Playlist"),
            ("video.plein_ecran", "Full Screen"),
            ("video.flotter", "Always on Top"),
            ("fenetre.mini", "Mini Player"),
            ("lecture.capture", "Take Screenshot"),
            ("fenetre.inspecteur", "Media Info"),
            ("pandia.raccourcis", "Keyboard Shortcuts"),
            ("pandia.preferences", "Preferences…"),
        ] {
            assert_eq!(item(&menus, id).label, expected, "{id}");
        }
        // Nom réel intact, même français.
        assert_eq!(item(&menus, "fichier.recent.1").label, "Mon film");
        assert_eq!(
            item(&menus, "lecture.pause").shortcut.as_deref(),
            Some("Space")
        );
        assert_eq!(
            item(&menus, "panneau.reglages_rapides")
                .shortcut
                .as_deref(),
            Some("Shift+Ctrl+S")
        );
        // Français strictement inchangé.
        ctx.lang_en = false;
        let fr = build_menus(&ctx);
        assert_eq!(item(&fr, "lecture.pause").label, "Lire");
        assert_eq!(
            item(&fr, "lecture.pause").shortcut.as_deref(),
            Some("Espace")
        );
        assert_eq!(
            item(&fr, "panneau.reglages_rapides")
                .shortcut
                .as_deref(),
            Some("Maj+Ctrl+S")
        );
    }

    #[test]
    fn noms_de_langues_de_pistes_en_anglais() {
        assert_eq!(
            track_menu_label_lang(Some("fra"), Some("Forcés"), true).as_deref(),
            Some("French — Forcés")
        );
        assert_eq!(
            track_menu_label_lang(Some("en-US"), None, true).as_deref(),
            Some("English (United States)")
        );
        assert_eq!(
            track_menu_label_lang(Some("zh-Hans"), None, true).as_deref(),
            Some("Simplified Chinese")
        );
        assert_eq!(
            track_menu_label_lang(Some("fra"), Some("Forcés"), false).as_deref(),
            Some("Français — Forcés")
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
            "sous_titres.ajouter_fichier",
            "sous_titres.piste",
            "sous_titres.secondaire",
            "sous_titres.masquer",
            "lecture.capture",
            "lecture.boucle_ab",
            "lecture.image_suivante",
            "lecture.image_precedente",
            "video.plein_ecran",
            "fichier.recent",
        ] {
            assert!(!item(&menus, id).enabled, "{id} devrait être grisé");
        }
        for id in [
            "fichier.ouvrir",
            "fichier.ouvrir_url",
            "fichier.ouvrir_nouvelle_fenetre",
            "panneau.reglages_rapides",
            "lecture.panneau_playlist",
            "video.flotter",
            "fenetre.mini",
            "fenetre.inspecteur",
            "pandia.raccourcis",
            "pandia.preferences",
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
        assert!(item(&menus, "lecture.capture").enabled);
        ctx.paused = true;
        let menus = build_menus(&ctx);
        assert_eq!(item(&menus, "lecture.pause").label, "Lire");
    }

    #[test]
    fn coches_derivees_du_contexte() {
        let mut ctx = media_ctx();
        ctx.fullscreen = true;
        ctx.mini = true;
        ctx.loop_ab = true;
        ctx.always_on_top = true;
        ctx.inspector_open = true;
        ctx.current_secondary_subtitle_track = Some(1);
        // Deux sidebars simultanées : la coche playlist
        // coexiste avec la coche réglages rapides.
        ctx.settings_sidebar = Some(Sidebar::Audio);
        ctx.playlist_sidebar = Some(Sidebar::Playlist);
        let menus = build_menus(&ctx);
        for id in [
            "video.plein_ecran",
            "fenetre.mini",
            "lecture.boucle_ab",
            "video.flotter",
            "fenetre.inspecteur",
            "panneau.reglages_rapides",
            "lecture.panneau_playlist",
            "sous_titres.piste.1",
            "sous_titres.secondaire.2",
            // Affiché = coché.
            "sous_titres.masquer",
            "sous_titres.masquer_secondaire",
        ] {
            assert_eq!(item(&menus, id).checked, Some(true), "{id} coché");
        }
        for id in [
            "sous_titres.piste.aucune",
            "sous_titres.secondaire.aucune",
        ] {
            assert_eq!(item(&menus, id).checked, Some(false), "{id} décoché");
        }
        // Masqué = décoché, libellé « Afficher » inchangé.
        ctx.hide_subtitles = true;
        ctx.hide_secondary_subtitles = true;
        let menus = build_menus(&ctx);
        assert_eq!(
            item(&menus, "sous_titres.masquer").checked,
            Some(false)
        );
        assert_eq!(
            item(&menus, "sous_titres.masquer_secondaire").checked,
            Some(false)
        );
        // Une action simple n'a pas de coche.
        assert_eq!(item(&menus, "fichier.ouvrir").checked, None);
    }

    #[test]
    fn sous_menus_dynamiques_selon_compteurs() {
        let mut ctx = media_ctx();
        ctx.recent_count = 2;
        let menus = build_menus(&ctx);
        // <Aucune> + 2 pistes, principale et secondaire.
        assert_eq!(item(&menus, "sous_titres.piste").submenu.len(), 3);
        assert_eq!(item(&menus, "sous_titres.secondaire").submenu.len(), 3);
        // 2 récents + séparateur + vider.
        assert_eq!(item(&menus, "fichier.recent").submenu.len(), 4);
        assert!(item(&menus, "fichier.recent.vider").enabled);

        let menus = build_menus(&MenuContext::default());
        assert!(!item(&menus, "fichier.recent").enabled);
        assert!(!item(&menus, "fichier.recent.vider").enabled);
        assert!(!item(&menus, "fichier.recent.aucun").enabled);
        // Sans piste : <Aucune> seul, pas de placeholder double.
        assert_eq!(item(&menus, "sous_titres.piste").submenu.len(), 1);
        assert_eq!(item(&menus, "sous_titres.secondaire").submenu.len(), 1);
    }

    #[test]
    fn musique_et_mini_grisent_plein_ecran_et_premier_plan() {
        // Musique : pas de plein écran, premier plan
        // effectif coché mais grisé (présentation forcée).
        let mut ctx = media_ctx();
        ctx.music_mode = true;
        let menus = build_menus(&ctx);
        assert!(!item(&menus, "video.plein_ecran").enabled);
        assert!(!item(&menus, "video.flotter").enabled);
        assert_eq!(item(&menus, "video.flotter").checked, Some(true));
        // Mini : plein écran possible, premier plan forcé.
        let mut ctx = media_ctx();
        ctx.mini = true;
        let menus = build_menus(&ctx);
        assert!(item(&menus, "video.plein_ecran").enabled);
        assert!(!item(&menus, "video.flotter").enabled);
        assert_eq!(item(&menus, "fenetre.mini").checked, Some(true));
    }

    #[test]
    fn libelles_reels_injectes_partout() {
        let mut ctx = media_ctx();
        ctx.recent_count = 2;
        ctx.recent_labels = vec![
            media_menu_label(r"D:\Films\Mon_Film.2024.mkv", Some("Mon_Film.2024.mkv")),
            media_menu_label("/home/x/Autre.mp4", Some("Titre réel")),
        ];
        ctx.subtitle_track_labels = vec![
            track_menu_label(Some("fr"), Some("Forcés")),
            track_menu_label(Some("en"), Some("SDH")),
        ];
        let menus = build_menus(&ctx);
        assert_eq!(item(&menus, "fichier.recent.1").label, "Mon Film 2024");
        assert_eq!(item(&menus, "fichier.recent.2").label, "Titre réel");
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
        assert_eq!(item(&menus, "sous_titres.piste.1").label, "Piste 1");
        assert_eq!(item(&menus, "sous_titres.secondaire.1").label, "Piste 1");
        // Libellés plus courts que le compteur : repli sur le reste.
        ctx.subtitle_track_labels = vec![Some("Français".into())];
        let menus = build_menus(&ctx);
        assert_eq!(item(&menus, "sous_titres.piste.1").label, "Français");
        assert_eq!(item(&menus, "sous_titres.piste.2").label, "Piste 2");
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
        ctx.subtitle_track_count = 3;
        ctx.subtitle_track_labels = vec![
            track_menu_label(Some("fra"), None),
            track_menu_label(Some("fr"), None),
            track_menu_label(Some("eng"), None),
        ];
        ctx.recent_count = 2;
        let long = "Film ".repeat(30);
        ctx.recent_labels = vec![Some(long.clone()), Some(long)];
        let menus = build_menus(&ctx);
        assert_eq!(item(&menus, "sous_titres.piste.1").label, "Français (1)");
        assert_eq!(item(&menus, "sous_titres.piste.2").label, "Français (2)");
        assert_eq!(item(&menus, "sous_titres.piste.3").label, "Anglais");
        for id in ["fichier.recent.1", "fichier.recent.2"] {
            let label = &item(&menus, id).label;
            assert!(
                label.chars().count() <= MAX_MENU_LABEL_CHARS,
                "{id} borné : {label}"
            );
        }
        assert!(item(&menus, "fichier.recent.1").label.ends_with(" (1)"));
        assert!(item(&menus, "fichier.recent.2").label.ends_with(" (2)"));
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
        // Titre propre : queue technique coupée, année/épisode
        // gardés, vrai titre jamais tronqué.
        assert_eq!(
            clean_media_label(
                r"D:\dev\multimedia\Clayface.2026.MULTi.VFF.1080p.WEBRip.10bits.EAC3.5.1.AV1-MonoDiSC.mkv",
                Some("Clayface.2026.MULTi.VFF.1080p.WEBRip.10bits.EAC3.5.1.AV1-MonoDiSC.mkv"),
            ).as_deref(),
            Some("Clayface 2026")
        );
        assert_eq!(
            clean_media_label(
                "/x/Hunter.x.Hunter.2011.S01E03.Rivals.x.In.x.Survival.REPACK.1080p.CR.WEB-DL.DUAL.DDP2.0.H.264-Kitsune.mkv",
                None,
            ).as_deref(),
            Some("Hunter x Hunter 2011 S01E03 Rivals x In x Survival")
        );
        // Titre historique = stem brut sans extension :
        // reconnu comme nom de fichier, pas vrai titre.
        assert_eq!(
            clean_media_label(
                r"D:\dev\multimedia\Spider-Man.Brand.New.Day.2026.MULTi.VFF.1080p.WEBRip.10bits.EAC3.5.1.AV1-MonoDiSC.mkv",
                Some("Spider-Man.Brand.New.Day.2026.MULTi.VFF.1080p.WEBRip.10bits.EAC3.5.1.AV1-MonoDiSC"),
            ).as_deref(),
            Some("Spider-Man Brand New Day 2026")
        );
        assert_eq!(
            clean_media_label(
                r"D:\dev\multimedia\Hunter.x.Hunter.2011.S01E03.Rivals.x.In.x.Survival.REPACK.1080p.CR.WEB-DL.DUAL.DDP2.0.H.264-Kitsune.mkv",
                Some("Hunter.x.Hunter.2011.S01E03.Rivals.x.In.x.Survival.REPACK.1080p.CR.WEB-DL.DUAL.DDP2.0.H.264-Kitsune"),
            ).as_deref(),
            Some("Hunter x Hunter 2011 S01E03 Rivals x In x Survival")
        );
        assert_eq!(
            clean_media_label("/x/film.mkv", Some("Multi le film")).as_deref(),
            Some("Multi le film")
        );
        // Durée collée au nom : coupée comme la queue
        // technique, titre propre seul.
        assert_eq!(
            clean_media_label(
                r"D:\Films\Clayface.2026.1h48min.MULTi.1080p.WEBRip.mkv",
                None,
            ).as_deref(),
            Some("Clayface 2026")
        );
        assert_eq!(
            clean_media_label("/x/Mon Film 108min 1080p.mkv", None).as_deref(),
            Some("Mon Film")
        );
        assert_eq!(
            clean_media_label(
                r"D:\Films\Clayface.2026.MULTi.1080p.WEBRip.mkv",
                Some("Clayface 2026 1h48min"),
            ).as_deref(),
            Some("Clayface 2026")
        );
        // Vrai mot ressemblant : jamais coupé.
        assert_eq!(
            clean_media_label("/x/Min le film.mkv", None).as_deref(),
            Some("Min le film")
        );
        assert_eq!(
            clean_media_label("/x/Gerudo Valley - The Legend of Zelda Ocarina Of Time.mp3", None)
                .as_deref(),
            Some("Gerudo Valley - The Legend of Zelda Ocarina Of Time")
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
        for (codes, name, name_en) in LANGUAGES {
            assert!(!name.is_empty() && !name_en.is_empty());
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
                assert_eq!(
                    language_label_lang(code, true).as_deref(),
                    Some(*name_en),
                    "code {code} en anglais"
                );
            }
        }
        // Chaque variante régionale vise une langue de la table et
        // se reconnaît sous sa forme canonique.
        for (key, name, name_en) in LANGUAGE_VARIANTS {
            let primary = key.split('-').next().unwrap();
            assert!(
                LANGUAGES.iter().any(|(codes, _, _)| codes[0] == primary),
                "variante orpheline : {key}"
            );
            assert_eq!(language_label(key).as_deref(), Some(*name), "{key}");
            assert_eq!(
                language_label_lang(key, true).as_deref(),
                Some(*name_en),
                "{key} en anglais"
            );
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
    fn raccourcis_affiches_et_separateurs() {
        // Raccourcis alignés Nami, affichés tels quels.
        let menus = build_menus(&media_ctx());
        for (id, expected) in [
            ("fichier.ouvrir", "Ctrl+O"),
            ("fichier.ouvrir_url", "Ctrl+U"),
            ("panneau.reglages_rapides", "Maj+Ctrl+S"),
            ("lecture.panneau_playlist", "Maj+Ctrl+P"),
            ("fenetre.mini", "Maj+Ctrl+M"),
            ("video.plein_ecran", "F11"),
            ("fenetre.inspecteur", "Ctrl+I"),
            ("pandia.raccourcis", "Maj+Ctrl+K"),
            ("pandia.preferences", "Ctrl+,"),
        ] {
            assert_eq!(
                item(&menus, id).shortcut.as_deref(),
                Some(expected),
                "{id}"
            );
        }
        // La capture ne porte plus Maj+Ctrl+S (réglages
        // rapides chez Nami) : aucun doublon affiché.
        assert_eq!(item(&menus, "lecture.capture").shortcut, None);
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
