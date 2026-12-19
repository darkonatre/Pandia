//! Mode musique façon IINA (Vidéo > Mode musique) et ses
//! interactions mini/PiP : fenêtre carrée de 300, pochette ou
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
//! - fermeture/arrêt/erreur : retour accueil, tout état
//!   musique/mini oublié, premier plan rendu au réglage
//!   utilisateur.
//!
//! La géométrie carrée et les spécifications (premier plan,
//! redimensionnable, minimums) viennent de
//! [`crate::install::music_geometry`] et
//! [`crate::install::mode_spec`], déjà testées : ce module
//! les orchestre, il ne les redéfinit pas.

use crate::install::{mode_spec, music_geometry, Rect as WorkRect, WindowMode};
use crate::menus::{clean_menu_label, file_menu_label};

/// Côté du carré musique, aligné sur
/// [`crate::install::MINI_W`] (300 logiques façon IINA).
pub const MUSIC_SIZE: f32 = crate::install::MINI_W;
/// Hauteur du mini suspendu depuis la musique (même
/// 300×200 que le mini/PiP existant).
pub const MINI_H: f32 = 200.0;
/// Hauteur de la playlist dépliée sous la zone basse
/// musique (cahier §8 : bascule playlist, hauteur par
/// défaut 300). La fenêtre passe de 300×300 à 300×600,
/// pochette et zone basse gardent le carré du haut, la
/// liste prend la moitié basse — plus de sidebar
/// par-dessus le carré.
pub const MUSIC_PLAYLIST_H: f32 = 300.0;
/// Hauteur totale fenêtre musique playlist dépliée.
pub const MUSIC_EXPANDED_H: f32 = MUSIC_SIZE + MUSIC_PLAYLIST_H;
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
    /// taille absurde = repli fenêtre film par défaut à
    /// l'origine, jamais un rectangle qui enverrait la
    /// fenêtre hors écran ou à taille nulle.
    pub fn sanitized(self) -> Self {
        let coord = |v: f32| if v.is_finite() { v.clamp(-16_384.0, 16_384.0) } else { 0.0 };
        let size = |v: f32, fallback: f32| {
            if v.is_finite() && v >= 80.0 {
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

    fn is_square_music(self) -> bool {
        (self.w - MUSIC_SIZE).abs() <= 2.0 && (self.h - MUSIC_SIZE).abs() <= 2.0
    }

    /// Fenêtre musique playlist dépliée posée : largeur du
    /// carré, hauteur entre le carré et le total déplié
    /// (zone de travail basse = total borné par l'écran,
    /// liste plus courte mais jamais hors écran).
    fn is_expanded_music(self) -> bool {
        (self.w - MUSIC_SIZE).abs() <= 2.0
            && self.h > MUSIC_SIZE + 20.0
            && self.h <= MUSIC_EXPANDED_H + 2.0
    }
}

/// Zone de travail assainie (écran sans barre des tâches) ;
/// invalide = repli 1920×1080 à l'origine, borné ensuite par
/// la géométrie d'ancrage.
fn sanitize_work(work: WindowRect) -> WorkRect {
    let w = if work.w.is_finite() && work.w >= MUSIC_SIZE { work.w } else { 1920.0 };
    let h = if work.h.is_finite() && work.h >= MUSIC_SIZE { work.h } else { 1080.0 };
    let x = if work.x.is_finite() { work.x } else { 0.0 };
    let y = if work.y.is_finite() { work.y } else { 0.0 };
    WorkRect { x, y, w, h }
}

/// Carré musique ancré bas-droite de la zone de travail
/// (géométrie pure d'`install.rs`, marge 16).
fn music_rect(work: WindowRect) -> WindowRect {
    let r = music_geometry(sanitize_work(work));
    WindowRect::new(r.x, r.y, r.w, r.h).sanitized()
}

/// Hauteur totale dépliée bornée par la zone de travail :
/// 600 si l'écran le permet, sinon toute la hauteur utile
/// (jamais moins que le carré, la liste prend ce qui reste).
pub fn expanded_height(work_h: f32) -> f32 {
    if work_h.is_finite() && work_h > MUSIC_SIZE {
        MUSIC_EXPANDED_H.min(work_h)
    } else {
        MUSIC_EXPANDED_H
    }
}

/// Rectangle déplié depuis le carré du haut : la fenêtre
/// grandit vers le bas si la place existe (pochette
/// immobile, façon IINA), sinon vers le haut en gardant
/// le bas du carré (ancrage bas-droite par défaut), borné
/// dans la zone de travail. Le carré mémorisé devient le
/// haut du rectangle déplié : replier garde la pochette
/// où elle est et retire la liste par le bas.
fn expanded_rect(square: WindowRect, work: WindowRect) -> WindowRect {
    let work = sanitize_work(work);
    let square = square.sanitized();
    let h = expanded_height(work.h);
    let x = square.x.clamp(work.x, (work.x + work.w - MUSIC_SIZE).max(work.x));
    let y = if square.y + h <= work.y + work.h {
        square.y
    } else {
        (square.y + MUSIC_SIZE - h).max(work.y)
    };
    let y = y.clamp(work.y, (work.y + work.h - h).max(work.y));
    WindowRect::new(x, y, MUSIC_SIZE, h).sanitized()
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
    /// Poser le carré musique 300×300 à ce rectangle.
    MusicSquare(WindowRect),
    /// Poser la fenêtre musique dépliée 300×600 (playlist
    /// hauteur 300 sous le carré, cahier §8) à ce rectangle.
    MusicPlaylist(WindowRect),
    /// Poser le mini/PiP 300×200 à ce rectangle.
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
}

impl Transition {
    fn none() -> Self {
        Self { action: WindowAction::None, notice: None }
    }
    fn act(action: WindowAction, notice: Option<&'static str>) -> Self {
        Self { action, notice }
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

/// État musique + mini/PiP de la fenêtre unique.
#[derive(Clone, Debug, Default)]
pub struct MusicMode {
    active: bool,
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
    /// Playlist dépliée sous le carré (300×600) : survit à
    /// la suspension mini, meurt à la sortie de musique.
    /// `music_rect` reste le carré du haut, jamais le
    /// rectangle déplié entier.
    playlist_expanded: bool,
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

    /// Mini/PiP actif, musique suspendue comprise.
    pub fn is_mini(&self) -> bool {
        self.mini
    }

    /// Playlist musique dépliée (fenêtre 300×600) : les
    /// contraintes fenêtre et la marge vidéo basse en
    /// dépendent côté `main.rs`.
    pub fn playlist_expanded(&self) -> bool {
        self.playlist_expanded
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
    /// Carré musique posé : non redimensionnable, 300×300
    /// minimum. Différé (plein écran/maximisé en sortie) :
    /// contraintes normales le temps de la capture, sinon le
    /// système refuserait la restauration.
    pub fn window_spec(&self) -> crate::install::ModeSpec {
        if self.active && !self.mini && !self.pending {
            mode_spec(WindowMode::Music)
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
        self.origin = Some(origin);
        self.saved = saved;
        self.mini = false;
        self.mini_saved = None;
        self.audio_opt_out = false;
        self.playlist_expanded = false;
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
        Transition::act(WindowAction::MusicSquare(rect), notice)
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
        self.settled = false;
        if was_pending {
            // Annulation pendant la sortie plein
            // écran/maximisé : la fenêtre restaurée par le
            // système est déjà la fenêtre d'avant, aucun saut
            // supplémentaire à imposer.
            return Transition::act(WindowAction::None, notice);
        }
        match saved {
            Some(saved) => Transition::act(
                WindowAction::Restore {
                    rect: clamp_into(saved.rect, ctx.work),
                    maximized: saved.maximized,
                },
                notice,
            ),
            None => Transition::act(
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
                self.settled = false;
                Transition::act(
                    WindowAction::Restore {
                        rect: default_video_rect(around, ctx.work),
                        maximized: false,
                    },
                    None,
                )
            }
        }
    }

    /// Bascule mini/PiP (bouton OSC, Fenêtre > Mini-lecteur,
    /// touche P). Depuis la musique : suspension en
    /// 300×200 au même endroit, retour au carré exact.
    /// Depuis la normale : mini au même endroit, retour
    /// exact. Plein écran/maximisé : refus dit plutôt que
    /// géométrie cassée.
    pub fn toggle_mini(&mut self, ctx: &WindowContext) -> Transition {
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
                    let rect = expanded_rect(square, ctx.work);
                    self.music_rect =
                        Some(WindowRect::new(rect.x, rect.y, MUSIC_SIZE, MUSIC_SIZE));
                    return Transition::act(
                        WindowAction::MusicPlaylist(rect),
                        Some("Mode musique"),
                    );
                }
                self.music_rect = Some(square);
                return Transition::act(
                    WindowAction::MusicSquare(square),
                    Some("Mode musique"),
                );
            }
            let saved = self.mini_saved.take();
            return match saved {
                Some(saved) => Transition::act(
                    WindowAction::Restore {
                        rect: clamp_into(saved.rect, ctx.work),
                        maximized: saved.maximized,
                    },
                    None,
                ),
                None => Transition::act(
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
        if self.active {
            // Suspension : le carré exact est gardé dans
            // music_rect, le mini part de son coin. Position
            // relue à l'instant du geste si le carré vient
            // d'être déplacé (le poll de suivi a 100 ms de
            // retard possible, le geste non).
            let square = if ctx.current.is_square_music() {
                let current = ctx.current.sanitized();
                self.music_rect = Some(current);
                current
            } else if ctx.current.is_expanded_music() {
                // Dépliée déplacée : le carré du haut suit,
                // le mini part de la pochette.
                let current = ctx.current.sanitized();
                let square =
                    WindowRect::new(current.x, current.y, MUSIC_SIZE, MUSIC_SIZE);
                self.music_rect = Some(square);
                square
            } else {
                self.music_rect.unwrap_or(ctx.current)
            };
            let rect = clamp_into(
                WindowRect::new(square.x, square.y, MUSIC_SIZE, MINI_H),
                ctx.work,
            );
            return Transition::act(
                WindowAction::Mini(rect),
                Some("Mini / PiP 300 — premier plan"),
            );
        }
        self.mini_saved = Some(SavedWindow {
            rect: ctx.current.sanitized(),
            maximized: false,
            was_media_window: true,
        });
        let rect = clamp_into(
            WindowRect::new(ctx.current.x, ctx.current.y, MUSIC_SIZE, MINI_H),
            ctx.work,
        );
        Transition::act(WindowAction::Mini(rect), Some("Mini / PiP 300 — premier plan"))
    }

    /// Réconcilie la playlist dépliée musique avec le
    /// panneau playlist ouvert ou fermé (cahier §8) :
    /// ouvrir déplie la fenêtre à 300×600, fermer la
    /// replie au carré du haut. Appelée au geste et à
    /// chaque cycle de minuterie, donc tous les chemins
    /// (bouton zone basse, menu, raccourci, Échap, croix
    /// du panneau) convergent. Hors musique, mini suspendu
    /// ou entrée différée : rien ne bouge, l'état déplié
    /// survit au mini et le panneau redevient sidebar en
    /// grande fenêtre.
    pub fn sync_playlist(&mut self, want_open: bool, ctx: &WindowContext) -> Transition {
        if !self.active || self.mini || self.pending || ctx.fullscreen || ctx.maximized {
            return Transition::none();
        }
        if want_open == self.playlist_expanded {
            return Transition::none();
        }
        if want_open {
            let square = if ctx.current.is_square_music() {
                ctx.current.sanitized()
            } else {
                self.music_rect.unwrap_or_else(|| music_rect(ctx.work))
            };
            let rect = expanded_rect(square, ctx.work);
            self.music_rect =
                Some(WindowRect::new(rect.x, rect.y, MUSIC_SIZE, MUSIC_SIZE));
            self.playlist_expanded = true;
            self.settled = false;
            Transition::act(WindowAction::MusicPlaylist(rect), None)
        } else {
            let square = if ctx.current.is_expanded_music() {
                let current = ctx.current.sanitized();
                WindowRect::new(current.x, current.y, MUSIC_SIZE, MUSIC_SIZE)
            } else {
                self.music_rect.unwrap_or_else(|| music_rect(ctx.work))
            };
            let rect = clamp_into(square, ctx.work);
            self.music_rect = Some(rect);
            self.playlist_expanded = false;
            self.settled = false;
            Transition::act(WindowAction::MusicSquare(rect), None)
        }
    }

    /// Fermeture du média (Fermer, Arrêter, erreur, playlist
    /// vidée) : retour accueil, aucun état musique/mini ne
    /// survit pour piéger l'ouverture suivante.
    pub fn on_close(&mut self) -> Transition {
        *self = Self::default();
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
            return Transition::act(WindowAction::MusicSquare(rect), None);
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
            if self.playlist_expanded && ctx.current.is_expanded_music() {
                // Dépliée posée : suivre ses déplacements, le
                // carré mémorisé est son haut (pochette).
                self.settled = true;
                let current = ctx.current.sanitized();
                self.music_rect =
                    Some(WindowRect::new(current.x, current.y, MUSIC_SIZE, MUSIC_SIZE));
            } else if !self.playlist_expanded && ctx.current.is_square_music() {
                // Carré posé : suivre ses déplacements pour
                // que mini et retour partent du bon endroit.
                self.settled = true;
                self.music_rect = Some(ctx.current.sanitized());
            } else if self.settled {
                // Taille changée de l'extérieur alors que la
                // présentation était posée (redimensionnable
                // coupé, donc geste système) : recadrer une
                // fois dans la même présentation.
                self.settled = false;
                let square = self.music_rect.unwrap_or_else(|| music_rect(ctx.work));
                if self.playlist_expanded {
                    let rect = expanded_rect(square, ctx.work);
                    self.music_rect =
                        Some(WindowRect::new(rect.x, rect.y, MUSIC_SIZE, MUSIC_SIZE));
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

    const WORK: WindowRect = WindowRect { x: 0.0, y: 0.0, w: 1920.0, h: 1040.0 };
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
    fn manuel_carre_300_puis_retour_exact() {
        let mut music = MusicMode::new();
        let rect = square(music.toggle_manual(true, false, &ctx(FILM)));
        assert_eq!((rect.w, rect.h), (300.0, 300.0));
        // Ancré bas-droite de la zone de travail, marge 16.
        assert_eq!((rect.x, rect.y), (1920.0 - 16.0 - 300.0, 1040.0 - 16.0 - 300.0));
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
        assert_eq!((rect.w, rect.h), (300.0, 300.0));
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
        assert_eq!(expanded_height(1040.0), 600.0);
        assert_eq!(expanded_height(520.0), 520.0);
        assert_eq!(expanded_height(f32::NAN), 600.0);
    }
}
