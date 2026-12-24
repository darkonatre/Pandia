//! Fenêtre Réglages séparée façon IINA (cahier §7) :
//! modèle pur de recherche toutes pages et géométrie
//! gardée. La fenêtre Slint ne fait qu'afficher les
//! lignes calculées ici et renvoyer les gestes ; chaque
//! ligne de champ porte son identifiant stable, donc un
//! résultat de recherche édite toujours le bon champ,
//! jamais un indice de page devenu périmé.

use std::path::{Path, PathBuf};

use crate::panels::{fold_text, Preferences, SettingKind};

/// Dimensions du cahier IINA §7 : fenêtre 600×480,
/// navigation gauche environ un tiers. Minimum Pandia
/// assez large pour garder navigation + contenu lisibles.
pub const SETTINGS_WINDOW_W: f32 = 600.0;
pub const SETTINGS_WINDOW_H: f32 = 480.0;
pub const SETTINGS_WINDOW_MIN_W: f32 = 480.0;
pub const SETTINGS_WINDOW_MIN_H: f32 = 360.0;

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

/// Recherche Réglages façon IINA : tous les mots exigés,
/// casse et accents pliés par la table partagée du tri
/// naturel/recherche historique. Le texte cherché couvre
/// page, section, libellé, aide, choix proposés et
/// identifiant stable ; jamais la valeur texte saisie par
/// l'utilisateur (un chemin privé ne doit pas devenir un
/// critère ni fuiter dans un résultat).
fn field_matches(
    page_id: &str,
    page_title: &str,
    section_title: &str,
    field: &crate::panels::SettingField,
    words: &[String],
) -> bool {
    if words.is_empty() {
        return true;
    }
    // Page et section cherchables dans les deux langues
    // quelle que soit l'interface : « updates » retrouve
    // la section Mises à jour, « mises a jour » aussi.
    // Libellé, aide et choix cherchables en français et
    // en anglais quelle que soit l'interface, comme la
    // page et la section ci-dessus.
    let mut haystack = format!(
        "{} {} {} {} {} {} {} {} {}",
        page_title,
        page_title_lang(page_id, page_title, true),
        section_title,
        section_title_lang(section_title, true),
        field.label,
        field_label_lang(field, true),
        field.help.unwrap_or_default(),
        field_help_lang(field, true).unwrap_or_default(),
        field.id.replace(['.', '_'], " "),
    );
    if let SettingKind::Choice(options) = &field.kind {
        for option in *options {
            haystack.push(' ');
            haystack.push_str(option);
        }
        if let Some(en_options) =
            field_en(field.id).and_then(|en| en.options)
        {
            for option in en_options {
                haystack.push(' ');
                haystack.push_str(option);
            }
        }
    }
    if browse_folder_field(field.id) {
        // Le bouton est cherchable par son nom, comme
        // dans IINA on retrouve le champ par « Choose ».
        haystack.push_str(" parcourir browse");
    }
    if let Some(reason) = field.scope.reason() {
        haystack.push(' ');
        haystack.push_str(reason);
        haystack.push(' ');
        haystack.push_str(
            scope_reason_lang(field, true).unwrap_or_default(),
        );
    }
    let haystack = fold_text(&haystack);
    words.iter().all(|word| haystack.contains(word))
}

/// Champs dossier qui portent un bouton « Parcourir… »
/// façon IINA, et eux seuls : captures d'écran et
/// paquets de mise à jour. Les autres champs texte
/// (langues, police, proxy, raccourcis, dossier
/// d'export, plugins hors périmètre…) gardent
/// l'édition texte seule, sans bouton en doublon.
pub const BROWSE_FOLDER_FIELD_IDS: [&str; 2] = [
    "general.screenshot_folder",
    "general.update_folder",
];

/// Glyphe dessiné de chaque catégorie Réglages, par
/// identifiant stable de page : réordonner ou ajouter
/// une page ne peut pas décaler les icônes des autres.
/// Page inconnue = engrenage général, jamais un symbole
/// texte ni une ligne sans glyphe.
pub fn category_icon_kind(page_id: &str) -> i32 {
    match page_id {
        "interface" => 1,
        "video" => 2,
        "audio" => 3,
        "subtitles" => 4,
        "controls" => 5,
        "shortcuts" => 6,
        "advanced" => 7,
        "utilities" => 8,
        "network" => 9,
        "modules" => 10,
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
        "video" => "Video",
        "audio" => "Audio",
        "subtitles" => "Subtitles",
        "network" => "Network",
        "controls" => "Controls",
        "shortcuts" => "Key Bindings",
        "advanced" => "Advanced",
        "modules" => "Plugins",
        "utilities" => "Utilities",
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
        "Lecture réseau" => "Network Playback",
        "Proxy" => "Proxy",
        "Souris" => "Mouse",
        "Recherche" => "Seek",
        "Profil" => "Profile",
        "Audio et image" => "Audio and Screenshot",
        "Moteur de lecture" => "Playback Engine",
        "Journaux" => "Logs",
        "Plugins" => "Plugins",
        "Entretien" => "Maintenance",
        "Bibliothèque" => "Library",
        _ => fr_title,
    }
}


/// Traduction anglaise d'un champ Réglages, par
/// identifiant stable : libellé, aide et choix affichés.
/// Les valeurs stockées (index de choix, texte saisi,
/// nombre) ne changent jamais avec la langue ; un champ
/// futur inconnu garde son libellé d'origine plutôt
/// qu'un libellé inventé, et le test de couverture
/// ci-dessous signale tout champ du modèle sans entrée.
struct FieldEn {
    label: &'static str,
    help: Option<&'static str>,
    options: Option<&'static [&'static str]>,
}

const fn fen(label: &'static str) -> FieldEn {
    FieldEn { label, help: None, options: None }
}
const fn fen_help(label: &'static str, help: &'static str) -> FieldEn {
    FieldEn { label, help: Some(help), options: None }
}
const fn fen_choice(
    label: &'static str,
    options: &'static [&'static str],
) -> FieldEn {
    FieldEn { label, help: None, options: Some(options) }
}
const fn fen_choice_help(
    label: &'static str,
    options: &'static [&'static str],
    help: &'static str,
) -> FieldEn {
    FieldEn { label, help: Some(help), options: Some(options) }
}

fn field_en(id: &str) -> Option<FieldEn> {
    Some(match id {
        "general.resume_playback" => fen("Resume Playback Where It Left Off"),
        "general.quit_after_playback" => fen("Quit After Playback Ends"),
        "general.remember_volume" => fen("Remember Volume Between Playbacks"),
        "general.prevent_sleep" => fen("Prevent Sleep During Playback"),
        "general.pause_when_minimized" => fen_help(
            "Pause When the Window is Minimized, Resume When Restored",
            "Playback pauses when Pandia is minimized, and resumes when restored only if this setting paused it.",
        ),
        "general.pause_when_inactive" => fen_help(
            "Pause When Another App Comes to the Foreground, Resume on Return",
            "Playback pauses when another app comes to the foreground, and resumes on return only if this setting paused it. Pandia's separate windows and dialogs count as active; working on another display counts as another app.",
        ),
        "general.play_on_fullscreen_enter" => fen_help(
            "Play When Entering Full Screen",
            "Also starts playback that was manually paused before entering full screen.",
        ),
        "general.pause_on_fullscreen_exit" => fen("Pause When Exiting Full Screen"),
        "general.pause_on_system_away" => fen_help(
            "Pause on Sleep or Lock, Resume on Wake or Unlock",
            "Playback pauses as soon as Windows sleeps or the session locks (including switching users), and resumes on wake or unlock only if this setting paused it; a manual pause is never resumed. If \u{201c}Prevent sleep during playback\u{201d} is on, Windows does not sleep by itself during a movie: this setting then covers manually requested sleep and locking.",
        ),
        "general.auto_add_folder" => fen_help(
            "Automatically Add Files From the Same Folder to the Playlist",
            "When you open a single local file, other media of the same kind from its folder (movies with a movie, tracks with a track) join the playlist in natural order, episode 2 before episode 10: next and previous file work right away, up to 500 files around the opened one. Network folders, addresses, multiple opens and opened playlists are not affected. Turn this off to open a single file, as before.",
        ),
        "general.record_history" => fen_help(
            "Record Playback History",
            "Also feeds the global Windows Recent folder and Pandia's Jump List (local and local-network/NAS media actually played, never in portable mode). A click in the Jump List relaunches Pandia; a click in the Recent folder follows the Windows association for the file type, not necessarily Pandia. Turning this off or clearing Pandia history does not erase Windows entries already added: remove them by right-clicking the Jump List or in Windows settings.",
        ),
        "general.screenshot_folder" => fen("Screenshot Folder"),
        "general.language" => fen_choice(
            "Language",
            &["System", "Fran\u{e7}ais", "English"],
        ),
        "general.check_updates" => fen_help(
            "Check for Updates on Launch",
            "On launch, Pandia checks the network channel below if configured (at most once every 24 hours), otherwise the local package folder, and tells you if a newer complete version is waiting. Nothing is downloaded or installed without your confirmation: the launch banner offers Install, Later or Ignore this version. The Pandia menu always checks immediately.",
        ),
        "general.update_manifest_url" => fen_help(
            "Update Manifest Address (HTTPS)",
            "Sparkle-style network channel: HTTPS address of the signed manifest served by the distribution, with no query (?…) or credentials. Empty = no network access, only the local folder below is checked. No personal data is sent: one GET request for the manifest, then, only after your confirmation, one per package file, with possible HTTPS redirects to a content delivery host (CDN) whose signed address may carry a query. Neutral \u{201c}Pandia\u{201d} user agent, no identifier, no cookie.",
        ),
        "general.update_channel" => fen_choice_help(
            "Update Channel",
            &["Stable", "Beta"],
            "Stable refuses prereleases, Beta accepts them. The signed manifest must announce the same channel, otherwise it is refused. No downgrade in either case.",
        ),
        "general.update_public_key" => fen_help(
            "Signature Public Key (Ed25519, Hexadecimal)",
            "Public key that verifies the manifest signature before any download: without it, the network channel refuses to download. Several keys separated by commas during a rotation. If the distribution embeds its key in Pandia, that key takes precedence and this field is ignored.",
        ),
        "general.update_folder" => fen_help(
            "Update Package Folder",
            "Absolute local folder containing Pandia packages (or a package itself), for example D:\\packages. Checked only if the network channel above is not configured. Network folders are ignored so launch never freezes. A local package is not authenticated by signature: only watch a folder of your own.",
        ),
        "general.ignored_update_version" => fen_help(
            "Ignored Update Version",
            "Filled in by the \u{201c}Ignore this version\u{201d} button in the launch banner: that exact version will no longer be offered on launch, a newer one will. Clear this field to see it again. The Pandia > Check for Updates… menu remains always available.",
        ),
        "interface.theme" => fen_choice("Theme", &["System", "Light", "Dark"]),
        "interface.animations" => fen("Interface Animations"),
        "interface.show_title_bar" => fen("Show Title Bar"),
        "interface.compact_interface" => fen_help(
            "Compact Interface",
            "Tightens sidebars, the controller bar and menus: denser rows, text and tabs, like Compact Interface in IINA.",
        ),
        "interface.edge_to_edge" => fen_help(
            "Edge-to-Edge Video",
            "On: video runs under the open sidebar. Off: it stays contained outside the sidebar, like Edge-to-Edge Video turned off in IINA.",
        ),
        "interface.glass_osc" => fen_help(
            "Liquid Glass Controller",
            "Translucent floating controller bar tinted by the video, like Liquid Glass in IINA. Off: plain opaque background. The docked bar and music area stay opaque.",
        ),
        "interface.glass_osd" => fen_help(
            "Liquid Glass Messages",
            "Translucent on-screen messages tinted by the video, like Liquid Glass in IINA. Off: plain opaque background.",
        ),
        "interface.glass_sidebar" => fen_help(
            "Liquid Glass Sidebar",
            "Translucent sidebar tinted by the video, like Liquid Glass in IINA. Off: plain opaque background.",
        ),
        "interface.osc_position" => fen_choice(
            "Controller Position",
            &["Floating", "Docked at Bottom", "Docked at Top"],
        ),
        "interface.osc_tool_pip" => fen_help(
            "Toolbar: Show Mini / PiP",
            "Mini / PiP button in the controller bar. Hidden, the feature stays available in menus and from the keyboard.",
        ),
        "interface.osc_tool_playlist" => fen_help(
            "Toolbar: Show Playlist and Chapters",
            "Playlist and Chapters button in the controller bar. Hidden, the feature stays available in menus and from the keyboard.",
        ),
        "interface.osc_tool_quick_settings" => fen_help(
            "Toolbar: Show Quick Settings",
            "Quick Settings button in the controller bar. Hidden, the feature stays available in menus and from the keyboard.",
        ),
        "interface.osc_tool_fullscreen" => fen_help(
            "Toolbar: Show Full Screen",
            "Full Screen button in the controller bar. Hidden, the feature stays available in menus and from the keyboard.",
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
        "interface.thumbnails_enabled" => fen_help(
            "Thumbnail Previews on Progress Bar Hover",
            "Hovering the timeline shows a picture of the targeted moment above the time, as in IINA. It is made in the background by a second silent engine, without touching your playback. Off: time and chapter only, as before.",
        ),
        "interface.thumbnails_cache" => fen_help(
            "Keep Thumbnails in Memory",
            "Pictures already made stay in memory (bounded) so they reappear instantly when you return to the same spot. Nothing is written to disk: closing Pandia erases them.",
        ),
        "interface.thumbnails_remote" => fen_help(
            "Thumbnails for Remote Files",
            "Off by default as in IINA: for an address or network folder, Pandia does not reopen the source in the background. On, the second silent engine rereads the same remote source to make the picture, which can load the network.",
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
        "interface.history_grouping" => fen_choice(
            "History Grouping",
            &["By Date", "By Folder or Site"],
        ),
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
            &["PNG", "JPEG"],
        ),
        "video.screenshot_quality" => fen("JPEG Quality"),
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
        "network.youtube_dl" => fen("Video Site Support (yt-dlp)"),
        "network.cache_size" => fen("Network Cache"),
        "network.proxy_host" => fen("HTTP Proxy Server"),
        "network.proxy_port" => fen("Proxy Port"),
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
        "modules.plugins_enabled" => fen("Enable Plugins"),
        "modules.plugins_folder" => fen("Plugins Folder"),
        "modules.check_plugin_updates" => fen("Check for Plugin Updates"),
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

/// Aide de champ dans la langue de l'interface. Une aide
/// anglaise n'existe que si le champ a une aide française
/// (test de couverture) : jamais d'aide inventée ni
/// d'aide française fuyant en interface anglaise.
pub fn field_help_lang<'a>(
    field: &'a crate::panels::SettingField,
    lang_en: bool,
) -> Option<&'a str> {
    if !lang_en {
        return field.help;
    }
    match field.help {
        None => None,
        Some(fr) => Some(
            field_en(field.id)
                .and_then(|en| en.help)
                .unwrap_or(fr),
        ),
    }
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

/// Raison hors périmètre dans la langue de l'interface,
/// par famille de page : réseau ou plugins, les deux
/// seules raisons du modèle.
pub fn scope_reason_lang<'a>(
    field: &'a crate::panels::SettingField,
    lang_en: bool,
) -> Option<&'a str> {
    let fr = field.scope.reason()?;
    if !lang_en {
        return Some(fr);
    }
    Some(if field.id.starts_with("network.") {
        "network playback not included: Pandia plays local files"
    } else if field.id.starts_with("modules.") {
        "plugin system not included in the player"
    } else {
        fr
    })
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

/// Note de page hors périmètre (Réseau, Modules) en
/// anglais, par identifiant stable. Page sans note ou
/// inconnue = note d'origine telle quelle.
pub fn page_note_lang<'a>(
    page_id: &str,
    fr_note: Option<&'a str>,
    lang_en: bool,
) -> Option<&'a str> {
    if !lang_en {
        return fr_note;
    }
    match page_id {
        "network" => Some(
            "Page shown as in IINA, but out of scope: \
             Pandia plays local files, with no network \
             playback or proxy.",
        ),
        "modules" => Some(
            "Page shown as in IINA, but out of scope: \
             Pandia has no plugin system.",
        ),
        _ => fr_note,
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

/// Lignes de la fenêtre Réglages.
///
/// Sans recherche : la page choisie seule, sections dans
/// l'ordre du modèle. Avec recherche : toutes les pages,
/// en-tête « Page · Section » seulement quand un champ du
/// groupe correspond, ordre IINA conservé. Aucun résultat
/// = liste vide, l'interface dit honnêtement qu'aucun
/// réglage ne correspond.
/// Bornes de groupe continu façon IINA/macOS pour chaque
/// ligne affichée : (groupé, premier, dernier). Un champ
/// est groupé avec ses voisins sous le même en-tête ;
/// premier = juste après un en-tête (ou en tête de liste),
/// dernier = juste avant un en-tête (ou en fin de liste).
/// En-têtes jamais groupés. Aucune ligne ajoutée ni
/// déplacée : les indices d'action ne bougent pas, la
/// recherche groupe ses résultats sous leur en-tête.
pub fn settings_group_bounds(rows: &[SettingsDisplayRow]) -> Vec<(bool, bool, bool)> {
    rows.iter().enumerate().map(|(i, row)| {
        if row.header.is_some() {
            return (false, false, false);
        }
        let first = i == 0 || rows[i - 1].header.is_some();
        let last = i + 1 == rows.len() || rows[i + 1].header.is_some();
        (true, first, last)
    }).collect()
}

pub fn settings_display_rows(
    prefs: &Preferences,
    selected_page: usize,
    query: &str,
) -> Vec<SettingsDisplayRow> {
    settings_display_rows_lang(prefs, selected_page, query, false)
}

/// Même modèle, en-têtes et titres de page/section dans
/// la langue de l'interface. La recherche reste
/// bilingue (page et section cherchables en français et
/// en anglais), les identifiants de champs et l'ordre
/// ne changent jamais avec la langue.
pub fn settings_display_rows_lang(
    prefs: &Preferences,
    selected_page: usize,
    query: &str,
    lang_en: bool,
) -> Vec<SettingsDisplayRow> {
    let words: Vec<String> = fold_text(query)
        .split_whitespace()
        .map(str::to_string)
        .collect();
    let mut rows = Vec::new();
    if words.is_empty() {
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
                rows.push(SettingsDisplayRow::field(
                    field.id,
                    page_index,
                    page_title,
                    section_title,
                ));
            }
        }
        return rows;
    }

    for (page_index, page) in prefs.pages.iter().enumerate() {
        let page_title = page_title_lang(page.id, page.title, lang_en);
        for section in &page.sections {
            let section_title =
                section_title_lang(section.title, lang_en);
            let matching: Vec<_> = section
                .fields
                .iter()
                .filter(|field| {
                    field_matches(
                        page.id,
                        page.title,
                        section.title,
                        field,
                        &words,
                    )
                })
                .collect();
            if matching.is_empty() {
                continue;
            }
            rows.push(SettingsDisplayRow::header(
                format!("{page_title} · {section_title}"),
                page_index,
                page_title,
                section_title,
            ));
            for field in matching {
                rows.push(SettingsDisplayRow::field(
                    field.id,
                    page_index,
                    page_title,
                    section_title,
                ));
            }
        }
    }
    rows
}

/// Lignes visuelles réservées à la description d'un
/// champ Réglages. Estimation prudente à la largeur
/// minimale utile (44 caractères par ligne en 11 px),
/// bornée à huit lignes : les aides courtes ne gonflent
/// plus la carte, les aides longues ne sont plus
/// écrasées dans la hauteur fixe historique. Le texte
/// complet reste porté par la description Narrator.
/// `browse` élargit la description (valeur dessous),
/// un interrupteur la resserre (valeur à droite).
pub fn description_lines(
    description: &str,
    browse: bool,
    toggle: bool,
) -> i32 {
    let chars = description.trim().chars().count();
    if chars == 0 {
        return 0;
    }
    // Bornes prudentes à la fenêtre minimale 480 :
    // l'estimation reste au-dessus de la hauteur
    // enroulée réelle, le min Slint ne coupe jamais.
    let per_line = if browse {
        48
    } else if toggle {
        36
    } else {
        30
    };
    chars.div_ceil(per_line).clamp(1, 8) as i32
}

/// Nombre de champs correspondant à une recherche, sans
/// compter les en-têtes. Sert au pied de fenêtre honnête.
pub fn settings_result_count(rows: &[SettingsDisplayRow]) -> usize {
    rows.iter().filter(|row| row.field_id.is_some()).count()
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
                format!("schema=1\n{}\t{}\t{}\t{}\n", self.w, self.h, x, y)
            }
            _ => format!("schema=1\n{}\t{}\n", self.w, self.h),
        }
    }

    fn parse(text: &str) -> Self {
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
        assert_eq!(kinds, [0, 1, 2, 3, 4, 9, 5, 6, 7, 10, 8]);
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
                "General", "Interface", "Video", "Audio",
                "Subtitles", "Network", "Controls",
                "Key Bindings", "Advanced", "Plugins",
                "Utilities",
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
        // langues (Volume, Proxy, Plugins).
        for page in &prefs.pages {
            for section in &page.sections {
                let en = section_title_lang(section.title, true);
                assert!(
                    en != section.title
                        || ["Volume", "Proxy", "Plugins"]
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
        // Notes hors périmètre traduites, autres pages
        // sans note inventée.
        assert!(page_note_lang("network", Some("fr"), true)
            .unwrap()
            .contains("out of scope"));
        assert!(page_note_lang("modules", Some("fr"), true)
            .unwrap()
            .contains("no plugin system"));
        assert_eq!(page_note_lang("general", None, true), None);
        assert_eq!(page_note_lang("network", Some("fr"), false), Some("fr"));
        // En-têtes de page et de recherche en anglais,
        // mêmes champs dans le même ordre qu'en français.
        let rows_en =
            settings_display_rows_lang(&prefs, 0, "", true);
        assert_eq!(rows_en[0].header.as_deref(), Some("Playback"));
        assert!(rows_en.iter().all(|row| row.page_title == "General"));
        let rows_fr = settings_display_rows(&prefs, 0, "");
        assert_eq!(field_ids(&rows_en), field_ids(&rows_fr));
        // Recherche bilingue : l'anglais retrouve la
        // section, le français aussi, en-tête anglais.
        for query in ["general updates", "general mises a jour"] {
            let rows =
                settings_display_rows_lang(&prefs, 0, query, true);
            assert!(
                rows.iter().any(|row| {
                    row.header.as_deref() == Some("General · Updates")
                }),
                "{query} -> en-tête anglais"
            );
        }
        let rows =
            settings_display_rows_lang(&prefs, 0, "subtitles synchronization", true);
        assert!(field_ids(&rows).contains(&"subtitles.default_delay"));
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
                assert_eq!(field_help_lang(field, false), field.help);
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
                // Aide : présence strictement parallèle.
                assert_eq!(
                    en.help.is_some(),
                    field.help.is_some(),
                    "aide non parallèle : {}",
                    field.id
                );
                if let Some(help) = en.help {
                    assert_eq!(field_help_lang(field, true), Some(help));
                    assert!(
                        !help.chars().any(|c| "àâäéèêëîïôöùûüç"
                            .contains(c)),
                        "aide anglaise suspecte : {}",
                        field.id
                    );
                } else {
                    assert_eq!(field_help_lang(field, true), None);
                }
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
                // Raison hors périmètre traduite, jamais la
                // phrase française en interface anglaise.
                if let Some(fr_reason) = field.scope.reason() {
                    let en_reason =
                        scope_reason_lang(field, true).unwrap();
                    assert_ne!(en_reason, fr_reason, "{}", field.id);
                    assert_eq!(
                        scope_reason_lang(field, false),
                        Some(fr_reason)
                    );
                }
            }
        }
        assert_eq!(count, prefs.field_count());
        assert!(count >= 100, "modèle réel : {count} champs");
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
                let _ = field_help_lang(field, true);
                let _ = field_choice_label_lang(field, true);
                let _ = scope_reason_lang(field, true);
            }
        }
        assert_eq!(prefs.serialize(), before);
        // Branchements réels dans la fenêtre : ligne,
        // Parcourir/Narrator, modale texte, notice hors
        // périmètre et titre du sélecteur passent par la
        // table, jamais par le libellé français direct.
        let main = include_str!("main.rs");
        for needle in [
            "field_choice_label_lang(",
            "field_help_lang(",
            "scope_reason_lang(",
            "field_label_lang(\n                                    field, en)",
            "out of scope for the player",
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
        // Recherche bilingue sur libellé, aide et choix :
        // l'anglais retrouve le champ, le français aussi,
        // quelle que soit la langue d'interface.
        for (query, id) in [
            ("resume playback", "general.resume_playback"),
            ("reprendre lecture", "general.resume_playback"),
            ("thumbnail previews hover", "interface.thumbnails_enabled"),
            ("miniatures survol", "interface.thumbnails_enabled"),
            ("hardware decoding enabled", "video.hardware_decoding"),
            ("decodage materiel active", "video.hardware_decoding"),
            ("signed manifest", "general.update_manifest_url"),
            ("manifeste signe", "general.update_manifest_url"),
            ("network playback not included", "network.cache_size"),
            ("lecture reseau non incluse", "network.cache_size"),
        ] {
            for lang_en in [true, false] {
                let rows = settings_display_rows_lang(
                    &prefs, 0, query, lang_en,
                );
                assert!(
                    field_ids(&rows).contains(&id),
                    "{query} (en={lang_en}) -> {id}"
                );
            }
        }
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
        let rows = settings_display_rows(&prefs, 1, "");
        assert_eq!(rows.first().unwrap().header.as_deref(), Some("Apparence"));
        assert!(field_ids(&rows).contains(&"interface.compact_interface"));
        assert!(rows.iter().all(|row| row.page_index == 1));
        assert_eq!(
            settings_result_count(&rows),
            prefs.pages[1].field_count()
        );
        // Page hors limites : dernière page, jamais panic.
        let rows = settings_display_rows(&prefs, 999, "  ");
        assert!(rows.iter().all(|row| row.page_index == 10));
    }

    #[test]
    fn recherche_toutes_pages_accents_et_mots() {
        let prefs = Preferences::new();
        let rows = settings_display_rows(&prefs, 0, "REPRENDRE lecture");
        assert_eq!(
            field_ids(&rows),
            vec!["general.resume_playback"],
            "accents/casse pliés, tous les mots exigés"
        );
        assert_eq!(
            rows[0].header.as_deref(),
            Some("Général · Lecture")
        );

        let rows = settings_display_rows(&prefs, 0, "sous titres delai");
        assert!(field_ids(&rows).contains(&"subtitles.default_delay"));
        assert!(rows
            .iter()
            .filter(|row| row.field_id.is_some())
            .all(|row| row.page_title == "Sous-titres"));

        // Barre d'outils OSC personnalisable : les
        // quatre interrupteurs trouvables par leur
        // libellé commun, chacun par son outil, accents
        // pliés comme le reste de la recherche.
        let rows = settings_display_rows(&prefs, 0, "barre outils afficher");
        assert_eq!(
            field_ids(&rows),
            crate::layout::OSC_TOOL_PREF_IDS,
            "quatre outils, ordre de la barre"
        );
        for (query, id) in [
            ("outils pip", "interface.osc_tool_pip"),
            ("outils playlist chapitres", "interface.osc_tool_playlist"),
            ("outils reglages rapides", "interface.osc_tool_quick_settings"),
            ("outils plein ecran", "interface.osc_tool_fullscreen"),
        ] {
            let rows = settings_display_rows(&prefs, 0, query);
            assert!(field_ids(&rows).contains(&id), "{query} -> {id}");
        }

        // Choix proposé cherchable, valeur texte privée non.
        let rows = settings_display_rows(&prefs, 0, "english");
        assert!(field_ids(&rows).contains(&"general.language"));
        let mut prefs = Preferences::new();
        prefs
            .field_mut("general.screenshot_folder")
            .unwrap()
            .set_text(r"D:\DossierPriveXYZ");
        let rows =
            settings_display_rows(&prefs, 0, "DossierPriveXYZ");
        assert!(rows.is_empty(), "valeur texte jamais cherchée");
    }

    #[test]
    fn recherche_sans_resultat_vide_et_ids_uniques() {
        let prefs = Preferences::new();
        assert!(settings_display_rows(&prefs, 0, "mot-inexistant-xyz")
            .is_empty());
        let rows = settings_display_rows(&prefs, 0, "a");
        let mut ids = field_ids(&rows);
        let count = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), count, "aucun champ en double");
        assert!(count > 20, "recherche large réelle : {count}");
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
            "modules.plugins_folder",
            "general.ignored_update_version",
            "subtitles.font",
            "network.proxy_host",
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
        // La recherche retrouve les deux champs par le
        // nom du bouton, et eux seuls.
        let rows = settings_display_rows(&prefs, 0, "parcourir");
        assert_eq!(field_ids(&rows), BROWSE_FOLDER_FIELD_IDS);
        let rows = settings_display_rows(&prefs, 0, "dossier captures");
        assert!(field_ids(&rows).contains(&"general.screenshot_folder"));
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
            "schema=1\n700\t520\t-100\t900\n",
        );
        assert_eq!((parsed.w, parsed.h), (700.0, 520.0));
        assert_eq!(
            parsed.restore_position(0.0, 0.0, 1920.0, 1040.0),
            Some((0.0, 520.0)),
            "fenêtre ramenée entièrement visible"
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
    fn description_reglages_hauteur_adaptee_bornee() {
        assert_eq!(description_lines("", false, false), 0);
        assert_eq!(description_lines("  ", false, true), 0);
        assert_eq!(description_lines("Court.", false, true), 1);
        assert_eq!(
            description_lines(&"a".repeat(41), false, true),
            2,
            "interrupteur : valeur à droite, ligne resserrée"
        );
        assert_eq!(
            description_lines(&"a".repeat(41), true, false),
            1,
            "dossier : description pleine largeur"
        );
        assert_eq!(
            description_lines(&"a".repeat(500), false, false),
            8,
            "plafond huit lignes, aide longue visible"
        );
        assert_eq!(
            description_lines(&"é".repeat(37), false, false),
            2,
            "caractères Unicode comptés, pas octets"
        );
    }

    #[test]
    fn fenetre_reglages_separee_source() {
        let ui = include_str!("../ui/app.slint");
        for requis in [
            "export component SettingsWindow inherits Window",
            "preferred-width: 600px;",
            "preferred-height: 480px;",
            "callback query-changed(string);",
            "callback page-clicked(int);",
            "callback row-clicked(int);",
            "callback text-edit-accepted(string);",
            "accessible-label: root.lang-en ? \"Search settings\"",
            "accessible-live-region: polite;",
            "item.kind == 2 ? 76px : 136px",
            "callback browse-clicked(int);",
            "browse: bool,",
            "browse-label: string,",
            "accessible-label: item.browse-label;",
            "root.browse-clicked(i);",
            "description-lines: int,",
            "max(1, item.description-lines)",
            "settings-desc.preferred-height",
            "settings-flick.content-height",
            "Rectangle { height: 24px; }",
            "settings-indicator-dur",
            "settings-detail-dur",
            "root.categories.length - 1",
            "opacity: root.searching",
        ] {
            assert!(ui.contains(requis), "fenêtre Réglages incomplète : {requis}");
        }
        assert!(
            !ui.contains("root.panel == 4"),
            "ancien panneau Réglages revenu en doublon"
        );
    }

    #[test]
    fn groupes_continus_bornes_sans_deplacer_indices() {
        let h = |t: &str| SettingsDisplayRow::header(t.into(), 0, "Page", t);
        let f = |id: &str| SettingsDisplayRow::field(id, 0, "Page", "S");
        let rows = vec![h("A"), f("a1"), f("a2"), h("B"), f("b1"), h("C"), f("c1"), f("c2"), f("c3")];
        assert_eq!(settings_group_bounds(&rows), vec![
            (false, false, false),
            (true, true, false),
            (true, false, true),
            (false, false, false),
            (true, true, true),
            (false, false, false),
            (true, true, false),
            (true, false, false),
            (true, false, true),
        ]);
        assert!(settings_group_bounds(&[]).is_empty());
        // Sans en-tête (recherche dégénérée) : un seul groupe.
        assert_eq!(settings_group_bounds(&[f("x"), f("y")]),
            vec![(true, true, false), (true, false, true)]);
    }
}
