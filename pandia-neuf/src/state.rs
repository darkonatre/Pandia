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
    pub volume: f64, // 0..=max_volume (50..200, défaut 130)
    pub speed: f64,
    /// Génération : tout événement d'une génération inférieure
    /// est obsolète (changement de fichier) et rejeté.
    pub generation: u64,
    pub interpolation_cut: bool,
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
        self.interpolation_cut = false;
        self.duration_s = 0.0;
        self.mode = if audio_only { MainMode::Music } else { MainMode::Video };
    }
    pub fn close_media(&mut self) {
        self.generation += 1;
        self.has_media = false;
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
    /// Assainit toute valeur venue de libmpv (NaN/infini/négatif
    /// rejetés, bornes volume 0..=200, vitesse 0.25..=16).
    pub fn sanitize(&mut self) {
        if !self.position_s.is_finite() || self.position_s < 0.0 { self.position_s = 0.0; }
        if !self.duration_s.is_finite() || self.duration_s < 0.0 { self.duration_s = 0.0; }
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
    fn progression_bornee() {
        let mut s = PlayerState::new();
        s.duration_s = 100.0;
        s.position_s = 150.0;
        assert_eq!(s.progress(), 1.0);
        s.duration_s = 0.0;
        assert_eq!(s.progress(), 0.0);
    }
}
