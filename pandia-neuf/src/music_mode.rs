//! Mode musique façon IINA (Vidéo > Mode musique) et ses
//! interactions mini/PiP : fenêtre carrée proportionnelle, pochette ou
//! panda au centre, titre/artiste des métadonnées, barre
//! compacte côté interface, retour exact à la taille et à la
//! position d'avant.
//!
//! Ce module est pur : il ne connaît ni Slint, ni winit, ni
//! libmpv. `main.rs` lui donne le rectangle courant de la
//! fenêtre (position extérieure + taille intérieure, en
//! pixels logiques), la zone de travail de l'écran courant
//! et les états plein écran/maximisé/réduit, puis applique
//! l'action fenêtre rendue. Toutes les décisions délicates
//! vivent ici et sont testées sans fenêtre :
//!
//! - entrée manuelle depuis un film : la géométrie exacte
//!   (position, taille, maximisé) est mémorisée et restaurée
//!   telle quelle à la sortie, jamais une taille par défaut ;
//! - entrée automatique sur un fichier audio (MP3…) : même
//!   carré, mais si le morceau suivant est un film, on
//!   revient à la fenêtre film d'avant quand il y en avait
//!   une, sinon à une fenêtre film par défaut — jamais au
//!   petit format d'accueil pour regarder un film ;
//! - sortie manuelle pendant un MP3 : retour exact, et les
//!   morceaux audio suivants restent en grande fenêtre
//!   (choix de l'utilisateur respecté) jusqu'au prochain
//!   film ou à une réactivation manuelle ;
//! - mini/PiP pendant la musique : la musique est suspendue
//!   en mini 300×200 au même endroit, la sortie du mini
//!   revient au carré exact ; mini pendant un film puis
//!   mode musique : le retour vise la fenêtre d'avant le
//!   mini, pas le mini ;
//! - plein écran/maximisé à l'entrée : on sort d'abord de
//!   cet état, on capture la géométrie restaurée par le
//!   système, puis seulement on rétrécit en carré — la
//!   géométrie plein écran n'est jamais mémorisée comme
//!   « fenêtre d'avant ». Annuler pendant l'attente laisse
//!   simplement la fenêtre restaurée, sans saut ;
//! - playlist dépliée sous le carré (cahier §8) : hauteur
//!   préférée 300 par défaut, tirée par le bord bas entre
//!   200 et la zone de travail, ancrage bas conservé,
//!   masquage automatique sous 200 au relâchement sans
//!   perdre la préférence, Échap annule le geste, double-
//!   clic retour 300, mini puis retour garde la hauteur ;
//! - fenêtre animée façon IINA : entrée musique, dépliage/
//!   repli playlist, mini et retour glissent en 240 ms
//!   ease-in-out (durée du glissement sidebar relevée au
//!   cahier, courbe d'adaptation Windows nommée, la durée
//!   système macOS du cadre n'étant pas écrite) ; le
//!   glisser du bord, le recadrage externe et l'accueil
//!   restent instantanés, réglage Animations coupé aussi ;
//!   déplacée à la main pendant le trajet, la fenêtre suit
//!   la main (arrivée décalée du même delta, taille exacte
//!   de la présentation gardée) au lieu d'être ramenée ;
//! - fermeture/arrêt/erreur : retour accueil, tout état
//!   musique/mini oublié sauf la hauteur préférée (un
//!   réglage), premier plan rendu au réglage utilisateur.
//!
//! La géométrie carrée et les spécifications (premier plan,
//! redimensionnable, minimums) viennent de
//! [`crate::install::music_geometry`] et
//! [`crate::install::mode_spec`], déjà testées : ce module
//! les orchestre, il ne les redéfinit pas.

use crate::install::{mode_spec, music_geometry, music_size, Rect as WorkRect, WindowMode};
use crate::menus::{clean_menu_label, file_menu_label};

/// Plancher du carré musique, aligné sur
/// [`crate::install::MINI_W`] (300 pt façon IINA). Le côté
/// réel est proportionnel à l'écran ([`music_size`],
/// 422 sur 1920) et porté par l'état, source unique.
pub const MUSIC_SIZE: f32 = crate::install::MINI_W;
/// Hauteur du mini sans rapport vidéo connu (audio,
/// musique suspendue) : 300×200. Avec une vidéo, la
/// hauteur suit son rapport ([`mini_height`]), façon
/// mini IINA — plus de bandes imposées par un 200 fixe
/// sur un film 16/9 (169) ou 4/3 (225).
pub const MINI_H: f32 = 200.0;
/// Bornes de la hauteur mini selon le rapport : plancher
/// 135 (minimum PiP d'`install::mode_spec`, un panoramique
/// extrême garde la place des contrôles au survol),
/// plafond 450 (un portrait 9/16 ferait 533, trop haut
/// pour un mini flottant ; la vidéo y est contenue).
pub const MINI_MIN_H: f32 = 135.0;
pub const MINI_MAX_H: f32 = 450.0;

/// Hauteur du mini 300 de large pour un rapport vidéo
/// largeur/hauteur : 300/aspect arrondi, borné
/// [`MINI_MIN_H`], [`MINI_MAX_H`]. Rapport absent ou
/// aberrant (audio, taille pas encore connue) = repli
/// honnête [`MINI_H`], jamais une hauteur devinée.
pub fn mini_height(aspect: Option<f32>) -> f32 {
    mini_height_for(MUSIC_SIZE, aspect)
}

/// Hauteur mini pour une largeur donnée : suspension
/// musique à la largeur du carré (aucun saut latéral),
/// mini film à 300. Sans rapport connu, hauteur
/// proportionnelle au plancher 300×200.
pub fn mini_height_for(width: f32, aspect: Option<f32>) -> f32 {
    let width = if width.is_finite() && width > 0.0 { width } else { MUSIC_SIZE };
    let scale = width / MUSIC_SIZE;
    match aspect {
        Some(a) if a.is_finite() && a > 0.0 => {
            (width / a).round().clamp(MINI_MIN_H * scale, MINI_MAX_H * scale)
        }
        _ => (MINI_H * scale).round().max(1.0),
    }
}
/// Hauteur par défaut de la playlist dépliée sous la zone
/// basse musique (cahier §8 : bascule playlist, hauteur
/// par défaut 300). La fenêtre passe du carré au carré + liste,
/// pochette et zone basse gardent le carré du haut, la
/// liste prend le bas — plus de sidebar par-dessus le
/// carré. La hauteur se tire ensuite par le bord bas
/// (prise façon IINA), persistée dans le réglage
/// `interface.music_playlist_height`.
pub const MUSIC_PLAYLIST_H: f32 = 300.0;
/// Seuil de masquage automatique (cahier §8) : une
/// playlist tirée sous 200 se replie au carré au
/// relâchement, la hauteur préférée (≥ 200) est gardée
/// pour la réouverture. C'est aussi le minimum utile
/// d'une hauteur préférée ou réglée.
pub const MUSIC_PLAYLIST_MIN_H: f32 = 200.0;
/// Plafond absolu d'une hauteur préférée : le vrai plafond
/// d'affichage reste la zone de travail (carré +
/// playlist ≤ hauteur utile), ce plafond-ci borne seulement
/// la valeur persistée, comme la sidebar 300–500.
pub const MUSIC_PLAYLIST_MAX_H: f32 = 2000.0;
/// Plancher de l'aperçu pendant le glisser : la liste suit
/// le pointeur sous le seuil de masquage (signal visuel
/// côté interface) sans descendre à une hauteur où onglets,
/// barre du bas et pied se recouvriraient. Au relâchement,
/// sous 200 = repli, jamais une hauteur persistée < 200.
pub const MUSIC_PLAYLIST_PREVIEW_MIN_H: f32 = 160.0;
/// Durée du glissement de fenêtre musique/mini : 240 ms,
/// la durée relevée au cahier pour le glissement sidebar
/// IINA (la durée système macOS du cadre de fenêtre n'est
/// pas écrite, adaptation Windows nommée, pas une valeur
/// IINA inventée). Même durée que le glissement interne
/// de la liste dépliée : fenêtre et liste bougent ensemble.
pub const WINDOW_ANIM_MS: u64 = 240;

/// Rectangle intermédiaire du glissement de fenêtre à
/// `elapsed_ms` : interpolation ease-in-out (smoothstep,
/// départ et arrivée doux) de la position et de la taille,
/// départ exact à 0, arrivée exacte à [`WINDOW_ANIM_MS`]
/// et au-delà, jamais de dépassement. Entrées non finies
/// assainies comme les autres géométries du module.
pub fn animated_rect(from: WindowRect, to: WindowRect, elapsed_ms: u64) -> WindowRect {
    if elapsed_ms == 0 {
        return from.sanitized();
    }
    if elapsed_ms >= WINDOW_ANIM_MS {
        return to.sanitized();
    }
    let from = from.sanitized();
    let to = to.sanitized();
    let t = elapsed_ms as f32 / WINDOW_ANIM_MS as f32;
    let eased = t * t * (3.0 - 2.0 * t);
    let lerp = |a: f32, b: f32| a + (b - a) * eased;
    WindowRect::new(
        lerp(from.x, to.x),
        lerp(from.y, to.y),
        lerp(from.w, to.w),
        lerp(from.h, to.h),
    )
}

/// Faut-il glisser plutôt que poser d'un coup ? Non si le
/// réglage Animations est coupé, si l'arrivée ou le départ
/// passe par maximisé/plein écran/réduit (le système y
/// décide de la géométrie, un glissement y lutterait), ou
/// si la fenêtre est déjà à destination (aucun mouvement
/// inventé pour un recadrage sans effet).
pub fn should_animate_window(
    from: WindowRect,
    to: WindowRect,
    animations_enabled: bool,
    target_maximized: bool,
    fullscreen: bool,
    maximized: bool,
    minimized: bool,
) -> bool {
    if !animations_enabled || target_maximized || fullscreen || maximized || minimized {
        return false;
    }
    let from = from.sanitized();
    let to = to.sanitized();
    (from.x - to.x).abs() > 1.0
        || (from.y - to.y).abs() > 1.0
        || (from.w - to.w).abs() > 1.0
        || (from.h - to.h).abs() > 1.0
}

/// Tolérance (px logiques) entre le dernier rectangle posé
/// par le glissement et celui relu au système : en dessous,
/// c'est l'arrondi physique/logique (DPI), pas une main.
/// Au-dessus, quelqu'un a déplacé la fenêtre pendant les
/// 240 ms (barre de titre tirée, raccourci système) et sa
/// main gagne sur la trajectoire.
pub const WINDOW_ANIM_MANUAL_TOLERANCE: f32 = 2.0;

/// Re-cible un glissement de fenêtre déplacé à la main :
/// si la position relue s'écarte du dernier rectangle posé
/// de plus que la tolérance d'arrondi, départ et arrivée
/// sont décalés du même delta — la fenêtre finit à la
/// taille exacte de la présentation, mais là où la main
/// l'a mise, au lieu d'être ramenée à l'arrivée prévue.
/// La taille relue ne compte pas : un bord tiré pendant le
/// trajet ne change pas la taille d'arrivée (carré,
/// dépliée, mini, retour exact), seule la position suit.
/// `None` = rien à re-cibler (arrondi seul, ou position
/// relue aberrante : on ne déplace jamais sur une lecture
/// non finie ni hors de la plage assainie des coordonnées,
/// sinon un delta géant téléporterait la fenêtre au bord
/// du clamp au lieu de suivre une main).
pub fn retarget_window_animation(
    last_applied: WindowRect,
    actual: WindowRect,
    from: WindowRect,
    to: WindowRect,
) -> Option<(WindowRect, WindowRect)> {
    if !actual.x.is_finite()
        || !actual.y.is_finite()
        || actual.x.abs() > 16_384.0
        || actual.y.abs() > 16_384.0
    {
        return None;
    }
    let last = last_applied.sanitized();
    let dx = actual.x - last.x;
    let dy = actual.y - last.y;
    if dx.abs() <= WINDOW_ANIM_MANUAL_TOLERANCE
        && dy.abs() <= WINDOW_ANIM_MANUAL_TOLERANCE
    {
        return None;
    }
    let shift = |r: WindowRect| {
        let r = r.sanitized();
        WindowRect::new(r.x + dx, r.y + dy, r.w, r.h).sanitized()
    };
    Some((shift(from), shift(to)))
}

/// Hauteur préférée assainie : non finie = défaut 300,
/// sinon bornée [200, 2000] et arrondie au px logique.
pub fn playlist_height(requested: f32) -> f32 {
    if requested.is_finite() {
        requested.round().clamp(MUSIC_PLAYLIST_MIN_H, MUSIC_PLAYLIST_MAX_H)
    } else {
        MUSIC_PLAYLIST_H
    }
}

/// Hauteur de playlist réellement affichée pour une
/// préférence, un côté de carré réel et une zone de
/// travail : la préférence, bornée par la place sous le
/// carré. Écran bas : la liste prend ce qui reste (même
/// sous 200, état déplié gardé), la préférence n'est
/// jamais écrasée par l'affichage.
fn displayed_playlist_height_for(size: f32, preferred: f32, work_h: f32) -> f32 {
    let preferred = playlist_height(preferred);
    if work_h.is_finite() && work_h > size {
        preferred.min(work_h - size)
    } else if work_h.is_finite() && work_h > 0.0 {
        // Zone pas plus haute que le carré : aucun espace
        // liste honnête, mais l'état déplié survit à un
        // écran qui grandit ; affichage plancher 0.
        0.0
    } else {
        preferred
    }
}
/// Fenêtre film par défaut quand la musique automatique
/// venait de l'accueil et qu'un film suit le morceau.
pub const DEFAULT_VIDEO_W: f32 = 1280.0;
pub const DEFAULT_VIDEO_H: f32 = 720.0;
/// Attente maximale (cycles de minuterie de 100 ms) de la
/// sortie plein écran/maximisé avant abandon honnête :
/// 5 s, comme les autres attentes bornées du lecteur.
pub const MAX_PENDING_POLLS: u32 = 50;

/// Rectangle de fenêtre en pixels logiques (position
/// extérieure, taille intérieure : les bordures constantes
/// du système font que restaurer ce couple rend la fenêtre
/// exactement où et comme elle était).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl WindowRect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    /// Valeurs venues du système assainies : non finies ou
    /// taille nulle/négative = repli fenêtre film par
    /// défaut à l'origine. Une petite taille réelle (carré
    /// musique d'un petit écran logique) est conservée,
    /// jamais gonflée en fenêtre film.
    pub fn sanitized(self) -> Self {
        let coord = |v: f32| if v.is_finite() { v.clamp(-16_384.0, 16_384.0) } else { 0.0 };
        let size = |v: f32, fallback: f32| {
            if v.is_finite() && v > 0.0 {
                v.min(16_384.0)
            } else {
                fallback
            }
        };
        Self {
            x: coord(self.x),
            y: coord(self.y),
            w: size(self.w, DEFAULT_VIDEO_W),
            h: size(self.h, DEFAULT_VIDEO_H),
        }
    }

    fn is_square_music(self, size: f32) -> bool {
        (self.w - size).abs() <= 2.0 && (self.h - size).abs() <= 2.0
    }

    /// Fenêtre musique playlist dépliée posée : largeur du
    /// carré, hauteur au-delà du carré jusqu'au plafond
    /// préféré (hauteur tirée, zone basse bornée par
    /// l'écran, aperçu de glisser sous le seuil compris :
    /// liste plus courte mais jamais hors écran).
    fn is_expanded_music(self, size: f32) -> bool {
        (self.w - size).abs() <= 2.0
            && self.h > size + 20.0
            && self.h <= size + MUSIC_PLAYLIST_MAX_H + 2.0
    }
}

/// Zone de travail assainie (écran sans barre des tâches) :
/// une petite zone réelle (< 300 sur un axe) est conservée
/// telle quelle et le carré s'y borne ; seule une zone
/// invalide (non finie, nulle ou négative) retombe sur
/// 1920×1080 à l'origine.
fn sanitize_work(work: WindowRect) -> WorkRect {
    let w = if work.w.is_finite() && work.w > 0.0 { work.w.min(16_384.0) } else { 1920.0 };
    let h = if work.h.is_finite() && work.h > 0.0 { work.h.min(16_384.0) } else { 1080.0 };
    let x = if work.x.is_finite() { work.x.clamp(-16_384.0, 16_384.0) } else { 0.0 };
    let y = if work.y.is_finite() { work.y.clamp(-16_384.0, 16_384.0) } else { 0.0 };
    WorkRect { x, y, w, h }
}

/// Carré musique ancré bas-droite de la zone de travail
/// (géométrie pure d'`install.rs`, marge 16).
fn music_rect(work: WindowRect) -> WindowRect {
    let r = music_geometry(sanitize_work(work));
    WindowRect::new(r.x, r.y, r.w, r.h).sanitized()
}

/// Hauteur totale dépliée pour un côté de carré réel et
/// une hauteur préférée, bornée par la zone de travail :
/// carré + liste affichée, jamais moins que le carré.
fn expanded_height_for(size: f32, work_h: f32, preferred: f32) -> f32 {
    size + displayed_playlist_height_for(size, preferred, work_h)
}

/// Rectangle déplié depuis le carré du haut : la fenêtre
/// grandit vers le bas si la place existe (pochette
/// immobile, façon IINA), sinon vers le haut en gardant
/// le bas du carré (ancrage bas-droite par défaut), borné
/// dans la zone de travail. Le carré mémorisé devient le
/// haut du rectangle déplié : replier garde la pochette
/// où elle est et retire la liste par le bas.
fn expanded_rect(size: f32, square: WindowRect, work: WindowRect, preferred: f32) -> WindowRect {
    let work = sanitize_work(work);
    let square = square.sanitized();
    let h = expanded_height_for(size, work.h, preferred);
    let x = square.x.clamp(work.x, (work.x + work.w - size).max(work.x));
    let y = if square.y + h <= work.y + work.h {
        square.y
    } else {
        (square.y + size - h).max(work.y)
    };
    let y = y.clamp(work.y, (work.y + work.h - h).max(work.y));
    WindowRect::new(x, y, size, h).sanitized()
}

/// Rectangle déplié pour une hauteur de liste affichée,
/// depuis le rectangle de départ du geste (glisser, curseur
/// accessible, double-clic) : le haut reste fixe tant que
/// le bas tient dans la zone de travail (pochette
/// immobile) ; au-delà, le bas s'ancre au bas de la zone
/// et le haut monte — l'ancrage bas par défaut est donc
/// conservé quand il existe, sans jamais sortir de
/// l'écran. Réduire inverse exactement le même chemin :
/// le haut redescend d'abord jusqu'à sa place de départ,
/// puis le bas remonte. Fonction de la seule hauteur
/// visée et du départ, aucun état caché, aucun saut.
fn rect_for_playlist_height(
    size: f32,
    start: WindowRect,
    shown_h: f32,
    work: WindowRect,
) -> WindowRect {
    let work = sanitize_work(work);
    let start = start.sanitized();
    let shown_h = if shown_h.is_finite() {
        shown_h.clamp(0.0, (work.h - size).max(0.0))
    } else {
        displayed_playlist_height_for(size, MUSIC_PLAYLIST_H, work.h)
    };
    let h = size + shown_h;
    let x = start.x.clamp(work.x, (work.x + work.w - size).max(work.x));
    let y = start
        .y
        .min(work.y + work.h - h)
        .clamp(work.y, (work.y + work.h - h).max(work.y));
    WindowRect::new(x, y, size, h).sanitized()
}

/// Recadre un rectangle dans la zone de travail sans
/// changer sa taille sauf si elle dépasse la zone entière
/// (retour exact quand c'est possible, jamais hors écran
/// quand l'écran a changé entre-temps).
fn clamp_into(rect: WindowRect, work: WindowRect) -> WindowRect {
    let rect = rect.sanitized();
    let work = sanitize_work(work);
    // Retour exact d'abord : une fenêtre volontairement à
    // moitié hors écran y revient telle quelle tant qu'une
    // prise visible (80 logiques) reste dans la zone. Le
    // recadrage ne sert que si l'écran a disparu entre-temps
    // et que la fenêtre serait introuvable.
    let visible_w = (rect.x + rect.w).min(work.x + work.w) - rect.x.max(work.x);
    let visible_h = (rect.y + rect.h).min(work.y + work.h) - rect.y.max(work.y);
    if visible_w >= 80.0 && visible_h >= 80.0 && rect.w <= work.w && rect.h <= work.h {
        return rect;
    }
    let w = rect.w.min(work.w);
    let h = rect.h.min(work.h);
    WindowRect {
        x: rect.x.clamp(work.x, work.x + work.w - w),
        y: rect.y.clamp(work.y, work.y + work.h - h),
        w,
        h,
    }
}

/// Recadrage complet dans la zone (taille réduite si
/// besoin) : géométries nouvelles, pas les retours exacts.
fn clamp_full(rect: WindowRect, work: WindowRect) -> WindowRect {
    let rect = rect.sanitized();
    let work = sanitize_work(work);
    let w = rect.w.min(work.w);
    let h = rect.h.min(work.h);
    WindowRect {
        x: rect.x.clamp(work.x, work.x + work.w - w),
        y: rect.y.clamp(work.y, work.y + work.h - h),
        w,
        h,
    }
}

/// Fenêtre film par défaut centrée sur le carré musique
/// (le film suivant un MP3 ouvert depuis l'accueil ne
/// revient pas au format d'accueil), recadrée dans la zone.
fn default_video_rect(around: WindowRect, work: WindowRect) -> WindowRect {
    let cx = around.x + around.w / 2.0;
    let cy = around.y + around.h / 2.0;
    // Recadrage complet ici (pas le retour exact) : la
    // fenêtre film par défaut doit tenir entière à l'écran.
    clamp_full(
        WindowRect::new(
            cx - DEFAULT_VIDEO_W / 2.0,
            cy - DEFAULT_VIDEO_H / 2.0,
            DEFAULT_VIDEO_W,
            DEFAULT_VIDEO_H,
        ),
        work,
    )
}

/// Origine de l'entrée en musique : elle décide de ce qui
/// se passe quand un film suit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Origin {
    /// Choix explicite (menu Vidéo) : la musique reste
    /// jusqu'à un nouveau choix, film ou morceau.
    Manual,
    /// Fichier audio ouvert : un film suivant sort de la
    /// musique tout seul.
    AudioFile,
}

/// Fenêtre normale mémorisée à l'entrée en musique/mini.
#[derive(Clone, Copy, Debug, PartialEq)]
struct SavedWindow {
    rect: WindowRect,
    maximized: bool,
    /// Vrai si c'était une fenêtre de lecture (film en
    /// cours) : un film suivant un MP3 y revient. Faux pour
    /// l'accueil : un film suivant part en taille film par
    /// défaut, mais une sortie manuelle pendant le MP3
    /// revient quand même exactement ici.
    was_media_window: bool,
}

/// Action fenêtre à appliquer par `main.rs`. Une seule par
/// transition ; les contraintes (premier plan,
/// redimensionnable, minimums) se lisent ensuite dans
/// [`MusicMode::window_spec`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WindowAction {
    None,
    /// Poser le carré musique à ce rectangle.
    MusicSquare(WindowRect),
    /// Poser la fenêtre musique dépliée (carré + liste
    /// à la hauteur affichée sous le carré, cahier §8).
    MusicPlaylist(WindowRect),
    /// Poser le mini à ce rectangle (hauteur
    /// selon le rapport vidéo, 200 sans rapport connu).
    Mini(WindowRect),
    /// Restaurer exactement ce rectangle, puis re-maximiser
    /// si `maximized` (état d'avant la musique retrouvé).
    Restore { rect: WindowRect, maximized: bool },
    /// Retour accueil (taille d'accueil gérée par l'appelant,
    /// contraintes et premier plan rendus à la normale).
    Welcome,
    /// Sortir du plein écran ; la capture de la géométrie
    /// restaurée puis le carré suivront via `poll`.
    LeaveFullscreen,
    /// Sortir du maximisé ; idem, capture puis carré via
    /// `poll`.
    LeaveMaximized,
}

/// Résultat d'une transition : action fenêtre et notice
/// éventuelle à afficher (jamais de changement silencieux
/// quand une demande est refusée ou différée).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transition {
    pub action: WindowAction,
    pub notice: Option<&'static str>,
    /// Glissement de fenêtre façon IINA (240 ms) plutôt que
    /// pose instantanée : vrai pour les bascules discrètes
    /// (entrée/sortie musique, dépliage/repli, mini, hauteur
    /// explicite), faux pour ce qui suit déjà le pointeur
    /// (aperçu du glisser), le recadrage externe et
    /// l'accueil. Le réglage Animations et les états
    /// système tranchent ensuite dans `main.rs`.
    pub animate: bool,
}

impl Transition {
    fn none() -> Self {
        Self { action: WindowAction::None, notice: None, animate: false }
    }
    fn act(action: WindowAction, notice: Option<&'static str>) -> Self {
        Self { action, notice, animate: false }
    }
    fn act_animated(action: WindowAction, notice: Option<&'static str>) -> Self {
        Self { action, notice, animate: true }
    }
}

/// Contexte fenêtre au moment d'une décision, fourni par
/// `main.rs` (jamais deviné ici).
#[derive(Clone, Copy, Debug)]
pub struct WindowContext {
    pub current: WindowRect,
    pub work: WindowRect,
    pub fullscreen: bool,
    pub maximized: bool,
    pub minimized: bool,
}

/// Glisser du bord bas de la playlist dépliée en cours :
/// rectangle et hauteur affichée au moment de la prise.
/// Le delta pointeur est mesuré en coordonnées fenêtre par
/// l'interface ; quand le bas ancré fait monter le haut de
/// la fenêtre pendant le geste, le modèle corrige du
/// déplacement de l'origine, sinon le delta gonflerait
/// tout seul jusqu'au plafond.
#[derive(Clone, Copy, Debug, PartialEq)]
struct PlaylistDrag {
    start_rect: WindowRect,
    start_shown_h: f32,
}

/// Résultat d'un geste de hauteur playlist (glisser,
/// curseur accessible, double-clic) : transition fenêtre à
/// appliquer, hauteur préférée à persister dans le réglage
/// si le geste la change (jamais pendant l'aperçu), et
/// fermeture du panneau playlist à synchroniser côté
/// interface quand le masquage automatique replie la liste
/// (sinon la réconciliation rouvrirait aussitôt).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlaylistHeightResult {
    pub transition: Transition,
    pub persist: Option<f32>,
    pub close_panel: bool,
    /// Pendant l'aperçu : relâcher maintenant masquerait la
    /// liste (tirée sous 200 en rétrécissant). L'interface
    /// le signale sur la prise, le geste reste réversible
    /// tant que le bouton est tenu.
    pub would_hide: bool,
}

impl PlaylistHeightResult {
    fn none() -> Self {
        Self {
            transition: Transition::none(),
            persist: None,
            close_panel: false,
            would_hide: false,
        }
    }
}

/// État musique + mini/PiP de la fenêtre unique.
#[derive(Clone, Debug)]
pub struct MusicMode {
    active: bool,
    /// Côté réel du carré, proportionnel à l'écran
    /// d'entrée ([`music_size`]) : playlist, mini suspendu,
    /// contraintes et échelle interface le suivent.
    size: f32,
    origin: Option<Origin>,
    saved: Option<SavedWindow>,
    /// Dernier carré connu (position suivie quand
    /// l'utilisateur déplace la fenêtre musique).
    music_rect: Option<WindowRect>,
    /// Carré réellement posé et observé : avant cela, une
    /// observation de l'ancienne taille ne doit pas être
    /// prise pour un déplacement de l'utilisateur.
    settled: bool,
    /// Mini/PiP actif (depuis la normale ou suspendant la
    /// musique) et fenêtre à restaurer à sa sortie quand il
    /// vient de la normale.
    mini: bool,
    mini_saved: Option<SavedWindow>,
    /// Entrée différée : sortie plein écran/maximisé en
    /// attente de capture. `pending_stage` évite de répéter
    /// la même demande à chaque cycle.
    pending: bool,
    pending_stage: u8,
    pending_polls: u32,
    /// Dernière géométrie restaurée observée et nombre
    /// d'observations stables consécutives : l'animation
    /// Windows de sortie plein écran/maximisé traverse des
    /// tailles intermédiaires, capturer la première venue
    /// perdrait le retour exact.
    pending_last_rect: Option<WindowRect>,
    pending_stable: u32,
    /// L'utilisateur a quitté la musique pendant un fichier
    /// audio : les morceaux suivants restent en grande
    /// fenêtre jusqu'au prochain film ou choix manuel.
    audio_opt_out: bool,
    /// Playlist dépliée sous le carré : survit à la
    /// suspension mini, meurt à la sortie de musique.
    /// `music_rect` reste le carré du haut, jamais le
    /// rectangle déplié entier.
    playlist_expanded: bool,
    /// Hauteur préférée de la liste (réglage persisté,
    /// 200–2000, défaut 300) : survit à la sortie de
    /// musique et à la fermeture du média, restaurée au
    /// prochain dépliage. L'affichage la borne par l'écran
    /// sans jamais l'écraser.
    playlist_h: f32,
    /// Hauteur de liste réellement affichée (aperçu de
    /// glisser compris) : contraintes fenêtre et marge
    /// vidéo basse libmpv la suivent, pas la préférence,
    /// sinon un aperçu serait ramené de force à la hauteur
    /// préférée par le système.
    playlist_shown_h: f32,
    /// Glisser du bord bas en cours, None hors geste.
    playlist_drag: Option<PlaylistDrag>,
}

impl Default for MusicMode {
    fn default() -> Self {
        Self {
            active: false,
            size: MUSIC_SIZE,
            origin: None,
            saved: None,
            music_rect: None,
            settled: false,
            mini: false,
            mini_saved: None,
            pending: false,
            pending_stage: 0,
            pending_polls: 0,
            pending_last_rect: None,
            pending_stable: 0,
            audio_opt_out: false,
            playlist_expanded: false,
            playlist_h: MUSIC_PLAYLIST_H,
            playlist_shown_h: MUSIC_PLAYLIST_H,
            playlist_drag: None,
        }
    }
}

impl MusicMode {
    pub fn new() -> Self {
        Self::default()
    }

    /// Musique active (carré posé, différé ou suspendu en
    /// mini) : coche du menu et présentation compacte.
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Côté réel du carré musique posé ou visé.
    pub fn size(&self) -> f32 {
        self.size
    }

    /// Mini/PiP actif, musique suspendue comprise.
    pub fn is_mini(&self) -> bool {
        self.mini
    }

    /// Playlist musique dépliée : les contraintes fenêtre
    /// et la marge vidéo basse en dépendent côté `main.rs`.
    pub fn playlist_expanded(&self) -> bool {
        self.playlist_expanded
    }

    /// Hauteur préférée de la liste (valeur du réglage).
    pub fn playlist_height(&self) -> f32 {
        self.playlist_h
    }

    /// Hauteur de liste affichée, aperçu de glisser compris.
    pub fn playlist_shown_height(&self) -> f32 {
        self.playlist_shown_h
    }

    /// Glisser du bord bas en cours : l'interface coupe ses
    /// animations de liste et le modèle refuse les
    /// réconciliations qui lutteraient contre le geste.
    pub fn playlist_dragging(&self) -> bool {
        self.playlist_drag.is_some()
    }

    /// Alimente la hauteur préférée depuis le réglage
    /// persisté (démarrage, édition dans les Réglages).
    /// Assainie ici, jamais appliquée en plein glisser : le
    /// geste en cours garde sa hauteur de départ et son
    /// résultat persisté fera foi.
    pub fn set_playlist_height_pref(&mut self, height: f32) {
        if self.playlist_drag.is_none() {
            self.playlist_h = playlist_height(height);
        }
    }

    /// Part basse de la fenêtre à réserver pour libmpv
    /// (`video-margin-ratio-bottom`) : la pochette (ou le
    /// film en musique manuelle) tient au-dessus de la zone
    /// basse permanente 96/88 × k, playlist dépliée comprise
    /// quand elle est ouverte. Hors musique, mini suspendu
    /// ou entrée différée : 0, l'image reprend toute la
    /// fenêtre. k = côté réel / 300, donc la part de la zone
    /// basse dans le carré vaut 96/300 (88/300 en compact)
    /// à toute taille d'écran.
    pub fn bottom_margin_ratio(&self, compact: bool) -> f32 {
        if self.active && !self.mini && !self.pending {
            let bottom = (if compact { 88.0 } else { 96.0 }) * self.size / MUSIC_SIZE;
            let shown = if self.playlist_expanded {
                self.playlist_shown_h.max(0.0)
            } else {
                0.0
            };
            let total = self.size + shown;
            // bottom < côté (96/300) donc le ratio reste
            // strictement sous 1 sans plafond arbitraire qui
            // laisserait la pochette sous la zone basse sur
            // une playlist très haute d'un petit carré.
            ((shown + bottom) / total).clamp(0.0, 0.999)
        } else {
            0.0
        }
    }

    /// Premier plan effectif : musique et mini flottent
    /// toujours (spécification d'`install.rs`), sinon le
    /// réglage « Flotter au-dessus » de l'utilisateur.
    pub fn effective_always_on_top(&self, user_pref: bool) -> bool {
        if self.active {
            mode_spec(WindowMode::Music).always_on_top
        } else if self.mini {
            mode_spec(WindowMode::Mini).always_on_top
        } else {
            user_pref
        }
    }

    /// Contraintes fenêtre courantes (redimensionnable,
    /// minimums) depuis la spécification pure d'`install.rs`.
    /// Carré musique posé : non redimensionnable, côté réel
    /// minimum. Différé (plein écran/maximisé en sortie) :
    /// contraintes normales le temps de la capture, sinon le
    /// système refuserait la restauration.
    pub fn window_spec(&self) -> crate::install::ModeSpec {
        if self.active && !self.mini && !self.pending {
            let mut spec = mode_spec(WindowMode::Music);
            spec.min_w = self.size;
            spec.min_h = self.size;
            spec
        } else if self.mini {
            mode_spec(WindowMode::Mini)
        } else {
            mode_spec(WindowMode::Normal)
        }
    }

    /// Entrée en musique. `saved` déjà résolu par l'appelant
    /// interne ; plein écran/maximisé = différé avec capture.
    fn enter(
        &mut self,
        origin: Origin,
        saved: Option<SavedWindow>,
        ctx: &WindowContext,
        notice: Option<&'static str>,
    ) -> Transition {
        self.active = true;
        self.size = music_size(sanitize_work(ctx.work));
        self.origin = Some(origin);
        self.saved = saved;
        self.mini = false;
        self.mini_saved = None;
        self.audio_opt_out = false;
        self.playlist_expanded = false;
        self.playlist_drag = None;
        self.settled = false;
        self.pending_last_rect = None;
        self.pending_stable = 0;
        if ctx.minimized && saved.is_none() {
            // Réduit : la géométrie rapportée est fausse
            // (coin hors écran du système), capture différée
            // à la restauration de la fenêtre, via poll.
            self.pending = true;
            self.pending_stage = 0;
            self.pending_polls = 0;
            return Transition::act(WindowAction::None, notice);
        }
        if ctx.fullscreen {
            self.pending = true;
            self.pending_stage = 1;
            self.pending_polls = 0;
            return Transition::act(WindowAction::LeaveFullscreen, notice);
        }
        if ctx.maximized {
            self.pending = true;
            self.pending_stage = 2;
            self.pending_polls = 0;
            return Transition::act(WindowAction::LeaveMaximized, notice);
        }
        self.pending = false;
        let rect = music_rect(ctx.work);
        self.music_rect = Some(rect);
        Transition::act_animated(WindowAction::MusicSquare(rect), notice)
    }

    /// Sortie de musique vers la fenêtre mémorisée exacte
    /// (ou repli honnête si elle n'a jamais été capturée).
    fn exit_to_saved(&mut self, ctx: &WindowContext, notice: Option<&'static str>) -> Transition {
        let was_pending = self.pending;
        let saved = self.saved.take();
        self.active = false;
        self.origin = None;
        self.mini = false;
        self.mini_saved = None;
        self.pending = false;
        self.playlist_expanded = false;
        self.playlist_drag = None;
        self.settled = false;
        if was_pending {
            // Annulation pendant la sortie plein
            // écran/maximisé : la fenêtre restaurée par le
            // système est déjà la fenêtre d'avant, aucun saut
            // supplémentaire à imposer.
            return Transition::act(WindowAction::None, notice);
        }
        match saved {
            Some(saved) => Transition::act_animated(
                WindowAction::Restore {
                    rect: clamp_into(saved.rect, ctx.work),
                    maximized: saved.maximized,
                },
                notice,
            ),
            None => Transition::act_animated(
                WindowAction::Restore {
                    rect: default_video_rect(ctx.current, ctx.work),
                    maximized: false,
                },
                notice,
            ),
        }
    }

    /// Bascule manuelle Vidéo > Mode musique.
    /// `media_is_audio` : le média en cours est un fichier
    /// audio (sortie manuelle = refus des entrées automatiques
    /// suivantes). Sans média, l'appelant ne doit pas
    /// appeler (entrée grisée) ; ici, refus dit quand même.
    pub fn toggle_manual(
        &mut self,
        has_media: bool,
        media_is_audio: bool,
        ctx: &WindowContext,
    ) -> Transition {
        if !has_media {
            return Transition::act(
                WindowAction::None,
                Some("Mode musique : ouvre d'abord un média"),
            );
        }
        if self.active {
            let transition = self.exit_to_saved(ctx, Some("Mode vidéo"));
            if media_is_audio {
                self.audio_opt_out = true;
            }
            return transition;
        }
        // Depuis le mini : le retour visera la fenêtre
        // d'avant le mini, jamais le mini lui-même.
        let saved = if self.mini {
            self.mini_saved
        } else if ctx.fullscreen || ctx.maximized || ctx.minimized {
            None // capturée après la sortie, via poll
        } else {
            Some(SavedWindow {
                rect: ctx.current.sanitized(),
                maximized: false,
                was_media_window: true,
            })
        };
        self.enter(Origin::Manual, saved, ctx, Some("Mode musique"))
    }

    /// Nouveau média en lecture (ouverture, épisode/morceau
    /// suivant, dépôt, instance unique). `audio` = fichier
    /// audio d'après son extension ; `had_media` = un média
    /// jouait déjà avant celui-ci (fenêtre de lecture ou
    /// accueil). Ne casse jamais un film : un film ne fait
    /// sortir que d'une musique automatique, et seulement
    /// vers la fenêtre film d'avant ou le défaut film.
    pub fn on_media(
        &mut self,
        audio: bool,
        had_media: bool,
        ctx: &WindowContext,
    ) -> Transition {
        if audio {
            if self.active || self.audio_opt_out {
                // Déjà en musique (manuelle ou automatique,
                // mini suspendu compris) : rien ne bouge.
                // Refus manuel en cours : respecté.
                return Transition::none();
            }
            let saved = if self.mini {
                self.mini_saved
            } else if ctx.fullscreen || ctx.maximized || ctx.minimized {
                None
            } else {
                Some(SavedWindow {
                    rect: ctx.current.sanitized(),
                    maximized: false,
                    was_media_window: had_media,
                })
            };
            return self.enter(Origin::AudioFile, saved, ctx, None);
        }
        // Film : le refus manuel audio ne survit pas.
        self.audio_opt_out = false;
        if !self.active || self.origin == Some(Origin::Manual) {
            return Transition::none();
        }
        // Musique automatique puis film : sortie.
        if self.mini {
            // Le mini reste (un film en mini est légitime),
            // il devient un mini normal dont la sortie vise
            // la fenêtre film d'avant ou le défaut film.
            let saved = self.saved.take();
            self.active = false;
            self.origin = None;
            self.pending = false;
            self.playlist_expanded = false;
            self.playlist_drag = None;
            self.settled = false;
            self.mini_saved = Some(match saved {
                Some(saved) if saved.was_media_window => saved,
                _ => SavedWindow {
                    rect: default_video_rect(
                        self.music_rect.unwrap_or(ctx.current),
                        ctx.work,
                    ),
                    maximized: false,
                    was_media_window: true,
                },
            });
            return Transition::none();
        }
        let saved = self.saved;
        match saved {
            Some(saved) if saved.was_media_window => {
                self.exit_to_saved(ctx, None)
            }
            _ if self.pending => {
                // Film arrivé pendant la sortie plein
                // écran/maximisé : annuler le différé, la
                // fenêtre restaurée sert au film.
                self.exit_to_saved(ctx, None)
            }
            _ => {
                // Venue de l'accueil : fenêtre film par
                // défaut centrée sur le carré, pas l'accueil.
                let around = self.music_rect.unwrap_or(ctx.current);
                self.active = false;
                self.origin = None;
                self.saved = None;
                self.pending = false;
                self.playlist_expanded = false;
                self.playlist_drag = None;
                self.settled = false;
                Transition::act_animated(
                    WindowAction::Restore {
                        rect: default_video_rect(around, ctx.work),
                        maximized: false,
                    },
                    None,
                )
            }
        }
    }

    /// Bascule mini (bouton OSC, Fenêtre > Mini-lecteur,
    /// touche P, Vidéo > PiP). Ce n'est pas un vrai PiP
    /// système : IINA distingue mini et fenêtre PiP
    /// séparée (cahier §8), mais Pandia n'a qu'un handle
    /// libmpv et un contexte de rendu OpenGL liés à la
    /// fenêtre principale (`mpv.rs`) ; une seconde fenêtre
    /// vidéo exigerait un second moteur lisant le même
    /// fichier en parallèle, donc désynchronisé (position,
    /// pause, pistes, sous-titres à resynchroniser en
    /// permanence) — pas un PiP propre. Le mini même
    /// fenêtre, toujours au premier plan, est la forme
    /// honnête retenue ; la notice le dit « Mini-lecteur »,
    /// jamais « PiP » accompli.
    /// Depuis la musique : suspension au même endroit
    /// (hauteur selon le rapport si un film y joue, sinon
    /// 200), retour au carré exact. Depuis la normale :
    /// mini au même endroit, retour exact. Plein
    /// écran/maximisé : refus dit plutôt que géométrie
    /// cassée.
    pub fn toggle_mini(&mut self, ctx: &WindowContext) -> Transition {
        self.toggle_mini_aspect(ctx, None)
    }

    /// Comme [`MusicMode::toggle_mini`], avec le rapport
    /// vidéo courant (`dwidth`/`dheight` lus au geste par
    /// `main.rs`) : la hauteur du mini épouse le film.
    pub fn toggle_mini_aspect(
        &mut self,
        ctx: &WindowContext,
        aspect: Option<f32>,
    ) -> Transition {
        if self.mini {
            self.mini = false;
            if self.active {
                // Retour du mini : carré ou fenêtre dépliée
                // selon l'état playlist d'avant la suspension.
                let square = clamp_into(
                    self.music_rect.unwrap_or_else(|| music_rect(ctx.work)),
                    ctx.work,
                );
                self.settled = false;
                if self.playlist_expanded {
                    let rect = expanded_rect(self.size, square, ctx.work, self.playlist_h);
                    self.playlist_shown_h = rect.h - self.size;
                    self.music_rect =
                        Some(WindowRect::new(rect.x, rect.y, self.size, self.size));
                    return Transition::act_animated(
                        WindowAction::MusicPlaylist(rect),
                        Some("Mode musique"),
                    );
                }
                self.music_rect = Some(square);
                return Transition::act_animated(
                    WindowAction::MusicSquare(square),
                    Some("Mode musique"),
                );
            }
            let saved = self.mini_saved.take();
            return match saved {
                Some(saved) => Transition::act_animated(
                    WindowAction::Restore {
                        rect: clamp_into(saved.rect, ctx.work),
                        maximized: saved.maximized,
                    },
                    None,
                ),
                None => Transition::act_animated(
                    WindowAction::Restore {
                        rect: default_video_rect(ctx.current, ctx.work),
                        maximized: false,
                    },
                    None,
                ),
            };
        }
        if ctx.fullscreen || ctx.maximized {
            return Transition::act(
                WindowAction::None,
                Some("Mini-lecteur : quitte d'abord le plein écran ou le maximisé"),
            );
        }
        if self.pending {
            return Transition::act(
                WindowAction::None,
                Some("Mini-lecteur : attends la fin du passage en mode musique"),
            );
        }
        self.mini = true;
        self.playlist_drag = None;
        if self.active {
            // Suspension : le carré exact est gardé dans
            // music_rect, le mini part de son coin. Position
            // relue à l'instant du geste si le carré vient
            // d'être déplacé (le poll de suivi a 100 ms de
            // retard possible, le geste non).
            let square = if ctx.current.is_square_music(self.size) {
                let current = ctx.current.sanitized();
                self.music_rect = Some(current);
                current
            } else if ctx.current.is_expanded_music(self.size) {
                // Dépliée déplacée : le carré du haut suit,
                // le mini part de la pochette.
                let current = ctx.current.sanitized();
                let square =
                    WindowRect::new(current.x, current.y, self.size, self.size);
                self.music_rect = Some(square);
                square
            } else {
                self.music_rect.unwrap_or(ctx.current)
            };
            let rect = clamp_into(
                WindowRect::new(square.x, square.y, self.size, mini_height_for(self.size, aspect)),
                ctx.work,
            );
            return Transition::act_animated(
                WindowAction::Mini(rect),
                Some("Mini-lecteur — premier plan"),
            );
        }
        self.mini_saved = Some(SavedWindow {
            rect: ctx.current.sanitized(),
            maximized: false,
            was_media_window: true,
        });
        let rect = clamp_into(
            WindowRect::new(ctx.current.x, ctx.current.y, MUSIC_SIZE, mini_height(aspect)),
            ctx.work,
        );
        Transition::act_animated(WindowAction::Mini(rect), Some("Mini-lecteur — premier plan"))
    }

    /// Réconcilie la playlist dépliée musique avec le
    /// panneau playlist ouvert ou fermé (cahier §8) :
    /// ouvrir déplie la fenêtre à la hauteur préférée
    /// (300 par défaut), fermer la
    /// replie au carré du haut. Appelée au geste et à
    /// chaque cycle de minuterie, donc tous les chemins
    /// (bouton zone basse, menu, raccourci, Échap, croix
    /// du panneau) convergent. Hors musique, mini suspendu
    /// ou entrée différée : rien ne bouge, l'état déplié
    /// survit au mini et le panneau redevient sidebar en
    /// grande fenêtre.
    pub fn sync_playlist(&mut self, want_open: bool, ctx: &WindowContext) -> Transition {
        if !self.active || self.mini || self.pending || ctx.fullscreen || ctx.maximized
            || self.playlist_drag.is_some()
        {
            // Glisser du bord bas en cours : la réconciliation
            // ne lutte pas contre le geste, son résultat
            // (hauteur ou masquage) fera foi au relâchement.
            return Transition::none();
        }
        if want_open == self.playlist_expanded {
            return Transition::none();
        }
        if want_open {
            let square = if ctx.current.is_square_music(self.size) {
                ctx.current.sanitized()
            } else {
                self.music_rect.unwrap_or_else(|| music_rect(ctx.work))
            };
            let rect = expanded_rect(self.size, square, ctx.work, self.playlist_h);
            self.playlist_shown_h = rect.h - self.size;
            self.music_rect =
                Some(WindowRect::new(rect.x, rect.y, self.size, self.size));
            self.playlist_expanded = true;
            self.settled = false;
            Transition::act_animated(WindowAction::MusicPlaylist(rect), None)
        } else {
            let square = if ctx.current.is_expanded_music(self.size) {
                let current = ctx.current.sanitized();
                WindowRect::new(current.x, current.y, self.size, self.size)
            } else {
                self.music_rect.unwrap_or_else(|| music_rect(ctx.work))
            };
            let rect = clamp_into(square, ctx.work);
            self.music_rect = Some(rect);
            self.playlist_expanded = false;
            self.playlist_drag = None;
            self.settled = false;
            Transition::act_animated(WindowAction::MusicSquare(rect), None)
        }
    }

    /// Rectangle déplié de départ d'un geste de hauteur :
    /// le rectangle réel si la fenêtre dépliée est posée,
    /// sinon le carré mémorisé augmenté de la hauteur
    /// affichée connue (jamais une géométrie inventée).
    fn expanded_start_rect(&self, ctx: &WindowContext) -> WindowRect {
        if ctx.current.is_expanded_music(self.size) {
            ctx.current.sanitized()
        } else {
            let square = self.music_rect.unwrap_or_else(|| music_rect(ctx.work));
            WindowRect::new(
                square.x,
                square.y,
                self.size,
                self.size + self.playlist_shown_h.max(0.0),
            )
        }
    }

    /// Plafond de hauteur affichée dans cette zone de
    /// travail : la place sous le carré, bornée aussi par
    /// le plafond de préférence.
    fn playlist_shown_cap(&self, work: WindowRect) -> f32 {
        let work = sanitize_work(work);
        (work.h - self.size).clamp(0.0, MUSIC_PLAYLIST_MAX_H)
    }

    /// Début du glisser du bord bas de la liste dépliée.
    /// Refusé (faux) hors présentation dépliée posée : la
    /// prise interface est gatée de la même façon, double
    /// garde sans état fantôme.
    pub fn begin_playlist_drag(&mut self, ctx: &WindowContext) -> bool {
        if !self.active
            || self.mini
            || self.pending
            || !self.playlist_expanded
            || ctx.fullscreen
            || ctx.maximized
            || ctx.minimized
            || !ctx.current.is_expanded_music(self.size)
        {
            self.playlist_drag = None;
            return false;
        }
        let start_rect = ctx.current.sanitized();
        let start_shown_h = (start_rect.h - self.size)
            .round()
            .clamp(0.0, MUSIC_PLAYLIST_MAX_H);
        self.playlist_shown_h = start_shown_h;
        self.playlist_drag = Some(PlaylistDrag { start_rect, start_shown_h });
        true
    }

    /// Hauteur visée par le pointeur pendant le glisser,
    /// avant bornes : hauteur de départ + déplacement écran
    /// du pointeur. Le delta interface est en coordonnées
    /// fenêtre ; si l'ancrage bas a fait monter l'origine
    /// de la fenêtre depuis la prise, on rajoute ce
    /// déplacement, sinon le delta gonflerait tout seul.
    fn playlist_drag_desired(
        &self,
        drag: PlaylistDrag,
        delta_window: f32,
        ctx: &WindowContext,
    ) -> Option<(f32, f32)> {
        if !delta_window.is_finite() || !ctx.current.y.is_finite() {
            return None;
        }
        let delta_screen = delta_window + (ctx.current.y - drag.start_rect.y);
        if !delta_screen.is_finite() {
            return None;
        }
        Some(((drag.start_shown_h + delta_screen).round(), delta_screen))
    }

    /// Aperçu du glisser : la fenêtre suit le pointeur en
    /// direct, bornée [plancher d'aperçu, zone de travail],
    /// ancrage bas conservé quand le bas tient dans l'écran
    /// (voir `rect_for_playlist_height`). Rien n'est
    /// persisté pendant l'aperçu ; sous le seuil de
    /// masquage, `would_hide` signale le repli au
    /// relâchement, réversible en remontant le pointeur.
    pub fn drag_playlist_to(
        &mut self,
        delta_window: f32,
        ctx: &WindowContext,
    ) -> PlaylistHeightResult {
        let Some(drag) = self.playlist_drag else {
            return PlaylistHeightResult::none();
        };
        let Some((desired, delta_screen)) =
            self.playlist_drag_desired(drag, delta_window, ctx)
        else {
            return PlaylistHeightResult::none();
        };
        let would_hide = desired < MUSIC_PLAYLIST_MIN_H && delta_screen < 0.0;
        let floor = MUSIC_PLAYLIST_PREVIEW_MIN_H.min(drag.start_shown_h);
        let preview = desired.clamp(floor, self.playlist_shown_cap(ctx.work).max(floor));
        if (preview - self.playlist_shown_h).abs() < 0.5 {
            return PlaylistHeightResult { would_hide, ..PlaylistHeightResult::none() };
        }
        let rect = rect_for_playlist_height(self.size, drag.start_rect, preview, ctx.work);
        self.playlist_shown_h = rect.h - self.size;
        self.music_rect =
            Some(WindowRect::new(rect.x, rect.y, self.size, self.size));
        PlaylistHeightResult {
            transition: Transition::act(WindowAction::MusicPlaylist(rect), None),
            persist: None,
            close_panel: false,
            would_hide,
        }
    }

    /// Fin du glisser au relâchement. Tirée sous 200 en
    /// rétrécissant : masquage automatique façon IINA,
    /// repli propre au carré du haut (pochette immobile),
    /// panneau à fermer côté interface, hauteur préférée
    /// gardée pour la réouverture. Sinon la hauteur visée,
    /// bornée par la zone de travail, devient la préférence
    /// persistée — sauf écran trop bas pour afficher la
    /// préférence entière : le geste ne change alors que
    /// l'affichage de session, la préférence d'un écran plus
    /// grand n'est pas écrasée par un affichage borné. Un
    /// simple clic sans déplacement ne change rien, même
    /// sur écran bas où la liste affichée fait moins de 200.
    pub fn end_playlist_drag(
        &mut self,
        delta_window: f32,
        ctx: &WindowContext,
    ) -> PlaylistHeightResult {
        let Some(drag) = self.playlist_drag.take() else {
            return PlaylistHeightResult::none();
        };
        let Some((desired, delta_screen)) =
            self.playlist_drag_desired(drag, delta_window, ctx)
        else {
            // Delta aberrant : retour à la hauteur de départ,
            // rien de persisté, jamais une géométrie devinée.
            let rect =
                rect_for_playlist_height(self.size, drag.start_rect, drag.start_shown_h, ctx.work);
            self.playlist_shown_h = rect.h - self.size;
            self.music_rect =
                Some(WindowRect::new(rect.x, rect.y, self.size, self.size));
            return PlaylistHeightResult {
                transition: Transition::act_animated(WindowAction::MusicPlaylist(rect), None),
                ..PlaylistHeightResult::none()
            };
        };
        if desired < MUSIC_PLAYLIST_MIN_H && delta_screen < 0.0 {
            self.playlist_expanded = false;
            self.playlist_shown_h = self.playlist_h;
            self.settled = false;
            let square = self
                .music_rect
                .unwrap_or_else(|| {
                    WindowRect::new(
                        drag.start_rect.x,
                        drag.start_rect.y,
                        self.size,
                        self.size,
                    )
                });
            let rect = clamp_into(square, ctx.work);
            self.music_rect = Some(rect);
            return PlaylistHeightResult {
                transition: Transition::act_animated(
                    WindowAction::MusicSquare(rect),
                    Some("Playlist masquée"),
                ),
                persist: None,
                close_panel: true,
                would_hide: false,
            };
        }
        let cap = self.playlist_shown_cap(ctx.work);
        let shown = if cap >= MUSIC_PLAYLIST_MIN_H {
            desired.clamp(MUSIC_PLAYLIST_MIN_H, cap)
        } else {
            desired.clamp(MUSIC_PLAYLIST_PREVIEW_MIN_H.min(cap), cap)
        };
        let rect = rect_for_playlist_height(self.size, drag.start_rect, shown, ctx.work);
        self.playlist_shown_h = rect.h - self.size;
        self.music_rect =
            Some(WindowRect::new(rect.x, rect.y, self.size, self.size));
        self.settled = false;
        let persist = if self.playlist_h <= cap + 0.5
            && shown >= MUSIC_PLAYLIST_MIN_H
            && (shown - self.playlist_h).abs() >= 0.5
        {
            self.playlist_h = shown;
            Some(shown)
        } else {
            None
        };
        PlaylistHeightResult {
            transition: Transition::act_animated(WindowAction::MusicPlaylist(rect), None),
            persist,
            close_panel: false,
            would_hide: false,
        }
    }

    /// Annulation du glisser (Échap pendant le geste,
    /// annulation système) : retour exact au rectangle de
    /// départ, préférence inchangée, ni pause ni fermeture
    /// de panneau — l'interface avale Échap pour ce seul
    /// niveau, comme l'appui playlist.
    pub fn cancel_playlist_drag(&mut self, ctx: &WindowContext) -> Transition {
        let Some(drag) = self.playlist_drag.take() else {
            return Transition::none();
        };
        let rect =
            rect_for_playlist_height(self.size, drag.start_rect, drag.start_shown_h, ctx.work);
        self.playlist_shown_h = rect.h - self.size;
        self.music_rect =
            Some(WindowRect::new(rect.x, rect.y, self.size, self.size));
        self.settled = false;
        Transition::act_animated(WindowAction::MusicPlaylist(rect), None)
    }

    /// Hauteur explicite (curseur accessible Narrator,
    /// valeur du réglage appliquée en direct) : bornée
    /// [200, 2000], persistée telle quelle même si l'écran
    /// actuel l'affiche plus courte, fenêtre dépliée
    /// redimensionnée avec le même ancrage que le glisser.
    pub fn set_playlist_height(
        &mut self,
        requested: f32,
        ctx: &WindowContext,
    ) -> PlaylistHeightResult {
        let height = playlist_height(requested);
        self.playlist_h = height;
        self.playlist_drag = None;
        if !self.active || self.mini || !self.playlist_expanded {
            return PlaylistHeightResult {
                persist: Some(height),
                ..PlaylistHeightResult::none()
            };
        }
        let start = self.expanded_start_rect(ctx);
        let shown = displayed_playlist_height_for(self.size, height, sanitize_work(ctx.work).h);
        let rect = rect_for_playlist_height(self.size, start, shown, ctx.work);
        self.playlist_shown_h = rect.h - self.size;
        self.music_rect =
            Some(WindowRect::new(rect.x, rect.y, self.size, self.size));
        self.settled = false;
        PlaylistHeightResult {
            transition: Transition::act_animated(WindowAction::MusicPlaylist(rect), None),
            persist: Some(height),
            close_panel: false,
            would_hide: false,
        }
    }

    /// Double-clic sur la prise (ou action par défaut du
    /// curseur accessible) : retour à la hauteur IINA de
    /// départ, 300, persistée.
    pub fn reset_playlist_height(
        &mut self,
        ctx: &WindowContext,
    ) -> PlaylistHeightResult {
        self.set_playlist_height(MUSIC_PLAYLIST_H, ctx)
    }

    /// Fermeture du média (Fermer, Arrêter, erreur, playlist
    /// vidée) : retour accueil, aucun état musique/mini ne
    /// survit pour piéger l'ouverture suivante. Seule la
    /// hauteur préférée de la liste survit : c'est un
    /// réglage, pas un état de présentation.
    pub fn on_close(&mut self) -> Transition {
        let playlist_h = self.playlist_h;
        *self = Self::default();
        self.playlist_h = playlist_h;
        self.playlist_shown_h = playlist_h;
        Transition::act(WindowAction::Welcome, None)
    }

    /// Observation périodique (minuterie existante, 100 ms) :
    /// capture différée après sortie plein écran/maximisé,
    /// suivi du déplacement du carré, retour au carré si le
    /// système a maximisé la fenêtre musique. Réduit ou
    /// plein écran : aucune observation fiable, on attend.
    pub fn poll(&mut self, ctx: &WindowContext) -> Transition {
        if ctx.minimized {
            return Transition::none();
        }
        if self.pending {
            self.pending_polls += 1;
            if self.pending_polls > MAX_PENDING_POLLS {
                // Le système n'a pas rendu la fenêtre : abandon
                // honnête, grande fenêtre conservée, jamais un
                // carré imposé sur une géométrie inconnue.
                self.active = false;
                self.origin = None;
                self.pending = false;
                self.playlist_expanded = false;
                self.playlist_drag = None;
                self.saved = None;
                return Transition::act(
                    WindowAction::None,
                    Some("Mode musique abandonné : la fenêtre n'a pas quitté le plein écran"),
                );
            }
            if ctx.fullscreen {
                if self.pending_stage < 1 {
                    self.pending_stage = 1;
                    return Transition::act(WindowAction::LeaveFullscreen, None);
                }
                return Transition::none();
            }
            if ctx.maximized {
                if self.pending_stage < 2 {
                    self.pending_stage = 2;
                    return Transition::act(WindowAction::LeaveMaximized, None);
                }
                return Transition::none();
            }
            // Fenêtre restaurée par le système, géométrie
            // stable sur deux observations (animation de
            // sortie terminée) : c'est la géométrie exacte
            // d'avant (maximisé mémorisé si on en sortait,
            // pour y revenir à la sortie).
            let current = ctx.current.sanitized();
            let stable = self.pending_last_rect.is_some_and(|last| {
                (last.x - current.x).abs() <= 1.0
                    && (last.y - current.y).abs() <= 1.0
                    && (last.w - current.w).abs() <= 1.0
                    && (last.h - current.h).abs() <= 1.0
            });
            if stable {
                self.pending_stable += 1;
            } else {
                self.pending_last_rect = Some(current);
                self.pending_stable = 0;
                return Transition::none();
            }
            if self.pending_stable < 1 {
                return Transition::none();
            }
            self.pending_last_rect = None;
            self.pending_stable = 0;
            if self.saved.is_none() {
                self.saved = Some(SavedWindow {
                    rect: ctx.current.sanitized(),
                    maximized: self.pending_stage >= 2,
                    was_media_window: true,
                });
            }
            self.pending = false;
            self.settled = false;
            let rect = music_rect(ctx.work);
            self.music_rect = Some(rect);
            return Transition::act_animated(WindowAction::MusicSquare(rect), None);
        }
        if self.active && !self.mini {
            if ctx.fullscreen {
                // Plein écran forcé de l'extérieur (raccourci
                // système) : ne pas lutter, la sortie du plein
                // écran repassera ici et recadrera en carré.
                self.settled = false;
                return Transition::none();
            }
            if ctx.maximized {
                self.settled = false;
                return Transition::act(WindowAction::LeaveMaximized, None);
            }
            if self.playlist_expanded && ctx.current.is_expanded_music(self.size) {
                // Dépliée posée : suivre ses déplacements, le
                // carré mémorisé est son haut (pochette).
                self.settled = true;
                let current = ctx.current.sanitized();
                self.playlist_shown_h = (current.h - self.size)
                    .round()
                    .clamp(0.0, MUSIC_PLAYLIST_MAX_H);
                self.music_rect =
                    Some(WindowRect::new(current.x, current.y, self.size, self.size));
            } else if !self.playlist_expanded && ctx.current.is_square_music(self.size) {
                // Carré posé : suivre ses déplacements pour
                // que mini et retour partent du bon endroit.
                self.settled = true;
                self.music_rect = Some(ctx.current.sanitized());
            } else if self.settled && self.playlist_drag.is_none() {
                // Taille changée de l'extérieur alors que la
                // présentation était posée (redimensionnable
                // coupé, donc geste système) : recadrer une
                // fois dans la même présentation.
                self.settled = false;
                let square = self.music_rect.unwrap_or_else(|| music_rect(ctx.work));
                if self.playlist_expanded {
                    let rect = expanded_rect(self.size, square, ctx.work, self.playlist_h);
                    self.playlist_shown_h = rect.h - self.size;
                    self.music_rect =
                        Some(WindowRect::new(rect.x, rect.y, self.size, self.size));
                    return Transition::act(WindowAction::MusicPlaylist(rect), None);
                }
                let rect = clamp_into(square, ctx.work);
                self.music_rect = Some(rect);
                return Transition::act(WindowAction::MusicSquare(rect), None);
            }
        }
        Transition::none()
    }
}

/// Titre/artiste/album affichés en musique, composés depuis
/// les métadonnées libmpv (`metadata/by-key/…`) et le titre
/// de repli (nom de fichier propre). Textes du fichier
/// nettoyés comme les menus (contrôles et marques de
/// direction retirés, 80 caractères) : un tag hostile ne
/// casse ni l'affichage ni la fenêtre.
/// Phase affichée du défilement du titre musique :
/// pause lisible de 30 % à chaque extrémité, puis
/// glissement de 40 % adouci aux deux bouts. Sur un
/// aller de 12 s, le début reste entier 3,6 s, le titre
/// glisse 4,8 s et la fin reste entière 3,6 s (tests
/// écran 22-23 déc. : début coupé en pleine course).
/// Miroir exact de l'expression Slint du titre ; entrée
/// aberrante bornée, jamais de saut.
pub fn music_title_marquee_phase(phase: f32) -> f32 {
    if !phase.is_finite() {
        return 0.0;
    }
    let s = ((phase.clamp(0.0, 1.0) - 0.30) / 0.40).clamp(0.0, 1.0);
    s * s * (3.0 - 2.0 * s)
}

/// Avance la phase du titre musique du temps réel
/// écoulé depuis le tick précédent, plafonné à 100 ms :
/// un tick en retard sous charge avance d'autant (aucune
/// dérive du pas fixe supposé), mais un gel ou un
/// blocage ne fait jamais sauter le titre à la reprise.
/// Réflexion aux extrémités sans perdre le dépassement.
/// Le survol et le focus ne touchent ni la phase ni le
/// sens : le minuteur Slint s'arrête, son horloge est
/// réarmée au gel comme au dégel, puis le défilement
/// reprend exactement où le titre était gelé. Entrées
/// aberrantes bornées, sens toujours ±1.
pub fn music_title_marquee_step(
    phase: f32,
    direction: f32,
    elapsed_ms: f32,
) -> (f32, f32) {
    let phase = if phase.is_finite() {
        phase.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let direction = if direction < 0.0 { -1.0 } else { 1.0 };
    let elapsed_ms = if elapsed_ms.is_finite() {
        elapsed_ms.clamp(0.0, 100.0)
    } else {
        0.0
    };
    let next = phase + direction * (elapsed_ms / 12_000.0);
    if next >= 1.0 {
        ((2.0 - next).clamp(0.0, 1.0), -1.0)
    } else if next <= 0.0 {
        ((-next).clamp(0.0, 1.0), 1.0)
    } else {
        (next, direction)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MusicInfo {
    pub title: String,
    /// « Artiste — Album », artiste seul, album seul, ou
    /// vide si les tags ne disent rien (jamais inventé).
    pub subtitle: String,
}

pub fn music_info(
    tag_title: Option<&str>,
    tag_artist: Option<&str>,
    tag_album_artist: Option<&str>,
    tag_album: Option<&str>,
    fallback_title: &str,
) -> MusicInfo {
    let clean = |v: Option<&str>| v.and_then(clean_menu_label);
    let title = clean(tag_title)
        .or_else(|| file_menu_label(fallback_title))
        .or_else(|| clean_menu_label(fallback_title))
        .unwrap_or_else(|| "Sans titre".to_string());
    let artist = clean(tag_artist).or_else(|| clean(tag_album_artist));
    let album = clean(tag_album);
    let subtitle = match (artist, album) {
        (Some(artist), Some(album)) if artist != album => {
            format!("{artist} — {album}")
        }
        (Some(artist), _) => artist,
        (None, Some(album)) => album,
        (None, None) => String::new(),
    };
    MusicInfo { title, subtitle }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: WindowRect = WindowRect { x: 0.0, y: 0.0, w: 1360.0, h: 1040.0 };
    const FILM: WindowRect = WindowRect { x: 320.0, y: 180.0, w: 1280.0, h: 720.0 };
    const WELCOME: WindowRect = WindowRect { x: 680.0, y: 300.0, w: 560.0, h: 440.0 };

    fn ctx(current: WindowRect) -> WindowContext {
        WindowContext {
            current,
            work: WORK,
            fullscreen: false,
            maximized: false,
            minimized: false,
        }
    }

    fn square(transition: Transition) -> WindowRect {
        match transition.action {
            WindowAction::MusicSquare(rect) => rect,
            other => panic!("carré attendu, reçu {other:?}"),
        }
    }

    #[test]
    fn titre_musique_pause_aux_extremites() {
        // Pause au début et à la fin, glissement au centre.
        assert_eq!(music_title_marquee_phase(0.0), 0.0);
        assert_eq!(music_title_marquee_phase(0.30), 0.0);
        assert!((music_title_marquee_phase(0.5) - 0.5).abs() < 0.001);
        assert!((music_title_marquee_phase(0.70) - 1.0).abs() < 0.001);
        assert_eq!(music_title_marquee_phase(1.0), 1.0);
        assert_eq!(music_title_marquee_phase(f32::NAN), 0.0);
        assert_eq!(music_title_marquee_phase(-1.0), 0.0);
        assert_eq!(music_title_marquee_phase(2.0), 1.0);
        // Pas du minuteur et réflexion sans perte, base
        // de la pause au survol : phase et sens gelés
        // pendant le survol, reprise exacte ensuite.
        let (phase, sens) = music_title_marquee_step(0.5, 1.0, 16.0);
        assert!((phase - (0.5 + 16.0 / 12_000.0)).abs() < 0.000_01);
        assert_eq!(sens, 1.0);
        let (phase, sens) = music_title_marquee_step(0.999, 1.0, 32.0);
        assert!((phase - (2.0 - (0.999 + 32.0 / 12_000.0))).abs() < 0.000_01);
        assert_eq!(sens, -1.0);
        let (phase, sens) = music_title_marquee_step(0.001, -1.0, 32.0);
        assert!((phase - (32.0 / 12_000.0 - 0.001)).abs() < 0.000_01);
        assert_eq!(sens, 1.0);
        assert_eq!(music_title_marquee_step(f32::NAN, 0.0, f32::NAN), (0.0, 1.0));
        // Temps réel : un tick arrivé après 48 ms avance
        // de 48 ms (pas de dérive), un blocage de 500 ms
        // est plafonné à 100 ms (pas de saut visible).
        let (phase, sens) = music_title_marquee_step(0.5, 1.0, 48.0);
        assert!((phase - (0.5 + 48.0 / 12_000.0)).abs() < 0.000_01);
        assert_eq!(sens, 1.0);
        let (phase, _) = music_title_marquee_step(0.5, 1.0, 500.0);
        assert!((phase - (0.5 + 100.0 / 12_000.0)).abs() < 0.000_01);
        let (phase, _) = music_title_marquee_step(0.5, -1.0, -20.0);
        assert_eq!(phase, 0.5);
        // Miroir Slint : mêmes bornes, titre élargi et
        // police réduite pour tenir sans défilement quand
        // le dépassement est faible.
        let ui = include_str!("../ui/app.slint").replace("\r\n", "\n");
        for requis in [
            "(root.music-marquee - 0.30) / 0.40",
            "root.music-marquee-s * root.music-marquee-s",
            "x: 8px * root.k; width: parent.width - 16px * root.k;",
            "font-size: 12px * root.k; font-weight: 700;",
            // Redémarrage au début à chaque nouveau titre
            // et à l'entrée en musique, jamais pris en
            // pleine course (test écran 23 déc.).
            "changed music-title => {",
            "changed animations-enabled => {",
            "root.music-marquee-direction = 1;",
            // Cycle 12 s piloté par phase : pause 3,6 s à
            // chaque bout, glissement 4,8 s, gel exact au
            // survol du titre et reprise dans le même sens.
            "interval: 16ms;",
            "root.animations-enabled && root.music-mode",
            "&& !root.music-marquee-hover",
            // Équivalent clavier : Tab atteint le titre,
            // le focus gèle le défilement, Échap rend le
            // focus au lecteur, anneau accent visible.
            "property <bool> music-marquee-focus: false;",
            "&& !root.music-marquee-focus;",
            "music-marquee-focus-scope := FocusScope {",
            "root.music-marquee-focus = self.has-focus;",
            "border-color: Palette.panda-accent;",
            "Title scrolling pauses while focused.",
            // Pas au temps réel écoulé, plafonné : ni
            // dérive sous charge, ni saut après un gel.
            "property <duration> music-marquee-last: 0ms;",
            "let now = animation-tick();",
            "let elapsed-ms = min(100, max(0,",
            "(now - root.music-marquee-last) / 1ms));",
            "root.music-marquee-last = now;",
            "* (elapsed-ms / 12000);",
            "changed music-marquee-hover => {",
            "changed music-marquee-focus => {",
            "music-marquee-touch := TouchArea {",
            "y: 0; height: 22px * root.k;",
            "root.music-marquee-hover = self.has-hover;",
            // Fondus seulement du côté coupé : rien à
            // gauche en phase 0, rien à droite en phase 1.
            "? min(1, root.music-marquee-display * 4) : 0;",
            "? min(1, (1 - root.music-marquee-display) * 4) : 0;",
        ] {
            assert!(ui.contains(requis), "titre musique absent : {requis}");
        }
        assert!(!ui.contains("music-marquee-armed"));
        assert!(!ui.contains("animate music-marquee"));
        assert!(!ui.contains("(16 / 12000)"));
    }

    #[test]
    fn manuel_carre_300_puis_retour_exact() {
        let mut music = MusicMode::new();
        let rect = square(music.toggle_manual(true, false, &ctx(FILM)));
        assert_eq!((rect.w, rect.h), (300.0, 300.0));
        // Ancré bas-droite de la zone de travail, marge 16.
        assert_eq!((rect.x, rect.y), (1360.0 - 16.0 - 300.0, 1040.0 - 16.0 - 300.0));
        assert!(music.is_active());
        assert!(music.effective_always_on_top(false));
        assert!(!music.window_spec().resizable);
        assert_eq!(music.window_spec().min_w, 300.0);
        let back = music.toggle_manual(true, false, &ctx(rect));
        assert_eq!(
            back.action,
            WindowAction::Restore { rect: FILM, maximized: false }
        );
        assert!(!music.is_active());
        assert!(!music.effective_always_on_top(false));
        assert!(music.effective_always_on_top(true));
        assert!(music.window_spec().resizable);
    }

    #[test]
    fn carre_proportionnel_1920_titre_et_playlist_suivent() {
        // Bureau réel de Redouane : carré 422 (22 % de
        // 1920), playlist dépliée même largeur, mini
        // suspendu même largeur sans saut latéral.
        let mut ctx1920 = ctx(FILM);
        ctx1920.work = WindowRect::new(0.0, 0.0, 1920.0, 1040.0);
        let mut music = MusicMode::new();
        let rect = square(music.on_media(true, false, &ctx1920));
        assert_eq!((rect.w, rect.h), (422.0, 422.0));
        assert_eq!(music.size(), 422.0);
        assert_eq!(music.window_spec().min_w, 422.0);
        let open = expanded(music.sync_playlist(true, &ctx1920));
        assert_eq!((open.w, open.h), (422.0, 722.0));
        // Marge basse = playlist 300 + zone basse 96 × 422/300.
        assert!((music.bottom_margin_ratio(false) - 435.04 / 722.0).abs() < 0.001);
        let mini = music.toggle_mini(&ctx1920);
        assert_eq!(
            mini.action,
            WindowAction::Mini(WindowRect::new(open.x, open.y, 422.0, 281.0))
        );
    }

    #[test]
    fn petit_ecran_logique_carre_borne_zone_reelle() {
        // Zone réelle plus petite que 300 sur un axe : aucun
        // bureau inventé, carré et contraintes bornés dedans,
        // mini suspendu proportionnel, retour exact gardé.
        let mut small = ctx(WindowRect::new(0.0, 0.0, 280.0, 600.0));
        small.work = WindowRect::new(100.0, 50.0, 280.0, 600.0);
        let mut music = MusicMode::new();
        let rect = square(music.on_media(true, false, &small));
        assert_eq!(rect, WindowRect::new(100.0, 354.0, 280.0, 280.0));
        assert_eq!(music.size(), 280.0);
        assert_eq!(music.window_spec().min_w, 280.0);
        assert!((music.bottom_margin_ratio(false) - 96.0 / 300.0).abs() < 0.001);
        let mini = music.toggle_mini(&ctx(rect));
        assert_eq!(
            mini.action,
            WindowAction::Mini(WindowRect::new(100.0, 354.0, 280.0, 187.0))
        );
        assert_eq!(music.bottom_margin_ratio(false), 0.0);
        let back = music.toggle_mini(&ctx(WindowRect::new(100.0, 354.0, 280.0, 187.0)));
        assert_eq!(back.action, WindowAction::MusicSquare(rect));
        // Zone basse réelle : même borne sur la hauteur.
        let mut low = ctx(FILM);
        low.work = WindowRect::new(-200.0, 30.0, 1920.0, 260.0);
        let mut music = MusicMode::new();
        let rect = square(music.on_media(true, false, &low));
        assert_eq!((rect.w, rect.h), (260.0, 260.0));
        assert!(rect.x >= -200.0 && rect.y >= 30.0);
        assert!(rect.x + rect.w <= 1720.0 && rect.y + rect.h <= 290.0);
    }

    #[test]
    fn mp3_auto_depuis_accueil_puis_film_en_taille_film() {
        let mut music = MusicMode::new();
        let rect = square(music.on_media(true, false, &ctx(WELCOME)));
        assert_eq!((rect.w, rect.h), (300.0, 300.0));
        // Morceau suivant : rien ne bouge.
        assert_eq!(music.on_media(true, true, &ctx(rect)).action, WindowAction::None);
        // Film suivant : fenêtre film par défaut, pas l'accueil.
        let back = music.on_media(false, true, &ctx(rect));
        match back.action {
            WindowAction::Restore { rect, maximized } => {
                assert_eq!((rect.w, rect.h), (1280.0, 720.0));
                assert!(!maximized);
                assert!(rect.x >= 0.0 && rect.y >= 0.0);
                assert!(rect.x + rect.w <= WORK.w && rect.y + rect.h <= WORK.h);
            }
            other => panic!("restauration attendue, reçu {other:?}"),
        }
        assert!(!music.is_active());
    }

    #[test]
    fn mp3_auto_depuis_film_puis_film_retour_exact() {
        let mut music = MusicMode::new();
        let rect = square(music.on_media(true, true, &ctx(FILM)));
        let back = music.on_media(false, true, &ctx(rect));
        assert_eq!(
            back.action,
            WindowAction::Restore { rect: FILM, maximized: false }
        );
    }

    #[test]
    fn sortie_manuelle_mp3_retour_exact_et_refus_respecte() {
        let mut music = MusicMode::new();
        let rect = square(music.on_media(true, false, &ctx(WELCOME)));
        let back = music.toggle_manual(true, true, &ctx(rect));
        assert_eq!(
            back.action,
            WindowAction::Restore { rect: WELCOME, maximized: false }
        );
        // Morceau suivant : pas de réentrée automatique.
        assert_eq!(
            music.on_media(true, true, &ctx(WELCOME)).action,
            WindowAction::None
        );
        assert!(!music.is_active());
        // Un film réarme l'automatique pour le MP3 d'après.
        assert_eq!(music.on_media(false, true, &ctx(FILM)).action, WindowAction::None);
        let rect = square(music.on_media(true, true, &ctx(FILM)));
        assert_eq!((rect.w, rect.h), (300.0, 300.0));
    }

    #[test]
    fn manuel_sur_film_survit_au_film_suivant() {
        let mut music = MusicMode::new();
        let rect = square(music.toggle_manual(true, false, &ctx(FILM)));
        assert_eq!(music.on_media(false, true, &ctx(rect)).action, WindowAction::None);
        assert_eq!(music.on_media(true, true, &ctx(rect)).action, WindowAction::None);
        assert!(music.is_active());
        // Sortie manuelle pendant le morceau : retour exact,
        // et refus automatique ensuite.
        let back = music.toggle_manual(true, true, &ctx(rect));
        assert_eq!(
            back.action,
            WindowAction::Restore { rect: FILM, maximized: false }
        );
        assert_eq!(music.on_media(true, true, &ctx(FILM)).action, WindowAction::None);
    }

    #[test]
    fn mini_suspend_la_musique_et_revient_au_carre_exact() {
        let mut music = MusicMode::new();
        let rect = square(music.toggle_manual(true, false, &ctx(FILM)));
        // Carré déplacé par l'utilisateur, observé par poll.
        let moved = WindowRect::new(100.0, 120.0, 300.0, 300.0);
        assert_eq!(music.poll(&ctx(moved)).action, WindowAction::None);
        let mini = music.toggle_mini(&ctx(moved));
        assert_eq!(
            mini.action,
            WindowAction::Mini(WindowRect::new(100.0, 120.0, 300.0, 200.0))
        );
        assert!(music.is_active() && music.is_mini());
        assert!(music.effective_always_on_top(false));
        assert!(music.window_spec().resizable);
        // Morceau suivant en mini suspendu : rien ne bouge.
        assert_eq!(
            music.on_media(true, true, &ctx(WindowRect::new(100.0, 120.0, 300.0, 200.0))).action,
            WindowAction::None
        );
        let back = music.toggle_mini(&ctx(WindowRect::new(100.0, 120.0, 300.0, 200.0)));
        assert_eq!(back.action, WindowAction::MusicSquare(moved));
        assert!(music.is_active() && !music.is_mini());
        let _ = rect;
    }

    #[test]
    fn mini_depuis_carre_juste_deplace_sans_poll() {
        // Carré déplacé puis mini immédiat, avant le poll de
        // suivi : le mini part de la position réelle et le
        // retour vise ce carré-là, pas l'ancien.
        let mut music = MusicMode::new();
        square(music.toggle_manual(true, false, &ctx(FILM)));
        let moved = WindowRect::new(240.0, 260.0, 300.0, 300.0);
        let mini = music.toggle_mini(&ctx(moved));
        assert_eq!(
            mini.action,
            WindowAction::Mini(WindowRect::new(240.0, 260.0, 300.0, 200.0))
        );
        let back = music.toggle_mini(&ctx(WindowRect::new(240.0, 260.0, 300.0, 200.0)));
        assert_eq!(back.action, WindowAction::MusicSquare(moved));
    }

    #[test]
    fn film_suivant_en_mini_suspendu_garde_le_mini() {
        let mut music = MusicMode::new();
        let rect = square(music.on_media(true, true, &ctx(FILM)));
        music.toggle_mini(&ctx(rect));
        let mini_rect = WindowRect::new(rect.x, rect.y, 300.0, 200.0);
        // Film suivant : mini conservé, musique éteinte,
        // sortie du mini vers la fenêtre film exacte.
        assert_eq!(music.on_media(false, true, &ctx(mini_rect)).action, WindowAction::None);
        assert!(!music.is_active() && music.is_mini());
        let back = music.toggle_mini(&ctx(mini_rect));
        assert_eq!(
            back.action,
            WindowAction::Restore { rect: FILM, maximized: false }
        );
    }

    #[test]
    fn mini_normal_retour_exact_et_musique_depuis_mini() {
        let mut music = MusicMode::new();
        let mini = music.toggle_mini(&ctx(FILM));
        assert_eq!(
            mini.action,
            WindowAction::Mini(WindowRect::new(FILM.x, FILM.y, 300.0, 200.0))
        );
        let back = music.toggle_mini(&ctx(WindowRect::new(FILM.x, FILM.y, 300.0, 200.0)));
        assert_eq!(
            back.action,
            WindowAction::Restore { rect: FILM, maximized: false }
        );
        // Mini puis musique manuelle : retour d'avant le mini.
        music.toggle_mini(&ctx(FILM));
        let rect = square(music.toggle_manual(
            true,
            false,
            &ctx(WindowRect::new(FILM.x, FILM.y, 300.0, 200.0)),
        ));
        assert!(!music.is_mini());
        let back = music.toggle_manual(true, false, &ctx(rect));
        assert_eq!(
            back.action,
            WindowAction::Restore { rect: FILM, maximized: false }
        );
    }

    #[test]
    fn plein_ecran_differe_capture_puis_carre_et_retour() {
        let mut music = MusicMode::new();
        let mut fs_ctx = ctx(WindowRect::new(0.0, 0.0, 1920.0, 1080.0));
        fs_ctx.fullscreen = true;
        let enter = music.toggle_manual(true, false, &fs_ctx);
        assert_eq!(enter.action, WindowAction::LeaveFullscreen);
        assert!(music.is_active());
        // Encore plein écran : attente sans répéter la demande.
        assert_eq!(music.poll(&fs_ctx).action, WindowAction::None);
        // Fenêtre restaurée par le système : capture exacte
        // après deux observations stables, puis carré,
        // jamais la géométrie plein écran gardée.
        assert_eq!(music.poll(&ctx(FILM)).action, WindowAction::None);
        let rect = square(music.poll(&ctx(FILM)));
        assert_eq!((rect.w, rect.h), (300.0, 300.0));
        let back = music.toggle_manual(true, false, &ctx(rect));
        assert_eq!(
            back.action,
            WindowAction::Restore { rect: FILM, maximized: false }
        );
    }

    #[test]
    fn maximise_differe_et_retour_maximise() {
        let mut music = MusicMode::new();
        let mut max_ctx = ctx(WindowRect::new(0.0, 0.0, 1920.0, 1040.0));
        max_ctx.maximized = true;
        assert_eq!(
            music.on_media(true, true, &max_ctx).action,
            WindowAction::LeaveMaximized
        );
        assert_eq!(music.poll(&ctx(FILM)).action, WindowAction::None);
        let rect = square(music.poll(&ctx(FILM)));
        let back = music.on_media(false, true, &ctx(rect));
        assert_eq!(
            back.action,
            WindowAction::Restore { rect: FILM, maximized: true }
        );
    }

    #[test]
    fn annulation_pendant_differe_sans_saut() {
        let mut music = MusicMode::new();
        let mut fs_ctx = ctx(WindowRect::new(0.0, 0.0, 1920.0, 1080.0));
        fs_ctx.fullscreen = true;
        music.toggle_manual(true, false, &fs_ctx);
        let back = music.toggle_manual(true, false, &ctx(FILM));
        assert_eq!(back.action, WindowAction::None);
        assert!(!music.is_active());
        assert_eq!(music.poll(&ctx(FILM)).action, WindowAction::None);
    }

    #[test]
    fn differe_borne_abandon_honnete() {
        let mut music = MusicMode::new();
        let mut fs_ctx = ctx(WindowRect::new(0.0, 0.0, 1920.0, 1080.0));
        fs_ctx.fullscreen = true;
        music.on_media(true, true, &fs_ctx);
        let mut last = Transition::none();
        for _ in 0..=MAX_PENDING_POLLS {
            last = music.poll(&fs_ctx);
        }
        assert!(!music.is_active());
        assert!(last.notice.is_some());
    }

    #[test]
    fn capture_differee_ignore_geometrie_intermediaire() {
        // Animation de sortie plein écran : une taille
        // intermédiaire observée une fois ne doit pas être
        // mémorisée comme fenêtre d'avant.
        let mut music = MusicMode::new();
        let mut fs_ctx = ctx(WindowRect::new(0.0, 0.0, 1920.0, 1080.0));
        fs_ctx.fullscreen = true;
        music.toggle_manual(true, false, &fs_ctx);
        let intermediate = WindowRect::new(100.0, 80.0, 1600.0, 900.0);
        assert_eq!(music.poll(&ctx(intermediate)).action, WindowAction::None);
        assert_eq!(music.poll(&ctx(FILM)).action, WindowAction::None);
        let rect = square(music.poll(&ctx(FILM)));
        let back = music.toggle_manual(true, false, &ctx(rect));
        assert_eq!(
            back.action,
            WindowAction::Restore { rect: FILM, maximized: false }
        );
    }

    #[test]
    fn fermeture_oublie_tout() {
        let mut music = MusicMode::new();
        let rect = square(music.on_media(true, true, &ctx(FILM)));
        music.toggle_mini(&ctx(rect));
        assert_eq!(music.on_close().action, WindowAction::Welcome);
        assert!(!music.is_active() && !music.is_mini());
        assert!(!music.effective_always_on_top(false));
        // Réouverture MP3 depuis l'accueil : automatique à
        // nouveau, aucun refus fantôme.
        let rect = square(music.on_media(true, false, &ctx(WELCOME)));
        assert_eq!((rect.w, rect.h), (300.0, 300.0));
    }

    #[test]
    fn mini_refuse_plein_ecran_et_maximise() {
        let mut music = MusicMode::new();
        let mut fs_ctx = ctx(FILM);
        fs_ctx.fullscreen = true;
        let refused = music.toggle_mini(&fs_ctx);
        assert_eq!(refused.action, WindowAction::None);
        assert!(refused.notice.is_some());
        assert!(!music.is_mini());
        let mut max_ctx = ctx(FILM);
        max_ctx.maximized = true;
        assert_eq!(music.toggle_mini(&max_ctx).action, WindowAction::None);
    }

    #[test]
    fn maximise_externe_recadre_au_carre() {
        let mut music = MusicMode::new();
        let rect = square(music.toggle_manual(true, false, &ctx(FILM)));
        assert_eq!(music.poll(&ctx(rect)).action, WindowAction::None);
        let mut max_ctx = ctx(WindowRect::new(0.0, 0.0, 1920.0, 1040.0));
        max_ctx.maximized = true;
        assert_eq!(music.poll(&max_ctx).action, WindowAction::LeaveMaximized);
        // Restauré au carré par le système : suivi normal.
        assert_eq!(music.poll(&ctx(rect)).action, WindowAction::None);
        assert!(music.is_active());
    }

    #[test]
    fn geometries_aberrantes_assainies() {
        let mut music = MusicMode::new();
        let bad = WindowRect::new(f32::NAN, f32::INFINITY, -5.0, 0.0);
        let mut bad_ctx = ctx(bad);
        bad_ctx.work = WindowRect::new(f32::NAN, 0.0, 0.0, -1.0);
        let rect = square(music.toggle_manual(true, false, &bad_ctx));
        assert!(rect.x.is_finite() && rect.y.is_finite());
        // Zone aberrante : repli 1920×1080, donc carré 422.
        assert_eq!((rect.w, rect.h), (422.0, 422.0));
        let back = music.toggle_manual(true, false, &ctx(rect));
        match back.action {
            WindowAction::Restore { rect, .. } => {
                assert!(rect.w >= 80.0 && rect.h >= 80.0);
            }
            other => panic!("restauration attendue, reçu {other:?}"),
        }
    }

    #[test]
    fn infos_musique_tags_et_replis() {
        let info = music_info(
            Some("  Blue   in Green "),
            Some("Miles Davis"),
            None,
            Some("Kind of Blue"),
            "01 - blue.mp3",
        );
        assert_eq!(info.title, "Blue in Green");
        assert_eq!(info.subtitle, "Miles Davis — Kind of Blue");
        // Artiste d'album en repli, album seul, rien du tout.
        assert_eq!(
            music_info(None, None, Some("Artiste Album"), None, "x.mp3").subtitle,
            "Artiste Album"
        );
        assert_eq!(
            music_info(None, None, None, Some("Album Seul"), "x.mp3").subtitle,
            "Album Seul"
        );
        let bare = music_info(None, Some("  "), None, None, "Mon.Morceau_final.mp3");
        assert_eq!(bare.title, "Mon Morceau final");
        assert_eq!(bare.subtitle, "");
        assert_eq!(music_info(None, None, None, None, "").title, "Sans titre");
    }

    #[test]
    fn infos_musique_tags_hostiles_nettoyes() {
        let long = "A".repeat(300);
        let info = music_info(
            Some("\u{202e}Titre\u{0007} piégé"),
            Some(&long),
            None,
            Some("Album\u{feff}"),
            "x.mp3",
        );
        assert!(!info.title.contains('\u{202e}'));
        assert!(!info.title.contains('\u{0007}'));
        assert!(info.subtitle.chars().count() <= 80 + 3 + 80);
        assert!(!info.subtitle.contains('\u{feff}'));
    }

    fn expanded(transition: Transition) -> WindowRect {
        match transition.action {
            WindowAction::MusicPlaylist(rect) => rect,
            other => panic!("dépliée attendue, reçu {other:?}"),
        }
    }

    #[test]
    fn playlist_depliee_300x600_ancrage_bas_droit_puis_repli() {
        let mut music = MusicMode::new();
        let rect = square(music.toggle_manual(true, false, &ctx(FILM)));
        // Carré ancré bas-droite : déplier grandit vers le
        // haut, bas du carré conservé, liste 300 dessous.
        let open = expanded(music.sync_playlist(true, &ctx(rect)));
        assert_eq!((open.w, open.h), (300.0, 600.0));
        assert_eq!(open.x, rect.x);
        assert_eq!(open.y + open.h, rect.y + rect.h);
        assert!(music.playlist_expanded());
        // Réconcilier sans changement : aucun saut.
        assert_eq!(music.sync_playlist(true, &ctx(open)).action, WindowAction::None);
        // Replier : carré du haut conservé (pochette immobile).
        let closed = square(music.sync_playlist(false, &ctx(open)));
        assert_eq!((closed.x, closed.y, closed.w, closed.h), (open.x, open.y, 300.0, 300.0));
        assert!(!music.playlist_expanded());
        // Sortie musique ensuite : retour exact d'origine.
        let back = music.toggle_manual(true, false, &ctx(closed));
        assert_eq!(back.action, WindowAction::Restore { rect: FILM, maximized: false });
    }

    #[test]
    fn playlist_depliee_grandit_vers_le_bas_si_place() {
        let mut music = MusicMode::new();
        let rect = square(music.toggle_manual(true, false, &ctx(FILM)));
        // Carré déplacé en haut : déplier vers le bas,
        // pochette immobile.
        let moved = WindowRect::new(100.0, 50.0, 300.0, 300.0);
        assert_eq!(music.poll(&ctx(rect)).action, WindowAction::None);
        assert_eq!(music.poll(&ctx(moved)).action, WindowAction::None);
        let open = expanded(music.sync_playlist(true, &ctx(moved)));
        assert_eq!((open.x, open.y, open.w, open.h), (100.0, 50.0, 300.0, 600.0));
        // Dépliée déplacée puis repliée : carré suit le haut.
        let open_moved = WindowRect::new(200.0, 80.0, 300.0, 600.0);
        assert_eq!(music.poll(&ctx(open)).action, WindowAction::None);
        assert_eq!(music.poll(&ctx(open_moved)).action, WindowAction::None);
        let closed = square(music.sync_playlist(false, &ctx(open_moved)));
        assert_eq!((closed.x, closed.y), (200.0, 80.0));
    }

    #[test]
    fn playlist_depliee_survit_mini_et_meurt_sortie() {
        let mut music = MusicMode::new();
        let rect = square(music.toggle_manual(true, false, &ctx(FILM)));
        let open = expanded(music.sync_playlist(true, &ctx(rect)));
        // Mini depuis dépliée : 300×200 au haut, retour déplié.
        let mini = music.toggle_mini(&ctx(open));
        match mini.action {
            WindowAction::Mini(r) => assert_eq!((r.x, r.y, r.w, r.h), (open.x, open.y, 300.0, 200.0)),
            other => panic!("mini attendu, reçu {other:?}"),
        }
        // Réconcilier pendant le mini : rien ne bouge.
        assert_eq!(music.sync_playlist(false, &ctx(open)).action, WindowAction::None);
        let back = expanded(music.toggle_mini(&ctx(WindowRect::new(open.x, open.y, 300.0, 200.0))));
        assert_eq!((back.w, back.h), (300.0, 600.0));
        // Sortie musique dépliée : retour exact, état oublié.
        let out = music.toggle_manual(true, false, &ctx(back));
        assert_eq!(out.action, WindowAction::Restore { rect: FILM, maximized: false });
        assert!(!music.playlist_expanded());
        // Hors musique, sync est inerte.
        assert_eq!(music.sync_playlist(true, &ctx(FILM)).action, WindowAction::None);
    }

    #[test]
    fn playlist_depliee_ecran_bas_bornee() {
        let mut music = MusicMode::new();
        let rect = square(music.toggle_manual(true, false, &ctx(FILM)));
        let mut low = ctx(rect);
        low.work = WindowRect::new(0.0, 0.0, 1280.0, 520.0);
        let open = expanded(music.sync_playlist(true, &low));
        // Écran bas : hauteur bornée à la zone, jamais hors écran.
        assert_eq!(open.h, 520.0);
        assert!(open.y >= 0.0 && open.y + open.h <= 520.0);
        assert_eq!(expanded_height_for(384.0, 1040.0, 300.0), 684.0);
        assert_eq!(expanded_height_for(384.0, 520.0, 300.0), 520.0);
        assert_eq!(expanded_height_for(384.0, f32::NAN, 300.0), 684.0);
        assert_eq!(expanded_height_for(384.0, 1040.0, 450.0), 834.0);
        assert_eq!(expanded_height_for(384.0, 1040.0, 5000.0), 1040.0);
    }

    /// Musique dépliée au défaut, ancrée bas-droite :
    /// carré (1604,724), dépliée (1604,424,300,600).
    fn expanded_music() -> (MusicMode, WindowRect) {
        let mut music = MusicMode::new();
        let rect = square(music.toggle_manual(true, false, &ctx(FILM)));
        let open = expanded(music.sync_playlist(true, &ctx(rect)));
        (music, open)
    }

    #[test]
    fn hauteur_playlist_bornes_et_assainissement() {
        assert_eq!(playlist_height(300.0), 300.0);
        assert_eq!(playlist_height(50.0), 200.0);
        assert_eq!(playlist_height(5000.0), 2000.0);
        assert_eq!(playlist_height(f32::NAN), 300.0);
        assert_eq!(playlist_height(f32::INFINITY), 300.0);
        assert_eq!(displayed_playlist_height_for(384.0, 450.0, 1040.0), 450.0);
        assert_eq!(displayed_playlist_height_for(384.0, 450.0, 520.0), 136.0);
        assert_eq!(displayed_playlist_height_for(384.0, 450.0, f32::NAN), 450.0);
    }

    #[test]
    fn glisser_bas_grandit_ancrage_bas_puis_persiste() {
        let (mut music, open) = expanded_music();
        assert_eq!((open.x, open.y, open.h), (1044.0, 424.0, 600.0));
        assert!(music.begin_playlist_drag(&ctx(open)));
        // Tirer de 140 vers le bas : le bas resterait sous
        // l'écran, donc il s'ancre au bas de la zone (1040)
        // et le haut monte de 124 seulement (600+140=740,
        // 1040-740=300). Aperçu sans persistance.
        let preview = music.drag_playlist_to(140.0, &ctx(open));
        let rect = expanded(preview.transition);
        assert_eq!((rect.y, rect.h), (300.0, 740.0));
        assert_eq!(rect.y + rect.h, WORK.h);
        assert_eq!(preview.persist, None);
        assert!(!preview.would_hide);
        assert_eq!(music.playlist_shown_height(), 440.0);
        assert_eq!(music.playlist_height(), 300.0);
        // Relâcher au même point : 440 devient la préférence.
        // Le delta interface est mesuré depuis la fenêtre
        // montée (origine 300 au lieu de 424) : 264 en
        // coordonnées fenêtre = 140 écran, correction du
        // modèle, pas de gonflement.
        let end = music.end_playlist_drag(264.0, &ctx(rect));
        let rect = expanded(end.transition);
        assert_eq!((rect.y, rect.h), (300.0, 740.0));
        assert_eq!(end.persist, Some(440.0));
        assert_eq!(music.playlist_height(), 440.0);
        assert!(!music.playlist_dragging());
        // Replier puis redéplier : hauteur restaurée.
        let closed = square(music.sync_playlist(false, &ctx(rect)));
        let reopened = expanded(music.sync_playlist(true, &ctx(closed)));
        assert_eq!(reopened.h, 740.0);
        assert_eq!(reopened.y, closed.y);
        assert_eq!(reopened.y + reopened.h, WORK.h);
    }

    #[test]
    fn glisser_haut_fixe_quand_place_en_bas() {
        let (mut music, open) = expanded_music();
        // Dépliée déplacée en haut d'écran : tirer grandit
        // vers le bas, pochette immobile.
        let moved = WindowRect::new(100.0, 50.0, 300.0, 600.0);
        assert_eq!(music.poll(&ctx(open)).action, WindowAction::None);
        assert_eq!(music.poll(&ctx(moved)).action, WindowAction::None);
        assert!(music.begin_playlist_drag(&ctx(moved)));
        let end = music.end_playlist_drag(100.0, &ctx(moved));
        let rect = expanded(end.transition);
        assert_eq!((rect.x, rect.y, rect.h), (100.0, 50.0, 700.0));
        assert_eq!(end.persist, Some(400.0));
        // Réduire depuis là : haut toujours fixe.
        assert!(music.begin_playlist_drag(&ctx(rect)));
        let end = music.end_playlist_drag(-150.0, &ctx(rect));
        let rect = expanded(end.transition);
        assert_eq!((rect.y, rect.h), (50.0, 550.0));
        assert_eq!(end.persist, Some(250.0));
    }

    #[test]
    fn glisser_plafond_zone_travail() {
        let (mut music, open) = expanded_music();
        assert!(music.begin_playlist_drag(&ctx(open)));
        let end = music.end_playlist_drag(10_000.0, &ctx(open));
        let rect = expanded(end.transition);
        // Toute la zone de travail, jamais au-delà.
        assert_eq!((rect.y, rect.h), (0.0, WORK.h));
        assert_eq!(end.persist, Some(WORK.h - MUSIC_SIZE));
    }

    #[test]
    fn glisser_sous_200_masque_et_garde_preference() {
        let (mut music, open) = expanded_music();
        music.set_playlist_height_pref(380.0);
        // Préférence 380 mais affichage encore 300 : le
        // geste part de l'affiché, le masquage garde 380.
        assert!(music.begin_playlist_drag(&ctx(open)));
        let preview = music.drag_playlist_to(-120.0, &ctx(open));
        assert!(preview.would_hide);
        let rect = expanded(preview.transition);
        // Aperçu plancher 180 visé (300-120), haut fixe.
        assert_eq!((rect.y, rect.h), (open.y, 480.0));
        assert_eq!(preview.persist, None);
        let end = music.end_playlist_drag(-120.0, &ctx(rect));
        let closed = square(end.transition);
        assert_eq!((closed.x, closed.y, closed.h), (open.x, open.y, 300.0));
        assert!(end.close_panel);
        assert_eq!(end.persist, None);
        assert!(!music.playlist_expanded());
        assert_eq!(music.playlist_height(), 380.0);
        // Réouverture : la préférence gardée revient.
        let reopened = expanded(music.sync_playlist(true, &ctx(closed)));
        assert_eq!(reopened.h, 680.0);
    }

    #[test]
    fn glisser_sous_200_puis_remonter_ne_masque_pas() {
        let (mut music, open) = expanded_music();
        assert!(music.begin_playlist_drag(&ctx(open)));
        let preview = music.drag_playlist_to(-150.0, &ctx(open));
        assert!(preview.would_hide);
        // Plancher d'aperçu 160 : la liste ne s'écrase pas.
        assert_eq!(expanded(preview.transition).h, 460.0);
        let preview = music.drag_playlist_to(-50.0, &ctx(open));
        assert!(!preview.would_hide);
        let end = music.end_playlist_drag(-50.0, &ctx(open));
        assert!(!end.close_panel);
        assert_eq!(end.persist, Some(250.0));
        assert!(music.playlist_expanded());
    }

    #[test]
    fn echap_annule_le_glisser_sans_persister() {
        let (mut music, open) = expanded_music();
        assert!(music.begin_playlist_drag(&ctx(open)));
        let preview = music.drag_playlist_to(140.0, &ctx(open));
        let rect = expanded(preview.transition);
        let back = expanded(music.cancel_playlist_drag(&ctx(rect)));
        assert_eq!(back, open);
        assert_eq!(music.playlist_height(), 300.0);
        assert_eq!(music.playlist_shown_height(), 300.0);
        assert!(music.playlist_expanded());
        // Relâchement après Échap : aucun geste fantôme.
        let end = music.end_playlist_drag(140.0, &ctx(open));
        assert_eq!(end.transition.action, WindowAction::None);
        assert_eq!(end.persist, None);
    }

    #[test]
    fn clic_simple_sans_deplacement_ne_change_rien() {
        let (mut music, open) = expanded_music();
        assert!(music.begin_playlist_drag(&ctx(open)));
        let end = music.end_playlist_drag(0.0, &ctx(open));
        assert_eq!(expanded(end.transition), open);
        assert_eq!(end.persist, None);
        assert!(!end.close_panel);
    }

    #[test]
    fn double_clic_et_curseur_accessible() {
        let (mut music, open) = expanded_music();
        // Curseur accessible : valeur absolue bornée.
        let set = music.set_playlist_height(420.0, &ctx(open));
        let rect = expanded(set.transition);
        assert_eq!(rect.h, 720.0);
        assert_eq!(rect.y + rect.h, WORK.h);
        assert_eq!(set.persist, Some(420.0));
        let set = music.set_playlist_height(50.0, &ctx(rect));
        assert_eq!(expanded(set.transition).h, 500.0);
        assert_eq!(set.persist, Some(200.0));
        // Double-clic : retour 300.
        let reset = music.reset_playlist_height(&ctx(rect));
        assert_eq!(expanded(reset.transition).h, 600.0);
        assert_eq!(reset.persist, Some(300.0));
        assert_eq!(music.playlist_height(), 300.0);
    }

    #[test]
    fn hauteur_survit_mini_sortie_et_fermeture() {
        let (mut music, open) = expanded_music();
        let set = music.set_playlist_height(440.0, &ctx(open));
        let rect = expanded(set.transition);
        // Mini depuis déplié puis retour : même hauteur.
        music.toggle_mini(&ctx(rect));
        let back = expanded(music.toggle_mini(&ctx(WindowRect::new(
            rect.x, rect.y, 300.0, 200.0,
        ))));
        assert_eq!(back.h, 740.0);
        // Sortie musique : retour exact fenêtre principale.
        let out = music.toggle_manual(true, false, &ctx(back));
        assert_eq!(out.action, WindowAction::Restore { rect: FILM, maximized: false });
        assert_eq!(music.playlist_height(), 440.0);
        // Fermeture média : préférence gardée, état oublié.
        music.on_close();
        assert_eq!(music.playlist_height(), 440.0);
        assert!(!music.is_active() && !music.playlist_expanded());
    }

    #[test]
    fn ecran_bas_preference_non_ecrasee() {
        let mut music = MusicMode::new();
        music.set_playlist_height_pref(450.0);
        let rect = square(music.toggle_manual(true, false, &ctx(FILM)));
        let mut low = ctx(rect);
        low.work = WindowRect::new(0.0, 0.0, 1280.0, 520.0);
        let open = expanded(music.sync_playlist(true, &low));
        // Affichage borné 220, préférence 450 intacte.
        assert_eq!(open.h, 520.0);
        assert_eq!(music.playlist_shown_height(), 220.0);
        assert_eq!(music.playlist_height(), 450.0);
        // Glisser sur écran bas : session seulement.
        let mut low_open = ctx(open);
        low_open.work = low.work;
        assert!(music.begin_playlist_drag(&low_open));
        let end = music.end_playlist_drag(-20.0, &low_open);
        assert_eq!(expanded(end.transition).h, 500.0);
        assert_eq!(end.persist, None);
        assert_eq!(music.playlist_height(), 450.0);
        // Marge vidéo basse suit l'affiché, pas la préférence.
        assert!((music.bottom_margin_ratio(false) - 296.0 / 500.0).abs() < 0.001);
    }

    #[test]
    fn marge_video_basse_suit_hauteur_affichee() {
        let (mut music, open) = expanded_music();
        assert!((music.bottom_margin_ratio(false) - 396.0 / 600.0).abs() < 0.001);
        let set = music.set_playlist_height(740.0, &ctx(open));
        expanded(set.transition);
        // (740 + 96)/1040 : au-delà de l'ancien plafond
        // 0,5, la pochette reste au-dessus de la zone basse.
        assert!((music.bottom_margin_ratio(false) - 836.0 / 1040.0).abs() < 0.001);
        let rect = WindowRect::new(open.x, 0.0, 300.0, 1040.0);
        square(music.sync_playlist(false, &ctx(rect)));
        // Repliée : la zone basse permanente reste réservée,
        // la pochette n'est plus masquée par les contrôles.
        assert!((music.bottom_margin_ratio(false) - 96.0 / 300.0).abs() < 0.001);
        assert!((music.bottom_margin_ratio(true) - 88.0 / 300.0).abs() < 0.001);
    }

    #[test]
    fn glisser_ancrage_bas_continu_aller_retour() {
        // Franchissement de la limite écran dans les deux
        // sens pendant le même geste : aucun saut, retour
        // exact au rectangle de départ en revenant au delta 0.
        let (mut music, open) = expanded_music();
        assert!(music.begin_playlist_drag(&ctx(open)));
        let grown = expanded(music.drag_playlist_to(140.0, &ctx(open)).transition);
        assert_eq!((grown.y, grown.h), (300.0, 740.0));
        // Delta fenêtre corrigé de l'origine montée (424->300).
        let back = expanded(music.drag_playlist_to(124.0, &ctx(grown)).transition);
        assert_eq!(back, open);
        // Origine revenue à sa place : delta fenêtre 0.
        let end = music.end_playlist_drag(0.0, &ctx(back));
        assert_eq!(expanded(end.transition), open);
        assert_eq!(end.persist, None);
    }

    #[test]
    fn echap_apres_seuil_masquage_restaure_tout() {
        let (mut music, open) = expanded_music();
        assert!(music.begin_playlist_drag(&ctx(open)));
        let preview = music.drag_playlist_to(-150.0, &ctx(open));
        assert!(preview.would_hide);
        let rect = expanded(preview.transition);
        let back = expanded(music.cancel_playlist_drag(&ctx(rect)));
        assert_eq!(back, open);
        assert!(music.playlist_expanded());
        assert_eq!(music.playlist_height(), 300.0);
        assert_eq!(music.playlist_shown_height(), 300.0);
    }

    #[test]
    fn ecran_bas_agrandir_sous_200_ne_masque_pas() {
        // Liste affichée 150 par l'écran, préférence 300 :
        // agrandir (ou cliquer) ne masque jamais, seul un
        // rétrécissement volontaire sous le seuil masque.
        let mut music = MusicMode::new();
        let rect = square(music.toggle_manual(true, false, &ctx(FILM)));
        let mut low = ctx(rect);
        low.work = WindowRect::new(0.0, 0.0, 1280.0, 450.0);
        let open = expanded(music.sync_playlist(true, &low));
        assert_eq!(open.h, 450.0);
        let mut low_open = ctx(open);
        low_open.work = low.work;
        assert!(music.begin_playlist_drag(&low_open));
        let end = music.end_playlist_drag(30.0, &low_open);
        assert!(!end.close_panel);
        assert!(music.playlist_expanded());
        assert_eq!(music.playlist_height(), 300.0);
    }

    #[test]
    fn glisser_refuse_hors_depliee_et_reconciliation_figee() {
        let mut music = MusicMode::new();
        let rect = square(music.toggle_manual(true, false, &ctx(FILM)));
        // Carré replié : pas de prise.
        assert!(!music.begin_playlist_drag(&ctx(rect)));
        let open = expanded(music.sync_playlist(true, &ctx(rect)));
        assert!(music.begin_playlist_drag(&ctx(open)));
        // Réconciliation pendant le geste : inerte.
        assert_eq!(music.sync_playlist(false, &ctx(open)).action, WindowAction::None);
        assert!(music.playlist_expanded());
        // Delta aberrant à la fin : retour départ, rien persisté.
        let end = music.end_playlist_drag(f32::NAN, &ctx(open));
        assert_eq!(expanded(end.transition), open);
        assert_eq!(end.persist, None);
    }

    #[test]
    fn glissement_fenetre_bornes_exactes_et_monotone() {
        // Entrée musique film -> carré : départ et arrivée
        // exacts, milieu à mi-chemin (smoothstep symétrique),
        // progression monotone sans dépassement, au-delà de
        // la durée arrivée tenue.
        let square = WindowRect::new(1184.0, 724.0, 300.0, 300.0);
        assert_eq!(animated_rect(FILM, square, 0), FILM);
        assert_eq!(animated_rect(FILM, square, WINDOW_ANIM_MS), square);
        assert_eq!(animated_rect(FILM, square, WINDOW_ANIM_MS * 4), square);
        let mid = animated_rect(FILM, square, WINDOW_ANIM_MS / 2);
        assert!((mid.x - (FILM.x + square.x) / 2.0).abs() < 0.01);
        assert!((mid.w - (FILM.w + square.w) / 2.0).abs() < 0.01);
        let mut last_w = FILM.w;
        for ms in (0..=WINDOW_ANIM_MS).step_by(16) {
            let r = animated_rect(FILM, square, ms);
            assert!(r.w <= last_w + 0.01 && r.w >= square.w - 0.01, "ms {ms}");
            assert!(r.h >= square.h - 0.01 && r.h <= FILM.h + 0.01, "ms {ms}");
            last_w = r.w;
        }
        // Dépliage playlist : seule la hauteur grandit, le
        // haut (pochette) ne bouge pas quand la place existe.
        let open = WindowRect::new(square.x, square.y - 300.0, 300.0, 600.0);
        let r = animated_rect(square, open, WINDOW_ANIM_MS / 3);
        assert_eq!((r.x, r.w), (square.x, 300.0));
        assert!(r.h > 300.0 && r.h < 600.0);
        // Entrées aberrantes assainies, jamais NaN propagé.
        let bad = animated_rect(
            WindowRect::new(f32::NAN, f32::INFINITY, -5.0, 0.0),
            square,
            WINDOW_ANIM_MS / 2,
        );
        assert!(bad.x.is_finite() && bad.y.is_finite() && bad.w >= 80.0 && bad.h >= 80.0);
    }

    #[test]
    fn glissement_fenetre_refuse_quand_systeme_ou_reglage() {
        let square = WindowRect::new(1184.0, 724.0, 300.0, 300.0);
        assert!(should_animate_window(FILM, square, true, false, false, false, false));
        // Animations coupées, arrivée/départ maximisé, plein
        // écran, réduit : pose instantanée comme avant.
        assert!(!should_animate_window(FILM, square, false, false, false, false, false));
        assert!(!should_animate_window(FILM, square, true, true, false, false, false));
        assert!(!should_animate_window(FILM, square, true, false, true, false, false));
        assert!(!should_animate_window(FILM, square, true, false, false, true, false));
        assert!(!should_animate_window(FILM, square, true, false, false, false, true));
        // Déjà à destination : aucun mouvement inventé.
        assert!(!should_animate_window(square, square, true, false, false, false, false));
    }

    #[test]
    fn glissement_deplace_a_la_main_suit_la_main() {
        // Entrée musique : film -> carré bas-droite. À
        // mi-trajet, la main tire la fenêtre de (-400, -150) :
        // départ et arrivée décalés du même delta, arrivée
        // toujours le carré exact, mais là où la
        // main l'a mise au lieu du coin prévu.
        let square = WindowRect::new(1184.0, 724.0, 300.0, 300.0);
        let mid = animated_rect(FILM, square, WINDOW_ANIM_MS / 2);
        let grabbed = WindowRect::new(mid.x - 400.0, mid.y - 150.0, mid.w, mid.h);
        let (from, to) = retarget_window_animation(mid, grabbed, FILM, square)
            .expect("déplacement franc re-ciblé");
        assert_eq!(to, WindowRect::new(784.0, 574.0, 300.0, 300.0));
        assert_eq!((from.x, from.y), (FILM.x - 400.0, FILM.y - 150.0));
        assert_eq!((from.w, from.h), (FILM.w, FILM.h));
        // La trajectoire re-ciblée finit exactement sur
        // l'arrivée décalée, sans saut arrière à mi-trajet :
        // le pas suivant est le pas prévu, décalé du delta.
        assert_eq!(animated_rect(from, to, WINDOW_ANIM_MS), to);
        let step = animated_rect(from, to, WINDOW_ANIM_MS / 2);
        assert_eq!((step.x, step.y), (grabbed.x, grabbed.y));
        // Deuxième tirage dans le même trajet : les deltas
        // s'accumulent, la main gagne toujours.
        let grabbed2 = WindowRect::new(step.x + 60.0, step.y + 30.0, step.w, step.h);
        let (_, to2) = retarget_window_animation(step, grabbed2, from, to)
            .expect("second déplacement re-ciblé");
        assert_eq!(to2, WindowRect::new(844.0, 604.0, 300.0, 300.0));
    }

    #[test]
    fn glissement_arrondi_et_lecture_aberrante_sans_reciblage() {
        let square = WindowRect::new(1184.0, 724.0, 300.0, 300.0);
        let mid = animated_rect(FILM, square, WINDOW_ANIM_MS / 2);
        // Arrondi DPI seul (≤ tolérance, bornes incluses) :
        // trajectoire inchangée, aucun re-ciblage.
        for (dx, dy) in [(0.0, 0.0), (1.5, -2.0), (-2.0, 2.0)] {
            let actual = WindowRect::new(mid.x + dx, mid.y + dy, mid.w, mid.h);
            assert_eq!(
                retarget_window_animation(mid, actual, FILM, square),
                None,
                "dx {dx} dy {dy}"
            );
        }
        // Bord tiré sans déplacer l'origine (taille seule) :
        // la taille d'arrivée exacte n'est pas négociable
        // pendant le trajet, aucun re-ciblage.
        let resized = WindowRect::new(mid.x, mid.y, mid.w + 300.0, mid.h - 100.0);
        assert_eq!(retarget_window_animation(mid, resized, FILM, square), None);
        // Position relue aberrante : jamais de déplacement
        // sur une lecture non finie.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let actual = WindowRect::new(bad, mid.y, mid.w, mid.h);
            assert_eq!(retarget_window_animation(mid, actual, FILM, square), None);
            let actual = WindowRect::new(mid.x, bad, mid.w, mid.h);
            assert_eq!(retarget_window_animation(mid, actual, FILM, square), None);
        }
        // Position relue finie mais aberrante (bug système,
        // 1e6) : rejetée, pas de téléportation au clamp.
        for bad in [1_000_000.0, -1_000_000.0, 16_385.0] {
            let actual = WindowRect::new(bad, mid.y, mid.w, mid.h);
            assert_eq!(retarget_window_animation(mid, actual, FILM, square), None);
            let actual = WindowRect::new(mid.x, bad, mid.w, mid.h);
            assert_eq!(retarget_window_animation(mid, actual, FILM, square), None);
        }
        // Déplacement sur un seul axe franc : re-ciblé,
        // l'autre axe intact.
        let actual = WindowRect::new(mid.x, mid.y - 500.0, mid.w, mid.h);
        let (_, to) = retarget_window_animation(mid, actual, FILM, square)
            .expect("axe unique re-ciblé");
        assert_eq!(to, WindowRect::new(square.x, square.y - 500.0, 300.0, 300.0));
    }

    #[test]
    fn bascules_discretes_animees_glisser_instantane() {
        // Entrée, dépliage, repli, mini, retour : glissés.
        // Aperçu du glisser du bord et accueil : instantanés.
        let mut music = MusicMode::new();
        let enter = music.toggle_manual(true, false, &ctx(FILM));
        assert!(enter.animate);
        let rect = square(enter);
        let open_t = music.sync_playlist(true, &ctx(rect));
        assert!(open_t.animate);
        let open = expanded(open_t);
        assert!(music.begin_playlist_drag(&ctx(open)));
        let preview = music.drag_playlist_to(-40.0, &ctx(open));
        assert!(!preview.transition.animate, "aperçu du glisser instantané");
        let cancel = music.cancel_playlist_drag(&ctx(open));
        assert!(cancel.animate);
        let close_t = music.sync_playlist(false, &ctx(open));
        assert!(close_t.animate);
        let mini = music.toggle_mini(&ctx(rect));
        assert!(mini.animate);
        let back = music.toggle_mini(&ctx(WindowRect::new(rect.x, rect.y, 300.0, 200.0)));
        assert!(back.animate);
        assert!(!music.on_close().animate, "accueil instantané");
    }

    #[test]
    fn mini_hauteur_selon_rapport_video() {
        // 16/9 = 169, 4/3 = 225, panoramique borné au
        // plancher 135, portrait borné au plafond 450,
        // absent/aberrant = repli audio 200.
        assert_eq!(mini_height(Some(16.0 / 9.0)), 169.0);
        assert_eq!(mini_height(Some(4.0 / 3.0)), 225.0);
        assert_eq!(mini_height(Some(32.0 / 9.0)), MINI_MIN_H);
        assert_eq!(mini_height(Some(9.0 / 16.0)), MINI_MAX_H);
        assert_eq!(mini_height(None), MINI_H);
        assert_eq!(mini_height(Some(f32::NAN)), MINI_H);
        assert_eq!(mini_height(Some(0.0)), MINI_H);
        // Depuis un film : mini 300x169 au même coin,
        // notice honnête sans « PiP » accompli, retour exact.
        let mut music = MusicMode::new();
        let mini = music.toggle_mini_aspect(&ctx(FILM), Some(16.0 / 9.0));
        assert_eq!(mini.notice, Some("Mini-lecteur — premier plan"));
        match mini.action {
            WindowAction::Mini(rect) => assert_eq!(
                rect,
                WindowRect::new(FILM.x, FILM.y, 300.0, 169.0)
            ),
            other => panic!("mini attendu, reçu {other:?}"),
        }
        let back = music.toggle_mini(&ctx(WindowRect::new(FILM.x, FILM.y, 300.0, 169.0)));
        match back.action {
            WindowAction::Restore { rect, maximized } => {
                assert_eq!(rect, FILM);
                assert!(!maximized);
            }
            other => panic!("retour exact attendu, reçu {other:?}"),
        }
    }
}
