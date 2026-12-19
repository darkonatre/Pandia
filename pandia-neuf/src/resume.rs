//! Reprise de lecture en attente : identité + péremption.
//!
//! Avant ce module, `pending_resume` n'était qu'un `f64` :
//! si le `loadfile` échouait, la position restait armée et
//! le premier média chargé ensuite (URL, élément suivant de
//! la playlist…) était seeké à la position d'un autre film.
//! Ici, la reprise est attachée à l'identité du média
//! (même clé de doublon que le lancement : chemin local
//! insensible à la casse et aux `/`, URL exacte), elle
//! périme après 60 s sans chargement, et la décision est
//! différée de 50 ms après `FileLoaded` pour laisser les
//! événements `Path`/`PlaylistPos` du même cycle se poser
//! avant de comparer l'identité — jamais de seek sur un
//! média qui n'est pas celui visé.

use std::time::{Duration, Instant};

/// Délai maximal entre l'armement et le chargement.
pub const RESUME_EXPIRY: Duration = Duration::from_secs(60);
/// Stabilisation après `FileLoaded` avant décision.
pub const RESUME_SETTLE: Duration = Duration::from_millis(50);

#[derive(Clone, Debug)]
pub struct PendingResume {
    key: String,
    at: f64,
    armed_at: Instant,
    loaded_at: Option<Instant>,
}

/// Décision à appliquer par l'appelant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ResumeDecision {
    /// Pas encore tranché : garder l'attente.
    Wait,
    /// Bon média chargé : seeker à cette position.
    Seek(f64),
    /// Mauvais média, péremption ou identité inconnue :
    /// oublier sans seeker.
    Discard,
}

impl PendingResume {
    /// Arme une reprise pour `path` à `at` secondes.
    /// `None` si la position est inexploitable (non finie,
    /// négative ou nulle) ou le chemin vide : jamais de
    /// seek absurde en silence.
    pub fn arm(path: &str, at: f64, now: Instant) -> Option<Self> {
        if path.trim().is_empty() || !at.is_finite() || at <= 0.0 {
            return None;
        }
        Some(Self {
            key: crate::launch::dedup_key(path),
            at,
            armed_at: now,
            loaded_at: None,
        })
    }

    /// Un média vient d'être chargé (`FileLoaded`) : la
    /// décision attendra la stabilisation. Un second
    /// `FileLoaded` relance la stabilisation (le média
    /// courant a pu changer entre-temps).
    pub fn mark_loaded(&mut self, now: Instant) {
        self.loaded_at = Some(now);
    }

    /// Tranche selon le média réellement courant.
    pub fn decision(&self, current_path: &str, now: Instant) -> ResumeDecision {
        // Péremption sur le chargement, pas sur la décision :
        // chargé à 59,95 s, tranché au cycle suivant, la
        // reprise reste légitime.
        let deadline = self.loaded_at.unwrap_or(now);
        if deadline.duration_since(self.armed_at) > RESUME_EXPIRY {
            return ResumeDecision::Discard;
        }
        let Some(loaded_at) = self.loaded_at else {
            return ResumeDecision::Wait;
        };
        if now.duration_since(loaded_at) < RESUME_SETTLE {
            return ResumeDecision::Wait;
        }
        // FileLoaded quasi simultané de l'armement : il peut
        // appartenir au média précédent, encore en file quand
        // open_path a armé. On laisse 400 ms au vrai
        // chargement pour re-marquer (mark_loaded relance la
        // stabilisation) avant de seeker sur une identité
        // encore optimiste.
        if loaded_at.duration_since(self.armed_at)
            < Duration::from_millis(150)
            && now.duration_since(self.armed_at)
                < Duration::from_millis(400)
        {
            return ResumeDecision::Wait;
        }
        if !current_path.trim().is_empty()
            && crate::launch::dedup_key(current_path) == self.key
        {
            ResumeDecision::Seek(self.at)
        } else if loaded_at.duration_since(self.armed_at)
            < Duration::from_millis(150)
        {
            // Chargement quasi simultané de l'armement et
            // identité différente : c'était peut-être le
            // média précédent, le vrai chargement peut encore
            // arriver (disque lent). Attendre est sûr :
            // identité + péremption empêchent tout seek sur
            // le mauvais média, Discard perdrait la reprise.
            ResumeDecision::Wait
        } else {
            ResumeDecision::Discard
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t0() -> Instant {
        Instant::now()
    }

    #[test]
    fn bon_media_seeke_apres_stabilisation() {
        let t = t0();
        let mut p = PendingResume::arm("D:\\Films\\Clayface.mkv", 1800.0, t).unwrap();
        // Pas encore chargé : on attend, on ne seeke pas.
        assert_eq!(p.decision("D:\\Films\\Clayface.mkv", t), ResumeDecision::Wait);
        p.mark_loaded(t);
        // Stabilisation en cours : Path/PlaylistPos pas posés.
        assert_eq!(
            p.decision("D:\\Films\\Clayface.mkv", t + Duration::from_millis(49)),
            ResumeDecision::Wait
        );
        // FileLoaded simultané de l'armement : garde
        // anti-événement périmé jusqu'à 400 ms.
        assert_eq!(
            p.decision("d:/films/clayface.MKV", t + RESUME_SETTLE),
            ResumeDecision::Wait
        );
        // Casse et séparateurs Windows indifférents.
        assert_eq!(
            p.decision("d:/films/clayface.MKV",
                t + Duration::from_millis(400)),
            ResumeDecision::Seek(1800.0)
        );
    }

    #[test]
    fn autre_media_jamais_seeke() {
        let t = t0();
        let mut p = PendingResume::arm("D:\\Films\\Clayface.mkv", 1800.0, t).unwrap();
        // Chargement non simultané : identité tranchée.
        p.mark_loaded(t + Duration::from_secs(2));
        // Le loadfile visé a échoué, une URL a chargé ensuite.
        assert_eq!(
            p.decision("https://exemple.test/film.mkv", t + Duration::from_secs(3)),
            ResumeDecision::Discard
        );
        // Élément suivant de la playlist.
        assert_eq!(
            p.decision("D:\\Films\\Autre.mkv", t + Duration::from_secs(3)),
            ResumeDecision::Discard
        );
        // Identité inconnue : jamais de seek au hasard.
        assert_eq!(p.decision("", t + Duration::from_secs(3)), ResumeDecision::Discard);
    }

    #[test]
    fn chargement_perime_identite_differente_attend() {
        let t = t0();
        let mut p = PendingResume::arm("D:\\a.mkv", 42.0, t).unwrap();
        p.mark_loaded(t);
        // Média précédent encore en file, vrai chargement
        // lent : attendre, pas perdre la reprise.
        assert_eq!(
            p.decision("D:\\ancien.mkv", t + Duration::from_millis(400)),
            ResumeDecision::Wait
        );
        p.mark_loaded(t + Duration::from_secs(5));
        assert_eq!(
            p.decision("D:\\a.mkv", t + Duration::from_secs(6)),
            ResumeDecision::Seek(42.0)
        );
    }

    #[test]
    fn url_identite_exacte() {
        let t = t0();
        let mut p = PendingResume::arm("https://h/Film.mkv", 42.0, t).unwrap();
        p.mark_loaded(t + Duration::from_secs(2));
        assert_eq!(
            p.decision("https://h/Film.mkv", t + Duration::from_secs(3)),
            ResumeDecision::Seek(42.0)
        );
        // Un serveur peut distinguer /Film.mkv et /film.mkv.
        assert_eq!(
            p.decision("https://h/film.mkv", t + Duration::from_secs(3)),
            ResumeDecision::Discard
        );
    }

    #[test]
    fn peremption_sans_chargement() {
        let t = t0();
        let mut p = PendingResume::arm("D:\\a.mkv", 42.0, t).unwrap();
        assert_eq!(
            p.decision("D:\\a.mkv", t + RESUME_EXPIRY + Duration::from_millis(1)),
            ResumeDecision::Discard
        );
        // Même chargé trop tard : périmé.
        p.mark_loaded(t + RESUME_EXPIRY + Duration::from_secs(1));
        assert_eq!(
            p.decision("D:\\a.mkv", t + RESUME_EXPIRY + Duration::from_secs(2)),
            ResumeDecision::Discard
        );
    }

    #[test]
    fn charge_dans_les_delais_decide_apres() {
        let t = t0();
        let mut p = PendingResume::arm("D:\\a.mkv", 42.0, t).unwrap();
        p.mark_loaded(t + RESUME_EXPIRY - Duration::from_millis(50));
        assert_eq!(
            p.decision("D:\\a.mkv", t + RESUME_EXPIRY + Duration::from_secs(1)),
            ResumeDecision::Seek(42.0)
        );
    }

    #[test]
    fn positions_inexploitables_refusees() {
        let t = t0();
        for at in [0.0, -5.0, f64::NAN, f64::INFINITY] {
            assert!(PendingResume::arm("D:\\a.mkv", at, t).is_none(), "{at}");
        }
        assert!(PendingResume::arm("", 42.0, t).is_none());
        assert!(PendingResume::arm("  ", 42.0, t).is_none());
    }

    #[test]
    fn second_chargement_relance_la_stabilisation() {
        let t = t0();
        let mut p = PendingResume::arm("D:\\a.mkv", 42.0, t).unwrap();
        p.mark_loaded(t);
        // Un autre média charge juste après : on re-stabilise
        // avant de trancher sur l'identité finale.
        p.mark_loaded(t + Duration::from_millis(40));
        assert_eq!(
            p.decision("D:\\a.mkv", t + Duration::from_millis(60)),
            ResumeDecision::Wait
        );
        assert_eq!(
            p.decision("D:\\a.mkv", t + Duration::from_millis(90)),
            ResumeDecision::Wait
        );
        assert_eq!(
            p.decision("D:\\a.mkv", t + Duration::from_millis(400)),
            ResumeDecision::Seek(42.0)
        );
    }
}
