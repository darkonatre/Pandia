//! Thème par rôles. Seule identité gardée de l'ancien Pandia :
//! le bleu `#3b9bff` et le panda détouré. Surfaces sombres
//! translucides façon cahier IINA, sans flou sur la vidéo
//! (Redouane 14:23 : aucune limite RAM/CPU, mais le flou temps
//! réel sur vidéo reste écarté tant qu'il n'est pas prouvé
//! stable — la totale passe par libmpv, pas par un effet qui
//! saccade).

pub const BLUE: u32 = 0x3b9bff;
pub const SURFACE: u32 = 0x10141c; // fond fenêtre / accueil
pub const OSC_BG_ALPHA: f32 = 0.78;
pub const TEXT: u32 = 0xffffff;
pub const TEXT_SECONDARY: u32 = 0x93a3b8;

/// Échelle typographique IINA relevée : 20/14/13/12/11/9.
pub const FONT_SCALE: [f32; 6] = [20.0, 14.0, 13.0, 12.0, 11.0, 9.0];

/// Durées d'animation IINA relevées (ms), désactivables.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Animations {
    pub enabled: bool,
}
impl Animations {
    pub const OSC_FADE_MS: u64 = 250;
    pub const SIDEBAR_MS: u64 = 240;
    pub const TABS_MS: u64 = 300;
    pub const CONTROLS_MS: u64 = 200;
    pub const OSD_OUT_MS: u64 = 500;
    pub fn dur(&self, ms: u64) -> u64 {
        if self.enabled { ms } else { 0 }
    }
}
impl Default for Animations {
    fn default() -> Self { Self { enabled: true } }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bleu_pandia_exact() {
        assert_eq!(BLUE, 0x3b9bff);
    }
    #[test]
    fn animations_coupables() {
        let off = Animations { enabled: false };
        assert_eq!(off.dur(Animations::OSC_FADE_MS), 0);
        assert_eq!(Animations::default().dur(250), 250);
    }
}
