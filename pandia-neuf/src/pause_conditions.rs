//! Conditions de pause/reprise façon IINA (Réglages >
//! Général > Lecture) : pause quand la fenêtre est
//! minimisée ou inactive, lecture à l'entrée en plein
//! écran, pause à la sortie du plein écran.
//!
//! Modèle pur, observé au cycle d'interface : aucune
//! reprise d'une pause manuelle. Seule une pause posée
//! par ce modèle est reprise quand sa cause disparaît.
//! Si l'utilisateur relance lui-même pendant la cause
//! (touche média, barre des tâches), le modèle se tait
//! jusqu'à disparition de cette cause, puis se réarme.
//! Tous les réglages sont coupés par défaut : sans
//! opt-in explicite, comportement historique inchangé.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Config {
    pub pause_minimized: bool,
    pub pause_inactive: bool,
    pub play_on_fullscreen_enter: bool,
    pub pause_on_fullscreen_exit: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Observation {
    /// Identité du média courant (chemin ou adresse) :
    /// un changement réarme le modèle, la nouvelle piste
    /// n'hérite ni de la pause auto ni du silence.
    pub media_id: String,
    pub has_media: bool,
    pub paused: bool,
    pub minimized: bool,
    /// `None` = inconnu (premier plan illisible) : la
    /// dernière valeur connue est conservée, jamais
    /// inventée.
    pub active: Option<bool>,
    pub fullscreen: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    None,
    Pause,
    Resume,
}

const REASON_MINIMIZED: u8 = 1;
const REASON_INACTIVE: u8 = 2;

#[derive(Clone, Debug, Default)]
pub struct PauseConditions {
    media_id: String,
    prev_fullscreen: Option<bool>,
    last_active: Option<bool>,
    /// Pause posée par ce modèle, reprise à la
    /// disparition des causes.
    auto_paused: bool,
    auto_reasons: u8,
    prev_config: Config,
    pending_reasons: u8,
    pending_cycles: u8,
    /// Causes pour lesquelles l'utilisateur a relancé
    /// lui-même : silence jusqu'à leur disparition.
    suppressed: u8,
}

impl PauseConditions {
    pub fn new() -> Self {
        Self::default()
    }

    fn reasons(&self, config: &Config, obs: &Observation) -> u8 {
        let mut reasons = 0;
        if config.pause_minimized && obs.minimized {
            reasons |= REASON_MINIMIZED;
        }
        if config.pause_inactive && self.last_active == Some(false) {
            reasons |= REASON_INACTIVE;
        }
        reasons
    }

    pub fn observe(&mut self, config: &Config, obs: &Observation) -> Action {
        if obs.media_id != self.media_id {
            self.media_id = obs.media_id.clone();
            self.auto_paused = false;
            self.auto_reasons = 0;
            self.pending_reasons = 0;
            self.pending_cycles = 0;
            self.suppressed = 0;
            self.prev_fullscreen = Some(obs.fullscreen);
        }
        if let Some(active) = obs.active {
            self.last_active = Some(active);
        }
        if !obs.has_media {
            self.auto_paused = false;
            self.auto_reasons = 0;
            self.pending_reasons = 0;
            self.pending_cycles = 0;
            self.suppressed = 0;
            self.prev_fullscreen = Some(obs.fullscreen);
            return Action::None;
        }

        let reasons = self.reasons(config, obs);
        // Couper un réglage pendant sa pause auto annule
        // la reprise sans relancer : l'utilisateur a pris
        // la main, la lecture reste en pause.
        if self.auto_paused {
            let mut cancelled = 0;
            if self.prev_config.pause_minimized && !config.pause_minimized {
                cancelled |= REASON_MINIMIZED;
            }
            if self.prev_config.pause_inactive && !config.pause_inactive {
                cancelled |= REASON_INACTIVE;
            }
            if cancelled & self.auto_reasons != 0 {
                self.auto_reasons &= !cancelled;
                if self.auto_reasons == 0 {
                    self.auto_paused = false;
                    self.suppressed = reasons;
                }
            }
        }
        self.prev_config = *config;
        // Le silence ne vaut que pour les causes encore
        // présentes : une cause disparue se réarme.
        self.suppressed &= reasons;

        // Transitions plein écran d'abord : geste
        // explicite de l'utilisateur, prioritaire sur les
        // causes minimisé/inactif du même cycle.
        let fullscreen_changed = self
            .prev_fullscreen
            .is_some_and(|prev| prev != obs.fullscreen);
        self.prev_fullscreen = Some(obs.fullscreen);
        if fullscreen_changed && obs.fullscreen && config.play_on_fullscreen_enter {
            if obs.paused {
                self.auto_paused = false;
                self.auto_reasons = 0;
                self.suppressed = reasons;
                return Action::Resume;
            }
            return Action::None;
        }
        if fullscreen_changed && !obs.fullscreen && config.pause_on_fullscreen_exit {
            if !obs.paused {
                // Pause volontaire du réglage, pas une
                // pause auto : jamais reprise toute seule.
                self.auto_paused = false;
                self.auto_reasons = 0;
                self.suppressed = reasons;
                return Action::Pause;
            }
            return Action::None;
        }

        if self.auto_paused && !obs.paused {
            // Relance manuelle pendant la cause : on se
            // tait pour ces causes jusqu'à disparition.
            self.auto_paused = false;
            self.auto_reasons = 0;
            self.suppressed = reasons;
            return Action::None;
        }
        if reasons != 0 && reasons & !self.suppressed != 0 {
            if !obs.paused {
                // Anti-vacillation : 3 cycles stables
                // (aperçu Alt-Tab annulé, bascule brève)
                // avant de couper le son.
                if self.pending_reasons == reasons {
                    self.pending_cycles = self.pending_cycles.saturating_add(1);
                } else {
                    self.pending_reasons = reasons;
                    self.pending_cycles = 1;
                }
                if self.pending_cycles >= 3 {
                    self.auto_paused = true;
                    self.auto_reasons = reasons;
                    self.pending_reasons = 0;
                    self.pending_cycles = 0;
                    return Action::Pause;
                }
                return Action::None;
            }
            // Déjà en pause (manuelle) : on ne s'approprie
            // pas la pause, aucune reprise ensuite.
            return Action::None;
        }
        if reasons == 0 {
            self.pending_reasons = 0;
            self.pending_cycles = 0;
        }
        if reasons == 0 && self.auto_paused {
            self.auto_paused = false;
            self.auto_reasons = 0;
            if obs.paused {
                return Action::Resume;
            }
        }
        Action::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obs(paused: bool, minimized: bool, active: Option<bool>, fullscreen: bool) -> Observation {
        Observation {
            media_id: "film.mkv".into(),
            has_media: true,
            paused,
            minimized,
            active,
            fullscreen,
        }
    }

    fn run(m: &mut PauseConditions, c: &Config, o: &Observation) -> Action {
        let mut action = Action::None;
        for _ in 0..3 {
            let a = m.observe(c, o);
            if a != Action::None {
                action = a;
            }
        }
        action
    }

    fn config() -> Config {
        Config {
            pause_minimized: true,
            pause_inactive: true,
            play_on_fullscreen_enter: true,
            pause_on_fullscreen_exit: true,
        }
    }

    #[test]
    fn defauts_coupes_rien_ne_bouge() {
        let mut m = PauseConditions::new();
        let off = Config::default();
        assert_eq!(run(&mut m, &off, &obs(false, true, Some(false), false)), Action::None);
        assert_eq!(run(&mut m, &off, &obs(true, false, Some(true), true)), Action::None);
        assert_eq!(run(&mut m, &off, &obs(false, false, Some(true), false)), Action::None);
    }

    #[test]
    fn minimise_pause_puis_reprise() {
        let mut m = PauseConditions::new();
        let c = config();
        assert_eq!(run(&mut m, &c, &obs(false, false, Some(true), false)), Action::None);
        assert_eq!(run(&mut m, &c, &obs(false, true, Some(false), false)), Action::Pause);
        assert_eq!(run(&mut m, &c, &obs(true, true, Some(false), false)), Action::None);
        assert_eq!(run(&mut m, &c, &obs(true, false, Some(true), false)), Action::Resume);
    }

    #[test]
    fn pause_manuelle_jamais_reprise() {
        let mut m = PauseConditions::new();
        let c = config();
        assert_eq!(run(&mut m, &c, &obs(true, false, Some(true), false)), Action::None);
        assert_eq!(run(&mut m, &c, &obs(true, true, Some(false), false)), Action::None);
        assert_eq!(run(&mut m, &c, &obs(true, false, Some(true), false)), Action::None);
    }

    #[test]
    fn relance_manuelle_silence_puis_rearme() {
        let mut m = PauseConditions::new();
        let c = config();
        assert_eq!(run(&mut m, &c, &obs(false, true, Some(false), false)), Action::Pause);
        // Touche média : lecture relancée fenêtre minimisée.
        assert_eq!(run(&mut m, &c, &obs(false, true, Some(false), false)), Action::None);
        assert_eq!(run(&mut m, &c, &obs(false, true, Some(false), false)), Action::None);
        // Retour fenêtre : réarmement, nouveau cycle complet.
        assert_eq!(run(&mut m, &c, &obs(false, false, Some(true), false)), Action::None);
        assert_eq!(run(&mut m, &c, &obs(false, true, Some(false), false)), Action::Pause);
    }

    #[test]
    fn inactif_seul_et_actif_inconnu() {
        let mut m = PauseConditions::new();
        let c = config();
        assert_eq!(run(&mut m, &c, &obs(false, false, Some(true), false)), Action::None);
        assert_eq!(run(&mut m, &c, &obs(false, false, Some(false), false)), Action::Pause);
        // Premier plan illisible : dernière valeur gardée.
        assert_eq!(run(&mut m, &c, &obs(true, false, None, false)), Action::None);
        assert_eq!(run(&mut m, &c, &obs(true, false, Some(true), false)), Action::Resume);
    }

    #[test]
    fn causes_cumulees_une_seule_reprise() {
        let mut m = PauseConditions::new();
        let c = Config { pause_minimized: true, pause_inactive: true, ..Default::default() };
        assert_eq!(run(&mut m, &c, &obs(false, false, Some(false), false)), Action::Pause);
        assert_eq!(run(&mut m, &c, &obs(true, true, Some(false), false)), Action::None);
        // Restaurée mais toujours inactive : pas de reprise.
        assert_eq!(run(&mut m, &c, &obs(true, false, Some(false), false)), Action::None);
        assert_eq!(run(&mut m, &c, &obs(true, false, Some(true), false)), Action::Resume);
    }

    #[test]
    fn plein_ecran_entree_lecture_sortie_pause_sans_reprise() {
        let mut m = PauseConditions::new();
        let c = config();
        assert_eq!(run(&mut m, &c, &obs(true, false, Some(true), false)), Action::None);
        assert_eq!(run(&mut m, &c, &obs(true, false, Some(true), true)), Action::Resume);
        assert_eq!(run(&mut m, &c, &obs(false, false, Some(true), true)), Action::None);
        assert_eq!(run(&mut m, &c, &obs(false, false, Some(true), false)), Action::Pause);
        // La pause de sortie n'est pas reprise toute seule.
        assert_eq!(run(&mut m, &c, &obs(true, false, Some(true), false)), Action::None);
    }

    #[test]
    fn reglage_coupe_en_cours_ne_relance_pas() {
        let mut m = PauseConditions::new();
        let c = config();
        assert_eq!(run(&mut m, &c, &obs(false, true, Some(false), false)), Action::Pause);
        let off = Config::default();
        assert_eq!(run(&mut m, &off, &obs(true, true, Some(false), false)), Action::None);
        assert_eq!(run(&mut m, &off, &obs(true, false, Some(true), false)), Action::None);
    }

    #[test]
    fn changement_media_rearme() {
        let mut m = PauseConditions::new();
        let c = config();
        assert_eq!(run(&mut m, &c, &obs(false, true, Some(false), false)), Action::Pause);
        assert_eq!(run(&mut m, &c, &obs(false, true, Some(false), false)), Action::None);
        let mut next = obs(false, true, Some(false), false);
        next.media_id = "autre.mkv".into();
        assert_eq!(run(&mut m, &c, &next), Action::Pause);
    }

    #[test]
    fn sans_media_rien() {
        let mut m = PauseConditions::new();
        let c = config();
        let mut o = obs(false, true, Some(false), false);
        o.has_media = false;
        assert_eq!(run(&mut m, &c, &o), Action::None);
        assert_eq!(run(&mut m, &c, &obs(true, false, Some(true), false)), Action::None);
    }
}
