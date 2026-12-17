//! Aperçu de seek façon IINA : au survol de la barre de
//! progression, l'heure visée et le nom du chapitre sous le
//! curseur, plus les repères de chapitres sur la piste.
//! Logique pure et testable ; l'interface ne fait qu'afficher.

use crate::panels::Chapters;

pub const MAX_CHAPTER_LABEL_CHARS: usize = 48;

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
    fn reperes_trop_proches_fusionnes() {
        let dense = Chapters::new([
            Chapter::new("A", 100.0),
            Chapter::new("B", 105.0),
            Chapter::new("C", 2000.0),
        ]);
        assert_eq!(chapter_fractions(&dense, 3600.0).len(), 2);
    }
}
