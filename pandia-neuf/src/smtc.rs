//! Now Playing Windows (SystemMediaTransportControls,
//! SMTC) façon IINA : l'overlay média du système
//! (touche volume, touches média du clavier/casque)
//! montre le titre du média, l'artiste/album des
//! métadonnées quand il y en a, la pochette intégrée
//! du fichier (MP3/FLAC/M4A, `cover_art.rs`), l'état
//! lecture/pause, la position/durée, et ses boutons
//! play/pause, suivant, précédent, avance/retour
//! rapide (±5 s, actions de menu existantes) et stop
//! pilotent Pandia en
//! redispatchant les actions de menu existantes —
//! aucune action nouvelle, aucun asset Apple/IINA.
//!
//! Mécanisme : WinRT en FFI directe (combase), comme
//! `media_keys.rs`/`default_apps.rs` en Win32, sans
//! dépendance nouvelle. `ISystemMediaTransportControls
//! Interop::GetForWindow` (doc Microsoft, app bureau)
//! donne les contrôles de la fenêtre Pandia ;
//! `DisplayUpdater` publie titre/artiste/album,
//! `PlaybackStatus` l'état, `UpdateTimelineProperties`
//! (interface 2) la position/durée, et l'événement
//! `ButtonPressed` reçoit les boutons. Les ordres de
//! vtable et IID sont ceux des en-têtes Windows
//! (Windows.Media.idl), verrouillés par des assertions
//! de taille à la compilation.
//!
//! Arbitrage avec `media_keys.rs` : SMTC actif, les
//! touches média globales `RegisterHotKey` sont
//! désinscrites — sinon une même touche arriverait
//! deux fois (overlay système + hotkey) et play/pause
//! s'annulerait. C'est alors Windows qui arbitre entre
//! lecteurs, comme Now Playing sur macOS. SMTC
//! indisponible (échec WinRT, hors Windows) : repli
//! honnête sur les touches média globales existantes,
//! qui continuent de piloter Pandia média ouvert.
//! Sans média, à l'état vide ou Pandia fermé : SMTC
//! désactivé (`IsEnabled` faux, statut fermé), touches
//! libres pour les autres programmes.
//!
//! Pochette : octets extraits du fichier local
//! (`cover_art.rs`, signature vérifiée, 8 Mio max),
//! passés en flux mémoire WinRT
//! (`SHCreateMemStream` →
//! `CreateRandomAccessStreamOverStream` →
//! `RandomAccessStreamReference.CreateFromStream` →
//! `DisplayUpdater.Thumbnail`), aucun fichier
//! temporaire, rien sur le réseau. Sans pochette
//! intégrée reconnue (flux, MKV, image absente) :
//! titre/artiste seuls, jamais d'image inventée, et
//! un échec de vignette ne casse pas l'overlay texte.
//!
//! Limites honnêtes : pas de bouton enregistrement
//! ni chaînes (aucune action équivalente, désactivés) ;
//! la position publiée est
//! rafraîchie chaque seconde en lecture et aux
//! changements (pause, saut, durée), pas en continu.

use crate::cover_art::CoverArt;
use crate::media_keys::MediaKey;
use std::sync::Arc;
use std::sync::mpsc::SyncSender;

/// Bouton SMTC reconnu (énumération documentée
/// `SystemMediaTransportControlsButton` : Play 0,
/// Pause 1, Stop 2, Record 3, FastForward 4, Rewind 5,
/// Next 6, Previous 7, ChannelUp 8, ChannelDown 9).
/// Seuls les sept boutons ayant une action de menu
/// existante sont reconnus ; les autres sont ignorés,
/// jamais devinés.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SmtcButton {
    Play,
    Pause,
    Stop,
    FastForward,
    Rewind,
    Next,
    Previous,
}

impl SmtcButton {
    pub fn from_code(code: i32) -> Option<SmtcButton> {
        match code {
            0 => Some(SmtcButton::Play),
            1 => Some(SmtcButton::Pause),
            2 => Some(SmtcButton::Stop),
            4 => Some(SmtcButton::FastForward),
            5 => Some(SmtcButton::Rewind),
            6 => Some(SmtcButton::Next),
            7 => Some(SmtcButton::Previous),
            _ => None,
        }
    }

    pub fn code(self) -> i32 {
        match self {
            SmtcButton::Play => 0,
            SmtcButton::Pause => 1,
            SmtcButton::Stop => 2,
            SmtcButton::FastForward => 4,
            SmtcButton::Rewind => 5,
            SmtcButton::Next => 6,
            SmtcButton::Previous => 7,
        }
    }
}

/// Touche média équivalente à redispatcher pour un
/// bouton SMTC, ou `None` si l'état rend le bouton
/// sans objet : Play pendant la lecture et Pause
/// pendant la pause ne doivent pas basculer l'état
/// (l'action existante `lecture.pause` est une
/// bascule, pas un ordre absolu). Stop réutilise
/// « Fichier > Fermer » via [`MediaKey::Stop`], comme
/// la touche média : playlist conservée.
pub fn button_key(button: SmtcButton, paused: bool) -> Option<MediaKey> {
    match button {
        SmtcButton::Play if !paused => None,
        SmtcButton::Pause if paused => None,
        SmtcButton::Play | SmtcButton::Pause => Some(MediaKey::PlayPause),
        SmtcButton::Stop => Some(MediaKey::Stop),
        SmtcButton::Next => Some(MediaKey::Next),
        SmtcButton::Previous => Some(MediaKey::Previous),
        // Avance/retour rapide : pas de touche média
        // équivalente, voir [`button_action`].
        SmtcButton::FastForward | SmtcButton::Rewind => None,
    }
}

/// Id d'action de menu existante à dispatcher pour un
/// bouton SMTC, ou `None` : Play/Pause absolus sans
/// bascule inverse (voir [`button_key`]), avance/
/// retour rapide vers « Lecture > Avancer/Reculer de
/// 5 s » existantes — aucune action nouvelle.
pub fn button_action(button: SmtcButton, paused: bool) -> Option<&'static str> {
    match button {
        SmtcButton::FastForward => Some("lecture.avancer_5s"),
        SmtcButton::Rewind => Some("lecture.reculer_5s"),
        _ => button_key(button, paused).map(|key| key.menu_id()),
    }
}

/// Décision complète à la réception d'un bouton
/// d'overlay : sans média toujours inerte (course
/// fermeture), modale d'édition ouverte seuls
/// Play/Pause passent (même garde que les touches
/// média, `media_keys::decision`).
pub fn button_dispatch(
    button: SmtcButton,
    paused: bool,
    has_media: bool,
    modal_blocking: bool,
) -> Option<&'static str> {
    if !has_media {
        return None;
    }
    if modal_blocking
        && !matches!(button, SmtcButton::Play | SmtcButton::Pause)
    {
        return None;
    }
    button_action(button, paused)
}

/// Qui reçoit les touches média du clavier ? SMTC
/// actif média ouvert : Windows arbitre et les hotkeys
/// globaux sont désinscrits (anti double bascule).
/// SMTC indisponible média ouvert : repli hotkeys.
/// Sans média : personne, touches libres.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeysOwner {
    Smtc,
    Hotkeys,
    Nobody,
}

pub fn keys_owner(has_media: bool, smtc_active: bool) -> KeysOwner {
    match (has_media, smtc_active) {
        (true, true) => KeysOwner::Smtc,
        (true, false) => KeysOwner::Hotkeys,
        (false, _) => KeysOwner::Nobody,
    }
}

/// Instantané publié dans l'overlay système, composé
/// et assaini par le modèle pur : titre jamais vide,
/// artiste/album seulement s'ils existent (jamais
/// inventés), position/durée bornées et finies.
#[derive(Clone, Debug, PartialEq)]
pub struct NowPlaying {
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    /// Fichier audio (MP3…) : type Musique dans
    /// l'overlay ; sinon type Vidéo, artiste en
    /// sous-titre quand les métadonnées en donnent un.
    pub audio_only: bool,
    pub paused: bool,
    /// Pochette intégrée validée, si le fichier en a
    /// une (`cover_art.rs`) ; `None` = overlay texte.
    pub cover: Option<Arc<CoverArt>>,
    pub position_s: f64,
    pub duration_s: f64,
    pub speed: f64,
}

impl NowPlaying {
    /// Compose depuis l'état lecteur et les tags
    /// libmpv bruts (`metadata/by-key/…`) : le titre de
    /// tag prime sur le titre d'état (nom de fichier),
    /// l'artiste retombe sur l'artiste d'album, tout
    /// est nettoyé comme les libellés de menu.
    #[allow(clippy::too_many_arguments)]
    pub fn compose(
        state_title: &str,
        tag_title: Option<&str>,
        tag_artist: Option<&str>,
        tag_album_artist: Option<&str>,
        tag_album: Option<&str>,
        audio_only: bool,
        paused: bool,
        cover: Option<Arc<CoverArt>>,
        position_s: f64,
        duration_s: f64,
        speed: f64,
    ) -> NowPlaying {
        let clean = |v: Option<&str>| v.and_then(crate::menus::clean_menu_label);
        let title = clean(tag_title)
            .or_else(|| crate::menus::file_menu_label(state_title))
            .or_else(|| crate::menus::clean_menu_label(state_title))
            .unwrap_or_else(|| "Pandia".to_string());
        let duration_s = if duration_s.is_finite() && duration_s > 0.0 {
            duration_s
        } else {
            0.0
        };
        let position_s = if position_s.is_finite() && position_s > 0.0 {
            if duration_s > 0.0 {
                position_s.min(duration_s)
            } else {
                position_s
            }
        } else {
            0.0
        };
        NowPlaying {
            title,
            artist: clean(tag_artist).or_else(|| clean(tag_album_artist)),
            album: clean(tag_album),
            audio_only,
            paused,
            cover,
            position_s,
            duration_s,
            speed: if speed.is_finite() && speed > 0.0 {
                speed.clamp(0.25, 16.0)
            } else {
                1.0
            },
        }
    }

    /// Code `MediaPlaybackStatus` documenté : Playing
    /// 3, Paused 4 (Closed 0 sans média, voir
    /// [`CLOSED_STATUS`]).
    pub fn playback_status(&self) -> i32 {
        if self.paused {
            4
        } else {
            3
        }
    }

    /// Code `MediaPlaybackType` documenté : Music 1,
    /// Video 2.
    pub fn playback_type(&self) -> i32 {
        if self.audio_only {
            1
        } else {
            2
        }
    }

    /// Clé des métadonnées affichées : si elle ne
    /// change pas, l'overlay n'est pas republié (pas de
    /// clignotement ni d'appel WinRT par cycle).
    pub fn metadata_key(
        &self,
    ) -> (String, Option<String>, Option<String>, bool, Option<u64>) {
        (
            self.title.clone(),
            self.artist.clone(),
            self.album.clone(),
            self.audio_only,
            self.cover.as_ref().map(|cover| cover.id),
        )
    }

    /// Bornes de timeline en ticks de 100 ns
    /// (`TimeSpan` WinRT), ou `None` si la durée est
    /// inconnue (flux) : aucune position inventée.
    pub fn timeline(&self) -> Option<Timeline> {
        if self.duration_s <= 0.0 {
            return None;
        }
        Some(Timeline {
            position_ticks: seconds_to_ticks(self.position_s),
            end_ticks: seconds_to_ticks(self.duration_s),
        })
    }
}

/// `MediaPlaybackStatus::Closed`, publié sans média.
pub const CLOSED_STATUS: i32 = 0;

fn seconds_to_ticks(seconds: f64) -> i64 {
    // 10 000 000 ticks de 100 ns par seconde, saturé :
    // une durée absurde ne déborde jamais.
    (seconds * 10_000_000.0).clamp(0.0, i64::MAX as f64) as i64
}

/// Position/durée publiées, en ticks WinRT.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timeline {
    pub position_ticks: i64,
    pub end_ticks: i64,
}

/// Rafraîchissement de la timeline dû ? Première
/// publication, durée changée, écart de position
/// inexpliqué par l'écoulement (saut/seek, reprise),
/// ou une seconde écoulée en lecture. En pause sans
/// changement : rien, l'overlay garde la position
/// figée exacte.
pub fn timeline_due(
    last: Option<Timeline>,
    next: Timeline,
    since_last_ms: u64,
    paused: bool,
    speed: f64,
) -> bool {
    let Some(last) = last else {
        return true;
    };
    if last.end_ticks != next.end_ticks {
        return true;
    }
    // Position attendue si la lecture a continué depuis
    // la dernière publication, vitesse comprise : à
    // 2×, avancer de 2 s par seconde n'est pas un saut.
    let speed = if speed.is_finite() && speed > 0.0 { speed } else { 1.0 };
    let expected = if paused {
        last.position_ticks
    } else {
        last.position_ticks.saturating_add(
            (since_last_ms as f64 * 10_000.0 * speed) as i64,
        )
    };
    let drift_ticks = (next.position_ticks - expected).abs();
    // 2 s d'écart = saut réel, pas du jitter libmpv.
    if drift_ticks > 20_000_000 {
        return true;
    }
    !paused && since_last_ms >= 1_000
}

/// Échecs critiques SMTC soutenus ? Une erreur
/// passagère (verrouillage de session, overlay occupé)
/// ne doit pas tuer SMTC ; des échecs continus depuis
/// au moins 2 s signifient un SMTC réellement cassé :
/// on le désactive et les hotkeys reprennent le
/// relais au lieu de laisser les touches mortes.
pub const FAILURE_LIMIT_MS: u64 = 2_000;

pub fn sustained_failure(first_failure_ms: Option<u64>, now_ms: u64) -> bool {
    first_failure_ms
        .map(|first| now_ms.saturating_sub(first) >= FAILURE_LIMIT_MS)
        .unwrap_or(false)
}

/// Contrôleur SMTC. `sync` est appelé à chaque cycle
/// d'interface avec le HWND de la fenêtre (quand il
/// existe) et l'instantané courant (`None` sans
/// média) ; il initialise WinRT paresseusement au
/// premier média, publie ce qui a changé, et rend
/// `true` si SMTC est réellement actif (l'appelant
/// désinscrit alors les hotkeys, voir [`keys_owner`]).
/// Hors Windows : toujours inerte, `false` honnête,
/// repli hotkeys (eux-mêmes inertes hors Windows).
pub struct Smtc {
    #[cfg(windows)]
    inner: Option<win::Inner>,
    /// Initialisation déjà tentée et échouée : ne pas
    /// retenter WinRT à chaque cycle d'interface ; un
    /// nouvel essai aura lieu au prochain média ouvert
    /// après un retour sans média.
    #[cfg(windows)]
    failed: bool,
    /// Canal des boutons en attente d'initialisation
    /// paresseuse (premier média, fenêtre connue).
    #[cfg(windows)]
    pending_sender: Option<SyncSender<SmtcButton>>,
    #[cfg(not(windows))]
    _sender: SyncSender<SmtcButton>,
}

impl Smtc {
    pub fn new(sender: SyncSender<SmtcButton>) -> Smtc {
        #[cfg(windows)]
        {
            // Le canal part dans l'objet handler COM à
            // l'initialisation paresseuse : gardé ici en
            // attendant, via le champ du module Windows.
            Smtc {
                inner: None,
                failed: false,
                pending_sender: Some(sender),
            }
        }
        #[cfg(not(windows))]
        {
            Smtc { _sender: sender }
        }
    }

    /// Synchronise l'overlay avec l'état courant.
    /// `hwnd` : fenêtre principale (0/inconnu = pas
    /// encore de fenêtre, initialisation reportée).
    /// Rend l'activité réelle de SMTC.
    pub fn sync(&mut self, hwnd: isize, now: Option<&NowPlaying>) -> bool {
        #[cfg(windows)]
        {
            if now.is_none() {
                // Retour sans média : overlay désactivé,
                // et un échec passé pourra être retenté
                // au prochain média.
                self.failed = false;
                if let Some(inner) = &mut self.inner {
                    inner.disable();
                }
                return false;
            }
            if self.inner.is_none() && !self.failed && hwnd != 0 {
                match self.pending_sender.take() {
                    Some(sender) => match win::Inner::init(hwnd, sender) {
                        Some(inner) => self.inner = Some(inner),
                        None => {
                            self.failed = true;
                            eprintln!(
                                "[pandia-neuf] SMTC indisponible : repli touches média globales"
                            );
                        }
                    },
                    None => self.failed = true,
                }
            }
            match (&mut self.inner, now) {
                (Some(inner), Some(now)) => inner.update(now),
                _ => false,
            }
        }
        #[cfg(not(windows))]
        {
            let _ = (hwnd, now);
            false
        }
    }

    /// SMTC réellement actif après le dernier `sync` ?
    pub fn active(&self) -> bool {
        #[cfg(windows)]
        {
            self.inner.as_ref().map(|i| i.enabled()).unwrap_or(false)
        }
        #[cfg(not(windows))]
        {
            false
        }
    }

    /// Désactivation propre puis libération COM, avant
    /// les sauvegardes de sortie : l'overlay système
    /// ne montre plus Pandia, les touches sont libres.
    /// Idempotent.
    pub fn shutdown(&mut self) {
        #[cfg(windows)]
        {
            if let Some(mut inner) = self.inner.take() {
                inner.disable();
                // Drop d'Inner : retrait de l'événement,
                // libération handler puis interfaces,
                // RoUninitialize si nous avions initialisé.
                drop(inner);
            }
            self.pending_sender = None;
        }
    }
}

impl Drop for Smtc {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(windows)]
mod win {
    use super::{
        sustained_failure, timeline_due, NowPlaying, SmtcButton, Timeline,
        CLOSED_STATUS,
    };
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::mpsc::SyncSender;
    use std::time::Instant;

    type HResult = i32;
    const S_OK: HResult = 0;
    const E_NOINTERFACE: HResult = 0x8000_4002u32 as i32;
    const E_POINTER: HResult = 0x8000_4003u32 as i32;
    /// `RPC_E_CHANGED_MODE` : l'appartement COM du
    /// thread est déjà initialisé autrement (winit/OLE) ;
    /// WinRT reste utilisable, on ne désinitialise pas
    /// ce qu'on n'a pas initialisé.
    const RPC_E_CHANGED_MODE: HResult = 0x8001_0106u32 as i32;
    /// `RO_INIT_MULTITHREADED`.
    const RO_INIT_MULTITHREADED: i32 = 1;

    #[repr(C)]
    #[derive(Clone, Copy, PartialEq, Eq)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    const fn guid(data1: u32, data2: u16, data3: u16, data4: [u8; 8]) -> Guid {
        Guid { data1, data2, data3, data4 }
    }

    // IID documentés (Windows.Media.idl, en-têtes SDK).
    const IID_IUNKNOWN: Guid = guid(
        0x0000_0000, 0x0000, 0x0000,
        [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    );
    /// `IAgileObject` : notre handler est thread-safe
    /// (canal borné), il peut le déclarer.
    const IID_IAGILE_OBJECT: Guid = guid(
        0x94EA_2B94, 0xE9CC, 0x49E0,
        [0xC0, 0xFF, 0xEE, 0x64, 0xCA, 0x8F, 0x5B, 0x90],
    );
    const IID_INTEROP: Guid = guid(
        0xDDB0_472D, 0xC911, 0x4A1F,
        [0x86, 0xD9, 0xDC, 0x3D, 0x71, 0xA9, 0x5F, 0x5A],
    );
    const IID_SMTC: Guid = guid(
        0x99FA_3FF4, 0x1742, 0x42A6,
        [0x90, 0x2E, 0x08, 0x7D, 0x41, 0xF9, 0x65, 0xEC],
    );
    const IID_SMTC2: Guid = guid(
        0xEA98_D2F6, 0x7F3C, 0x4AF2,
        [0xA5, 0x86, 0x72, 0x88, 0x98, 0x08, 0xEF, 0xB1],
    );
    const IID_BUTTON_ARGS: Guid = guid(
        0xB7F4_7116, 0xA56F, 0x4DC8,
        [0x9E, 0x11, 0x92, 0x03, 0x1F, 0x4A, 0x87, 0xC2],
    );
    const IID_TIMELINE: Guid = guid(
        0x5125_316A, 0xC3A2, 0x475B,
        [0x85, 0x07, 0x93, 0x53, 0x4D, 0xC8, 0x8F, 0x15],
    );
    const IID_MUSIC2: Guid = guid(
        0x0036_8462, 0x97D3, 0x44B9,
        [0xB0, 0x0F, 0x00, 0x8A, 0xFC, 0xEF, 0xAF, 0x18],
    );
    /// `TypedEventHandler<SystemMediaTransportControls,
    /// SystemMediaTransportControlsButtonPressedEventArgs>` :
    /// IID paramétré WinRT, calculé par l'algorithme
    /// documenté (SHA-1 de l'espace de noms pinterface
    /// + signature), comme le font les projections.
    /// `IRandomAccessStream` (Windows.Storage.Streams).
    const IID_RANDOM_ACCESS_STREAM: Guid = guid(
        0x905A_0FE1, 0xBC53, 0x11DF,
        [0x8C, 0x49, 0x00, 0x1E, 0x4F, 0xC6, 0x86, 0xDA],
    );
    /// `IRandomAccessStreamReferenceStatics` : fabrique
    /// de `RandomAccessStreamReference`
    /// (`CreateFromFile`, `CreateFromUri`,
    /// `CreateFromStream`, ordre d'IDL).
    const IID_STREAM_REFERENCE_STATICS: Guid = guid(
        0x8573_09DC, 0x3FBF, 0x4E7D,
        [0x98, 0x6F, 0xEF, 0x3B, 0x1A, 0x07, 0xA9, 0x64],
    );
    const IID_BUTTON_HANDLER: Guid = guid(
        0x0557_E996, 0x7B23, 0x5BAE,
        [0xAA, 0x81, 0xEA, 0x0D, 0x67, 0x11, 0x43, 0xA4],
    );

    // raw-dylib sous MSVC : pas de dépendance à
    // combase.lib du SDK Windows (absent du chemin de
    // lien sur le PC de Redouane, LNK1181 prouvé) ;
    // l'import est généré depuis les déclarations.
    #[cfg_attr(target_env = "msvc", link(name = "combase", kind = "raw-dylib"))]
    #[cfg_attr(not(target_env = "msvc"), link(name = "combase"))]
    extern "system" {
        fn RoInitialize(init_type: i32) -> HResult;
        fn RoUninitialize();
        fn RoGetActivationFactory(
            class_id: *mut c_void,
            iid: *const Guid,
            factory: *mut *mut c_void,
        ) -> HResult;
        fn RoActivateInstance(
            class_id: *mut c_void,
            instance: *mut *mut c_void,
        ) -> HResult;
        fn WindowsCreateString(
            source: *const u16,
            length: u32,
            string: *mut *mut c_void,
        ) -> HResult;
        fn WindowsDeleteString(string: *mut c_void) -> HResult;
    }

    // Flux mémoire de la pochette : `IStream` mémoire
    // (shlwapi) enveloppé en `IRandomAccessStream`
    // WinRT (shcore, `BSOS_DEFAULT` = 0), synchrone,
    // aucun fichier temporaire. Même raw-dylib MSVC
    // que combase ci-dessus.
    #[cfg_attr(target_env = "msvc", link(name = "shlwapi", kind = "raw-dylib"))]
    #[cfg_attr(not(target_env = "msvc"), link(name = "shlwapi"))]
    extern "system" {
        fn SHCreateMemStream(init: *const u8, len: u32) -> *mut c_void;
    }
    #[cfg_attr(target_env = "msvc", link(name = "shcore", kind = "raw-dylib"))]
    #[cfg_attr(not(target_env = "msvc"), link(name = "shcore"))]
    extern "system" {
        fn CreateRandomAccessStreamOverStream(
            stream: *mut c_void,
            options: i32,
            iid: *const Guid,
            out: *mut *mut c_void,
        ) -> HResult;
    }

    /// HSTRING possédée, libérée au Drop. Chaîne vide
    /// ou échec de création = pointeur nul, que WinRT
    /// accepte comme chaîne vide en entrée.
    struct HString(*mut c_void);

    impl HString {
        fn new(text: &str) -> HString {
            let wide: Vec<u16> = text.encode_utf16().collect();
            let mut handle: *mut c_void = std::ptr::null_mut();
            // Sûr : tampon UTF-16 vivant pendant l'appel,
            // longueur exacte, sortie initialisée à nul.
            let hr = unsafe {
                WindowsCreateString(
                    wide.as_ptr(),
                    u32::try_from(wide.len()).unwrap_or(u32::MAX),
                    &mut handle,
                )
            };
            if hr < 0 {
                handle = std::ptr::null_mut();
            }
            HString(handle)
        }

        fn as_raw(&self) -> *mut c_void {
            self.0
        }
    }

    impl Drop for HString {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // Sûr : HSTRING créée par nous, libérée
                // une seule fois.
                unsafe { WindowsDeleteString(self.0) };
            }
        }
    }

    // Vtables WinRT : IUnknown (3) + IInspectable (3),
    // puis les méthodes dans l'ordre de l'IDL
    // (propget avant propput). Tailles verrouillées.
    type QueryInterfaceFn =
        unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> HResult;
    type RefCountFn = unsafe extern "system" fn(*mut c_void) -> u32;

    #[repr(C)]
    struct InspectableVtbl {
        query_interface: QueryInterfaceFn,
        add_ref: RefCountFn,
        release: RefCountFn,
        get_iids: usize,
        get_runtime_class_name: usize,
        get_trust_level: usize,
    }

    type GetBoolFn = unsafe extern "system" fn(*mut c_void, *mut bool) -> HResult;
    type SetBoolFn = unsafe extern "system" fn(*mut c_void, bool) -> HResult;
    type GetI32Fn = unsafe extern "system" fn(*mut c_void, *mut i32) -> HResult;
    type SetI32Fn = unsafe extern "system" fn(*mut c_void, i32) -> HResult;
    type GetPtrFn = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HResult;
    type SetPtrFn = unsafe extern "system" fn(*mut c_void, *mut c_void) -> HResult;
    type AddEventFn =
        unsafe extern "system" fn(*mut c_void, *mut c_void, *mut i64) -> HResult;
    type RemoveEventFn = unsafe extern "system" fn(*mut c_void, i64) -> HResult;

    #[repr(C)]
    struct SmtcVtbl {
        base: InspectableVtbl,
        get_playback_status: GetI32Fn,
        set_playback_status: SetI32Fn,
        get_display_updater: GetPtrFn,
        get_sound_level: GetI32Fn,
        get_is_enabled: GetBoolFn,
        set_is_enabled: SetBoolFn,
        get_is_play_enabled: GetBoolFn,
        set_is_play_enabled: SetBoolFn,
        get_is_stop_enabled: GetBoolFn,
        set_is_stop_enabled: SetBoolFn,
        get_is_pause_enabled: GetBoolFn,
        set_is_pause_enabled: SetBoolFn,
        get_is_record_enabled: GetBoolFn,
        set_is_record_enabled: SetBoolFn,
        get_is_fast_forward_enabled: GetBoolFn,
        set_is_fast_forward_enabled: SetBoolFn,
        get_is_rewind_enabled: GetBoolFn,
        set_is_rewind_enabled: SetBoolFn,
        get_is_previous_enabled: GetBoolFn,
        set_is_previous_enabled: SetBoolFn,
        get_is_next_enabled: GetBoolFn,
        set_is_next_enabled: SetBoolFn,
        get_is_channel_up_enabled: GetBoolFn,
        set_is_channel_up_enabled: SetBoolFn,
        get_is_channel_down_enabled: GetBoolFn,
        set_is_channel_down_enabled: SetBoolFn,
        add_button_pressed: AddEventFn,
        remove_button_pressed: RemoveEventFn,
        add_property_changed: AddEventFn,
        remove_property_changed: RemoveEventFn,
    }
    const _: () = assert!(
        std::mem::size_of::<SmtcVtbl>() == 36 * std::mem::size_of::<usize>()
    );

    #[repr(C)]
    struct Smtc2Vtbl {
        base: InspectableVtbl,
        get_auto_repeat_mode: GetI32Fn,
        set_auto_repeat_mode: SetI32Fn,
        get_shuffle_enabled: GetBoolFn,
        set_shuffle_enabled: SetBoolFn,
        get_playback_rate: unsafe extern "system" fn(*mut c_void, *mut f64) -> HResult,
        set_playback_rate: unsafe extern "system" fn(*mut c_void, f64) -> HResult,
        update_timeline_properties: SetPtrFn,
        add_playback_position_change_requested: AddEventFn,
        remove_playback_position_change_requested: RemoveEventFn,
        add_playback_rate_change_requested: AddEventFn,
        remove_playback_rate_change_requested: RemoveEventFn,
        add_shuffle_enabled_change_requested: AddEventFn,
        remove_shuffle_enabled_change_requested: RemoveEventFn,
        add_auto_repeat_mode_change_requested: AddEventFn,
        remove_auto_repeat_mode_change_requested: RemoveEventFn,
    }
    const _: () = assert!(
        std::mem::size_of::<Smtc2Vtbl>() == 21 * std::mem::size_of::<usize>()
    );

    #[repr(C)]
    struct DisplayUpdaterVtbl {
        base: InspectableVtbl,
        get_type: GetI32Fn,
        set_type: SetI32Fn,
        get_app_media_id: GetPtrFn,
        set_app_media_id: SetPtrFn,
        get_thumbnail: GetPtrFn,
        set_thumbnail: SetPtrFn,
        get_music_properties: GetPtrFn,
        get_video_properties: GetPtrFn,
        get_image_properties: GetPtrFn,
        copy_from_file_async: usize,
        clear_all: unsafe extern "system" fn(*mut c_void) -> HResult,
        update: unsafe extern "system" fn(*mut c_void) -> HResult,
    }
    const _: () = assert!(
        std::mem::size_of::<DisplayUpdaterVtbl>()
            == 18 * std::mem::size_of::<usize>()
    );

    #[repr(C)]
    struct MusicVtbl {
        base: InspectableVtbl,
        get_title: GetPtrFn,
        set_title: SetPtrFn,
        get_album_artist: GetPtrFn,
        set_album_artist: SetPtrFn,
        get_artist: GetPtrFn,
        set_artist: SetPtrFn,
    }
    const _: () = assert!(
        std::mem::size_of::<MusicVtbl>() == 12 * std::mem::size_of::<usize>()
    );

    #[repr(C)]
    struct Music2Vtbl {
        base: InspectableVtbl,
        get_album_title: GetPtrFn,
        set_album_title: SetPtrFn,
        get_track_number: unsafe extern "system" fn(*mut c_void, *mut u32) -> HResult,
        set_track_number: unsafe extern "system" fn(*mut c_void, u32) -> HResult,
        get_genres: GetPtrFn,
    }
    const _: () = assert!(
        std::mem::size_of::<Music2Vtbl>() == 11 * std::mem::size_of::<usize>()
    );

    #[repr(C)]
    struct VideoVtbl {
        base: InspectableVtbl,
        get_title: GetPtrFn,
        set_title: SetPtrFn,
        get_subtitle: GetPtrFn,
        set_subtitle: SetPtrFn,
    }
    const _: () = assert!(
        std::mem::size_of::<VideoVtbl>() == 10 * std::mem::size_of::<usize>()
    );

    #[repr(C)]
    struct TimelineVtbl {
        base: InspectableVtbl,
        get_start_time: unsafe extern "system" fn(*mut c_void, *mut i64) -> HResult,
        set_start_time: unsafe extern "system" fn(*mut c_void, i64) -> HResult,
        get_end_time: unsafe extern "system" fn(*mut c_void, *mut i64) -> HResult,
        set_end_time: unsafe extern "system" fn(*mut c_void, i64) -> HResult,
        get_min_seek_time: unsafe extern "system" fn(*mut c_void, *mut i64) -> HResult,
        set_min_seek_time: unsafe extern "system" fn(*mut c_void, i64) -> HResult,
        get_max_seek_time: unsafe extern "system" fn(*mut c_void, *mut i64) -> HResult,
        set_max_seek_time: unsafe extern "system" fn(*mut c_void, i64) -> HResult,
        get_position: unsafe extern "system" fn(*mut c_void, *mut i64) -> HResult,
        set_position: unsafe extern "system" fn(*mut c_void, i64) -> HResult,
    }
    const _: () = assert!(
        std::mem::size_of::<TimelineVtbl>() == 16 * std::mem::size_of::<usize>()
    );

    #[repr(C)]
    struct StreamReferenceStaticsVtbl {
        base: InspectableVtbl,
        create_from_file: usize,
        create_from_uri: usize,
        create_from_stream: unsafe extern "system" fn(
            *mut c_void,
            *mut c_void,
            *mut *mut c_void,
        ) -> HResult,
    }
    const _: () = assert!(
        std::mem::size_of::<StreamReferenceStaticsVtbl>()
            == 9 * std::mem::size_of::<usize>()
    );

    /// Référence de flux WinRT sur les octets de
    /// pochette, ou nul si une étape échoue (l'overlay
    /// texte reste publié, échec journalisé par
    /// l'appelant). Chaque pointeur intermédiaire est
    /// libéré sur tous les chemins ; la référence
    /// rendue appartient à l'appelant.
    /// Sûr si appelé avec des octets vivants pendant
    /// l'appel (`SHCreateMemStream` les copie).
    unsafe fn thumbnail_reference(bytes: &[u8]) -> *mut c_void {
        let len = match u32::try_from(bytes.len()) {
            Ok(len) if len > 0 => len,
            _ => return std::ptr::null_mut(),
        };
        let mem = SHCreateMemStream(bytes.as_ptr(), len);
        if mem.is_null() {
            return std::ptr::null_mut();
        }
        let mut stream: *mut c_void = std::ptr::null_mut();
        let hr = CreateRandomAccessStreamOverStream(
            mem,
            0,
            &IID_RANDOM_ACCESS_STREAM,
            &mut stream,
        );
        release(mem);
        if hr < 0 || stream.is_null() {
            return std::ptr::null_mut();
        }
        let class_id =
            HString::new("Windows.Storage.Streams.RandomAccessStreamReference");
        let mut statics: *mut c_void = std::ptr::null_mut();
        let hr = RoGetActivationFactory(
            class_id.as_raw(),
            &IID_STREAM_REFERENCE_STATICS,
            &mut statics,
        );
        if hr < 0 || statics.is_null() {
            release(stream);
            return std::ptr::null_mut();
        }
        let mut reference: *mut c_void = std::ptr::null_mut();
        let hr = (vtbl::<StreamReferenceStaticsVtbl>(statics).create_from_stream)(
            statics,
            stream,
            &mut reference,
        );
        release(statics);
        release(stream);
        if hr < 0 {
            release(reference);
            return std::ptr::null_mut();
        }
        reference
    }

    #[repr(C)]
    struct ButtonArgsVtbl {
        base: InspectableVtbl,
        get_button: GetI32Fn,
    }

    #[repr(C)]
    struct InteropVtbl {
        base: InspectableVtbl,
        get_for_window: unsafe extern "system" fn(
            *mut c_void,
            isize,
            *const Guid,
            *mut *mut c_void,
        ) -> HResult,
    }

    /// Vtable d'un objet COM/WinRT : premier champ de
    /// l'objet, jamais nul sur un pointeur valide.
    /// Sûr si `ptr` est une interface vivante du type
    /// `V` correspondant — garanti par les IID demandés
    /// à chaque obtention ci-dessous.
    unsafe fn vtbl<V>(ptr: *mut c_void) -> &'static V {
        &*(*(ptr as *const *const V))
    }

    unsafe fn release(ptr: *mut c_void) {
        if !ptr.is_null() {
            (vtbl::<InspectableVtbl>(ptr).release)(ptr);
        }
    }

    unsafe fn query_interface(ptr: *mut c_void, iid: &Guid) -> *mut c_void {
        let mut out: *mut c_void = std::ptr::null_mut();
        let hr = (vtbl::<InspectableVtbl>(ptr).query_interface)(ptr, iid, &mut out);
        if hr < 0 {
            std::ptr::null_mut()
        } else {
            out
        }
    }

    // ---- Handler ButtonPressed (objet COM à nous) ----

    #[repr(C)]
    struct HandlerVtbl {
        query_interface: QueryInterfaceFn,
        add_ref: RefCountFn,
        release: RefCountFn,
        invoke: unsafe extern "system" fn(
            *mut c_void,
            *mut c_void,
            *mut c_void,
        ) -> HResult,
    }

    #[repr(C)]
    struct Handler {
        vtbl: *const HandlerVtbl,
        refs: AtomicU32,
        sender: SyncSender<SmtcButton>,
    }

    // Le handler peut être invoqué depuis un thread
    // système : son seul état est le compteur atomique
    // et le canal borné, tous deux thread-safe.
    unsafe impl Send for Handler {}
    unsafe impl Sync for Handler {}

    static HANDLER_VTBL: HandlerVtbl = HandlerVtbl {
        query_interface: handler_query_interface,
        add_ref: handler_add_ref,
        release: handler_release,
        invoke: handler_invoke,
    };

    unsafe extern "system" fn handler_query_interface(
        this: *mut c_void,
        iid: *const Guid,
        out: *mut *mut c_void,
    ) -> HResult {
        if iid.is_null() || out.is_null() {
            return E_POINTER;
        }
        // Sûr : `this` est notre Handler, `iid`/`out`
        // vérifiés non nuls, contrat COM standard.
        unsafe {
            if *iid == IID_IUNKNOWN
                || *iid == IID_BUTTON_HANDLER
                || *iid == IID_IAGILE_OBJECT
            {
                *out = this;
                handler_add_ref(this);
                S_OK
            } else {
                *out = std::ptr::null_mut();
                E_NOINTERFACE
            }
        }
    }

    unsafe extern "system" fn handler_add_ref(this: *mut c_void) -> u32 {
        // Sûr : `this` est notre Handler vivant (le
        // système ne AddRef qu'un objet qu'il tient).
        let handler = unsafe { &*(this as *const Handler) };
        handler.refs.fetch_add(1, Ordering::Relaxed) + 1
    }

    unsafe extern "system" fn handler_release(this: *mut c_void) -> u32 {
        // Sûr : même contrat ; à zéro, plus aucune
        // référence système ni nôtre ne peut invoquer.
        let handler = unsafe { &*(this as *const Handler) };
        let remaining = handler.refs.fetch_sub(1, Ordering::AcqRel) - 1;
        if remaining == 0 {
            drop(unsafe { Box::from_raw(this as *mut Handler) });
        }
        remaining
    }

    unsafe extern "system" fn handler_invoke(
        _this: *mut c_void,
        _sender: *mut c_void,
        args: *mut c_void,
    ) -> HResult {
        // Aucun panic ne traverse la frontière COM ;
        // un échec interne est journalisé, pas masqué.
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if args.is_null() {
                return;
            }
            // Sûr : `args` est l'objet d'événement
            // système ; on demande explicitement
            // l'interface ButtonPressedEventArgs avant
            // de lire le bouton, et on la libère.
            unsafe {
                let typed = query_interface(args, &IID_BUTTON_ARGS);
                if typed.is_null() {
                    return;
                }
                let mut code: i32 = -1;
                let hr = (vtbl::<ButtonArgsVtbl>(typed).get_button)(typed, &mut code);
                release(typed);
                if hr < 0 {
                    return;
                }
                if let Some(button) = SmtcButton::from_code(code) {
                    // Canal borné côté interface : rafale
                    // ou interface gelée, on lâche le
                    // bouton plutôt que d'empiler.
                    let handler = &*(_this as *const Handler);
                    let _ = handler.sender.try_send(button);
                }
            }
        }));
        if caught.is_err() {
            eprintln!("[pandia-neuf] SMTC bouton : échec interne rattrapé");
        }
        S_OK
    }

    // ---- Contrôles ----

    pub struct Inner {
        smtc: *mut c_void,
        smtc2: *mut c_void,
        updater: *mut c_void,
        handler: *mut Handler,
        token: i64,
        ro_initialized: bool,
        enabled: bool,
        last_metadata: Option<(String, Option<String>, Option<String>, bool, Option<u64>)>,
        last_status: Option<i32>,
        last_timeline: Option<Timeline>,
        last_timeline_at: Option<Instant>,
        last_rate: Option<f64>,
        /// SMTC cassé en cours de média (échecs
        /// soutenus) : désactivé, hotkeys de retour,
        /// nouvel essai au prochain média.
        broken: bool,
        first_failure_at: Option<Instant>,
        /// Référence de flux de la pochette publiée,
        /// gardée vivante tant que l'overlay la montre
        /// (le Shell la lit de façon asynchrone) ;
        /// libérée au remplacement ou à l'extinction.
        thumbnail_ref: *mut c_void,
    }

    impl Inner {
        pub fn init(hwnd: isize, sender: SyncSender<SmtcButton>) -> Option<Inner> {
            // Sûr : appels WinRT documentés, chaque
            // pointeur obtenu est vérifié non nul avant
            // usage et libéré sur tous les chemins
            // d'échec ; le handler part avec un compteur
            // à 1 (notre référence) que le système
            // complétera par son AddRef à l'abonnement.
            unsafe {
                let hr = RoInitialize(RO_INIT_MULTITHREADED);
                let ro_initialized = hr >= 0;
                if !ro_initialized && hr != RPC_E_CHANGED_MODE {
                    eprintln!("[pandia-neuf] SMTC RoInitialize échec {hr:#010x}");
                    return None;
                }
                let cleanup_ro = |inner: Option<Inner>| {
                    if inner.is_none() && ro_initialized {
                        RoUninitialize();
                    }
                    inner
                };
                let class_id = HString::new("Windows.Media.SystemMediaTransportControls");
                let mut factory: *mut c_void = std::ptr::null_mut();
                let hr = RoGetActivationFactory(
                    class_id.as_raw(),
                    &IID_INTEROP,
                    &mut factory,
                );
                if hr < 0 || factory.is_null() {
                    eprintln!("[pandia-neuf] SMTC fabrique échec {hr:#010x}");
                    return cleanup_ro(None);
                }
                let mut smtc: *mut c_void = std::ptr::null_mut();
                let hr = (vtbl::<InteropVtbl>(factory).get_for_window)(
                    factory,
                    hwnd,
                    &IID_SMTC,
                    &mut smtc,
                );
                release(factory);
                if hr < 0 || smtc.is_null() {
                    eprintln!("[pandia-neuf] SMTC GetForWindow échec {hr:#010x}");
                    return cleanup_ro(None);
                }
                let smtc2 = query_interface(smtc, &IID_SMTC2);
                let mut updater: *mut c_void = std::ptr::null_mut();
                let hr = (vtbl::<SmtcVtbl>(smtc).get_display_updater)(smtc, &mut updater);
                if hr < 0 || updater.is_null() {
                    eprintln!("[pandia-neuf] SMTC DisplayUpdater échec {hr:#010x}");
                    release(smtc2);
                    release(smtc);
                    return cleanup_ro(None);
                }
                let handler = Box::into_raw(Box::new(Handler {
                    vtbl: &HANDLER_VTBL,
                    refs: AtomicU32::new(1),
                    sender,
                }));
                let mut token: i64 = 0;
                let hr = (vtbl::<SmtcVtbl>(smtc).add_button_pressed)(
                    smtc,
                    handler as *mut c_void,
                    &mut token,
                );
                if hr < 0 {
                    eprintln!("[pandia-neuf] SMTC ButtonPressed échec {hr:#010x}");
                    handler_release(handler as *mut c_void);
                    release(updater);
                    release(smtc2);
                    release(smtc);
                    return cleanup_ro(None);
                }
                // Désactivé tant qu'aucun média n'est
                // publié : l'overlay ne montre pas un
                // Pandia vide à l'état vide.
                let _ = (vtbl::<SmtcVtbl>(smtc).set_is_enabled)(smtc, false);
                Some(Inner {
                    smtc,
                    smtc2,
                    updater,
                    handler,
                    token,
                    ro_initialized,
                    enabled: false,
                    last_metadata: None,
                    last_status: None,
                    last_timeline: None,
                    last_timeline_at: None,
                    last_rate: None,
                    broken: false,
                    first_failure_at: None,
                    thumbnail_ref: std::ptr::null_mut(),
                })
            }
        }

        pub fn enabled(&self) -> bool {
            self.enabled
        }

        /// Publie l'instantané ; rend `true` si SMTC est
        /// actif (overlay branché, boutons routés).
        /// Échec d'activation = `false`, l'appelant
        /// retombe sur les hotkeys au lieu de croire
        /// l'overlay branché.
        pub fn update(&mut self, now: &NowPlaying) -> bool {
            if self.broken {
                return false;
            }
            let mut critical_failed = false;
            // Sûr : interfaces vivantes obtenues par IID
            // à l'init, libérées seulement au Drop ;
            // HSTRING temporaires vivantes pendant
            // chaque setter.
            unsafe {
                let v = vtbl::<SmtcVtbl>(self.smtc);
                if !self.enabled {
                    // Boutons ayant une action existante ;
                    // les autres explicitement éteints.
                    let _ = (v.set_is_play_enabled)(self.smtc, true);
                    let _ = (v.set_is_pause_enabled)(self.smtc, true);
                    let _ = (v.set_is_stop_enabled)(self.smtc, true);
                    let _ = (v.set_is_next_enabled)(self.smtc, true);
                    let _ = (v.set_is_previous_enabled)(self.smtc, true);
                    let _ = (v.set_is_record_enabled)(self.smtc, false);
                    let _ = (v.set_is_fast_forward_enabled)(self.smtc, true);
                    let _ = (v.set_is_rewind_enabled)(self.smtc, true);
                    let _ = (v.set_is_channel_up_enabled)(self.smtc, false);
                    let _ = (v.set_is_channel_down_enabled)(self.smtc, false);
                    if (v.set_is_enabled)(self.smtc, true) < 0 {
                        return false;
                    }
                    self.enabled = true;
                    self.last_metadata = None;
                    self.last_status = None;
                    self.last_timeline = None;
                    self.last_timeline_at = None;
                    self.last_rate = None;
                }
                let key = now.metadata_key();
                if self.last_metadata.as_ref() != Some(&key) {
                    if self.publish_metadata(now) {
                        self.last_metadata = Some(key);
                    } else {
                        critical_failed = true;
                    }
                }
                let status = now.playback_status();
                if self.last_status != Some(status) {
                    if (v.set_playback_status)(self.smtc, status) >= 0 {
                        self.last_status = Some(status);
                        // Pause/reprise : la position figée
                        // ou repartie republiée juste.
                        self.last_timeline_at = None;
                    } else {
                        critical_failed = true;
                    }
                }
                if !self.smtc2.is_null() {
                    let v2 = vtbl::<Smtc2Vtbl>(self.smtc2);
                    if self.last_rate != Some(now.speed)
                        && (v2.set_playback_rate)(self.smtc2, now.speed) >= 0
                    {
                        self.last_rate = Some(now.speed);
                    }
                    if let Some(timeline) = now.timeline() {
                        let since_ms = self
                            .last_timeline_at
                            .map(|t| {
                                u64::try_from(t.elapsed().as_millis())
                                    .unwrap_or(u64::MAX)
                            })
                            .unwrap_or(u64::MAX);
                        if timeline_due(
                            self.last_timeline,
                            timeline,
                            since_ms,
                            now.paused,
                            now.speed,
                        ) && self.publish_timeline(timeline)
                        {
                            self.last_timeline = Some(timeline);
                            self.last_timeline_at = Some(Instant::now());
                        }
                    }
                }
                if critical_failed {
                    let first = *self
                        .first_failure_at
                        .get_or_insert_with(Instant::now);
                    let now_ms = u64::try_from(first.elapsed().as_millis())
                        .unwrap_or(u64::MAX);
                    if sustained_failure(Some(0), now_ms) {
                        // SMTC cassé en cours de média :
                        // overlay éteint, hotkeys de retour
                        // (l'appelant lit le false), nouvel
                        // essai au prochain média seulement.
                        eprintln!(
                            "[pandia-neuf] SMTC en échec soutenu : repli touches média globales"
                        );
                        self.disable();
                        // Après disable, qui réarme pour le
                        // prochain média : cassé pour
                        // celui-ci seulement.
                        self.broken = true;
                        return false;
                    }
                } else {
                    self.first_failure_at = None;
                }
                true
            }
        }

        /// Titre/artiste/album dans l'overlay. `false`
        /// si l'essentiel (titre + Update) a échoué :
        /// on retentera au prochain cycle au lieu de
        /// marquer publié ce qui ne l'est pas.
        unsafe fn publish_metadata(&mut self, now: &NowPlaying) -> bool {
            let u = vtbl::<DisplayUpdaterVtbl>(self.updater);
            // Repartir propre à chaque média : aucun
            // artiste du morceau précédent ne survit.
            let _ = (u.clear_all)(self.updater);
            if (u.set_type)(self.updater, now.playback_type()) < 0 {
                return false;
            }
            // Pochette : posée avant l'Update final de
            // chaque branche. Échec = overlay texte seul,
            // journalisé, jamais un blocage du titre.
            if now.cover.is_none() && !self.thumbnail_ref.is_null() {
                release(self.thumbnail_ref);
                self.thumbnail_ref = std::ptr::null_mut();
            }
            if let Some(cover) = &now.cover {
                let reference = thumbnail_reference(&cover.bytes);
                if reference.is_null() {
                    eprintln!(
                        "[pandia-neuf] SMTC pochette : flux WinRT indisponible, overlay texte"
                    );
                } else if (u.set_thumbnail)(self.updater, reference) < 0 {
                    eprintln!(
                        "[pandia-neuf] SMTC pochette : Thumbnail refusée, overlay texte"
                    );
                    release(reference);
                } else {
                    // Gardée vivante jusqu'au remplacement
                    // ou à l'extinction : lecture Shell
                    // asynchrone, aucune course de durée
                    // de vie.
                    release(self.thumbnail_ref);
                    self.thumbnail_ref = reference;
                }
            }
            let title = HString::new(&now.title);
            let ok = if now.audio_only {
                let mut props: *mut c_void = std::ptr::null_mut();
                if (u.get_music_properties)(self.updater, &mut props) < 0
                    || props.is_null()
                {
                    false
                } else {
                    let m = vtbl::<MusicVtbl>(props);
                    let mut ok = (m.set_title)(props, title.as_raw()) >= 0;
                    if let Some(artist) = &now.artist {
                        let artist = HString::new(artist);
                        let _ = (m.set_artist)(props, artist.as_raw());
                        let _ = (m.set_album_artist)(props, artist.as_raw());
                    }
                    if let Some(album) = &now.album {
                        let music2 = query_interface(props, &IID_MUSIC2);
                        if !music2.is_null() {
                            let album = HString::new(album);
                            let _ = (vtbl::<Music2Vtbl>(music2).set_album_title)(
                                music2,
                                album.as_raw(),
                            );
                            release(music2);
                        }
                    }
                    ok = ok && (u.update)(self.updater) >= 0;
                    release(props);
                    ok
                }
            } else {
                let mut props: *mut c_void = std::ptr::null_mut();
                if (u.get_video_properties)(self.updater, &mut props) < 0
                    || props.is_null()
                {
                    false
                } else {
                    let v = vtbl::<VideoVtbl>(props);
                    let mut ok = (v.set_title)(props, title.as_raw()) >= 0;
                    if let Some(artist) = &now.artist {
                        let artist = HString::new(artist);
                        let _ = (v.set_subtitle)(props, artist.as_raw());
                    }
                    ok = ok && (u.update)(self.updater) >= 0;
                    release(props);
                    ok
                }
            };
            ok
        }

        unsafe fn publish_timeline(&mut self, timeline: Timeline) -> bool {
            let class_id =
                HString::new("Windows.Media.SystemMediaTransportControlsTimelineProperties");
            let mut instance: *mut c_void = std::ptr::null_mut();
            if RoActivateInstance(class_id.as_raw(), &mut instance) < 0
                || instance.is_null()
            {
                return false;
            }
            let typed = query_interface(instance, &IID_TIMELINE);
            release(instance);
            if typed.is_null() {
                return false;
            }
            let t = vtbl::<TimelineVtbl>(typed);
            let mut ok = (t.set_start_time)(typed, 0) >= 0;
            ok = ok && (t.set_end_time)(typed, timeline.end_ticks) >= 0;
            ok = ok && (t.set_min_seek_time)(typed, 0) >= 0;
            ok = ok && (t.set_max_seek_time)(typed, timeline.end_ticks) >= 0;
            ok = ok && (t.set_position)(typed, timeline.position_ticks) >= 0;
            if ok {
                let v2 = vtbl::<Smtc2Vtbl>(self.smtc2);
                ok = (v2.update_timeline_properties)(self.smtc2, typed) >= 0;
            }
            release(typed);
            ok
        }

        /// Overlay éteint, statut fermé, métadonnées
        /// effacées : sans média, Pandia ne tient ni
        /// l'overlay ni les touches.
        pub fn disable(&mut self) {
            // Retour sans média : un SMTC cassé pourra
            // être retenté au prochain média.
            self.broken = false;
            self.first_failure_at = None;
            if !self.thumbnail_ref.is_null() {
                // Sûr : référence obtenue à la
                // publication, libérée une seule fois.
                unsafe { release(self.thumbnail_ref) };
                self.thumbnail_ref = std::ptr::null_mut();
            }
            if !self.enabled {
                return;
            }
            self.enabled = false;
            self.last_metadata = None;
            self.last_status = None;
            self.last_timeline = None;
            self.last_timeline_at = None;
            self.last_rate = None;
            // Sûr : interfaces vivantes, voir update.
            unsafe {
                let v = vtbl::<SmtcVtbl>(self.smtc);
                let _ = (v.set_playback_status)(self.smtc, CLOSED_STATUS);
                let u = vtbl::<DisplayUpdaterVtbl>(self.updater);
                let _ = (u.clear_all)(self.updater);
                let _ = (u.update)(self.updater);
                let _ = (v.set_is_enabled)(self.smtc, false);
            }
        }
    }

    impl Drop for Inner {
        fn drop(&mut self) {
            // Ordre : désabonnement d'abord (plus aucun
            // Invoke nouveau), notre référence handler,
            // puis les interfaces, puis RoUninitialize
            // seulement si nous avions initialisé.
            // Sûr : chaque pointeur vient de l'init et
            // n'est libéré qu'ici, une seule fois.
            unsafe {
                self.disable();
                let v = vtbl::<SmtcVtbl>(self.smtc);
                let _ = (v.remove_button_pressed)(self.smtc, self.token);
                handler_release(self.handler as *mut c_void);
                release(self.updater);
                release(self.smtc2);
                release(self.smtc);
                if self.ro_initialized {
                    RoUninitialize();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boutons_codes_documentes_et_inconnus_ignores() {
        assert_eq!(SmtcButton::from_code(0), Some(SmtcButton::Play));
        assert_eq!(SmtcButton::from_code(1), Some(SmtcButton::Pause));
        assert_eq!(SmtcButton::from_code(2), Some(SmtcButton::Stop));
        assert_eq!(SmtcButton::from_code(6), Some(SmtcButton::Next));
        assert_eq!(SmtcButton::from_code(7), Some(SmtcButton::Previous));
        assert_eq!(SmtcButton::from_code(4), Some(SmtcButton::FastForward));
        assert_eq!(SmtcButton::from_code(5), Some(SmtcButton::Rewind));
        // Record, chaînes : aucune action existante,
        // ignorés jamais devinés.
        for code in [3, 8, 9, -1, 42] {
            assert_eq!(SmtcButton::from_code(code), None, "{code}");
        }
        for button in [
            SmtcButton::Play,
            SmtcButton::Pause,
            SmtcButton::Stop,
            SmtcButton::FastForward,
            SmtcButton::Rewind,
            SmtcButton::Next,
            SmtcButton::Previous,
        ] {
            assert_eq!(SmtcButton::from_code(button.code()), Some(button));
        }
    }

    #[test]
    fn boutons_redispatchent_les_actions_existantes() {
        use crate::actions::{classify_menu_id, MenuActionClass};
        // Play en pause et Pause en lecture basculent ;
        // Play en lecture et Pause en pause ne font
        // rien (pas de bascule inverse de l'intention).
        assert_eq!(button_key(SmtcButton::Play, true), Some(MediaKey::PlayPause));
        assert_eq!(button_key(SmtcButton::Play, false), None);
        assert_eq!(button_key(SmtcButton::Pause, false), Some(MediaKey::PlayPause));
        assert_eq!(button_key(SmtcButton::Pause, true), None);
        assert_eq!(button_key(SmtcButton::Next, true), Some(MediaKey::Next));
        assert_eq!(button_key(SmtcButton::Previous, false), Some(MediaKey::Previous));
        // Stop = fermer, playlist conservée, comme la
        // touche média ; jamais arrêter.
        assert_eq!(button_key(SmtcButton::Stop, false), Some(MediaKey::Stop));
        assert_eq!(MediaKey::Stop.menu_id(), "fichier.fermer");
        for key in MediaKey::ALL {
            assert_eq!(
                classify_menu_id(key.menu_id()),
                Some(MenuActionClass::Branchee),
                "{key:?}"
            );
        }
    }

    #[test]
    fn arbitrage_anti_double_bascule() {
        // SMTC actif : hotkeys désinscrits, une touche
        // n'arrive qu'une fois. SMTC absent : repli
        // hotkeys. Sans média : touches libres.
        assert_eq!(keys_owner(true, true), KeysOwner::Smtc);
        assert_eq!(keys_owner(true, false), KeysOwner::Hotkeys);
        assert_eq!(keys_owner(false, true), KeysOwner::Nobody);
        assert_eq!(keys_owner(false, false), KeysOwner::Nobody);
    }

    #[test]
    fn instantane_titre_artiste_album_assainis() {
        let now = NowPlaying::compose(
            "zelda.mp3",
            Some("  Thème   principal "),
            Some("Koji Kondo"),
            Some("Autre"),
            Some("Ocarina of Time"),
            true,
            false,
            None,
            30.0,
            180.0,
            1.0,
        );
        assert_eq!(now.title, "Thème principal");
        assert_eq!(now.artist.as_deref(), Some("Koji Kondo"));
        assert_eq!(now.album.as_deref(), Some("Ocarina of Time"));
        assert_eq!(now.playback_type(), 1);
        assert_eq!(now.playback_status(), 3);
        // Sans tags : titre d'état nettoyé, artiste et
        // album absents, jamais inventés.
        let film = NowPlaying::compose(
            "Clayface.mkv",
            None,
            None,
            Some("  "),
            None,
            false,
            true,
            None,
            0.0,
            5400.0,
            1.0,
        );
        assert!(!film.title.is_empty());
        assert_eq!(film.artist, None);
        assert_eq!(film.album, None);
        assert_eq!(film.playback_type(), 2);
        assert_eq!(film.playback_status(), 4);
        // Artiste d'album en repli, titre vide en
        // dernier recours non vide.
        let repli = NowPlaying::compose(
            "",
            Some(""),
            None,
            Some("Artiste Album"),
            None,
            true,
            true,
            None,
            f64::NAN,
            f64::INFINITY,
            f64::NAN,
        );
        assert_eq!(repli.title, "Pandia");
        assert_eq!(repli.artist.as_deref(), Some("Artiste Album"));
        assert_eq!((repli.position_s, repli.duration_s, repli.speed), (0.0, 0.0, 1.0));
        assert_eq!(repli.timeline(), None, "durée inconnue, rien d'inventé");
    }


    #[test]
    fn avance_retour_rapide_actions_existantes_et_gardes() {
        use crate::actions::{classify_menu_id, MenuActionClass};
        // ±5 s : actions de menu existantes, branchées.
        assert_eq!(
            button_action(SmtcButton::FastForward, false),
            Some("lecture.avancer_5s")
        );
        assert_eq!(
            button_action(SmtcButton::Rewind, true),
            Some("lecture.reculer_5s")
        );
        for id in ["lecture.avancer_5s", "lecture.reculer_5s"] {
            assert_eq!(classify_menu_id(id), Some(MenuActionClass::Branchee), "{id}");
        }
        // Pas de touche média équivalente inventée.
        assert_eq!(button_key(SmtcButton::FastForward, false), None);
        // Gardes : sans média inerte, modale bloque tout
        // sauf Play/Pause, Play en lecture ne bascule pas.
        assert_eq!(button_dispatch(SmtcButton::FastForward, false, false, false), None);
        assert_eq!(button_dispatch(SmtcButton::FastForward, false, true, true), None);
        assert_eq!(button_dispatch(SmtcButton::Next, false, true, true), None);
        assert_eq!(
            button_dispatch(SmtcButton::Pause, false, true, true),
            Some("lecture.pause")
        );
        assert_eq!(button_dispatch(SmtcButton::Play, false, true, false), None);
        assert_eq!(
            button_dispatch(SmtcButton::Rewind, false, true, false),
            Some("lecture.reculer_5s")
        );
    }

    #[test]
    fn pochette_dans_la_cle_de_publication() {
        let jpeg = {
            let mut v = vec![0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x11, 0x08];
            v.extend_from_slice(&300u16.to_be_bytes());
            v.extend_from_slice(&300u16.to_be_bytes());
            v.extend_from_slice(&[0x42; 32]);
            v
        };
        let cover = crate::cover_art::CoverArt::from_bytes(jpeg);
        let avec = NowPlaying::compose(
            "zelda.mp3", None, None, None, None, true, false, cover, 0.0, 60.0, 1.0,
        );
        let sans = NowPlaying::compose(
            "zelda.mp3", None, None, None, None, true, false, None, 0.0, 60.0, 1.0,
        );
        // Même titre, pochette en plus : republication.
        assert_ne!(avec.metadata_key(), sans.metadata_key());
        assert!(avec.cover.is_some());
        assert!(sans.cover.is_none());
    }

    #[test]
    fn timeline_ticks_bornes_et_rafraichissement() {
        let now = NowPlaying::compose(
            "Film", None, None, None, None, false, false, None, 65.5, 120.0, 2.0,
        );
        let timeline = now.timeline().unwrap();
        assert_eq!(timeline.position_ticks, 655_000_000);
        assert_eq!(timeline.end_ticks, 1_200_000_000);
        // Position au-delà de la durée bornée.
        let fin = NowPlaying::compose(
            "Film", None, None, None, None, false, false, None, 999.0, 120.0, 1.0,
        );
        assert_eq!(
            fin.timeline().unwrap().position_ticks,
            fin.timeline().unwrap().end_ticks
        );
        // Première publication toujours due.
        assert!(timeline_due(None, timeline, 0, false, 1.0));
        // Lecture continue : due chaque seconde, pas avant.
        let suivant = Timeline {
            position_ticks: timeline.position_ticks + 5_000_000,
            ..timeline
        };
        assert!(!timeline_due(Some(timeline), suivant, 500, false, 1.0));
        assert!(timeline_due(Some(timeline), suivant, 1_000, false, 1.0));
        // Pause figée : rien à republier.
        assert!(!timeline_due(Some(timeline), timeline, 60_000, true, 1.0));
        // Saut en pause comme en lecture : dû tout de suite.
        let saut = Timeline {
            position_ticks: timeline.position_ticks + 300_000_000,
            ..timeline
        };
        assert!(timeline_due(Some(timeline), saut, 100, true, 1.0));
        assert!(timeline_due(Some(timeline), saut, 100, false, 1.0));
        // À 2×, +1 s de position en 500 ms est normal :
        // pas de faux saut, publication seulement à 1 s.
        let rapide = Timeline {
            position_ticks: timeline.position_ticks + 10_000_000,
            ..timeline
        };
        assert!(!timeline_due(Some(timeline), rapide, 500, false, 2.0));
        // Durée changée (nouveau fichier) : dû.
        let autre = Timeline { end_ticks: 2_400_000_000, ..timeline };
        assert!(timeline_due(Some(timeline), autre, 0, true, 1.0));
    }

    #[test]
    fn echec_soutenu_rend_les_hotkeys() {
        assert!(!sustained_failure(None, 999_999));
        assert!(!sustained_failure(Some(1_000), 1_000));
        assert!(!sustained_failure(Some(1_000), 2_999));
        assert!(sustained_failure(Some(1_000), 3_000));
        assert!(sustained_failure(Some(1_000), 60_000));
    }

    #[test]
    fn controleur_inerte_sans_panique() {
        let (tx, _rx) = std::sync::mpsc::sync_channel(16);
        let mut smtc = Smtc::new(tx);
        // Sans fenêtre ni média : inerte, pas d'activité
        // prétendue. Hors Windows toujours inerte.
        assert!(!smtc.sync(0, None));
        let _now = NowPlaying::compose(
            "Film", None, None, None, None, false, false, None, 0.0, 60.0, 1.0,
        );
        #[cfg(not(windows))]
        {
            assert!(!smtc.sync(1234, Some(&_now)));
            assert!(!smtc.active());
        }
        smtc.shutdown();
        smtc.shutdown();
    }

    #[test]
    fn garde_source_branchement_interface() {
        // L'interface doit synchroniser SMTC avec
        // l'état réel, arbitrer les hotkeys (anti double
        // bascule), redispatcher les boutons via la
        // décision pure existante et arrêter SMTC à la
        // sortie. Aucun id d'action inventé.
        let main = include_str!("main.rs").replace("\r\n", "\n");
        for requis in [
            "pandia_neuf::smtc::Smtc::new(",
            "pandia_neuf::smtc::NowPlaying::compose(",
            "pandia_neuf::smtc::keys_owner(",
            "pandia_neuf::smtc::button_dispatch(",
            "smtc.borrow_mut().shutdown();",
        ] {
            assert!(main.contains(requis), "branchement absent : {requis}");
        }
    }
}
