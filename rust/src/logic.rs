//! Logique pure de Pandia : aucun accès fenêtre, disque ou libmpv.
//!
//! Tout ce qui peut être décidé sans l'interface vit ici, pour être
//! testé vite (`cargo test`) sans Windows ni DLL. L'interface Slint et
//! `mpv.rs` ne font qu'appliquer ces décisions.

use std::path::{Path, PathBuf};

/// Extensions proposées dans le dialogue d'ouverture.
pub const VIDEO_EXTENSIONS: &[&str] =
    &["mkv", "mp4", "avi", "mov", "webm", "m4v", "ts", "wmv"];

/// Formats audio courants lus par libmpv, mode Musique 0.6.0.
/// Liste fermée volontairement : un fichier inconnu est refusé
/// proprement au lieu d'être confié au hasard au moteur.
pub const AUDIO_EXTENSIONS: &[&str] = &[
    "mp3", "flac", "m4a", "aac", "ogg", "opus", "wav", "wma", "aiff",
    "aif", "alac", "mka", "ape",
];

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
    // Pandia apparie lui-même les sous-titres externes (local,
    // borné) : mpv ne doit pas les charger en double.
    ("sub-auto", "no"),
    // Musique : libmpv ne dessine jamais la pochette intégrée en
    // fond plein écran. Pandia l'extrait (ou prend la locale) et
    // l'affiche une seule fois dans la composition Musique.
    ("audio-display", "no"),
];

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

/// Pas de volume (flèches haut/bas, menu) : borné 0..100.
pub fn volume_step(current: f64, delta: f64) -> f64 {
    if !delta.is_finite() {
        return clamp_volume(current);
    }
    clamp_volume(clamp_volume(current) + delta)
}

/// Molette sur la vidéo ou la pilule : delta-y positif = molette
/// vers le haut = volume +. Un cran Windows vaut environ 100 px
/// côté Slint, soit +5 ; contribution bornée à ±10 par événement
/// pour les pavés tactiles qui envoient de gros deltas.
pub fn volume_from_wheel(current: f64, delta_y_px: f64) -> f64 {
    if !delta_y_px.is_finite() {
        return clamp_volume(current);
    }
    volume_step(current, (delta_y_px / 20.0).clamp(-10.0, 10.0))
}

/// État volume complet, décidé ici une seule fois pour le slider,
/// la molette, les flèches, le menu et le bouton muet : volume
/// affiché, son coupé ou non, et volume à restaurer au démute.
/// `previous` vaut 0 quand il n'y a rien à restaurer (slider mis
/// explicitement à 0 : le bouton muet ne doit pas ressusciter un
/// ancien volume par surprise).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VolumeState {
    pub volume: f64,
    pub muted: bool,
    pub previous: f64,
}

/// Applique un volume cible. `explicit` = slider glissé à une
/// position choisie : il fait foi (démute si > 0 et changé, et
/// met `previous` à la valeur choisie, 0 compris). Sinon
/// (molette, flèches, menu) : monter démute, baisser pendant le
/// mute garde le son coupé sans écraser le volume à restaurer.
pub fn volume_apply(state: VolumeState, target: f64, explicit: bool) -> VolumeState {
    let volume = clamp_volume(target);
    if explicit {
        // Annulation du glissement : le slider renvoie le volume
        // courant, rien ne doit changer (surtout pas `previous`).
        if (volume - clamp_volume(state.volume)).abs() <= f64::EPSILON {
            return VolumeState {
                volume,
                muted: state.muted,
                previous: clamp_volume(state.previous),
            };
        }
        VolumeState {
            volume,
            muted: state.muted && volume == 0.0,
            previous: volume,
        }
    } else {
        let raise = volume > clamp_volume(state.volume);
        let muted = state.muted && !raise;
        VolumeState {
            volume,
            muted,
            previous: if volume > 0.0 && !muted {
                volume
            } else {
                clamp_volume(state.previous)
            },
        }
    }
}

/// Bascule muet : couper mémorise le volume courant, rétablir le
/// restaure. Volume à 0 sans mute (molette descendue à fond) :
/// rétablir le précédent s'il existe ; slider explicitement à 0
/// (`previous` = 0) : rien à restaurer, on reste à 0.
pub fn volume_toggle_mute(state: VolumeState) -> VolumeState {
    let volume = clamp_volume(state.volume);
    let previous = clamp_volume(state.previous);
    if state.muted {
        VolumeState { volume: previous, muted: false, previous }
    } else if volume > 0.0 {
        VolumeState { volume, muted: true, previous: volume }
    } else {
        VolumeState { volume: previous, muted: false, previous }
    }
}

/// Libellé éphémère unique du volume, slider et bouton muet.
pub fn volume_label(state: VolumeState) -> String {
    if state.muted || clamp_volume(state.volume) == 0.0 {
        "Son coupé".to_string()
    } else {
        format!("Volume : {} %", clamp_volume(state.volume).round() as i64)
    }
}

/// Nettoie une position/durée lue depuis mpv avant affichage.
pub fn sanitize_seconds(value: f64) -> f64 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        0.0
    }
}

fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| extensions.iter().any(|v| v.eq_ignore_ascii_case(e)))
}

/// Le fichier a-t-il une extension vidéo connue ? (casse ignorée)
pub fn is_supported_video(path: &Path) -> bool {
    has_extension(path, VIDEO_EXTENSIONS)
}

/// Le fichier ouvre-t-il le mode Musique ? (casse ignorée)
pub fn is_supported_audio(path: &Path) -> bool {
    has_extension(path, AUDIO_EXTENSIONS)
}

/// Tout média que Pandia sait ouvrir : vidéo ou musique.
pub fn is_supported_media(path: &Path) -> bool {
    is_supported_video(path) || is_supported_audio(path)
}

/// Titre et sous-titre du mode Musique. Les métadonnées libmpv
/// priment ; à défaut, le nom de fichier reste lisible sans
/// appliquer le nettoyage « film » qui tronquerait un titre de
/// chanson contenant une année ou un mot technique.
pub fn music_labels(
    path: &str,
    title: Option<&str>,
    artist: Option<&str>,
    album: Option<&str>,
) -> (String, String) {
    fn clean<'a>(value: Option<&'a str>) -> Option<&'a str> {
        value.map(str::trim).filter(|value| !value.is_empty())
    }
    let fallback = Path::new(path)
        .file_stem()
        .map(|stem| stem.to_string_lossy().replace('_', " "))
        .filter(|stem| !stem.trim().is_empty())
        .unwrap_or_else(|| "Musique".to_string());
    let title = clean(title).map(str::to_string).unwrap_or(fallback);
    let subtitle = match (clean(artist), clean(album)) {
        (Some(artist), Some(album)) => format!("{artist} · {album}"),
        (Some(artist), None) => artist.to_string(),
        (None, Some(album)) => album.to_string(),
        (None, None) => "Mode Musique".to_string(),
    };
    (title, subtitle)
}

/// Tags techniques / langue qui marquent la fin du vrai titre dans
/// un nom de fichier de film ou de série. Comparés en minuscules,
/// sans ponctuation.
const TITLE_TAGS: &[&str] = &[
    // Langues et versions.
    "multi", "vff", "vfq", "vf", "vo", "vostfr", "vost", "truefrench", "french",
    "english", "subfrench", "fansub", "dual", "ita", "spanish", "german",
    // Résolutions et image.
    "480p", "576p", "720p", "1080p", "1440p", "2160p", "4k", "uhd", "hdr",
    "hdr10", "dv", "dovi", "10bit", "8bit", "60fps", "120fps",
    // Sources.
    "web", "webdl", "webrip", "bluray", "bdrip", "brrip", "dvdrip", "hdtv",
    "hdrip", "cam", "ts", "tc", "remux", "proper", "repack", "extended",
    "theatrical", "uncut", "complete", "limited", "internal", "final",
    // Codecs vidéo et audio.
    "x264", "x265", "h264", "h265", "hevc", "av1", "xvid", "divx", "aac",
    "ac3", "eac3", "dts", "dtshd", "truehd", "atmos", "flac", "mp3", "opus",
    "51", "71", "20",
    // Divers.
    "amzn", "nf", "dsnp", "hmax", "atvp", "pcok", "pmtp", "yts", "yify",
    "rarbg", "galaxyrg", "tgx", "sample", "trailer",
];

fn is_year_token(token: &str) -> bool {
    token.len() == 4
        && token.bytes().all(|b| b.is_ascii_digit())
        && token
            .parse::<u32>()
            .is_ok_and(|year| (1900..=2099).contains(&year))
}

/// `S01E02`, `s1e2`, `S01` : renvoie (« S01 E02 » ou « S01 »).
fn season_episode(token: &str) -> Option<String> {
    // Sans copie majuscule du token : préfixe et séparateur sont
    // reconnus dans les deux casses, le reste doit être numérique.
    let rest = token
        .strip_prefix('S')
        .or_else(|| token.strip_prefix('s'))?;
    let (season, episode) = match rest.split_once(['E', 'e']) {
        Some((season, episode)) => (season, Some(episode)),
        None => (rest, None),
    };
    if season.is_empty()
        || season.len() > 2
        || !season.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let season: u32 = season.parse().ok()?;
    match episode {
        Some(episode) => {
            if episode.is_empty()
                || episode.len() > 3
                || !episode.bytes().all(|b| b.is_ascii_digit())
            {
                return None;
            }
            let episode: u32 = episode.parse().ok()?;
            Some(format!("S{season:02} E{episode:02}"))
        }
        None => Some(format!("S{season:02}")),
    }
}

/// `1x02` : saison × épisode.
fn season_episode_x(token: &str) -> Option<String> {
    let (season, episode) = token.split_once(['x', 'X'])?;
    if season.len() > 2
        || episode.len() > 3
        || season.is_empty()
        || episode.is_empty()
        || !season.bytes().all(|b| b.is_ascii_digit())
        || !episode.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    Some(format!(
        "S{:02} E{:02}",
        season.parse::<u32>().ok()?,
        episode.parse::<u32>().ok()?
    ))
}

/// Titre propre affiché dans la pilule et la bibliothèque :
/// `Clayface.2026.MULTi.VFF.1080p.WEB-DL.x265.mkv` devient
/// « Clayface 2026 », `Ma.Serie.S01E02.VOSTFR.720p.mkv` devient
/// « Ma Serie S01 E02 ». Sans tag reconnu, le nom est simplement
/// déponctué (« Nuit à Paris » reste « Nuit à Paris »).
/// Titre et mention séparés pour l'en-tête et les affiches :
/// (« Clayface », Some(« 2026 »)), série (« Ma Serie », Some(« S01 E02 »)).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitleParts {
    pub title: String,
    pub detail: Option<String>,
}

pub fn clean_title_parts(path: &str) -> TitleParts {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let stem = match name.rsplit_once('.') {
        Some((stem, ext))
            if !stem.is_empty()
                && (VIDEO_EXTENSIONS.iter().any(|v| v.eq_ignore_ascii_case(ext))
                || AUDIO_EXTENSIONS.iter().any(|v| v.eq_ignore_ascii_case(ext))) =>
        {
            stem
        }
        _ => name,
    };
    // Crochets et parenthèses : leur contenu est presque toujours
    // technique ([1080p], [YTS.MX]), sauf une année entre
    // parenthèses, qu'on garde comme token normal.
    let mut spaced = String::with_capacity(stem.len());
    let mut chars = stem.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '[' | '(' => {
                let close = if c == '[' { ']' } else { ')' };
                let inner: String = chars.by_ref().take_while(|&c| c != close).collect();
                if is_year_token(inner.trim()) {
                    spaced.push(' ');
                    spaced.push_str(inner.trim());
                    spaced.push(' ');
                } else {
                    spaced.push(' ');
                }
            }
            '.' | '_' | '+' | '~' => spaced.push(' '),
            _ => spaced.push(c),
        }
    }
    // Une seule passe, sans vecteur de tokens, sans copie de
    // chaque mot gardé et sans minuscules allouées pour les tags
    // (comparaison ASCII insensible à la casse, tags ASCII).
    let mut title = String::with_capacity(stem.len());
    let mut detail: Option<String> = None;
    for (index, token) in spaced.split_whitespace().enumerate() {
        if index > 0 {
            if let Some(se) = season_episode(token).or_else(|| season_episode_x(token)) {
                detail = Some(se);
                break;
            }
            if is_year_token(token) {
                // Année du film : gardée, puis tout le reste est
                // technique (langue, résolution, groupe…).
                detail = Some(token.to_string());
                break;
            }
            // « WEB-DL », « MULTi-VFF » : le premier morceau suffit.
            let first = token.split('-').next().unwrap_or(token);
            if TITLE_TAGS
                .iter()
                .any(|tag| tag.eq_ignore_ascii_case(token) || tag.eq_ignore_ascii_case(first))
            {
                break;
            }
        }
        if !title.is_empty() {
            title.push(' ');
        }
        title.push_str(token);
    }
    TitleParts {
        title: if title.is_empty() { stem.to_string() } else { title },
        detail,
    }
}

/// Titre complet historique (bibliothèque, tests) : titre + année
/// ou saison/épisode quand ils existent.
pub fn clean_title(path: &str) -> String {
    let parts = clean_title_parts(path);
    match parts.detail {
        Some(detail) => format!("{} {}", parts.title, detail),
        None => parts.title,
    }
}

/// Durée lisible pour l'en-tête : « 1 h 49 », « 49 min ».
pub fn format_duration_label(seconds: f64) -> String {
    if !seconds.is_finite() || seconds <= 0.0 {
        return String::new();
    }
    let total_minutes = (seconds / 60.0).round() as u64;
    if total_minutes >= 60 {
        format!("{} h {:02}", total_minutes / 60, total_minutes % 60)
    } else {
        format!("{total_minutes} min")
    }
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

/// Géométrie des poignées rondes (barre du film et volume).
///
/// Contrat testé de la géométrie Slint de `ThumbSlider` (retrait
/// 8 px de chaque côté, remplissage arrêté au centre) : ces
/// fonctions ne sont pas appelées par le Rust d'interface, elles
/// verrouillent la formule dupliquée en Slint contre les régressions
/// vues en vidéo (remplissage dépassant la poignée).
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

/// Vitesses proposées dans le menu, comme la version Python validée.
pub const SPEEDS: &[f64] = &[0.5, 0.75, 1.0, 1.25, 1.5, 2.0];

/// Index de la vitesse normale, cherché dans `SPEEDS` à la
/// compilation : jamais un `2` codé en dur qui casserait en silence
/// si la liste des vitesses change.
pub const NORMAL_SPEED_INDEX: i32 = {
    let mut index = 0;
    while index < SPEEDS.len() {
        if SPEEDS[index] == 1.0 {
            break;
        }
        index += 1;
    }
    index as i32
};

pub fn speed_label(speed: f64) -> String {
    if speed == 1.0 {
        "Normale (1×)".to_string()
    } else {
        speed_short_label(speed)
    }
}

/// Libellé OSD après un choix de vitesse (menu ou raccourci,
/// même chemin) : retour immédiat façon IINA, sans garder un
/// bouton vitesse permanent dans la barre.
pub fn speed_osd_label(speed: f64) -> String {
    format!("Vitesse : {}", speed_short_label(speed))
}

/// Libellé OSD après un choix de piste : la langue d'abord,
/// comme dans le menu, pour confirmer ce qui vient de changer.
pub fn track_osd_label(kind: TrackKind, label: &str) -> String {
    match kind {
        TrackKind::Audio => format!("Audio : {label}"),
        TrackKind::Subtitle => format!("Sous-titres : {label}"),
        TrackKind::Other => label.to_string(),
    }
}

/// Libellé OSD d'un chapitre choisi (menu ou Page ↑/↓) : titre
/// réel si présent, sinon numéro, jamais un libellé vide.
pub fn chapter_osd_label(title: &str, index: i32) -> String {
    if title.trim().is_empty() {
        format!("Chapitre {}", index + 1)
    } else {
        format!("Chapitre : {}", title.trim())
    }
}

/// Deux pistes de même langue et même type donneraient des
/// libellés identiques dans le menu : on départage les doublons
/// par un numéro, sans jamais montrer d'identifiant technique.
pub fn dedupe_labels(labels: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(labels.len());
    for label in labels {
        if !out.contains(&label) {
            out.push(label);
            continue;
        }
        // Le suffixe peut lui-même exister comme libellé réel :
        // avancer jusqu'au premier numéro libre.
        let mut count = 2;
        loop {
            let candidate = format!("{label} ({count})");
            if !out.contains(&candidate) {
                out.push(candidate);
                break;
            }
            count += 1;
        }
    }
    out
}

pub fn speed_at(index: i32) -> f64 {
    SPEEDS[index.clamp(0, SPEEDS.len() as i32 - 1) as usize]
}

/// Libellé court du bouton vitesse dans la pilule (« 1× »).
pub fn speed_short_label(speed: f64) -> String {
    format!("{}×", format!("{speed}").replace('.', ","))
}

/// Index de vitesse après `[` (plus lent), `]` (plus rapide) ou
/// `\` (retour à la normale), borné aux choix proposés.
pub fn speed_index_step(current: i32, delta: i32) -> i32 {
    (current + delta).clamp(0, SPEEDS.len() as i32 - 1)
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

/// Commandes complètes de choix de piste. Pour les sous-titres,
/// `sid no` seul ne suffit pas toujours à faire disparaître une
/// piste déjà affichée : on coupe aussi `sub-visibility`, et on la
/// rétablit quand une vraie piste est choisie.
pub fn track_commands(kind: TrackKind, id: Option<i64>) -> Vec<Vec<String>> {
    let mut commands = vec![track_command(kind, id)];
    if kind == TrackKind::Subtitle {
        commands.push(vec![
            "set".to_string(),
            "sub-visibility".to_string(),
            if id.is_some() { "yes" } else { "no" }.to_string(),
        ]);
    }
    commands
}

/// Index sélectionné dans le menu des pistes. Le drapeau
/// `selected` de `track-list` peut être périmé juste après un
/// choix (ou un chargement) : si aucune piste ne le porte, on
/// retombe sur l'id courant de mpv (`aid` / `sid`). `ids` contient
/// un `None` en tête pour les sous-titres (« Désactivés »), donc
/// un id courant absent y sélectionne naturellement l'index 0.
/// Renvoie -1 si rien ne correspond (audio sans piste choisie).
pub fn selected_track_index(ids: &[Option<i64>], flagged: i32, current: Option<i64>) -> i32 {
    // Sous-titres désactivés (sid absent, `None` en tête de liste) :
    // c'est l'état courant qui fait foi, pas un drapeau `selected`
    // périmé sur l'ancienne piste, sinon le menu réaffiche l'ancienne
    // piste comme choisie après un « Désactivés » (index 0).
    if current.is_none() {
        if let Some(index) = ids.iter().position(|id| id.is_none()) {
            return index as i32;
        }
    }
    if flagged >= 0 {
        return flagged;
    }
    ids.iter()
        .position(|id| *id == current)
        .map(|index| index as i32)
        .unwrap_or(-1)
}

/// Faut-il marquer le film terminé ? `eof-reached` peut être
/// périmé pendant un seek en vol (reprise à l'ouverture, poignée
/// relâchée) : si la cible du seek est avant la fin, ce n'est pas
/// une vraie fin, et marquer « terminé » effacerait la reprise.
/// Cible à la fin (ou pas de seek) : EOF réel.
pub fn should_mark_ended(eof_reached: bool, seek_hold_target: Option<f64>, duration: f64) -> bool {
    if !eof_reached {
        return false;
    }
    match seek_hold_target {
        Some(target) if duration.is_finite() && duration > 0.0 => {
            target >= duration - 1.0
        }
        _ => true,
    }
}

/// Auto-masquage de la pilule : seulement en lecture active, après
/// le délai d'inactivité, jamais en pause, menu ouvert, souris sur
/// la pilule ou pendant un glissement de poignée.
pub const PILL_HIDE_AFTER_MS: u64 = 1800;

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
    OpenFile,
    TogglePause,
    SeekBack5,
    SeekForward5,
    VolumeUp,
    VolumeDown,
    ToggleMute,
    OpenSettings,
    ToggleFullscreen,
    EscapeBack,
    SpeedDown,
    SpeedUp,
    SpeedNormal,
    SeekBack10,
    SeekForward10,
    ToggleHelp,
    ChapterPrevious,
    ChapterNext,
    SubtitleDelayDown,
    SubtitleDelayUp,
    AudioDelayDown,
    AudioDelayUp,
    NextEpisode,
    MediaInfo,
    SkipIntro,
    FrameStep,
    FrameBackStep,
    ToggleMiniPlayer,
    SeekPercent(u8),
}

pub fn key_action(key: &str, playing: bool) -> Option<KeyAction> {
    // Ouvrir, plein écran et Échap marchent aussi sans vidéo ;
    // le reste exige un film chargé.
    match key {
        "o" | "O" => return Some(KeyAction::OpenFile),
        "ctrl-comma" => return Some(KeyAction::OpenSettings),
        "f" | "F" => return Some(KeyAction::ToggleFullscreen),
        "escape" => return Some(KeyAction::EscapeBack),
        "?" | "h" | "H" => return Some(KeyAction::ToggleHelp),
        _ if !playing => return None,
        _ => {}
    }
    match key {
        "space" => Some(KeyAction::TogglePause),
        "left" => Some(KeyAction::SeekBack5),
        "right" => Some(KeyAction::SeekForward5),
        "up" => Some(KeyAction::VolumeUp),
        "down" => Some(KeyAction::VolumeDown),
        "m" | "M" => Some(KeyAction::ToggleMute),
        "j" | "J" => Some(KeyAction::SeekBack10),
        "l" | "L" => Some(KeyAction::SeekForward10),
        "?" | "h" | "H" => Some(KeyAction::ToggleHelp),
        "pageup" => Some(KeyAction::ChapterPrevious),
        "pagedown" => Some(KeyAction::ChapterNext),
        "z" | "Z" => Some(KeyAction::SubtitleDelayDown),
        "x" | "X" => Some(KeyAction::SubtitleDelayUp),
        "c" | "C" => Some(KeyAction::AudioDelayDown),
        "v" | "V" => Some(KeyAction::AudioDelayUp),
        "n" | "N" => Some(KeyAction::NextEpisode),
        "i" | "I" => Some(KeyAction::MediaInfo),
        "s" | "S" => Some(KeyAction::SkipIntro),
        "p" | "P" => Some(KeyAction::ToggleMiniPlayer),
        "." => Some(KeyAction::FrameStep),
        "," => Some(KeyAction::FrameBackStep),
        "[" => Some(KeyAction::SpeedDown),
        "]" => Some(KeyAction::SpeedUp),
        "\\" => Some(KeyAction::SpeedNormal),
        "0" => Some(KeyAction::SeekPercent(0)),
        "1" => Some(KeyAction::SeekPercent(10)),
        "2" => Some(KeyAction::SeekPercent(20)),
        "3" => Some(KeyAction::SeekPercent(30)),
        "4" => Some(KeyAction::SeekPercent(40)),
        "5" => Some(KeyAction::SeekPercent(50)),
        "6" => Some(KeyAction::SeekPercent(60)),
        "7" => Some(KeyAction::SeekPercent(70)),
        "8" => Some(KeyAction::SeekPercent(80)),
        "9" => Some(KeyAction::SeekPercent(90)),
        _ => None,
    }
}

/// Échap = Retour hiérarchique (0.7.8, pilule volume retirée
/// en 0.7.9), décidé ici, appliqué par l'interface sans
/// jamais arrêter ni fermer le média : sous-vue menu ->
/// index, menu -> fermé, panneau -> lecteur (film/musique/
/// accueil), plein écran -> fenêtre, mini -> grande fenêtre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EscapeAction {
    MenuBack,
    CloseMenu,
    ClosePanel,
    ExitFullscreen,
    ExitMini,
    Nothing,
}

pub fn escape_action(
    menu_open: bool,
    menu_is_subview: bool,
    panel_open: bool,
    fullscreen: bool,
    mini: bool,
) -> EscapeAction {
    if menu_open && menu_is_subview {
        EscapeAction::MenuBack
    } else if menu_open {
        EscapeAction::CloseMenu
    } else if panel_open {
        EscapeAction::ClosePanel
    } else if fullscreen {
        EscapeAction::ExitFullscreen
    } else if mini {
        EscapeAction::ExitMini
    } else {
        EscapeAction::Nothing
    }
}

/// Retour panneau -> lecteur : relancer seulement si le
/// panneau avait mis en pause une lecture en cours et que
/// l'utilisateur n'a pas repris la main entre-temps.
pub fn should_resume_on_panel_return(was_playing_before_panel: bool, paused: bool, ended: bool) -> bool {
    was_playing_before_panel && paused && !ended
}

/// ---- 0.4.0 : chapitres, délais, épisodes, sous-titres, miniatures ----

/// Un chapitre mpv : début en secondes et titre (peut être vide).
#[derive(Debug, Clone, PartialEq)]
pub struct Chapter {
    pub start: f64,
    pub title: String,
}

/// Chapitre courant à une position : dernier chapitre commencé.
pub fn current_chapter(chapters: &[Chapter], position: f64) -> Option<usize> {
    if !position.is_finite() {
        return None;
    }
    chapters
        .iter()
        .rposition(|c| c.start.is_finite() && c.start <= position + 0.001)
}

/// Cible « chapitre suivant » : début du chapitre après la position.
pub fn next_chapter_target(chapters: &[Chapter], position: f64) -> Option<f64> {
    chapters
        .iter()
        .map(|c| c.start)
        .filter(|s| s.is_finite() && *s > position + 0.5)
        .min_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal))
}

/// Cible « chapitre précédent » : début du chapitre courant si on
/// est loin dedans (> 3 s), sinon celui d'avant, sinon 0.
pub fn previous_chapter_target(chapters: &[Chapter], position: f64) -> f64 {
    let mut starts: Vec<f64> = chapters
        .iter()
        .map(|c| c.start)
        .filter(|s| s.is_finite() && *s >= 0.0)
        .collect();
    starts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let current = starts.iter().rposition(|s| *s <= position + 0.001);
    match current {
        Some(i) if position - starts[i] > 3.0 => starts[i],
        Some(i) if i > 0 => starts[i - 1],
        _ => 0.0,
    }
}

/// Titre de chapitre « intro / générique / résumé » à passer.
pub fn is_intro_chapter(title: &str) -> bool {
    let lower = title.to_lowercase();
    [
        "intro", "opening", "générique", "generique", "recap", "résumé",
        "resume", "previously", "prologue",
    ]
    .iter()
    .any(|word| lower.contains(word))
}

/// Bouton « Passer l'intro » : visible seulement dans un chapitre
/// d'intro, cible = début du chapitre suivant.
pub fn skip_intro_target(chapters: &[Chapter], position: f64) -> Option<f64> {
    let index = current_chapter(chapters, position)?;
    // Garde anti-faux-positif : intro seulement en début de film.
    if index > 2 || chapters[index].start > 600.0 {
        return None;
    }
    if !is_intro_chapter(&chapters[index].title) {
        return None;
    }
    chapters.get(index + 1).map(|c| c.start)
}

/// Délai sous-titres/audio borné ±10 s, pas de 0,1 s, arrondi au
/// dixième pour un affichage propre et une mémoire stable.
pub fn delay_step(current: f64, delta: f64) -> f64 {
    if !current.is_finite() || !delta.is_finite() {
        return 0.0;
    }
    ((current + delta).clamp(-10.0, 10.0) * 10.0).round() / 10.0
}

/// Valeur courte du délai, affichée à droite de la ligne de menu
/// (0.5.6) : jamais concaténée au libellé, donc jamais tronquée
/// au milieu comme « Audio : aucun dé… » vu sur capture 0.5.5.
pub fn delay_value_label(delay: f64) -> String {
    if delay == 0.0 {
        "aucun délai".to_string()
    } else {
        format!("{:+.1} s", delay).replace('.', ",")
    }
}

pub fn delay_label(kind: &str, delay: f64) -> String {
    format!("{kind} : {}", delay_value_label(delay))
}

/// Réglages 0.5.8 : valeurs bornées et listes fermées, jamais
/// de chaîne libre persistée qui casserait mpv ou la fenêtre.
pub fn subtitle_scale_step(current: f64, delta: f64) -> f64 {
    if !current.is_finite() || !delta.is_finite() { return 1.0; }
    ((current + delta).clamp(0.7, 1.6) * 10.0).round() / 10.0
}
pub fn subtitle_scale_label(scale: f64) -> String {
    format!("{} %", (subtitle_scale_step(scale, 0.0) * 100.0).round() as i64)
}
pub fn valid_wheel_action(v: &str) -> &'static str {
    match v { "seek" => "seek", "none" => "none", _ => "volume" }
}
pub fn valid_double_click_action(v: &str) -> &'static str {
    match v { "pause" => "pause", _ => "fullscreen" }
}
pub fn aspect_ratio_value(v: &str) -> f64 {
    match v { "16:9" => 16.0/9.0, "4:3" => 4.0/3.0, "21:9" => 21.0/9.0, "1:1" => 1.0, _ => -1.0 }
}
pub fn valid_aspect_ratio(v: &str) -> &'static str {
    match v { "16:9" => "16:9", "4:3" => "4:3", "21:9" => "21:9", "1:1" => "1:1", _ => "auto" }
}
/// Image avancée 0.6.1, inspirée du comportement des filtres
/// IINA puis réécrite pour libmpv/Windows : égaliseur GPU natif
/// (luminosité, contraste, saturation, gamma), netteté du
/// renderer GPU et courbe HDR. Aucun filtre vidéo logiciel :
/// il forcerait des copies CPU et risquerait le décodage
/// matériel. Valeurs volontairement prudentes, par pas de 5,
/// bornées à ±50 alors que mpv accepte ±100.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageSettings {
    pub brightness: i64,
    pub contrast: i64,
    pub saturation: i64,
    pub gamma: i64,
    /// 0..=5, converti en 0,0..=1,5 pour `sharpen`.
    pub sharpness: i64,
    pub tone_mapping: String,
}
impl Default for ImageSettings {
    fn default() -> Self {
        Self { brightness: 0, contrast: 0, saturation: 0, gamma: 0,
               sharpness: 0, tone_mapping: "auto".into() }
    }
}
pub fn valid_image_value(value: f64) -> i64 {
    if !value.is_finite() { return 0; }
    ((value.clamp(-50.0, 50.0) / 5.0).round() as i64) * 5
}
pub fn image_value_step(current: i64, delta: i64) -> i64 {
    valid_image_value((current + delta) as f64)
}
pub fn valid_sharpness(value: f64) -> i64 {
    if !value.is_finite() { return 0; }
    value.round().clamp(0.0, 5.0) as i64
}
pub fn sharpness_step(current: i64, delta: i64) -> i64 {
    valid_sharpness((current + delta) as f64)
}
pub fn sharpness_value(level: i64) -> f64 {
    valid_sharpness(level as f64) as f64 * 0.3
}
pub fn valid_tone_mapping(v: &str) -> &'static str {
    match v { "mobius" => "mobius", "hable" => "hable", "clip" => "clip", _ => "auto" }
}
impl ImageSettings {
    pub fn sanitized(&self) -> Self {
        Self {
            brightness: valid_image_value(self.brightness as f64),
            contrast: valid_image_value(self.contrast as f64),
            saturation: valid_image_value(self.saturation as f64),
            gamma: valid_image_value(self.gamma as f64),
            sharpness: valid_sharpness(self.sharpness as f64),
            tone_mapping: valid_tone_mapping(&self.tone_mapping).into(),
        }
    }
}

/// Seconde piste sous-titres distincte de la principale.
pub fn secondary_subtitle_id(ids: &[Option<i64>], primary: Option<i64>) -> Option<i64> {
    ids.iter().flatten().copied().find(|id| Some(*id) != primary)
}

/// Saison/épisode numérique d'un nom de fichier, s'il existe.
pub fn episode_number(name: &str) -> Option<(u32, u32)> {
    for token in name.split(|c: char| !c.is_alphanumeric()) {
        if let Some(detail) = season_episode(token).or_else(|| season_episode_x(token)) {
            // « S01 E02 »
            let mut parts = detail.split_whitespace();
            let season: u32 = parts.next()?.trim_start_matches('S').parse().ok()?;
            let episode: u32 = parts.next()?.trim_start_matches('E').parse().ok()?;
            return Some((season, episode));
        }
    }
    None
}

/// Épisode suivant parmi des noms de fichiers du même dossier :
/// même saison, épisode supérieur le plus proche ; à défaut,
/// premier épisode de la saison suivante. Jamais le fichier courant.
pub fn next_episode_name<'a>(current: &str, candidates: &[&'a str]) -> Option<&'a str> {
    let (season, episode) = episode_number(current)?;
    let current_title = clean_title_parts(current).title.to_lowercase();
    let mut best: Option<((u32, u32), &str)> = None;
    for candidate in candidates {
        if *candidate == current {
            continue;
        }
        // Même série : titre propre identique (évite de sauter sur
        // une autre série du même dossier).
        if clean_title_parts(candidate).title.to_lowercase() != current_title {
            continue;
        }
        let Some(number) = episode_number(candidate) else {
            continue;
        };
        if number > (season, episode) && best.is_none_or(|(b, _)| number < b) {
            best = Some((number, candidate));
        }
    }
    best.map(|(_, name)| name)
}

pub const SUBTITLE_EXTENSIONS: &[&str] = &["srt", "ass", "ssa", "vtt", "sub"];

pub fn is_subtitle_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| SUBTITLE_EXTENSIONS.iter().any(|v| v.eq_ignore_ascii_case(e)))
        .unwrap_or(false)
}

/// Score d'appariement sous-titre externe / vidéo : même nom exact
/// > même nom + langue > même épisode > nom proche. 0 = rejeté.
pub fn subtitle_match_score(video_stem: &str, subtitle_stem: &str) -> u32 {
    let video = video_stem.to_lowercase();
    let sub = subtitle_stem.to_lowercase();
    if sub == video {
        return 100;
    }
    if sub.starts_with(&video) {
        // « film.fr », « film-fr », « film_french »…
        let rest = &sub[video.len()..];
        if rest.starts_with(['.', '-', '_', ' ']) {
            return 90;
        }
    }
    match (episode_number(video_stem), episode_number(subtitle_stem)) {
        (Some(a), Some(b)) if a == b => {
            if clean_title_parts(video_stem).title.to_lowercase()
                == clean_title_parts(subtitle_stem).title.to_lowercase()
            {
                80
            } else {
                40
            }
        }
        _ => 0,
    }
}

/// Langue devinée depuis le suffixe du fichier sous-titre.
pub fn subtitle_language_label(stem: &str) -> Option<&'static str> {
    let lower = stem.to_lowercase();
    for (tag, label) in [
        ("fr", "Français"), ("fra", "Français"), ("french", "Français"),
        ("vostfr", "Français"), ("en", "Anglais"), ("eng", "Anglais"),
        ("english", "Anglais"), ("es", "Espagnol"), ("de", "Allemand"),
        ("it", "Italien"), ("forced", "Forcés"),
    ] {
        if lower.ends_with(&format!(".{tag}"))
            || lower.ends_with(&format!("-{tag}"))
            || lower.ends_with(&format!("_{tag}"))
        {
            return Some(label);
        }
    }
    None
}

/// Miniature au survol : position arrondie au palier (10 s) pour
/// un cache borné et réutilisable, jamais une image par pixel.
pub fn thumbnail_bucket(position: f64) -> u64 {
    if !position.is_finite() || position <= 0.0 {
        return 0;
    }
    (position / 10.0).floor() as u64 * 10
}

/// Progression d'une affiche (0..1), 0 sans reprise utile.
pub fn resume_progress(position: f64, duration: f64) -> f32 {
    progress_ratio(position, duration) as f32
}

/// Horloge de lecture « 1:02:03 » ou « 2:03 », jamais négative.
pub fn format_clock(seconds: f64) -> String {
    let total = seconds.max(0.0) as u64;
    let (h, m, sec) = (total / 3600, (total / 60) % 60, total % 60);
    if h > 0 {
        format!("{h}:{m:02}:{sec:02}")
    } else {
        format!("{m}:{sec:02}")
    }
}

/// Sous-titre d'en-tête : « 2026 · 1 h 48 », année seule tant que
/// la durée n'est pas connue, durée seule sans année.
pub fn header_subtitle(detail: Option<&str>, duration: f64) -> String {
    let duration = format_duration_label(duration);
    match (detail, duration.is_empty()) {
        (Some(detail), false) => format!("{detail} · {duration}"),
        (Some(detail), true) => detail.to_string(),
        (None, false) => duration,
        (None, true) => String::new(),
    }
}

/// Compteur de la grille Bibliothèque, en français.
pub fn library_status(count: usize) -> String {
    match count {
        0 => "Aucune vidéo ici pour le moment.".to_string(),
        1 => "1 vidéo".to_string(),
        n => format!("{n} vidéos"),
    }
}

/// 0.8.1 correction proportionnelle (miroir testé de la
/// formule Slint `Design.ui-scale`, source de vérité visuelle).
/// k = clamp(min(W/1512, H/568), 1, 1.38) sur la fenêtre
/// logique intérieure ; le DPI Windows (physique = logique
/// x DPI/96) est appliqué par Slint, jamais ici. Rx IINA
/// restauré (barre 460/1512 = 30,4 %) ; borne hauteur
/// 568 = accueil 440 + 128 réservés, garantit 568k <= H
/// donc accueil non compressé. À 1920x1080, k = 1,27 :
/// barre 460k = 584, panneau 457, accueil 711x559.
pub fn design_scale(window_w: f32, window_h: f32) -> f32 {
    (window_w / 1512.0).min(window_h / 568.0).clamp(1.0, 1.38)
}

/// Colonnes bibliothèque flexible : cible carte 140k,
/// espacement 16k, 2 colonnes dès le panneau défaut 360k
/// (disponible 320k), plafonné à 3 en panneau docké.
pub fn library_columns(available: f32, k: f32, docked: bool) -> i32 {
    let gap = 16.0 * k;
    let n = ((available + gap) / (140.0 * k + gap)).floor() as i32;
    if docked { n.clamp(2, 3) } else { n.max(1) }
}

/// Largeur carte flexible : (disponible - (n-1) x gap) / n.
pub fn library_card_width(available: f32, k: f32, columns: i32) -> f32 {
    (available - (columns - 1) as f32 * 16.0 * k) / columns as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_borne() {
        assert_eq!(clamp_volume(50.0), 50.0);
        assert_eq!(clamp_volume(-10.0), 0.0);
        assert_eq!(clamp_volume(150.0), 100.0);
        assert_eq!(clamp_volume(f64::NAN), 100.0);
        assert_eq!(volume_step(50.0, 5.0), 55.0);
        assert_eq!(volume_step(98.0, 5.0), 100.0);
        assert_eq!(volume_step(2.0, -5.0), 0.0);
        // Molette : haut = +, bas = -, un cran ≈ 100 px = ±5.
        assert_eq!(volume_from_wheel(50.0, 100.0), 55.0);
        assert_eq!(volume_from_wheel(50.0, -100.0), 45.0);
        assert_eq!(volume_from_wheel(50.0, 10000.0), 60.0);
        assert_eq!(volume_from_wheel(50.0, f64::NAN), 50.0);
    }

    #[test]
    fn volume_muet_slider_zero_pas_de_restauration_surprise() {
        let state = VolumeState { volume: 65.0, muted: false, previous: 65.0 };
        // Couper puis baisser à la molette : previous préservé.
        let muted = volume_toggle_mute(state);
        assert_eq!(muted, VolumeState { volume: 65.0, muted: true, previous: 65.0 });
        let lowered = volume_apply(muted, 30.0, false);
        assert_eq!(lowered, VolumeState { volume: 30.0, muted: true, previous: 65.0 });
        assert_eq!(volume_toggle_mute(lowered).volume, 65.0);
        // Slider explicitement à 0 pendant le mute : plus rien à
        // restaurer, le bouton muet ne ressuscite pas 65.
        let zeroed = volume_apply(muted, 0.0, true);
        assert_eq!(zeroed, VolumeState { volume: 0.0, muted: true, previous: 0.0 });
        assert_eq!(volume_toggle_mute(zeroed).volume, 0.0);
        assert_eq!(volume_label(zeroed), "Son coupé");
        // Slider à 0 sans mute, puis bouton muet : idem, reste à 0.
        let zeroed = volume_apply(state, 0.0, true);
        assert_eq!(volume_toggle_mute(zeroed).volume, 0.0);
        // Molette descendue à 0 sans mute : M restaure le précédent.
        let floored = volume_apply(state, 0.0, false);
        assert_eq!(floored.previous, 65.0);
        assert_eq!(volume_toggle_mute(floored).volume, 65.0);
        // Slider remonté pendant le mute : démute à la valeur choisie.
        let raised = volume_apply(muted, 40.0, true);
        assert_eq!(raised, VolumeState { volume: 40.0, muted: false, previous: 40.0 });
        // Annulation du slider (volume courant renvoyé) : inchangé.
        assert_eq!(volume_apply(lowered, 30.0, true), lowered);
        assert_eq!(volume_label(raised), "Volume : 40 %");
    }

    #[test]
    fn piste_selectionnee_id_courant_si_drapeau_perime() {
        let audio = [Some(1), Some(2)];
        assert_eq!(selected_track_index(&audio, 0, Some(2)), 0); // drapeau d'abord
        assert_eq!(selected_track_index(&audio, -1, Some(2)), 1); // repli aid
        // Sous-titres désactivés : sid absent gagne sur un drapeau
        // périmé, sélection 0 (« Désactivés »), pas l'ancienne piste.
        let subs = [None, Some(1), Some(2)];
        assert_eq!(selected_track_index(&subs, 1, None), 0);
        assert_eq!(selected_track_index(&subs, -1, Some(2)), 2);
        assert_eq!(selected_track_index(&audio, -1, None), -1);
        assert_eq!(selected_track_index(&audio, -1, Some(9)), -1);
        let subs = [None, Some(3), Some(4)];
        assert_eq!(selected_track_index(&subs, -1, None), 0); // Désactivés
        assert_eq!(selected_track_index(&subs, -1, Some(4)), 2);
    }

    #[test]
    fn eof_pendant_seek_hold_ne_marque_pas_termine() {
        // Reprise / poignée en vol vers le milieu : eof périmé ignoré,
        // la reprise n'est pas effacée par une fausse fin.
        assert!(!should_mark_ended(true, Some(1200.0), 6509.0));
        // Seek vers la fin, ou pas de seek : vraie fin.
        assert!(should_mark_ended(true, Some(6509.0), 6509.0));
        assert!(should_mark_ended(true, None, 6509.0));
        assert!(!should_mark_ended(false, None, 6509.0));
        assert!(should_mark_ended(true, Some(10.0), 0.0));
    }

    #[test]
    fn seek_borne_a_la_duree() {
        assert_eq!(clamp_seek(30.0, 100.0), 30.0);
        assert_eq!(clamp_seek(-5.0, 100.0), 0.0);
        assert_eq!(clamp_seek(500.0, 100.0), 100.0);
        assert_eq!(clamp_seek(30.0, 0.0), 0.0); // durée inconnue
        assert_eq!(clamp_seek(f64::NAN, 100.0), 0.0);
        assert_eq!(clamp_seek(30.0, f64::NAN), 0.0);
        assert_eq!(clamp_seek(f64::INFINITY, 100.0), 0.0);
        assert_eq!(seek_from_ratio(0.5, 0.0), 0.0);
        assert_eq!(seek_from_ratio(0.5, f64::NAN), 0.0);
        assert_eq!(seek_from_ratio(f64::NAN, 100.0), 0.0);
        assert_eq!(progress_ratio(50.0, f64::NAN), 0.0);
        assert_eq!(seek_absolute_command(50.0, 0.0), ["seek", "0", "absolute"]);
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
    fn extensions_audio_et_musique() {
        assert!(is_supported_audio(Path::new("chanson.mp3")));
        assert!(is_supported_audio(Path::new("Album.FLAC")));
        assert!(is_supported_media(Path::new("chanson.opus")));
        assert!(is_supported_media(Path::new("film.mkv")));
        assert!(!is_supported_audio(Path::new("film.mkv")));
        assert!(!is_supported_media(Path::new("notes.txt")));
        assert_eq!(
            music_labels(
                "D:/Musique/Artiste_Titre.mp3",
                Some(" Titre "), Some("Artiste"), Some("Album")
            ),
            ("Titre".to_string(), "Artiste · Album".to_string())
        );
        assert_eq!(
            music_labels("D:/Musique/Artiste_Titre.mp3", None, None, None),
            ("Artiste Titre".to_string(), "Mode Musique".to_string())
        );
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
    }

    #[test]
    fn options_mpv_legeres() {
        let get = |name: &str| MPV_OPTIONS.iter().find(|(n, _)| *n == name).map(|(_, v)| *v);
        assert_eq!(get("hwdec"), Some("auto-safe"));
        assert_eq!(get("osc"), Some("no"));
        assert_eq!(get("ytdl"), Some("no"));
        assert_eq!(get("audio-display"), Some("no"));
        assert!(get("demuxer-max-bytes").is_some());
    }

    #[test]
    fn titre_propre_films_et_series() {
        // Le cas réel de Redouane.
        assert_eq!(
            clean_title("D:\\Films\\Clayface.2026.MULTi.VFF.1080p.WEB-DL.x265-GRP.mkv"),
            "Clayface 2026"
        );
        assert_eq!(
            clean_title("Le.Panda.Geant.2024.TRUEFRENCH.2160p.UHD.BluRay.HEVC.mkv"),
            "Le Panda Geant 2024"
        );
        assert_eq!(
            clean_title("Ma.Serie.S01E02.VOSTFR.720p.WEB.H264.mkv"),
            "Ma Serie S01 E02"
        );
        assert_eq!(clean_title("Autre.Serie.2x05.FRENCH.HDTV.mkv"), "Autre Serie S02 E05");
        assert_eq!(clean_title("Film (2023) [1080p] [YTS.MX].mp4"), "Film 2023");
        assert_eq!(clean_title("Nuit à Paris.mp4"), "Nuit à Paris");
        assert_eq!(clean_title("Spider-Man.No.Way.Home.2021.mkv"), "Spider-Man No Way Home 2021");
        // Année en tête de titre : pas coupée.
        assert_eq!(clean_title("1917.2019.MULTI.1080p.mkv"), "1917 2019");
        assert_eq!(clean_title("film"), "film");
        assert_eq!(clean_title("D:/videos/Clayface.mkv"), "Clayface");
    }

    #[test]
    fn titre_annee_separes_et_duree() {
        assert_eq!(
            clean_title_parts("D:\\Films\\Clayface.2026.MULTi.VFF.1080p.mkv"),
            TitleParts { title: "Clayface".into(), detail: Some("2026".into()) }
        );
        assert_eq!(
            clean_title_parts("Ma.Serie.S01E02.VOSTFR.mkv"),
            TitleParts { title: "Ma Serie".into(), detail: Some("S01 E02".into()) }
        );
        assert_eq!(clean_title_parts("Nuit à Paris.mp4").detail, None);
        assert_eq!(format_duration_label(6509.0), "1 h 48");
        assert_eq!(format_duration_label(2940.0), "49 min");
        assert_eq!(format_duration_label(0.0), "");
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
    fn vitesses_menu() {
        assert_eq!(SPEEDS, [0.5, 0.75, 1.0, 1.25, 1.5, 2.0]);
        assert_eq!(speed_label(1.0), "Normale (1×)");
        assert_eq!(speed_label(1.5), "1,5×");
        assert_eq!(speed_label(0.75), "0,75×");
        assert_eq!(speed_at(NORMAL_SPEED_INDEX), 1.0);
        assert_eq!(SPEEDS[NORMAL_SPEED_INDEX as usize], 1.0);
        assert_eq!(speed_at(-3), 0.5);
        assert_eq!(speed_at(99), 2.0);
        assert_eq!(speed_short_label(1.0), "1×");
        assert_eq!(speed_short_label(1.25), "1,25×");
        assert_eq!(speed_osd_label(1.5), "Vitesse : 1,5×");
        assert_eq!(speed_osd_label(1.0), "Vitesse : 1×");
        assert_eq!(
            track_osd_label(TrackKind::Audio, "Français · Dolby Digital 5.1"),
            "Audio : Français · Dolby Digital 5.1"
        );
        assert_eq!(
            track_osd_label(TrackKind::Subtitle, "Désactivés"),
            "Sous-titres : Désactivés"
        );
        assert_eq!(chapter_osd_label("  Ouverture  ", 0), "Chapitre : Ouverture");
        assert_eq!(chapter_osd_label("", 2), "Chapitre 3");
        assert_eq!(
            dedupe_labels(vec![
                "Français · Complet".to_string(),
                "Anglais · Complet".to_string(),
                "Français · Complet".to_string(),
                "Français · Complet".to_string(),
            ]),
            vec![
                "Français · Complet",
                "Anglais · Complet",
                "Français · Complet (2)",
                "Français · Complet (3)",
            ]
        );
        assert_eq!(
            dedupe_labels(vec![
                "A".to_string(),
                "A".to_string(),
                "A (2)".to_string(),
            ]),
            vec!["A", "A (2)", "A (2) (2)"]
        );
        assert_eq!(speed_index_step(2, 1), 3);
        assert_eq!(speed_index_step(0, -1), 0);
        assert_eq!(speed_index_step(5, 1), 5);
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
        // Désactivés : sid no ET sub-visibility no, sinon la piste
        // déjà affichée peut rester à l'écran.
        assert_eq!(
            track_commands(TrackKind::Subtitle, None),
            [["set", "sid", "no"], ["set", "sub-visibility", "no"]]
        );
        assert_eq!(
            track_commands(TrackKind::Subtitle, Some(3)),
            [["set", "sid", "3"], ["set", "sub-visibility", "yes"]]
        );
        assert_eq!(
            track_commands(TrackKind::Audio, Some(2)),
            [["set", "aid", "2"]]
        );
    }

    #[test]
    fn auto_masquage_pilule() {
        assert!(should_hide_pill(1800, true, false, false, false, false));
        assert!(!should_hide_pill(1799, true, false, false, false, false));
        assert!(!should_hide_pill(9999, true, true, false, false, false)); // pause
        assert!(!should_hide_pill(9999, true, false, true, false, false)); // menu
        assert!(!should_hide_pill(9999, true, false, false, true, false)); // souris dessus
        assert!(!should_hide_pill(9999, true, false, false, false, true)); // glissement
        assert!(!should_hide_pill(9999, false, false, false, false, false)); // sans vidéo
    }

    #[test]
    fn raccourcis_clavier() {
        assert_eq!(key_action("space", true), Some(KeyAction::TogglePause));
        assert_eq!(key_action("left", true), Some(KeyAction::SeekBack5));
        assert_eq!(key_action("right", true), Some(KeyAction::SeekForward5));
        assert_eq!(key_action("m", true), Some(KeyAction::ToggleMute));
        assert_eq!(key_action("up", true), Some(KeyAction::VolumeUp));
        assert_eq!(key_action("down", true), Some(KeyAction::VolumeDown));
        assert_eq!(key_action("ctrl-comma", false), Some(KeyAction::OpenSettings));
        assert_eq!(key_action("F", true), Some(KeyAction::ToggleFullscreen));
        assert_eq!(key_action("escape", true), Some(KeyAction::EscapeBack));
        assert_eq!(key_action("p", true), Some(KeyAction::ToggleMiniPlayer));
        assert_eq!(key_action("p", false), None);
        assert_eq!(key_action("space", false), None); // sans vidéo : pas de pause
        assert_eq!(key_action("f", false), Some(KeyAction::ToggleFullscreen));
        assert_eq!(key_action("o", false), Some(KeyAction::OpenFile));
        assert_eq!(key_action("escape", false), Some(KeyAction::EscapeBack));
        assert_eq!(key_action("[", true), Some(KeyAction::SpeedDown));
        assert_eq!(key_action("]", true), Some(KeyAction::SpeedUp));
        assert_eq!(key_action("\\", true), Some(KeyAction::SpeedNormal));
        assert_eq!(key_action("x", true), Some(KeyAction::SubtitleDelayUp));
        assert_eq!(key_action("?", false), Some(KeyAction::ToggleHelp));
        assert_eq!(key_action("j", true), Some(KeyAction::SeekBack10));
        assert_eq!(key_action("5", true), Some(KeyAction::SeekPercent(50)));
        assert_eq!(key_action("n", false), None);
    }


    #[test]
    fn echap_retour_hierarchique() {
        // Sous-vue d'abord, puis menu, panneau, plein écran, mini.
        assert_eq!(escape_action(true, true, true, true, true), EscapeAction::MenuBack);
        assert_eq!(escape_action(true, false, true, true, true), EscapeAction::CloseMenu);
        assert_eq!(escape_action(false, false, true, true, true), EscapeAction::ClosePanel);
        assert_eq!(escape_action(false, false, false, true, true), EscapeAction::ExitFullscreen);
        assert_eq!(escape_action(false, false, false, false, true), EscapeAction::ExitMini);
        assert_eq!(escape_action(false, false, false, false, false), EscapeAction::Nothing);
        assert!(should_resume_on_panel_return(true, true, false));
        assert!(!should_resume_on_panel_return(false, true, false));
        assert!(!should_resume_on_panel_return(true, false, false));
        assert!(!should_resume_on_panel_return(true, true, true));
    }

    #[test]
    fn caches_ram_bornes() {
        let get = |name: &str| MPV_OPTIONS.iter().find(|(n, _)| *n == name).map(|(_, v)| *v);
        assert_eq!(get("demuxer-max-bytes"), Some("32MiB"));
        assert_eq!(get("demuxer-max-back-bytes"), Some("8MiB"));
        assert_eq!(get("demuxer-readahead-secs"), Some("5"));
    }

    #[test]
    fn chapitres_et_passer_intro() {
        let chapters = vec![
            Chapter { start: 0.0, title: "Intro".into() },
            Chapter { start: 90.0, title: "Partie 1".into() },
            Chapter { start: 600.0, title: "Générique".into() },
        ];
        assert_eq!(current_chapter(&chapters, 45.0), Some(0));
        assert_eq!(current_chapter(&chapters, 100.0), Some(1));
        assert_eq!(skip_intro_target(&chapters, 45.0), Some(90.0));
        assert_eq!(skip_intro_target(&chapters, 100.0), None);
        assert_eq!(next_chapter_target(&chapters, 100.0), Some(600.0));
        assert_eq!(previous_chapter_target(&chapters, 100.0), 90.0);
        assert_eq!(previous_chapter_target(&chapters, 91.0), 0.0);
    }

    #[test]
    fn delais_bornes_et_libelles() {
        assert_eq!(delay_step(0.0, 0.1), 0.1);
        assert_eq!(delay_step(9.95, 0.1), 10.0);
        assert_eq!(delay_step(-10.0, -0.1), -10.0);
        assert_eq!(delay_label("Sous-titres", 0.0), "Sous-titres : aucun délai");
        assert_eq!(delay_value_label(0.0), "aucun délai");
        assert_eq!(delay_value_label(0.2), "+0,2 s");
        assert_eq!(delay_value_label(-1.5), "-1,5 s");
        assert!(delay_label("Audio", -0.2).contains("-0,2"));
        // Réglages 0.5.8 bornés, listes fermées.
        assert_eq!(subtitle_scale_step(1.6, 0.1), 1.6);
        assert_eq!(subtitle_scale_step(0.7, -0.1), 0.7);
        assert_eq!(subtitle_scale_step(f64::NAN, 0.1), 1.0);
        assert_eq!(subtitle_scale_label(1.2), "120 %");
        assert_eq!(valid_wheel_action("seek"), "seek");
        assert_eq!(valid_wheel_action("nimporte"), "volume");
        assert_eq!(valid_double_click_action("pause"), "pause");
        assert_eq!(valid_aspect_ratio("99:1"), "auto");
        assert_eq!(aspect_ratio_value("auto"), -1.0);
        assert_eq!(secondary_subtitle_id(&[None, Some(2), Some(3)], Some(2)), Some(3));
        assert_eq!(secondary_subtitle_id(&[None, Some(2)], Some(2)), None);
        // Image 0.6.1 : bornes prudentes, pas de 5, listes fermées.
        assert_eq!(image_value_step(50, 5), 50);
        assert_eq!(image_value_step(-50, -5), -50);
        assert_eq!(valid_image_value(7.0), 5);
        assert_eq!(valid_image_value(f64::NAN), 0);
        assert_eq!(sharpness_step(5, 1), 5);
        assert_eq!(sharpness_value(5), 1.5);
        assert_eq!(valid_tone_mapping("mobius"), "mobius");
        assert_eq!(valid_tone_mapping("nimporte"), "auto");
        assert_eq!(ImageSettings::default().sanitized(), ImageSettings::default());
    }

    #[test]
    fn episode_suivant_meme_serie() {
        let names = [
            "Ma.Serie.S01E01.mkv",
            "Ma.Serie.S01E03.mkv",
            "Ma.Serie.S01E02.mkv",
            "Autre.Serie.S01E02.mkv",
            "Ma.Serie.S02E01.mkv",
        ];
        assert_eq!(
            next_episode_name("Ma.Serie.S01E01.mkv", &names),
            Some("Ma.Serie.S01E02.mkv")
        );
        assert_eq!(
            next_episode_name("Ma.Serie.S01E03.mkv", &names),
            Some("Ma.Serie.S02E01.mkv")
        );
        assert_eq!(next_episode_name("Film.2026.mkv", &names), None);
    }

    #[test]
    fn appariement_sous_titres() {
        assert_eq!(subtitle_match_score("Film.2026", "Film.2026"), 100);
        assert_eq!(subtitle_match_score("Film.2026", "Film.2026.fr"), 90);
        assert_eq!(
            subtitle_match_score("Ma.Serie.S01E02", "Ma.Serie.S01E02.VOSTFR"),
            90
        );
        assert_eq!(subtitle_match_score("Film.2026", "Autre.Film"), 0);
        assert_eq!(subtitle_language_label("Film.2026.fr"), Some("Français"));
        assert_eq!(thumbnail_bucket(47.0), 40);
        assert_eq!(thumbnail_bucket(-1.0), 0);
    }
    #[test]
    fn horloge_et_sous_titre_en_tete() {
        assert_eq!(format_clock(0.0), "0:00");
        assert_eq!(format_clock(123.0), "2:03");
        assert_eq!(format_clock(3723.0), "1:02:03");
        assert_eq!(format_clock(-5.0), "0:00");
        assert_eq!(header_subtitle(Some("2026"), 6509.0), "2026 · 1 h 48");
        assert_eq!(header_subtitle(Some("2026"), 0.0), "2026");
        assert_eq!(header_subtitle(None, 2940.0), "49 min");
        assert_eq!(header_subtitle(None, 0.0), "");
        assert_eq!(library_status(0), "Aucune vidéo ici pour le moment.");
        assert_eq!(library_status(1), "1 vidéo");
        assert_eq!(library_status(12), "12 vidéos");
    }


    #[test]
    fn echelle_design_proportionnelle() {
        assert_eq!(design_scale(1512.0, 982.0), 1.0);
        assert_eq!(design_scale(1280.0, 760.0), 1.0);
        assert_eq!(design_scale(300.0, 372.0), 1.0);
        let k = design_scale(1920.0, 1080.0);
        assert!((k - 1.2698).abs() < 0.001, "k={k}");
        assert!((460.0 * k - 584.1).abs() < 0.5);
        assert!((360.0 * k - 457.1).abs() < 0.5);
        // Rx exact : 460k/1920 = 460/1512 = 30,4 %.
        assert!((460.0 * k / 1920.0 - 460.0 / 1512.0).abs() < 0.001);
        // Fenêtre large mais basse : borne hauteur 568.
        let k = design_scale(1920.0, 600.0);
        assert!((k - 600.0 / 568.0).abs() < 0.001, "k={k}");
        assert!(568.0 * k <= 600.0 + 0.01);
        assert_eq!(design_scale(2560.0, 1440.0), 1.38);
        assert_eq!(design_scale(3840.0, 2160.0), 1.38);
        // DPI 150 % : fenêtre logique 1280x720, k=1, le DPI
        // seul agrandit le physique (460 x 1,5 = 690).
        assert_eq!(design_scale(1280.0, 720.0), 1.0);
        // Bibliothèque : 2 colonnes au panneau défaut.
        assert_eq!(library_columns(320.0, 1.0, true), 2);
        assert_eq!(library_card_width(320.0, 1.0, 2), 152.0);
        let k = design_scale(1920.0, 1080.0);
        assert_eq!(library_columns(320.0 * k, k, true), 2);
        assert_eq!(library_columns(500.0 - 40.0, 1.0, true), 3);
        assert_eq!(library_columns(260.0, 1.0, true), 2);
        // Libellé navigation : 11k, jamais sous 11.
        assert!(11.0 * design_scale(1920.0, 1080.0) >= 11.0);
    }
}
