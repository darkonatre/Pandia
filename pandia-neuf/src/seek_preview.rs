//! Aperçu de seek façon IINA : au survol de la barre de
//! progression, l'heure visée et le nom du chapitre sous le
//! curseur, plus les repères de chapitres sur la piste.
//! Logique pure et testable ; l'interface ne fait qu'afficher.

use crate::layout::OscTools;
use crate::panels::Chapters;

pub const MAX_CHAPTER_LABEL_CHARS: usize = 48;
/// Largeur cible de la bulle, en points logiques × k.
pub const BUBBLE_WIDTH_PT: f32 = 240.0;
/// Marge minimale de la bulle aux bords de la fenêtre.
pub const BUBBLE_EDGE_MARGIN: f32 = 8.0;
/// Rebords de la bulle miniature, en points logiques :
/// 4 pt de chaque côté de l'image (test écran Redouane
/// 22 déc. : rebords trop gros à 20 pt). Le rayon
/// intérieur de l'image vaut rayon bulle − rebord.
pub const THUMB_BUBBLE_INSET_PT: f32 = 4.0;

/// Largeur de bulle quand une miniature est affichée :
/// l'image plus ses deux rebords fins, sans plancher
/// historique 240 qui gonflait les côtés. Largeur
/// d'image invalide = bulle historique.
pub fn thumb_bubble_width_pt(thumb_w_pt: f32) -> f32 {
    if thumb_w_pt.is_finite() && thumb_w_pt > 0.0 {
        thumb_w_pt + 2.0 * THUMB_BUBBLE_INSET_PT
    } else {
        BUBBLE_WIDTH_PT
    }
}
/// Hauteur de bulle au contenu réel, en points :
/// heure 18 + paddings, chapitre 14 + écart, miniature
/// avec rebord haut 4 au lieu de 6 (miroir exact de
/// `ui/app.slint`, plus de vide réservé sous l'heure).
pub fn bubble_height_pt(thumb_h_pt: f32, chapter: bool) -> f32 {
    let base = if chapter { 45.0 } else { 30.0 };
    if thumb_h_pt.is_finite() && thumb_h_pt > 0.0 {
        base + thumb_h_pt - 2.0
    } else {
        base
    }
}

/// Géométrie OSC partagée avec `ui/app.slint` : barre
/// flottante 460 × k, piste décalée de 58 × k (8 marge
/// basse relevée + 46 temps + 4 écart), piste = barre
/// − 116 × k, soit 344 à largeur cible. Dockée =
/// rangée unique façon IINA (transport 120, temps 46,
/// timeline, durée 46, volume 108, outils personnalisables
/// 24 × nombre, marges 12, écarts 8) : décalage, retrait
/// et seuils de retrait viennent du modèle pur
/// `layout::OscTools`, même source que l'interface —
/// quatre outils = historique exact (piste −480, volume
/// sous 700 × k, outils sous 560 × k), aucun outil =
/// piste −376 sans trou. Étiquettes temps/durée retirées
/// sous 360 × k (piste décalée de 140 × k, barre − 152 × k).
pub const OSC_WIDTH_PT: f32 = 520.0;
pub const TRACK_OFFSET_PT: f32 = 70.0;
pub const TRACK_INSET_PT: f32 = 140.0;
/// Piste de la zone basse musique permanente : temps
/// Caption 12, réserve 46 + marges/écarts, décalage
/// 58 × k, retrait total 116 × k (mêmes formules que
/// `ui/app.slint`), quel que soit le réglage OSC docké.
pub const MUSIC_TRACK_OFFSET_PT: f32 = 58.0;
pub const MUSIC_TRACK_INSET_PT: f32 = 116.0;

/// Position et largeur de la bulle, centrée sur le curseur
/// et bornée dans la zone OSC (`window_w` = largeur de
/// cette zone, voir `layout::video_zone`), y compris fenêtre très
/// étroite. Entrées invalides ramenées à des valeurs sûres :
/// jamais de largeur négative, jamais hors fenêtre.
pub fn bubble_geometry(window_w: f32, k: f32, fraction: f32, docked: bool) -> (f32, f32) {
    bubble_geometry_at(0.0, window_w, k, fraction, docked)
}

/// Même bulle, zone OSC décalée : sidebar à gauche
/// ouverte, la zone vidéo (et la barre, dockée ou
/// flottante centrée dedans) commence après le panneau.
/// `area_x` invalide ramené à 0, jamais de bulle négative.
pub fn bubble_geometry_at(
    area_x: f32,
    window_w: f32,
    k: f32,
    fraction: f32,
    docked: bool,
) -> (f32, f32) {
    bubble_geometry_osc(area_x, window_w, k, fraction, docked, 0.5, OscTools::default())
}

/// Même bulle, barre flottante déplacée façon IINA
/// (layout::osc_drag_position) : `osc_center_frac` est le
/// centre de la barre dans la zone, borné comme l'affichage
/// Slint (barre entière dans la zone) pour que la bulle
/// reste centrée sur le curseur réel de la piste déplacée.
/// Dockée : centre ignoré, barre pleine zone, et
/// `tools` dit les outils réellement affichés pour
/// viser la piste dessinée (barre personnalisable).
pub fn bubble_geometry_osc(
    area_x: f32,
    window_w: f32,
    k: f32,
    fraction: f32,
    docked: bool,
    osc_center_frac: f32,
    tools: OscTools,
) -> (f32, f32) {
    bubble_geometry_osc_width(
        area_x, window_w, k, fraction, docked, osc_center_frac, tools,
        BUBBLE_WIDTH_PT,
    )
}

/// Même bulle, largeur cible explicite : miniature de
/// seek large (réglage jusqu'à 320 pt) = bulle élargie
/// d'autant, toujours bornée dans la zone et centrée
/// sur le curseur. Largeur invalide = largeur historique.
#[allow(clippy::too_many_arguments)]
pub fn bubble_geometry_osc_width(
    area_x: f32,
    window_w: f32,
    k: f32,
    fraction: f32,
    docked: bool,
    osc_center_frac: f32,
    tools: OscTools,
    bubble_width_pt: f32,
) -> (f32, f32) {
    let area_x = if area_x.is_finite() { area_x.max(0.0) } else { 0.0 };
    let window_w = if window_w.is_finite() { window_w.max(0.0) } else { 0.0 };
    let k = if k.is_finite() && k > 0.0 { k } else { 1.0 };
    let fraction = if fraction.is_finite() {
        fraction.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let osc_w = if docked {
        window_w
    } else {
        (OSC_WIDTH_PT * k).min((window_w - 32.0).max(0.0))
    };
    let (track_x, track_w) = if docked {
        let (offset_pt, inset_pt) = tools.docked_track_geometry_pt(osc_w, k);
        (offset_pt * k, (osc_w - inset_pt * k).max(0.0))
    } else {
        let center_frac = if osc_center_frac.is_finite() {
            osc_center_frac.clamp(0.0, 1.0)
        } else {
            0.5
        };
        let osc_x = (center_frac * window_w - osc_w / 2.0)
            .clamp(0.0, (window_w - osc_w).max(0.0));
        (
            osc_x + TRACK_OFFSET_PT * k,
            (osc_w - TRACK_INSET_PT * k).max(0.0),
        )
    };
    let bubble_width_pt = if bubble_width_pt.is_finite() && bubble_width_pt > 0.0 {
        bubble_width_pt
    } else {
        BUBBLE_WIDTH_PT
    };
    let bubble_w = (bubble_width_pt * k)
        .min((window_w - 2.0 * BUBBLE_EDGE_MARGIN).max(0.0));
    let center = track_x + fraction * track_w;
    let max_x = (window_w - bubble_w - BUBBLE_EDGE_MARGIN).max(BUBBLE_EDGE_MARGIN);
    let x = (center - bubble_w / 2.0).clamp(BUBBLE_EDGE_MARGIN, max_x);
    (area_x + x, bubble_w)
}

/// Bulle en mode musique : centrée sur la piste de la
/// zone basse permanente (58 × k, largeur − 116 × k),
/// bornée dans le carré. Le réglage OSC docké bas/haut
/// de la vidéo n'y change rien.
pub fn bubble_geometry_music(
    window_w: f32,
    k: f32,
    fraction: f32,
    bubble_width_pt: f32,
) -> (f32, f32) {
    let window_w = if window_w.is_finite() { window_w.max(0.0) } else { 0.0 };
    let k = if k.is_finite() && k > 0.0 { k } else { 1.0 };
    let fraction = if fraction.is_finite() {
        fraction.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let bubble_width_pt = if bubble_width_pt.is_finite() && bubble_width_pt > 0.0 {
        bubble_width_pt
    } else {
        BUBBLE_WIDTH_PT
    };
    let track_x = MUSIC_TRACK_OFFSET_PT * k;
    let track_w = (window_w - MUSIC_TRACK_INSET_PT * k).max(0.0);
    let bubble_w = (bubble_width_pt * k)
        .min((window_w - 2.0 * BUBBLE_EDGE_MARGIN).max(0.0));
    let center = track_x + fraction * track_w;
    let max_x = (window_w - bubble_w - BUBBLE_EDGE_MARGIN).max(BUBBLE_EDGE_MARGIN);
    let x = (center - bubble_w / 2.0).clamp(BUBBLE_EDGE_MARGIN, max_x);
    (x, bubble_w)
}

#[derive(Clone, Debug, PartialEq)]
pub struct SeekPreview {
    /// Fraction bornée 0..=1 le long de la piste.
    pub fraction: f32,
    pub seconds: f64,
    /// Heure visée, ex. `42:17`.
    pub time_label: String,
    /// Temps restant, ex. `-1:06:12`.
    pub remaining_label: String,
    /// Chapitre sous le curseur, nettoyé et borné.
    pub chapter_label: Option<String>,
}

fn clean_label(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return None;
    }
    if collapsed.chars().count() <= MAX_CHAPTER_LABEL_CHARS {
        Some(collapsed)
    } else {
        let mut out: String = collapsed
            .chars()
            .take(MAX_CHAPTER_LABEL_CHARS - 1)
            .collect();
        out.push('…');
        Some(out)
    }
}

/// Aperçu pour une fraction de piste. `None` si la durée est
/// inconnue/invalide ou la fraction non finie : pas d'aperçu
/// inventé pour un flux sans durée.
pub fn seek_preview(fraction: f32, duration_s: f64, chapters: &Chapters) -> Option<SeekPreview> {
    if !fraction.is_finite() || !duration_s.is_finite() || duration_s <= 0.0 {
        return None;
    }
    let fraction = fraction.clamp(0.0, 1.0);
    let seconds = (fraction as f64 * duration_s).clamp(0.0, duration_s);
    Some(SeekPreview {
        fraction,
        seconds,
        time_label: crate::fmt_time(seconds),
        remaining_label: format!("-{}", crate::fmt_time(duration_s - seconds)),
        chapter_label: chapters
            .current_at(seconds)
            .and_then(|c| clean_label(&c.title)),
    })
}

/// Fractions des repères de chapitres sur la piste, triées,
/// bornées, sans repère à 0 (début de piste) ni doublon
/// visuel (écart minimal). Vide si durée inconnue.
pub fn chapter_fractions(chapters: &Chapters, duration_s: f64) -> Vec<f32> {
    if !duration_s.is_finite() || duration_s <= 0.0 {
        return Vec::new();
    }
    let mut out: Vec<f32> = Vec::new();
    for chapter in chapters.chapters() {
        let f = (chapter.start_secs / duration_s) as f32;
        if !f.is_finite() || f <= 0.001 || f >= 0.999 {
            continue;
        }
        if out.last().is_some_and(|last: &f32| f - *last < 0.004) {
            continue;
        }
        out.push(f);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panels::Chapter;

    fn chapters() -> Chapters {
        Chapters::new([
            Chapter::new("Ouverture", 0.0),
            Chapter::new("Le voyage", 600.0),
            Chapter::new("Final", 3000.0),
        ])
    }

    #[test]
    fn apercu_heure_chapitre_restant() {
        let p = seek_preview(0.5, 3600.0, &chapters()).unwrap();
        assert_eq!(p.seconds, 1800.0);
        assert_eq!(p.time_label, "30:00");
        assert_eq!(p.remaining_label, "-30:00");
        assert_eq!(p.chapter_label.as_deref(), Some("Le voyage"));
    }

    #[test]
    fn bornes_et_invalides() {
        assert_eq!(seek_preview(-1.0, 3600.0, &chapters()).unwrap().seconds, 0.0);
        assert_eq!(seek_preview(2.0, 3600.0, &chapters()).unwrap().seconds, 3600.0);
        assert!(seek_preview(f32::NAN, 3600.0, &chapters()).is_none());
        assert!(seek_preview(0.5, 0.0, &chapters()).is_none());
        assert!(seek_preview(0.5, f64::INFINITY, &chapters()).is_none());
    }

    #[test]
    fn avant_premier_chapitre_sans_libelle() {
        let late = Chapters::new([Chapter::new("Tard", 900.0)]);
        let p = seek_preview(0.1, 3600.0, &late).unwrap();
        assert_eq!(p.chapter_label, None);
    }

    #[test]
    fn libelle_nettoye_et_borne() {
        let dirty = Chapters::new([Chapter::new(
            format!("  Titre\navec\tcontrôles {}", "x".repeat(80)),
            0.0,
        )]);
        let label = seek_preview(0.5, 100.0, &dirty)
            .unwrap()
            .chapter_label
            .unwrap();
        assert!(label.chars().count() <= MAX_CHAPTER_LABEL_CHARS);
        assert!(!label.contains('\n') && !label.contains('\t'));
        assert!(label.ends_with('…'));
    }

    #[test]
    fn reperes_chapitres() {
        let f = chapter_fractions(&chapters(), 3600.0);
        assert_eq!(f.len(), 2);
        assert!((f[0] - 600.0 / 3600.0).abs() < 1e-6);
        assert!((f[1] - 3000.0 / 3600.0).abs() < 1e-6);
        assert!(chapter_fractions(&chapters(), 0.0).is_empty());
    }

    #[test]
    fn bulle_centree_et_bornee_aux_bords() {
        // Fenêtre de Redouane : 1920, k = 1,27.
        let (x, w) = bubble_geometry(1920.0, 1.27, 0.5, false);
        assert!((w - 240.0 * 1.27).abs() < 0.01);
        // Centre de piste = centre fenêtre.
        assert!(((x + w / 2.0) - 960.0).abs() < 0.01);
        for fraction in [0.0, 1.0] {
            let (x, w) = bubble_geometry(1920.0, 1.27, fraction, false);
            assert!(x >= BUBBLE_EDGE_MARGIN);
            assert!(x + w <= 1920.0 - BUBBLE_EDGE_MARGIN + 0.01);
        }
    }

    #[test]
    fn bulle_dockee_suit_la_piste_pleine_largeur() {
        // Dockée rangée unique : piste de 194 × k (transport
        // + temps) à fenêtre − 286 × k (durée + volume +
        // outils + marges), la bulle vise le vrai curseur,
        // pas l'ancienne piste deux rangées ni la flottante
        // de 460 × k centrée.
        let k = 1.27;
        let (x, w) = bubble_geometry(1920.0, k, 0.5, true);
        let centre = 194.0 * k
            + 0.5 * (1920.0 - 480.0 * k);
        assert!(((x + w / 2.0) - centre).abs() < 0.01);
        let (x, w) = bubble_geometry(1920.0, k, 0.25, true);
        let centre = 194.0 * k
            + 0.25 * (1920.0 - 480.0 * k);
        assert!(((x + w / 2.0) - centre).abs() < 0.01);
        // Aux extrêmes, bornée dans la fenêtre comme en
        // flottante, et fenêtre étroite sans largeur négative.
        for fraction in [0.0, 1.0] {
            let (x, w) = bubble_geometry(1920.0, k, fraction, true);
            assert!(x >= BUBBLE_EDGE_MARGIN);
            assert!(x + w <= 1920.0 - BUBBLE_EDGE_MARGIN + 0.01);
        }
        let (x, w) = bubble_geometry(320.0, k, 0.5, true);
        assert!(w >= 0.0 && x >= BUBBLE_EDGE_MARGIN);
        assert!(x + w <= 320.0 - BUBBLE_EDGE_MARGIN + 0.01);
    }

    #[test]
    fn bulle_dockee_etroit_suit_les_groupes_retires() {
        // Mêmes seuils que l'interface : sous 700 × k le
        // volume se retire (piste plus longue), sous
        // 560 × k les outils aussi. La bulle vise la piste
        // réellement dessinée à chaque largeur, bornes
        // incluses, et reste dans la fenêtre aux extrêmes.
        let k = 1.0;
        for (osc_w, offset, inset) in [
            (700.0, 194.0, 480.0),
            (699.0, 194.0, 364.0),
            (560.0, 194.0, 364.0),
            (559.0, 194.0, 260.0),
            (360.0, 194.0, 260.0),
            (359.0, 140.0, 152.0),
            (300.0, 140.0, 152.0),
            (200.0, 140.0, 152.0),
        ] {
            let (x, w) = bubble_geometry(osc_w, k, 0.5, true);
            let centre = offset + 0.5 * (osc_w - inset).max(0.0);
            // Bornée aux bords : le centre visé peut être
            // ramené, jamais hors fenêtre.
            assert!(x >= BUBBLE_EDGE_MARGIN, "osc_w {osc_w}");
            assert!(x + w <= osc_w - BUBBLE_EDGE_MARGIN + 0.01, "osc_w {osc_w}");
            // Centre exact seulement quand la bulle tient
            // sans être ramenée au bord (en dessous, le
            // bornage ci-dessus est le comportement voulu).
            if osc_w >= 559.0 {
                assert!(((x + w / 2.0) - centre).abs() < 0.01, "osc_w {osc_w}");
            }
        }
        // Cohérence des constantes : groupes + marges +
        // écarts = retrait plein, et chaque retrait partiel
        // enlève exactement le groupe retiré + son écart.
        assert_eq!(194.0, 12.0 + 120.0 + 8.0 + 46.0 + 8.0);
        assert_eq!(
            480.0 - 194.0,
            8.0 + 46.0 + 8.0 + 108.0 + 8.0 + 96.0 + 12.0
        );
        assert_eq!(
            480.0 - 364.0,
            108.0 + 8.0
        );
        assert_eq!(
            364.0 - 260.0,
            96.0 + 8.0
        );
        // Sans étiquettes : piste après le transport
        // (12 + 120 + 8), retrait = décalage + marge droite.
        assert_eq!(140.0, 12.0 + 120.0 + 8.0);
        assert_eq!(152.0, 140.0 + 12.0);
    }

    #[test]
    fn bulle_dockee_suit_outils_personnalises() {
        // Barre personnalisée : la bulle vise la piste
        // réellement dessinée, pas l'historique 4 outils.
        // Aucun outil à 620 : volume présent (seuil 596),
        // piste 194..620−376 ; un outil à 620 : volume
        // retiré (seuil 628), outils présents (488),
        // piste 194..620−292. Centre exact aux deux cas.
        let aucun = OscTools::from_options([Some(false); 5]);
        let (x, w) = bubble_geometry_osc(
            0.0, 620.0, 1.0, 0.5, true, 0.5, aucun);
        assert!(((x + w / 2.0) - (194.0 + 0.5 * (620.0 - 376.0))).abs() < 0.01);
        let un = OscTools::from_options(
            [Some(true), Some(false), Some(false), Some(false), Some(false)]);
        let (x, w) = bubble_geometry_osc(
            0.0, 620.0, 1.0, 0.5, true, 0.5, un);
        assert!(((x + w / 2.0) - (194.0 + 0.5 * (620.0 - 292.0))).abs() < 0.01);
        // Flottante : les outils ne changent pas la piste.
        assert_eq!(
            bubble_geometry_osc(0.0, 1920.0, 1.0, 0.5, false, 0.5, aucun),
            bubble_geometry(1920.0, 1.0, 0.5, false));
    }

    #[test]
    fn bulle_musique_suit_piste_zone_basse() {
        // Carré 384, k = 1,28 : piste 58k..384−58k
        // (temps Caption 12, réserve 46),
        // centre de bulle au centre du carré à 0,5, bornée
        // aux extrêmes, jamais la piste dockée 140k/194k.
        assert_eq!((MUSIC_TRACK_OFFSET_PT, MUSIC_TRACK_INSET_PT), (58.0, 116.0));
        let (x, w) = bubble_geometry_music(384.0, 1.28, 0.5, BUBBLE_WIDTH_PT);
        assert!(((x + w / 2.0) - 192.0).abs() < 0.01);
        for fraction in [0.0, 1.0] {
            let (x, w) = bubble_geometry_music(384.0, 1.28, fraction, BUBBLE_WIDTH_PT);
            assert!(x >= BUBBLE_EDGE_MARGIN);
            assert!(x + w <= 384.0 - BUBBLE_EDGE_MARGIN + 0.01);
        }
        // Petit carré proportionnel : aucune largeur négative.
        let (x, w) = bubble_geometry_music(280.0, 280.0 / 300.0, 0.5, BUBBLE_WIDTH_PT);
        assert!(w >= 0.0 && x >= BUBBLE_EDGE_MARGIN);
        assert!(x + w <= 280.0 - BUBBLE_EDGE_MARGIN + 0.01);
        // Largeur absurde : bornes jamais inversées, aucun panic.
        let (x, w) = bubble_geometry_music(20.0, 20.0 / 300.0, 0.5, BUBBLE_WIDTH_PT);
        assert_eq!((x, w), (BUBBLE_EDGE_MARGIN, 4.0));
    }

    #[test]
    fn bulle_zone_decalee_sidebar_gauche() {
        // Sidebar gauche 457,2 chez Redouane : la bulle
        // suit la piste décalée, jamais sous le panneau,
        // dockée comme flottante centrée dans la zone.
        for docked in [true, false] {
            let (x0, w0) = bubble_geometry(1462.8, 1.27, 0.5, docked);
            let (x, w) = bubble_geometry_at(457.2, 1462.8, 1.27, 0.5, docked);
            assert!((x - (457.2 + x0)).abs() < 0.01);
            assert_eq!(w, w0);
            assert!(x >= 457.2);
            assert!(x + w <= 1920.0 - BUBBLE_EDGE_MARGIN + 0.01);
        }
        // Décalage invalide ramené à 0.
        assert_eq!(
            bubble_geometry_at(f32::NAN, 1920.0, 1.27, 0.5, false),
            bubble_geometry(1920.0, 1.27, 0.5, false));
    }

    #[test]
    fn bulle_suit_barre_flottante_deplacee() {
        // Barre déplacée à droite (centre 75 % de la zone) :
        // la bulle se décale du même montant que la piste,
        // centre 50 % = géométrie historique exacte.
        let (x0, w0) = bubble_geometry(1920.0, 1.0, 0.5, false);
        assert_eq!(bubble_geometry_osc(0.0, 1920.0, 1.0, 0.5, false, 0.5, OscTools::default()), (x0, w0));
        let (x, w) = bubble_geometry_osc(0.0, 1920.0, 1.0, 0.5, false, 0.75, OscTools::default());
        assert!((x - (x0 + 480.0)).abs() < 0.01, "{x} vs {}", x0 + 480.0);
        assert_eq!(w, w0);
        // Centre aberrant ou hors zone : borné comme
        // l'affichage, bulle toujours dans la zone.
        for center in [f32::NAN, -3.0, 4.0] {
            let (x, w) = bubble_geometry_osc(0.0, 1920.0, 1.0, 0.5, false, center, OscTools::default());
            assert!(x >= BUBBLE_EDGE_MARGIN && x + w <= 1920.0 - BUBBLE_EDGE_MARGIN + 0.01);
        }
        // Dockée : centre ignoré.
        assert_eq!(
            bubble_geometry_osc(0.0, 1920.0, 1.0, 0.5, true, 0.9, OscTools::default()),
            bubble_geometry(1920.0, 1.0, 0.5, true));
    }

    #[test]
    fn bulle_fenetre_etroite_et_invalides() {
        for window_w in [320.0, 200.0, 100.0, 0.0] {
            let (x, w) = bubble_geometry(window_w, 1.27, 0.5, false);
            assert!(w >= 0.0 && w <= (window_w - 16.0).max(0.0) + 0.01);
            assert!(x >= BUBBLE_EDGE_MARGIN);
        }
        let (x, w) = bubble_geometry(f32::NAN, f32::NAN, f32::NAN, false);
        assert!(x.is_finite() && w.is_finite() && w >= 0.0);
        let (x, w) = bubble_geometry(1920.0, 1.27, 5.0, false);
        assert!(x + w <= 1920.0 - BUBBLE_EDGE_MARGIN + 0.01);
    }

    #[test]
    fn reperes_trop_proches_fusionnes() {
        let dense = Chapters::new([
            Chapter::new("A", 100.0),
            Chapter::new("B", 105.0),
            Chapter::new("C", 2000.0),
        ]);
        assert_eq!(chapter_fractions(&dense, 3600.0).len(), 2);
    }

    #[test]
    fn bulle_miniature_rebords_fins() {
        // Défaut écran 22 déc. : miniature 200 pt dans
        // bulle 240 = 20 pt de rebord par côté, trop gros.
        assert_eq!(thumb_bubble_width_pt(200.0), 208.0);
        assert_eq!(thumb_bubble_width_pt(320.0), 328.0);
        assert_eq!(thumb_bubble_width_pt(100.0), 108.0);
        for invalide in [0.0, -5.0, f32::NAN, f32::INFINITY] {
            assert_eq!(thumb_bubble_width_pt(invalide), BUBBLE_WIDTH_PT);
        }
    }

    #[test]
    fn bulle_hauteur_au_contenu_reel() {
        assert_eq!(bubble_height_pt(0.0, false), 30.0);
        assert_eq!(bubble_height_pt(0.0, true), 45.0);
        assert_eq!(bubble_height_pt(112.5, false), 140.5);
        assert_eq!(bubble_height_pt(112.5, true), 155.5);
        assert_eq!(bubble_height_pt(f32::NAN, false), 30.0);
        // Miroir Slint exact.
        let ui = include_str!("../ui/app.slint").replace("\r\n", "\n");
        for requis in [
            "(root.seek-hover-chapter == \"\" ? 30px : 45px) * root.k",
            "root.seek-hover-thumb-h - 2px * root.k",
            "height: 18px * root.k;",
        ] {
            assert!(ui.contains(requis), "bulle absente : {requis}");
        }
    }

    #[test]
    fn bulle_elargie_miniature_bornee() {
        // Miniature 320 pt + marges : bulle 340 × k,
        // centrée au milieu, bornée aux bords.
        let (x, w) = bubble_geometry_osc_width(
            0.0, 1920.0, 1.27, 0.5, false, 0.5, OscTools::default(), 340.0);
        assert!((w - 340.0 * 1.27).abs() < 0.01);
        assert!(((x + w / 2.0) - 960.0).abs() < 0.01);
        for fraction in [0.0, 1.0] {
            let (x, w) = bubble_geometry_osc_width(
                0.0, 1920.0, 1.27, fraction, false, 0.5,
                OscTools::default(), 340.0);
            assert!(x >= BUBBLE_EDGE_MARGIN);
            assert!(x + w <= 1920.0 - BUBBLE_EDGE_MARGIN + 0.01);
        }
        // Largeur invalide = bulle historique.
        let (_, w) = bubble_geometry_osc_width(
            0.0, 1920.0, 1.27, 0.5, false, 0.5, OscTools::default(), f32::NAN);
        assert!((w - BUBBLE_WIDTH_PT * 1.27).abs() < 0.01);
    }
}
