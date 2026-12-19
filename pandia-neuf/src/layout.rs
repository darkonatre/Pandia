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

/// Facteur `k` assaini pour les conversions du glisser :
/// même domaine que `proportion_k`, jamais de division par
/// zéro ni de facteur aberrant venu de l'interface.
fn sidebar_k(k: f32) -> f32 {
    if k.is_finite() { k.clamp(1.0, 1.38) } else { 1.0 }
}

/// Largeur affichée de la sidebar (px logiques) : réglage
/// × k, plafonnée à 90 % de la fenêtre, comme dans
/// `ui/app.slint`. Le plafond ne modifie jamais le réglage.
pub fn sidebar_display_width(setting: f32, k: f32, window_w: f32) -> f32 {
    if !window_w.is_finite() || window_w <= 0.0 {
        return 0.0;
    }
    (sidebar_width(setting) * sidebar_k(k)).min(window_w * 0.9)
}

/// Nouvelle valeur du réglage `interface.sidebar_width`
/// pendant/après un glisser du bord gauche, en unités de
/// réglage (300–500, arrondie au px). `delta_px` est le
/// déplacement horizontal du pointeur en px logiques depuis
/// le début du glisser (négatif = vers la gauche = plus
/// large) ; divisé par `k` car l'affichage vaut réglage × k.
///
/// Plafond fenêtre : on ne peut pas élargir au-delà de ce
/// que la fenêtre affiche (90 % / k), donc aucune valeur
/// invisible n'est persistée. Mais si le réglage de départ
/// dépasse déjà ce plafond (petite fenêtre), il n'est pas
/// écrasé au plafond : rétrécir suit le pointeur depuis la
/// valeur de départ, élargir ne dépasse pas le départ.
/// Fenêtre si étroite que même le minimum 300 est plafonné
/// à l'écran (carré musique 300) : glisser inerte, valeur
/// de départ rendue telle quelle, rien d'invisible persisté.
pub fn sidebar_drag_width(start: f32, delta_px: f32, k: f32, window_w: f32) -> f32 {
    sidebar_drag_width_side(start, delta_px, k, window_w, false)
}

/// Même glisser, sidebar à gauche façon IINA (panneau
/// Layout, position gauche/droite) : le bord libre est à
/// droite du panneau, tirer vers la droite élargit — signe
/// du delta inversé, toutes les autres bornes identiques
/// (conversion k, plafond 90 % sans écrasement, carré
/// musique inerte).
pub fn sidebar_drag_width_side(
    start: f32,
    delta_px: f32,
    k: f32,
    window_w: f32,
    left: bool,
) -> f32 {
    let delta_px = if left { -delta_px } else { delta_px };
    let start = sidebar_width(start);
    if !delta_px.is_finite() || !window_w.is_finite() || window_w <= 0.0 {
        return start;
    }
    let k = sidebar_k(k);
    let cap = (window_w * 0.9 / k).floor();
    if cap < SIDEBAR_MIN {
        return start;
    }
    let upper = cap.min(SIDEBAR_MAX).max(start);
    (start - delta_px / k).round().clamp(SIDEBAR_MIN, upper)
}

/// Zone vidéo restante sidebar ouverte : (x, largeur) en
/// px logiques. Droite : la zone part de 0 et se resserre ;
/// gauche : elle commence après le panneau. Fermée ou
/// fenêtre invalide : fenêtre entière (0 si invalide).
/// Même formule d'affichage que l'interface
/// (`min(réglage × k, 90 % fenêtre)`), source unique pour
/// OSC dockée/flottante, bulle seek et heure plein écran.
pub fn video_zone(
    window_w: f32,
    sidebar_setting: f32,
    k: f32,
    panel_open: bool,
    left: bool,
) -> (f32, f32) {
    if !window_w.is_finite() || window_w <= 0.0 {
        return (0.0, 0.0);
    }
    if !panel_open {
        return (0.0, window_w);
    }
    let sidebar = sidebar_display_width(sidebar_setting, k, window_w);
    if left {
        (sidebar, (window_w - sidebar).max(0.0))
    } else {
        (0.0, (window_w - sidebar).max(0.0))
    }
}

/// Double-clic sur le bord : retour à la largeur IINA de
/// départ, indépendamment de la fenêtre (l'affichage reste
/// plafonné à 90 % si elle est petite, le réglage vaut 360).
pub fn sidebar_reset_width() -> f32 {
    SIDEBAR_W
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
        assert_eq!(sidebar_width(f32::NAN), 360.0);
    }
    #[test]
    fn sidebar_glisser_conversion_k_et_bornes() {
        // Chez Redouane : fenêtre 1920, k 1,27. Glisser de
        // 127 px vers la gauche = +100 unités de réglage.
        assert_eq!(sidebar_drag_width(360.0, -127.0, 1.27, 1920.0), 460.0);
        assert_eq!(sidebar_drag_width(360.0, 63.5, 1.27, 1920.0), 310.0);
        // Bornes 300-500 en unités de réglage, quel que soit k.
        assert_eq!(sidebar_drag_width(360.0, -10_000.0, 1.27, 1920.0), 500.0);
        assert_eq!(sidebar_drag_width(360.0, 10_000.0, 1.27, 1920.0), 300.0);
        // Arrondi au px de réglage, départ aberrant assaini.
        assert_eq!(sidebar_drag_width(360.0, -10.0, 1.27, 1920.0), 368.0);
        assert_eq!(sidebar_drag_width(f32::NAN, 0.0, 1.0, 1920.0), 360.0);
        assert_eq!(sidebar_drag_width(360.0, f32::NAN, 1.0, 1920.0), 360.0);
        assert_eq!(sidebar_drag_width(360.0, -50.0, f32::NAN, 1920.0), 410.0);
        assert_eq!(sidebar_drag_width(360.0, -50.0, 0.0, 1920.0), 410.0);
    }
    #[test]
    fn sidebar_glisser_plafond_fenetre_sans_ecrasement() {
        // Fenêtre 500, k 1 : plafond affichage 450. Élargir
        // depuis 360 s'arrête à 450, jamais 500 invisible.
        assert_eq!(sidebar_drag_width(360.0, -500.0, 1.0, 500.0), 450.0);
        assert_eq!(sidebar_display_width(500.0, 1.0, 500.0), 450.0);
        // Départ 460 déjà au-dessus du plafond 360 (fenêtre
        // 400) : un micro-glisser ne persiste pas 360 écrasé,
        // rétrécir suit le pointeur, élargir ne dépasse pas
        // le départ invisible.
        assert_eq!(sidebar_drag_width(460.0, 0.0, 1.0, 400.0), 460.0);
        assert_eq!(sidebar_drag_width(460.0, 20.0, 1.0, 400.0), 440.0);
        assert_eq!(sidebar_drag_width(460.0, -20.0, 1.0, 400.0), 460.0);
        // Carré musique 300 : plafond 270 < minimum 300,
        // glisser inerte, le réglage 460 survit intact.
        assert_eq!(sidebar_drag_width(460.0, 100.0, 1.0, 300.0), 460.0);
        assert_eq!(sidebar_drag_width(460.0, -100.0, 1.0, 300.0), 460.0);
        assert_eq!(sidebar_display_width(460.0, 1.0, 300.0), 270.0);
        // Fenêtre aberrante : départ inchangé.
        assert_eq!(sidebar_drag_width(420.0, -50.0, 1.0, 0.0), 420.0);
        assert_eq!(sidebar_drag_width(420.0, -50.0, 1.0, f32::NAN), 420.0);
        assert_eq!(sidebar_display_width(420.0, 1.0, f32::NAN), 0.0);
    }
    #[test]
    fn sidebar_gauche_glisser_miroir() {
        // Gauche : tirer le bord droit vers la droite
        // élargit, vers la gauche rétrécit, mêmes bornes.
        assert_eq!(sidebar_drag_width_side(360.0, 127.0, 1.27, 1920.0, true), 460.0);
        assert_eq!(sidebar_drag_width_side(360.0, -63.5, 1.27, 1920.0, true), 310.0);
        assert_eq!(sidebar_drag_width_side(360.0, 10_000.0, 1.27, 1920.0, true), 500.0);
        assert_eq!(sidebar_drag_width_side(360.0, -10_000.0, 1.27, 1920.0, true), 300.0);
        // Droite inchangée, plafond fenêtre et inerte
        // musique identiques des deux côtés.
        assert_eq!(sidebar_drag_width_side(360.0, -127.0, 1.27, 1920.0, false), 460.0);
        assert_eq!(sidebar_drag_width_side(360.0, 500.0, 1.0, 500.0, true), 450.0);
        assert_eq!(sidebar_drag_width_side(460.0, -100.0, 1.0, 300.0, true), 460.0);
        assert_eq!(sidebar_drag_width_side(420.0, 50.0, 1.0, f32::NAN, true), 420.0);
    }
    #[test]
    fn zone_video_sidebar_gauche_droite() {
        // Chez Redouane 1920, k 1,27, sidebar 360 : affichée
        // 457,2 ; zone 1 462,8 des deux côtés, x miroir.
        let (x, w) = video_zone(1920.0, 360.0, 1.27, true, false);
        assert_eq!(x, 0.0); assert!((w - 1462.8).abs() < 0.1);
        let (x, w) = video_zone(1920.0, 360.0, 1.27, true, true);
        assert!((x - 457.2).abs() < 0.1); assert!((w - 1462.8).abs() < 0.1);
        // Fermée : fenêtre entière, côté indifférent.
        assert_eq!(video_zone(1920.0, 360.0, 1.27, false, true), (0.0, 1920.0));
        // Petite fenêtre : plafond 90 %, zone jamais négative.
        assert_eq!(video_zone(400.0, 500.0, 1.0, true, true), (360.0, 40.0));
        assert_eq!(video_zone(f32::NAN, 360.0, 1.0, true, true), (0.0, 0.0));
    }
    #[test]
    fn sidebar_double_clic_retour_360() {
        assert_eq!(sidebar_reset_width(), 360.0);
        assert_eq!(sidebar_reset_width(), SIDEBAR_W);
    }
}
