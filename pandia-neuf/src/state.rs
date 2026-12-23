//! État composé orthogonal (plan tour 4) : mode principal +
//! panneaux + fenêtres secondaires + plein écran, jamais un
//! enum unique qui écrase les combinaisons.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum MainMode {
    #[default]
    Welcome,
    Video,
    Music,
    Mini,
    Pip,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Sidebar {
    #[default]
    None,
    PlaylistChapters,
    QuickSettings,
    Plugins,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlayerState {
    pub mode: MainMode,
    pub left_sidebar: Sidebar,
    pub right_sidebar: Sidebar,
    pub settings_open: bool,
    pub history_open: bool,
    pub fullscreen: bool,
    pub has_media: bool,
    /// Le média en cours est un fichier audio (MP3…) : pas
    /// d'image vidéo à montrer, pochette/panda à la place.
    /// Distinct de la présentation musique carrée
    /// (`music_mode.rs`) : quitter le carré pendant un MP3
    /// garde la pochette en grande fenêtre, et le carré sur
    /// un film masque l'image sans changer le fichier.
    pub audio_only: bool,
    pub paused: bool,
    pub muted: bool,
    pub title: String,
    pub position_s: f64,
    pub duration_s: f64,
    /// Secondes tamponnées en avance (libmpv
    /// `demuxer-cache-duration`), 0 inconnu/local.
    pub buffered_ahead_s: f64,
    pub volume: f64, // 0..=max_volume (50..200, défaut 130)
    pub speed: f64,
    /// Génération : tout événement d'une génération inférieure
    /// est obsolète (changement de fichier) et rejeté.
    pub generation: u64,
    /// Notice « images perdues » déjà montrée pour ce
    /// média (une seule fois, jamais de promesse fausse :
    /// l'interpolation est coupée par défaut, audit
    /// 23 déc. 2026).
    pub dropped_frames_notice_shown: bool,
}

impl PlayerState {
    pub fn new() -> Self {
        Self { volume: 100.0, speed: 1.0, paused: true, ..Default::default() }
    }
    pub fn open_media(&mut self, title: impl Into<String>, audio_only: bool) {
        self.generation += 1;
        self.has_media = true;
        self.audio_only = audio_only;
        self.paused = false;
        self.title = title.into();
        self.position_s = 0.0;
        self.dropped_frames_notice_shown = false;
        self.duration_s = 0.0;
        self.buffered_ahead_s = 0.0;
        self.mode = if audio_only { MainMode::Music } else { MainMode::Video };
    }
    pub fn close_media(&mut self) {
        self.generation += 1;
        self.has_media = false;
        self.buffered_ahead_s = 0.0;
        self.audio_only = false;
        self.paused = true;
        self.mode = MainMode::Welcome;
        self.fullscreen = false;
    }
    pub fn accept(&self, generation: u64) -> bool {
        generation == self.generation
    }
    pub fn progress(&self) -> f32 {
        if self.duration_s > 0.0 && self.position_s.is_finite() {
            (self.position_s / self.duration_s).clamp(0.0, 1.0) as f32
        } else {
            0.0
        }
    }
    /// Fraction tamponnée de la progression, dépasser
    /// IINA : segment voilé distinct entre écoulé et
    /// piste, flux réseau à durée connue seulement
    /// (un film local lu en avance énorme changerait
    /// toute la piste sans information utile, un direct
    /// sans durée n'a pas de fraction honnête). Jamais
    /// derrière l'écoulé, jamais au-delà de la fin,
    /// tampon négligeable = écoulé seul, rien inventé.
    pub fn buffered_progress(&self, stream: bool) -> f32 {
        let played = self.progress();
        if !stream || self.duration_s <= 0.0
            || !self.buffered_ahead_s.is_finite()
            || self.buffered_ahead_s < 0.5 {
            return played;
        }
        (((self.position_s.max(0.0) + self.buffered_ahead_s)
            / self.duration_s).clamp(0.0, 1.0) as f32)
            .max(played)
    }
    /// Assainit toute valeur venue de libmpv (NaN/infini/négatif
    /// rejetés, bornes volume 0..=200, vitesse 0.25..=16).
    pub fn sanitize(&mut self) {
        if !self.position_s.is_finite() || self.position_s < 0.0 { self.position_s = 0.0; }
        if !self.duration_s.is_finite() || self.duration_s < 0.0 { self.duration_s = 0.0; }
        if !self.buffered_ahead_s.is_finite() || self.buffered_ahead_s < 0.0 {
            self.buffered_ahead_s = 0.0;
        }
        if self.duration_s > 0.0 && self.position_s > self.duration_s {
            self.position_s = self.duration_s;
        }
        self.volume = if self.volume.is_finite() { self.volume.clamp(0.0, 200.0) } else { 100.0 };
        self.speed = if self.speed.is_finite() && self.speed > 0.0 {
            self.speed.clamp(0.25, 16.0)
        } else { 1.0 };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn orthogonal() {
        let mut s = PlayerState::new();
        s.open_media("Film", false);
        s.right_sidebar = Sidebar::QuickSettings;
        s.settings_open = true;
        s.fullscreen = true;
        assert_eq!(s.mode, MainMode::Video);
        assert!(s.settings_open && s.fullscreen);
        s.close_media();
        assert_eq!(s.mode, MainMode::Welcome);
        assert!(!s.fullscreen);
    }
    #[test]
    fn generation_rejette_obsolete() {
        let mut s = PlayerState::new();
        s.open_media("A", false);
        let g = s.generation;
        s.open_media("B", false);
        assert!(!s.accept(g));
        assert!(s.accept(s.generation));
    }
    #[test]
    fn sanitize_valeurs_mpv() {
        let mut s = PlayerState::new();
        s.position_s = f64::NAN; s.duration_s = -5.0;
        s.volume = 999.0; s.speed = f64::INFINITY;
        s.sanitize();
        assert_eq!((s.position_s, s.duration_s, s.volume, s.speed), (0.0, 0.0, 200.0, 1.0));
        assert_eq!(s.progress(), 0.0);
    }
    #[test]
    fn tampon_flux_seulement_borne() {
        let mut s = PlayerState::new();
        s.duration_s = 100.0;
        s.position_s = 40.0;
        s.buffered_ahead_s = 25.0;
        assert_eq!(s.buffered_progress(true), 0.65);
        // Film local : aucun segment, écoulé seul.
        assert_eq!(s.buffered_progress(false), 0.4);
        // Tampon négligeable ou invalide : rien inventé.
        s.buffered_ahead_s = 0.2;
        assert_eq!(s.buffered_progress(true), 0.4);
        s.buffered_ahead_s = f64::NAN;
        s.sanitize();
        assert_eq!(s.buffered_ahead_s, 0.0);
        assert_eq!(s.buffered_progress(true), 0.4);
        // Jamais au-delà de la fin ni derrière l'écoulé.
        s.buffered_ahead_s = 500.0;
        assert_eq!(s.buffered_progress(true), 1.0);
        s.duration_s = 0.0;
        assert_eq!(s.buffered_progress(true), 0.0);
        // Nouveau média : tampon remis à zéro.
        s.open_media("Flux", false);
        assert_eq!(s.buffered_ahead_s, 0.0);
    }
    #[test]
    fn progression_bornee() {
        let mut s = PlayerState::new();
        s.duration_s = 100.0;
        s.position_s = 150.0;
        assert_eq!(s.progress(), 1.0);
        s.duration_s = 0.0;
        assert_eq!(s.progress(), 0.0);
    }
}
