//! Barre haute fusionnée une ligne (demande Redouane,
//! 22 déc. 2026, façon VS Code / esprit IINA) : la
//! fenêtre principale est sans bordure native
//! (`no-frame` Slint, winit garde `WS_SYSMENU`,
//! `WS_SIZEBOX`, boutons système et snap), et la ligne
//! Pandia existante porte menus, titre, épingle puis
//! les contrôles fenêtre —, □/❐, × sur la même
//! hauteur. Ce module est le modèle pur partagé :
//! géométrie de la réserve droite, seuil de glisser,
//! décision des boutons et hit-test de
//! redimensionnement des bords (sans bordure, Windows
//! ne fournit plus de zones de tirage : la sous-classe
//! de `taskbar.rs` répond à `WM_NCHITTEST` avec ce
//! modèle, jamais au-dessus des boutons fenêtre ni de
//! l'épingle). Aucun asset Apple/Windows collé :
//! glyphes redessinés dans `ui/app.slint`, aucun bleu,
//! rouge Windows seulement au survol de la croix.
//!
//! Snap Layouts Windows 11 : la sous-classe rend
//! `HTMAXBUTTON` sur le seul bouton agrandir/restaurer
//! (jamais en plein écran ni en musique/mini verrouillé),
//! avale ses clics non-client et poste la commande
//! système au relâchement dans le bouton ; survol et
//! pressé sont republiés à l'interface, qui garde le
//! glyphe maison et le bouton Narrator. Le snap par
//! glisser au bord, Win+flèches et Alt+Espace restent
//! natifs. Les fenêtres secondaires (Réglages,
//! Historique…) gardent leur cadre Windows natif,
//! sobres comme décidé.

/// Largeur d'un bouton fenêtre (—, □/❐, ×) en fenêtre
/// normale : 46 pt logiques, la largeur caption
/// Windows/VS Code, multipliée par l'échelle
/// d'interface `k` comme la hauteur de barre.
pub const CAPTION_BTN_W: f32 = 46.0;
/// En musique/mini (carré ~300–420), les boutons se
/// resserrent à 32 pt pour laisser les menus lisibles
/// sur la même ligne ; aucun bouton ne disparaît.
pub const MUSIC_CAPTION_BTN_W: f32 = 32.0;
/// Zone de l'épingle avant les boutons fenêtre.
pub const PIN_ZONE_W: f32 = 40.0;
/// Zone épingle resserrée musique/mini.
pub const MUSIC_PIN_ZONE_W: f32 = 32.0;
/// Hauteur de la ligne unique (miroir
/// `menu-bar-h` dans `ui/app.slint`).
pub const MENU_BAR_H: f32 = 44.0;
/// Hauteur compacte de la ligne unique.
pub const MENU_BAR_H_COMPACT: f32 = 32.0;
/// Rangée interactive titlebar Nami : captions 46×32
/// en haut des 44, le bas n'est que respiration/dégradé.
pub const TITLEBAR_ROW_H: f32 = 32.0;
/// Épaisseur de tirage des bords gauche/droit/bas,
/// en points logiques (convertie en pixels physiques
/// par le DPI côté Windows).
pub const RESIZE_BORDER: f32 = 8.0;
/// Épaisseur de tirage du bord haut : plus fine que
/// les côtés, elle ne mange que le haut des libellés
/// de menus (centrés verticalement) et s'arrête avant
/// la réserve épingle + boutons.
pub const RESIZE_BORDER_TOP: f32 = 5.0;
/// Seuil de glisser de la barre : en dessous, le clic
/// garde son sens existant (menu chemin du titre,
/// pause, famille de menus) ; au-dessus, la fenêtre
/// suit le pointeur en boucle native Windows.
pub const DRAG_THRESHOLD: f32 = 5.0;

/// Réserve droite de la ligne : épingle + trois
/// boutons fenêtre. Le titre, la vitesse et les menus
/// s'arrêtent avant elle, jamais dessous.
pub fn caption_reserve(music_or_mini: bool, k: f32) -> f32 {
    if music_or_mini {
        MUSIC_PIN_ZONE_W + 3.0 * MUSIC_CAPTION_BTN_W
    } else {
        (PIN_ZONE_W + 3.0 * CAPTION_BTN_W) * k.max(0.1)
    }
}

/// Largeur d'un bouton fenêtre (miroir
/// `caption-btn-w` dans `ui/app.slint`) : le hit-test
/// Snap Layouts en déduit le rectangle exact du bouton
/// agrandir, juste avant la croix.
pub fn caption_btn_w(music_or_mini: bool, k: f32) -> f32 {
    if music_or_mini {
        MUSIC_CAPTION_BTN_W
    } else {
        CAPTION_BTN_W * k.max(0.1)
    }
}

/// Hauteur de la ligne unique selon la densité.
pub fn menu_bar_h(compact: bool, k: f32) -> f32 {
    let base = if compact { MENU_BAR_H_COMPACT } else { MENU_BAR_H };
    base * k.max(0.1)
}

/// Hauteur de la rangée captions (hit-test Snap) :
/// 32 × k, jamais les 44 du dégradé.
pub fn titlebar_row_h(k: f32) -> f32 {
    TITLEBAR_ROW_H * k.max(0.1)
}

/// Le geste de barre est-il devenu un glisser de
/// fenêtre ? Comparaison stricte au seuil, en points
/// logiques, dans les deux axes.
pub fn drag_started(dx: f32, dy: f32) -> bool {
    dx.abs() > DRAG_THRESHOLD || dy.abs() > DRAG_THRESHOLD
}

/// Action décidée pour un bouton fenêtre, avant tout
/// appel système : le gestionnaire `main.rs` applique,
/// ce modèle décide (testable sans écran).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlAction {
    Minimize,
    ToggleMaximize,
    /// Plein écran : □/❐ en sort, comme le bouton
    /// restaurer d'une fenêtre maximisée.
    ExitFullscreen,
    /// Plein écran : — en sort puis réduit, jamais une
    /// réduction plein écran à l'état imprévisible.
    ExitFullscreenAndMinimize,
    Close,
    /// Musique/mini : taille verrouillée, même refus
    /// dit que le menu Fenêtre > Agrandir.
    LockedNotice,
    None,
}

/// Décide l'action d'un bouton fenêtre (`"minimize"`,
/// `"maximize"`, `"close"`) selon l'état réel.
pub fn control_action(
    name: &str,
    fullscreen: bool,
    music_or_mini: bool,
) -> ControlAction {
    match name {
        "close" => ControlAction::Close,
        "minimize" if fullscreen => {
            ControlAction::ExitFullscreenAndMinimize
        }
        "minimize" => ControlAction::Minimize,
        "maximize" if fullscreen => ControlAction::ExitFullscreen,
        "maximize" if music_or_mini => ControlAction::LockedNotice,
        "maximize" => ControlAction::ToggleMaximize,
        _ => ControlAction::None,
    }
}

/// Zone de hit-test d'un point de la fenêtre sans
/// bordure. `Client` laisse le clic à l'interface ;
/// les autres rendent le tirage natif Windows
/// (curseur, boucle de redimensionnement, snap).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Client,
    /// Bouton agrandir/restaurer : Windows 11 y offre
    /// les Snap Layouts au survol.
    MaxButton,
    Left,
    Right,
    Top,
    Bottom,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Hit {
    /// Code `HT*` Windows (winuser.h) de la zone.
    pub fn code(self) -> isize {
        match self {
            Hit::Client => 1,       // HTCLIENT
            Hit::MaxButton => 9,    // HTMAXBUTTON
            Hit::Left => 10,        // HTLEFT
            Hit::Right => 11,       // HTRIGHT
            Hit::Top => 12,         // HTTOP
            Hit::TopLeft => 13,     // HTTOPLEFT
            Hit::TopRight => 14,    // HTTOPRIGHT
            Hit::Bottom => 15,      // HTBOTTOM
            Hit::BottomLeft => 16,  // HTBOTTOMLEFT
            Hit::BottomRight => 17, // HTBOTTOMRIGHT
        }
    }
}

/// Le point est-il sur le bouton agrandir/restaurer ?
/// Modèle pur en pixels physiques : bouton juste avant
/// la croix, pleine hauteur de la ligne unique. Jamais
/// quand Snap Layouts est coupé (plein écran,
/// musique/mini verrouillé, géométrie invalide) ;
/// maximisé reste éligible, comme le bouton restaurer
/// natif. Prioritaire sur les bords de tirage : le
/// bouton touche le haut de la fenêtre.
pub fn maximize_hit(
    x: f32,
    y: f32,
    width: f32,
    bar_h: f32,
    btn_w: f32,
    enabled: bool,
) -> bool {
    enabled
        && width > 0.0
        && bar_h > 0.0
        && btn_w > 0.0
        && x >= width - 2.0 * btn_w
        && x < width - btn_w
        && y >= 0.0
        && y < bar_h
}

/// Hit-test pur, en pixels physiques côté Windows
/// (mêmes unités pour toutes les entrées) : bords et
/// coins de tirage, sauf fenêtre non
/// redimensionnable, maximisée ou plein écran (aucun
/// tirage, comme le cadre natif), sauf la rangée de
/// la barre à droite (épingle et boutons fenêtre
/// cliquables jusqu'au bord, croix comprise) et sauf
/// le haut au-dessus de cette réserve.
#[allow(clippy::too_many_arguments)]
pub fn hit_test(
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    border: f32,
    top_border: f32,
    bar_h: f32,
    caption_reserve_px: f32,
    resizable: bool,
    maximized: bool,
    fullscreen: bool,
) -> Hit {
    if !resizable
        || maximized
        || fullscreen
        || width <= 0.0
        || height <= 0.0
        || x < 0.0
        || y < 0.0
        || x >= width
        || y >= height
    {
        return Hit::Client;
    }
    let border = border.max(1.0);
    let top_border = top_border.max(1.0);
    let left = x < border;
    // Bord droit : sous la barre seulement, sinon la
    // croix perdrait ses derniers pixels de clic.
    let right = x >= width - border && y >= bar_h;
    // Bord haut : jamais au-dessus de l'épingle et des
    // boutons fenêtre.
    let top = y < top_border && x < width - caption_reserve_px;
    let bottom = y >= height - border;
    // Coins : carrés de `border` aux angles, sauf
    // haut-droit qui appartient à la croix.
    let top_left = x < border && y < border;
    let bottom_left = x < border && y >= height - border;
    let bottom_right =
        x >= width - border && y >= height - border;
    if top_left {
        Hit::TopLeft
    } else if bottom_left {
        Hit::BottomLeft
    } else if bottom_right {
        Hit::BottomRight
    } else if left {
        Hit::Left
    } else if right {
        Hit::Right
    } else if top {
        Hit::Top
    } else if bottom {
        Hit::Bottom
    } else {
        Hit::Client
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reserve_epingle_plus_trois_boutons() {
        assert_eq!(caption_reserve(false, 1.0), 178.0);
        assert_eq!(caption_reserve(false, 1.25), 222.5);
        assert_eq!(caption_reserve(true, 1.0), 128.0);
        // Musique/mini : réserve fixe, l'échelle
        // d'interface ne gonfle pas le carré.
        assert_eq!(caption_reserve(true, 1.5), 128.0);
        assert_eq!(menu_bar_h(false, 1.0), 44.0);
        assert_eq!(menu_bar_h(true, 1.0), 32.0);
        assert_eq!(titlebar_row_h(1.0), 32.0);
    }

    #[test]
    fn seuil_glisser_preserve_le_clic() {
        assert!(!drag_started(0.0, 0.0));
        assert!(!drag_started(5.0, -5.0));
        assert!(drag_started(5.1, 0.0));
        assert!(drag_started(0.0, -6.0));
    }

    #[test]
    fn boutons_fenetre_decisions() {
        assert_eq!(
            control_action("close", false, false),
            ControlAction::Close
        );
        assert_eq!(
            control_action("close", true, true),
            ControlAction::Close
        );
        assert_eq!(
            control_action("minimize", false, false),
            ControlAction::Minimize
        );
        assert_eq!(
            control_action("minimize", true, false),
            ControlAction::ExitFullscreenAndMinimize
        );
        assert_eq!(
            control_action("maximize", false, false),
            ControlAction::ToggleMaximize
        );
        assert_eq!(
            control_action("maximize", true, false),
            ControlAction::ExitFullscreen
        );
        assert_eq!(
            control_action("maximize", false, true),
            ControlAction::LockedNotice
        );
        assert_eq!(
            control_action("autre", false, false),
            ControlAction::None
        );
    }

    fn hit(x: f32, y: f32) -> Hit {
        // Fenêtre 1280×720, bord 8, haut 5, barre 36,
        // réserve 178, redimensionnable, normale.
        hit_test(
            x, y, 1280.0, 720.0, 8.0, 5.0, 36.0, 178.0, true,
            false, false,
        )
    }

    #[test]
    fn bords_et_coins_de_tirage() {
        assert_eq!(hit(2.0, 300.0), Hit::Left);
        assert_eq!(hit(1276.0, 300.0), Hit::Right);
        assert_eq!(hit(600.0, 2.0), Hit::Top);
        assert_eq!(hit(600.0, 716.0), Hit::Bottom);
        assert_eq!(hit(2.0, 2.0), Hit::TopLeft);
        assert_eq!(hit(2.0, 716.0), Hit::BottomLeft);
        assert_eq!(hit(1276.0, 716.0), Hit::BottomRight);
        assert_eq!(hit(600.0, 300.0), Hit::Client);
        // Libellés de menus : sous le filet haut, le
        // clic reste à l'interface.
        assert_eq!(hit(100.0, 18.0), Hit::Client);
    }

    #[test]
    fn boutons_fenetre_jamais_manges_par_le_tirage() {
        // Croix jusqu'au bord droit et au bord haut :
        // toujours cliquable.
        assert_eq!(hit(1279.0, 18.0), Hit::Client);
        assert_eq!(hit(1279.0, 1.0), Hit::Client);
        // Épingle et boutons : pas de tirage haut
        // au-dessus de la réserve.
        assert_eq!(hit(1150.0, 2.0), Hit::Client);
        // Juste avant la réserve, le haut tire encore.
        assert_eq!(hit(1100.0, 2.0), Hit::Top);
        // Bord droit sous la barre : tirage revenu.
        assert_eq!(hit(1276.0, 40.0), Hit::Right);
    }

    #[test]
    fn aucun_tirage_maximise_plein_ecran_verrouille() {
        for (resizable, maximized, fullscreen) in [
            (false, false, false),
            (true, true, false),
            (true, false, true),
        ] {
            assert_eq!(
                hit_test(
                    2.0, 300.0, 1280.0, 720.0, 8.0, 5.0, 36.0,
                    178.0, resizable, maximized, fullscreen,
                ),
                Hit::Client
            );
        }
        // Hors fenêtre : jamais de tirage inventé.
        assert_eq!(hit(-1.0, 300.0), Hit::Client);
        assert_eq!(hit(1280.0, 300.0), Hit::Client);
    }

    #[test]
    fn codes_ht_windows() {
        assert_eq!(Hit::Client.code(), 1);
        assert_eq!(Hit::MaxButton.code(), 9);
        assert_eq!(caption_btn_w(false, 1.0), 46.0);
        assert_eq!(caption_btn_w(false, 1.25), 57.5);
        assert_eq!(caption_btn_w(true, 1.5), 32.0);
        assert_eq!(Hit::Left.code(), 10);
        assert_eq!(Hit::BottomRight.code(), 17);
    }

    #[test]
    fn snap_layouts_bouton_agrandir_exact() {
        // Fenêtre 1280, barre 36, bouton 46 : agrandir
        // occupe [1188, 1234), croix [1234, 1280).
        assert!(maximize_hit(1188.0, 0.0, 1280.0, 36.0, 46.0, true));
        assert!(maximize_hit(1233.9, 35.9, 1280.0, 36.0, 46.0, true));
        assert!(!maximize_hit(1187.9, 18.0, 1280.0, 36.0, 46.0, true));
        assert!(!maximize_hit(1234.0, 18.0, 1280.0, 36.0, 46.0, true));
        assert!(!maximize_hit(1210.0, 36.0, 1280.0, 36.0, 46.0, true));
        assert!(!maximize_hit(1210.0, -1.0, 1280.0, 36.0, 46.0, true));
        // Coupé (plein écran, musique/mini) : jamais.
        assert!(!maximize_hit(1210.0, 18.0, 1280.0, 36.0, 46.0, false));
        // Géométrie invalide : jamais inventé.
        assert!(!maximize_hit(0.0, 0.0, 0.0, 36.0, 46.0, true));
        assert!(!maximize_hit(1210.0, 18.0, 1280.0, 0.0, 46.0, true));
        assert!(!maximize_hit(1210.0, 18.0, 1280.0, 36.0, 0.0, true));
    }

    #[test]
    fn ui_barre_fusionnee_sans_bordure() {
        // Garde anti-régression : la fenêtre principale
        // sans bordure, une seule ligne menus + titre +
        // épingle + boutons, glisser au seuil, aucun
        // bleu dans la barre.
        let ui = include_str!("../ui/app.slint")
            .replace("\r\n", "\n");
        let app = ui
            .find("export component App inherits Window {")
            .expect("fenêtre principale");
        let zone = &ui[app..app + 900];
        assert!(zone.contains("no-frame: true;"), "{zone}");
        for needle in [
            "callback window-control(string);",
            "callback window-drag-start();",
            "in-out property <bool> window-maximized: false;",
            "in-out property <bool> maximize-hover: false;",
            "in-out property <bool> maximize-pressed: false;",
            "property <length> caption-btn-w:",
            "property <length> caption-reserve-w:",
            "root.window-control(\"minimize\")",
            "root.window-control(\"maximize\")",
            "root.window-control(\"close\")",
            "root.window-drag-start();",
            // Croix : rouge Windows au survol seulement.
            "#e81123",
        ] {
            assert!(ui.contains(needle), "manquant : {needle}");
        }
        // Fenêtres secondaires : cadre natif gardé,
        // un seul no-frame dans tout le fichier.
        assert_eq!(ui.matches("no-frame: true;").count(), 1);
    }
}
