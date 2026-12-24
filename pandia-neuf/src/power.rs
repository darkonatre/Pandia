//! Veille inhibée pendant la lecture, façon IINA adaptée
//! Windows : un film en lecture garde l'écran et le système
//! éveillés, un MP3 garde seulement le système éveillé (pas
//! de raison de forcer l'écran pour de l'audio), pause,
//! état vide, réglage coupé et fermeture relâchent tout.
//!
//! Windows : `SetThreadExecutionState` de kernel32, lié
//! directement (bibliothèque système connue, aucune
//! dépendance ajoutée, aucun chargement par nom).
//! `ES_CONTINUOUS` garde la demande jusqu'à l'appel qui la
//! relâche (`ES_CONTINUOUS` seul) ou la fin du thread :
//! aucun réarmement périodique n'est nécessaire, et un
//! plantage ne laisse rien derrière. La demande ne bloque
//! jamais une veille demandée par l'utilisateur (capot,
//! bouton, menu) : elle ne fait que repousser la veille
//! d'inactivité. Elle n'arrête pas non plus l'écran de
//! veille graphique au sens strict, limite dite ici.
//!
//! Le rendu libmpv (`vo=libmpv`) laisse cette responsabilité
//! à l'hôte : sans ce module, Windows peut éteindre l'écran
//! en plein film. Hors Windows : aucun appel système, la
//! décision pure reste testée.

/// Demande d'éveil courante.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WakeRequest {
    /// Rien demandé : veille d'inactivité normale.
    #[default]
    None,
    /// Système éveillé, écran libre (audio en lecture).
    System,
    /// Écran et système éveillés (vidéo en lecture).
    Display,
}

impl WakeRequest {
    /// Code stable pour le diagnostic (liste blanche côté
    /// `diagnostic.rs`, jamais un chemin ni une donnée).
    pub fn code(self) -> &'static str {
        match self {
            WakeRequest::None => "none",
            WakeRequest::System => "system",
            WakeRequest::Display => "display",
        }
    }

    /// Drapeaux `EXECUTION_STATE` Windows correspondants.
    /// `ES_CONTINUOUS` est toujours présent : posé, il garde
    /// la demande ; seul, il la relâche.
    pub fn flags(self) -> u32 {
        const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;
        const ES_DISPLAY_REQUIRED: u32 = 0x0000_0002;
        const ES_CONTINUOUS: u32 = 0x8000_0000;
        match self {
            WakeRequest::None => ES_CONTINUOUS,
            WakeRequest::System => ES_CONTINUOUS | ES_SYSTEM_REQUIRED,
            WakeRequest::Display => {
                ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED
            }
        }
    }
}

/// Décision pure : quoi demander selon l'état de lecture.
/// Réglage coupé, pas de média ou pause = rien demandé,
/// même fenêtre ouverte : Pandia ne garde jamais un PC
/// éveillé pour un film en pause.
pub fn desired(
    enabled: bool,
    has_media: bool,
    paused: bool,
    audio_only: bool,
    image_visible: bool,
) -> WakeRequest {
    if !enabled || !has_media || paused {
        WakeRequest::None
    } else if audio_only || !image_visible {
        // Audio, film minimisé ou masqué en carré musique :
        // le son continue, l'écran peut s'éteindre.
        WakeRequest::System
    } else {
        WakeRequest::Display
    }
}

/// Délai avant de retenter un appel système en échec :
/// la synchronisation tourne toutes les 50 ms, un échec
/// permanent ne doit pas marteler kernel32.
const RETRY_AFTER_MS: u64 = 5_000;

/// Garde d'éveil : applique la demande seulement quand elle
/// change, retente un échec au plus toutes les 5 s, et
/// relâche à la fermeture. Doit vivre et être synchronisée
/// sur le thread d'interface : `SetThreadExecutionState`
/// est une demande du thread appelant.
#[derive(Debug, Default)]
pub struct WakeGuard {
    current: WakeRequest,
    /// Thread propriétaire des appels système, posé au
    /// premier appel : `SetThreadExecutionState` est une
    /// demande par thread, un autre thread ne doit ni la
    /// poser ni la relâcher à sa place.
    owner: Option<std::thread::ThreadId>,
    /// Dernière demande en échec et instant (ms monotones
    /// fournis par l'appelant) : retentée après le délai,
    /// abandonnée dès que la demande change.
    failed: Option<(WakeRequest, u64)>,
}

impl WakeGuard {
    pub fn new() -> Self {
        Self::default()
    }

    /// Demande réellement en vigueur (pas seulement voulue :
    /// un échec système laisse l'ancienne en place).
    pub fn current(&self) -> WakeRequest {
        self.current
    }

    /// Synchronise avec la demande voulue. Rend la demande
    /// réellement en vigueur après l'appel.
    pub fn sync(&mut self, wanted: WakeRequest, now_ms: u64) -> WakeRequest {
        self.sync_with(wanted, now_ms, apply)
    }

    /// Même synchronisation, application injectée : les
    /// tests prouvent transitions, échecs et relâche sans
    /// toucher au système.
    pub fn sync_with<F: FnMut(WakeRequest) -> bool>(
        &mut self,
        wanted: WakeRequest,
        now_ms: u64,
        mut apply_fn: F,
    ) -> WakeRequest {
        if wanted == self.current {
            self.failed = None;
            return self.current;
        }
        let here = std::thread::current().id();
        match self.owner {
            None => self.owner = Some(here),
            Some(owner) if owner != here => {
                eprintln!(
                    "[pandia-neuf] veille : synchronisation refusée hors thread propriétaire");
                return self.current;
            }
            Some(_) => {}
        }
        if let Some((failed_wanted, failed_at)) = self.failed {
            if failed_wanted == wanted
                && now_ms.saturating_sub(failed_at) < RETRY_AFTER_MS
            {
                return self.current;
            }
        }
        if apply_fn(wanted) {
            if self.failed.is_some() {
                eprintln!(
                    "[pandia-neuf] veille : demande {} appliquée après échec",
                    wanted.code());
            }
            self.current = wanted;
            self.failed = None;
        } else {
            eprintln!(
                "[pandia-neuf] veille : échec système pour {}, demande {} gardée",
                wanted.code(), self.current.code());
            self.failed = Some((wanted, now_ms));
        }
        self.current
    }

    /// Relâche tout, fermeture de l'app : un seul appel si
    /// une demande est en vigueur, jamais d'appel gratuit.
    pub fn shutdown(&mut self) {
        if let Some(owner) = self.owner {
            if owner != std::thread::current().id() {
                // Relâcher depuis un autre thread ne relâche
                // pas la demande du propriétaire : la fin de
                // son thread le fera, on ne ment pas dessus.
                eprintln!(
                    "[pandia-neuf] veille : relâche refusée hors thread propriétaire");
                return;
            }
        }
        if self.current != WakeRequest::None {
            if apply(WakeRequest::None) {
                self.current = WakeRequest::None;
            } else {
                eprintln!(
                    "[pandia-neuf] veille : échec de relâche à la fermeture, la fin du thread relâchera");
            }
        }
        self.failed = None;
    }
}

impl Drop for WakeGuard {
    fn drop(&mut self) {
        // Filet de sécurité si la fermeture oublie shutdown :
        // relâcher ne peut pas nuire, la fin du thread le
        // ferait de toute façon.
        self.shutdown();
    }
}

/// Applique la demande au système. Rend `true` si elle est
/// en vigueur. Hors Windows, rien n'est tenté et la demande
/// est considérée en vigueur : la décision reste la même,
/// seul le mécanisme est propre à Windows.
fn apply(request: WakeRequest) -> bool {
    #[cfg(windows)]
    {
        // SAFETY : `SetThreadExecutionState` prend un simple
        // masque de drapeaux, sans pointeur ; 0 = échec.
        unsafe { SetThreadExecutionState(request.flags()) != 0 }
    }
    #[cfg(not(windows))]
    {
        let _ = request;
        true
    }
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn SetThreadExecutionState(es_flags: u32) -> u32;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decision_video_audio_pause_etat_vide_reglage() {
        assert_eq!(desired(true, true, false, false, true), WakeRequest::Display);
        assert_eq!(desired(true, true, false, true, true), WakeRequest::System);
        assert_eq!(desired(true, true, true, false, true), WakeRequest::None);
        assert_eq!(desired(true, true, true, true, true), WakeRequest::None);
        assert_eq!(desired(true, false, false, false, true), WakeRequest::None);
        assert_eq!(desired(false, true, false, false, true), WakeRequest::None);
        assert_eq!(desired(false, true, false, true, true), WakeRequest::None);
        // Film minimisé/masqué : système seul, écran libre.
        assert_eq!(desired(true, true, false, false, false), WakeRequest::System);
    }

    #[test]
    fn drapeaux_windows_exact() {
        assert_eq!(WakeRequest::None.flags(), 0x8000_0000);
        assert_eq!(WakeRequest::System.flags(), 0x8000_0001);
        assert_eq!(WakeRequest::Display.flags(), 0x8000_0003);
        assert_eq!(WakeRequest::None.code(), "none");
        assert_eq!(WakeRequest::System.code(), "system");
        assert_eq!(WakeRequest::Display.code(), "display");
    }

    #[test]
    fn transitions_appliquees_une_seule_fois() {
        let mut guard = WakeGuard::new();
        let mut calls = Vec::new();
        let mut record = |r: WakeRequest| {
            calls.push(r);
            true
        };
        assert_eq!(guard.sync_with(WakeRequest::None, 0, &mut record), WakeRequest::None);
        assert_eq!(guard.sync_with(WakeRequest::Display, 50, &mut record), WakeRequest::Display);
        // Même demande répétée toutes les 50 ms : aucun appel.
        assert_eq!(guard.sync_with(WakeRequest::Display, 100, &mut record), WakeRequest::Display);
        assert_eq!(guard.sync_with(WakeRequest::System, 150, &mut record), WakeRequest::System);
        assert_eq!(guard.sync_with(WakeRequest::None, 200, &mut record), WakeRequest::None);
        assert_eq!(
            calls,
            vec![WakeRequest::Display, WakeRequest::System, WakeRequest::None]
        );
        guard.current = WakeRequest::None;
    }

    #[test]
    fn echec_retente_apres_delai_sans_marteler() {
        let mut guard = WakeGuard::new();
        let attempts = std::cell::Cell::new(0);
        let mut fail = |_: WakeRequest| {
            attempts.set(attempts.get() + 1);
            false
        };
        // Échec : l'ancienne demande reste en vigueur.
        assert_eq!(guard.sync_with(WakeRequest::Display, 0, &mut fail), WakeRequest::None);
        assert_eq!(guard.sync_with(WakeRequest::Display, 50, &mut fail), WakeRequest::None);
        assert_eq!(guard.sync_with(WakeRequest::Display, 4_999, &mut fail), WakeRequest::None);
        assert_eq!(attempts.get(), 1, "pas de martelage avant 5 s");
        assert_eq!(guard.sync_with(WakeRequest::Display, 5_000, &mut fail), WakeRequest::None);
        assert_eq!(attempts.get(), 2, "retenté après le délai");
        // Demande changée : l'échec précédent ne bloque rien.
        let mut ok = |_: WakeRequest| true;
        assert_eq!(guard.sync_with(WakeRequest::System, 5_050, &mut ok), WakeRequest::System);
        guard.current = WakeRequest::None;
    }

    #[test]
    fn echec_de_relache_garde_la_demande_puis_reussit() {
        let mut guard = WakeGuard::new();
        let mut ok = |_: WakeRequest| true;
        assert_eq!(guard.sync_with(WakeRequest::Display, 0, &mut ok), WakeRequest::Display);
        let mut fail = |_: WakeRequest| false;
        // Relâche en échec : la demande reste dite en vigueur,
        // jamais annoncée relâchée à tort.
        assert_eq!(guard.sync_with(WakeRequest::None, 50, &mut fail), WakeRequest::Display);
        assert_eq!(guard.current(), WakeRequest::Display);
        assert_eq!(guard.sync_with(WakeRequest::None, 5_050, &mut ok), WakeRequest::None);
        guard.current = WakeRequest::None;
    }

    #[test]
    fn autre_thread_ne_pose_ni_ne_relache() {
        let mut guard = WakeGuard::new();
        let mut ok = |_: WakeRequest| true;
        assert_eq!(guard.sync_with(WakeRequest::Display, 0, &mut ok), WakeRequest::Display);
        // Propriétaire fictif différent : toute synchronisation
        // est refusée, la demande en vigueur est inchangée.
        let other = std::thread::spawn(|| std::thread::current().id())
            .join().unwrap();
        guard.owner = Some(other);
        let mut calls = 0;
        let mut record = |_: WakeRequest| { calls += 1; true };
        assert_eq!(guard.sync_with(WakeRequest::None, 50, &mut record), WakeRequest::Display);
        assert_eq!(calls, 0, "aucun appel système hors propriétaire");
        guard.shutdown();
        assert_eq!(guard.current(), WakeRequest::Display);
        guard.owner = None;
        guard.current = WakeRequest::None;
    }

    #[test]
    fn branchement_interface_verrouille() {
        // L'interface doit synchroniser la garde avec l'état
        // réel et le réglage, et la relâcher à la fermeture :
        // un module pur non branché ne garde aucun écran.
        let main = include_str!("main.rs");
        for needle in [
            "pandia_neuf::power::WakeGuard::new()",
            "pandia_neuf::power::desired(",
            "\"general.prevent_sleep\"",
            "wake.borrow_mut().shutdown();",
        ] {
            assert!(main.contains(needle), "branchement manquant : {needle}");
        }
        let panels = include_str!("panels.rs");
        assert!(panels.contains("\"general.prevent_sleep\""));
    }
}
