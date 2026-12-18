//! Inspecteur fichier façon IINA (Fenêtre > Inspecteur,
//! Ctrl+I) : instantané réel lu dans libmpv à l'ouverture
//! puis rafraîchi une fois par seconde tant que le panneau
//! est ouvert (position et chapitre courant vivants, aucun
//! polling quand il est fermé).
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

use crate::menus::{clean_menu_label, track_menu_label};

/// Plafonds d'affichage : un fichier à des centaines de
/// pistes/chapitres ne doit ni figer l'ouverture ni produire
/// une liste sans fin ; le reste est résumé en une ligne.
pub const MAX_TRACK_ROWS: usize = 64;
pub const MAX_CHAPTER_ROWS: usize = 200;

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
/// bleu Pandia côté interface) ou paire libellé/valeur.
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

/// Nombre décimal à la française, zéros de fin retirés :
/// 23.976 -> « 23,976 », 25.0 -> « 25 », 44.1 -> « 44,1 ».
fn fr_number(value: f64, decimals: usize) -> String {
    let text = format!("{value:.decimals$}");
    // Zéros de fin retirés seulement après la virgule :
    // « 640 » (kb/s) ne doit jamais devenir « 64 ».
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        &text
    };
    text.replace('.', ",")
}

/// Taille de fichier lisible (unités décimales, comme
/// l'Explorateur Windows pour les gros fichiers).
pub fn fmt_bytes(bytes: i64) -> String {
    if bytes < 0 {
        return MISSING.into();
    }
    let b = bytes as f64;
    if bytes < 1_000 {
        format!("{bytes} o")
    } else if b < 1_000_000.0 {
        format!("{} Ko", fr_number(b / 1_000.0, 1))
    } else if b < 1_000_000_000.0 {
        format!("{} Mo", fr_number(b / 1_000_000.0, 1))
    } else {
        format!("{} Go", fr_number(b / 1_000_000_000.0, 2))
    }
}

/// Débit libmpv (bits/s) en kb/s ou Mb/s. Zéro/négatif =
/// inconnu chez libmpv, jamais « 0 kb/s » affiché comme un
/// fait.
pub fn fmt_bitrate(bps: Option<i64>) -> Option<String> {
    let bps = bps.filter(|v| *v > 0)? as f64;
    if bps < 1_000_000.0 {
        Some(format!("{} kb/s", fr_number(bps / 1_000.0, 0)))
    } else {
        Some(format!("{} Mb/s", fr_number(bps / 1_000_000.0, 2)))
    }
}

/// Cadence : 23,976 gardé tel quel (le vrai chiffre du
/// fichier), pas arrondi en 24.
pub fn fmt_fps(fps: Option<f64>) -> Option<String> {
    let fps = fps.filter(|v| v.is_finite() && *v > 0.0 && *v <= 1_000.0)?;
    Some(format!("{} im/s", fr_number(fps, 3)))
}

/// Fréquence d'échantillonnage : 48000 -> « 48 kHz »,
/// 44100 -> « 44,1 kHz ».
pub fn fmt_sample_rate(hz: Option<i64>) -> Option<String> {
    let hz = hz.filter(|v| *v > 0)?;
    if hz < 1_000 {
        Some(format!("{hz} Hz"))
    } else {
        Some(format!("{} kHz", fr_number(hz as f64 / 1_000.0, 1)))
    }
}

/// Canaux : nom courant quand il est sans ambiguïté
/// (mono/stéréo/5.1/7.1), sinon le compte brut. La
/// disposition libmpv (`5.1(side)`…) est jointe par
/// l'appelant quand elle apporte une précision.
pub fn fmt_channels(count: Option<i64>) -> Option<String> {
    match count.filter(|v| *v > 0)? {
        1 => Some("1 (mono)".into()),
        2 => Some("2 (stéréo)".into()),
        6 => Some("6 (5.1)".into()),
        8 => Some("8 (7.1)".into()),
        n => Some(format!("{n} canaux")),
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
fn track_value(track: &InspectorTrack) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(label) = track_menu_label(track.lang.as_deref(), track.title.as_deref()) {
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
            if let Some(fps) = fmt_fps(track.fps) {
                parts.push(fps);
            }
        }
        "audio" => {
            if let Some(ch) = fmt_channels(track.channels) {
                parts.push(ch);
            }
            if let Some(rate) = fmt_sample_rate(track.sample_rate) {
                parts.push(rate);
            }
        }
        _ => {}
    }
    if let Some(bitrate) = fmt_bitrate(track.bitrate_bps) {
        parts.push(bitrate);
    }
    if track.external {
        parts.push("externe".into());
    }
    if track.forced {
        parts.push("forcée".into());
    }
    if track.is_default {
        parts.push("par défaut".into());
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
fn track_rows(rows: &mut Vec<InspectorRow>, tracks: &[&InspectorTrack], noun: &str) {
    for (i, track) in tracks.iter().take(MAX_TRACK_ROWS).enumerate() {
        let check = if track.selected { "✓ " } else { "" };
        rows.push(InspectorRow::row(
            format!("{check}{noun} {}", i + 1),
            track_value(track),
        ));
    }
    if tracks.len() > MAX_TRACK_ROWS {
        rows.push(InspectorRow::row(
            "…",
            format!("et {} autres", tracks.len() - MAX_TRACK_ROWS),
        ));
    }
}

/// Compose toutes les lignes du panneau, sections Fichier /
/// Vidéo / Audio / Sous-titres / Chapitres. Une section
/// sans piste le dit (« Aucune piste vidéo ») plutôt que de
/// disparaître : l'absence est une information, surtout
/// pour un MP3 ou un film sans sous-titres.
pub fn inspector_rows(snap: &InspectorSnapshot) -> Vec<InspectorRow> {
    let mut rows = Vec::new();

    rows.push(InspectorRow::header("Fichier"));
    rows.push(InspectorRow::row(
        "Nom",
        clean(&snap.file_name).unwrap_or_else(|| MISSING.into()),
    ));
    // Chemin seulement s'il apporte plus que le nom (fichier
    // local) ; un flux n'a que son adresse, déjà en nom.
    if let (Some(path), Some(name)) = (clean(&snap.path), clean(&snap.file_name)) {
        if path != name {
            rows.push(InspectorRow::row("Chemin", path));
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
        rows.push(InspectorRow::row("Taille", fmt_bytes(size)));
    }
    rows.push(InspectorRow::row("Durée", fmt_duration(snap.duration_s)));
    let position = match (
        snap.position_s.filter(|v| v.is_finite() && *v >= 0.0),
        snap.duration_s.filter(|v| v.is_finite() && *v > 0.0),
    ) {
        (Some(pos), Some(dur)) => format!(
            "{} / {} ({} %)",
            crate::fmt_time(pos.min(dur)),
            crate::fmt_time(dur),
            fr_number((pos / dur * 100.0).clamp(0.0, 100.0), 0)
        ),
        (Some(pos), None) => crate::fmt_time(pos),
        _ => MISSING.into(),
    };
    rows.push(InspectorRow::row("Position", position));
    rows.push(InspectorRow::row(
        "État",
        if snap.paused { "En pause" } else { "En lecture" },
    ));
    if let Some(speed) = snap.speed.filter(|v| v.is_finite() && *v > 0.0 && (*v - 1.0).abs() > 0.001) {
        rows.push(InspectorRow::row("Vitesse", format!("{}×", fr_number(speed, 2))));
    }

    let videos: Vec<&InspectorTrack> =
        snap.tracks.iter().filter(|t| t.kind == "video").collect();
    let audios: Vec<&InspectorTrack> =
        snap.tracks.iter().filter(|t| t.kind == "audio").collect();
    let subs: Vec<&InspectorTrack> =
        snap.tracks.iter().filter(|t| t.kind == "sub").collect();

    rows.push(InspectorRow::header("Vidéo"));
    if videos.is_empty() && snap.video_codec.is_none() {
        rows.push(InspectorRow::row("Piste", "Aucune piste vidéo"));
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
            "Résolution",
            match (&source, &display) {
                (Some(s), Some(d)) if s != d => format!("{s} (affichée {d})"),
                (Some(s), _) => s.clone(),
                (None, Some(d)) => d.clone(),
                _ => MISSING.into(),
            },
        ));
        if let Some(fps) = fmt_fps(snap.fps) {
            rows.push(InspectorRow::row(
                if snap.fps_estimated { "Cadence estimée" } else { "Cadence" },
                fps,
            ));
        }
        if let Some(bitrate) = fmt_bitrate(snap.video_bitrate_bps) {
            rows.push(InspectorRow::row("Débit", bitrate));
        }
        if let Some(pixel) = clean(&snap.pixel_format) {
            rows.push(InspectorRow::row("Format de pixel", pixel));
        }
        if let Some(hwdec) = clean(&snap.hwdec_current) {
            rows.push(InspectorRow::row(
                "Décodage",
                if hwdec == "no" {
                    "Logiciel".to_string()
                } else {
                    format!("Matériel ({hwdec})")
                },
            ));
        }
        track_rows(&mut rows, &videos, "Piste");
    }

    rows.push(InspectorRow::header("Audio"));
    if audios.is_empty() && snap.audio_codec.is_none() {
        rows.push(InspectorRow::row("Piste", "Aucune piste audio"));
    } else {
        rows.push(InspectorRow::row(
            "Codec",
            clean(&snap.audio_codec)
                .or_else(|| audios.iter().find(|t| t.selected).and_then(|t| clean(&t.codec)))
                .unwrap_or_else(|| MISSING.into()),
        ));
        let channels = fmt_channels(snap.audio_channels);
        let layout = clean(&snap.audio_channel_layout);
        if channels.is_some() || layout.is_some() {
            rows.push(InspectorRow::row(
                "Canaux",
                match (channels, layout) {
                    (Some(c), Some(l)) if !c.contains(&l) => format!("{c} · {l}"),
                    (Some(c), _) => c,
                    (None, Some(l)) => l,
                    _ => unreachable!(),
                },
            ));
        }
        if let Some(rate) = fmt_sample_rate(snap.audio_sample_rate) {
            rows.push(InspectorRow::row("Échantillonnage", rate));
        }
        if let Some(bitrate) = fmt_bitrate(snap.audio_bitrate_bps) {
            rows.push(InspectorRow::row("Débit", bitrate));
        }
        if let Some(format) = clean(&snap.audio_format) {
            rows.push(InspectorRow::row("Format", format));
        }
        track_rows(&mut rows, &audios, "Piste");
    }

    rows.push(InspectorRow::header("Sous-titres"));
    if subs.is_empty() {
        rows.push(InspectorRow::row("Piste", "Aucun sous-titre"));
    } else {
        track_rows(&mut rows, &subs, "Piste");
    }

    rows.push(InspectorRow::header("Chapitres"));
    if snap.chapters.is_empty() {
        rows.push(InspectorRow::row("Chapitre", "Aucun chapitre"));
    } else {
        for (i, (title, at)) in snap.chapters.iter().take(MAX_CHAPTER_ROWS).enumerate() {
            let check = if snap.current_chapter == Some(i) { "✓ " } else { "" };
            let label = if at.is_finite() && *at >= 0.0 {
                format!("{check}{}", crate::fmt_time(*at))
            } else {
                format!("{check}Chapitre {}", i + 1)
            };
            rows.push(InspectorRow::row(
                label,
                clean_menu_label(title)
                    .unwrap_or_else(|| format!("Chapitre {}", i + 1)),
            ));
        }
        if snap.chapters.len() > MAX_CHAPTER_ROWS {
            rows.push(InspectorRow::row(
                "…",
                format!("et {} autres", snap.chapters.len() - MAX_CHAPTER_ROWS),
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
                    format!("✓ Chapitre {}", current + 1)
                };
                rows.push(InspectorRow::row(
                    label,
                    clean_menu_label(title)
                        .unwrap_or_else(|| format!("Chapitre {}", current + 1)),
                ));
            }
        }
    }

    rows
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
}
