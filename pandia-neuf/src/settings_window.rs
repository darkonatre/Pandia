//! Fenêtre Réglages séparée remodelée Nami (règle n°1,
//! valeurs relevées seules, aucun code/asset GPL) :
//! fenêtre 900×640, navigation gauche 210, liste
//! continue sans cartes ni séparateurs, aucune
//! recherche et aucune description par réglage
//! (absentes de Nami, retirées avec leur modèle).
//! La fenêtre Slint affiche les lignes de la page
//! choisie et renvoie les gestes ; chaque champ porte
//! son identifiant stable. Application immédiate
//! gardée : pas d'enregistrement explicite, qui
//! casserait le modèle de tout le logiciel.

use std::path::{Path, PathBuf};

use crate::panels::Preferences;

/// Dimensions Nami relevées : fenêtre 900×640,
/// navigation gauche 210. Minimum Pandia assez large
/// pour garder navigation + contenu lisibles.
pub const SETTINGS_WINDOW_W: f32 = 900.0;
pub const SETTINGS_WINDOW_H: f32 = 640.0;
pub const SETTINGS_WINDOW_MIN_W: f32 = 720.0;
pub const SETTINGS_WINDOW_MIN_H: f32 = 480.0;

/// Index de la catégorie Configuration mpv (7e des
/// sept catégories façon Nami), où vivent aussi les
/// champs raccourcis : Maj+Ctrl+K et l'entrée menu
/// ouvrent les Réglages directement dessus.
pub const SETTINGS_PAGE_MPV: usize = 6;

/// Une ligne affichée dans la fenêtre Réglages : en-tête
/// de section (`field_id` absent) ou champ réel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsDisplayRow {
    pub header: Option<String>,
    pub field_id: Option<String>,
    pub page_index: usize,
    pub page_title: String,
    pub section_title: String,
}

impl SettingsDisplayRow {
    fn header(
        label: String,
        page_index: usize,
        page_title: &str,
        section_title: &str,
    ) -> Self {
        Self {
            header: Some(label),
            field_id: None,
            page_index,
            page_title: page_title.to_string(),
            section_title: section_title.to_string(),
        }
    }

    fn field(
        field_id: &str,
        page_index: usize,
        page_title: &str,
        section_title: &str,
    ) -> Self {
        Self {
            header: None,
            field_id: Some(field_id.to_string()),
            page_index,
            page_title: page_title.to_string(),
            section_title: section_title.to_string(),
        }
    }
}


/// Champs dossier qui portent un bouton « Parcourir… »,
/// et eux seuls : captures d'écran et paquets de mise
/// à jour. Les autres champs texte gardent l'édition
/// texte seule, sans bouton en doublon.
/// Ligne d'action « Vérifier maintenant » des
/// Préférences façon Nami : section Mises à jour de la
/// page Général, juste après l'interrupteur de
/// vérification automatique, bouton puis statut de
/// version. Ce n'est pas un champ du modèle : aucun
/// réglage stocké, le clic part vers le même geste
/// manuel que l'entrée de menu.
pub const CHECK_UPDATES_NOW_ID: &str =
    "general.check_updates_now";

/// Libellé du bouton dans la langue de l'interface :
/// « Check now » chez Nami, « Vérifier maintenant »
/// en français Pandia.
pub fn check_updates_now_label(lang_en: bool) -> &'static str {
    if lang_en { "Check now" } else { "Vérifier maintenant" }
}

/// Ligne d'action yt-dlp façon Nami : page Vidéo en
/// ligne, statut version/chemin puis bouton
/// « Télécharger / mettre à jour yt-dlp » et
/// progression, avant le choix Qualité. Pas un champ
/// du modèle : aucun réglage stocké.
pub const YTDLP_INSTALL_ID: &str = "network.ytdlp_install";

/// Libellé du bouton : « Download / update yt-dlp »
/// chez Nami, français Pandia sinon.
pub fn ytdlp_install_label(lang_en: bool) -> &'static str {
    if lang_en {
        "Download / update yt-dlp"
    } else {
        "Télécharger / mettre à jour yt-dlp"
    }
}

pub const BROWSE_FOLDER_FIELD_IDS: [&str; 2] = [
    "general.update_folder",
    "general.screenshot_folder",
];

/// Glyphe dessiné de chaque catégorie Réglages, par
/// identifiant stable de page : réordonner ou ajouter
/// une page ne peut pas décaler les icônes des autres.
/// Page inconnue = engrenage général, jamais un symbole
/// texte ni une ligne sans glyphe.
pub fn category_icon_kind(page_id: &str) -> i32 {
    match page_id {
        "interface" => 1,
        "screenshots" => 2,
        "subtitles" => 4,
        "mpv" => 7,
        "windows" => 8,
        "network" => 9,
        _ => 0,
    }
}

/// Titre de catégorie Réglages dans la langue de
/// l'interface, par identifiant stable de page comme
/// les glyphes : réordonner les pages ne décale pas les
/// libellés. Page inconnue = titre français d'origine,
/// jamais un libellé inventé ; français inchangé.
pub fn page_title_lang<'a>(
    page_id: &str,
    fr_title: &'a str,
    lang_en: bool,
) -> &'a str {
    if !lang_en {
        return fr_title;
    }
    match page_id {
        "general" => "General",
        "interface" => "Interface",
        "subtitles" => "Subtitles",
        "screenshots" => "Screenshots",
        "network" => "Online video (yt-dlp)",
        "windows" => "Windows integration",
        "mpv" => "mpv configuration",
        _ => fr_title,
    }
}

/// Titre de section Réglages en anglais. Les titres de
/// section n'ont pas d'identifiant stable : la table
/// couvre tous les titres du modèle (test de couverture
/// ci-dessous), un titre futur inconnu passe tel quel
/// plutôt que d'être mal traduit. Même titre français
/// sur deux pages (Apparence, Lecture) = même anglais.
pub fn section_title_lang(fr_title: &str, lang_en: bool) -> &str {
    if !lang_en {
        return fr_title;
    }
    match fr_title {
        "Lecture" => "Playback",
        "Liste de lecture" => "Playlist",
        "Fichiers" => "Files",
        "Mises à jour" => "Updates",
        "Apparence" => "Appearance",
        "Contrôles à l'écran" => "On-Screen Controller",
        "Affichage à l'écran (OSD)" => "On-Screen Display (OSD)",
        "Miniatures" => "Thumbnails",
        "Panneau latéral" => "Sidebar",
        "Décodage" => "Decoding",
        "Image par défaut" => "Image Defaults",
        "Captures" => "Screenshots",
        "Volume" => "Volume",
        "Sortie" => "Output",
        "Langues" => "Languages",
        "Chargement" => "Loading",
        "Synchronisation" => "Synchronization",
        "Vidéo en ligne" => "Online Video",
        "Souris" => "Mouse",
        "Recherche" => "Seek",
        "Profil" => "Profile",
        "Audio et image" => "Audio and Screenshot",
        "Moteur de lecture" => "Playback Engine",
        "Journaux" => "Logs",
        "Entretien" => "Maintenance",
        "Bibliothèque" => "Library",
        _ => fr_title,
    }
}


/// Traduction anglaise d'un champ Réglages, par
/// identifiant stable : libellé et choix affichés.
/// Les valeurs stockées (index de choix, texte saisi,
/// nombre) ne changent jamais avec la langue ; un champ
/// futur inconnu garde son libellé d'origine plutôt
/// qu'un libellé inventé, et le test de couverture
/// ci-dessous signale tout champ du modèle sans entrée.
struct FieldEn {
    label: &'static str,
    options: Option<&'static [&'static str]>,
}

const fn fen(label: &'static str) -> FieldEn {
    FieldEn { label, options: None }
}
const fn fen_choice(
    label: &'static str,
    options: &'static [&'static str],
) -> FieldEn {
    FieldEn { label, options: Some(options) }
}

fn field_en(id: &str) -> Option<FieldEn> {
    Some(match id {
        "general.resume_playback" => fen("Resume Playback Where It Left Off"),
        "general.quit_after_playback" => fen("Quit After Playback Ends"),
        "general.remember_volume" => fen("Remember Volume Between Playbacks"),
        "general.prevent_sleep" => fen("Prevent Sleep During Playback"),
        "general.pause_when_minimized" => fen(
            "Pause When the Window is Minimized, Resume When Restored"
    ),
        "general.pause_when_inactive" => fen(
            "Pause When Another App Comes to the Foreground, Resume on Return"
    ),
        "general.play_on_fullscreen_enter" => fen(
            "Play When Entering Full Screen"
    ),
        "general.pause_on_fullscreen_exit" => fen("Pause When Exiting Full Screen"),
        "general.pause_on_system_away" => fen(
            "Pause on Sleep or Lock, Resume on Wake or Unlock"
    ),
        "general.auto_add_folder" => fen(
            "Automatically Add Files From the Same Folder to the Playlist"
    ),
        "general.record_history" => fen(
            "Record Playback History"
    ),
        "general.screenshot_folder" => fen("Screenshot Folder"),
        "general.language" => fen_choice(
            "Language",
            &["System", "Fran\u{e7}ais", "English"],
        ),
        "general.check_updates" => fen(
            "Check for Updates on Launch"
    ),
        "general.update_manifest_url" => fen(
            "Update Manifest Address (HTTPS)"
    ),
        "general.update_channel" => fen_choice(
            "Update Channel",
            &["Stable", "Beta"]
    ),
        "general.update_public_key" => fen(
            "Signature Public Key (Ed25519, Hexadecimal)"
    ),
        "general.update_folder" => fen(
            "Update Package Folder"
    ),
        "general.ignored_update_version" => fen(
            "Ignored Update Version"
    ),
        "interface.theme" => fen_choice("Theme", &["System", "Light", "Dark"]),
        "interface.animations" => fen("Interface Animations"),
        "interface.show_title_bar" => fen("Show Title Bar"),
        "interface.compact_interface" => fen(
            "Compact Interface"
    ),
        "interface.edge_to_edge" => fen(
            "Edge-to-Edge Video"
    ),
        "interface.glass_osc" => fen(
            "Liquid Glass Controller"
    ),
        "interface.glass_osd" => fen(
            "Liquid Glass Messages"
    ),
        "interface.glass_sidebar" => fen(
            "Liquid Glass Sidebar"
    ),
        "interface.osc_position" => fen_choice(
            "Controller Position",
            &["Floating", "Docked at Bottom", "Docked at Top"],
        ),
        "interface.osc_tool_pip" => fen(
            "Toolbar: Show Mini / PiP"
    ),
        "interface.osc_tool_playlist" => fen(
            "Toolbar: Show Playlist and Chapters"
    ),
        "interface.osc_tool_music" => fen(
            "Toolbar: Show Music Mode"
    ),
        "interface.osc_tool_quick_settings" => fen(
            "Toolbar: Show Quick Settings"
    ),
        "interface.osc_tool_fullscreen" => fen(
            "Toolbar: Show Full Screen"
    ),
        "interface.osc_center_x" => fen("Floating Controller Horizontal Center"),
        "interface.osc_bottom_y" => fen("Floating Controller Bottom Edge"),
        "interface.osc_hide_delay" => fen("Hide Controller After"),
        "interface.hide_cursor" => fen("Hide Cursor in Full Screen"),
        "interface.show_remaining_time" => fen("Show Remaining Time (or Click the Duration)"),
        "interface.osd_enabled" => fen("Current On-Screen Messages (Errors and Confirmations Always Shown)"),
        "interface.osd_show_start" => fen("Start / Resume Message"),
        "interface.osd_show_seek" => fen("Seek Message (Go To…)"),
        "interface.osd_show_volume" => fen("Volume / Mute Message with Progress"),
        "interface.osd_show_speed" => fen("Speed Message with Progress"),
        "interface.osd_hide_delay" => fen("Hide Messages After"),
        "interface.osd_text_size" => fen("Message Text Size"),
        "interface.thumbnails_enabled" => fen(
            "Thumbnail Previews on Progress Bar Hover"
    ),
        "interface.thumbnails_cache" => fen(
            "Keep Thumbnails in Memory"
    ),
        "interface.thumbnails_remote" => fen(
            "Thumbnails for Remote Files"
    ),
        "interface.thumbnail_width" => fen("Thumbnail Width"),
        "interface.sidebar_position_settings" => fen_choice(
            "Settings Sidebar Position",
            &["Right", "Left"],
        ),
        "interface.sidebar_position_playlist" => fen_choice(
            "Playlist/Chapters Sidebar Position",
            &["Right", "Left"],
        ),
        "interface.sidebar_width" => fen("Settings Sidebar Width"),
        "interface.sidebar_width_playlist" => fen("Playlist/Chapters Sidebar Width"),
        "interface.music_playlist_height" => fen("Music Playlist Height"),
        "video.hardware_decoding" => fen_choice(
            "Hardware Decoding",
            &["Auto", "Enabled", "Disabled"],
        ),
        "video.deinterlace" => fen("Deinterlacing"),
        "video.default_aspect" => fen_choice(
            "Aspect Ratio",
            &["Auto", "16:9", "16:10", "4:3", "3:2", "21:9", "2.35:1", "1:1"],
        ),
        "video.default_rotation" => fen_choice(
            "Rotation",
            &["0\u{b0}", "90\u{b0}", "180\u{b0}", "270\u{b0}"],
        ),
        "video.screenshot_format" => fen_choice(
            "Screenshot Format",
            &["png", "jpg", "webp", "jxl"],
        ),
        "audio.max_volume" => fen("Maximum Volume"),
        "audio.normalize" => fen("Volume Normalization"),
        "audio.output_device" => fen("Output Device"),
        "audio.default_delay" => fen("Default Audio Delay"),
        "audio.preferred_languages" => fen("Preferred Languages"),
        "subtitles.auto_load" => fen_choice(
            "Load External Subtitles",
            &["Always", "If None Embedded", "Never"],
        ),
        "subtitles.preferred_languages" => fen("Preferred Languages"),
        "subtitles.font" => fen("Font (Empty = System)"),
        "subtitles.font_scale" => fen("Relative Size"),
        "subtitles.text_color" => fen("Text Color"),
        "subtitles.background" => fen("Background Behind Text"),
        "subtitles.position" => fen("Vertical Position (100 = Bottom)"),
        "subtitles.secondary_position" => fen("Secondary Position (0 = Top)"),
        "subtitles.default_delay" => fen("Default Delay"),
        "network.ytdl_quality" => fen_choice(
            "Quality",
            &["Best quality", "Up to 2160p (4K)", "Up to 1440p",
              "Up to 1080p", "Up to 720p", "Up to 480p", "Audio only"],
        ),
        "controls.click_action" => fen_choice(
            "Single Click",
            &["Play / Pause", "Full Screen", "Do nothing"],
        ),
        "controls.double_click_action" => fen_choice(
            "Double Click",
            &["Full Screen", "Play / Pause", "Do nothing"],
        ),
        "controls.scroll_action" => fen_choice(
            "Scroll Wheel",
            &["Volume", "Seek in video", "Do nothing"],
        ),
        "controls.scroll_sensitivity" => fen("Scroll Sensitivity"),
        "controls.seek_forward" => fen("Seek Forward"),
        "controls.seek_backward" => fen("Seek Backward"),
        "controls.gestures" => fen("Trackpad Gestures"),
        "shortcuts.profile" => fen_choice(
            "Key Binding Profile",
            &["IINA Default", "mpv Default", "Custom"],
        ),
        "shortcuts.play_pause" => fen("Play / Pause"),
        "shortcuts.fullscreen" => fen("Full Screen"),
        "shortcuts.next" => fen("Next Item"),
        "shortcuts.previous" => fen("Previous Item"),
        "shortcuts.chapter_next" => fen("Next Chapter"),
        "shortcuts.chapter_previous" => fen("Previous Chapter"),
        "shortcuts.mute" => fen("Mute"),
        "shortcuts.screenshot" => fen("Screenshot"),
        "advanced.mpv_options" => fen("Additional mpv Options"),
        "advanced.memory_cache" => fen("Memory Cache"),
        "advanced.logging" => fen("Enable Logging"),
        "advanced.log_level" => fen_choice(
            "Log Level",
            &["Errors", "Warnings", "Info", "Debug"],
        ),
        "utilities.clear_cache_on_start" => fen("Clear Cache on Launch"),
        "utilities.keep_logs_days" => fen("Keep Logs"),
        "utilities.verify_library_on_start" => fen("Verify Library on Launch"),
        "utilities.export_folder" => fen("Export Folder"),
        _ => return None,
    })
}

/// Libellé de champ dans la langue de l'interface.
/// Français strictement inchangé, champ inconnu tel quel.
pub fn field_label_lang<'a>(
    field: &'a crate::panels::SettingField,
    lang_en: bool,
) -> &'a str {
    if !lang_en {
        return field.label;
    }
    field_en(field.id).map(|en| en.label).unwrap_or(field.label)
}


/// Choix sélectionné affiché dans la langue de
/// l'interface. L'index stocké ne change jamais ; un
/// champ non-choix ou un index hors limites rend `None`
/// comme `selected_choice_label`.
pub fn field_choice_label_lang<'a>(
    field: &'a crate::panels::SettingField,
    lang_en: bool,
) -> Option<&'a str> {
    let fr = field.selected_choice_label()?;
    if !lang_en {
        return Some(fr);
    }
    let index = match field.value {
        crate::panels::SettingValue::Choice(index) => index,
        _ => return Some(fr),
    };
    Some(
        field_en(field.id)
            .and_then(|en| en.options)
            .and_then(|options| options.get(index).copied())
            .unwrap_or(fr),
    )
}

/// Unité de champ numérique dans la langue de
/// l'interface : seuls Mio et jours changent, les
/// symboles %, s, px et × sont déjà universels.
pub fn unit_lang(unit: &str, lang_en: bool) -> &str {
    if !lang_en {
        return unit;
    }
    match unit {
        "Mio" => "MiB",
        "jours" => "days",
        other => other,
    }
}


pub fn browse_folder_field(id: &str) -> bool {
    BROWSE_FOLDER_FIELD_IDS.contains(&id)
}

/// Dossier de départ du sélecteur natif : la valeur
/// actuelle seulement si c'est un dossier local qui
/// existe encore. Vide, fichier, chemin disparu ou
/// réseau (UNC, jamais sondé pour ne pas figer
/// l'ouverture) = aucun départ imposé, le sélecteur
/// s'ouvre à son endroit habituel.
pub fn browse_start_dir(current: &str) -> Option<PathBuf> {
    let current = current.trim();
    if current.is_empty()
        || current.starts_with("\\\\")
        || current.starts_with("//")
    {
        return None;
    }
    let path = PathBuf::from(current);
    path.is_dir().then_some(path)
}

/// Résultat d'un « Parcourir… » : le texte à appliquer
/// par le même chemin que l'édition texte validée
/// (persistance et effets de bord partagés), ou
/// `None` si annulation du sélecteur ou champ sans
/// bouton — dans les deux cas rien ne change.
pub fn browse_outcome(
    id: &str,
    chosen: Option<PathBuf>,
) -> Option<String> {
    if !browse_folder_field(id) {
        return None;
    }
    chosen.map(|path| path.to_string_lossy().into_owned())
}

/// Lignes de la fenêtre Réglages : la page choisie
/// seule, sections dans l'ordre du modèle, aucune
/// recherche (absente de Nami). Page hors limites =
/// dernière page, modèle vide = liste vide.
pub fn settings_display_rows(
    prefs: &Preferences,
    selected_page: usize,
) -> Vec<SettingsDisplayRow> {
    settings_display_rows_lang(prefs, selected_page, false)
}

/// Même modèle, en-têtes et titres de page/section dans
/// la langue de l'interface. Les identifiants de
/// champs et l'ordre ne changent jamais avec la langue.
pub fn settings_display_rows_lang(
    prefs: &Preferences,
    selected_page: usize,
    lang_en: bool,
) -> Vec<SettingsDisplayRow> {
    let mut rows = Vec::new();
    let Some(page_index) = (!prefs.pages.is_empty())
        .then(|| selected_page.min(prefs.pages.len() - 1))
    else {
        return rows;
    };
    let page = &prefs.pages[page_index];
    let page_title = page_title_lang(page.id, page.title, lang_en);
    for section in &page.sections {
        let section_title =
            section_title_lang(section.title, lang_en);
        rows.push(SettingsDisplayRow::header(
            section_title.to_string(),
            page_index,
            page_title,
            section_title,
        ));
        for field in &section.fields {
            // Statut + bouton yt-dlp façon Nami, juste
            // avant le choix Qualité, et nulle part
            // ailleurs.
            if field.id == "network.ytdl_quality" {
                rows.push(SettingsDisplayRow::field(
                    YTDLP_INSTALL_ID,
                    page_index,
                    page_title,
                    section_title,
                ));
            }
            rows.push(SettingsDisplayRow::field(
                field.id,
                page_index,
                page_title,
                section_title,
            ));
            // Bouton « Vérifier maintenant » façon Nami,
            // juste après l'interrupteur automatique de
            // la section Mises à jour, et nulle part
            // ailleurs.
            if field.id == "general.check_updates" {
                rows.push(SettingsDisplayRow::field(
                    CHECK_UPDATES_NOW_ID,
                    page_index,
                    page_title,
                    section_title,
                ));
            }
        }
    }
    rows
}



/// Géométrie gardée de la fenêtre Réglages, même contrat
/// que la fenêtre historique : taille bornée, position
/// seulement si les deux coordonnées sont plausibles,
/// réouverture entièrement visible sur l'écran le plus
/// proche choisi par l'appelant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SettingsWindowGeometry {
    pub w: f32,
    pub h: f32,
    pub x: Option<f32>,
    pub y: Option<f32>,
}

impl Default for SettingsWindowGeometry {
    fn default() -> Self {
        Self {
            w: SETTINGS_WINDOW_W,
            h: SETTINGS_WINDOW_H,
            x: None,
            y: None,
        }
    }
}

impl SettingsWindowGeometry {
    pub fn clamped(
        w: f32,
        h: f32,
        x: Option<f32>,
        y: Option<f32>,
    ) -> Self {
        let bound = |v: f32, min: f32, max: f32, fallback: f32| {
            if v.is_finite() {
                v.clamp(min, max)
            } else {
                fallback
            }
        };
        let sane = |v: Option<f32>| {
            v.filter(|v| v.is_finite() && v.abs() <= 32_768.0)
        };
        let (x, y) = match (sane(x), sane(y)) {
            (Some(x), Some(y)) => (Some(x), Some(y)),
            _ => (None, None),
        };
        Self {
            w: bound(
                w,
                SETTINGS_WINDOW_MIN_W,
                1600.0,
                SETTINGS_WINDOW_W,
            ),
            h: bound(
                h,
                SETTINGS_WINDOW_MIN_H,
                1200.0,
                SETTINGS_WINDOW_H,
            ),
            x,
            y,
        }
    }

    pub fn restore_position(
        &self,
        work_x: f32,
        work_y: f32,
        work_w: f32,
        work_h: f32,
    ) -> Option<(f32, f32)> {
        let (x, y) = (self.x?, self.y?);
        if ![work_x, work_y, work_w, work_h]
            .iter()
            .all(|v| v.is_finite())
            || work_w <= 0.0
            || work_h <= 0.0
        {
            return None;
        }
        Some(crate::layout::clamp_window_position(
            x, y, self.w, self.h, work_x, work_y, work_w, work_h,
        ))
    }

    pub fn file() -> PathBuf {
        crate::settings::Settings::data_dir()
            .join("settings-window.txt")
    }

    fn serialize(&self) -> String {
        match (self.x, self.y) {
            (Some(x), Some(y)) => {
                format!("schema=2\n{}\t{}\t{}\t{}\n", self.w, self.h, x, y)
            }
            _ => format!("schema=2\n{}\t{}\n", self.w, self.h),
        }
    }

    fn parse(text: &str) -> Self {
        // Schéma 2 = fenêtre Nami 900×640 : une
        // géométrie schéma 1 (600×480) est ignorée une
        // fois, position comprise, plutôt que de rouvrir
        // l'ancienne taille sous le nouveau modèle.
        if !text.starts_with("schema=2\n") {
            return Self::default();
        }
        for line in text.lines() {
            if line.starts_with("schema=") {
                continue;
            }
            let fields: Vec<&str> = line.split('\t').collect();
            if fields.len() < 2 {
                continue;
            }
            let (Ok(w), Ok(h)) = (
                fields[0].trim().parse::<f32>(),
                fields[1].trim().parse::<f32>(),
            ) else {
                continue;
            };
            let pos = |i: usize| {
                fields
                    .get(i)
                    .and_then(|v| v.trim().parse::<f32>().ok())
            };
            return Self::clamped(w, h, pos(2), pos(3));
        }
        Self::default()
    }

    pub fn load_from(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .map(|t| Self::parse(&t))
            .unwrap_or_default()
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        crate::atomic_write::write_atomic(
            path,
            self.serialize().as_bytes(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panels::SettingKind;

    fn field_ids(rows: &[SettingsDisplayRow]) -> Vec<&str> {
        rows.iter()
            .filter_map(|row| row.field_id.as_deref())
            .collect()
    }

    #[test]
    fn glyphes_categories_par_id_stable() {
        let prefs = Preferences::new();
        let kinds: Vec<i32> = prefs.pages.iter()
            .map(|page| category_icon_kind(page.id))
            .collect();
        assert_eq!(kinds, [0, 1, 4, 2, 9, 8, 7]);
        assert_eq!(prefs.pages[SETTINGS_PAGE_MPV].id, "mpv");
        assert!(prefs.pages[SETTINGS_PAGE_MPV]
            .find_field("shortcuts.profile").is_some());
        assert_eq!(category_icon_kind("page-future"), 0);
        assert_eq!(category_icon_kind(""), 0);
    }

    #[test]
    fn categories_et_sections_en_anglais_couverture_complete() {
        let prefs = Preferences::new();
        let labels: Vec<&str> = prefs.pages.iter()
            .map(|page| page_title_lang(page.id, page.title, true))
            .collect();
        assert_eq!(
            labels,
            [
                "General", "Interface", "Subtitles",
                "Screenshots", "Online video (yt-dlp)",
                "Windows integration", "mpv configuration",
            ]
        );
        // Français strictement inchangé, page inconnue
        // jamais renommée.
        for page in &prefs.pages {
            assert_eq!(
                page_title_lang(page.id, page.title, false),
                page.title
            );
        }
        assert_eq!(page_title_lang("page-future", "Future", true), "Future");
        // Chaque section du modèle a sa traduction :
        // aucun en-tête français ne fuit en anglais,
        // sauf les titres identiques dans les deux
        // langues (Volume, Proxy).
        for page in &prefs.pages {
            for section in &page.sections {
                let en = section_title_lang(section.title, true);
                assert!(
                    en != section.title
                        || ["Volume"]
                            .contains(&section.title),
                    "section sans traduction : {}",
                    section.title
                );
                assert_eq!(
                    section_title_lang(section.title, false),
                    section.title
                );
            }
        }
        assert_eq!(section_title_lang("Section future", true), "Section future");
        // En-têtes de page en anglais, mêmes champs
        // dans le même ordre qu'en français.
        let rows_en =
            settings_display_rows_lang(&prefs, 0, true);
        assert_eq!(rows_en[0].header.as_deref(), Some("Playback"));
        assert!(rows_en.iter().all(|row| row.page_title == "General"));
        let rows_fr = settings_display_rows(&prefs, 0);
        assert_eq!(field_ids(&rows_en), field_ids(&rows_fr));
    }


    #[test]
    fn champs_reglages_en_anglais_couverture_complete() {
        let prefs = Preferences::new();
        let mut count = 0;
        for page in &prefs.pages {
            for field in page.fields() {
                count += 1;
                let en = field_en(field.id).unwrap_or_else(|| {
                    panic!("champ sans traduction : {}", field.id)
                });
                // Français strictement inchangé.
                assert_eq!(field_label_lang(field, false), field.label);
                assert_eq!(
                    field_choice_label_lang(field, false),
                    field.selected_choice_label()
                );
                // Libellé anglais réel, sans accent français
                // qui signerait une fuite, sauf homographes.
                assert_eq!(field_label_lang(field, true), en.label);
                assert!(
                    !en.label.chars().any(|c| "àâäéèêëîïôöùûüç"
                        .contains(c)),
                    "libellé anglais suspect : {} -> {}",
                    field.id,
                    en.label
                );
                assert!(
                    en.label != field.label
                        || ["Rotation"].contains(&field.label),
                    "libellé non traduit : {}",
                    field.id
                );
                // Choix : même nombre, chaque index affiché
                // en anglais sans changer l'index stocké.
                match (&field.kind, en.options) {
                    (SettingKind::Choice(fr_options), Some(en_options)) => {
                        assert_eq!(
                            en_options.len(),
                            fr_options.len(),
                            "choix non parallèles : {}",
                            field.id
                        );
                        for (index, expected) in
                            en_options.iter().enumerate()
                        {
                            let mut probe = field.clone();
                            assert!(probe.set_choice(index));
                            assert_eq!(
                                field_choice_label_lang(&probe, true),
                                Some(*expected),
                                "{} choix {index}",
                                field.id
                            );
                            assert_eq!(
                                field_choice_label_lang(&probe, false),
                                Some(fr_options[index])
                            );
                        }
                    }
                    (SettingKind::Choice(_), None) => {
                        panic!("choix sans traduction : {}", field.id)
                    }
                    (_, Some(_)) => {
                        panic!("options sur non-choix : {}", field.id)
                    }
                    (_, None) => {}
                }
            }
        }
        assert_eq!(count, prefs.field_count());
        assert!(count >= 95, "modèle réel : {count} champs");
        // Identifiants uniques : aucune collision de table.
        let mut ids: Vec<&str> = prefs
            .pages
            .iter()
            .flat_map(|page| page.fields())
            .map(|field| field.id)
            .collect();
        let total_ids = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), total_ids, "identifiant en double");
        // Toutes les unités du modèle ont leur forme
        // anglaise connue, aucune unité surprise.
        for page in &prefs.pages {
            for field in page.fields() {
                if let SettingKind::Number { unit, .. } = field.kind {
                    assert!(
                        ["", "%", "s", "px", "×", "Mio", "jours"]
                            .contains(&unit),
                        "unité inconnue : {} {unit}",
                        field.id
                    );
                    let en_unit = unit_lang(unit, true);
                    assert!(
                        !en_unit.chars().any(|c| "àâäéèêëîïôöùûüç"
                            .contains(c)),
                        "unité anglaise suspecte : {unit}"
                    );
                }
            }
        }
        // Lire en anglais ne change ni valeurs stockées
        // ni sérialisation, et le français reste la source.
        let before = prefs.serialize();
        for page in &prefs.pages {
            for field in page.fields() {
                let _ = field_label_lang(field, true);
                let _ = field_choice_label_lang(field, true);
            }
        }
        assert_eq!(prefs.serialize(), before);
        // Branchements réels dans la fenêtre : ligne,
        // Parcourir/Narrator, modale texte et titre du
        // sélecteur passent par la
        // table, jamais par le libellé français direct.
        let main = include_str!("main.rs");
        for needle in [
            "field_choice_label_lang(",

            "field_label_lang(\n                                    field, en)",
            "Browse… — {}, currently {current}",
        ] {
            assert!(main.contains(needle), "branchement absent : {needle}");
        }
        // Unités : Mio et jours traduits, symboles intacts.
        assert_eq!(unit_lang("Mio", true), "MiB");
        assert_eq!(unit_lang("jours", true), "days");
        assert_eq!(unit_lang("Mio", false), "Mio");
        assert_eq!(unit_lang("%", true), "%");
        assert_eq!(unit_lang("s", true), "s");
        // Exemples IINA attendus, valeurs stockées intactes.
        let theme = prefs.field("interface.theme").unwrap();
        assert_eq!(field_label_lang(theme, true), "Theme");
        assert_eq!(field_choice_label_lang(theme, true), Some("System"));
        let language = prefs.field("general.language").unwrap();
        assert_eq!(
            field_choice_label_lang(language, true),
            Some("System")
        );
    }

    #[test]
    fn page_choisie_sections_et_champs_dans_l_ordre() {
        let prefs = Preferences::new();
        let rows = settings_display_rows(&prefs, 1);
        assert_eq!(rows.first().unwrap().header.as_deref(), Some("Apparence"));
        assert!(field_ids(&rows).contains(&"interface.compact_interface"));
        assert!(rows.iter().all(|row| row.page_index == 1));
        assert_eq!(
            field_ids(&rows).len(),
            prefs.pages[1].field_count()
        );
        // Page hors limites : dernière page, jamais panic.
        let rows = settings_display_rows(&prefs, 999);
        assert!(rows.iter().all(|row| row.page_index == 6));
    }




    #[test]
    fn verifier_maintenant_apres_interrupteur_mises_a_jour() {
        // Façon Nami : une seule ligne d'action, page
        // Général, section Mises à jour, immédiatement
        // après l'interrupteur automatique, jamais un
        // champ du modèle ni une clé stockée.
        let prefs = Preferences::new();
        assert!(prefs.field(CHECK_UPDATES_NOW_ID).is_none());
        let rows = settings_display_rows(&prefs, 0);
        let ids = field_ids(&rows);
        let pos = ids.iter()
            .position(|id| *id == CHECK_UPDATES_NOW_ID)
            .expect("ligne Vérifier maintenant");
        assert_eq!(ids[pos - 1], "general.check_updates");
        assert_eq!(
            ids.iter()
                .filter(|id| **id == CHECK_UPDATES_NOW_ID)
                .count(),
            1
        );
        assert_eq!(rows.iter()
            .find(|row| row.field_id.as_deref()
                == Some(CHECK_UPDATES_NOW_ID))
            .unwrap().section_title, "Mises à jour");
        for page in 1..prefs.pages.len() {
            assert!(!field_ids(
                &settings_display_rows(&prefs, page))
                .contains(&CHECK_UPDATES_NOW_ID),
                "page {page} sans bouton");
        }
        // Même identifiant et même place en anglais,
        // libellé traduit, français inchangé.
        let rows_en =
            settings_display_rows_lang(&prefs, 0, true);
        assert_eq!(field_ids(&rows_en), ids);
        assert_eq!(check_updates_now_label(false),
                   "Vérifier maintenant");
        assert_eq!(check_updates_now_label(true), "Check now");
    }

    #[test]
    fn ytdlp_avant_qualite_page_video_en_ligne() {
        // Façon Nami : statut + bouton yt-dlp avant le
        // choix Qualité, page Vidéo en ligne seule,
        // jamais un champ du modèle.
        let prefs = Preferences::new();
        assert!(prefs.field(YTDLP_INSTALL_ID).is_none());
        let page = prefs.pages.iter()
            .position(|p| p.id == "network").expect("page réseau");
        let rows = settings_display_rows(&prefs, page);
        let ids = field_ids(&rows);
        assert_eq!(ids, [YTDLP_INSTALL_ID, "network.ytdl_quality"]);
        for other in 0..prefs.pages.len() {
            if other != page {
                assert!(!field_ids(
                    &settings_display_rows(&prefs, other))
                    .contains(&YTDLP_INSTALL_ID));
            }
        }
        assert_eq!(ytdlp_install_label(false),
                   "Télécharger / mettre à jour yt-dlp");
        assert_eq!(ytdlp_install_label(true),
                   "Download / update yt-dlp");
    }

    #[test]
    fn parcourir_deux_champs_dossier_seulement() {
        let prefs = Preferences::new();
        let browse: Vec<_> = prefs
            .pages
            .iter()
            .flat_map(|page| page.fields())
            .filter(|field| browse_folder_field(field.id))
            .map(|field| field.id)
            .collect();
        assert_eq!(browse, BROWSE_FOLDER_FIELD_IDS);
        // Aucun autre champ texte n'a le bouton, y
        // compris les autres dossiers du modèle.
        for id in [
            "utilities.export_folder",
            "general.ignored_update_version",
            "subtitles.font",
            "network.ytdl_quality",
            "shortcuts.screenshot",
            "",
        ] {
            assert!(!browse_folder_field(id), "{id} sans Parcourir");
            assert_eq!(
                browse_outcome(id, Some(PathBuf::from("D:\\x"))),
                None,
                "{id} refusé même avec un dossier choisi"
            );
        }
    }

    #[test]
    fn parcourir_annulation_rien_ne_change_choix_persiste() {
        let mut prefs = Preferences::new();
        for id in BROWSE_FOLDER_FIELD_IDS {
            prefs.field_mut(id).unwrap().set_text(r"D:\Avant");
        }
        let before = prefs.serialize();
        // Annulation du sélecteur : aucun texte à
        // appliquer, modèle et persistance intacts.
        for id in BROWSE_FOLDER_FIELD_IDS {
            assert_eq!(browse_outcome(id, None), None);
        }
        assert_eq!(prefs.serialize(), before);
        // Choix : le texte rendu passe par l'édition
        // texte existante (set_text + serialize), le
        // chemin choisi survit à un rechargement.
        for id in BROWSE_FOLDER_FIELD_IDS {
            let text = browse_outcome(
                id,
                Some(PathBuf::from(r"D:\Mes dossiers\été")),
            )
            .unwrap();
            assert!(prefs.field_mut(id).unwrap().set_text(text));
        }
        let mut reloaded = Preferences::new();
        reloaded.deserialize(&prefs.serialize());
        for id in BROWSE_FOLDER_FIELD_IDS {
            assert_eq!(
                reloaded.field(id).unwrap().as_text(),
                Some(r"D:\Mes dossiers\été"),
                "{id} persisté"
            );
        }
    }

    #[test]
    fn parcourir_depart_valeur_actuelle_si_elle_existe() {
        let dir = std::env::temp_dir();
        assert_eq!(
            browse_start_dir(&format!("  {}  ", dir.display())),
            Some(dir.clone()),
            "dossier existant, espaces tolérés"
        );
        assert_eq!(browse_start_dir(""), None);
        assert_eq!(browse_start_dir("   "), None);
        assert_eq!(
            browse_start_dir("/dossier/inexistant/pandia-xyz"),
            None,
            "chemin disparu : pas de départ imposé"
        );
        let file = dir.join("pandia-browse-start-test.txt");
        std::fs::write(&file, b"x").unwrap();
        assert_eq!(
            browse_start_dir(&file.to_string_lossy()),
            None,
            "un fichier n'est pas un dossier de départ"
        );
        let _ = std::fs::remove_file(&file);
        assert_eq!(
            browse_start_dir(r"\\serveur\partage"),
            None,
            "UNC jamais sondé"
        );
        assert_eq!(browse_start_dir("//serveur/partage"), None);
    }

    #[test]
    fn geometrie_bornee_parsee_et_restauree() {
        let kept =
            SettingsWindowGeometry::clamped(10.0, 9999.0, Some(50.0), Some(60.0));
        assert_eq!(kept.w, SETTINGS_WINDOW_MIN_W);
        assert_eq!(kept.h, 1200.0);
        assert_eq!(kept.x, Some(50.0));
        let parsed = SettingsWindowGeometry::parse(
            "schema=2\n760\t520\t-100\t900\n",
        );
        assert_eq!((parsed.w, parsed.h), (760.0, 520.0));
        assert_eq!(
            parsed.restore_position(0.0, 0.0, 1920.0, 1040.0),
            Some((0.0, 520.0)),
            "fenêtre ramenée entièrement visible"
        );
        // Ancien schéma 600×480 ignoré une fois :
        // la fenêtre Nami rouvre en 900×640.
        assert_eq!(
            SettingsWindowGeometry::parse(
                "schema=1\n600\t480\t10\t10\n"
            ),
            SettingsWindowGeometry::default()
        );
        assert_eq!(
            SettingsWindowGeometry::parse("n'importe quoi"),
            SettingsWindowGeometry::default()
        );
        assert_eq!(
            SettingsWindowGeometry::clamped(
                f32::NAN,
                f32::INFINITY,
                Some(f32::NAN),
                Some(10.0),
            ),
            SettingsWindowGeometry::default()
        );
    }


    #[test]
    fn fenetre_reglages_separee_source() {
        let ui = include_str!("../ui/app.slint");
        let debut = ui
            .find("export component SettingsWindow")
            .expect("SettingsWindow présente");
        let fin = ui[debut..]
            .find("export component LogWindow")
            .map(|i| debut + i)
            .expect("LogWindow après Réglages");
        let settings = &ui[debut..fin];
        for requis in [
            "preferred-width: 900px;",
            "preferred-height: 640px;",
            "min-width: 720px;",
            "min-height: 480px;",
            "width: 210px;",
            "height: 36px;",
            "width: 3px; height: 16px;",
            "padding-left: 28px;",
            "padding-top: 8px;",
            "padding-right: 28px;",
            "padding-bottom: 24px;",
            "max-width: 720px;",
            "spacing: 10px;",
            "font-size: 12px; font-weight: 600;",
            "height: 32px;",
            "width: 40px; height: 20px;",
            "min-width: 96px;",
            "callback page-clicked(int);",
            "callback row-clicked(int);",
            "callback browse-clicked(int);",
            "callback close-window();",
            "callback text-edit-accepted(string);",
            "accessible-label: item.browse-label;",
            "root.browse-clicked(i);",
            "accessible-live-region: polite;",
            "settings-flick.content-height",
        ] {
            assert!(
                settings.contains(requis),
                "fenêtre Réglages Nami incomplète : {requis}"
            );
        }
        // Règle stricte : ni recherche, ni description,
        // ni carte/groupe, ni animation de page.
        for interdit in [
            "settings-search",
            "query-changed",
            "root.query",
            "root.searching",
            "settings-desc",
            "item.description-lines",
            "item.group-first",
            "settings-indicator-dur",
            "settings-detail-dur",
            "settings-detail-opacity",
            "Rechercher un réglage",
            "Search settings",
        ] {
            assert!(
                !settings.contains(interdit),
                "fonction hors Nami revenue : {interdit}"
            );
        }
        assert!(
            !ui.contains("root.panel == 4"),
            "ancien panneau Réglages revenu en doublon"
        );
    }

}
