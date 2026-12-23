//! Vraies images locales de l'accueil (grande carte
//! Reprendre et cartes récents) : une image extraite du
//! film lui-même par le second libmpv muet des
//! miniatures de seek (`seek_thumbnails.rs`), jamais
//! une affiche réseau, jamais une image inventée.
//! Audio, flux et sources distantes gardent le
//! monogramme monochrome honnête. Batch séquentiel
//! basse priorité, cache mémoire borné, échecs
//! silencieux bornés : l'accueil ne bloque jamais.

use crate::seek_thumbnails::is_remote_source;

/// Cartes servies en un batch : la grande carte
/// Reprendre plus trois rangées de quatre récents,
/// ce que la grande fenêtre montre sans défiler.
pub const MAX_HOME_THUMBS: usize = 13;
/// Cache mémoire : 24 images 480×270 RGBA ≈ 12 Mio
/// au plus, borné aussi en octets côté interface.
pub const CACHE_MAX_ENTRIES: usize = 24;
pub const CACHE_MAX_BYTES: usize = 16 * 1024 * 1024;
/// Largeur de rendu : la grande carte fait ~530 px
/// de zone image, les cartes ~280 px ; 480 couvre
/// les deux sans gonfler la mémoire.
pub const RENDER_WIDTH_PX: u32 = 480;
/// Échecs mémorisés avant réarmement complet.
pub const FAILED_MAX: usize = 64;

/// Instant capturé : la position de reprise quand
/// elle existe (l'image dit où on s'est arrêté),
/// sinon 10 % de la durée (évite logos et générique
/// de début sans viser la fin). Durée inconnue :
/// 5 s, le seek exact échouera honnêtement si le
/// fichier est plus court.
pub fn capture_seconds(position_s: f64, duration_s: f64) -> f64 {
    if duration_s.is_finite() && duration_s > 10.0 {
        if position_s.is_finite()
            && position_s > 5.0
            && position_s < duration_s - 5.0
        {
            return position_s;
        }
        return (duration_s * 0.1).clamp(1.0, duration_s - 1.0);
    }
    if duration_s.is_finite() && duration_s > 2.0 {
        return duration_s * 0.5;
    }
    5.0
}

/// Éligible : vidéo locale seulement. `kind` est le
/// code interface (0 vidéo, 1 audio, 2 flux) ;
/// chemin vide, URL et UNC sont exclus même si le
/// code dit vidéo (défense en profondeur : aucune
/// image ne doit rouvrir une source distante).
pub fn eligible(kind: i32, path: &str) -> bool {
    kind == 0 && !path.trim().is_empty() && !is_remote_source(path)
}

/// Identité d'une image : chemin, taille et date de
/// modification du fichier. Même chemin remplacé par
/// un autre film = nouvelle identité, jamais
/// l'ancienne image sur le nouveau titre.
pub fn identity(path: &str, len: u64, mtime_nanos: u128) -> String {
    format!("{path}\u{1}{len}\u{1}{mtime_nanos}")
}

/// Image quasi noire (fondu, générique) : luminance
/// moyenne échantillonnée sous le seuil. Le batch
/// retente alors une fois 10 s plus loin plutôt que
/// de poser une carte noire sur l'accueil.
pub fn is_near_black(rgba: &[u8]) -> bool {
    if rgba.len() < 4 {
        return true;
    }
    let step = (rgba.len() / 4 / 1024).max(1);
    let mut sum: u64 = 0;
    let mut count: u64 = 0;
    for px in rgba.chunks_exact(4).step_by(step) {
        sum += (u64::from(px[0]) * 299
            + u64::from(px[1]) * 587
            + u64::from(px[2]) * 114)
            / 1000;
        count += 1;
    }
    count == 0 || sum / count < 8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instant_reprise_sinon_dix_pourcent() {
        assert_eq!(capture_seconds(2432.0, 6510.0), 2432.0);
        assert_eq!(capture_seconds(0.0, 6510.0), 651.0);
        assert_eq!(capture_seconds(6509.0, 6510.0), 651.0);
        assert_eq!(capture_seconds(f64::NAN, 6510.0), 651.0);
        assert_eq!(capture_seconds(0.0, 8.0), 4.0);
        assert_eq!(capture_seconds(0.0, 0.0), 5.0);
        assert_eq!(capture_seconds(0.0, f64::INFINITY), 5.0);
    }

    #[test]
    fn eligible_video_locale_seulement() {
        assert!(eligible(0, r"D:\Films\Clayface.mkv"));
        assert!(!eligible(1, r"D:\Musique\Zelda.mp3"));
        assert!(!eligible(2, "https://exemple.test/flux.m3u8"));
        assert!(!eligible(0, "https://exemple.test/film.mkv"));
        assert!(!eligible(0, r"\\nas\films\film.mkv"));
        assert!(!eligible(0, ""));
        assert!(!eligible(0, "   "));
    }

    #[test]
    fn image_noire_detectee() {
        assert!(is_near_black(&[0, 0, 0, 255].repeat(64)));
        assert!(is_near_black(&[]));
        assert!(!is_near_black(&[200, 180, 160, 255].repeat(64)));
        assert!(!is_near_black(&[10, 10, 10, 255].repeat(64)));
    }

    #[test]
    fn identite_change_si_fichier_remplace() {
        let a = identity(r"D:\Films\a.mkv", 100, 42);
        assert_eq!(a, identity(r"D:\Films\a.mkv", 100, 42));
        assert_ne!(a, identity(r"D:\Films\a.mkv", 101, 42));
        assert_ne!(a, identity(r"D:\Films\a.mkv", 100, 43));
        assert_ne!(a, identity(r"D:\Films\b.mkv", 100, 42));
    }
}
