//! Registre d'actions unique : barre, menus, raccourcis et
//! touches média consomment les mêmes actions ; coches/grisés
//! dérivés de l'état réel, jamais factices.

use crate::state::{MainMode, PlayerState};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    OpenFile,
    OpenUrl,
    PlayPause,
    SeekBack10,
    SeekForward10,
    Previous,
    Next,
    VolumeUp,
    VolumeDown,
    Mute,
    Fullscreen,
    MiniPlayer,
    Pip,
    PlaylistSidebar,
    QuickSettings,
    Settings,
    History,
    Screenshot,
    Quit,
}

impl Action {
    pub const ALL: &'static [Action] = &[
        Action::OpenFile, Action::OpenUrl, Action::PlayPause,
        Action::SeekBack10, Action::SeekForward10, Action::Previous,
        Action::Next, Action::VolumeUp, Action::VolumeDown, Action::Mute,
        Action::Fullscreen, Action::MiniPlayer, Action::Pip,
        Action::PlaylistSidebar, Action::QuickSettings, Action::Settings,
        Action::History, Action::Screenshot, Action::Quit,
    ];

    pub fn label_fr(self) -> &'static str {
        match self {
            Action::OpenFile => "Ouvrir un fichier…",
            Action::OpenUrl => "Ouvrir une adresse…",
            Action::PlayPause => "Lecture / Pause",
            Action::SeekBack10 => "Reculer de 10 s",
            Action::SeekForward10 => "Avancer de 10 s",
            Action::Previous => "Précédent",
            Action::Next => "Suivant",
            Action::VolumeUp => "Volume +",
            Action::VolumeDown => "Volume −",
            Action::Mute => "Couper le son",
            Action::Fullscreen => "Plein écran",
            Action::MiniPlayer => "Mini-lecteur",
            Action::Pip => "Image dans l'image",
            Action::PlaylistSidebar => "Playlist et chapitres",
            Action::QuickSettings => "Réglages rapides",
            Action::Settings => "Réglages…",
            Action::History => "Historique",
            Action::Screenshot => "Capture d'écran",
            Action::Quit => "Quitter",
        }
    }

    pub fn enabled(self, s: &PlayerState) -> bool {
        match self {
            Action::OpenFile | Action::OpenUrl | Action::Settings
            | Action::History | Action::Quit | Action::VolumeUp
            | Action::VolumeDown | Action::Mute => true,
            Action::Fullscreen | Action::Pip | Action::Screenshot => {
                s.has_media && s.mode == MainMode::Video
            }
            _ => s.has_media,
        }
    }

    /// Coche affichée, dérivée de l'état (None = pas de coche).
    pub fn checked(self, s: &PlayerState) -> Option<bool> {
        match self {
            Action::Fullscreen => Some(s.fullscreen),
            Action::MiniPlayer => Some(s.mode == MainMode::Mini),
            Action::Pip => Some(s.mode == MainMode::Pip),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grises_sans_media() {
        let s = PlayerState::new();
        assert!(!Action::PlayPause.enabled(&s));
        assert!(!Action::Fullscreen.enabled(&s));
        assert!(Action::OpenFile.enabled(&s));
    }
    #[test]
    fn coches_reelles() {
        let mut s = PlayerState::new();
        s.open_media("F", false);
        assert_eq!(Action::Fullscreen.checked(&s), Some(false));
        s.fullscreen = true;
        assert_eq!(Action::Fullscreen.checked(&s), Some(true));
        assert_eq!(Action::PlayPause.checked(&s), None);
    }
    #[test]
    fn libelles_fr_non_vides() {
        for a in Action::ALL {
            assert!(!a.label_fr().is_empty());
        }
    }
}
