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

/// Le fichier a-t-il une extension vidéo connue ? (casse ignorée)
pub fn is_supported_video(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| VIDEO_EXTENSIONS.iter().any(|v| v.eq_ignore_ascii_case(e)))
        .unwrap_or(false)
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
                && VIDEO_EXTENSIONS.iter().any(|v| v.eq_ignore_ascii_case(ext)) =>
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
    ExitFullscreenOrMenu,
    SpeedDown,
    SpeedUp,
    SpeedNormal,
}

pub fn key_action(key: &str, playing: bool) -> Option<KeyAction> {
    // Ouvrir, plein écran et Échap marchent aussi sans vidéo ;
    // le reste exige un film chargé.
    match key {
        "o" | "O" => return Some(KeyAction::OpenFile),
        "," => return Some(KeyAction::OpenSettings),
        "f" | "F" => return Some(KeyAction::ToggleFullscreen),
        "escape" => return Some(KeyAction::ExitFullscreenOrMenu),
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
        "[" => Some(KeyAction::SpeedDown),
        "]" => Some(KeyAction::SpeedUp),
        "\\" => Some(KeyAction::SpeedNormal),
        _ => None,
    }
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
        assert_eq!(key_action(",", false), Some(KeyAction::OpenSettings));
        assert_eq!(key_action("F", true), Some(KeyAction::ToggleFullscreen));
        assert_eq!(key_action("escape", true), Some(KeyAction::ExitFullscreenOrMenu));
        assert_eq!(key_action("space", false), None); // sans vidéo : pas de pause
        assert_eq!(key_action("f", false), Some(KeyAction::ToggleFullscreen));
        assert_eq!(key_action("o", false), Some(KeyAction::OpenFile));
        assert_eq!(key_action("escape", false), Some(KeyAction::ExitFullscreenOrMenu));
        assert_eq!(key_action("[", true), Some(KeyAction::SpeedDown));
        assert_eq!(key_action("]", true), Some(KeyAction::SpeedUp));
        assert_eq!(key_action("\\", true), Some(KeyAction::SpeedNormal));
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
