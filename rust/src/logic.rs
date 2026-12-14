//! Logique pure de Pandia : aucun accès fenêtre, disque ou libmpv.
//!
//! Tout ce qui peut être décidé sans l'interface vit ici, pour être
//! testé vite (`cargo test`) sans Windows ni DLL. L'interface Slint et
//! `mpv.rs` ne font qu'appliquer ces décisions.

use std::path::{Path, PathBuf};

/// Extensions proposées dans le dialogue « Ouvrir une vidéo ».
pub const VIDEO_EXTENSIONS: &[&str] =
    &["mkv", "mp4", "avi", "mov", "webm", "m4v", "ts", "wmv"];

/// Réglages libmpv : décodage matériel prudent, pas d'interface mpv
/// par-dessus la nôtre, aucun accès réseau, caches bornés.
///
/// Itération 2 (RAM mesurée chez Redouane : Rust 246 Mo contre
/// Python 228 Mo en lecture MKV 1080p) : cache avant 64 -> 32 MiB,
/// cache arrière 16 -> 8 MiB, soit au plus 40 MiB de cache demuxer
/// au lieu de 80. 32 MiB avant reste très large pour un flux 1080p
/// local (plusieurs secondes d'avance), la fluidité ne doit pas en
/// souffrir ; `demuxer-readahead-secs=5` borne aussi l'avance en
/// secondes pour les fichiers à très haut débit. Objectif : repasser
/// sous les 228 Mo de la version Python, à remesurer chez Redouane.
pub const MPV_OPTIONS: &[(&str, &str)] = &[
    ("vo", "libmpv"),
    ("hwdec", "auto-safe"),
    ("osc", "no"),
    ("input-default-bindings", "no"),
    ("demuxer-max-bytes", "32MiB"),
    ("demuxer-max-back-bytes", "8MiB"),
    ("demuxer-readahead-secs", "5"),
    ("ytdl", "no"),
];

/// Formate une durée en secondes : `m:ss`, ou `h:mm:ss` au-delà d'une heure.
/// Valeurs négatives, NaN ou infinies donnent `0:00` (jamais d'affichage cassé).
pub fn format_time(seconds: f64) -> String {
    if !seconds.is_finite() || seconds <= 0.0 {
        return "0:00".to_string();
    }
    let total = seconds.floor() as u64;
    let (h, m, s) = (total / 3600, (total % 3600) / 60, total % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// Temps restant affiché à droite de la barre, en négatif comme
/// MacLC : `-8:25`, `-1:14:00`. Durée inconnue ou position absurde :
/// jamais d'affichage cassé, on borne avant de soustraire.
pub fn format_remaining(position: f64, duration: f64) -> String {
    if !duration.is_finite() || duration <= 0.0 {
        return "-0:00".to_string();
    }
    format!("-{}", format_time(duration - clamp_seek(position, duration)))
}

/// Volume toujours entre 0 et 100. NaN retombe sur 100 (volume par défaut).
pub fn clamp_volume(volume: f64) -> f64 {
    if volume.is_nan() {
        100.0
    } else {
        volume.clamp(0.0, 100.0)
    }
}

/// Position toujours entre 0 et la durée. Durée inconnue (0, négative,
/// NaN) : on ne peut aller nulle part, donc 0.
pub fn clamp_seek(position: f64, duration: f64) -> f64 {
    if !position.is_finite() || !duration.is_finite() || duration <= 0.0 {
        return 0.0;
    }
    position.clamp(0.0, duration)
}

/// Cible d'un saut relatif (-10 s / +10 s), bornée au début et à la fin.
pub fn seek_relative_target(position: f64, delta: f64, duration: f64) -> f64 {
    if !delta.is_finite() {
        return clamp_seek(position, duration);
    }
    clamp_seek(position + delta, duration)
}

/// Avancement pour la barre de progression : entre 0.0 et 1.0.
pub fn progress_ratio(position: f64, duration: f64) -> f64 {
    if !duration.is_finite() || duration <= 0.0 {
        return 0.0;
    }
    clamp_seek(position, duration) / duration
}

/// Clic sur la barre de progression (ratio 0..1) -> position en secondes.
pub fn seek_from_ratio(ratio: f64, duration: f64) -> f64 {
    if !ratio.is_finite() {
        return 0.0;
    }
    clamp_seek(ratio.clamp(0.0, 1.0) * duration, duration)
}

/// Clic sur la mini-barre de volume (ratio 0..1) -> volume 0..100.
pub fn volume_from_ratio(ratio: f64) -> f64 {
    if !ratio.is_finite() {
        return clamp_volume(f64::NAN);
    }
    clamp_volume(ratio.clamp(0.0, 1.0) * 100.0)
}

/// Nettoie une position/durée lue depuis mpv avant affichage.
pub fn sanitize_seconds(value: f64) -> f64 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        0.0
    }
}

/// Le fichier a-t-il une extension vidéo connue ? (casse ignorée)
pub fn is_supported_video(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| VIDEO_EXTENSIONS.iter().any(|v| v.eq_ignore_ascii_case(e)))
        .unwrap_or(false)
}

/// Premier argument en ligne de commande = vidéo à ouvrir, s'il existe.
/// (`args[0]` est le nom du programme, comme avant.)
pub fn video_arg(args: &[String]) -> Option<String> {
    args.get(1).filter(|a| !a.is_empty()).cloned()
}

/// Où chercher `libmpv-2.dll`, dans l'ordre : à côté de l'exécutable,
/// dossier courant, deux niveaux au-dessus de l'exécutable (cas
/// `target/release/` en développement), puis `assets/`.
pub fn dll_candidates(exe_dir: Option<&Path>) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(dir) = exe_dir {
        candidates.push(dir.join("libmpv-2.dll"));
    }
    candidates.push(PathBuf::from("libmpv-2.dll"));
    if let Some(dir) = exe_dir {
        candidates.push(dir.join("../../libmpv-2.dll"));
    }
    candidates.push(PathBuf::from("assets/libmpv-2.dll"));
    candidates
}

/// Commandes mpv construites à un seul endroit, testables sans mpv.
pub fn load_command(path: &str) -> Vec<String> {
    vec!["loadfile".to_string(), path.to_string()]
}

pub fn seek_absolute_command(position: f64, duration: f64) -> Vec<String> {
    vec![
        "seek".to_string(),
        clamp_seek(position, duration).to_string(),
        "absolute".to_string(),
    ]
}

pub fn seek_relative_command(delta: f64) -> Vec<String> {
    let delta = if delta.is_finite() { delta } else { 0.0 };
    vec!["seek".to_string(), delta.to_string(), "relative".to_string()]
}

pub fn stop_command() -> Vec<String> {
    vec!["stop".to_string()]
}

/// État de lecture, miroir pur des propriétés Slint `playing`/`paused`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackState {
    Home,
    Playing,
    Paused,
}

impl PlaybackState {
    pub fn open() -> Self {
        PlaybackState::Playing
    }

    pub fn toggle_pause(self) -> Self {
        match self {
            PlaybackState::Playing => PlaybackState::Paused,
            PlaybackState::Paused => PlaybackState::Playing,
            PlaybackState::Home => PlaybackState::Home,
        }
    }

    pub fn back_home(self) -> Self {
        PlaybackState::Home
    }

    pub fn is_playing(self) -> bool {
        self != PlaybackState::Home
    }

    pub fn is_paused(self) -> bool {
        self != PlaybackState::Playing
    }
}

/// Géométrie des poignées rondes (barre du film et volume).
///
/// La poignée a un rayon : son centre ne va jamais plus près que ce
/// rayon des extrémités, pour rester entièrement visible. Position
/// du pointeur et centre de la poignée se correspondent exactement :
/// `thumb_center_x(ratio_from_pointer(x)) == x` dans la zone utile.
pub fn ratio_from_pointer(x: f64, width: f64, thumb_radius: f64) -> f64 {
    let usable = width - 2.0 * thumb_radius;
    if !x.is_finite() || usable <= 0.0 {
        return 0.0;
    }
    ((x - thumb_radius) / usable).clamp(0.0, 1.0)
}

pub fn thumb_center_x(ratio: f64, width: f64, thumb_radius: f64) -> f64 {
    let usable = (width - 2.0 * thumb_radius).max(0.0);
    let ratio = if ratio.is_finite() { ratio.clamp(0.0, 1.0) } else { 0.0 };
    thumb_radius + ratio * usable
}

/// Largeur de la partie blanche « déjà lue » de la barre. Elle part
/// du centre de la poignée au repos (x = rayon) et doit s'arrêter
/// exactement au centre de la poignée : rayon + fill_width == centre.
/// (Bug vu en vidéo : le remplissage dépassait la poignée.)
pub fn fill_width(ratio: f64, width: f64, thumb_radius: f64) -> f64 {
    thumb_center_x(ratio, width, thumb_radius) - thumb_radius
}

/// Temps exact affiché pendant le glissement de la poignée du film.
pub fn drag_time_label(ratio: f64, duration: f64) -> String {
    format_time(seek_from_ratio(ratio, duration))
}

/// Pourcentage exact affiché pendant le réglage du volume.
pub fn volume_percent_label(volume: f64) -> String {
    format!("{} %", clamp_volume(volume).round() as i64)
}

/// Vitesses proposées dans le menu, comme la version Python validée.
pub const SPEEDS: &[f64] = &[0.5, 0.75, 1.0, 1.25, 1.5, 2.0];

pub fn speed_label(speed: f64) -> String {
    if speed == 1.0 {
        "Normale (1×)".to_string()
    } else {
        format!("{}×", format!("{speed}").replace('.', ","))
    }
}

pub fn speed_at(index: i32) -> f64 {
    SPEEDS[index.clamp(0, SPEEDS.len() as i32 - 1) as usize]
}

pub fn speed_command(speed: f64) -> Vec<String> {
    let speed = if speed.is_finite() && speed > 0.0 { speed } else { 1.0 };
    vec!["set".to_string(), "speed".to_string(), speed.to_string()]
}

/// Une piste audio ou sous-titres lue depuis libmpv (`track-list`).
#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub id: i64,
    pub kind: TrackKind,
    pub lang: Option<String>,
    pub title: Option<String>,
    pub codec: Option<String>,
    pub channels: Option<i64>,
    pub selected: bool,
    pub forced: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackKind {
    Audio,
    Subtitle,
    Other,
}

impl TrackKind {
    pub fn from_mpv(kind: &str) -> Self {
        match kind {
            "audio" => TrackKind::Audio,
            "sub" => TrackKind::Subtitle,
            _ => TrackKind::Other,
        }
    }
}

/// Nom de langue en français depuis un code (`fr`, `fra`, `eng`…)
/// ou, à défaut, depuis les mots du titre de la piste (VFF, English…).
pub fn language_name(lang: Option<&str>, title: Option<&str>) -> Option<&'static str> {
    if let Some(code) = lang {
        let code = code.trim().to_ascii_lowercase();
        let name = match code.as_str() {
            "fr" | "fra" | "fre" => Some("Français"),
            "en" | "eng" => Some("Anglais"),
            "ar" | "ara" => Some("Arabe"),
            "es" | "spa" => Some("Espagnol"),
            "de" | "deu" | "ger" => Some("Allemand"),
            "it" | "ita" => Some("Italien"),
            "pt" | "por" => Some("Portugais"),
            "nl" | "nld" | "dut" => Some("Néerlandais"),
            "ja" | "jpn" => Some("Japonais"),
            "ko" | "kor" => Some("Coréen"),
            "zh" | "zho" | "chi" => Some("Chinois"),
            "ru" | "rus" => Some("Russe"),
            "tr" | "tur" => Some("Turc"),
            "pl" | "pol" => Some("Polonais"),
            _ => None,
        };
        if name.is_some() {
            return name;
        }
    }
    let title = title?.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| title.contains(w));
    if has(&["vff", "vfq", "french", "francais", "français", " vf"]) {
        Some("Français")
    } else if has(&["english", " eng"]) {
        Some("Anglais")
    } else if has(&["arabic", "arabe"]) {
        Some("Arabe")
    } else {
        None
    }
}

fn codec_label(codec: Option<&str>, channels: Option<i64>) -> Option<String> {
    let codec = codec?.trim().to_ascii_lowercase();
    let name = match codec.as_str() {
        "eac3" | "ac3" => "Dolby Digital",
        "truehd" => "Dolby TrueHD",
        "dts" => "DTS",
        "aac" => "AAC",
        "opus" => "Opus",
        "flac" => "FLAC",
        "mp3" => "MP3",
        "" => return None,
        other => return Some(other.to_ascii_uppercase()),
    };
    let suffix = match channels {
        Some(6) => " 5.1",
        Some(8) => " 7.1",
        _ => "",
    };
    Some(format!("{name}{suffix}"))
}

/// Libellé simplifié, langue d'abord — jamais « Full SRT » :
/// audio « Français · Dolby Digital 5.1 »,
/// sous-titres « Français · Forcé / Complet / SDH ».
pub fn track_label(track: &Track) -> String {
    let lang = language_name(track.lang.as_deref(), track.title.as_deref())
        .unwrap_or("Langue inconnue");
    match track.kind {
        TrackKind::Audio => match codec_label(track.codec.as_deref(), track.channels) {
            Some(codec) => format!("{lang} · {codec}"),
            None => lang.to_string(),
        },
        TrackKind::Subtitle => {
            let title = track.title.as_deref().unwrap_or("").to_ascii_lowercase();
            let kind = if track.forced || title.contains("forced") || title.contains("forcé") {
                "Forcé"
            } else if title.contains("sdh") {
                "SDH"
            } else if title.contains("comment") {
                "Commentaires"
            } else {
                "Complet"
            };
            format!("{lang} · {kind}")
        }
        TrackKind::Other => lang.to_string(),
    }
}

/// Commande de choix de piste. `None` = désactiver (sous-titres).
pub fn track_command(kind: TrackKind, id: Option<i64>) -> Vec<String> {
    let property = match kind {
        TrackKind::Audio => "aid",
        _ => "sid",
    };
    let value = id.map(|i| i.to_string()).unwrap_or_else(|| "no".to_string());
    vec!["set".to_string(), property.to_string(), value]
}

/// Auto-masquage de la pilule : seulement en lecture active, après
/// le délai d'inactivité, jamais en pause, menu ouvert, souris sur
/// la pilule ou pendant un glissement de poignée.
pub const PILL_HIDE_AFTER_MS: u64 = 2500;

pub fn should_hide_pill(
    idle_ms: u64,
    playing: bool,
    paused: bool,
    menu_open: bool,
    pointer_on_pill: bool,
    dragging: bool,
) -> bool {
    playing
        && !paused
        && !menu_open
        && !pointer_on_pill
        && !dragging
        && idle_ms >= PILL_HIDE_AFTER_MS
}

/// Raccourcis clavier, décidés ici, appliqués par l'interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyAction {
    TogglePause,
    SeekBack5,
    SeekForward5,
    ToggleMute,
    ToggleFullscreen,
    ExitFullscreenOrMenu,
}

pub fn key_action(key: &str, playing: bool) -> Option<KeyAction> {
    if !playing {
        return None;
    }
    match key {
        "space" => Some(KeyAction::TogglePause),
        "left" => Some(KeyAction::SeekBack5),
        "right" => Some(KeyAction::SeekForward5),
        "m" | "M" => Some(KeyAction::ToggleMute),
        "f" | "F" => Some(KeyAction::ToggleFullscreen),
        "escape" => Some(KeyAction::ExitFullscreenOrMenu),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_time_cas_normaux() {
        assert_eq!(format_time(0.0), "0:00");
        assert_eq!(format_time(9.0), "0:09");
        assert_eq!(format_time(65.0), "1:05");
        assert_eq!(format_time(600.0), "10:00");
        assert_eq!(format_time(3661.0), "1:01:01");
        assert_eq!(format_time(41.0 * 60.0 + 25.0), "41:25");
    }

    #[test]
    fn format_time_cas_limites() {
        assert_eq!(format_time(59.9), "0:59"); // tronqué, pas arrondi
        assert_eq!(format_time(-5.0), "0:00");
        assert_eq!(format_time(f64::NAN), "0:00");
        assert_eq!(format_time(f64::INFINITY), "0:00");
    }

    #[test]
    fn volume_borne() {
        assert_eq!(clamp_volume(50.0), 50.0);
        assert_eq!(clamp_volume(-10.0), 0.0);
        assert_eq!(clamp_volume(150.0), 100.0);
        assert_eq!(clamp_volume(f64::NAN), 100.0);
        assert_eq!(volume_from_ratio(0.5), 50.0);
        assert_eq!(volume_from_ratio(2.0), 100.0);
        assert_eq!(volume_from_ratio(-1.0), 0.0);
    }

    #[test]
    fn seek_borne_a_la_duree() {
        assert_eq!(clamp_seek(30.0, 100.0), 30.0);
        assert_eq!(clamp_seek(-5.0, 100.0), 0.0);
        assert_eq!(clamp_seek(500.0, 100.0), 100.0);
        assert_eq!(clamp_seek(30.0, 0.0), 0.0); // durée inconnue
        assert_eq!(clamp_seek(f64::NAN, 100.0), 0.0);
    }

    #[test]
    fn seek_relatif_ne_depasse_pas_les_bords() {
        assert_eq!(seek_relative_target(50.0, 10.0, 100.0), 60.0);
        assert_eq!(seek_relative_target(95.0, 10.0, 100.0), 100.0);
        assert_eq!(seek_relative_target(5.0, -10.0, 100.0), 0.0);
        assert_eq!(seek_relative_target(50.0, f64::NAN, 100.0), 50.0);
    }

    #[test]
    fn progression_et_clics() {
        assert_eq!(progress_ratio(25.0, 100.0), 0.25);
        assert_eq!(progress_ratio(200.0, 100.0), 1.0);
        assert_eq!(progress_ratio(10.0, 0.0), 0.0);
        assert_eq!(seek_from_ratio(0.5, 100.0), 50.0);
        assert_eq!(seek_from_ratio(1.5, 100.0), 100.0);
        assert_eq!(seek_from_ratio(-0.5, 100.0), 0.0);
    }

    #[test]
    fn secondes_nettoyees() {
        assert_eq!(sanitize_seconds(12.5), 12.5);
        assert_eq!(sanitize_seconds(-1.0), 0.0);
        assert_eq!(sanitize_seconds(f64::NAN), 0.0);
    }

    #[test]
    fn extensions_video() {
        assert!(is_supported_video(Path::new("film.mkv")));
        assert!(is_supported_video(Path::new("FILM.MP4")));
        assert!(is_supported_video(Path::new("D:/videos/film.webm")));
        assert!(!is_supported_video(Path::new("notes.txt")));
        assert!(!is_supported_video(Path::new("sans-extension")));
    }

    #[test]
    fn argument_video() {
        let args = vec!["pandia".to_string(), "film.mkv".to_string()];
        assert_eq!(video_arg(&args).as_deref(), Some("film.mkv"));
        assert_eq!(video_arg(&args[..1]), None);
        assert_eq!(video_arg(&[]), None);
        assert_eq!(video_arg(&["pandia".into(), "".into()]), None);
    }

    #[test]
    fn chemins_dll_dans_l_ordre() {
        let dir = Path::new("D:/dev/pandia-rust-prototype/target/release");
        let c = dll_candidates(Some(dir));
        assert_eq!(c[0], dir.join("libmpv-2.dll"));
        assert_eq!(c[1], PathBuf::from("libmpv-2.dll"));
        assert_eq!(c[2], dir.join("../../libmpv-2.dll"));
        assert_eq!(c[3], PathBuf::from("assets/libmpv-2.dll"));
        // Sans exécutable connu : dossier courant puis assets/.
        assert_eq!(dll_candidates(None).len(), 2);
    }

    #[test]
    fn commandes_mpv() {
        assert_eq!(load_command("film.mkv"), ["loadfile", "film.mkv"]);
        assert_eq!(seek_absolute_command(30.0, 100.0), ["seek", "30", "absolute"]);
        assert_eq!(seek_absolute_command(999.0, 100.0), ["seek", "100", "absolute"]);
        assert_eq!(seek_relative_command(-10.0), ["seek", "-10", "relative"]);
        assert_eq!(seek_relative_command(f64::NAN), ["seek", "0", "relative"]);
        assert_eq!(stop_command(), ["stop"]);
    }

    #[test]
    fn options_mpv_legeres() {
        let get = |name: &str| MPV_OPTIONS.iter().find(|(n, _)| *n == name).map(|(_, v)| *v);
        assert_eq!(get("hwdec"), Some("auto-safe"));
        assert_eq!(get("osc"), Some("no"));
        assert_eq!(get("ytdl"), Some("no"));
        assert!(get("demuxer-max-bytes").is_some());
    }

    #[test]
    fn etats_de_lecture() {
        let home = PlaybackState::Home;
        assert!(!home.is_playing() && home.is_paused());
        assert_eq!(home.toggle_pause(), PlaybackState::Home); // rien à mettre en pause
        let playing = PlaybackState::open();
        assert!(playing.is_playing() && !playing.is_paused());
        let paused = playing.toggle_pause();
        assert_eq!(paused, PlaybackState::Paused);
        assert!(paused.is_playing() && paused.is_paused());
        assert_eq!(paused.toggle_pause(), PlaybackState::Playing);
        assert_eq!(paused.back_home(), PlaybackState::Home);
    }

    #[test]
    fn poignee_position_valeur_exactes() {
        // Barre de 200 px, poignée de rayon 8 : centre entre 8 et 192.
        assert_eq!(thumb_center_x(0.0, 200.0, 8.0), 8.0);
        assert_eq!(thumb_center_x(1.0, 200.0, 8.0), 192.0);
        assert_eq!(thumb_center_x(0.5, 200.0, 8.0), 100.0);
        assert_eq!(ratio_from_pointer(8.0, 200.0, 8.0), 0.0);
        assert_eq!(ratio_from_pointer(192.0, 200.0, 8.0), 1.0);
        assert_eq!(ratio_from_pointer(100.0, 200.0, 8.0), 0.5);
        // Hors barre : borné, jamais de valeur absurde.
        assert_eq!(ratio_from_pointer(-50.0, 200.0, 8.0), 0.0);
        assert_eq!(ratio_from_pointer(500.0, 200.0, 8.0), 1.0);
        assert_eq!(ratio_from_pointer(f64::NAN, 200.0, 8.0), 0.0);
        // Aller-retour exact dans la zone utile.
        for x in [8.0, 40.0, 100.0, 191.0] {
            assert_eq!(thumb_center_x(ratio_from_pointer(x, 200.0, 8.0), 200.0, 8.0), x);
        }
    }

    #[test]
    fn temps_restant_en_negatif() {
        // Référence MacLC : écoulé à gauche, restant en négatif à droite.
        assert_eq!(format_remaining(383.0, 888.0), "-8:25");
        assert_eq!(format_remaining(0.0, 6509.0), "-1:48:29");
        assert_eq!(format_remaining(2069.0, 6509.0), "-1:14:00");
        assert_eq!(format_remaining(6509.0, 6509.0), "-0:00");
        // Bornes : jamais de restant négatif-négatif ni d'affichage cassé.
        assert_eq!(format_remaining(99999.0, 6509.0), "-0:00");
        assert_eq!(format_remaining(-5.0, 6509.0), "-1:48:29");
        assert_eq!(format_remaining(10.0, 0.0), "-0:00");
        assert_eq!(format_remaining(f64::NAN, 6509.0), "-1:48:29");
        assert_eq!(format_remaining(10.0, f64::NAN), "-0:00");
    }

    #[test]
    fn remplissage_arrete_au_centre_de_la_poignee() {
        // Barre de 200 px, rayon 8 : le blanc part de x=8 et finit
        // exactement au centre de la poignée, à tout ratio.
        for ratio in [0.0, 0.25, 0.5, 0.9, 1.0] {
            assert_eq!(8.0 + fill_width(ratio, 200.0, 8.0), thumb_center_x(ratio, 200.0, 8.0));
        }
        assert_eq!(fill_width(0.0, 200.0, 8.0), 0.0);
        assert_eq!(fill_width(1.0, 200.0, 8.0), 184.0);
        assert_eq!(fill_width(f64::NAN, 200.0, 8.0), 0.0);
        assert_eq!(fill_width(2.0, 200.0, 8.0), 184.0);
    }

    #[test]
    fn etiquettes_glissement() {
        assert_eq!(drag_time_label(0.0, 6509.0), "0:00");
        assert_eq!(drag_time_label(0.5, 6509.0), "54:14");
        assert_eq!(drag_time_label(1.0, 6509.0), "1:48:29");
        assert_eq!(volume_percent_label(0.0), "0 %");
        assert_eq!(volume_percent_label(42.4), "42 %");
        assert_eq!(volume_percent_label(100.0), "100 %");
        assert_eq!(volume_percent_label(140.0), "100 %");
    }

    #[test]
    fn vitesses_menu() {
        assert_eq!(SPEEDS, [0.5, 0.75, 1.0, 1.25, 1.5, 2.0]);
        assert_eq!(speed_label(1.0), "Normale (1×)");
        assert_eq!(speed_label(1.5), "1,5×");
        assert_eq!(speed_label(0.75), "0,75×");
        assert_eq!(speed_at(2), 1.0);
        assert_eq!(speed_at(-3), 0.5);
        assert_eq!(speed_at(99), 2.0);
        assert_eq!(speed_command(1.5), ["set", "speed", "1.5"]);
        assert_eq!(speed_command(f64::NAN), ["set", "speed", "1"]);
    }

    fn track(kind: TrackKind, lang: Option<&str>, title: Option<&str>) -> Track {
        Track {
            id: 1,
            kind,
            lang: lang.map(str::to_string),
            title: title.map(str::to_string),
            codec: None,
            channels: None,
            selected: false,
            forced: false,
        }
    }

    #[test]
    fn libelles_pistes_par_langue() {
        // Le cas réel de Redouane : titres techniques, langue en métadonnée.
        let mut audio = track(TrackKind::Audio, Some("fra"), Some("Dolby Digital 5.1 VFF"));
        audio.codec = Some("eac3".into());
        audio.channels = Some(6);
        assert_eq!(track_label(&audio), "Français · Dolby Digital 5.1");
        let mut audio_en = track(TrackKind::Audio, Some("eng"), Some("Dolby Digital 5.1 ENG"));
        audio_en.codec = Some("eac3".into());
        audio_en.channels = Some(6);
        assert_eq!(track_label(&audio_en), "Anglais · Dolby Digital 5.1");

        let forced = track(TrackKind::Subtitle, Some("fr"), Some("Forced SRT"));
        assert_eq!(track_label(&forced), "Français · Forcé");
        let full = track(TrackKind::Subtitle, Some("fr"), Some("Full ASS"));
        assert_eq!(track_label(&full), "Français · Complet");
        let sdh = track(TrackKind::Subtitle, Some("ar"), Some("SDH ASS"));
        assert_eq!(track_label(&sdh), "Arabe · SDH");
        // Sans métadonnée de langue : on lit le titre, sinon honnête.
        let vff = track(TrackKind::Subtitle, None, Some("VFF Full"));
        assert_eq!(track_label(&vff), "Français · Complet");
        let unknown = track(TrackKind::Subtitle, None, Some("Full SRT"));
        assert_eq!(track_label(&unknown), "Langue inconnue · Complet");
    }

    #[test]
    fn commandes_pistes() {
        assert_eq!(track_command(TrackKind::Audio, Some(2)), ["set", "aid", "2"]);
        assert_eq!(track_command(TrackKind::Subtitle, Some(3)), ["set", "sid", "3"]);
        assert_eq!(track_command(TrackKind::Subtitle, None), ["set", "sid", "no"]);
    }

    #[test]
    fn auto_masquage_pilule() {
        assert!(should_hide_pill(2500, true, false, false, false, false));
        assert!(!should_hide_pill(2499, true, false, false, false, false));
        assert!(!should_hide_pill(9999, true, true, false, false, false)); // pause
        assert!(!should_hide_pill(9999, true, false, true, false, false)); // menu
        assert!(!should_hide_pill(9999, true, false, false, true, false)); // souris dessus
        assert!(!should_hide_pill(9999, true, false, false, false, true)); // glissement
        assert!(!should_hide_pill(9999, false, false, false, false, false)); // accueil
    }

    #[test]
    fn raccourcis_clavier() {
        assert_eq!(key_action("space", true), Some(KeyAction::TogglePause));
        assert_eq!(key_action("left", true), Some(KeyAction::SeekBack5));
        assert_eq!(key_action("right", true), Some(KeyAction::SeekForward5));
        assert_eq!(key_action("m", true), Some(KeyAction::ToggleMute));
        assert_eq!(key_action("F", true), Some(KeyAction::ToggleFullscreen));
        assert_eq!(key_action("escape", true), Some(KeyAction::ExitFullscreenOrMenu));
        assert_eq!(key_action("space", false), None); // accueil : rien
        assert_eq!(key_action("x", true), None);
    }

    #[test]
    fn caches_ram_bornes() {
        let get = |name: &str| MPV_OPTIONS.iter().find(|(n, _)| *n == name).map(|(_, v)| *v);
        assert_eq!(get("demuxer-max-bytes"), Some("32MiB"));
        assert_eq!(get("demuxer-max-back-bytes"), Some("8MiB"));
        assert_eq!(get("demuxer-readahead-secs"), Some("5"));
    }
}
