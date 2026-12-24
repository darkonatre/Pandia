//! Diagnostic copiable pour le support (distribuable) :
//! Aide > Copier les informations de diagnostic produit un
//! texte complet mais sans donnée personnelle : aucun chemin
//! de fichier, aucun nom d'utilisateur, aucun titre de média.
//! Seulement des faits techniques utiles sur un autre PC :
//! version, système, copie installée ou non, moteur libmpv
//! chargé ou non, décodage matériel courant, média ouvert,
//! mesures de rendu. Module pur, testable hors interface.

/// Faits collectés par l'appelant (main.rs) au moment du clic.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub version: String,
    pub os: String,
    pub arch: String,
    /// `None` = indéterminable (hors Windows, exe illisible).
    pub installed_copy: Option<bool>,
    /// Code d'origine des données : "portable", "profile" ou
    /// "override" (liste blanche ici, jamais un chemin).
    pub data_mode: Option<String>,
    /// `None` = emprunt indisponible, pas « absent ».
    pub engine_loaded: Option<bool>,
    /// Valeur brute `hwdec-current` de libmpv, assainie ici.
    pub hwdec_current: Option<String>,
    /// `None` = état indéterminable au moment du clic.
    pub media_open: Option<bool>,
    /// Code veille de `power::WakeRequest::code`
    /// ("none"/"system"/"display", liste blanche ici).
    pub wake_request: Option<String>,
    /// Mesures réelles typées (metrics::PerfSnapshot + compteurs
    /// libmpv lus au clic) : aucun texte libre, donc aucun
    /// chemin ni identifiant ne peut entrer dans le rapport.
    pub performance: Option<PerfFacts>,
}

/// Mesures de performance au moment du clic. Tous les champs
/// sont optionnels : indéterminable dit honnêtement, jamais
/// un zéro inventé.
#[derive(Clone, Copy, Debug, Default)]
pub struct PerfFacts {
    pub uptime_s: f64,
    pub renders: u64,
    pub render_fps: f64,
    pub render_avg_ms: Option<f64>,
    pub render_p95_ms: Option<f64>,
    pub render_max_ms: Option<f64>,
    /// Frame time p95 (intervalle entre rendus actifs).
    pub frame_interval_p95_ms: Option<f64>,
    pub frame_interval_max_ms: Option<f64>,
    pub long_frame_percent: Option<f64>,
    pub frame_intervals: u64,
    pub long_frames: u64,
    pub stall_frames: u64,
    pub frame_drops: Option<i64>,
    pub frame_drops_peak: Option<i64>,
    /// `decoder-frame-drop-count` libmpv.
    pub decoder_drops: Option<i64>,
    /// `mistimed-frame-count` libmpv.
    pub mistimed_frames: Option<i64>,
    /// Fps vidéo estimé libmpv (`estimated-vf-fps`).
    pub video_fps: Option<f64>,
    pub ram_mb: Option<f64>,
    pub ram_peak_mb: Option<f64>,
    /// CPU du processus en % d'un cœur.
    pub cpu_percent: Option<f64>,
}

/// Nombre assaini pour le rapport : fini, borné, sinon None.
fn sane(value: Option<f64>, max: f64) -> Option<f64> {
    value.filter(|v| v.is_finite() && *v >= 0.0).map(|v| v.min(max))
}

fn sane_count(value: Option<i64>) -> Option<i64> {
    value.filter(|v| *v >= 0).map(|v| v.min(1_000_000_000))
}

/// Deux lignes Performance/Images, FR ou EN, que des nombres.
fn perf_lines(perf: Option<&PerfFacts>, lang_en: bool) -> (String, String) {
    let na = if lang_en { "n/a" } else { "n/d" };
    let Some(p) = perf else {
        return (na.into(), na.into());
    };
    let mb = |v: Option<f64>| sane(v, 1_048_576.0).map(|x| format!("{x:.0} Mo"));
    let ms = |v: Option<f64>| sane(v, 60_000.0).map(|x| format!("{x:.2} ms"));
    let count = |v: Option<i64>| sane_count(v).map(|x| x.to_string());
    let ram = mb(p.ram_mb).unwrap_or_else(|| na.into());
    let ram_peak = mb(p.ram_peak_mb).unwrap_or_else(|| na.into());
    let cpu = sane(p.cpu_percent, 6400.0)
        .map(|x| if lang_en { format!("{x:.0} % of one core") } else { format!("{x:.0} % d'un cœur") })
        .unwrap_or_else(|| na.into());
    let uptime = sane(Some(p.uptime_s), 31_536_000.0).unwrap_or(0.0);
    let performance = if lang_en {
        format!("RAM {ram} (peak {ram_peak}) · CPU {cpu} · session {uptime:.0} s")
    } else {
        format!("RAM {ram} (pic {ram_peak}) · CPU {cpu} · session {uptime:.0} s")
    };
    let render_fps = sane(Some(p.render_fps), 1000.0).unwrap_or(0.0);
    let video_fps = sane(p.video_fps, 1000.0)
        .map(|x| format!("{x:.1}"))
        .unwrap_or_else(|| na.into());
    let avg = ms(p.render_avg_ms).unwrap_or_else(|| na.into());
    let p95 = ms(p.render_p95_ms).unwrap_or_else(|| na.into());
    let max = ms(p.render_max_ms).unwrap_or_else(|| na.into());
    let frame_p95 = ms(p.frame_interval_p95_ms).unwrap_or_else(|| na.into());
    let frame_max = ms(p.frame_interval_max_ms).unwrap_or_else(|| na.into());
    let long_pct = sane(p.long_frame_percent, 100.0)
        .map(|x| format!("{x:.1} %"))
        .unwrap_or_else(|| na.into());
    let long_frames = p.long_frames.min(1_000_000_000);
    let stall_frames = p.stall_frames.min(1_000_000_000);
    let frame_intervals = p.frame_intervals.min(1_000_000_000);
    let drops = count(p.frame_drops).unwrap_or_else(|| na.into());
    let drops_peak = count(p.frame_drops_peak).unwrap_or_else(|| na.into());
    let decoder = count(p.decoder_drops).unwrap_or_else(|| na.into());
    let mistimed = count(p.mistimed_frames).unwrap_or_else(|| na.into());
    let renders = p.renders.min(1_000_000_000);
    let images = if lang_en {
        format!(
            "video {video_fps} fps (estimated) · UI renders {render_fps:.1}/s ({renders} total) · render avg {avg} p95 {p95} max {max} · frame p95 {frame_p95} max {frame_max} · long frames {long_frames}/{frame_intervals} ({long_pct}) (stalls {stall_frames}) · dropped frames {drops} (session peak {drops_peak}, decoder {decoder}, mistimed {mistimed})"
        )
    } else {
        format!(
            "vidéo {video_fps} img/s (estimées) · rendus interface {render_fps:.1}/s ({renders} au total) · rendu moy {avg} p95 {p95} max {max} · frame p95 {frame_p95} max {frame_max} · images longues {long_frames}/{frame_intervals} ({long_pct}) (blocages {stall_frames}) · images perdues {drops} (pic session {drops_peak}, décodeur {decoder}, en retard {mistimed})"
        )
    };
    (performance, images)
}

/// Assainit une valeur venue du moteur ou des mesures :
/// une seule ligne, longueur bornée, jamais de chemin
/// (un séparateur de chemin fait rejeter la valeur entière,
/// plutôt que de risquer un nom d'utilisateur copié).
fn clean(value: &str) -> Option<String> {
    let one_line: String = value
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let trimmed = one_line.trim();
    if trimmed.is_empty() || trimmed.contains('\\') || trimmed.contains('/') {
        return None;
    }
    Some(trimmed.chars().take(120).collect())
}

/// `hwdec-current` de libmpv est une énumération ; toute
/// valeur hors liste blanche devient « autre », jamais le
/// texte brut (aucun modèle de GPU ne peut fuiter).
fn clean_hwdec(value: &str) -> Option<String> {
    const KNOWN: &[&str] = &[
        "no", "d3d11va", "d3d11va-copy", "dxva2", "dxva2-copy",
        "vaapi", "vaapi-copy", "nvdec", "nvdec-copy", "cuda",
        "cuda-copy", "videotoolbox", "videotoolbox-copy",
        "mediacodec", "mediacodec-copy", "vulkan", "vulkan-copy",
        "drm", "drm-copy", "mmal", "mmal-copy", "rkmpp",
    ];
    let v = clean(value)?.to_ascii_lowercase();
    Some(if KNOWN.contains(&v.as_str()) { v } else { "autre".into() })
}


/// Texte de diagnostic dans la langue courante.
pub fn report(facts: &Facts, lang_en: bool) -> String {
    let version = clean(&facts.version).unwrap_or_else(|| "?".into());
    let os = clean(&facts.os).unwrap_or_else(|| "?".into());
    let arch = clean(&facts.arch).unwrap_or_else(|| "?".into());
    let hwdec = facts.hwdec_current.as_deref().and_then(clean_hwdec);
    let (performance, images) = perf_lines(facts.performance.as_ref(), lang_en);
    let wake_request = facts.wake_request.as_deref().and_then(|m| match m {
        "none" | "system" | "display" => Some(m),
        _ => None,
    });
    let data_mode = facts.data_mode.as_deref().and_then(|m| match m {
        "portable" | "profile" | "override" => Some(m),
        _ => None,
    });
    if lang_en {
        let installed = match facts.installed_copy {
            Some(true) => "installed copy",
            Some(false) => "not the installed copy (portable/dev)",
            None => "unknown",
        };
        let engine = match facts.engine_loaded { Some(true) => "loaded", Some(false) => "NOT loaded", None => "unknown" };
        let hwdec = hwdec.as_deref().unwrap_or("unknown");
        let media = match facts.media_open { Some(true) => "yes", Some(false) => "no", None => "unknown" };
        let wake = match wake_request {
            Some("display") => "display and system kept awake",
            Some("system") => "system kept awake, display free",
            Some("none") => "none (normal idle sleep)",
            _ => "unknown",
        };
        let data = match data_mode {
            Some("portable") => "portable (beside the executable)",
            Some("profile") => "user profile",
            Some("override") => "explicit override",
            _ => "unknown",
        };
        format!(
            "Pandia {version} diagnostic\n\
             System: {os} ({arch})\n\
             Copy: {installed}\n\
             Data: {data}\n\
             libmpv engine: {engine}\n\
             Hardware decoding (hwdec-current): {hwdec}\n\
             Media open: {media}\n\
             Wake request: {wake}\n\
             Performance: {performance}\n\
             Frames: {images}\n\
             No file path or personal data is included."
        )
    } else {
        let installed = match facts.installed_copy {
            Some(true) => "copie installée",
            Some(false) => "pas la copie installée (portable/dev)",
            None => "inconnu",
        };
        let engine = match facts.engine_loaded { Some(true) => "chargé", Some(false) => "NON chargé", None => "inconnu" };
        let hwdec = hwdec.as_deref().unwrap_or("inconnu");
        let media = match facts.media_open { Some(true) => "oui", Some(false) => "non", None => "inconnu" };
        let wake = match wake_request {
            Some("display") => "écran et système gardés éveillés",
            Some("system") => "système gardé éveillé, écran libre",
            Some("none") => "aucune (veille d'inactivité normale)",
            _ => "inconnue",
        };
        let data = match data_mode {
            Some("portable") => "portables (à côté de l'exécutable)",
            Some("profile") => "profil utilisateur",
            Some("override") => "surcharge explicite",
            _ => "inconnu",
        };
        format!(
            "Diagnostic Pandia {version}\n\
             Système : {os} ({arch})\n\
             Copie : {installed}\n\
             Données : {data}\n\
             Moteur libmpv : {engine}\n\
             Décodage matériel (hwdec-current) : {hwdec}\n\
             Média ouvert : {media}\n\
             Veille inhibée : {wake}\n\
             Performance : {performance}\n\
             Images : {images}\n\
             Aucun chemin de fichier ni donnée personnelle inclus."
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> Facts {
        Facts {
            version: "0.1.0".into(),
            os: "windows".into(),
            arch: "x86_64".into(),
            installed_copy: Some(true),
            data_mode: Some("portable".into()),
            engine_loaded: Some(true),
            hwdec_current: Some("d3d11va".into()),
            media_open: Some(true),
            wake_request: Some("display".into()),
            performance: Some(PerfFacts {
                uptime_s: 120.0,
                renders: 2880,
                render_fps: 24.0,
                render_avg_ms: Some(1.25),
                render_p95_ms: Some(3.5),
                render_max_ms: Some(9.0),
                frame_interval_p95_ms: Some(8.5),
                frame_interval_max_ms: Some(42.0),
                long_frame_percent: Some(0.2),
                frame_intervals: 2000,
                long_frames: 3,
                stall_frames: 1,
                frame_drops: Some(2),
                frame_drops_peak: Some(5),
                decoder_drops: Some(0),
                mistimed_frames: Some(1),
                video_fps: Some(23.976),
                ram_mb: Some(310.0),
                ram_peak_mb: Some(420.0),
                cpu_percent: Some(35.0),
            }),
        }
    }

    #[test]
    fn rapport_fr_complet() {
        let r = report(&facts(), false);
        assert!(r.contains("Diagnostic Pandia 0.1.0"));
        assert!(r.contains("windows (x86_64)"));
        assert!(r.contains("copie installée"));
        assert!(r.contains("Données : portables"));
        assert!(r.contains("Moteur libmpv : chargé"));
        assert!(r.contains("d3d11va"));
        assert!(r.contains("Média ouvert : oui"));
        assert!(r.contains("Veille inhibée : écran et système gardés éveillés"));
        assert!(r.contains("RAM 310 Mo (pic 420 Mo)"), "RAM : {r}");
        assert!(r.contains("CPU 35 % d'un cœur"));
        assert!(r.contains("vidéo 24.0 img/s (estimées)"));
        assert!(r.contains("rendus interface 24.0/s (2880 au total)"));
        assert!(r.contains("p95 3.50 ms"));
        assert!(r.contains("frame p95 8.50 ms max 42.00 ms"), "{r}");
        assert!(r.contains("images longues 3/2000 (0.2 %)"), "{r}");
        assert!(r.contains("(blocages 1)"), "{r}");
        assert!(r.contains("images perdues 2 (pic session 5, décodeur 0, en retard 1)"));
    }

    #[test]
    fn rapport_en_et_moteur_absent() {
        let mut f = facts();
        f.installed_copy = Some(false);
        f.engine_loaded = Some(false);
        f.hwdec_current = None;
        f.media_open = Some(false);
        let r = report(&f, true);
        assert!(r.contains("not the installed copy"));
        assert!(r.contains("libmpv engine: NOT loaded"));
        assert!(r.contains("hwdec-current): unknown"));
        assert!(r.contains("Media open: no"));
        assert!(r.contains("Wake request: display and system kept awake"));
    }

    #[test]
    fn aucun_chemin_ni_donnee_personnelle() {
        let mut f = facts();
        f.hwdec_current = Some(r"C:\Users\quelquun\secret".into());
        let r = report(&f, false);
        assert!(!r.contains("quelquun"));
        assert!(!r.contains("secret"));
        assert!(r.contains("hwdec-current) : inconnu"));

    }

    #[test]
    fn valeurs_vides_et_controles_assainis() {
        let mut f = facts();
        f.version = "  ".into();
        f.hwdec_current = Some("no\ninjecte".into());
        f.installed_copy = None;
        let r = report(&f, false);
        assert!(r.contains("Diagnostic Pandia ?"));
        assert!(r.contains("Copie : inconnu"));
        assert!(!r.contains("no\ninjecte"));
        assert_eq!(r.lines().count(), 11);
    }
    #[test]
    fn hwdec_hors_liste_devient_autre_sans_fuite() {
        let mut f = facts();
        f.hwdec_current = Some("vaapi (Intel HD Graphics 620)".into());
        let r = report(&f, false);
        assert!(!r.contains("Intel"));
        assert!(r.contains("hwdec-current) : autre"));
        f.hwdec_current = Some("D3D11VA".into());
        assert!(report(&f, false).contains("d3d11va"));
    }

    #[test]
    fn etats_indeterminables_dits_honnetement() {
        let mut f = facts();
        f.engine_loaded = None;
        f.media_open = None;
        let r = report(&f, false);
        assert!(r.contains("Moteur libmpv : inconnu"));
        assert!(r.contains("Média ouvert : inconnu"));
    }

    #[test]
    fn mesures_absurdes_assainies() {
        let mut f = facts();
        f.performance = Some(PerfFacts {
            uptime_s: f64::NAN,
            renders: u64::MAX,
            render_fps: f64::INFINITY,
            render_avg_ms: Some(-1.0),
            frame_drops: Some(-3),
            ram_mb: Some(f64::NAN),
            cpu_percent: Some(1e9),
            ..PerfFacts::default()
        });
        let r = report(&f, false);
        assert!(!r.contains("NaN") && !r.contains("inf"), "{r}");
        assert!(r.contains("RAM n/d (pic n/d)"));
        assert!(r.contains("CPU 6400 % d'un cœur"), "borné : {r}");
        assert!(r.contains("images perdues n/d"));
        f.performance = None;
        let r = report(&f, false);
        assert!(r.contains("Performance : n/d"));
        assert!(r.contains("Images : n/d"));
    }
}
