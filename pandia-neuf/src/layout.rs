//! Proportions IINA -> Windows.
//! 1 pt macOS = 1 px logique Slint ; le DPI Windows (S) est
//! appliqué par Slint, jamais remultiplié ici (pas de double
//! scaling). Le facteur `k` ne corrige que la proportion du
//! viewport : référence Mac 1512, borné [1.00, 1.38].
//! Chez Redouane (1920) : k = 1.27, barre 460 -> 584 (~30,4 %).

pub const OSC_TARGET_W: f32 = 460.0;
pub const OSC_H: f32 = 67.0;
pub const OSC_MIN_W: f32 = 200.0;
pub const OSC_RADIUS: f32 = 12.0;
pub const TITLE_H: f32 = 40.0;
pub const SIDEBAR_W: f32 = 360.0;
pub const SIDEBAR_MIN: f32 = 300.0;
pub const SIDEBAR_MAX: f32 = 500.0;
pub const WELCOME_W: f32 = 560.0;
pub const WELCOME_H: f32 = 440.0;
pub const HISTORY_W: f32 = 800.0;
pub const HISTORY_H: f32 = 600.0;
pub const SETTINGS_W: f32 = 600.0;
pub const SETTINGS_H: f32 = 480.0;
pub const MINI_W: f32 = 300.0;
const REF_W: f32 = 1512.0;

pub fn proportion_k(window_w: f32) -> f32 {
    if !window_w.is_finite() || window_w <= 0.0 {
        return 1.0;
    }
    (window_w / REF_W).clamp(1.0, 1.38)
}

/// Largeur OSC : cible IINA × k, resserrée seulement si la
/// fenêtre l'exige (marge 16 px logiques de chaque côté).
pub fn osc_width(window_w: f32) -> f32 {
    let target = OSC_TARGET_W * proportion_k(window_w);
    target.min((window_w - 32.0).max(OSC_MIN_W.min(window_w.max(0.0))))
}

pub fn sidebar_width(requested: f32) -> f32 {
    if requested.is_finite() { requested.clamp(SIDEBAR_MIN, SIDEBAR_MAX) } else { SIDEBAR_W }
}

/// Simulation DPI Windows : Slint convertit logique->physique
/// avec S (1.00/1.25/1.50/2.00) ; k (proportion viewport)
/// s'applique AVANT, en logique, jamais remultiplié par S.
/// Retourne (largeur OSC logique, largeur OSC physique).
pub fn osc_physical(window_logical_w: f32, scale: f32) -> (f32, f32) {
    let logical = osc_width(window_logical_w);
    let s = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    (logical, logical * s)
}

/// Zones OSC relevées cahier : volume 108 + centre 120 +
/// outils 96 + paddings 24 = 348 <= cible 460 (le reste =
/// respirations flexibles). Vérifié par test.
pub const OSC_ZONES_SUM: f32 = 108.0 + 120.0 + 96.0 + 24.0;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn k_chez_redouane() {
        assert!((proportion_k(1920.0) - 1.2698).abs() < 0.001);
        assert!((osc_width(1920.0) - 584.1).abs() < 1.0);
        // ~30,4 % de la largeur, proportion IINA, pas 48 % rêve.
        assert!((osc_width(1920.0) / 1920.0 - 0.304).abs() < 0.005);
    }
    #[test]
    fn k_bornes() {
        assert_eq!(proportion_k(800.0), 1.0);
        assert_eq!(proportion_k(5120.0), 1.38);
        assert_eq!(proportion_k(f32::NAN), 1.0);
    }
    #[test]
    fn osc_petite_fenetre() {
        assert!(osc_width(500.0) <= 468.0);
        assert!(osc_width(300.0) <= 300.0);
    }
    #[test]
    fn dpi_simulation_sans_double_scaling() {
        // Fenêtre logique 1920 à tout DPI : k inchangé, seule
        // la taille physique suit S.
        for (scale, phys) in [(1.0, 584.1), (1.25, 730.2), (1.5, 876.2), (2.0, 1168.3)] {
            let (logical, physical) = osc_physical(1920.0, scale);
            assert!((logical - 584.1).abs() < 1.0, "logique {logical}");
            assert!((physical - phys).abs() < 1.5, "physique {physical} vs {phys}");
        }
        // Écran 1920 physique à 150 % : fenêtre logique 1280,
        // k=1, barre logique 460, physique 690 (jamais 460*k*S
        // avec k calculé sur le physique).
        let (logical, physical) = osc_physical(1280.0, 1.5);
        assert!((logical - 460.0).abs() < 0.1);
        assert!((physical - 690.0).abs() < 0.1);
    }
    #[test]
    fn zones_osc_tiennent_dans_cible() {
        assert!(OSC_ZONES_SUM <= OSC_TARGET_W);
        assert_eq!(OSC_ZONES_SUM, 348.0);
    }
    #[test]
    fn sidebar_bornee() {
        assert_eq!(sidebar_width(200.0), 300.0);
        assert_eq!(sidebar_width(900.0), 500.0);
        assert_eq!(sidebar_width(360.0), 360.0);
    }
}
