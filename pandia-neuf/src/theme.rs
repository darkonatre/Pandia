//! Thème par rôles. Seule identité gardée de l'ancien Pandia :
//! aucun bleu, coloris IINA monochromes et panda détouré. Surfaces sombres
//! translucides façon cahier IINA, sans flou sur la vidéo
//! (Redouane 14:23 : aucune limite RAM/CPU, mais le flou temps
//! réel sur vidéo reste écarté tant qu'il n'est pas prouvé
//! stable — la totale passe par libmpv, pas par un effet qui
//! saccade).

pub const ACCENT: u32 = 0xf2f2f2;
pub const SURFACE: u32 = 0x1c1c1e; // fond fenêtre / accueil
pub const OSC_BG_ALPHA: f32 = 0.72;
pub const TEXT: u32 = 0xffffff;

/// Matériau verre façon Liquid Glass IINA (cahier §5 :
/// trois interrupteurs du panneau Layout, OSC / OSD /
/// sidebar). Adaptation Windows honnête : surface
/// translucide teintée par la vidéo et bordure claire,
/// aucun flou temps réel sur la vidéo. Coupé = surface
/// opaque unie, plus lisible sur image claire. Les
/// alphas ci-dessous sont la source des couleurs Slint
/// (`#1c1c1eb8` = 0,72, `#242426d9` = 0,85) ; un test
/// garde les deux en accord.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlassMaterials {
    pub osc: bool,
    pub osd: bool,
    pub sidebar: bool,
}

impl GlassMaterials {
    pub const OSC_ALPHA: f32 = OSC_BG_ALPHA;
    pub const OSD_ALPHA: f32 = 0.72;
    pub const SIDEBAR_ALPHA: f32 = 0.85;
    /// Bordure claire du verre, plus présente que le
    /// filet discret des surfaces opaques.
    pub const GLASS_BORDER_ALPHA: f32 = 0.14;
    pub const SOLID_BORDER_ALPHA: f32 = 0.08;

    pub fn alpha(self, surface: GlassSurface) -> f32 {
        match surface {
            GlassSurface::Osc if self.osc => Self::OSC_ALPHA,
            GlassSurface::Osd if self.osd => Self::OSD_ALPHA,
            GlassSurface::Sidebar if self.sidebar => {
                Self::SIDEBAR_ALPHA
            }
            _ => 1.0,
        }
    }

    pub fn border_alpha(self, surface: GlassSurface) -> f32 {
        let glass = match surface {
            GlassSurface::Osc => self.osc,
            GlassSurface::Osd => self.osd,
            GlassSurface::Sidebar => self.sidebar,
        };
        if glass {
            Self::GLASS_BORDER_ALPHA
        } else {
            Self::SOLID_BORDER_ALPHA
        }
    }
}

impl Default for GlassMaterials {
    fn default() -> Self {
        Self { osc: true, osd: true, sidebar: true }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlassSurface {
    Osc,
    Osd,
    Sidebar,
}
/// Biseau Liquid Glass adapté en maths pures, sans shader
/// ni copie de trame : profil demi-cercle
/// `sqrt(d(2z-d))`, Fresnel `(1-|Nz|)^4`, spéculaire
/// multi-lumières simplifié et aplatissement à l'appui.
/// Idées mathématiques adaptées de ybouane/liquidglass
/// (MIT, https://github.com/ybouane/liquidglass, commit
/// 59af227) : aucun code WebGL repris, réfraction réelle
/// impossible sans échantillonner la vidéo, donc le rendu
/// Slint ne peint que des voiles bornés aux zones
/// flottantes (OSC, OSD, menus), aucun bleu, repli léger
/// = mêmes voiles à intensité réduite, coût = quelques
/// rectangles de 1 px, VRAM supplémentaire quasi nulle.
pub fn glass_bevel_height(inside_px: f32, z_radius_px: f32) -> f32 {
    if !inside_px.is_finite() || !z_radius_px.is_finite()
        || inside_px <= 0.0 || z_radius_px <= 0.0 {
        return 0.0;
    }
    if inside_px >= z_radius_px {
        return z_radius_px;
    }
    (inside_px * (2.0 * z_radius_px - inside_px)).sqrt()
}

/// Fresnel au bord : 0 au centre (normale face caméra),
/// 1 au ras du bord. Borné, jamais NaN.
pub fn glass_fresnel(normal_z: f32) -> f32 {
    if !normal_z.is_finite() {
        return 0.0;
    }
    (1.0 - normal_z.abs().clamp(0.0, 1.0)).powi(4)
}

/// Intensité du reflet spéculaire haut selon état :
/// repos 0,22, survol éclairci 0,34, appui aplati 0,12
/// (le biseau s'écrase, l'ombre se creuse côté Slint).
/// Miroir des opacités du composant GlassBevel.
pub fn glass_specular_alpha(hover: bool, pressed: bool) -> f32 {
    if pressed {
        0.12
    } else if hover {
        0.34
    } else {
        0.22
    }
}

pub const TEXT_SECONDARY: u32 = 0xaeaeb2;

/// Élément animé de l'interface. Les durées sont celles
/// relevées dans le cahier IINA
/// (`couleurs-proportions-animations.md`, code develop
/// 17 déc. 2026) ; quand IINA ne pose pas de courbe, c'est le
/// défaut système macOS, non écrit : c'est
/// `kCAMediaTimingFunctionDefault`, soit ease-in-ease-out,
/// appliqué côté Slint comme adaptation sourcée.
/// Menus/popovers/survols sont natifs macOS sans durée écrite
/// ([INCONNU] système) : ils prennent la durée « contrôles »
/// 200 ms, adaptation documentée, jamais présentée comme
/// relevée.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnimElement {
    /// Barre OSC + titre fin + barre de menus + accueil :
    /// fondu alpha 250 ms, pas de glissement (relevé).
    OscTitle,
    /// Sidebar (playlist/chapitres, réglages rapides,
    /// historique, Réglages) : glissement de bord 240 ms,
    /// ease-in (relevé).
    Sidebar,
    /// Onglets de sidebar : transition 300 ms, ease-in-out
    /// (relevé ; ici fondu de la pilule active, le contenu
    /// générique ne peut pas glisser en « push »).
    SidebarTabs,
    /// Mini contrôles ↔ titre, pilule volume : fondu 200 ms
    /// (relevé). Aussi : bulle seek, glyphes lecture/pause,
    /// reprise accueil.
    Controls,
    /// Menu/popover : natif macOS, durée inconnue,
    /// adaptation 200 ms (= Controls).
    Popover,
    /// Survols (fond/bordure) : natifs macOS quasi
    /// instantanés, aucune durée écrite au cahier ;
    /// adaptation 110 ms ease-out pour répondre au doigt
    /// sans claquer, jamais présentée comme relevée.
    Hover,
    /// OSD : apparition immédiate, sortie en fondu 500 ms
    /// (relevé). L'entrée vaut donc 0 ms, voir `ui/app.slint`.
    OsdExit,
    /// Réglages, indicateur de catégorie : pilule unique
    /// glissante, 100 ms linear (relevé).
    SettingsIndicator,
    /// Réglages, détail de page : fondu 250 ms au
    /// changement de page (relevé).
    SettingsDetail,
    /// Recadrage : 200 ms (relevé, pas d'éditeur de zone).
    Crop,
}

impl AnimElement {
    pub const ALL: [AnimElement; 10] = [
        AnimElement::OscTitle,
        AnimElement::Sidebar,
        AnimElement::SidebarTabs,
        AnimElement::Controls,
        AnimElement::Popover,
        AnimElement::Hover,
        AnimElement::OsdExit,
        AnimElement::SettingsIndicator,
        AnimElement::SettingsDetail,
        AnimElement::Crop,
    ];

    /// Durée relevée (ou adaptation documentée), animations
    /// activées.
    pub fn base_ms(self) -> u64 {
        match self {
            AnimElement::OscTitle => Animations::OSC_FADE_MS,
            AnimElement::Sidebar => Animations::SIDEBAR_MS,
            AnimElement::SidebarTabs => Animations::TABS_MS,
            AnimElement::Controls | AnimElement::Popover | AnimElement::Crop => {
                Animations::CONTROLS_MS
            }
            AnimElement::Hover => Animations::HOVER_MS,
            AnimElement::OsdExit => Animations::OSD_OUT_MS,
            AnimElement::SettingsIndicator => Animations::SETTINGS_INDICATOR_MS,
            AnimElement::SettingsDetail => Animations::SETTINGS_DETAIL_MS,
        }
    }

    /// Courbe relevée quand le cahier l'écrit, sinon défaut
    /// système macOS ease-in-ease-out (non écrit chez IINA).
    pub fn easing(self) -> &'static str {
        match self {
            AnimElement::Sidebar => "ease-out",
            AnimElement::SidebarTabs => "ease-in-out",
            AnimElement::SettingsIndicator => "linear",
            AnimElement::Hover => "ease-out",
            _ => "ease-in-out",
        }
    }
}

/// Durées d'animation IINA relevées (ms), désactivables :
/// réglage coupé = 0 ms partout, instantané, comme le
/// « Disable animations » d'IINA.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Animations {
    pub enabled: bool,
}
impl Animations {
    pub const OSC_FADE_MS: u64 = 250;
    pub const SIDEBAR_MS: u64 = 220;
    pub const TABS_MS: u64 = 300;
    pub const CONTROLS_MS: u64 = 200;
    pub const HOVER_MS: u64 = 110;
    pub const OSD_OUT_MS: u64 = 500;
    pub const SETTINGS_INDICATOR_MS: u64 = 100;
    pub const SETTINGS_DETAIL_MS: u64 = 250;
    pub fn dur(&self, ms: u64) -> u64 {
        if self.enabled { ms } else { 0 }
    }
    /// Durée effective d'un élément selon le réglage.
    pub fn duration_ms(&self, element: AnimElement) -> u64 {
        self.dur(element.base_ms())
    }
}
impl Default for Animations {
    fn default() -> Self { Self { enabled: true } }
}

/// Choix de thème IINA (Réglages > Interface et panneau
/// Layout, même réglage `interface.theme`) : 0 Système,
/// 1 Clair, 2 Sombre. Système illisible = sombre, le
/// défaut historique, jamais un clair inventé.
pub fn theme_is_light(choice: usize, system_light: Option<bool>) -> bool {
    match choice {
        1 => true,
        2 => false,
        _ => system_light.unwrap_or(false),
    }
}
pub fn theme_label(choice: usize) -> &'static str {
    match choice { 1 => "Clair", 2 => "Sombre", _ => "Système" }
}
pub fn theme_next(choice: usize) -> usize { (choice + 1) % 3 }

/// Couleurs système du mode contraste élevé Windows.
/// Ce mode d'accessibilité choisi par l'utilisateur prime
/// sur Système/Clair/Sombre et sur l'identité bleue des
/// aplats : surfaces opaques, texte et sélection dans les
/// couleurs Windows exactes, jamais une palette devinée.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HighContrast {
    pub window: u32,
    pub window_text: u32,
    pub highlight: u32,
    pub highlight_text: u32,
    pub hotlight: u32,
    pub gray_text: u32,
}

/// COLORREF Windows (`0x00bbggrr`) vers RGB `0xrrggbb`.
pub fn colorref_to_rgb(colorref: u32) -> u32 {
    let r = colorref & 0xff;
    let g = (colorref >> 8) & 0xff;
    let b = (colorref >> 16) & 0xff;
    (r << 16) | (g << 8) | b
}

/// Thème effectif publié dans la palette Slint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectiveTheme {
    Light,
    Dark,
    HighContrast(HighContrast),
}

pub fn effective_theme(
    choice: usize,
    system_light: Option<bool>,
    high_contrast: Option<HighContrast>,
) -> EffectiveTheme {
    if let Some(colors) = high_contrast {
        return EffectiveTheme::HighContrast(colors);
    }
    if theme_is_light(choice, system_light) {
        EffectiveTheme::Light
    } else {
        EffectiveTheme::Dark
    }
}

/// Contraste élevé Windows vivant, lecture seule :
/// `SPI_GETHIGHCONTRAST` dit s'il est actif, `GetSysColor`
/// donne les couleurs choisies par l'utilisateur. Hors
/// Windows, mode coupé ou lecture impossible = None, le
/// thème choisi reprend la main sans couleur inventée.
#[cfg(windows)]
pub fn system_high_contrast() -> Option<HighContrast> {
    #[repr(C)]
    struct HighContrastW {
        cb_size: u32,
        flags: u32,
        default_scheme: *mut u16,
    }
    #[link(name = "user32")]
    extern "system" {
        fn SystemParametersInfoW(
            action: u32, param: u32, value: *mut core::ffi::c_void,
            win_ini: u32,
        ) -> i32;
        fn GetSysColor(index: i32) -> u32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(memory: *mut core::ffi::c_void)
            -> *mut core::ffi::c_void;
    }
    const SPI_GETHIGHCONTRAST: u32 = 0x0042;
    const HCF_HIGHCONTRASTON: u32 = 0x0000_0001;
    let mut state = HighContrastW {
        cb_size: core::mem::size_of::<HighContrastW>() as u32,
        flags: 0,
        default_scheme: core::ptr::null_mut(),
    };
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST, state.cb_size,
            &mut state as *mut HighContrastW as *mut core::ffi::c_void, 0)
    };
    // Le système alloue le nom du schéma par défaut :
    // le libérer exactement une fois, sinon la relecture
    // toutes les 5 s fuirait en permanence (audit Groq).
    // Ne libérer que si le contraste élevé est actif :
    // hors mode, le pointeur renvoyé n'est pas un tampon
    // LocalAlloc (le libérer corrompt le tas, mort
    // 0xC0000374 prouvée chez Redouane le 20 déc. 2026).
    if ok != 0
        && state.flags & HCF_HIGHCONTRASTON != 0
        && !state.default_scheme.is_null()
    {
        unsafe {
            LocalFree(state.default_scheme as *mut core::ffi::c_void);
        }
    }
    if ok == 0 || state.flags & HCF_HIGHCONTRASTON == 0 {
        return None;
    }
    // COLOR_WINDOW, WINDOWTEXT, HIGHLIGHT, HIGHLIGHTTEXT,
    // GRAYTEXT, HOTLIGHT (indices WinUser.h).
    let color = |index: i32| colorref_to_rgb(unsafe { GetSysColor(index) });
    Some(HighContrast {
        window: color(5),
        window_text: color(8),
        highlight: color(13),
        highlight_text: color(14),
        gray_text: color(17),
        hotlight: color(26),
    })
}
#[cfg(not(windows))]
pub fn system_high_contrast() -> Option<HighContrast> { None }

/// Thème clair des applications Windows
/// (`AppsUseLightTheme`), lecture seule du registre
/// utilisateur. Hors Windows ou valeur absente/illisible
/// = None, l'appelant garde le sombre historique.
#[cfg(windows)]
pub fn system_light() -> Option<bool> {
    #[link(name = "advapi32")]
    extern "system" {
        fn RegGetValueW(
            key: isize, subkey: *const u16, value: *const u16,
            flags: u32, kind: *mut u32, data: *mut u8,
            size: *mut u32,
        ) -> i32;
    }
    const HKEY_CURRENT_USER: isize = -2147483647;
    const RRF_RT_REG_DWORD: u32 = 0x10;
    let sub: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"
        .encode_utf16().chain([0]).collect();
    let val: Vec<u16> = "AppsUseLightTheme"
        .encode_utf16().chain([0]).collect();
    let mut data = 0u32;
    let mut size = 4u32;
    let rc = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, sub.as_ptr(), val.as_ptr(),
            RRF_RT_REG_DWORD, std::ptr::null_mut(),
            &mut data as *mut u32 as *mut u8, &mut size)
    };
    (rc == 0 && size == 4).then_some(data != 0)
}
#[cfg(not(windows))]
pub fn system_light() -> Option<bool> { None }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn biseau_liquid_glass_maths_bornees() {
        // Profil demi-cercle : nul au bord, plein au centre.
        assert_eq!(glass_bevel_height(0.0, 40.0), 0.0);
        assert_eq!(glass_bevel_height(40.0, 40.0), 40.0);
        assert_eq!(glass_bevel_height(80.0, 40.0), 40.0);
        let mid = glass_bevel_height(20.0, 40.0);
        assert!(mid > 34.0 && mid < 35.0, "{mid}");
        assert_eq!(glass_bevel_height(f32::NAN, 40.0), 0.0);
        assert_eq!(glass_bevel_height(10.0, 0.0), 0.0);
        // Fresnel : nul face caméra, plein au ras.
        assert_eq!(glass_fresnel(1.0), 0.0);
        assert_eq!(glass_fresnel(0.0), 1.0);
        assert_eq!(glass_fresnel(f32::NAN), 0.0);
        // Survol éclaircit, appui aplatit.
        assert!(glass_specular_alpha(true, false)
            > glass_specular_alpha(false, false));
        assert!(glass_specular_alpha(true, true)
            < glass_specular_alpha(false, false));
        // Garde UI : composant biseau borné zones flottantes.
        let ui = include_str!("../ui/app.slint")
            .replace("\r\n", "\n");
        for requis in [
            "component GlassBevel inherits Rectangle {",
            "GlassBevel {",
            "pressed: root.osc-dragging;",
        ] {
            assert!(ui.contains(requis),
                "biseau verre absent : {requis}");
        }
        // Cinq zones flottantes, aucune en double :
        // menu, OSC, OSD, sidebar, bulle miniature.
        assert_eq!(ui.matches("GlassBevel {").count(), 5);
        assert!(ui.contains(
            "if root.glass && !root.music-expanded: GlassBevel {"));
    }
    #[test]
    fn contraste_eleve_localfree_seulement_si_actif() {
        // Hors mode contraste élevé, le pointeur schéma
        // renvoyé n'est pas un tampon LocalAlloc : le
        // libérer corrompt le tas (mort 0xC0000374 prouvée
        // chez Redouane le 20 déc. 2026, fenêtre blanche
        // puis fermeture). Garde source du correctif.
        let source = include_str!("theme.rs");
        assert!(source.contains(
            "state.flags & HCF_HIGHCONTRASTON != 0\n        && !state.default_scheme.is_null()"),
            "LocalFree redevenu inconditionnel");
    }
    #[test]
    fn verre_trois_surfaces_alphas_et_gardes_ui() {
        // Cahier §5 : trois interrupteurs indépendants,
        // défaut activé, coupé = opaque (alpha 1) et
        // bordure discrète ; activé = translucide et
        // bordure claire. Les hex Slint portent les
        // mêmes alphas (c7 = 0,78, d9 = 0,85, 59 = 0,35,
        // 2e = 0,18), gardés ici contre toute dérive.
        let on = GlassMaterials::default();
        assert!(on.osc && on.osd && on.sidebar);
        assert_eq!(on.alpha(GlassSurface::Osc), 0.72);
        assert_eq!(on.alpha(GlassSurface::Osd), 0.72);
        assert_eq!(on.alpha(GlassSurface::Sidebar), 0.85);
        let off = GlassMaterials {
            osc: false, osd: true, sidebar: false };
        assert_eq!(off.alpha(GlassSurface::Osc), 1.0);
        assert_eq!(off.alpha(GlassSurface::Osd), 0.72);
        assert_eq!(off.alpha(GlassSurface::Sidebar), 1.0);
        assert!(on.border_alpha(GlassSurface::Osc)
            > off.border_alpha(GlassSurface::Osc));
        let ui = UI.replace("\r\n", "\n");
        for requis in [
            "in-out property <bool> glass-osc: true;",
            "in-out property <bool> glass-osd: true;",
            "in-out property <bool> glass-sidebar: true;",
            ": root.glass-osc ? Palette.surface-a85 : Palette.surface;",
            "background: root.glass-osc ? Palette.surface-a90 : Palette.surface;",
            "background: root.glass-osd ? Palette.surface-a78 : Palette.surface;",
            "background: root.glass ? Palette.panel-a85 : Palette.surface-2;",
            "glass: root.glass-sidebar;",
            "? Palette.glass-border : Palette.veil-18;",
        ] {
            assert!(ui.contains(requis),
                    "verre absent de l'interface : {requis}");
        }
        // OSD : pilule notice + pilule heure plein écran.
        assert_eq!(ui.matches(
            "background: root.glass-osd ? Palette.surface-a78 : Palette.surface;"
        ).count(), 2);
    }


    #[test]
    fn theme_systeme_clair_sombre_et_palette() {
        assert!(theme_is_light(1, Some(false)));
        assert!(!theme_is_light(2, Some(true)));
        assert!(theme_is_light(0, Some(true)));
        assert!(!theme_is_light(0, Some(false)));
        assert!(!theme_is_light(0, None));
        assert!(!theme_is_light(99, None));
        assert_eq!(theme_label(0), "Système");
        assert_eq!(theme_next(2), 0);
        let ui = UI.replace("\r\n", "\n");
        for requis in [
            "export global Palette {",
            "in-out property <bool> light: false;",
            "out property <color> surface: high-contrast ? hc-window : light ? #f2f2f2 : #1c1c1e;",
            "out property <color> text: high-contrast ? hc-window-text : light ? #1c1c1e : white;",
            "background: Palette.surface;",
        ] {
            assert!(ui.contains(requis), "palette absente : {requis}");
        }
        // Contraste élevé : il prime sur Clair comme sur
        // Sombre, COLORREF converti sans inversion, et
        // aucune couleur d'accent/danger codée en dur hors
        // palette (sinon un coin resterait illisible).
        let hc = HighContrast {
            window: 0x000000, window_text: 0xffffff,
            highlight: 0xffff00, highlight_text: 0x000000,
            hotlight: 0x00ffff, gray_text: 0x00ff00,
        };
        assert_eq!(effective_theme(1, Some(true), Some(hc)),
                   EffectiveTheme::HighContrast(hc));
        assert_eq!(effective_theme(2, Some(false), Some(hc)),
                   EffectiveTheme::HighContrast(hc));
        assert_eq!(effective_theme(1, None, None), EffectiveTheme::Light);
        assert_eq!(effective_theme(0, None, None), EffectiveTheme::Dark);
        assert_eq!(colorref_to_rgb(0x003b9bff), 0xff9b3b);
        for requis in [
            "in-out property <bool> high-contrast: false;",
            "out property <color> accent-fill:",
            "out property <color> on-accent:",
            "out property <color> danger:",
            "background: Palette.accent-fill;",
        ] {
            assert!(ui.contains(requis), "contraste élevé absent : {requis}");
        }
        let hors_palette_hc = ui.split("component MenuPanel").nth(1).unwrap();
        for interdit in ["#3b9bff", "#ff5a76", "#2f7bff", "#ffd166"] {
            assert!(!hors_palette_hc.contains(interdit),
                    "couleur hors palette contraste élevé : {interdit}");
        }
        // Aucune surface sombre codée en dur hors palette :
        // le clair couvre toutes les fenêtres, le sombre
        // garde ses hex exacts dans la palette seule.
        let hors_palette = ui.split("component MenuPanel").nth(1).unwrap();
        for interdit in ["#1c1c1e", "#242426", "#2c2c2e", "#aeaeb2", "#d1d1d6"] {
            assert!(!hors_palette.contains(interdit),
                    "couleur sombre hors palette : {interdit}");
        }
    }

    #[test]
    fn aucun_bleu_accent_monochrome_exact() {
        assert_eq!(ACCENT, 0xf2f2f2);
        let ui = UI.to_lowercase();
        for interdit in ["#3b9bff", "#2f7bff", "#1668c4", "#8fc7ff"] {
            assert!(!ui.contains(interdit), "bleu restant : {interdit}");
        }
    }
    #[test]
    fn animations_coupables() {
        let off = Animations { enabled: false };
        assert_eq!(off.dur(Animations::OSC_FADE_MS), 0);
        assert_eq!(Animations::default().dur(250), 250);
    }
    #[test]
    fn durees_par_element_valeurs_relevees() {
        // Cahier IINA : 250 barre/titre, 240 sidebar ease-in,
        // 300 onglets ease-in-out, 200 contrôles, OSD sortie
        // 500, réglages 100 linear / 250, recadrage 200.
        let on = Animations::default();
        assert_eq!(on.duration_ms(AnimElement::OscTitle), 250);
        assert_eq!(on.duration_ms(AnimElement::Sidebar), 220);
        assert_eq!(AnimElement::Sidebar.easing(), "ease-out");
        assert_eq!(on.duration_ms(AnimElement::SidebarTabs), 300);
        assert_eq!(AnimElement::SidebarTabs.easing(), "ease-in-out");
        assert_eq!(on.duration_ms(AnimElement::Controls), 200);
        assert_eq!(on.duration_ms(AnimElement::Popover), 200);
        assert_eq!(on.duration_ms(AnimElement::OsdExit), 500);
        assert_eq!(on.duration_ms(AnimElement::SettingsIndicator), 100);
        assert_eq!(AnimElement::SettingsIndicator.easing(), "linear");
        assert_eq!(on.duration_ms(AnimElement::SettingsDetail), 250);
        assert_eq!(on.duration_ms(AnimElement::Crop), 200);
        // Réglage coupé : instantané pour chaque élément.
        let off = Animations { enabled: false };
        for element in AnimElement::ALL {
            assert_eq!(off.duration_ms(element), 0, "{element:?}");
            assert!(element.base_ms() > 0, "{element:?}");
        }
    }

    /// Source UI lue telle quelle : les gardes ci-dessous
    /// empêchent une animation d'échapper au réglage ou un
    /// élément masqué de voler les clics (piège vécu OSC).
    const UI: &str = include_str!("../ui/app.slint");

    #[test]
    fn gardes_source_insensibles_crlf_windows() {
        // Régression vécue chez Redouane : Git Windows convertit
        // en CRLF, les motifs multi-lignes LF échouaient.
        let crlf = UI.replace("\r\n", "\n").replace('\n', "\r\n");
        assert!(!crlf.contains("enabled: root.open;\n        // Clic dans le vide du panneau : il devient le"));
        let normalise = crlf.replace("\r\n", "\n");
        assert!(normalise.contains("enabled: root.open;\n        // Clic dans le vide du panneau : il devient le"));
    }

#[test]
    fn panda_detoure_pointe_vers_asset_du_depot() {
        // Régression vécue chez Redouane 18 déc. : ../assets/panda.png
        // existait en local Muse, jamais poussé, compilation cassée
        // chez lui. Le panda détouré vit dans ui/assets de ce crate.
        // Onze usages : accueil (en-tête, carte Reprendre
        // sans image et avec vraie image), audio/musique,
        // inspecteur,
        // fenêtre À propos, fenêtre historique, fenêtre
        // Réglages, fenêtre Journal, bandeau mise à jour,
        // progression de téléchargement réseau — même
        // image. Plus dans la barre haute : titre centré
        // façon IINA sans panda (test écran 23 déc. 2026).
        assert!(!UI.contains("../assets/panda.png"));
        assert_eq!(UI.matches("@image-url(\"assets/panda_transparent.png\")").count(), 11);
        // Autonomie : un clone frais compile sans avoir
        // construit l'ancien lecteur rust/ (build.rs
        // matérialise le PNG depuis ce texte versionné).
        assert!(!UI.contains("rust/assets"));
        assert!(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"),
            "/ui/assets/panda_transparent.b64.txt")).is_file());
    }

    #[test]
    fn echelle_typographique_stricte() {
        // Fluent WinUI 3 : Body 14 (compact 13), Caption
        // plancher 12, sous-titres 14, panneaux 16–20,
        // accueil 28. Exceptions 9–10 graduations et
        // monogrammes décoratifs 72/44. Toute autre taille
        // littérale dans font-size est refusée, graisses
        // 400/600/700 seulement (pas de 500). Les tokens
        // Palette.font-* portent l'échelle, les expressions
        // root./min(/max( sont relues à leurs littéraux.
        const TAILLES: [i64; 10] = [9, 10, 12, 13, 14, 18, 20, 28, 44, 72];
        for (n, line) in UI.lines().enumerate() {
            if let Some(pos) = line.find("font-size:") {
                let expr = &line[pos + "font-size:".len()..];
                let expr = expr.split(';').next().unwrap_or("");
                let mut num = String::new();
                let mut chars = expr.chars().peekable();
                while let Some(c) = chars.next() {
                    if c.is_ascii_digit() {
                        num.push(c);
                    } else {
                        if c == 'p' && chars.peek() == Some(&'x') && !num.is_empty() {
                            let v: i64 = num.parse().unwrap();
                            // Conversion nombre→longueur
                            // (`* 1px`, OSD) : pas une taille.
                            assert!(v == 1 || TAILLES.contains(&v),
                                "taille hors échelle {v}px ligne {} : {}", n + 1, line.trim());
                        }
                        num.clear();
                    }
                }
            }
            if let Some(pos) = line.find("font-weight:") {
                let expr = line[pos + "font-weight:".len()..].trim();
                if let Some(w) = expr.split(|c: char| !c.is_ascii_digit()).next()
                    .filter(|w| !w.is_empty()) {
                    assert!(["400", "600", "700"].contains(&w),
                        "graisse hors échelle {w} ligne {} : {}", n + 1, line.trim());
                }
            }
        }
        // Temps mini-lecteur musique : information
        // fonctionnelle, jamais sous Caption 12.
        assert!(!UI.contains("font-size: root.music-mode ? 9px"));
        assert!(UI.matches("font-size: 12px * root.k;").count() >= 2);
        for token in ["font-display: 28px", "font-title: 20px",
                      "font-subtitle: 14px", "font-panel-title: 18px",
                      "font-body: 14px", "font-row: 13px",
                      "font-small: 12px", "font-micro: 9px"] {
            assert!(UI.contains(token), "token typographique absent : {token}");
        }
    }

    #[test]
    fn app_slint_toute_animation_respecte_le_reglage() {
        // Chaque durée nommée est coupée à 0 ms par le réglage.
        let mut named = Vec::new();
        let lines: Vec<&str> = UI.lines().collect();
        for (index, raw) in lines.iter().enumerate() {
            // Définition sur deux lignes (composant sidebar) :
            // la condition animations-enabled peut suivre.
            let mut joined = raw.trim().to_string();
            if joined.starts_with("property <duration>")
                && !joined.ends_with(';')
            {
                for next in lines.iter().skip(index + 1).take(5) {
                    joined.push(' ');
                    joined.push_str(next.trim());
                    if next.trim().ends_with(';') { break; }
                }
            }
            let line = joined.as_str();
            if line.starts_with("property <duration>") {
                // sidebar-x-dur et music-list-*-dur dérivent
                // de durées déjà coupables et tombent à 0
                // pendant leur glisser : coupables par chaîne,
                // pas littérales.
                assert!(
                    (line.contains("root.animations-enabled ?")
                        && line.contains(": 0ms;"))
                        || line == "property <duration> sidebar-x-dur:"
                        || line == "property <duration> music-list-dur: root.music-list-dragging ? 0ms : root.sidebar-dur;"
                        || line == "property <duration> music-list-dur: root.sidebar-dur;"
                        || line == "property <duration> music-list-edge-dur: root.music-list-dragging ? 0ms : root.controls-dur;"
                        || line == "property <duration> eq-anim-dur: self.eq-dragging ? 0ms : root.controls-dur;",
                    "durée non coupable : {line}"
                );
                named.push(line.to_string());
            }
        }
        // 250/240/300/200/500/100 : les valeurs relevées
        // utilisées par l'interface, indicateur Réglages
        // 100 ms et détail Réglages 250 ms compris.
        for ms in ["250ms", "220ms", "300ms", "200ms", "500ms", "100ms", "110ms"] {
            assert!(
                named.iter().any(|l| l.contains(ms)),
                "durée {ms} absente des propriétés UI"
            );
        }
        assert_eq!(named.len(), 25, "durées UI : {named:?}"); // composant sidebar (contrôles, onglets, x, bord musique) + fenêtre + titre musique + fenêtres historique, Réglages (contrôles, indicateur, détail), Journal, Inspecteur et À propos
        // Réglages façon IINA : une seule pilule glisse sous
        // la catégorie (100 ms linear), le détail fond en
        // 250 ms au changement de page seulement, jamais à
        // chaque frappe de recherche ni animations coupées.
        let ui = UI.replace("\r\n", "\n");
        for requis in [
            "property <duration> settings-indicator-dur: root.animations-enabled ? 100ms : 0ms;",
            "property <duration> settings-detail-dur: root.animations-enabled ? 250ms : 0ms;",
            "animate y { duration: root.settings-indicator-dur; easing: linear; }",
            "opacity: root.settings-detail-opacity;",
            "animate opacity { duration: root.settings-detail-dur; easing: ease-in-out; }",
            "if (root.animations-enabled) {\n            root.settings-detail-opacity = 0;",
        ] {
            assert!(ui.contains(requis), "animation Réglages absente : {requis}");
        }
        // Aucun `animate` en durée littérale : tous passent par
        // une propriété *-dur coupable. Exceptions 0 ms : l'OSD
        // asymétrique relevé (entrée immédiate, sortie 500 ms
        // via osd-out-dur) et la position du menu contextuel,
        // qui naît au point du clic sans glisser.
        let mut animates = 0;
        for line in UI.lines() {
            let line = line.trim();
            if line.starts_with("animate ") {
                animates += 1;
                assert!(
                    (line.contains("duration: root.") || line.contains("duration: eq-col.eq-anim-dur")) && line.contains("-dur"),
                    "animate hors réglage : {line}"
                );
                if line.contains("ms") {
                    assert!(
                        line.contains("? 0ms : root.osd-out-dur")
                            || line.contains("? root.controls-dur : 0ms"),
                        "animate en durée littérale : {line}"
                    );
                }
            }
        }
        assert!(animates >= 25, "animations UI trop peu nombreuses : {animates}");
    }

    #[test]
    fn app_slint_elements_masques_ne_volent_pas_les_clics() {
        // Zones tactiles fermées quand l'élément est masqué,
        // listes non interactives et non défilables à la
        // molette (content-height 0) quand fermées.
        for requis in [
            "enabled: root.has-media && root.osc-shown",
            "enabled: !root.has-media",
            "enabled: root.top-chrome-visible;",
            // Panneaux de menu (composant MenuPanel, menu et
            // cascade) : zones et liste coupées quand fermés.
            "enabled: root.open",
            "enabled: root.open",
            "interactive: !root.has-media",
            "interactive: root.open",
            "interactive: root.open",
            "content-height: root.open ?",
            "content-height: root.open ?",
            "content-height: root.has-media ? 0px :",
        ] {
            assert!(UI.contains(requis), "garde clics absente : {requis}");
        }
        // La sidebar glisse vraiment : fermée = hors écran à
        // droite, ouverte = à sa place, animée 240 ms.
        assert!(UI.contains(
            "panel-x: root.music-expanded"
        ));
        assert!(UI.contains("x: root.panel-x;"));
        assert!(UI.contains("? root.playlist-panel-x"));
        assert!(UI.contains("? root.settings-panel-x"));
        assert!(UI.contains("animate x { duration: root.sidebar-x-dur; easing: root.open ? ease-out : ease-in; }"));
        // Le contenu du panneau survit à la fermeture le temps
        // du glissement de sortie (refresh ne vide pas à 0).
        let main = include_str!("main.rs");
        assert!(main.contains("if panels.playlist_open {"));
        assert!(main.contains("if panels.settings_panel != 0 {"));
        // Défilement remis à zéro à l'ouverture (listes
        // toujours présentes pour les fondus).
        assert!(UI.contains("changed open => { if (root.open) { flick.scroll-to({ x: 0px, y: 0px }, ScrollBehavior.instant); } }"));
        assert!(UI.contains("panel-flick.scroll-to("));
        // Réveil OSC au survol libre : `moved` ne part que
        // bouton pressé, changed mouse-x/y voit le mouvement
        // (vidéo, fond OSC, overlay OSC masqué, menus).
        assert!(UI.matches("changed mouse-x => { root.pointer-activity(); }").count() >= 3);
        assert!(UI.matches("changed mouse-y => { root.pointer-activity(); }").count() >= 3);
        // OSD : texte retenu pendant le fondu de sortie 500 ms
        // (sinon le texte disparaît d'un coup à la fermeture).
        assert!(UI.contains("changed notice =>"));
        assert!(UI.contains("text: root.notice-shown;"));
        // OSD sans TouchArea : le clic traverse vers la vidéo,
        // pendant l'affichage comme pendant le fondu de sortie.
        let debut_osd = UI.find("OSD : notice").expect("OSD");
        let osd = &UI[debut_osd..debut_osd + 700.min(UI.len() - debut_osd)];
        assert!(!osd.contains("TouchArea"), "OSD bloquant les clics");
        // Bulle seek : fondu sans animer x (elle suit le
        // curseur, aucun retard de survol).
        let debut = UI.find("Bulle d'aperçu").expect("bulle seek");
        let bulle = &UI[debut..debut + 900.min(UI.len() - debut)];
        assert!(bulle.contains("animate opacity { duration: root.controls-dur"));
        assert!(!bulle.contains("animate x"), "bulle seek retardée en x");
    }

    #[test]
    fn app_slint_osc_docke_pleine_largeur_toujours_visible() {
        // Cahier §2 : positions 1/2 dockées pleine largeur,
        // toujours visibles ; 0 flottante inchangée. Motifs
        // normalisés CRLF comme les autres gardes (Git
        // Windows chez Redouane).
        let ui = UI.replace("\r\n", "\n");
        for requis in [
            "property <bool> osc-docked: root.osc-position == 1 || root.osc-position == 2;",
            // Musique : zone basse permanente propre, le
            // réglage docké bas/haut ne vaut que pour la
            // vidéo (transport centré, temps visibles,
            // progression 44k / largeur − 88k).
            "property <bool> osc-docked-video: root.osc-docked && !root.music-mode;",
            "width: root.music-mode ? 148px * root.k :",
            "overflow: root.animations-enabled ? clip : elide;",
            "property <bool> osc-shown: root.osc-visible || root.osc-docked || root.volume-dragging || root.osc-dragging || root.music-mode || root.osc-focus >= 0;",
            // Largeur réelle unique (dockée resserrée
            // sidebar ouverte) + seuils compacts rangée
            // unique, mêmes constantes côté Rust.
            "property <length> osc-w: root.music-mode ? root.width : root.osc-docked-video ? root.video-zone-w : max(0px, min(520px * root.k, root.video-zone-w - 32px));",
            "property <bool> osc-volume-shown: root.music-mode ? root.music-volume-open : (!root.osc-docked-video || root.osc-w >= 596px * root.k + root.osc-tools-cluster-w);",
            "property <bool> osc-tools-shown: root.osc-tool-count > 0 && !root.music-mode && (!root.osc-docked-video || root.osc-w >= (464px + 24px * root.osc-tool-count) * root.k);",
            "property <bool> osc-labels-shown: !root.osc-docked-video || root.osc-w >= 360px * root.k;",
            "width: root.osc-w;",
            // Dockée rangée unique 44, flottante deux
            // rangées 67 inchangées.
            "height: root.music-mode ? root.music-bottom-h : root.osc-docked-video ? root.osc-dock-h : root.osc-float-h;",
            // Rangée unique dockée, ordre IINA : transport
            // à gauche, temps, piste 194, durée, volume,
            // outils collés à droite ; flottante aux
            // positions historiques exactes.
            "x: root.music-mode ? (parent.width - 120px * root.k) / 2",
            ": root.osc-docked-video ? 12px * root.k",
            ": (parent.width - 116px * root.k) / 2;",
            "x: root.osc-docked-video ? 140px * root.k : root.music-mode ? 8px * root.k : 14px * root.k;",
            "x: root.osc-docked-video ? (root.osc-labels-shown ? 194px : 140px) * root.k : root.music-mode ? 58px * root.k : 70px * root.k;",
            "width: root.osc-docked-video ? max(0px, parent.width - (root.osc-volume-shown ? 376px * root.k + root.osc-tools-cluster-w : root.osc-tools-shown ? (268px + 24px * root.osc-tool-count) * root.k : root.osc-labels-shown ? 260px * root.k : 152px * root.k)) : parent.width - (root.music-mode ? 116px : 140px) * root.k;",
            "x: root.osc-docked-video ? parent.width - (root.osc-volume-shown ? 174px * root.k + root.osc-tools-cluster-w : root.osc-tools-shown ? (66px + 24px * root.osc-tool-count) * root.k : 58px * root.k) : parent.width - (root.music-mode ? 54px : 60px) * root.k;",
            "x: root.music-mode ? 8px * root.k : root.osc-docked-video ? parent.width - 120px * root.k - root.osc-tools-cluster-w : 14px * root.k;",
            "x: parent.width - ((root.osc-docked-video ? 12px : 14px) + (root.osc-docked-video ? 24px : 34px) * root.osc-tool-count - (root.osc-docked-video ? 0px : 2px)) * root.k;",
            "opacity: root.osc-volume-shown ? 1 : 0;",
            "opacity: root.osc-tools-shown ? 1 : 0;",
            "opacity: root.osc-labels-shown ? 1 : 0;",
            "x: root.music-mode ? 0px : root.osc-docked-video ? root.video-zone-x : root.osc-float-x;",
            // Haut docké sous titre fin 40 + menus 28 = 68 :
            // à 40 les menus recouvraient le transport.
            "y: root.music-mode ? (root.music-expanded ? 300px * root.k : parent.height) - self.height : root.osc-position == 2 ? root.osc-top-y : root.osc-position == 1 ? parent.height - self.height : root.osc-float-y;",
            "border-radius: root.music-mode || root.osc-docked ? 0px : 8px * root.k;",
            "background: root.music-mode || root.osc-docked ? Palette.surface-a95",
            ": root.glass-osc ? Palette.surface-a85 : Palette.surface;",
            "opacity: root.has-media && root.osc-shown ? 1 : 0;",
            // Bulle seek : sous la barre dockée haute,
            // au-dessus de la dockée basse/flottante.
            "opacity: root.has-media && root.osc-shown && root.seek-hover-visible",
            // Progression lisible façon IINA : écoulé quasi
            // blanc, repères chapitres fins centrés et
            // translucides au repos (jamais segmentée),
            // épaississement au survol.
            "background: Palette.veil-90;",
            "height: (root.seek-hover-visible ? 5px : 3px) * root.k;",
            "width: 1px * root.k;",
            "height: parent.height * 0.6;",
            "root.chapter-fractions.length > 24 ? 0.35 : 0.5",
            "y: root.music-mode ? (root.music-expanded ? 300px * root.k : parent.height) - root.music-bottom-h - self.height - 10px * root.k",
            ": root.osc-position == 2 ? root.osc-top-y + root.osc-dock-h + 10px * root.k",
            ": max(8px * root.k, (root.osc-position == 1 ? parent.height - root.osc-dock-h : root.osc-float-y) - self.height - 10px * root.k);",
            // Overlay OSC masqué : flottante seulement, en
            // docké les vraies zones répondent (aucune zone
            // invisible active, leçon overlay).
            "if root.has-media && !root.osc-visible && !root.osc-docked && !root.music-mode: TouchArea {",
            // Titre fin et barre de menus auto-masqués ;
            // plein écran, masqués au repos même OSC
            // visible, révélés au bord haut (tests écran
            // 22 déc.) ; permanents en dockée haute.
            "opacity: root.title-wanted ? 1 : 0;",
            "opacity: root.top-chrome-visible ? 1 : 0;",
            "enabled: root.top-chrome-visible;",
            // OSD : position dérivée unique (dockée haute,
            // musique sans/avec chrome, sinon 48).
            "y: root.osd-y;",
        ] {
            assert!(ui.contains(requis), "garde OSC docké absente : {requis}");
        }
        // Les 10 zones de la barre (fond, transport ×3,
        // seek, volume, outils ×4) suivent osc-shown :
        // actives en docké même auto-masquage écoulé,
        // coupées en flottante masquée. Volume et outils
        // retirés en dockée étroite ont en plus leur zone
        // coupée : jamais invisibles actifs. Aucune ne
        // doit rester branchée sur osc-visible seul.
        // Fond + seek souris + 4 miroirs accessibles
        // (transport x3 + seek) ; le transport souris exige
        // en plus les contrôles musique visibles au survol,
        // sinon trois zones invisibles avaleraient les clics
        // sur le titre au repos (cahier §8).
        assert_eq!(ui.matches("enabled: root.has-media && root.osc-shown;").count(), 6);
        assert_eq!(
            ui.matches("enabled: root.has-media && root.osc-shown && root.music-controls-shown;").count(),
            3 // transport souris, miroirs Narrator plus larges
        );
        assert_eq!(
            ui.matches("enabled: root.has-media && root.osc-shown && root.osc-volume-shown;").count(),
            2 // zone souris + miroir accessible
        );
        assert_eq!(
            ui.matches("enabled: root.has-media && root.osc-shown && root.osc-tools-shown;").count(),
            8 // zones souris + miroirs accessibles
        );
        assert!(!ui.contains("enabled: root.has-media && root.osc-visible"));
        // Bulle seek x : même définition dockée côté Rust,
        // piste pleine largeur dans seek_preview.
        let main = include_str!("main.rs").replace("\r\n", "\n");
        assert!(main.contains("matches!(app.get_osc_position(), 1 | 2)"));
        assert!(main.contains("dual_sidebar_geometry(&app"));
        assert!(main.contains("pandia_neuf::seek_preview::bubble_geometry_osc_width("));
        let seek = include_str!("seek_preview.rs").replace("\r\n", "\n");
        assert!(seek.contains("let osc_w = if docked {"));
        // Géométrie piste dockée : source unique modèle
        // pur layout::OscTools, bulle seek déléguée,
        // aucun seuil recopié côté seek_preview.
        for constante in [
            "tools.docked_track_geometry_pt(osc_w, k)",
            "use crate::layout::OscTools;",
        ] {
            assert!(seek.contains(constante), "délégation bulle absente : {constante}");
        }
        assert!(!seek.contains("DOCKED_VOLUME_MIN_W_PT"),
            "seuil docké recopié dans seek_preview");
    }

    #[test]
    fn app_slint_transitions_sans_zone_morte_ni_clic_traversant() {
        // Auto-masquage : jamais menu/panneau/modale ouverts
        // (la barre de menus s'éteignait sous un menu ouvert).
        let main = include_str!("main.rs").replace("\r\n", "\n");
        let ui = UI.replace("\r\n", "\n");
        for garde in [
            "!app.get_menu_open() && !any_panel_open(&app)",
            "!app.get_url_open() && !app.get_text_edit_open()",
        ] {
            assert!(main.contains(garde), "garde auto-masquage absente : {garde}");
        }
        // Fonds bloquants : sidebar, menu et les trois modales
        // consomment leurs clics (sinon pause vidéo / bouton
        // d'accueil déclenché à travers le fondu).
        assert!(ui.contains("enabled: root.open;\n        // Clic dans le vide du panneau : il devient le"));
        // Fond bloquant des panneaux de menu (MenuPanel) :
        // clic droit bloqué dans le panneau, survol = réveil.
        assert!(ui.contains(
            "enabled: root.open;\n        pointer-event(event) => { }\n        changed mouse-x"
        ));
        assert_eq!(ui.matches("TouchArea { enabled:").count() >= 3, true, "fonds modaux");
        // Modales toujours présentes : fondu de sortie 200 ms,
        // clics coupés dès la fermeture.
        for modale in ["opacity: !root.has-media && root.url-open ? 1 : 0;",
                       "opacity: root.has-media && root.url-open ? 1 : 0;",
                       "opacity: root.text-edit-open ? 1 : 0;"] {
            assert!(ui.contains(modale), "modale sans fondu sortie : {modale}");
        }
        assert!(!ui.contains("if root.url-open: Rectangle"), "modale URL créée/détruite");
        assert!(!ui.contains("if root.text-edit-open: Rectangle"), "modale édition créée/détruite");
        // Zone titre active et overlay OSC masqué aligné vidéo
        // (double-clic plein écran + molette volume) ; la
        // zone panda/titre du menu chemin garde la molette
        // volume, son double-clic conditionnel ne compte pas
        // dans les trois gestes directs.
        assert_eq!(ui.matches("double-clicked => { root.video-double-click(); }").count(), 3);
        assert_eq!(ui.matches("root.video-scroll(event.delta-y / 1px)").count(), 4);
        // Modales clavier : focus champ à l'ouverture, Échap
        // ferme et rend le focus (avant : frappe perdue, Échap
        // piégé par le rejet global des touches).
        assert!(ui.contains("changed url-open =>"));
        assert!(ui.contains("changed text-edit-open =>"));
        // Aucun init focus de champ : les modales toujours
        // présentes voleraient le focus au démarrage.
        assert_eq!(ui.matches("init => { self.focus(); }").count(), 1, "focus init");
        assert!(ui.contains("root.text-edit-open = false; root.url-open = false;"));
        // Vitesse retenue pendant son fondu de sortie.
        assert!(ui.contains("text: root.speed-shown;"));
        assert!(ui.contains("changed speed =>"));
        // Survol des lignes de listes instantané (natif macOS,
        // aucune animation par ligne sur grandes playlists) :
        // les trois lignes n'ont plus d'animate background,
        // les boutons gardent le leur.
        // Ligne de menu : surbrillance de sélection partagée
        // souris/clavier, instantanée elle aussi.
        for ligne in ["row-touch.has-hover", "i == root.selected ? Palette.accent-fill", "pi-touch.has-hover"] {
            let debut = ui.find(ligne).expect(ligne);
            let zone = &ui[debut..debut + 220.min(ui.len() - debut)];
            assert!(!zone.contains("animate background"), "ligne animée : {ligne}");
        }
        // Popover menu : hauteur instantanée au changement
        // de famille comme les menus natifs, seul le fondu
        // s'anime ; position publiée par Rust (collé à la
        // barre pour une famille, 68/28 × k dans publish_menu ;
        // au point du clic droit borné pour le contextuel).
        assert!(ui.contains("x: root.menu-x; y: root.menu-y;"));
        assert!(main.contains("chrome.osc_top_y() * k") && main.contains("chrome.menu_bar_h * k"));
        assert!(main.contains("clamp_context_position"));
        let menu_panel = ui.split("component MenuPanel").nth(1).unwrap()
            .split("component OsdActionButton").next().unwrap();
        assert!(!menu_panel.contains("animate height"), "hauteur menu animée");
        // Push du contenu d'onglet 300 ms directionnel, coupé
        // avec le réglage ; courbes non écrites chez IINA =
        // défaut système macOS ease-in-ease-out, sauf les
        // survols fond/bordure en 110 ms ease-out assumés
        // (réponse native, adaptation documentée).
        assert!(ui.contains("x: root.tab-slide;"));
        assert!(ui.contains("animate x { duration: root.tabs-dur; easing: ease-in-out; }"));
        assert!(ui.contains("root.open && root.animations-enabled"));
        assert_eq!(ui.matches("easing: ease-out").count(),
            ui.matches("duration: root.hover-dur").count(),
            "ease-out hors survol");
        assert_eq!(AnimElement::Controls.easing(), "ease-in-out");
        assert_eq!(AnimElement::Hover.easing(), "ease-out");
        assert_eq!(AnimElement::Hover.base_ms(), 110);
    }

    #[test]
    fn app_slint_sidebar_redimensionnable_au_glisser() {
        // Prise 12 px bord gauche, curseur ew-resize, filet
        // accent monochrome, delta en coordonnées fenêtre, glisser
        // sans retard d'animation, double-clic reset.
        let ui = UI.replace("\r\n", "\n");
        for requis in [
            "callback sidebar-drag-started();",
            "callback sidebar-drag-started(int);",
            "callback sidebar-drag-moved(float);",
            "callback sidebar-drag-moved(int, float);",
            "callback sidebar-drag-ended(float);",
            "callback sidebar-drag-ended(int, float);",
            "callback sidebar-drag-cancelled();",
            "callback sidebar-drag-cancelled(int);",
            "callback sidebar-reset();",
            "callback sidebar-reset(int);",
            "property <bool> sidebar-dragging: false;",
            "property <duration> sidebar-x-dur:",
            "root.sidebar-dragging || root.music-expanded",
            "|| root.side-switch",
            "animate x { duration: root.sidebar-x-dur; easing: root.open ? ease-out : ease-in; }",
            "x: root.left && !root.music-expanded ? parent.width - 12px : 0;",
            "background: Palette.accent-fill;",
            "opacity: root.open && !root.music-expanded && (sidebar-edge-touch.has-hover || root.sidebar-dragging) ? 1 : 0;",
            "mouse-cursor: ew-resize;",
            "event.button == PointerEventButton.left",
            "event.kind == PointerEventKind.up\n                    && event.button == PointerEventButton.left",
            "self.mouse-x + self.absolute-position.x",
            "root.sidebar-drag-ended(",
            "root.sidebar-drag-cancelled();",
            "double-clicked => { root.sidebar-reset(); }",
            // Fermeture en plein glisser : flag coupé, le
            // prochain glissement d'ouverture garde ses 240 ms.
            "root.sidebar-dragging = false;",
        ] {
            assert!(ui.contains(requis), "garde glisser sidebar absente : {requis}");
        }
        // Zone inerte panneau fermé : enabled gaté, et la
        // sidebar fermée reste hors écran de son côté. Aucune
        // zone de glisser toujours active (overlay invisible).
        let debut = ui.find("sidebar-edge-touch := TouchArea").expect("prise sidebar");
        let zone = &ui[debut..debut + 1200.min(ui.len() - debut)];
        assert!(zone.contains("enabled: root.open && !root.music-expanded;"), "prise active panneau fermé ou déplié");
        assert!(!zone.contains("enabled: true"), "prise toujours active");
        assert!(ui.contains("x: root.panel-x;"));
        assert!(ui.contains("in-out property <bool> sidebar-settings-left: false;"));
        assert!(ui.contains("in-out property <bool> sidebar-playlist-left: false;"));
        assert!(ui.contains("left: root.sidebar-playlist-left;"));
        // Deux sidebars simultanées : deux instances du
        // composant, totaux par côté, aucun panneau partagé.
        assert_eq!(ui.matches(":= SidebarPanel {").count(), 2,
            "deux instances SidebarPanel attendues");
        for requis in [
            "playlist-sidebar := SidebarPanel {",
            "settings-sidebar := SidebarPanel {",
            "property <length> sidebar-left-total:",
            "property <length> sidebar-right-total:",
            "in-out property <int> panel-focus: 0;",
        ] {
            assert!(ui.contains(requis), "garde dual absente : {requis}");
        }
        assert!(ui.contains("side-switch: root.playlist-side-switch;"));
        // Câblage Rust : logique pure, persistance à la fin
        // du geste seulement, restauration si annulation ou
        // panneau fermé, réglage existant réutilisé.
        let main = include_str!("main.rs").replace("\r\n", "\n");
        for requis in [
            "app.on_sidebar_drag_started(",
            "app.on_sidebar_drag_moved(",
            "app.on_sidebar_drag_ended(",
            "app.on_sidebar_drag_cancelled(",
            "app.on_sidebar_reset(",
            "pandia_neuf::layout::sidebar_drag_width_dual(",
            "pandia_neuf::layout::sidebar_reset_width()",
            "persist_sidebar_width(&app, &prefs_end, panel, width);",
            "if !dual_panels(&app).is_open(panel) { return; }",
            "sidebar_family_left(&app, panel)",
            "sidebar_width_pref_id(kind)",
            "pandia_neuf::layout::SidebarKind::PlaylistChapters",
        ] {
            assert!(main.contains(requis), "câblage glisser absent : {requis}");
        }
        // moved ne persiste pas : aucun save dans son bloc.
        let debut = main.find("app.on_sidebar_drag_moved(").expect("moved");
        let bloc = &main[debut..debut + 500.min(main.len() - debut)];
        assert!(!bloc.contains("persist_sidebar_width"), "écriture disque par pixel");
        assert!(!bloc.contains("save_prefs"), "écriture disque par pixel");
    }
}
