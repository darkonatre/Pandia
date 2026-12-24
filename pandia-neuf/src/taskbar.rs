//! Boutons de lecture de l'aperçu barre des tâches
//! Windows et progression sur l'icône, équivalent
//! Windows du menu Dock d'IINA : survoler l'icône
//! Pandia montre, sous la vignette, précédent,
//! lecture/pause et suivant, et l'icône porte la
//! progression du média. Les clics redispatchent les
//! actions de menu existantes (`lecture.pause`,
//! `lecture.fichier_precedent`,
//! `lecture.fichier_suivant`, via la décision pure des
//! touches média `media_keys::decision`) — aucune
//! action nouvelle, aucun asset Apple/IINA, glyphes
//! redessinés en accent monochrome.
//!
//! Mécanisme : `ITaskbarList3` en COM FFI directe
//! (`ThumbBarAddButtons`/`ThumbBarUpdateButtons`,
//! `SetProgressValue`/`SetProgressState`), comme
//! `smtc.rs`/`jump_list.rs`, sans dépendance nouvelle.
//! Les clics arrivent en `WM_COMMAND` (`THBN_CLICKED`)
//! sur la fenêtre principale : une sous-classe WndProc
//! classique (`SetWindowLongPtrW`, chaînage
//! `CallWindowProcW` vers la procédure winit d'origine)
//! les intercepte et les passe par canal borné à la
//! boucle d'interface, tout le reste part inchangé.
//! Pas de `SetWindowSubclass` comctl32 : sans manifeste
//! Common-Controls v6, son import direct empêche
//! l'exécutable de démarrer (`STATUS_ENTRYPOINT_NOT_
//! FOUND` prouvé sur le PC de Redouane le 20 déc.).
//! Le message `TaskbarButtonCreated` (redémarrage de
//! l'Explorateur) arme une ré-ajout complet des
//! boutons et de la progression au cycle suivant.
//!
//! États honnêtes : sans média, les trois boutons sont
//! présents mais grisés et aucune progression n'est
//! montrée ; précédent/suivant grisés quand aucun
//! élément lisible n'existe dans la direction (absents
//! grisés sautés comme l'action existante, boucle
//! playlist comprise) ; icône lecture/pause toujours
//! conforme à l'état réel ; progression seulement si
//! la durée est connue et finie (flux = rien, jamais
//! inventée), jaune en pause (`TBPF_PAUSED`), jamais
//! d'état erreur sans vraie erreur. La même sous-classe
//! écoute aussi la veille système (`WM_POWERBROADCAST`)
//! et le verrouillage de session
//! (`WM_WTSSESSION_CHANGE`, enregistrement WTS borné au
//! HWND principal) pour la pause façon IINA
//! (pause_conditions.rs) : niveau `system_away()` relu
//! au cycle d'interface, plus un rappel immédiat au
//! message de veille — le cycle peut ne plus tourner
//! avant la suspension. Musique, mini et
//! plein écran partagent la même fenêtre principale :
//! mêmes boutons, même progression. Hors Windows, le
//! module est inerte : rien n'est prétendu.
//!
//! Limites honnêtes : la couleur de progression est
//! celle de Windows (vert/jaune), non teintable en
//! accent monochrome ; les drapeaux d'absence de la playlist
//! sont ceux connus de l'interface (un fichier disparu
//! depuis l'import sans revérification laisse le
//! bouton actif, le clic saute alors l'absent et le
//! dit, comme le menu) ; les infobulles des boutons
//! sont lues par Narrator via le Shell, sans libellé
//! UIA propre à Pandia.

use crate::media_keys::MediaKey;
use std::sync::mpsc::SyncSender;

/// Bouton de l'aperçu barre des tâches. L'ordre est
/// celui affiché sous la vignette, de gauche à droite.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ThumbButton {
    Previous,
    PlayPause,
    Next,
}

impl ThumbButton {
    pub const ALL: [ThumbButton; 3] = [
        ThumbButton::Previous,
        ThumbButton::PlayPause,
        ThumbButton::Next,
    ];

    /// Id `THUMBBUTTON.iId`, rendu dans le mot bas de
    /// `WM_COMMAND`. Plage propre à Pandia, hors des
    /// ids de menu winit/Slint.
    pub fn id(self) -> u32 {
        match self {
            ThumbButton::Previous => 0x1001,
            ThumbButton::PlayPause => 0x1002,
            ThumbButton::Next => 0x1003,
        }
    }

    pub fn from_id(id: u32) -> Option<ThumbButton> {
        ThumbButton::ALL.iter().find(|b| b.id() == id).copied()
    }

    /// Touche média équivalente : le clic suit
    /// exactement la décision des touches média
    /// (`media_keys::decision`, modales protégées) et
    /// redispatch l'action de menu existante.
    pub fn media_key(self) -> MediaKey {
        match self {
            ThumbButton::Previous => MediaKey::Previous,
            ThumbButton::PlayPause => MediaKey::PlayPause,
            ThumbButton::Next => MediaKey::Next,
        }
    }
}

/// `THBN_CLICKED` (shobjidl_core.h) : mot haut de
/// `wParam` d'un `WM_COMMAND` de bouton d'aperçu.
pub const THBN_CLICKED: u32 = 0x1800;

/// Décode un `WM_COMMAND` : bouton d'aperçu cliqué, ou
/// `None` pour tout autre ordre (menu, contrôle…) —
/// jamais deviné. `wparam` est le `WPARAM` brut.
pub fn decode_command(wparam: usize) -> Option<ThumbButton> {
    let high = ((wparam >> 16) & 0xffff) as u32;
    if high != THBN_CLICKED {
        return None;
    }
    ThumbButton::from_id((wparam & 0xffff) as u32)
}

/// Glyphe redessiné d'un bouton. Lecture et pause sont
/// deux glyphes du même bouton central, échangés selon
/// l'état réel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Glyph {
    Previous,
    Play,
    Pause,
    Next,
}

/// Instantané publié dans la barre des tâches, composé
/// par l'interface depuis l'état lecteur et la
/// playlist. `can_previous`/`can_next` viennent de
/// [`can_step`] sur les drapeaux d'absence connus.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Snapshot {
    pub has_media: bool,
    pub paused: bool,
    pub can_previous: bool,
    pub can_next: bool,
    pub position_s: f64,
    pub duration_s: f64,
    pub lang_en: bool,
    /// Couleur du glyphe, RGB `0xrrggbb` : accent monochrome
    /// en temps normal, couleur texte système en
    /// contraste élevé Windows (choisie par
    /// l'utilisateur, jamais devinée).
    pub glyph_rgb: u32,
}

/// Un élément lisible existe-t-il dans la direction ?
/// Même ordre que l'action suivant/précédent existante
/// (`playlist_ops::step_order` : absents sautés,
/// rebouclage seulement en boucle playlist, seul
/// lisible en boucle = relecture du courant donc
/// bouton actif ; sans courant, suivant cherche depuis
/// le début et précédent depuis la fin). Balayage sans
/// allocation, appelé à chaque cycle d'interface même
/// playlist géante ; équivalence avec `step_order`
/// verrouillée par test exhaustif petit.
pub fn can_step(
    len: usize,
    current: Option<usize>,
    forward: bool,
    wrap: bool,
    is_missing: impl Fn(usize) -> bool,
) -> bool {
    if len == 0 {
        return false;
    }
    let current = current.filter(|i| *i < len);
    let any_playable = |range: &mut dyn Iterator<Item = usize>| {
        for index in range {
            if !is_missing(index) {
                return true;
            }
        }
        false
    };
    match (current, forward) {
        (Some(cur), true) => {
            any_playable(&mut (cur + 1..len))
                || (wrap && any_playable(&mut (0..=cur)))
        }
        (Some(cur), false) => {
            any_playable(&mut (0..cur).rev())
                || (wrap && any_playable(&mut (cur..len).rev()))
        }
        (None, true) => any_playable(&mut (0..len)),
        (None, false) => any_playable(&mut (0..len).rev()),
    }
}

/// État publié d'un bouton : glyphe, actif ou grisé,
/// infobulle FR/EN (lue par le Shell et Narrator).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ButtonState {
    pub button: ThumbButton,
    pub glyph: Glyph,
    pub enabled: bool,
    pub tooltip: &'static str,
}

/// Les trois boutons pour un instantané. Sans média :
/// tous grisés, glyphe lecture au centre (rien ne
/// joue). Média ouvert : centre toujours actif, glyphe
/// pause pendant la lecture et lecture pendant la
/// pause, infobulle de l'action que le clic fera.
pub fn buttons(snapshot: &Snapshot) -> [ButtonState; 3] {
    let en = snapshot.lang_en;
    let playing = snapshot.has_media && !snapshot.paused;
    [
        ButtonState {
            button: ThumbButton::Previous,
            glyph: Glyph::Previous,
            enabled: snapshot.has_media && snapshot.can_previous,
            tooltip: if en { "Previous" } else { "Précédent" },
        },
        ButtonState {
            button: ThumbButton::PlayPause,
            glyph: if playing { Glyph::Pause } else { Glyph::Play },
            enabled: snapshot.has_media,
            tooltip: match (playing, en) {
                (true, false) => "Pause",
                (true, true) => "Pause",
                (false, false) => "Lecture",
                (false, true) => "Play",
            },
        },
        ButtonState {
            button: ThumbButton::Next,
            glyph: Glyph::Next,
            enabled: snapshot.has_media && snapshot.can_next,
            tooltip: if en { "Next" } else { "Suivant" },
        },
    ]
}

/// Progression publiée sur l'icône, en millièmes.
/// `Hidden` = `TBPF_NOPROGRESS` : sans média, durée
/// inconnue (flux) ou position non finie, rien n'est
/// inventé. `Paused` = `TBPF_PAUSED` (jaune Windows).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    Hidden,
    Normal(u64),
    Paused(u64),
}

/// Dénominateur publié à `SetProgressValue` : les
/// millièmes donnent une barre fine sans republier à
/// chaque cycle (changement seulement).
pub const PROGRESS_TOTAL: u64 = 1000;

pub fn progress(snapshot: &Snapshot) -> Progress {
    if !snapshot.has_media
        || !snapshot.duration_s.is_finite()
        || snapshot.duration_s <= 0.0
        || !snapshot.position_s.is_finite()
    {
        return Progress::Hidden;
    }
    let ratio = (snapshot.position_s / snapshot.duration_s).clamp(0.0, 1.0);
    let permille = (ratio * PROGRESS_TOTAL as f64).round() as u64;
    if snapshot.paused {
        Progress::Paused(permille)
    } else {
        Progress::Normal(permille)
    }
}

/// Taille de base du glyphe dessiné à 96 DPI : 32×32.
/// Sous Windows, la taille réelle suit le DPI de la
/// fenêtre ([`glyph_size_for_dpi`]) pour rester nette
/// sur écran 150/200 % au lieu d'être étirée floue.
pub const GLYPH_SIZE: usize = 32;

/// Taille de glyphe pour un DPI fenêtre : 32 à 96 DPI,
/// proportionnelle ensuite, bornée 32..=64 (DPI nul ou
/// illisible = base, jamais une taille inventée géante).
pub fn glyph_size_for_dpi(dpi: u32) -> usize {
    if dpi == 0 {
        return GLYPH_SIZE;
    }
    ((GLYPH_SIZE as u32 * dpi + 48) / 96).clamp(32, 64) as usize
}

/// Le point normalisé (0..1) est-il dans le glyphe ?
/// Formes redessinées : triangles et barres aux
/// proportions des contrôles de lecture usuels, aucun
/// asset repris.
fn glyph_contains(glyph: Glyph, x: f64, y: f64) -> bool {
    fn in_triangle(
        x: f64,
        y: f64,
        ax: f64,
        ay: f64,
        bx: f64,
        by: f64,
        cx: f64,
        cy: f64,
    ) -> bool {
        let sign = |x1: f64, y1: f64, x2: f64, y2: f64, x3: f64, y3: f64| {
            (x1 - x3) * (y2 - y3) - (x2 - x3) * (y1 - y3)
        };
        let d1 = sign(x, y, ax, ay, bx, by);
        let d2 = sign(x, y, bx, by, cx, cy);
        let d3 = sign(x, y, cx, cy, ax, ay);
        let has_neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
        let has_pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
        !(has_neg && has_pos)
    }
    fn in_bar(x: f64, y: f64, x0: f64, x1: f64) -> bool {
        (x0..=x1).contains(&x) && (0.24..=0.76).contains(&y)
    }
    match glyph {
        Glyph::Play => in_triangle(x, y, 0.34, 0.22, 0.34, 0.78, 0.80, 0.50),
        Glyph::Pause => in_bar(x, y, 0.27, 0.43) || in_bar(x, y, 0.57, 0.73),
        Glyph::Next => {
            in_triangle(x, y, 0.16, 0.24, 0.16, 0.76, 0.58, 0.50)
                || in_bar(x, y, 0.65, 0.78)
        }
        Glyph::Previous => {
            in_triangle(x, y, 0.84, 0.24, 0.84, 0.76, 0.42, 0.50)
                || in_bar(x, y, 0.22, 0.35)
        }
    }
}

/// Pixels BGRA du glyphe (ordre Windows 32 bits),
/// sur-échantillonnés 4×4 pour des bords doux à
/// l'échelle de l'aperçu. Couleur pleine, alpha de
/// couverture ; fond transparent.
pub fn glyph_bgra(glyph: Glyph, rgb: u32) -> Vec<u8> {
    glyph_bgra_size(glyph, rgb, GLYPH_SIZE)
}

/// Même glyphe à une taille donnée (DPI fenêtre).
pub fn glyph_bgra_size(glyph: Glyph, rgb: u32, size: usize) -> Vec<u8> {
    let size = size.clamp(8, 128);
    let (r, g, b) = (
        ((rgb >> 16) & 0xff) as u8,
        ((rgb >> 8) & 0xff) as u8,
        (rgb & 0xff) as u8,
    );
    let mut pixels = vec![0u8; size * size * 4];
    const SS: usize = 4;
    for py in 0..size {
        for px in 0..size {
            let mut covered = 0usize;
            for sy in 0..SS {
                for sx in 0..SS {
                    // Centres de sous-cellules : symétrie
                    // exacte précédent/suivant.
                    let x = (px * SS + sx) as f64 + 0.5;
                    let x = x / (size * SS) as f64;
                    let y = (py * SS + sy) as f64 + 0.5;
                    let y = y / (size * SS) as f64;
                    if glyph_contains(glyph, x, y) {
                        covered += 1;
                    }
                }
            }
            if covered > 0 {
                let at = (py * size + px) * 4;
                pixels[at] = b;
                pixels[at + 1] = g;
                pixels[at + 2] = r;
                pixels[at + 3] = (covered * 255 / (SS * SS)) as u8;
            }
        }
    }
    pixels
}


/// Cause d'absence système, suivies séparément : un
/// réveil ne déverrouille pas, un déverrouillage ne
/// réveille pas, une reconnexion de session peut
/// arriver session encore verrouillée.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemAwayKind {
    Suspended,
    Locked,
    Disconnected,
}

/// `WM_POWERBROADCAST` (winuser.h).
pub const WM_POWERBROADCAST: u32 = 0x0218;
/// `WM_WTSSESSION_CHANGE` (winuser.h).
pub const WM_WTSSESSION_CHANGE: u32 = 0x02B1;

/// Décode un message système Windows en (cause,
/// absent) : `None` pour tout le reste, jamais deviné.
/// `PBT_APMRESUMEAUTOMATIC` (0x12, réveil sans
/// utilisateur, écran éteint) ne lève pas l'absence :
/// seule la reprise avec utilisateur
/// (`PBT_APMRESUMESUSPEND`, 0x07) relance, sinon la
/// lecture repartirait écran noir. La déconnexion de
/// session (changement d'utilisateur, Bureau à
/// distance) compte comme absence, sa reconnexion la
/// lève sans toucher au verrouillage éventuel.
pub fn decode_system_message(
    msg: u32,
    wparam: usize,
) -> Option<(SystemAwayKind, bool)> {
    match msg {
        WM_POWERBROADCAST => match wparam {
            0x0004 => Some((SystemAwayKind::Suspended, true)), // PBT_APMSUSPEND
            0x0007 => Some((SystemAwayKind::Suspended, false)), // PBT_APMRESUMESUSPEND
            _ => None,
        },
        WM_WTSSESSION_CHANGE => match wparam {
            0x7 => Some((SystemAwayKind::Locked, true)), // WTS_SESSION_LOCK
            0x8 => Some((SystemAwayKind::Locked, false)), // WTS_SESSION_UNLOCK
            0x2 | 0x4 => Some((SystemAwayKind::Disconnected, true)),
            0x1 | 0x3 => Some((SystemAwayKind::Disconnected, false)),
            _ => None,
        },
        _ => None,
    }
}

static SYSTEM_SUSPENDED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static SYSTEM_LOCKED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static SYSTEM_DISCONNECTED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Système en veille ou session verrouillée /
/// déconnectée, d'après les messages Windows reçus par
/// la sous-classe. Hors Windows : toujours faux, rien
/// n'est prétendu.
pub fn system_away() -> bool {
    use std::sync::atomic::Ordering::Relaxed;
    SYSTEM_SUSPENDED.load(Relaxed)
        || SYSTEM_LOCKED.load(Relaxed)
        || SYSTEM_DISCONNECTED.load(Relaxed)
}

thread_local! {
    /// Rappel immédiat au message système, thread
    /// interface seul (la sous-classe y tourne) : la
    /// pause de veille ne peut pas attendre le cycle
    /// d'interface, la suspension peut le précéder.
    static SYSTEM_AWAY_HANDLER: std::cell::RefCell<
        Option<Box<dyn Fn(bool)>>,
    > = const { std::cell::RefCell::new(None) };
}

/// Pose (ou retire avec `None`) le rappel immédiat
/// d'absence système, appelé sur le thread interface
/// avec le niveau combiné après chaque message
/// veille/verrouillage. Le niveau reste relu par
/// `system_away()` au cycle d'interface : le rappel ne
/// sert qu'à pauser avant la suspension.
pub fn set_system_away_handler(handler: Option<Box<dyn Fn(bool)>>) {
    SYSTEM_AWAY_HANDLER.with(|slot| *slot.borrow_mut() = handler);
}

/// Applique un message système reçu par la
/// sous-classe : met à jour le niveau, puis rappel
/// immédiat. Rend vrai si le message était un message
/// d'absence reconnu (il part quand même à winit).
pub fn note_system_message(msg: u32, wparam: usize) -> bool {
    use std::sync::atomic::Ordering::Relaxed;
    let Some((kind, away)) = decode_system_message(msg, wparam) else {
        return false;
    };
    match kind {
        SystemAwayKind::Suspended => SYSTEM_SUSPENDED.store(away, Relaxed),
        SystemAwayKind::Locked => SYSTEM_LOCKED.store(away, Relaxed),
        SystemAwayKind::Disconnected => {
            SYSTEM_DISCONNECTED.store(away, Relaxed)
        }
    }
    let combined = system_away();
    SYSTEM_AWAY_HANDLER.with(|slot| {
        if let Some(handler) = slot.borrow().as_ref() {
            handler(combined);
        }
    });
    true
}


/// Écran rallumé (`GUID_CONSOLE_DISPLAY_STATE` = 1) :
/// lève l'absence « suspendu » seulement. Veille
/// moderne (S0) : `PBT_APMRESUMESUSPEND` peut ne
/// jamais arriver alors que l'écran se rallume devant
/// l'utilisateur — sans ceci, la lecture resterait
/// bloquée en pause. Écran éteint (0) ou atténué (2,
/// away mode) ne pose ni ne lève rien : un écran éteint
/// n'est pas une veille, et un réveil automatique écran
/// éteint ne doit pas relancer la lecture. Le
/// verrouillage éventuel reste porté par son niveau.
pub fn note_display_state(state: u32) -> bool {
    if state != 1 {
        return false;
    }
    SYSTEM_SUSPENDED.store(false, std::sync::atomic::Ordering::Relaxed);
    let combined = system_away();
    SYSTEM_AWAY_HANDLER.with(|slot| {
        if let Some(handler) = slot.borrow().as_ref() {
            handler(combined);
        }
    });
    true
}

/// Contrôleur barre des tâches. `sync` est appelé à
/// chaque cycle d'interface avec le HWND de la fenêtre
/// principale (0 = pas encore de fenêtre) et
/// l'instantané courant ; il n'appelle Windows que sur
/// changement réel (boutons, millièmes de progression,
/// redémarrage de l'Explorateur). Les clics partent
/// par le canal donné à la construction. Hors Windows
/// : inerte, aucun clic prétendu.
/// Matériau Windows des fenêtres secondaires
/// (Historique, Réglages, Journal, Inspecteur,
/// À propos) : Mica `DWMSBT_MAINWINDOW` sur la
/// barre de titre native seulement, client Slint
/// opaque inchangé (palier 1, étude 24 déc.).
/// Jamais la fenêtre principale : invisible sous
/// la vidéo, et teinter le letterbox noir
/// détruirait le rendu cinéma. Jamais Acrylic :
/// flou vivant GPU pour surfaces transitoires.
/// Contraste élevé : aucun matériau, fonds opaques
/// seuls, sans compter sur un repli système non
/// documenté pour l'attribut DWM brut.
pub fn secondary_backdrop_value(high_contrast: bool) -> i32 {
    // DWMSBT_NONE = 1, DWMSBT_MAINWINDOW (Mica) = 2.
    if high_contrast { 1 } else { 2 }
}

/// Pose le backdrop Mica d'une fenêtre secondaire.
/// Windows 11 22H2+ seulement : avant, l'appel
/// échoue et est ignoré, apparence actuelle exacte.
/// Hors Windows : inerte.
pub fn apply_secondary_backdrop(hwnd: isize, high_contrast: bool) {
    #[cfg(windows)]
    {
        win::apply_secondary_backdrop(hwnd, high_contrast);
    }
    #[cfg(not(windows))]
    {
        let _ = (hwnd, high_contrast);
    }
}

pub struct Taskbar {
    #[cfg(windows)]
    inner: win::Inner,
    #[cfg(not(windows))]
    _sender: SyncSender<ThumbButton>,
}

impl Taskbar {
    pub fn new(sender: SyncSender<ThumbButton>) -> Taskbar {
        #[cfg(windows)]
        {
            Taskbar { inner: win::Inner::new(sender) }
        }
        #[cfg(not(windows))]
        {
            Taskbar { _sender: sender }
        }
    }

    /// Synchronise boutons et progression. Rend vrai si
    /// les boutons sont réellement posés dans
    /// l'Explorateur après ce cycle.
    pub fn sync(&mut self, hwnd: isize, snapshot: &Snapshot) -> bool {
        #[cfg(windows)]
        {
            self.inner.sync(hwnd, snapshot)
        }
        #[cfg(not(windows))]
        {
            let _ = (hwnd, snapshot);
            false
        }
    }

    /// Barre haute fusionnée sans bordure
    /// (window_chrome.rs) : pose la sous-classe dès
    /// l'état vide (le tirage des bords ne peut pas
    /// attendre le premier média) et publie la
    /// géométrie physique de la ligne pour le
    /// hit-test `WM_NCHITTEST`, Snap Layouts compris
    /// (`max_btn_w_px`, `snap_enabled` hors plein
    /// écran et musique/mini verrouillé). Rend le
    /// survol/pressé non-client du bouton agrandir,
    /// à republier à l'interface. Aucun COM ici : les
    /// boutons d'aperçu gardent leur chemin différé.
    /// Hors Windows : inerte, (faux, faux).
    pub fn sync_window_chrome(
        &mut self,
        hwnd: isize,
        bar_h_px: i32,
        row_h_px: i32,
        caption_reserve_px: i32,
        max_btn_w_px: i32,
        snap_enabled: bool,
    ) -> (bool, bool) {
        #[cfg(windows)]
        {
            self.inner.sync_window_chrome(
                hwnd,
                bar_h_px,
                row_h_px,
                caption_reserve_px,
                max_btn_w_px,
                snap_enabled,
            )
        }
        #[cfg(not(windows))]
        {
            let _ = (
                hwnd,
                bar_h_px,
                row_h_px,
                caption_reserve_px,
                max_btn_w_px,
                snap_enabled,
            );
            (false, false)
        }
    }

    /// Retrait propre : progression éteinte, sous-classe
    /// retirée, icônes et COM libérés, avant les
    /// sauvegardes de sortie. Idempotent.
    pub fn shutdown(&mut self) {
        #[cfg(windows)]
        {
            self.inner.shutdown();
        }
    }
}

impl Drop for Taskbar {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(windows)]
mod win {
    use super::{
        buttons, decode_command, glyph_bgra_size, glyph_size_for_dpi,
        progress, ButtonState, Glyph, Progress, Snapshot, ThumbButton,
        PROGRESS_TOTAL,
    };
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::mpsc::SyncSender;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    type HResult = i32;
    const RPC_E_CHANGED_MODE: HResult = 0x8001_0106u32 as i32;
    const COINIT_APARTMENTTHREADED: u32 = 0x2;
    const COINIT_DISABLE_OLE1DDE: u32 = 0x4;
    const CLSCTX_INPROC_SERVER: u32 = 0x1;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }
    const fn guid(data1: u32, data2: u16, data3: u16, data4: [u8; 8]) -> Guid {
        Guid { data1, data2, data3, data4 }
    }
    /// `CLSID_TaskbarList` (shobjidl_core.h).
    const CLSID_TASKBAR_LIST: Guid = guid(
        0x56FD_F344, 0xFD6D, 0x11D0,
        [0x95, 0x8A, 0x00, 0x60, 0x97, 0xC9, 0xA2, 0xB0],
    );
    /// `IID_ITaskbarList3` (shobjidl_core.h).
    const IID_ITASKBAR_LIST3: Guid = guid(
        0xEA1A_FB91, 0x9E28, 0x4B86,
        [0x90, 0xE9, 0x9E, 0x9F, 0x8A, 0x5E, 0xEF, 0xAF],
    );

    // Vtable ITaskbarList3 : IUnknown (3) +
    // ITaskbarList (HrInit, AddTab, DeleteTab,
    // ActivateTab, SetActiveAlt) + ITaskbarList2
    // (MarkFullscreenWindow) + ITaskbarList3
    // (SetProgressValue, SetProgressState, RegisterTab,
    // UnregisterTab, SetTabOrder, SetTabActive,
    // ThumbBarAddButtons, ThumbBarUpdateButtons,
    // ThumbBarSetImageList, SetOverlayIcon,
    // SetThumbnailTooltip, SetThumbnailClip), ordre de
    // shobjidl_core.h, taille verrouillée.
    type ReleaseFn = unsafe extern "system" fn(*mut c_void) -> u32;
    type HrInitFn = unsafe extern "system" fn(*mut c_void) -> HResult;
    type SetProgressValueFn =
        unsafe extern "system" fn(*mut c_void, isize, u64, u64) -> HResult;
    type SetProgressStateFn =
        unsafe extern "system" fn(*mut c_void, isize, u32) -> HResult;
    type ThumbBarButtonsFn = unsafe extern "system" fn(
        *mut c_void,
        isize,
        u32,
        *const ThumbButtonW,
    ) -> HResult;

    #[repr(C)]
    struct TaskbarList3Vtbl {
        query_interface: usize,
        add_ref: usize,
        release: ReleaseFn,
        hr_init: HrInitFn,
        add_tab: usize,
        delete_tab: usize,
        activate_tab: usize,
        set_active_alt: usize,
        mark_fullscreen_window: usize,
        set_progress_value: SetProgressValueFn,
        set_progress_state: SetProgressStateFn,
        register_tab: usize,
        unregister_tab: usize,
        set_tab_order: usize,
        set_tab_active: usize,
        thumb_bar_add_buttons: ThumbBarButtonsFn,
        thumb_bar_update_buttons: ThumbBarButtonsFn,
        thumb_bar_set_image_list: usize,
        set_overlay_icon: usize,
        set_thumbnail_tooltip: usize,
        set_thumbnail_clip: usize,
    }
    const _: () = assert!(
        std::mem::size_of::<TaskbarList3Vtbl>()
            == 21 * std::mem::size_of::<usize>()
    );

    /// `THUMBBUTTON` (shobjidl_core.h) : masque, id,
    /// bitmap d'image-list (inutilisé, icônes directes),
    /// HICON, infobulle 260 WCHAR, drapeaux.
    #[repr(C)]
    struct ThumbButtonW {
        mask: u32,
        id: u32,
        bitmap: u32,
        icon: isize,
        tip: [u16; 260],
        flags: u32,
    }
    const _: () = assert!(
        std::mem::size_of::<ThumbButtonW>()
            == if cfg!(target_pointer_width = "64") { 552 } else { 540 }
    );
    // Décalages verrouillés (64 bits : mask 0, id 4,
    // bitmap 8, icon 16 après bourrage, tip 24..544,
    // flags 544, taille 552 avec bourrage final
    // d'alignement pointeur ; 544 est le décalage de
    // flags, pas la taille).
    const _: () = assert!(std::mem::offset_of!(ThumbButtonW, mask) == 0);
    const _: () = assert!(std::mem::offset_of!(ThumbButtonW, id) == 4);
    const _: () = assert!(std::mem::offset_of!(ThumbButtonW, bitmap) == 8);
    const _: () = assert!(
        std::mem::offset_of!(ThumbButtonW, icon)
            == if cfg!(target_pointer_width = "64") { 16 } else { 12 }
    );
    const _: () = assert!(
        std::mem::offset_of!(ThumbButtonW, tip)
            == if cfg!(target_pointer_width = "64") { 24 } else { 16 }
    );
    const _: () = assert!(
        std::mem::offset_of!(ThumbButtonW, flags)
            == if cfg!(target_pointer_width = "64") { 544 } else { 536 }
    );
    const THB_ICON: u32 = 0x2;
    const THB_TOOLTIP: u32 = 0x4;
    const THB_FLAGS: u32 = 0x8;
    const THBF_ENABLED: u32 = 0x0;
    const THBF_DISABLED: u32 = 0x1;

    /// `TBPFLAG` (shobjidl_core.h). Jamais
    /// `TBPF_ERROR` : aucune vraie erreur d'état n'est
    /// exposée par le lecteur, l'inventer serait faux.
    const TBPF_NOPROGRESS: u32 = 0x0;
    const TBPF_NORMAL: u32 = 0x2;
    const TBPF_PAUSED: u32 = 0x8;

    const WM_COMMAND: u32 = 0x0111;

    #[cfg_attr(target_env = "msvc", link(name = "ole32", kind = "raw-dylib"))]
    #[cfg_attr(not(target_env = "msvc"), link(name = "ole32"))]
    extern "system" {
        fn CoInitializeEx(reserved: *mut c_void, co_init: u32) -> HResult;
        fn CoUninitialize();
        fn CoCreateInstance(
            clsid: *const Guid,
            outer: *mut c_void,
            cls_context: u32,
            iid: *const Guid,
            out: *mut *mut c_void,
        ) -> HResult;
    }

    type WndProc = unsafe extern "system" fn(
        hwnd: isize,
        msg: u32,
        wparam: usize,
        lparam: isize,
    ) -> isize;

    /// `GWLP_WNDPROC` (winuser.h).
    const GWLP_WNDPROC: i32 = -4;
    /// Procédure winit d'origine, chaînée pour tout
    /// message non consommé. Thread interface seul.
    static ORIGINAL_WNDPROC: std::sync::atomic::AtomicIsize =
        std::sync::atomic::AtomicIsize::new(0);

    #[cfg_attr(target_env = "msvc", link(name = "user32", kind = "raw-dylib"))]
    #[cfg_attr(not(target_env = "msvc"), link(name = "user32"))]
    extern "system" {
        fn RegisterWindowMessageW(name: *const u16) -> u32;
        fn CreateIconIndirect(info: *mut IconInfo) -> isize;
        fn DestroyIcon(icon: isize) -> i32;
        fn GetDC(hwnd: isize) -> isize;
        fn ReleaseDC(hwnd: isize, dc: isize) -> i32;
        fn GetDpiForWindow(hwnd: isize) -> u32;
        #[cfg(target_pointer_width = "64")]
        fn SetWindowLongPtrW(hwnd: isize, index: i32, value: isize) -> isize;
        #[cfg(target_pointer_width = "64")]
        fn GetWindowLongPtrW(hwnd: isize, index: i32) -> isize;
        #[cfg(not(target_pointer_width = "64"))]
        fn SetWindowLongW(hwnd: isize, index: i32, value: i32) -> i32;
        #[cfg(not(target_pointer_width = "64"))]
        fn GetWindowLongW(hwnd: isize, index: i32) -> i32;
        fn RegisterPowerSettingNotification(
            recipient: isize,
            guid: *const Guid,
            flags: u32,
        ) -> isize;
        fn UnregisterPowerSettingNotification(handle: isize) -> i32;
        fn CallWindowProcW(
            proc_: isize,
            hwnd: isize,
            msg: u32,
            wparam: usize,
            lparam: isize,
        ) -> isize;
        fn DefWindowProcW(
            hwnd: isize,
            msg: u32,
            wparam: usize,
            lparam: isize,
        ) -> isize;
    }

    #[cfg_attr(target_env = "msvc", link(name = "kernel32", kind = "raw-dylib"))]
    #[cfg_attr(not(target_env = "msvc"), link(name = "kernel32"))]
    extern "system" {
        fn SetLastError(code: u32);
        fn GetLastError() -> u32;
    }

    // Notifications de session (verrouillage) : wtsapi32,
    // même motif d'import que user32/gdi32 ci-dessus.
    #[cfg_attr(target_env = "msvc", link(name = "wtsapi32", kind = "raw-dylib"))]
    #[cfg_attr(not(target_env = "msvc"), link(name = "wtsapi32"))]
    extern "system" {
        fn WTSRegisterSessionNotification(hwnd: isize, flags: u32) -> i32;
        fn WTSUnRegisterSessionNotification(hwnd: isize) -> i32;
    }
    /// `NOTIFY_FOR_THIS_SESSION` (wtsapi32.h) : notre
    /// session seule, jamais celles des autres.
    const NOTIFY_FOR_THIS_SESSION: u32 = 0;

    /// Pose notre WndProc, rend l'ancienne (0 = échec).
    unsafe fn set_wndproc(hwnd: isize, proc_: WndProc) -> isize {
        #[cfg(target_pointer_width = "64")]
        {
            unsafe { SetWindowLongPtrW(hwnd, GWLP_WNDPROC, proc_ as isize) }
        }
        #[cfg(not(target_pointer_width = "64"))]
        {
            unsafe {
                SetWindowLongW(hwnd, GWLP_WNDPROC, proc_ as usize as i32)
                    as isize
            }
        }
    }

    /// WndProc actuellement posée sur la fenêtre.
    unsafe fn get_wndproc(hwnd: isize) -> isize {
        #[cfg(target_pointer_width = "64")]
        {
            unsafe { GetWindowLongPtrW(hwnd, GWLP_WNDPROC) }
        }
        #[cfg(not(target_pointer_width = "64"))]
        {
            unsafe { GetWindowLongW(hwnd, GWLP_WNDPROC) as isize }
        }
    }

    // Bitmaps GDI : gdi32, pas user32 — les déclarer
    // dans user32 en raw-dylib MSVC génère un import
    // introuvable au chargement (STATUS_ENTRYPOINT_
    // NOT_FOUND prouvé sur le PC de Redouane).
    #[cfg_attr(target_env = "msvc", link(name = "gdi32", kind = "raw-dylib"))]
    #[cfg_attr(not(target_env = "msvc"), link(name = "gdi32"))]
    extern "system" {
        fn CreateBitmap(
            width: i32,
            height: i32,
            planes: u32,
            bits_per_pixel: u32,
            bits: *const c_void,
        ) -> isize;
        fn CreateDIBSection(
            dc: isize,
            info: *const BitmapInfo,
            usage: u32,
            bits: *mut *mut c_void,
            section: isize,
            offset: u32,
        ) -> isize;
        fn DeleteObject(object: isize) -> i32;
    }

    #[repr(C)]
    struct IconInfo {
        is_icon: i32,
        hot_x: u32,
        hot_y: u32,
        mask_bitmap: isize,
        color_bitmap: isize,
    }
    #[repr(C)]
    struct BitmapInfoHeader {
        size: u32,
        width: i32,
        height: i32,
        planes: u16,
        bit_count: u16,
        compression: u32,
        size_image: u32,
        x_pels_per_meter: i32,
        y_pels_per_meter: i32,
        clr_used: u32,
        clr_important: u32,
    }
    #[repr(C)]
    struct BitmapInfo {
        header: BitmapInfoHeader,
        colors: [u32; 1],
    }

    /// Canal des clics, posé à la construction : la
    /// sous-classe est une fonction C sans capture, le
    /// canal vit ici. Un seul contrôleur par processus
    /// (fenêtre principale unique, instance unique).
    static CLICK_SENDER: Mutex<Option<SyncSender<ThumbButton>>> =
        Mutex::new(None);
    /// Message `TaskbarButtonCreated` enregistré (0 =
    /// pas encore), et armement de ré-ajout après
    /// redémarrage de l'Explorateur.
    static TASKBAR_CREATED_MSG: AtomicU32 = AtomicU32::new(0);
    /// Géométrie physique de la ligne unique fusionnée
    /// (hauteur de barre, réserve épingle + boutons),
    /// publiée à chaque cycle par
    /// `sync_window_chrome`, lue par le hit-test de la
    /// sous-classe. 0 = pas encore publiée : replis
    /// 36/178 × DPI dans le hit-test.
    static CHROME_BAR_H_PX: std::sync::atomic::AtomicI32 =
        std::sync::atomic::AtomicI32::new(0);
    static CHROME_ROW_H_PX: std::sync::atomic::AtomicI32 =
        std::sync::atomic::AtomicI32::new(0);
    static CHROME_RESERVE_PX: std::sync::atomic::AtomicI32 =
        std::sync::atomic::AtomicI32::new(0);
    /// Snap Layouts : largeur physique du bouton
    /// agrandir et éligibilité publiée par le cycle
    /// d'interface (faux en plein écran et en
    /// musique/mini verrouillé), survol/pressé
    /// non-client relus par le même cycle.
    static CHROME_MAX_BTN_W_PX: std::sync::atomic::AtomicI32 =
        std::sync::atomic::AtomicI32::new(0);
    static CHROME_SNAP_ENABLED: AtomicBool =
        AtomicBool::new(false);
    static CHROME_MAX_HOVER: AtomicBool = AtomicBool::new(false);
    static CHROME_MAX_PRESSED: AtomicBool =
        AtomicBool::new(false);
    /// HWND ayant reçu les coins arrondis DWM (une
    /// fois par fenêtre, échec silencieux Windows 10).
    static CHROME_CORNERS_HWND: std::sync::atomic::AtomicIsize =
        std::sync::atomic::AtomicIsize::new(0);

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct RectW {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct PointW {
        x: i32,
        y: i32,
    }

    #[cfg_attr(target_env = "msvc", link(name = "user32", kind = "raw-dylib"))]
    #[cfg_attr(not(target_env = "msvc"), link(name = "user32"))]
    extern "system" {
        fn GetWindowRect(hwnd: isize, rect: *mut RectW) -> i32;
        fn GetCursorPos(point: *mut PointW) -> i32;
        fn IsZoomed(hwnd: isize) -> i32;
        fn IsIconic(hwnd: isize) -> i32;
        fn PostMessageW(
            hwnd: isize,
            msg: u32,
            wparam: usize,
            lparam: isize,
        ) -> i32;
        fn GetAsyncKeyState(vkey: i32) -> i16;
        fn SetWindowPos(
            hwnd: isize,
            insert_after: isize,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> i32;
    }

    // Coins arrondis Windows 11 pour la fenêtre sans
    // bordure : dwmapi, attribut ignoré sous
    // Windows 10 (échec sans conséquence).
    #[cfg_attr(target_env = "msvc", link(name = "dwmapi", kind = "raw-dylib"))]
    #[cfg_attr(not(target_env = "msvc"), link(name = "dwmapi"))]
    extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: isize,
            attribute: u32,
            value: *const c_void,
            size: u32,
        ) -> i32;
    }

    pub fn apply_secondary_backdrop(hwnd: isize, high_contrast: bool) {
        if hwnd == 0 {
            return;
        }
        // DWMWA_SYSTEMBACKDROP_TYPE (38), valeur i32.
        // Sûr : valeur locale vivante pendant l'appel,
        // échec ignoré (Windows 10, build < 22621).
        let backdrop: i32 =
            super::secondary_backdrop_value(high_contrast);
        unsafe {
            DwmSetWindowAttribute(
                hwnd,
                38,
                &backdrop as *const i32 as *const c_void,
                4,
            )
        };
    }

    /// Style `GWL_STYLE` (-16) de la fenêtre.
    unsafe fn get_style(hwnd: isize) -> u32 {
        #[cfg(target_pointer_width = "64")]
        {
            unsafe { GetWindowLongPtrW(hwnd, -16) as u32 }
        }
        #[cfg(not(target_pointer_width = "64"))]
        {
            unsafe { GetWindowLongW(hwnd, -16) as u32 }
        }
    }

    /// Le point écran est-il sur le bouton
    /// agrandir/restaurer éligible Snap Layouts ?
    /// État réel relu sur la fenêtre : `WS_SYSMENU`
    /// absent = plein écran winit, réduit = jamais,
    /// éligibilité publiée par le cycle d'interface
    /// (faux en musique/mini verrouillé). Maximisé
    /// reste éligible, comme le restaurer natif.
    fn maximize_at(hwnd: isize, point: PointW) -> bool {
        if !CHROME_SNAP_ENABLED.load(Ordering::Relaxed) {
            return false;
        }
        let style = unsafe { get_style(hwnd) };
        if style & 0x0008_0000 == 0
            || unsafe { IsIconic(hwnd) } != 0
        {
            return false;
        }
        let mut rect = RectW::default();
        // Sûr : structure locale, pointeur valide
        // pendant l'appel.
        if unsafe { GetWindowRect(hwnd, &mut rect) } == 0 {
            return false;
        }
        let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
        let scale = dpi / 96.0;
        let bar_h = CHROME_ROW_H_PX.load(Ordering::Relaxed);
        let btn_w = CHROME_MAX_BTN_W_PX.load(Ordering::Relaxed);
        crate::window_chrome::maximize_hit(
            (point.x - rect.left) as f32,
            (point.y - rect.top) as f32,
            (rect.right - rect.left) as f32,
            if bar_h > 0 {
                bar_h as f32
            } else {
                crate::window_chrome::TITLEBAR_ROW_H * scale
            },
            if btn_w > 0 {
                btn_w as f32
            } else {
                crate::window_chrome::CAPTION_BTN_W * scale
            },
            true,
        )
    }

    /// Survol Snap Layouts relu au curseur réel, pour
    /// le cycle d'interface : aucun état figé si le
    /// pointeur sort sans `WM_NCMOUSELEAVE`.
    fn maximize_hover_now(hwnd: isize) -> bool {
        let mut point = PointW::default();
        // Sûr : structure locale, pointeur valide.
        (unsafe { GetCursorPos(&mut point) } != 0)
            && maximize_at(hwnd, point)
    }

    /// `WS_MAXIMIZEBOX` assuré quand Snap Layouts est
    /// éligible : sans lui Windows n'offre pas les
    /// dispositions et ignore `SC_MAXIMIZE`. Posé une
    /// fois (relu à chaque cycle, écrit seulement si
    /// absent), jamais retiré : l'éligibilité du
    /// hit-test reste la garde plein écran/musique.
    fn ensure_maximize_box(hwnd: isize) {
        const WS_MAXIMIZEBOX: u32 = 0x0001_0000;
        let style = unsafe { get_style(hwnd) };
        if style & WS_MAXIMIZEBOX != 0 {
            return;
        }
        let next = (style | WS_MAXIMIZEBOX) as isize;
        // Sûr : HWND principal vivant, style relu
        // juste avant, un seul bit ajouté.
        #[cfg(target_pointer_width = "64")]
        unsafe {
            SetWindowLongPtrW(hwnd, -16, next);
        }
        #[cfg(not(target_pointer_width = "64"))]
        unsafe {
            SetWindowLongW(hwnd, -16, next as i32);
        }
        // SWP_NOSIZE|NOMOVE|NOZORDER|NOACTIVATE|
        // FRAMECHANGED : recalcul du cadre seul.
        unsafe { SetWindowPos(hwnd, 0, 0, 0, 0, 0, 0x0037) };
    }

    /// Hit-test de la fenêtre sans bordure
    /// (`WM_NCHITTEST`, point écran dans `lParam`) :
    /// bouton agrandir d'abord (`HTMAXBUTTON`, Snap
    /// Layouts Windows 11), puis tirage des bords,
    /// modèle pur `window_chrome`, état réel relu sur
    /// la fenêtre, géométrie de ligne publiée par le
    /// cycle d'interface. `None` = laisser la
    /// procédure d'origine répondre (zone client,
    /// menus, épingle, réduire, croix).
    fn chrome_hit_test(hwnd: isize, lparam: isize) -> Option<isize> {
        // Coordonnées écran signées 16 bits chacune.
        let point = PointW {
            x: (lparam & 0xffff) as i16 as i32,
            y: ((lparam >> 16) & 0xffff) as i16 as i32,
        };
        if maximize_at(hwnd, point) {
            return Some(crate::window_chrome::Hit::MaxButton.code());
        }
        // WS_SIZEBOX : redimensionnable ; WS_SYSMENU
        // absent = plein écran winit (styles overlapped
        // retirés), aucun tirage dans les deux cas
        // contraires, comme le cadre natif.
        let style = unsafe { get_style(hwnd) };
        let resizable = style & 0x0004_0000 != 0;
        let fullscreen = style & 0x0008_0000 == 0;
        if !resizable || fullscreen {
            return None;
        }
        // Sûr : HWND principal vivant, lectures bornées.
        if unsafe { IsZoomed(hwnd) } != 0
            || unsafe { IsIconic(hwnd) } != 0
        {
            return None;
        }
        let mut rect = RectW::default();
        // Sûr : structure locale, pointeur valide
        // pendant l'appel.
        if unsafe { GetWindowRect(hwnd, &mut rect) } == 0 {
            return None;
        }
        let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
        let scale = dpi / 96.0;
        let bar_h = CHROME_BAR_H_PX.load(Ordering::Relaxed);
        let reserve = CHROME_RESERVE_PX.load(Ordering::Relaxed);
        let hit = crate::window_chrome::hit_test(
            (point.x - rect.left) as f32,
            (point.y - rect.top) as f32,
            (rect.right - rect.left) as f32,
            (rect.bottom - rect.top) as f32,
            crate::window_chrome::RESIZE_BORDER * scale,
            crate::window_chrome::RESIZE_BORDER_TOP * scale,
            if bar_h > 0 {
                bar_h as f32
            } else {
                crate::window_chrome::MENU_BAR_H * scale
            },
            if reserve > 0 {
                reserve as f32
            } else {
                crate::window_chrome::caption_reserve(false, 1.0)
                    * scale
            },
            true,
            false,
            false,
        );
        (hit != crate::window_chrome::Hit::Client)
            .then(|| hit.code())
    }
    static EXPLORER_RESTARTED: AtomicBool = AtomicBool::new(false);

    /// Sous-classe de la fenêtre principale : intercepte
    /// les clics de boutons d'aperçu (`WM_COMMAND` +
    /// `THBN_CLICKED`) et le redémarrage de
    /// l'Explorateur, laisse tout le reste à winit via
    /// `DefSubclassProc`, inchangé. Tourne sur le thread
    /// interface, comme la boucle Slint : aucun état
    /// d'interface touché ici, canal borné seulement.
    unsafe extern "system" fn subclass_proc(
        hwnd: isize,
        msg: u32,
        wparam: usize,
        lparam: isize,
    ) -> isize {
        // Fenêtre sans bordure : bouton agrandir
        // (Snap Layouts) et tirage des bords rendus
        // ici, tout le reste (menus, titre, épingle,
        // réduire, croix) reste client.
        if msg == 0x0084 {
            if let Some(code) = chrome_hit_test(hwnd, lparam) {
                return code;
            }
        }
        // Clics non-client du bouton agrandir : avalés
        // (Windows dessinerait son bouton classique),
        // commande système postée au relâchement dans
        // le bouton seulement si l'appui a commencé
        // ici — le second relâchement d'un double-clic
        // ne doit pas annuler le premier.
        const HTMAXBUTTON: usize = 9;
        match msg {
            // WM_NCMOUSEMOVE
            0x00a0 => {
                CHROME_MAX_HOVER
                    .store(wparam == HTMAXBUTTON, Ordering::Relaxed);
                if wparam == HTMAXBUTTON {
                    return 0;
                }
            }
            // WM_NCMOUSELEAVE / WM_CAPTURECHANGED
            0x02a2 | 0x0215 => {
                CHROME_MAX_HOVER.store(false, Ordering::Relaxed);
                CHROME_MAX_PRESSED.store(false, Ordering::Relaxed);
            }
            // WM_NCLBUTTONDOWN
            0x00a1 if wparam == HTMAXBUTTON => {
                CHROME_MAX_HOVER.store(true, Ordering::Relaxed);
                CHROME_MAX_PRESSED.store(true, Ordering::Relaxed);
                return 0;
            }
            // WM_NCLBUTTONDBLCLK : avalé sans armer le
            // relâchement suivant.
            0x00a3 if wparam == HTMAXBUTTON => {
                CHROME_MAX_PRESSED.store(false, Ordering::Relaxed);
                return 0;
            }
            // WM_NCLBUTTONUP
            0x00a2 if wparam == HTMAXBUTTON => {
                let pressed = CHROME_MAX_PRESSED
                    .swap(false, Ordering::Relaxed);
                CHROME_MAX_HOVER.store(true, Ordering::Relaxed);
                if pressed && maximize_hover_now(hwnd) {
                    // WM_SYSCOMMAND, SC_MAXIMIZE/SC_RESTORE
                    // selon l'état réel relu.
                    let command = if unsafe { IsZoomed(hwnd) } != 0 {
                        0xf120
                    } else {
                        0xf030
                    };
                    unsafe {
                        PostMessageW(hwnd, 0x0112, command, 0)
                    };
                }
                return 0;
            }
            _ => {}
        }
        if msg == WM_COMMAND {
            if let Some(button) = decode_command(wparam) {
                if let Ok(sender) = CLICK_SENDER.try_lock() {
                    if let Some(sender) = sender.as_ref() {
                        // File pleine : clic surnuméraire
                        // jeté, jamais de blocage du
                        // thread interface dans le Shell.
                        let _ = sender.try_send(button);
                    }
                }
                return 0;
            }
        }
        // Veille/verrouillage : niveau + rappel immédiat
        // (pause avant suspension), message ensuite
        // chaîné à winit comme les autres.
        crate::taskbar::note_system_message(msg, wparam);
        // PBT_POWERSETTINGCHANGE : état d'écran, lParam =
        // POWERBROADCAST_SETTING { GUID, DataLength,
        // Data }. Écran rallumé lève l'absence suspendu
        // (veille moderne), rien d'autre n'est lu.
        if msg == crate::taskbar::WM_POWERBROADCAST
            && wparam == 0x8013
            && lparam != 0
        {
            #[repr(C)]
            struct PowerSetting {
                guid: Guid,
                data_length: u32,
                data: u32,
            }
            // Sûr : lParam de Windows pour ce message,
            // structure documentée, lecture bornée par
            // DataLength avant de toucher Data.
            let setting = unsafe { &*(lparam as *const PowerSetting) };
            if setting.guid.data1 == 0x6FE6_9556
                && setting.guid.data2 == 0x704A
                && setting.guid.data3 == 0x47A0
                && setting.guid.data4
                    == [0x8F, 0x24, 0xC2, 0x8D, 0x93, 0x6F, 0xDA, 0x47]
                && setting.data_length >= 4
            {
                crate::taskbar::note_display_state(setting.data);
            }
        }
        let created = TASKBAR_CREATED_MSG.load(Ordering::Relaxed);
        if created != 0 && msg == created {
            EXPLORER_RESTARTED.store(true, Ordering::Relaxed);
        }
        // Sûr : paramètres reçus de Windows, transmis
        // tels quels à la procédure d'origine (winit).
        let original = ORIGINAL_WNDPROC.load(Ordering::Relaxed);
        if original != 0 {
            unsafe { CallWindowProcW(original, hwnd, msg, wparam, lparam) }
        } else {
            // Jamais avaler un message en silence :
            // procédure par défaut de Windows en repli.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
    }

    pub struct Inner {
        taskbar: *mut c_void,
        /// COM initialisé par nous (à équilibrer) ou
        /// déjà initialisé autrement par winit/SMTC
        /// (`RPC_E_CHANGED_MODE` : utilisable, pas à
        /// désinitialiser).
        co_owned: bool,
        co_tried: bool,
        hwnd: isize,
        subclassed: bool,
        buttons_added: bool,
        last_buttons: Option<([ButtonState; 3], u32, usize)>,
        last_progress: Option<Progress>,
        icons: HashMap<(Glyph, u32, usize), isize>,
        /// Prochain essai autorisé après un échec
        /// (Explorateur pas prêt, COM refusé) : pas
        /// d'appel Windows en rafale à chaque cycle.
        retry_at: Option<Instant>,
        progress_retry_at: Option<Instant>,
        failure_noted: bool,
        subclass_noted: bool,
        /// HWND pour lequel l'enregistrement WTS a été
        /// tenté (0 = aucun) : une tentative par fenêtre,
        /// désenregistrement au retrait de la sous-classe.
        wts_hwnd: isize,
        /// Poignée `RegisterPowerSettingNotification`
        /// (état d'écran, veille moderne) pour ce HWND,
        /// 0 = aucune ; désenregistrée au retrait.
        power_notify: isize,
    }

    impl Inner {
        pub fn new(sender: SyncSender<ThumbButton>) -> Inner {
            if let Ok(mut slot) = CLICK_SENDER.lock() {
                *slot = Some(sender);
            }
            Inner {
                taskbar: std::ptr::null_mut(),
                co_owned: false,
                co_tried: false,
                hwnd: 0,
                subclassed: false,
                buttons_added: false,
                last_buttons: None,
                last_progress: None,
                icons: HashMap::new(),
                retry_at: None,
                progress_retry_at: None,
                failure_noted: false,
                subclass_noted: false,
                wts_hwnd: 0,
                power_notify: 0,
            }
        }

        fn vtbl(&self) -> &TaskbarList3Vtbl {
            // Sûr : taskbar non nul vient de
            // CoCreateInstance(IID_ITaskbarList3), son
            // premier mot est la vtable de l'interface.
            unsafe { &**(self.taskbar as *const *const TaskbarList3Vtbl) }
        }

        /// Initialisation COM + objet TaskbarList +
        /// `HrInit`, paresseuse au premier HWND connu.
        /// Échec : nouvel essai borné (5 s), journal une
        /// fois, boutons simplement absents.
        fn ensure_taskbar(&mut self) -> bool {
            if !self.taskbar.is_null() {
                return true;
            }
            if let Some(at) = self.retry_at {
                if Instant::now() < at {
                    return false;
                }
            }
            if !self.co_tried {
                self.co_tried = true;
                // Sûr : thread interface, STA comme le
                // namespace Shell ; S_OK/S_FALSE à
                // équilibrer, RPC_E_CHANGED_MODE = déjà
                // initialisé (winit/SMTC), on continue
                // sans posséder l'initialisation.
                let hr = unsafe {
                    CoInitializeEx(
                        std::ptr::null_mut(),
                        COINIT_APARTMENTTHREADED
                            | COINIT_DISABLE_OLE1DDE,
                    )
                };
                if hr == RPC_E_CHANGED_MODE {
                    self.co_owned = false;
                } else if hr >= 0 {
                    self.co_owned = true;
                } else {
                    self.note_failure("COM refuse", hr);
                    self.retry_at =
                        Some(Instant::now() + Duration::from_secs(5));
                    self.co_tried = false;
                    return false;
                }
            }
            let mut taskbar: *mut c_void = std::ptr::null_mut();
            // Sûr : CLSID/IID documentés, sortie
            // initialisée à nul, COM initialisé ci-dessus
            // ou déjà par l'application.
            let hr = unsafe {
                CoCreateInstance(
                    &CLSID_TASKBAR_LIST,
                    std::ptr::null_mut(),
                    CLSCTX_INPROC_SERVER,
                    &IID_ITASKBAR_LIST3,
                    &mut taskbar,
                )
            };
            if hr < 0 || taskbar.is_null() {
                self.note_failure("ITaskbarList3 refuse", hr);
                self.retry_at =
                    Some(Instant::now() + Duration::from_secs(5));
                return false;
            }
            self.taskbar = taskbar;
            // Sûr : HrInit exigé avant tout autre appel
            // ITaskbarList (doc Microsoft).
            let hr = unsafe { (self.vtbl().hr_init)(self.taskbar) };
            if hr < 0 {
                self.note_failure("HrInit refuse", hr);
                self.release_taskbar();
                self.retry_at =
                    Some(Instant::now() + Duration::from_secs(5));
                return false;
            }
            true
        }

        fn note_failure(&mut self, what: &str, hr: HResult) {
            if !self.failure_noted {
                self.failure_noted = true;
                eprintln!(
                    "[pandia-neuf] boutons barre des taches indisponibles : {what} ({hr:#010x})"
                );
            }
        }

        fn release_taskbar(&mut self) {
            if !self.taskbar.is_null() {
                // Sûr : référence de CoCreateInstance,
                // libérée exactement une fois.
                unsafe { (self.vtbl().release)(self.taskbar) };
                self.taskbar = std::ptr::null_mut();
            }
            self.buttons_added = false;
            self.last_buttons = None;
            self.last_progress = None;
        }

        /// Pose la sous-classe et enregistre
        /// `TaskbarButtonCreated` pour ce HWND. Fenêtre
        /// recréée (HWND différent) : boutons et
        /// progression repartent de zéro sur la nouvelle.
        fn ensure_subclass(&mut self, hwnd: isize) {
            if self.hwnd == hwnd && self.subclassed {
                return;
            }
            if self.hwnd != 0 && self.hwnd != hwnd {
                if self.subclassed {
                    self.remove_subclass(self.hwnd);
                }
                self.buttons_added = false;
                self.last_buttons = None;
                self.last_progress = None;
            }
            self.hwnd = hwnd;
            if TASKBAR_CREATED_MSG.load(Ordering::Relaxed) == 0 {
                let name: Vec<u16> = "TaskbarButtonCreated"
                    .encode_utf16()
                    .chain([0])
                    .collect();
                // Sûr : chaîne UTF-16 terminée par NUL,
                // vivante pendant l'appel ; le numéro de
                // message est système et stable.
                let msg = unsafe { RegisterWindowMessageW(name.as_ptr()) };
                if msg != 0 {
                    TASKBAR_CREATED_MSG.store(msg, Ordering::Relaxed);
                }
            }
            // Sûr : notre procédure remplace celle de
            // winit, gardée et chaînée pour tout message
            // non consommé. Déjà posée (réessai) : ne pas
            // nous chaîner à nous-mêmes.
            let current = unsafe { get_wndproc(hwnd) };
            if current == subclass_proc as *const () as isize {
                self.subclassed = true;
                self.ensure_wts(hwnd);
                return;
            }
            // SetWindowLongPtrW rend 0 en échec comme
            // pour une ancienne valeur nulle : erreur
            // remise à zéro avant, relue après (doc
            // Microsoft), échec seulement si elle parle.
            unsafe { SetLastError(0) };
            let previous = unsafe { set_wndproc(hwnd, subclass_proc) };
            let error = unsafe { GetLastError() };
            if previous != 0 {
                ORIGINAL_WNDPROC.store(previous, Ordering::Relaxed);
            }
            self.subclassed = previous != 0 && error == 0;
            if self.subclassed {
                self.ensure_wts(hwnd);
            }
            if !self.subclassed && !self.subclass_noted {
                // Réessai à chaque cycle (fenêtre pas
                // encore prête), journal une seule fois.
                self.subclass_noted = true;
                eprintln!(
                    "[pandia-neuf] boutons barre des taches : sous-classe refusee, clics inertes"
                );
            }
        }

        /// Retire notre WndProc si elle est encore au
        /// sommet de la chaîne : restauration de
        /// l'originale. Si une autre sous-classe s'est
        /// posée après nous, la retirer casserait sa
        /// chaîne : on laisse la nôtre, canal vidé à la
        /// sortie, clics inertes, fenêtre en fermeture.
        /// Enregistre les notifications de session pour
        /// ce HWND, une tentative par fenêtre. Échec :
        /// journal une fois, verrouillage non détecté
        /// (la veille, elle, arrive sans enregistrement),
        /// rien d'autre ne casse.
        fn ensure_wts(&mut self, hwnd: isize) {
            if self.wts_hwnd == hwnd {
                return;
            }
            self.wts_hwnd = hwnd;
            // Sûr : HWND principal vivant, notre session.
            let ok = unsafe {
                WTSRegisterSessionNotification(
                    hwnd,
                    NOTIFY_FOR_THIS_SESSION,
                )
            };
            if ok == 0 {
                eprintln!(
                    "[pandia-neuf] notifications de session refusees, verrouillage non detecte"
                );
            }
            // État d'écran (veille moderne : réveil sans
            // PBT_APMRESUMESUSPEND), même HWND, même
            // tentative unique. GUID_CONSOLE_DISPLAY_STATE
            // (winnt.h) : 6FE69556-704A-47A0-8F24-
            // C28D936FDA47, DEVICE_NOTIFY_WINDOW_HANDLE=0.
            const DISPLAY_STATE: Guid = Guid {
                data1: 0x6FE6_9556,
                data2: 0x704A,
                data3: 0x47A0,
                data4: [0x8F, 0x24, 0xC2, 0x8D, 0x93, 0x6F, 0xDA, 0x47],
            };
            // Sûr : HWND principal vivant, GUID statique.
            self.power_notify = unsafe {
                RegisterPowerSettingNotification(hwnd, &DISPLAY_STATE, 0)
            };
            if self.power_notify == 0 {
                eprintln!(
                    "[pandia-neuf] etat d'ecran non suivi, reveil moderne possiblement sans reprise"
                );
            }
        }

        fn remove_subclass(&mut self, hwnd: isize) {
            if self.wts_hwnd == hwnd {
                self.wts_hwnd = 0;
                // Sûr : désenregistrement du HWND
                // enregistré par ensure_wts.
                unsafe { WTSUnRegisterSessionNotification(hwnd) };
            }
            if self.power_notify != 0 {
                let handle = self.power_notify;
                self.power_notify = 0;
                // Sûr : poignée rendue par
                // RegisterPowerSettingNotification.
                unsafe { UnregisterPowerSettingNotification(handle) };
            }
            // Sûr : lecture/écriture WndProc de notre
            // fenêtre principale, thread interface.
            unsafe {
                if get_wndproc(hwnd) == subclass_proc as *const () as isize {
                    let original =
                        ORIGINAL_WNDPROC.load(Ordering::Relaxed);
                    if original != 0 {
                        set_wndproc(hwnd, std::mem::transmute::<
                            isize,
                            WndProc,
                        >(original));
                    }
                }
            }
            self.subclassed = false;
        }

        /// HICON du glyphe dans la couleur demandée,
        /// créée une fois puis gardée jusqu'à la sortie
        /// (l'Explorateur peut la relire à chaque
        /// aperçu). Échec de création = 0, bouton sans
        /// icône plutôt que crash.
        fn icon(&mut self, glyph: Glyph, rgb: u32, size: usize) -> isize {
            if let Some(icon) = self.icons.get(&(glyph, rgb, size)) {
                return *icon;
            }
            let icon = create_glyph_icon(glyph, rgb, size);
            if icon != 0 {
                self.icons.insert((glyph, rgb, size), icon);
            }
            icon
        }

        fn publish_buttons(
            &mut self,
            states: [ButtonState; 3],
            glyph_rgb: u32,
            glyph_size: usize,
        ) -> bool {
            let mut raw: [ThumbButtonW; 3] = std::array::from_fn(|i| {
                let state = states[i];
                let mut tip = [0u16; 260];
                for (slot, unit) in
                    tip.iter_mut().zip(state.tooltip.encode_utf16())
                {
                    *slot = unit;
                }
                ThumbButtonW {
                    mask: THB_ICON | THB_TOOLTIP | THB_FLAGS,
                    id: state.button.id(),
                    bitmap: 0,
                    icon: 0,
                    tip,
                    flags: if state.enabled {
                        THBF_ENABLED
                    } else {
                        THBF_DISABLED
                    },
                }
            });
            for (slot, state) in raw.iter_mut().zip(states.iter()) {
                slot.icon = self.icon(state.glyph, glyph_rgb, glyph_size);
            }
            // Sûr : tableau de 3 THUMBBUTTON repr(C)
            // conforme à shobjidl_core.h, vivant pendant
            // l'appel, HWND de la fenêtre principale.
            let hr = unsafe {
                if self.buttons_added {
                    (self.vtbl().thumb_bar_update_buttons)(
                        self.taskbar,
                        self.hwnd,
                        3,
                        raw.as_ptr(),
                    )
                } else {
                    (self.vtbl().thumb_bar_add_buttons)(
                        self.taskbar,
                        self.hwnd,
                        3,
                        raw.as_ptr(),
                    )
                }
            };
            if hr < 0 {
                // Explorateur pas encore prêt (bouton de
                // barre des tâches pas créé) ou redémarré
                // sans message vu : ré-ajout au prochain
                // essai borné, jamais de rafale.
                self.buttons_added = false;
                self.last_buttons = None;
                self.retry_at =
                    Some(Instant::now() + Duration::from_millis(500));
                return false;
            }
            self.buttons_added = true;
            self.last_buttons = Some((states, glyph_rgb, glyph_size));
            true
        }

        fn publish_progress(&mut self, next: Progress) {
            if self.last_progress == Some(next) {
                return;
            }
            if let Some(at) = self.progress_retry_at {
                if Instant::now() < at {
                    return;
                }
            }
            let state_changed = match (self.last_progress, next) {
                (Some(Progress::Normal(_)), Progress::Normal(_)) => false,
                (Some(Progress::Paused(_)), Progress::Paused(_)) => false,
                _ => true,
            };
            let (flag, value) = match next {
                Progress::Hidden => (TBPF_NOPROGRESS, None),
                Progress::Normal(v) => (TBPF_NORMAL, Some(v)),
                Progress::Paused(v) => (TBPF_PAUSED, Some(v)),
            };
            // Sûr : HWND principal, état documenté ;
            // l'état part avant la valeur (doc
            // Microsoft : SetProgressState puis
            // SetProgressValue).
            let mut ok = true;
            if state_changed {
                let hr = unsafe {
                    (self.vtbl().set_progress_state)(
                        self.taskbar,
                        self.hwnd,
                        flag,
                    )
                };
                ok = hr >= 0;
            }
            if ok {
                if let Some(value) = value {
                    let hr = unsafe {
                        (self.vtbl().set_progress_value)(
                            self.taskbar,
                            self.hwnd,
                            value,
                            PROGRESS_TOTAL,
                        )
                    };
                    ok = hr >= 0;
                }
            }
            if ok {
                self.last_progress = Some(next);
                self.progress_retry_at = None;
            } else {
                // Échec transitoire : nouvel essai borné
                // (500 ms), jamais en rafale à chaque cycle.
                self.last_progress = None;
                self.progress_retry_at =
                    Some(Instant::now() + Duration::from_millis(500));
            }
        }

        pub fn sync_window_chrome(
            &mut self,
            hwnd: isize,
            bar_h_px: i32,
            row_h_px: i32,
            caption_reserve_px: i32,
            max_btn_w_px: i32,
            snap_enabled: bool,
        ) -> (bool, bool) {
            if hwnd == 0 {
                return (false, false);
            }
            CHROME_BAR_H_PX.store(bar_h_px, Ordering::Relaxed);
            CHROME_ROW_H_PX.store(row_h_px, Ordering::Relaxed);
            CHROME_RESERVE_PX
                .store(caption_reserve_px, Ordering::Relaxed);
            CHROME_MAX_BTN_W_PX
                .store(max_btn_w_px, Ordering::Relaxed);
            CHROME_SNAP_ENABLED
                .store(snap_enabled, Ordering::Relaxed);
            self.ensure_subclass(hwnd);
            if snap_enabled {
                ensure_maximize_box(hwnd);
            }
            // Survol relu au curseur réel, pressé seulement
            // bouton gauche encore tenu : aucun état figé
            // après sortie du bouton ou relâchement hors
            // fenêtre.
            let hover = maximize_hover_now(hwnd);
            CHROME_MAX_HOVER.store(hover, Ordering::Relaxed);
            // VK_LBUTTON : bit de poids fort = tenu.
            let held = unsafe { GetAsyncKeyState(0x01) } < 0;
            if !held {
                CHROME_MAX_PRESSED.store(false, Ordering::Relaxed);
            }
            let pressed =
                held && CHROME_MAX_PRESSED.load(Ordering::Relaxed);
            // Coins arrondis DWM une fois par fenêtre :
            // sans bordure native, Windows 11 ne les
            // donne pas tout seul à une fenêtre winit.
            if CHROME_CORNERS_HWND.load(Ordering::Relaxed) != hwnd {
                CHROME_CORNERS_HWND.store(hwnd, Ordering::Relaxed);
                // DWMWA_WINDOW_CORNER_PREFERENCE (33) =
                // DWMWCP_ROUND (2). Sûr : valeur locale
                // vivante pendant l'appel, échec ignoré.
                let preference: u32 = 2;
                unsafe {
                    DwmSetWindowAttribute(
                        hwnd,
                        33,
                        &preference as *const u32 as *const c_void,
                        4,
                    )
                };
            }
            (hover, pressed)
        }

        pub fn sync(&mut self, hwnd: isize, snapshot: &Snapshot) -> bool {
            if hwnd == 0 {
                return false;
            }
            self.ensure_subclass(hwnd);
            if EXPLORER_RESTARTED.swap(false, Ordering::Relaxed) {
                // L'Explorateur a perdu boutons et
                // progression : tout republier.
                self.buttons_added = false;
                self.last_buttons = None;
                self.last_progress = None;
                self.retry_at = None;
            }
            if !self.ensure_taskbar() {
                return false;
            }
            // Boutons et progression sont indépendants
            // côté Windows : un échec d'ajout des
            // boutons (Explorateur pas prêt) ne doit pas
            // priver l'icône de sa progression, et
            // inversement.
            let buttons_due = self
                .retry_at
                .map(|at| Instant::now() >= at)
                .unwrap_or(true);
            let states = buttons(snapshot);
            // DPI de la fenêtre relu à chaque cycle
            // (appel user32 bon marché) : un déplacement
            // vers un écran 150/200 % redessine les
            // glyphes à la bonne taille, publication sur
            // changement seulement.
            // Sûr : HWND principal vivant ce cycle.
            let glyph_size =
                glyph_size_for_dpi(unsafe { GetDpiForWindow(hwnd) });
            if buttons_due
                && self.last_buttons
                    != Some((states, snapshot.glyph_rgb, glyph_size))
            {
                self.publish_buttons(
                    states, snapshot.glyph_rgb, glyph_size);
            }
            self.publish_progress(progress(snapshot));
            self.buttons_added
        }

        pub fn shutdown(&mut self) {
            if !self.taskbar.is_null() && self.hwnd != 0 {
                // Progression éteinte avant libération :
                // l'icône ne garde pas une barre figée.
                // Sûr : mêmes gardes que publish_progress.
                unsafe {
                    (self.vtbl().set_progress_state)(
                        self.taskbar,
                        self.hwnd,
                        TBPF_NOPROGRESS,
                    )
                };
            }
            if self.subclassed && self.hwnd != 0 {
                // Fenêtre déjà détruite : lecture rend 0,
                // aucun retrait, sans conséquence.
                self.remove_subclass(self.hwnd);
            }
            if let Ok(mut slot) = CLICK_SENDER.lock() {
                *slot = None;
            }
            self.release_taskbar();
            for (_, icon) in self.icons.drain() {
                // Sûr : HICON créée par nous, libérée
                // une fois, boutons déjà partis avec
                // l'objet TaskbarList.
                unsafe { DestroyIcon(icon) };
            }
            if self.co_owned {
                self.co_owned = false;
                self.co_tried = false;
                // Sûr : équilibre notre CoInitializeEx
                // réussi, après libération de l'objet.
                unsafe { CoUninitialize() };
            }
            self.hwnd = 0;
        }
    }

    impl Drop for Inner {
        fn drop(&mut self) {
            self.shutdown();
        }
    }

    /// HICON 32×32 du glyphe : DIB 32 bits BGRA
    /// alpha (haut en bas), masque monochrome vide
    /// (l'alpha porte la forme), `CreateIconIndirect`.
    /// Les bitmaps sont libérés après création, l'icône
    /// garde sa copie (doc Microsoft).
    fn create_glyph_icon(glyph: Glyph, rgb: u32, size: usize) -> isize {
        let pixels = glyph_bgra_size(glyph, rgb, size);
        let info = BitmapInfo {
            header: BitmapInfoHeader {
                size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                width: size as i32,
                // Hauteur négative : DIB haut en bas,
                // même ordre que glyph_bgra.
                height: -(size as i32),
                planes: 1,
                bit_count: 32,
                compression: 0, // BI_RGB
                size_image: 0,
                x_pels_per_meter: 0,
                y_pels_per_meter: 0,
                clr_used: 0,
                clr_important: 0,
            },
            colors: [0],
        };
        // Sûr : DC écran emprunté puis rendu, DIB créé
        // avec notre en-tête, bits copiés dans la
        // mémoire du DIB avant tout usage.
        unsafe {
            let dc = GetDC(0);
            if dc == 0 {
                return 0;
            }
            let mut bits: *mut c_void = std::ptr::null_mut();
            let color = CreateDIBSection(
                dc,
                &info,
                0, // DIB_RGB_COLORS
                &mut bits,
                0,
                0,
            );
            ReleaseDC(0, dc);
            if color == 0 || bits.is_null() {
                if color != 0 {
                    DeleteObject(color);
                }
                return 0;
            }
            std::ptr::copy_nonoverlapping(
                pixels.as_ptr(),
                bits as *mut u8,
                pixels.len(),
            );
            // Masque monochrome explicitement à zéro
            // (opaque, l'alpha du DIB porte la forme) :
            // CreateBitmap sans bits laisserait un
            // masque non initialisé, artefacts possibles
            // selon le rendu. Lignes alignées 16 bits.
            let mask_stride = ((size + 15) / 16) * 2;
            let mask_bits = vec![0u8; mask_stride * size];
            let mask = CreateBitmap(
                size as i32,
                size as i32,
                1,
                1,
                mask_bits.as_ptr() as *const c_void,
            );
            if mask == 0 {
                DeleteObject(color);
                return 0;
            }
            let mut icon_info = IconInfo {
                is_icon: 1,
                hot_x: 0,
                hot_y: 0,
                mask_bitmap: mask,
                color_bitmap: color,
            };
            let icon = CreateIconIndirect(&mut icon_info);
            DeleteObject(mask);
            DeleteObject(color);
            icon
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot() -> Snapshot {
        Snapshot {
            has_media: true,
            paused: false,
            can_previous: true,
            can_next: true,
            position_s: 30.0,
            duration_s: 120.0,
            lang_en: false,
            glyph_rgb: crate::theme::ACCENT,
        }
    }

    #[test]
    fn boutons_sans_media_grises_et_progression_cachee() {
        let mut snap = snapshot();
        snap.has_media = false;
        snap.paused = true;
        let states = buttons(&snap);
        assert!(states.iter().all(|s| !s.enabled));
        assert_eq!(states[1].glyph, Glyph::Play);
        assert_eq!(states[1].tooltip, "Lecture");
        assert_eq!(progress(&snap), Progress::Hidden);
    }

    #[test]
    fn boutons_lecture_pause_et_bornes_playlist() {
        // En lecture : glyphe pause, infobulle Pause.
        let states = buttons(&snapshot());
        assert_eq!(states[1].glyph, Glyph::Pause);
        assert_eq!(states[1].tooltip, "Pause");
        assert!(states.iter().all(|s| s.enabled));
        // En pause au début de liste : lecture au
        // centre, précédent grisé, suivant actif.
        let mut snap = snapshot();
        snap.paused = true;
        snap.can_previous = false;
        let states = buttons(&snap);
        assert_eq!(states[1].glyph, Glyph::Play);
        assert_eq!(states[1].tooltip, "Lecture");
        assert!(!states[0].enabled);
        assert!(states[2].enabled);
        // Anglais : mêmes états, infobulles traduites.
        snap.lang_en = true;
        snap.paused = false;
        let states = buttons(&snap);
        assert_eq!(states[0].tooltip, "Previous");
        assert_eq!(states[1].tooltip, "Pause");
        assert_eq!(states[2].tooltip, "Next");
        snap.paused = true;
        assert_eq!(buttons(&snap)[1].tooltip, "Play");
    }

    #[test]
    fn can_step_saute_absents_et_boucle() {
        let step = |missing: &[bool], current, forward, wrap| {
            can_step(missing.len(), current, forward, wrap, |i| missing[i])
        };
        // Suivant : absent sauté, lisible après.
        assert!(step(&[false, true, false], Some(0), true, false));
        // Fin de liste sans boucle : rien après.
        assert!(!step(&[false, false], Some(1), true, false));
        // Que des absents après : grisé.
        assert!(!step(&[false, true, true], Some(0), true, false));
        // Boucle playlist : rebouclage, et seul lisible
        // = relecture donc actif.
        assert!(step(&[false, false], Some(1), true, true));
        assert!(step(&[false], Some(0), true, true));
        assert!(!step(&[false], Some(0), true, false));
        // Précédent symétrique, début de liste grisé.
        assert!(!step(&[false, false], Some(0), false, false));
        assert!(step(&[true, false, false], Some(2), false, false));
        assert!(!step(&[true, false], Some(1), false, false));
        // Sans courant : début en suivant, fin en
        // précédent, comme l'action existante.
        assert!(step(&[true, false], None, true, false));
        assert!(step(&[false, true], None, false, false));
        assert!(!step(&[], None, true, true));
        assert!(!step(&[true, true], None, true, true));
        // Équivalence exhaustive avec l'ordre pur de
        // l'action existante, petites listes toutes
        // combinaisons d'absents/courant/direction/boucle.
        for len in 0..=4usize {
            for mask in 0..(1usize << len) {
                let missing: Vec<bool> =
                    (0..len).map(|i| mask & (1 << i) != 0).collect();
                for current in [None, Some(0), Some(1), Some(3), Some(9)] {
                    for forward in [true, false] {
                        for wrap in [true, false] {
                            let attendu =
                                crate::playlist_ops::step_order(
                                    len, current, forward, wrap)
                                .into_iter()
                                .any(|i| !missing[i]);
                            assert_eq!(
                                step(&missing, current, forward, wrap),
                                attendu,
                                "len={len} mask={mask} cur={current:?}                                  fwd={forward} wrap={wrap}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn progression_milliemes_pause_et_inconnue() {
        assert_eq!(progress(&snapshot()), Progress::Normal(250));
        let mut snap = snapshot();
        snap.paused = true;
        assert_eq!(progress(&snap), Progress::Paused(250));
        // Bornes : début, fin, au-delà borné.
        snap.paused = false;
        snap.position_s = 0.0;
        assert_eq!(progress(&snap), Progress::Normal(0));
        snap.position_s = 999.0;
        assert_eq!(progress(&snap), Progress::Normal(1000));
        snap.position_s = -5.0;
        assert_eq!(progress(&snap), Progress::Normal(0));
        // Durée inconnue (flux) ou valeurs non finies :
        // rien d'inventé.
        snap.position_s = 30.0;
        snap.duration_s = 0.0;
        assert_eq!(progress(&snap), Progress::Hidden);
        snap.duration_s = f64::INFINITY;
        assert_eq!(progress(&snap), Progress::Hidden);
        snap.duration_s = 120.0;
        snap.position_s = f64::NAN;
        assert_eq!(progress(&snap), Progress::Hidden);
    }

    #[test]
    fn decodage_clic_wm_command() {
        let wparam = |id: u32, high: u32| ((high as usize) << 16) | id as usize;
        assert_eq!(
            decode_command(wparam(0x1001, THBN_CLICKED)),
            Some(ThumbButton::Previous)
        );
        assert_eq!(
            decode_command(wparam(0x1002, THBN_CLICKED)),
            Some(ThumbButton::PlayPause)
        );
        assert_eq!(
            decode_command(wparam(0x1003, THBN_CLICKED)),
            Some(ThumbButton::Next)
        );
        // Autre notification ou id inconnu : inerte.
        assert_eq!(decode_command(wparam(0x1002, 0)), None);
        assert_eq!(decode_command(wparam(0x1002, 1)), None);
        assert_eq!(decode_command(wparam(0x9999, THBN_CLICKED)), None);
        // Actions existantes redispatchées, aucune neuve.
        assert_eq!(
            ThumbButton::PlayPause.media_key().menu_id(),
            "lecture.pause"
        );
        assert_eq!(
            ThumbButton::Next.media_key().menu_id(),
            "lecture.fichier_suivant"
        );
        assert_eq!(
            ThumbButton::Previous.media_key().menu_id(),
            "lecture.fichier_precedent"
        );
    }

    #[test]
    fn backdrop_secondaire_mica_sauf_contraste_eleve() {
        assert_eq!(secondary_backdrop_value(false), 2);
        assert_eq!(secondary_backdrop_value(true), 1);
        apply_secondary_backdrop(0, false);
    }

    #[test]
    fn glyphes_dessines_accent_monochrome() {
        for glyph in [Glyph::Previous, Glyph::Play, Glyph::Pause, Glyph::Next] {
            let pixels = glyph_bgra(glyph, crate::theme::ACCENT);
            assert_eq!(pixels.len(), GLYPH_SIZE * GLYPH_SIZE * 4);
            let opaque: Vec<&[u8]> = pixels
                .chunks_exact(4)
                .filter(|p| p[3] == 255)
                .collect();
            // Forme pleine réelle, ni vide ni pavé.
            assert!(opaque.len() > 80, "{glyph:?} trop vide");
            assert!(opaque.len() < 700, "{glyph:?} trop plein");
            // BGRA de l’accent monochrome #f2f2f2 exact.
            assert!(opaque
                .iter()
                .all(|p| p[0] == 0xf2 && p[1] == 0xf2 && p[2] == 0xf2));
            // Coins transparents : pas de fond carré.
            assert_eq!(pixels[3], 0);
            assert_eq!(pixels[pixels.len() - 1], 0);
        }
        // Précédent et suivant sont miroirs l'un de
        // l'autre, lecture et pause diffèrent.
        let prev = glyph_bgra(Glyph::Previous, crate::theme::ACCENT);
        let next = glyph_bgra(Glyph::Next, crate::theme::ACCENT);
        for y in 0..GLYPH_SIZE {
            for x in 0..GLYPH_SIZE {
                let a = prev[(y * GLYPH_SIZE + x) * 4 + 3];
                let b = next[(y * GLYPH_SIZE + (GLYPH_SIZE - 1 - x)) * 4 + 3];
                assert_eq!(a, b, "miroir cassé en {x},{y}");
            }
        }
        assert_ne!(
            glyph_bgra(Glyph::Play, crate::theme::ACCENT),
            glyph_bgra(Glyph::Pause, crate::theme::ACCENT)
        );
    }

    #[test]
    fn glyphes_tailles_dpi() {
        assert_eq!(glyph_size_for_dpi(0), 32);
        assert_eq!(glyph_size_for_dpi(96), 32);
        assert_eq!(glyph_size_for_dpi(144), 48);
        assert_eq!(glyph_size_for_dpi(192), 64);
        assert_eq!(glyph_size_for_dpi(480), 64);
        for size in [32usize, 48, 64] {
            let pixels =
                glyph_bgra_size(Glyph::Play, crate::theme::ACCENT, size);
            assert_eq!(pixels.len(), size * size * 4);
            assert!(pixels.chunks_exact(4).any(|p| p[3] == 255));
            assert_eq!(pixels[3], 0, "coin transparent à {size}");
        }
    }

    #[test]
    fn controleur_inerte_sans_panique() {
        let (tx, _rx) = std::sync::mpsc::sync_channel(16);
        let mut taskbar = Taskbar::new(tx);
        // Sans fenêtre : inerte, pas d'activité
        // prétendue. Hors Windows toujours inerte.
        assert!(!taskbar.sync(0, &snapshot()));
        #[cfg(not(windows))]
        assert!(!taskbar.sync(1234, &snapshot()));
        taskbar.shutdown();
        taskbar.shutdown();
    }

    #[test]
    fn garde_source_branchement_interface() {
        // L'interface doit synchroniser la barre des
        // tâches avec l'état réel, redispatcher les
        // clics via la décision pure des touches média
        // et arrêter le contrôleur à la sortie. Aucun
        // id d'action inventé.
        let main = include_str!("main.rs").replace("\r\n", "\n");
        for requis in [
            "pandia_neuf::taskbar::Taskbar::new(",
            "pandia_neuf::taskbar::can_step(",
            "pandia_neuf::taskbar::Snapshot {",
            "taskbar.borrow_mut().shutdown();",
        ] {
            assert!(main.contains(requis), "branchement absent : {requis}");
        }
    }
    #[test]
    fn decodage_messages_veille_verrouillage() {
        use SystemAwayKind::*;
        assert_eq!(decode_system_message(WM_POWERBROADCAST, 0x4), Some((Suspended, true)));
        assert_eq!(decode_system_message(WM_POWERBROADCAST, 0x7), Some((Suspended, false)));
        // Réveil automatique sans utilisateur : pas de reprise.
        assert_eq!(decode_system_message(WM_POWERBROADCAST, 0x12), None);
        assert_eq!(decode_system_message(WM_WTSSESSION_CHANGE, 0x7), Some((Locked, true)));
        assert_eq!(decode_system_message(WM_WTSSESSION_CHANGE, 0x8), Some((Locked, false)));
        assert_eq!(decode_system_message(WM_WTSSESSION_CHANGE, 0x2), Some((Disconnected, true)));
        assert_eq!(decode_system_message(WM_WTSSESSION_CHANGE, 0x1), Some((Disconnected, false)));
        assert_eq!(decode_system_message(WM_WTSSESSION_CHANGE, 0x5), None);
        assert_eq!(decode_system_message(0x0111, 0x4), None);
    }

    #[test]
    fn niveau_absence_causes_separees_et_rappel() {
        // État global du processus : remettre à zéro
        // avant et après, aucun autre test ne le touche.
        for (msg, w) in [(WM_POWERBROADCAST, 0x7), (WM_WTSSESSION_CHANGE, 0x8),
                         (WM_WTSSESSION_CHANGE, 0x1)] {
            note_system_message(msg, w);
        }
        assert!(!system_away());
        let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let seen2 = seen.clone();
        set_system_away_handler(Some(Box::new(move |away| {
            seen2.borrow_mut().push(away);
        })));
        assert!(note_system_message(WM_WTSSESSION_CHANGE, 0x7));
        assert!(system_away());
        // Veille pendant verrouillage, réveil seul : toujours absent.
        assert!(note_system_message(WM_POWERBROADCAST, 0x4));
        assert!(note_system_message(WM_POWERBROADCAST, 0x7));
        assert!(system_away());
        assert!(note_system_message(WM_WTSSESSION_CHANGE, 0x8));
        assert!(!system_away());
        assert_eq!(*seen.borrow(), [true, true, true, false]);
        set_system_away_handler(None);
    }
    #[test]
    fn ecran_rallume_leve_suspendu_pas_verrouille() {
        for (msg, w) in [(WM_POWERBROADCAST, 0x7), (WM_WTSSESSION_CHANGE, 0x8),
                         (WM_WTSSESSION_CHANGE, 0x1)] {
            note_system_message(msg, w);
        }
        assert!(note_system_message(WM_POWERBROADCAST, 0x4));
        assert!(system_away());
        // Écran éteint/atténué : rien ne bouge.
        assert!(!note_display_state(0));
        assert!(!note_display_state(2));
        assert!(system_away());
        // Écran rallumé sans RESUMESUSPEND (veille moderne).
        assert!(note_display_state(1));
        assert!(!system_away());
        // Verrouillé + suspendu : l'écran ne déverrouille pas.
        assert!(note_system_message(WM_WTSSESSION_CHANGE, 0x7));
        assert!(note_system_message(WM_POWERBROADCAST, 0x4));
        assert!(note_display_state(1));
        assert!(system_away());
        assert!(note_system_message(WM_WTSSESSION_CHANGE, 0x8));
        assert!(!system_away());
    }
}
