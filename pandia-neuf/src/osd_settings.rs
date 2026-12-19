//! Réglages OSD façon IINA : messages à l'écran
//! activables, catégories courantes masquables, délai de
//! masquage et taille du texte.
//!
//! Limite honnête et voulue : couper l'OSD ne masque que
//! les messages courants (début/reprise, seek « Aller
//! à… »). Les erreurs et confirmations passent toujours :
//! c'est le seul canal de retour de Pandia, un échec ne
//! doit jamais devenir silencieux.

/// Catégorie d'un message OSD.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OsdCategory {
    /// Début de fichier / reprise de lecture.
    Start,
    /// Seek explicite (« Aller à… ») et sauts clavier.
    Seek,
    /// Volume et muet.
    Volume,
    /// Vitesse de lecture.
    Speed,
    /// Erreur, confirmation, tout le reste : toujours
    /// affiché, même OSD coupé.
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OsdSettings {
    pub enabled: bool,
    pub show_start: bool,
    pub show_seek: bool,
    pub show_volume: bool,
    pub show_speed: bool,
    /// Délai avant masquage, secondes (1 à 10).
    pub hide_delay_s: f64,
    /// Taille du texte OSD, px logiques avant facteur k
    /// (10 à 24 ; défaut 14, rendu historique inchangé).
    pub text_size: f64,
}

impl Default for OsdSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            show_start: true,
            show_seek: true,
            show_volume: true,
            show_speed: true,
            hide_delay_s: 3.0,
            text_size: 14.0,
        }
    }
}

impl OsdSettings {
    /// Valeurs venues des préférences, assainies : un
    /// fichier édité à la main ne doit ni figer l'OSD
    /// (délai énorme), ni le rendre illisible (texte
    /// minuscule ou géant), ni produire NaN/infini.
    pub fn sanitized(
        enabled: bool,
        show_start: bool,
        show_seek: bool,
        show_volume: bool,
        show_speed: bool,
        hide_delay_s: f64,
        text_size: f64,
    ) -> Self {
        let d = Self::default();
        Self {
            enabled,
            show_start,
            show_seek,
            show_volume,
            show_speed,
            hide_delay_s: if hide_delay_s.is_finite() {
                hide_delay_s.clamp(1.0, 10.0)
            } else {
                d.hide_delay_s
            },
            text_size: if text_size.is_finite() {
                text_size.clamp(10.0, 24.0)
            } else {
                d.text_size
            },
        }
    }

    pub fn should_show(&self, category: OsdCategory) -> bool {
        match category {
            OsdCategory::Other => true,
            OsdCategory::Start => self.enabled && self.show_start,
            OsdCategory::Seek => self.enabled && self.show_seek,
            OsdCategory::Volume => self.enabled && self.show_volume,
            OsdCategory::Speed => self.enabled && self.show_speed,
        }
    }

    /// Le message affiché depuis `elapsed_s` doit-il
    /// partir ? Borne incluse, délai assaini.
    pub fn expired(&self, elapsed_s: f64) -> bool {
        elapsed_s.is_finite() && elapsed_s >= self.hide_delay_s
    }
}

/// Fraction OSD volume : échelle Pandia 0..130, repère
/// 100 % à 100/130. Valeur aberrante = aucune barre.
pub fn volume_fraction(volume: f64, max_volume: f64) -> Option<f64> {
    let max = if max_volume.is_finite() { max_volume.clamp(50.0, 200.0) } else { 130.0 };
    volume.is_finite().then(|| volume.clamp(0.0, max) / max)
}
/// Fraction OSD vitesse : échelle logarithmique IINA
/// 0,25×..16× (log2 : -2..4, 1× au tiers).
pub fn speed_fraction(speed: f64) -> Option<f64> {
    (speed.is_finite() && speed > 0.0)
        .then(|| (speed.clamp(0.25, 16.0).log2() + 2.0) / 6.0)
}
/// Fraction OSD position, seulement si durée réelle.
pub fn position_fraction(position_s: f64, duration_s: f64) -> Option<f64> {
    (position_s.is_finite() && duration_s.is_finite() && duration_s > 0.0)
        .then(|| (position_s / duration_s).clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defauts_rendu_historique() {
        let s = OsdSettings::default();
        assert!(s.should_show(OsdCategory::Start));
        assert!(s.should_show(OsdCategory::Seek));
        assert!(s.should_show(OsdCategory::Other));
        assert_eq!(s.hide_delay_s, 3.0);
        assert_eq!(s.text_size, 14.0);
        assert!(!s.expired(2.9));
        assert!(s.expired(3.0));
    }

    #[test]
    fn osd_coupe_erreurs_toujours_visibles() {
        let s = OsdSettings::sanitized(false, true, true, true, true, 3.0, 14.0);
        assert!(!s.should_show(OsdCategory::Start));
        assert!(!s.should_show(OsdCategory::Seek));
        assert!(s.should_show(OsdCategory::Other));
    }

    #[test]
    fn categories_masquables_separement() {
        let s = OsdSettings::sanitized(true, false, true, true, true, 3.0, 14.0);
        assert!(!s.should_show(OsdCategory::Start));
        assert!(s.should_show(OsdCategory::Seek));
        let s = OsdSettings::sanitized(true, true, false, true, true, 3.0, 14.0);
        assert!(s.should_show(OsdCategory::Start));
        assert!(!s.should_show(OsdCategory::Seek));
    }

    #[test]
    fn valeurs_aberrantes_assainies() {
        let s = OsdSettings::sanitized(true, true, true, true, true, f64::NAN, f64::INFINITY);
        assert_eq!(s.hide_delay_s, 3.0);
        assert_eq!(s.text_size, 14.0);
        let s = OsdSettings::sanitized(true, true, true, true, true, 0.0, 2.0);
        assert_eq!(s.hide_delay_s, 1.0);
        assert_eq!(s.text_size, 10.0);
        let s = OsdSettings::sanitized(true, true, true, true, true, 999.0, 200.0);
        assert_eq!(s.hide_delay_s, 10.0);
        assert_eq!(s.text_size, 24.0);
        assert!(!s.expired(f64::NAN));
        assert!(s.expired(10.0));
    }

    #[test]
    fn progression_osd_bornee_et_honnete() {
        assert_eq!(volume_fraction(0.0,130.0), Some(0.0));
        assert_eq!(volume_fraction(130.0,130.0), Some(1.0));
        assert_eq!(volume_fraction(999.0,130.0), Some(1.0));
        assert_eq!(volume_fraction(f64::NAN,130.0), None);
        assert_eq!(volume_fraction(200.0,200.0), Some(1.0));
        assert_eq!(volume_fraction(80.0,50.0), Some(1.0));
        assert_eq!(volume_fraction(50.0,100.0), Some(0.5));
        assert!((speed_fraction(1.0).unwrap() - 1.0/3.0).abs() < 1e-12);
        assert!(speed_fraction(0.25).unwrap().abs() < 1e-12);
        assert!((speed_fraction(16.0).unwrap()-1.0).abs() < 1e-12);
        assert_eq!(speed_fraction(0.0), None);
        assert_eq!(position_fraction(30.0, 60.0), Some(0.5));
        assert_eq!(position_fraction(30.0, 0.0), None);
        let s = OsdSettings::sanitized(true, true, true, false, false, 3.0, 14.0);
        assert!(!s.should_show(OsdCategory::Volume));
        assert!(!s.should_show(OsdCategory::Speed));
        assert!(s.should_show(OsdCategory::Other));
    }
}
