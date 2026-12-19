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
    pub metrics_line: String,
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

/// Ligne de mesures générée par `metrics::summary()` : elle
/// contient légitimement `img/s` et `n/d`, donc le rejet
/// anti-chemin de `clean()` la tuerait toujours. Ici on
/// n'accepte que la forme connue : pas de `\\`, pas de `=`
/// ni `_` (aucun identifiant), pas de chemin absolu.
fn clean_metrics(value: &str) -> Option<String> {
    let one_line: String = value
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let t = one_line.trim();
    if t.is_empty()
        || t.starts_with('/')
        || t.contains('\\')
        || t.contains('=')
        || t.contains('_')
        || t.contains(":/")
        || !t.contains("img/s")
    {
        return None;
    }
    Some(t.chars().take(120).collect())
}

/// Texte de diagnostic dans la langue courante.
pub fn report(facts: &Facts, lang_en: bool) -> String {
    let version = clean(&facts.version).unwrap_or_else(|| "?".into());
    let os = clean(&facts.os).unwrap_or_else(|| "?".into());
    let arch = clean(&facts.arch).unwrap_or_else(|| "?".into());
    let hwdec = facts.hwdec_current.as_deref().and_then(clean_hwdec);
    let metrics = clean_metrics(&facts.metrics_line);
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
        let metrics = metrics.as_deref().unwrap_or("n/a");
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
             Rendering: {metrics}\n\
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
        let metrics = metrics.as_deref().unwrap_or("n/d");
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
             Rendu : {metrics}\n\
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
            metrics_line: "images 10 · 24.0 img/s".into(),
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
        assert!(r.contains("24.0 img/s"), "mesures présentes : {r}");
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
        f.metrics_line = "/home/quelquun/film.mkv".into();
        let r = report(&f, false);
        assert!(!r.contains("quelquun"));
        assert!(!r.contains("secret"));
        assert!(r.contains("hwdec-current) : inconnu"));
        assert!(r.contains("Rendu : n/d"));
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
        assert_eq!(r.lines().count(), 10);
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
    fn mesures_avec_identifiant_rejetees() {
        let mut f = facts();
        f.metrics_line = "images 1 · 1.0 img/s · user_id=42".into();
        assert!(report(&f, false).contains("Rendu : n/d"));
    }
}
