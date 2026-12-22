//! Fenêtre Inspecteur séparée façon IINA (Fenêtre >
//! Inspecteur, Ctrl+I, cahier §10) : instantané réel lu
//! dans libmpv à l'ouverture puis rafraîchi une fois par
//! seconde tant que la fenêtre est ouverte (position et
//! chapitre courant vivants, aucun polling quand elle est
//! fermée). Fenêtre non modale : le film, les dépôts et
//! les raccourcis de la fenêtre principale restent libres,
//! média fermé = état vide honnête puis reprise au média
//! suivant, recherche accents pliés, copie des lignes
//! visibles et géométrie gardée comme les autres fenêtres
//! séparées (historique, réglages, journal).
//!
//! Ce module est pur : il ne connaît ni libmpv ni Slint.
//! `main.rs` collecte les propriétés (`path`, `duration`,
//! `video-codec`, `track-list/...`, `chapter-list/...`…)
//! dans un [`InspectorSnapshot`], ce module compose les
//! lignes affichées. Toute valeur absente, non finie ou
//! aberrante donne « — » ou est omise, jamais un chiffre
//! inventé : l'inspecteur dit ce que libmpv sait, rien de
//! plus. Les textes venus du fichier (titres de pistes et
//! de chapitres) passent par le nettoyage des menus
//! (contrôles et marques de direction retirés, longueur
//! bornée) avant affichage.

use std::path::{Path, PathBuf};

use crate::menus::{clean_menu_label, track_menu_label_lang};
use crate::panels::fold_text;

/// Plafonds d'affichage : un fichier à des centaines de
/// pistes/chapitres ne doit ni figer l'ouverture ni produire
/// une liste sans fin ; le reste est résumé en une ligne.
pub const MAX_TRACK_ROWS: usize = 64;
pub const MAX_CHAPTER_ROWS: usize = 200;

/// Fenêtre Inspecteur séparée : aucune dimension IINA
/// connue (cahier §10 sans capture), reprise de la carte
/// 580×620 éprouvée en fenêtre 560×640 redimensionnable,
/// minimum gardant recherche, libellés et valeurs lisibles.
pub const INSPECTOR_WINDOW_W: f32 = 560.0;
pub const INSPECTOR_WINDOW_H: f32 = 640.0;
pub const INSPECTOR_WINDOW_MIN_W: f32 = 400.0;
pub const INSPECTOR_WINDOW_MIN_H: f32 = 320.0;

/// Une piste de `track-list`, telle que libmpv la décrit.
/// Les champs `demux_*` viennent de `track-list/N/demux-*`
/// (absents pour les sous-titres texte, par exemple).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InspectorTrack {
    /// `video`, `audio` ou `sub` (valeur libmpv brute).
    pub kind: String,
    pub id: i64,
    pub lang: Option<String>,
    pub title: Option<String>,
    pub codec: Option<String>,
    pub selected: bool,
    pub external: bool,
    pub forced: bool,
    pub is_default: bool,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub fps: Option<f64>,
    pub channels: Option<i64>,
    pub sample_rate: Option<i64>,
    pub bitrate_bps: Option<i64>,
}

/// Instantané complet du média en cours. Tous les champs
/// sont optionnels : un flux réseau sans taille, un MP3
/// sans vidéo ou un libmpv qui ne répond pas encore donnent
/// des sections honnêtement vides, pas un panneau cassé.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InspectorSnapshot {
    pub file_name: Option<String>,
    pub path: Option<String>,
    /// `file-format` libmpv (ex. `mkv`, `mp4`, `mp3`).
    pub format: Option<String>,
    pub file_size_bytes: Option<i64>,
    pub duration_s: Option<f64>,
    pub position_s: Option<f64>,
    pub paused: bool,
    pub speed: Option<f64>,
    // Vidéo sélectionnée (propriétés `video-*`/`width`…).
    pub video_codec: Option<String>,
    pub video_width: Option<i64>,
    pub video_height: Option<i64>,
    pub display_width: Option<i64>,
    pub display_height: Option<i64>,
    pub fps: Option<f64>,
    /// Vrai si `fps` vient de `estimated-vf-fps` (cadence
    /// estimée par libmpv) faute de `container-fps` : le
    /// libellé le dit, jamais présenté comme déclaré.
    pub fps_estimated: bool,
    pub video_bitrate_bps: Option<i64>,
    pub pixel_format: Option<String>,
    /// `hwdec-current` : `no` = décodage logiciel.
    pub hwdec_current: Option<String>,
    // Audio sélectionné (propriétés `audio-*`).
    pub audio_codec: Option<String>,
    pub audio_channels: Option<i64>,
    pub audio_channel_layout: Option<String>,
    pub audio_sample_rate: Option<i64>,
    pub audio_bitrate_bps: Option<i64>,
    pub audio_format: Option<String>,
    pub tracks: Vec<InspectorTrack>,
    /// (titre, début en secondes), ordre du fichier.
    pub chapters: Vec<(String, f64)>,
    pub current_chapter: Option<usize>,
}

/// Une ligne du panneau : en-tête de section (libellé seul,
/// accent monochrome côté interface) ou paire libellé/valeur.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InspectorRow {
    pub label: String,
    pub value: String,
    pub header: bool,
}

impl InspectorRow {
    fn header(label: &str) -> Self {
        Self { label: label.into(), value: String::new(), header: true }
    }
    fn row(label: impl Into<String>, value: impl Into<String>) -> Self {
        Self { label: label.into(), value: value.into(), header: false }
    }
}

const MISSING: &str = "—";

fn clean(value: &Option<String>) -> Option<String> {
    value.as_deref().and_then(clean_menu_label)
}

/// Nombre décimal localisé, zéros de fin retirés :
/// 23.976 -> « 23,976 » en français, « 23.976 » en anglais.
fn number(value: f64, decimals: usize, lang_en: bool) -> String {
    let text = format!("{value:.decimals$}");
    // Zéros de fin retirés seulement après la virgule :
    // « 640 » (kb/s) ne doit jamais devenir « 64 ».
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        &text
    };
    if lang_en {
        text.to_string()
    } else {
        text.replace('.', ",")
    }
}

fn tr<'a>(lang_en: bool, fr: &'a str, en: &'a str) -> &'a str {
    if lang_en { en } else { fr }
}

/// Taille de fichier lisible (unités décimales, comme
/// l'Explorateur Windows pour les gros fichiers).
pub fn fmt_bytes(bytes: i64) -> String {
    fmt_bytes_lang(bytes, false)
}

fn fmt_bytes_lang(bytes: i64, lang_en: bool) -> String {
    if bytes < 0 {
        return MISSING.into();
    }
    let b = bytes as f64;
    if bytes < 1_000 {
        format!("{bytes} {}", tr(lang_en, "o", "B"))
    } else if b < 1_000_000.0 {
        format!("{} {}", number(b / 1_000.0, 1, lang_en), tr(lang_en, "Ko", "KB"))
    } else if b < 1_000_000_000.0 {
        format!("{} {}", number(b / 1_000_000.0, 1, lang_en), tr(lang_en, "Mo", "MB"))
    } else {
        format!("{} {}", number(b / 1_000_000_000.0, 2, lang_en), tr(lang_en, "Go", "GB"))
    }
}

/// Débit libmpv (bits/s) en kb/s ou Mb/s. Zéro/négatif =
/// inconnu chez libmpv, jamais « 0 kb/s » affiché comme un
/// fait.
pub fn fmt_bitrate(bps: Option<i64>) -> Option<String> {
    fmt_bitrate_lang(bps, false)
}

fn fmt_bitrate_lang(bps: Option<i64>, lang_en: bool) -> Option<String> {
    let bps = bps.filter(|v| *v > 0)? as f64;
    if bps < 1_000_000.0 {
        Some(format!("{} kb/s", number(bps / 1_000.0, 0, lang_en)))
    } else {
        Some(format!("{} Mb/s", number(bps / 1_000_000.0, 2, lang_en)))
    }
}

/// Cadence : 23,976 gardé tel quel (le vrai chiffre du
/// fichier), pas arrondi en 24.
pub fn fmt_fps(fps: Option<f64>) -> Option<String> {
    fmt_fps_lang(fps, false)
}

fn fmt_fps_lang(fps: Option<f64>, lang_en: bool) -> Option<String> {
    let fps = fps.filter(|v| v.is_finite() && *v > 0.0 && *v <= 1_000.0)?;
    Some(format!("{} {}", number(fps, 3, lang_en), tr(lang_en, "im/s", "fps")))
}

/// Fréquence d'échantillonnage : 48000 -> « 48 kHz »,
/// 44100 -> « 44,1 kHz ».
pub fn fmt_sample_rate(hz: Option<i64>) -> Option<String> {
    fmt_sample_rate_lang(hz, false)
}

fn fmt_sample_rate_lang(hz: Option<i64>, lang_en: bool) -> Option<String> {
    let hz = hz.filter(|v| *v > 0)?;
    if hz < 1_000 {
        Some(format!("{hz} Hz"))
    } else {
        Some(format!("{} kHz", number(hz as f64 / 1_000.0, 1, lang_en)))
    }
}

/// Canaux : nom courant quand il est sans ambiguïté
/// (mono/stéréo/5.1/7.1), sinon le compte brut. La
/// disposition libmpv (`5.1(side)`…) est jointe par
/// l'appelant quand elle apporte une précision.
pub fn fmt_channels(count: Option<i64>) -> Option<String> {
    fmt_channels_lang(count, false)
}

fn fmt_channels_lang(count: Option<i64>, lang_en: bool) -> Option<String> {
    match count.filter(|v| *v > 0)? {
        1 => Some("1 (mono)".into()),
        2 => Some(tr(lang_en, "2 (stéréo)", "2 (stereo)").into()),
        6 => Some("6 (5.1)".into()),
        8 => Some("8 (7.1)".into()),
        n => Some(format!("{n} {}", tr(lang_en, "canaux", "channels"))),
    }
}

fn fmt_resolution(width: Option<i64>, height: Option<i64>) -> Option<String> {
    match (width, height) {
        (Some(w), Some(h)) if w > 0 && h > 0 => Some(format!("{w} × {h}")),
        _ => None,
    }
}

/// Durée/position : `fmt_time` partagé, mais une durée
/// inconnue (flux) donne « — », pas « 0:00 » mensonger.
fn fmt_duration(seconds: Option<f64>) -> String {
    match seconds.filter(|v| v.is_finite() && *v > 0.0) {
        Some(s) => crate::fmt_time(s),
        None => MISSING.into(),
    }
}

/// Description courte d'une piste pour la liste : langue/
/// titre (même libellé que les menus), codec, et le détail
/// propre au type (résolution/cadence, canaux/fréquence,
/// externe/forcée). Les morceaux absents sont simplement
/// omis ; une piste sans rien de connu dit « — ».
fn track_value(track: &InspectorTrack, lang_en: bool) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(label) = track_menu_label_lang(track.lang.as_deref(), track.title.as_deref(), lang_en) {
        parts.push(label);
    }
    if let Some(codec) = clean(&track.codec) {
        parts.push(codec);
    }
    match track.kind.as_str() {
        "video" => {
            if let Some(res) = fmt_resolution(track.width, track.height) {
                parts.push(res);
            }
            if let Some(fps) = fmt_fps_lang(track.fps, lang_en) {
                parts.push(fps);
            }
        }
        "audio" => {
            if let Some(ch) = fmt_channels_lang(track.channels, lang_en) {
                parts.push(ch);
            }
            if let Some(rate) = fmt_sample_rate_lang(track.sample_rate, lang_en) {
                parts.push(rate);
            }
        }
        _ => {}
    }
    if let Some(bitrate) = fmt_bitrate_lang(track.bitrate_bps, lang_en) {
        parts.push(bitrate);
    }
    if track.external {
        parts.push(tr(lang_en, "externe", "external").into());
    }
    if track.forced {
        parts.push(tr(lang_en, "forcée", "forced").into());
    }
    if track.is_default {
        parts.push(tr(lang_en, "par défaut", "default").into());
    }
    if parts.is_empty() {
        MISSING.into()
    } else {
        parts.join(" · ")
    }
}

/// Lignes d'une famille de pistes (vidéo/audio/sous-titres),
/// numérotées dans leur famille comme les menus, coche sur
/// la sélectionnée, plafond + résumé du reste.
fn track_rows(rows: &mut Vec<InspectorRow>, tracks: &[&InspectorTrack], noun: &str, lang_en: bool) {
    for (i, track) in tracks.iter().take(MAX_TRACK_ROWS).enumerate() {
        let check = if track.selected { "✓ " } else { "" };
        rows.push(InspectorRow::row(
            format!("{check}{noun} {}", i + 1),
            track_value(track, lang_en),
        ));
    }
    if tracks.len() > MAX_TRACK_ROWS {
        rows.push(InspectorRow::row(
            "…",
            if lang_en { format!("and {} more", tracks.len() - MAX_TRACK_ROWS) } else { format!("et {} autres", tracks.len() - MAX_TRACK_ROWS) },
        ));
    }
}

/// Compose toutes les lignes du panneau, sections Fichier /
/// Vidéo / Audio / Sous-titres / Chapitres. Une section
/// sans piste le dit (« Aucune piste vidéo ») plutôt que de
/// disparaître : l'absence est une information, surtout
/// pour un MP3 ou un film sans sous-titres.
pub fn inspector_rows(snap: &InspectorSnapshot) -> Vec<InspectorRow> {
    inspector_rows_lang(snap, false)
}

/// Même composition dans la langue de l'interface : la
/// fenêtre séparée ne sert plus des libellés français
/// dans une interface anglaise.
pub fn inspector_rows_lang(
    snap: &InspectorSnapshot,
    lang_en: bool,
) -> Vec<InspectorRow> {
    let mut rows = Vec::new();

    rows.push(InspectorRow::header(tr(lang_en, "Fichier", "File")));
    rows.push(InspectorRow::row(
        tr(lang_en, "Nom", "Name"),
        clean(&snap.file_name).unwrap_or_else(|| MISSING.into()),
    ));
    // Chemin seulement s'il apporte plus que le nom (fichier
    // local) ; un flux n'a que son adresse, déjà en nom.
    if let (Some(path), Some(name)) = (clean(&snap.path), clean(&snap.file_name)) {
        if path != name {
            rows.push(InspectorRow::row(tr(lang_en, "Chemin", "Path"), path));
        }
    }
    if let Some(format) = clean(&snap.format) {
        // libmpv peut rendre la liste du démultiplexeur
        // (« mov,mp4,m4a,3gp… » pour un MP4) : on affiche
        // le nom qui correspond à l'extension du fichier
        // quand il est dans la liste, sinon le premier.
        let extension = snap
            .file_name
            .as_deref()
            .and_then(|name| name.rsplit('.').next())
            .map(|ext| ext.trim().to_ascii_lowercase())
            .filter(|ext| !ext.is_empty() && ext.len() <= 8);
        let format = format
            .split(',')
            .map(str::trim)
            .find(|part| {
                extension.as_deref()
                    .is_some_and(|ext| part.eq_ignore_ascii_case(ext))
            })
            .or_else(|| format.split(',').next().map(str::trim))
            .unwrap_or("");
        if !format.is_empty() {
            rows.push(InspectorRow::row("Format", format.to_uppercase()));
        }
    }
    if let Some(size) = snap.file_size_bytes.filter(|v| *v >= 0) {
        rows.push(InspectorRow::row(tr(lang_en, "Taille", "Size"), fmt_bytes_lang(size, lang_en)));
    }
    rows.push(InspectorRow::row(tr(lang_en, "Durée", "Duration"), fmt_duration(snap.duration_s)));
    let position = match (
        snap.position_s.filter(|v| v.is_finite() && *v >= 0.0),
        snap.duration_s.filter(|v| v.is_finite() && *v > 0.0),
    ) {
        (Some(pos), Some(dur)) => format!(
            "{} / {} ({} %)",
            crate::fmt_time(pos.min(dur)),
            crate::fmt_time(dur),
            number((pos / dur * 100.0).clamp(0.0, 100.0), 0, lang_en)
        ),
        (Some(pos), None) => crate::fmt_time(pos),
        _ => MISSING.into(),
    };
    rows.push(InspectorRow::row("Position", position));
    rows.push(InspectorRow::row(
        tr(lang_en, "État", "State"),
        if snap.paused {
            tr(lang_en, "En pause", "Paused")
        } else {
            tr(lang_en, "En lecture", "Playing")
        },
    ));
    if let Some(speed) = snap.speed.filter(|v| v.is_finite() && *v > 0.0 && (*v - 1.0).abs() > 0.001) {
        rows.push(InspectorRow::row(tr(lang_en, "Vitesse", "Speed"), format!("{}×", number(speed, 2, lang_en))));
    }

    let videos: Vec<&InspectorTrack> =
        snap.tracks.iter().filter(|t| t.kind == "video").collect();
    let audios: Vec<&InspectorTrack> =
        snap.tracks.iter().filter(|t| t.kind == "audio").collect();
    let subs: Vec<&InspectorTrack> =
        snap.tracks.iter().filter(|t| t.kind == "sub").collect();

    rows.push(InspectorRow::header(tr(lang_en, "Vidéo", "Video")));
    if videos.is_empty() && snap.video_codec.is_none() {
        rows.push(InspectorRow::row(tr(lang_en, "Piste", "Track"), tr(lang_en, "Aucune piste vidéo", "No video track")));
    } else {
        rows.push(InspectorRow::row(
            "Codec",
            clean(&snap.video_codec)
                .or_else(|| videos.iter().find(|t| t.selected).and_then(|t| clean(&t.codec)))
                .unwrap_or_else(|| MISSING.into()),
        ));
        let source = fmt_resolution(snap.video_width, snap.video_height);
        let display = fmt_resolution(snap.display_width, snap.display_height);
        rows.push(InspectorRow::row(
            tr(lang_en, "Résolution", "Resolution"),
            match (&source, &display) {
                (Some(s), Some(d)) if s != d => format!("{s} ({} {d})", tr(lang_en, "affichée", "displayed")),
                (Some(s), _) => s.clone(),
                (None, Some(d)) => d.clone(),
                _ => MISSING.into(),
            },
        ));
        if let Some(fps) = fmt_fps_lang(snap.fps, lang_en) {
            rows.push(InspectorRow::row(
                if snap.fps_estimated { tr(lang_en, "Cadence estimée", "Estimated frame rate") } else { tr(lang_en, "Cadence", "Frame rate") },
                fps,
            ));
        }
        if let Some(bitrate) = fmt_bitrate_lang(snap.video_bitrate_bps, lang_en) {
            rows.push(InspectorRow::row(tr(lang_en, "Débit", "Bitrate"), bitrate));
        }
        if let Some(pixel) = clean(&snap.pixel_format) {
            rows.push(InspectorRow::row(tr(lang_en, "Format de pixel", "Pixel format"), pixel));
        }
        if let Some(hwdec) = clean(&snap.hwdec_current) {
            rows.push(InspectorRow::row(
                tr(lang_en, "Décodage", "Decoding"),
                if hwdec == "no" {
                    tr(lang_en, "Logiciel", "Software").to_string()
                } else {
                    format!("{} ({hwdec})", tr(lang_en, "Matériel", "Hardware"))
                },
            ));
        }
        track_rows(&mut rows, &videos, tr(lang_en, "Piste", "Track"), lang_en);
    }

    rows.push(InspectorRow::header("Audio"));
    if audios.is_empty() && snap.audio_codec.is_none() {
        rows.push(InspectorRow::row(tr(lang_en, "Piste", "Track"), tr(lang_en, "Aucune piste audio", "No audio track")));
    } else {
        rows.push(InspectorRow::row(
            "Codec",
            clean(&snap.audio_codec)
                .or_else(|| audios.iter().find(|t| t.selected).and_then(|t| clean(&t.codec)))
                .unwrap_or_else(|| MISSING.into()),
        ));
        let channels = fmt_channels_lang(snap.audio_channels, lang_en);
        let layout = clean(&snap.audio_channel_layout);
        if channels.is_some() || layout.is_some() {
            rows.push(InspectorRow::row(
                tr(lang_en, "Canaux", "Channels"),
                match (channels, layout) {
                    (Some(c), Some(l)) if !c.contains(&l) => format!("{c} · {l}"),
                    (Some(c), _) => c,
                    (None, Some(l)) => l,
                    _ => unreachable!(),
                },
            ));
        }
        if let Some(rate) = fmt_sample_rate_lang(snap.audio_sample_rate, lang_en) {
            rows.push(InspectorRow::row(tr(lang_en, "Échantillonnage", "Sample rate"), rate));
        }
        if let Some(bitrate) = fmt_bitrate_lang(snap.audio_bitrate_bps, lang_en) {
            rows.push(InspectorRow::row(tr(lang_en, "Débit", "Bitrate"), bitrate));
        }
        if let Some(format) = clean(&snap.audio_format) {
            rows.push(InspectorRow::row("Format", format));
        }
        track_rows(&mut rows, &audios, tr(lang_en, "Piste", "Track"), lang_en);
    }

    rows.push(InspectorRow::header(tr(lang_en, "Sous-titres", "Subtitles")));
    if subs.is_empty() {
        rows.push(InspectorRow::row(tr(lang_en, "Piste", "Track"), tr(lang_en, "Aucun sous-titre", "No subtitles")));
    } else {
        track_rows(&mut rows, &subs, tr(lang_en, "Piste", "Track"), lang_en);
    }

    rows.push(InspectorRow::header(tr(lang_en, "Chapitres", "Chapters")));
    if snap.chapters.is_empty() {
        rows.push(InspectorRow::row(tr(lang_en, "Chapitre", "Chapter"), tr(lang_en, "Aucun chapitre", "No chapters")));
    } else {
        for (i, (title, at)) in snap.chapters.iter().take(MAX_CHAPTER_ROWS).enumerate() {
            let check = if snap.current_chapter == Some(i) { "✓ " } else { "" };
            let label = if at.is_finite() && *at >= 0.0 {
                format!("{check}{}", crate::fmt_time(*at))
            } else {
                format!("{check}{} {}", tr(lang_en, "Chapitre", "Chapter"), i + 1)
            };
            rows.push(InspectorRow::row(
                label,
                clean_menu_label(title)
                    .unwrap_or_else(|| format!("{} {}", tr(lang_en, "Chapitre", "Chapter"), i + 1)),
            ));
        }
        if snap.chapters.len() > MAX_CHAPTER_ROWS {
            rows.push(InspectorRow::row(
                "…",
                if lang_en { format!("and {} more", snap.chapters.len() - MAX_CHAPTER_ROWS) } else { format!("et {} autres", snap.chapters.len() - MAX_CHAPTER_ROWS) },
            ));
            // Chapitre courant au-delà du plafond : dit quand
            // même, sinon sa coche serait invisible.
            if let Some(current) = snap.current_chapter
                .filter(|c| *c >= MAX_CHAPTER_ROWS && *c < snap.chapters.len())
            {
                let (title, at) = &snap.chapters[current];
                let label = if at.is_finite() && *at >= 0.0 {
                    format!("✓ {}", crate::fmt_time(*at))
                } else {
                    format!("✓ {} {}", tr(lang_en, "Chapitre", "Chapter"), current + 1)
                };
                rows.push(InspectorRow::row(
                    label,
                    clean_menu_label(title)
                        .unwrap_or_else(|| format!("{} {}", tr(lang_en, "Chapitre", "Chapter"), current + 1)),
                ));
            }
        }
    }

    rows
}

/// Lignes visibles sous la recherche de la fenêtre :
/// tous les mots exigés, casse et accents pliés par la
/// table partagée (panels::fold_text), libellé et valeur
/// cherchés. Un en-tête de section reste affiché si la
/// section ou une de ses lignes correspond, jamais un
/// en-tête orphelin ; requête vide = tout, inchangé.
pub fn visible_rows(
    rows: &[InspectorRow],
    query: &str,
) -> Vec<InspectorRow> {
    let words: Vec<String> = fold_text(query)
        .split_whitespace()
        .map(str::to_string)
        .collect();
    if words.is_empty() {
        return rows.to_vec();
    }
    let matches = |row: &InspectorRow, section: &str| {
        // Les mots peuvent se répartir entre la section
        // et la ligne (« video hevc » trouve le codec
        // dans la section Vidéo).
        let hay = fold_text(&format!(
            "{section} {} {}", row.label, row.value));
        words.iter().all(|word| hay.contains(word.as_str()))
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < rows.len() {
        if rows[i].header {
            let start = i;
            i += 1;
            while i < rows.len() && !rows[i].header {
                i += 1;
            }
            let section = &rows[start..i];
            if matches(&section[0], "") {
                out.extend(section.iter().cloned());
            } else {
                let kept: Vec<&InspectorRow> = section[1..]
                    .iter()
                    .filter(|row| matches(row, &section[0].label))
                    .collect();
                if !kept.is_empty() {
                    out.push(section[0].clone());
                    out.extend(kept.into_iter().cloned());
                }
            }
        } else {
            if matches(&rows[i], "") {
                out.push(rows[i].clone());
            }
            i += 1;
        }
    }
    out
}

/// Texte copiable des lignes visibles : en-têtes seuls,
/// paires « libellé : valeur », exactement ce que la
/// fenêtre montre sous la recherche courante.
pub fn visible_text(rows: &[InspectorRow]) -> String {
    rows.iter()
        .map(|row| {
            if row.header {
                row.label.clone()
            } else {
                format!("{} : {}", row.label, row.value)
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Libellé accessible d'une ligne pour Narrator.
pub fn accessible_label(row: &InspectorRow) -> String {
    if row.header {
        row.label.clone()
    } else {
        format!("{} : {}", row.label, row.value)
    }
}

/// Pied de fenêtre honnête : aucun média, compteurs de
/// recherche ou simple rappel de rafraîchissement.
pub fn status_text(
    has_media: bool,
    shown: usize,
    total: usize,
    filtering: bool,
    lang_en: bool,
) -> String {
    if !has_media {
        return tr(
            lang_en,
            "Aucun média en cours",
            "No media playing",
        )
        .into();
    }
    if filtering {
        if lang_en {
            format!("{shown} of {total} lines shown")
        } else {
            format!("{shown} ligne{} affichée{} sur {total}",
                if shown > 1 { "s" } else { "" },
                if shown > 1 { "s" } else { "" })
        }
    } else if lang_en {
        "Updated every second while open".into()
    } else {
        "Actualisé chaque seconde tant que la fenêtre est ouverte".into()
    }
}

/// Texte central quand aucune ligne n'est visible :
/// aucun média et recherche sans résultat sont deux
/// états distincts, jamais un vide muet.
pub fn empty_text(
    has_media: bool,
    filtering: bool,
    lang_en: bool,
) -> String {
    if !has_media {
        tr(
            lang_en,
            "Ouvre un média : ses informations apparaîtront ici.",
            "Open media and its information will appear here.",
        )
        .into()
    } else if filtering {
        tr(
            lang_en,
            "Aucune ligne ne correspond à cette recherche.",
            "No line matches this search.",
        )
        .into()
    } else {
        String::new()
    }
}

/// Géométrie gardée de la fenêtre Inspecteur, même
/// contrat que Journal/Réglages/Historique : taille
/// bornée, position seulement si les deux coordonnées
/// sont plausibles, réouverture entièrement visible sur
/// l'écran le plus proche choisi par l'appelant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InspectorWindowGeometry {
    pub w: f32,
    pub h: f32,
    pub x: Option<f32>,
    pub y: Option<f32>,
}

impl Default for InspectorWindowGeometry {
    fn default() -> Self {
        Self {
            w: INSPECTOR_WINDOW_W,
            h: INSPECTOR_WINDOW_H,
            x: None,
            y: None,
        }
    }
}

impl InspectorWindowGeometry {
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
                INSPECTOR_WINDOW_MIN_W,
                1920.0,
                INSPECTOR_WINDOW_W,
            ),
            h: bound(
                h,
                INSPECTOR_WINDOW_MIN_H,
                1400.0,
                INSPECTOR_WINDOW_H,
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
            .join("inspector-window.txt")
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

    fn film() -> InspectorSnapshot {
        InspectorSnapshot {
            file_name: Some("Film.mkv".into()),
            path: Some("D:\\Films\\Film.mkv".into()),
            format: Some("mkv".into()),
            file_size_bytes: Some(8_589_934_592),
            duration_s: Some(5_400.0),
            position_s: Some(1_350.0),
            paused: false,
            speed: Some(1.0),
            video_codec: Some("hevc".into()),
            video_width: Some(3840),
            video_height: Some(2160),
            display_width: Some(3840),
            display_height: Some(2160),
            fps: Some(23.976),
            fps_estimated: false,
            video_bitrate_bps: Some(12_500_000),
            pixel_format: Some("yuv420p10".into()),
            hwdec_current: Some("d3d11va".into()),
            audio_codec: Some("eac3".into()),
            audio_channels: Some(6),
            audio_channel_layout: Some("5.1(side)".into()),
            audio_sample_rate: Some(48_000),
            audio_bitrate_bps: Some(640_000),
            audio_format: Some("floatp".into()),
            tracks: vec![
                InspectorTrack {
                    kind: "video".into(), id: 1, codec: Some("hevc".into()),
                    selected: true, width: Some(3840), height: Some(2160),
                    fps: Some(23.976), ..Default::default()
                },
                InspectorTrack {
                    kind: "audio".into(), id: 1, lang: Some("fra".into()),
                    codec: Some("eac3".into()), selected: true,
                    channels: Some(6), sample_rate: Some(48_000),
                    bitrate_bps: Some(640_000), is_default: true,
                    ..Default::default()
                },
                InspectorTrack {
                    kind: "audio".into(), id: 2, lang: Some("eng".into()),
                    codec: Some("ac3".into()), channels: Some(2),
                    ..Default::default()
                },
                InspectorTrack {
                    kind: "sub".into(), id: 1, lang: Some("fra".into()),
                    codec: Some("ass".into()), selected: true, forced: true,
                    ..Default::default()
                },
            ],
            chapters: vec![
                ("Ouverture".into(), 0.0),
                ("Le voyage".into(), 600.0),
                ("Final".into(), 4_800.0),
            ],
            current_chapter: Some(1),
        }
    }

    fn valeur<'a>(rows: &'a [InspectorRow], label: &str) -> Option<&'a str> {
        rows.iter()
            .find(|r| !r.header && r.label == label)
            .map(|r| r.value.as_str())
    }

    #[test]
    fn film_complet_sections_et_valeurs_reelles() {
        let rows = inspector_rows(&film());
        let headers: Vec<&str> = rows.iter().filter(|r| r.header)
            .map(|r| r.label.as_str()).collect();
        assert_eq!(headers,
            ["Fichier", "Vidéo", "Audio", "Sous-titres", "Chapitres"]);
        assert_eq!(valeur(&rows, "Nom"), Some("Film.mkv"));
        assert_eq!(valeur(&rows, "Chemin"), Some("D:\\Films\\Film.mkv"));
        assert_eq!(valeur(&rows, "Format"), Some("MKV"));
        assert_eq!(valeur(&rows, "Taille"), Some("8,59 Go"));
        assert_eq!(valeur(&rows, "Durée"), Some("1:30:00"));
        assert_eq!(valeur(&rows, "Position"), Some("22:30 / 1:30:00 (25 %)"));
        assert_eq!(valeur(&rows, "État"), Some("En lecture"));
        // Vitesse 1× : pas de ligne, c'est l'état normal.
        assert_eq!(valeur(&rows, "Vitesse"), None);
        assert_eq!(valeur(&rows, "Résolution"), Some("3840 × 2160"));
        assert_eq!(valeur(&rows, "Cadence"), Some("23,976 im/s"));
        assert_eq!(valeur(&rows, "Décodage"), Some("Matériel (d3d11va)"));
        assert_eq!(valeur(&rows, "Canaux"), Some("6 (5.1) · 5.1(side)"));
        assert_eq!(valeur(&rows, "Échantillonnage"), Some("48 kHz"));
        // Pistes cochées = sélectionnées, numérotées par famille.
        assert!(valeur(&rows, "✓ Piste 1").is_some());
        let audio2 = rows.iter().filter(|r| r.label == "Piste 2")
            .map(|r| r.value.as_str()).collect::<Vec<_>>();
        assert_eq!(audio2.len(), 1);
        assert!(audio2[0].contains("Anglais"), "{}", audio2[0]);
        // Chapitre courant coché, temps en libellé.
        assert_eq!(valeur(&rows, "✓ 10:00"), Some("Le voyage"));
        assert_eq!(valeur(&rows, "0:00"), Some("Ouverture"));
    }

    #[test]
    fn audio_seul_et_valeurs_absentes_honnetes() {
        // MP3 : pas de vidéo, pas de sous-titres/chapitres,
        // sections présentes mais dites vides, aucun chiffre
        // inventé pour l'inconnu.
        let snap = InspectorSnapshot {
            file_name: Some("Chanson.mp3".into()),
            duration_s: Some(214.0),
            position_s: Some(10.0),
            paused: true,
            speed: Some(1.5),
            audio_codec: Some("mp3".into()),
            audio_channels: Some(2),
            audio_sample_rate: Some(44_100),
            audio_bitrate_bps: Some(320_000),
            tracks: vec![InspectorTrack {
                kind: "audio".into(), id: 1, codec: Some("mp3".into()),
                selected: true, channels: Some(2), ..Default::default()
            }],
            ..Default::default()
        };
        let rows = inspector_rows(&snap);
        assert_eq!(valeur(&rows, "Piste"), Some("Aucune piste vidéo"));
        assert!(rows.iter().any(|r| r.value == "Aucun sous-titre"));
        assert!(rows.iter().any(|r| r.value == "Aucun chapitre"));
        assert_eq!(valeur(&rows, "État"), Some("En pause"));
        assert_eq!(valeur(&rows, "Vitesse"), Some("1,5×"));
        assert_eq!(valeur(&rows, "Canaux"), Some("2 (stéréo)"));
        assert_eq!(valeur(&rows, "Échantillonnage"), Some("44,1 kHz"));
        // Pas de chemin distinct, pas de taille/format inconnus.
        assert_eq!(valeur(&rows, "Chemin"), None);
        assert_eq!(valeur(&rows, "Taille"), None);
        assert_eq!(valeur(&rows, "Format"), None);
    }

    #[test]
    fn instantane_vide_ne_panique_pas_et_dit_inconnu() {
        // libmpv muet / flux sans métadonnées : panneau
        // complet, « — » partout où il faut.
        let rows = inspector_rows(&InspectorSnapshot::default());
        assert_eq!(valeur(&rows, "Nom"), Some("—"));
        assert_eq!(valeur(&rows, "Durée"), Some("—"));
        assert_eq!(valeur(&rows, "Position"), Some("—"));
        assert_eq!(rows.iter().filter(|r| r.header).count(), 5);
    }

    #[test]
    fn valeurs_aberrantes_rejetees() {
        let snap = InspectorSnapshot {
            duration_s: Some(f64::NAN),
            position_s: Some(-5.0),
            speed: Some(f64::INFINITY),
            fps: Some(10_000.0),
            video_bitrate_bps: Some(0),
            audio_bitrate_bps: Some(-1),
            file_size_bytes: Some(-42),
            video_width: Some(0),
            video_height: Some(-1080),
            chapters: vec![("X".into(), f64::NAN)],
            current_chapter: Some(9),
            ..Default::default()
        };
        let rows = inspector_rows(&snap);
        assert_eq!(valeur(&rows, "Durée"), Some("—"));
        assert_eq!(valeur(&rows, "Position"), Some("—"));
        assert_eq!(valeur(&rows, "Vitesse"), None);
        assert_eq!(valeur(&rows, "Taille"), None);
        assert_eq!(valeur(&rows, "Cadence"), None);
        assert_eq!(valeur(&rows, "Débit"), None);
        // Chapitre au temps aberrant : numéroté, pas coché
        // (indice courant hors liste ignoré).
        assert_eq!(valeur(&rows, "Chapitre 1"), Some("X"));
    }

    #[test]
    fn formats_francais() {
        assert_eq!(fmt_bytes(512), "512 o");
        assert_eq!(fmt_bytes(1_500), "1,5 Ko");
        assert_eq!(fmt_bytes(2_500_000), "2,5 Mo");
        // Zéro significatif d'un entier : jamais retiré.
        assert_eq!(fmt_bytes(640_000), "640 Ko");
        assert_eq!(fmt_bytes(-1), "—");
        assert_eq!(fmt_bitrate(Some(640_000)).as_deref(), Some("640 kb/s"));
        assert_eq!(fmt_bitrate(Some(12_500_000)).as_deref(), Some("12,5 Mb/s"));
        assert_eq!(fmt_bitrate(Some(0)), None);
        assert_eq!(fmt_fps(Some(25.0)).as_deref(), Some("25 im/s"));
        assert_eq!(fmt_fps(Some(59.94)).as_deref(), Some("59,94 im/s"));
        assert_eq!(fmt_sample_rate(Some(96_000)).as_deref(), Some("96 kHz"));
        assert_eq!(fmt_channels(Some(1)).as_deref(), Some("1 (mono)"));
        assert_eq!(fmt_channels(Some(8)).as_deref(), Some("8 (7.1)"));
        assert_eq!(fmt_channels(Some(4)).as_deref(), Some("4 canaux"));
        assert_eq!(fmt_channels(Some(0)), None);
    }

    #[test]
    fn textes_du_fichier_nettoyes_et_plafonds() {
        // Titre de chapitre hostile (contrôles, marque de
        // direction) : nettoyé comme les menus. Plafonds :
        // 100 pistes audio + 300 chapitres bornés avec résumé.
        let mut snap = film();
        snap.chapters = (0..300)
            .map(|i| (format!("Chap\u{202e}itre\n{i}"), i as f64 * 60.0))
            .collect();
        snap.tracks = (0..100).map(|i| InspectorTrack {
            kind: "audio".into(), id: i + 1, codec: Some("aac".into()),
            ..Default::default()
        }).collect();
        let rows = inspector_rows(&snap);
        assert!(rows.iter().all(|r| !r.value.contains('\u{202e}')
            && !r.value.contains('\n')));
        assert!(rows.iter().any(|r| r.value == "et 36 autres"),
            "plafond pistes");
        assert!(rows.iter().any(|r| r.value == "et 100 autres"),
            "plafond chapitres");
        assert!(rows.len() <= 5 + 12 + MAX_TRACK_ROWS * 3 + MAX_CHAPTER_ROWS + 4);
    }

    #[test]
    fn format_conteneur_liste_demultiplexeur_reduite() {
        // file-format libmpv pour un MP4 : liste lavf, seul
        // le premier nom est le conteneur à montrer.
        let mut snap = film();
        snap.file_name = Some("Film.mp4".into());
        snap.format = Some("mov,mp4,m4a,3gp,3g2,mj2".into());
        let rows = inspector_rows(&snap);
        assert_eq!(valeur(&rows, "Format"), Some("MP4"));
        // Extension absente de la liste : premier nom gardé.
        snap.file_name = Some("Film.xyz".into());
        let rows = inspector_rows(&snap);
        assert_eq!(valeur(&rows, "Format"), Some("MOV"));
    }

    #[test]
    fn cadence_estimee_dite_et_chapitre_courant_hors_plafond() {
        let mut snap = film();
        snap.fps_estimated = true;
        snap.chapters = (0..250)
            .map(|i| (format!("Chapitre {}", i + 1), i as f64 * 60.0))
            .collect();
        snap.current_chapter = Some(240);
        let rows = inspector_rows(&snap);
        assert_eq!(valeur(&rows, "Cadence estimée"), Some("23,976 im/s"));
        assert_eq!(valeur(&rows, "Cadence"), None);
        // 240 min = 4:00:00, coché malgré le plafond de 200.
        assert_eq!(valeur(&rows, "✓ 4:00:00"), Some("Chapitre 241"));
    }

    #[test]
    fn resolution_affichee_differente_dite() {
        // Anamorphique : source et affichée diffèrent, les
        // deux sont dites au lieu d'en cacher une.
        let mut snap = film();
        snap.video_width = Some(720);
        snap.video_height = Some(576);
        snap.display_width = Some(1024);
        snap.display_height = Some(576);
        let rows = inspector_rows(&snap);
        assert_eq!(valeur(&rows, "Résolution"),
            Some("720 × 576 (affichée 1024 × 576)"));
    }
    #[test]
    fn fenetre_recherche_copie_et_etats() {
        let rows = inspector_rows(&film());
        // Accents/casse pliés, tous les mots exigés,
        // en-tête de section gardé avec ses lignes.
        let found = visible_rows(&rows, "video hevc");
        assert!(found.iter().any(|r| r.header && r.label == "Vidéo"));
        assert!(found.iter().any(|r| r.value.contains("hevc")));
        assert!(!found.iter().any(|r| r.header && r.label == "Audio"));
        // Section cherchée par son nom : toutes ses lignes.
        let audio = visible_rows(&rows, "audio");
        assert!(audio.iter().any(|r| r.value.contains("eac3")));
        assert_eq!(visible_rows(&rows, "  "), rows);
        assert!(visible_rows(&rows, "introuvable xyz").is_empty());
        let text = visible_text(&found);
        assert!(text.starts_with("Vidéo\n"));
        assert!(text.contains("Codec : hevc"));
        assert_eq!(accessible_label(&found[0]), "Vidéo");
        assert_eq!(status_text(false, 0, 0, false, false),
            "Aucun média en cours");
        assert!(empty_text(false, false, true).contains("Open media"));
        assert!(empty_text(true, true, false).contains("Aucune ligne"));
        assert_eq!(status_text(true, 2, 9, true, true),
            "2 of 9 lines shown");
    }

    #[test]
    fn fenetre_anglais_et_geometrie() {
        let rows = inspector_rows_lang(&film(), true);
        let headers: Vec<&str> = rows.iter().filter(|r| r.header)
            .map(|r| r.label.as_str()).collect();
        assert_eq!(headers,
            ["File", "Video", "Audio", "Subtitles", "Chapters"]);
        assert_eq!(valeur(&rows, "Size"), Some("8.59 GB"));
        assert_eq!(valeur(&rows, "Frame rate"), Some("23.976 fps"));
        assert_eq!(valeur(&rows, "State"), Some("Playing"));
        assert_eq!(valeur(&rows, "Decoding"),
            Some("Hardware (d3d11va)"));
        let kept = InspectorWindowGeometry::clamped(
            10.0, 9999.0, Some(50.0), Some(60.0));
        assert_eq!(kept.w, INSPECTOR_WINDOW_MIN_W);
        assert_eq!(kept.h, 1400.0);
        assert_eq!(InspectorWindowGeometry::parse(&kept.serialize()), kept);
        assert_eq!(InspectorWindowGeometry::parse("n'importe quoi"),
            InspectorWindowGeometry::default());
        assert_eq!(
            InspectorWindowGeometry::clamped(
                560.0, 640.0, Some(9999.0), Some(0.0))
                .restore_position(0.0, 0.0, 1920.0, 1040.0),
            Some((1360.0, 0.0)));
    }

}
