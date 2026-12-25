//! Liaison libmpv du lecteur neuf, écrite d'après l'API
//! publique libmpv (client.h / render.h) : chargement
//! dynamique, render API OpenGL dans le framebuffer de la
//! fenêtre Slint (vidéo sous l'interface, une seule fenêtre,
//! pas de HWND enfant), thread d'événements `mpv_wait_event`
//! sans polling.
//!
//! Réglages « totale » (Redouane 14:23, aucune limite) :
//! décodage matériel auto, profil gpu-hq, deband,
//! interpolation display-resample, gros cache. Chaque option
//! refusée par la DLL est journalisée, jamais fatale : la
//! stabilité prime sur l'effet.

use crate::events::{EndFileReason, PlayerEvent};
use std::ffi::{c_char, c_int, c_void, CString};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::SyncSender;
use std::sync::OnceLock;

type Handle = *mut c_void;
type RenderCtx = *mut c_void;

const FORMAT_NONE: c_int = 0;
const FORMAT_STRING: c_int = 1;
const FORMAT_FLAG: c_int = 3;
const FORMAT_DOUBLE: c_int = 5;
const FORMAT_INT64: c_int = 4;
// mpv_format (client.h) : nœud, tableau de nœuds, map de nœuds.
const FORMAT_NODE: c_int = 6;
const FORMAT_NODE_ARRAY: c_int = 7;
const FORMAT_NODE_MAP: c_int = 8;

const PARAM_API_TYPE: c_int = 1;
const PARAM_OPENGL_INIT: c_int = 2;
const PARAM_OPENGL_FBO: c_int = 3;
const PARAM_FLIP_Y: c_int = 4;
// Rendu logiciel (render.h, MPV_RENDER_API_TYPE_SW) :
// surface mémoire du second moteur miniatures
// (seek_thumbnails.rs), prouvé sur la DLL embarquée.
const PARAM_SW_SIZE: c_int = 17;
const PARAM_SW_FORMAT: c_int = 18;
const PARAM_SW_STRIDE: c_int = 19;
const PARAM_SW_POINTER: c_int = 20;

// mpv_event_id (client.h)
const EV_SHUTDOWN: c_int = 1;
const EV_FILE_LOADED: c_int = 8;
const EV_END_FILE: c_int = 7;
const EV_PROPERTY_CHANGE: c_int = 22;

// mpv_end_file_reason (client.h). Pas de valeur 1 (retirée).
const END_FILE_REASON_EOF: c_int = 0;
const END_FILE_REASON_STOP: c_int = 2;
const END_FILE_REASON_QUIT: c_int = 3;
const END_FILE_REASON_ERROR: c_int = 4;
const END_FILE_REASON_REDIRECT: c_int = 5;

/// Propriétés observées (nom, format mpv). L'observation émet
/// immédiatement la valeur courante : au démarrage,
/// `playlist-pos` vaut -1 et `path` est indisponible (aucun
/// événement Path émis, propriété sans valeur). Une propriété
/// indisponible arrive en format NONE avec `data` nul
/// (contrat client.h), quel que soit le format demandé.
/// `audio-device`/`audio-device-list` alimentent le
/// rafraîchissement en direct du menu Périphérique de
/// sortie (branchement/débranchement ou bascule, menu
/// ouvert compris) ; la relecture à l'ouverture du menu et
/// la revérification au clic restent en filet si libmpv ne
/// notifie pas un changement de liste.
const OBSERVED_PROPERTIES: &[(&str, c_int)] = &[
    ("time-pos", FORMAT_DOUBLE),
    ("duration", FORMAT_DOUBLE),
    ("pause", FORMAT_FLAG),
    ("mute", FORMAT_FLAG),
    ("volume", FORMAT_DOUBLE),
    ("media-title", FORMAT_STRING),
    ("path", FORMAT_STRING),
    ("playlist-pos", FORMAT_INT64),
    ("frame-drop-count", FORMAT_INT64),
    ("demuxer-cache-duration", FORMAT_DOUBLE),
    ("speed", FORMAT_DOUBLE),
    ("audio-device", FORMAT_STRING),
    ("audio-device-list", FORMAT_NODE),
    // `keep-open=yes` : le dernier élément n'émet jamais
    // END_FILE, seule cette propriété signale la vraie fin.
    ("eof-reached", FORMAT_FLAG),
];

fn end_file_reason(code: c_int) -> EndFileReason {
    match code {
        END_FILE_REASON_EOF => EndFileReason::Eof,
        END_FILE_REASON_STOP => EndFileReason::Stop,
        END_FILE_REASON_QUIT => EndFileReason::Quit,
        END_FILE_REASON_ERROR => EndFileReason::Error,
        END_FILE_REASON_REDIRECT => EndFileReason::Redirect,
        other => EndFileReason::Unknown(other),
    }
}

/// Événements d'un `MPV_EVENT_END_FILE`. Erreur de lecture
/// (`error < 0`, raison Error chez mpv) : l'`Error` historique
/// d'abord, puis `EndFile(Error)`, pour ne pas casser le
/// traitement d'erreur existant tout en signalant la fin.
fn end_file_events(reason_code: c_int, error: c_int) -> Vec<PlayerEvent> {
    let reason = end_file_reason(reason_code);
    if error < 0 {
        vec![
            PlayerEvent::Error(format!("Lecture impossible (code libmpv {error})")),
            PlayerEvent::EndFile(reason),
        ]
    } else {
        vec![PlayerEvent::EndFile(reason)]
    }
}

/// Traduit un `MPV_EVENT_PROPERTY_CHANGE` déjà nommé en
/// événement interface, en copiant toute valeur hors de la
/// mémoire libmpv (valide seulement jusqu'au prochain
/// `mpv_wait_event` : rien n'est conservé par pointeur, et
/// le nœud d'événement appartient à libmpv, donc jamais
/// libéré ici, contrairement à celui de `mpv_get_property`).
///
/// `data` nul ou format NONE = propriété indisponible :
/// aucun événement, sauf périphériques audio où
/// l'indisponibilité est elle-même signalée (`None`) pour
/// que l'interface garde sa liste précédente en le sachant.
///
/// # Safety
/// `data` doit suivre le contrat client.h pour `format` :
/// pointeur sur la valeur du format annoncé (chaîne C pour
/// STRING via un `*const c_char`, `mpv_node` pour NODE…),
/// ou nul. Tout format inattendu est ignoré sans lecture.
unsafe fn property_change_event(
    name: &str,
    format: c_int,
    data: *mut c_void,
) -> Option<PlayerEvent> {
    if data.is_null() || format == FORMAT_NONE {
        return match name {
            "audio-device" => Some(PlayerEvent::AudioDeviceChanged(None)),
            "audio-device-list" => Some(PlayerEvent::AudioDeviceListChanged(None)),
            _ => None,
        };
    }
    // SAFETY : délégué à l'appelant, voir ci-dessus ; chaque
    // branche ne lit que le type de son format exact.
    unsafe {
        match (name, format) {
            ("time-pos", FORMAT_DOUBLE) =>
                Some(PlayerEvent::Position(*(data as *const f64))),
            ("duration", FORMAT_DOUBLE) =>
                Some(PlayerEvent::Duration(*(data as *const f64))),
            ("volume", FORMAT_DOUBLE) =>
                Some(PlayerEvent::Volume(*(data as *const f64))),
            ("speed", FORMAT_DOUBLE) =>
                Some(PlayerEvent::Speed(*(data as *const f64))),
            ("demuxer-cache-duration", FORMAT_DOUBLE) =>
                Some(PlayerEvent::Buffered(*(data as *const f64))),
            ("frame-drop-count", FORMAT_INT64) =>
                Some(PlayerEvent::FrameDrops(*(data as *const i64))),
            ("playlist-pos", FORMAT_INT64) =>
                Some(PlayerEvent::PlaylistPos(*(data as *const i64))),
            ("pause", FORMAT_FLAG) =>
                Some(PlayerEvent::Paused(*(data as *const c_int) != 0)),
            ("mute", FORMAT_FLAG) =>
                Some(PlayerEvent::Muted(*(data as *const c_int) != 0)),
            ("eof-reached", FORMAT_FLAG) =>
                Some(PlayerEvent::EofReached(*(data as *const c_int) != 0)),
            ("media-title" | "path" | "audio-device", FORMAT_STRING) => {
                let p = *(data as *const *const c_char);
                if p.is_null() {
                    // Chaîne absente : indisponible signalée
                    // pour le périphérique, silence sinon.
                    return (name == "audio-device")
                        .then_some(PlayerEvent::AudioDeviceChanged(None));
                }
                let value = std::ffi::CStr::from_ptr(p)
                    .to_string_lossy()
                    .into_owned();
                Some(match name {
                    "path" => PlayerEvent::Path(value),
                    "audio-device" => PlayerEvent::AudioDeviceChanged(Some(value)),
                    _ => PlayerEvent::Title(value),
                })
            }
            ("audio-device-list", FORMAT_NODE) => {
                // Copie bornée immédiate ; le nœud reste à
                // libmpv (pas de mpv_free_node_contents ici).
                Some(PlayerEvent::AudioDeviceListChanged(node_maps(
                    &*(data as *const MpvNode),
                )))
            }
            // Format inattendu pour ce nom (y compris liste
            // audio non-nœud) : rien lu, indisponibilité
            // signalée pour la liste afin de garder l'ancienne.
            ("audio-device-list", _) =>
                Some(PlayerEvent::AudioDeviceListChanged(None)),
            ("audio-device", _) => Some(PlayerEvent::AudioDeviceChanged(None)),
            _ => None,
        }
    }
}

#[repr(C)]
struct RenderParam { kind: c_int, data: *mut c_void }
#[repr(C)]
struct OpenGlInitParams {
    get_proc_address: extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
    ctx: *mut c_void,
}
#[repr(C)]
struct OpenGlFbo { fbo: c_int, w: c_int, h: c_int, internal_format: c_int }
#[repr(C)]
struct MpvEvent {
    event_id: c_int,
    error: c_int,
    reply_userdata: u64,
    data: *mut c_void,
}
#[repr(C)]
struct MpvEventProperty {
    name: *const c_char,
    format: c_int,
    data: *mut c_void,
}
/// Début de `mpv_event_end_file` (client.h) : seuls `reason`
/// et `error` sont lus, les champs playlist suivants ne nous
/// servent pas (playlist-pos/path sont observés à part).
#[repr(C)]
struct MpvEventEndFile {
    reason: c_int,
    error: c_int,
}

/// `mpv_node` (client.h) : union de valeur puis format.
/// Seules les formes tableau/map/chaîne sont lues ici
/// (`audio-device-list` : liste de maps `name`/`description`).
#[repr(C)]
#[derive(Clone, Copy)]
union MpvNodeUnion {
    string: *mut c_char,
    flag: c_int,
    int64: i64,
    double: f64,
    list: *mut MpvNodeList,
    byte_array: *mut c_void,
}
#[repr(C)]
struct MpvNode {
    u: MpvNodeUnion,
    format: c_int,
}
/// `mpv_node_list` (client.h) : pour une map, `keys` est
/// parallèle à `values` ; pour un tableau, `keys` est nul.
#[repr(C)]
struct MpvNodeList {
    num: c_int,
    values: *mut MpvNode,
    keys: *mut *mut c_char,
}

type FnApiVersion = unsafe extern "C" fn() -> std::os::raw::c_ulong;
type FnCreate = unsafe extern "C" fn() -> Handle;
type FnInitialize = unsafe extern "C" fn(Handle) -> c_int;
type FnSetOption = unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> c_int;
type FnCommand = unsafe extern "C" fn(Handle, *const *const c_char) -> c_int;
type FnSetProperty = unsafe extern "C" fn(Handle, *const c_char, c_int, *mut c_void) -> c_int;
type FnObserve = unsafe extern "C" fn(Handle, u64, *const c_char, c_int) -> c_int;
type FnWaitEvent = unsafe extern "C" fn(Handle, f64) -> *mut MpvEvent;
type FnWakeup = unsafe extern "C" fn(Handle);
type FnGetString = unsafe extern "C" fn(Handle, *const c_char) -> *mut c_char;
type FnGetProperty = unsafe extern "C" fn(Handle, *const c_char, c_int, *mut c_void) -> c_int;
type FnFreeNodeContents = unsafe extern "C" fn(*mut MpvNode);
type FnFree = unsafe extern "C" fn(*mut c_void);
type FnTerminate = unsafe extern "C" fn(Handle);
type FnRenderCreate = unsafe extern "C" fn(*mut RenderCtx, Handle, *mut RenderParam) -> c_int;
type FnRender = unsafe extern "C" fn(RenderCtx, *mut RenderParam) -> c_int;
type FnRenderFree = unsafe extern "C" fn(RenderCtx);
type FnRenderCallback =
    unsafe extern "C" fn(RenderCtx, Option<extern "C" fn(*mut c_void)>, *mut c_void);
type FnRenderUpdate = unsafe extern "C" fn(RenderCtx) -> u64;

struct Api {
    _lib: libloading::Library,
    create: FnCreate,
    initialize: FnInitialize,
    set_option: FnSetOption,
    command: FnCommand,
    set_property: FnSetProperty,
    observe: FnObserve,
    wait_event: FnWaitEvent,
    wakeup: FnWakeup,
    get_string: FnGetString,
    get_property: FnGetProperty,
    free_node_contents: FnFreeNodeContents,
    free: FnFree,
    terminate: FnTerminate,
    render_create: FnRenderCreate,
    render: FnRender,
    render_free: FnRenderFree,
    render_callback: FnRenderCallback,
    render_update: FnRenderUpdate,
}

/// Nom de la bibliothèque distribuée avec Pandia.
#[cfg(windows)]
const LIBMPV_FILE: &str = "libmpv-2.dll";
#[cfg(not(windows))]
const LIBMPV_FILE: &str = "libmpv.so.2";

fn dir_name_is(dir: &Path, names: &[&str]) -> bool {
    dir.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| names.iter().any(|w| n.eq_ignore_ascii_case(w)))
}

/// Racine du projet quand l'exécutable vit dans la sortie
/// Cargo d'un clone de développement :
/// `<projet>/target/<profil>[/deps|examples]/pandia-neuf`,
/// ou avec triple de cible entre `target` et le profil.
/// La DLL de développement est posée à la racine du projet,
/// pas dans `target/<profil>` : sans ce candidat, lancer
/// l'exécutable fraîchement compilé donnait un état vide sans
/// moteur et un film noir (vidéos de Redouane, 20 déc. 2026).
///
/// Borné à ces formes exactes, et la racine rendue doit
/// contenir un `Cargo.toml` (vérifié par l'appelant) :
/// aucun ancêtre arbitraire n'est fouillé, une forme mimée
/// sans projet Cargo ne charge rien. Un exécutable installé
/// ou portable garde la DLL à côté de lui, trouvée avant
/// ce candidat.
fn cargo_project_root(exe_dir: &Path) -> Option<PathBuf> {
    // Remonte jusqu'au dossier `target`, puis rend son parent.
    // `levels` = dossiers connus entre l'exécutable et
    // `target` inclus, validés un par un ci-dessous.
    let mut dir = exe_dir;
    if dir_name_is(dir, &["deps", "examples"]) {
        dir = dir.parent()?;
    }
    if !dir_name_is(dir, &["release", "debug"]) {
        return None;
    }
    dir = dir.parent()?;
    if !dir_name_is(dir, &["target"]) {
        // Triple de cible : target/<triple>/<profil>.
        dir = dir.parent()?;
        if !dir_name_is(dir, &["target"]) {
            return None;
        }
    }
    dir.parent().map(Path::to_path_buf)
}

/// Candidats libmpv, dans l'ordre : variable d'environnement
/// non vide (choix explicite), dossier de l'exécutable
/// (installation et portable), racine du projet pour un
/// exécutable de développement Cargo, puis nom système hors
/// Windows seulement. Sous Windows, aucun nom nu :
/// LoadLibrary chercherait dans le dossier courant et le
/// PATH (DLL planting).
fn lib_candidates_from(explicit: Option<PathBuf>, exe_dir: Option<&Path>) -> Vec<PathBuf> {
    lib_candidates_checked(explicit, exe_dir, |root| {
        root.join("Cargo.toml").is_file()
    })
}

fn lib_candidates_checked(
    explicit: Option<PathBuf>,
    exe_dir: Option<&Path>,
    root_is_project: impl Fn(&Path) -> bool,
) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let mut push = |path: PathBuf| {
        if !out.contains(&path) {
            out.push(path);
        }
    };
    // Choix explicite absolu seulement : une valeur relative
    // ou un nom nu rouvrirait la recherche dans le dossier
    // courant et le PATH que les autres candidats évitent.
    if let Some(path) = explicit.filter(|p| p.is_absolute()) {
        push(path);
    }
    if let Some(dir) = exe_dir {
        push(dir.join(LIBMPV_FILE));
        // Racine absolue et vrai projet Cargo seulement :
        // un chemin relatif rendrait un candidat nu ou
        // relatif au dossier courant, une forme mimée sans
        // Cargo.toml ne prouve aucun clone de développement.
        if let Some(root) = cargo_project_root(dir)
            .filter(|root| root.is_absolute() && root_is_project(root))
        {
            push(root.join(LIBMPV_FILE));
        }
    }
    #[cfg(not(windows))]
    {
        push(PathBuf::from("libmpv.so.2"));
        push(PathBuf::from("libmpv.so"));
    }
    out
}

/// Notice courte et actionnable quand le moteur n'a pas pu
/// démarrer (DLL absente ou incompatible partout). Le détail
/// technique (chemins essayés, erreurs système) reste dans
/// la console et le journal : à l'écran, un non-développeur
/// doit lire quoi faire, pas un chemin de 200 caractères.
/// Persistante tant que le moteur est absent (main.rs) :
/// une erreur fatale ne s'efface pas après 3 secondes en
/// laissant un état vide propre puis un film noir sans cause.
pub fn engine_unavailable_notice(lang_en: bool) -> &'static str {
    if lang_en {
        "Video engine unavailable: reinstall Pandia (libmpv DLL missing)."
    } else {
        "Moteur vidéo indisponible : réinstallez Pandia (DLL libmpv manquante)."
    }
}

pub fn lib_candidates() -> Vec<PathBuf> {
    let explicit = std::env::var("PANDIA_LIBMPV")
        .ok()
        .filter(|p| !p.trim().is_empty())
        .map(PathBuf::from);
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    lib_candidates_from(explicit, exe_dir.as_deref())
}

/// Charge l'API complète depuis une bibliothèque déjà
/// ouverte. Un symbole manquant = bibliothèque incompatible,
/// refusée entière (jamais une API à moitié branchée).
fn api_from_lib(lib: libloading::Library) -> Result<Api, String> {
    macro_rules! sym {
        ($name:literal) => {{
            let s: libloading::Symbol<_> = unsafe {
                lib.get($name)
                    .map_err(|e| format!("symbole {} : {e}", String::from_utf8_lossy($name).trim_end_matches(char::from(0))))?
            };
            *s
        }};
    }
    // ABI : majeure 2 exigée (libmpv-2), sinon incompatible
    // même si tous les symboles existent.
    let api_version: FnApiVersion = sym!(b"mpv_client_api_version\0");
    let version = unsafe { api_version() };
    if version >> 16 != 2 {
        return Err(format!(
            "version d'API libmpv incompatible ({}.{})",
            version >> 16,
            version & 0xffff
        ));
    }
    Ok(Api {
        create: sym!(b"mpv_create\0"),
        initialize: sym!(b"mpv_initialize\0"),
        set_option: sym!(b"mpv_set_option_string\0"),
        command: sym!(b"mpv_command\0"),
        set_property: sym!(b"mpv_set_property\0"),
        observe: sym!(b"mpv_observe_property\0"),
        wait_event: sym!(b"mpv_wait_event\0"),
        wakeup: sym!(b"mpv_wakeup\0"),
        get_string: sym!(b"mpv_get_property_string\0"),
        get_property: sym!(b"mpv_get_property\0"),
        free_node_contents: sym!(b"mpv_free_node_contents\0"),
        free: sym!(b"mpv_free\0"),
        terminate: sym!(b"mpv_terminate_destroy\0"),
        render_create: sym!(b"mpv_render_context_create\0"),
        render: sym!(b"mpv_render_context_render\0"),
        render_free: sym!(b"mpv_render_context_free\0"),
        render_callback: sym!(b"mpv_render_context_set_update_callback\0"),
        render_update: sym!(b"mpv_render_context_update\0"),
        _lib: lib,
    })
}

/// Charge une bibliothèque candidate. Sous Windows, les
/// dépendances de libmpv sont cherchées dans le dossier de
/// la DLL elle-même (racine du projet en développement,
/// dossier d'installation sinon), le dossier de
/// l'exécutable et System32 — jamais le dossier courant ni
/// le PATH, où un tiers pourrait poser une dépendance.
fn load_library(path: &Path) -> Result<libloading::Library, libloading::Error> {
    #[cfg(windows)]
    {
        use libloading::os::windows::{
            Library, LOAD_LIBRARY_SEARCH_APPLICATION_DIR,
            LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR,
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        };
        unsafe {
            Library::load_with_flags(
                path,
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR
                    | LOAD_LIBRARY_SEARCH_APPLICATION_DIR
                    | LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
            .map(libloading::Library::from)
        }
    }
    #[cfg(not(windows))]
    unsafe {
        libloading::Library::new(path)
    }
}

/// Essaie chaque candidat jusqu'au bout : une libmpv
/// chargeable mais incompatible (symbole manquant, mauvaise
/// version posée à côté de l'exécutable) ne bloque plus le
/// repli vers le candidat suivant. Doublons ignorés, toutes
/// les erreurs rapportées si aucun candidat ne convient.
fn load_api_from(candidates: &[PathBuf]) -> Result<Api, String> {
    let mut errors: Vec<String> = Vec::new();
    let mut seen: Vec<&PathBuf> = Vec::new();
    for path in candidates {
        if seen.contains(&path) {
            continue;
        }
        seen.push(path);
        match load_library(path) {
            Ok(lib) => match api_from_lib(lib) {
                Ok(api) => {
                    if !errors.is_empty() {
                        eprintln!(
                            "[pandia-neuf] libmpv repli vers {} après échec(s) : {}",
                            path.display(),
                            errors.join(" ; ")
                        );
                    }
                    return Ok(api);
                }
                Err(e) => errors.push(format!("{}: {e}", path.display())),
            },
            Err(e) => errors.push(format!("{}: {e}", path.display())),
        }
    }
    Err(format!("libmpv introuvable ou incompatible ({})", errors.join(" ; ")))
}

fn load_api() -> Result<Api, String> {
    load_api_from(&lib_candidates())
}

/// Résolution OpenGL : wgl sous Windows, EGL/GLX sous Linux.
extern "C" fn get_proc_address(_ctx: *mut c_void, name: *const c_char) -> *mut c_void {
    if name.is_null() {
        return std::ptr::null_mut();
    }
    static LIBS: OnceLock<Vec<libloading::Library>> = OnceLock::new();
    let libs = LIBS.get_or_init(|| {
        ["opengl32.dll", "libEGL.so.1", "libGL.so.1"]
            .iter()
            .filter_map(|n| unsafe { libloading::Library::new(n).ok() })
            .collect()
    });
    type GetProc = unsafe extern "C" fn(*const c_char) -> *mut c_void;
    for lib in libs {
        for fname in [b"wglGetProcAddress\0".as_slice(), b"eglGetProcAddress\0", b"glXGetProcAddressARB\0"] {
            if let Ok(f) = unsafe { lib.get::<GetProc>(fname) } {
                let p = unsafe { f(name) };
                // wglGetProcAddress peut renvoyer 0,1,2,3,-1 en échec.
                if !p.is_null() && (p as usize) > 3 && p as usize != usize::MAX {
                    return p;
                }
            }
        }
        let cname = unsafe { std::ffi::CStr::from_ptr(name) }.to_bytes_with_nul();
        if let Ok(sym) = unsafe { lib.get::<unsafe extern "C" fn()>(cname) } {
            // Adresse du symbole elle-même, pas les octets à cette adresse.
            let f: unsafe extern "C" fn() = *sym;
            return f as *mut c_void;
        }
    }
    std::ptr::null_mut()
}

/// Options de lecture : qualité maximale, cache borné
/// (défauts libmpv 150/50 Mio, audit 23 déc. 2026 : le
/// cache 1 Gio/512 Mio mesurait ~1,2 Go de RAM en lecture).
/// Refus journalisé, jamais fatal.
pub const OPTIONS: &[(&str, &str)] = &[
    ("vo", "libmpv"),
    ("hwdec", "auto-safe"),
    ("profile", "gpu-hq"),
    ("deband", "yes"),
    // Synchro audio : display-resample restait inactif
    // (display-sync-active=no, aucune fréquence d'écran
    // fournie au rendu Slint) et l'interpolation ne
    // faisait rien. Une vraie option d'interpolation
    // fournira la fréquence et une boucle vsync.
    ("video-sync", "audio"),
    // L'interface et le rendu partagent un seul thread :
    // par défaut (0,050 s), mpv_render_context_render
    // attend l'heure d'affichage de l'image et fige ce
    // thread ~37 ms sur 42 à 24 i/s. À zéro, l'appel rend
    // la main tout de suite (recommandation render.h,
    // MPV_RENDER_PARAM_BLOCK_FOR_TARGET_TIME).
    ("video-timing-offset", "0"),
    ("interpolation", "no"),
    ("cache", "yes"),
    ("demuxer-max-bytes", "157286400"),
    ("demuxer-max-back-bytes", "52428800"),
    ("keep-open", "yes"),
    ("idle", "yes"),
    ("osc", "no"),
    ("osd-level", "0"),
    ("input-default-bindings", "no"),
    ("sub-auto", "fuzzy"),
    ("screenshot-format", "png"),
    ("ytdl", "no"),
    ("config", "no"),
    ("load-scripts", "no"),
    ("terminal", "no"),
];

pub struct Mpv {
    api: std::sync::Arc<Api>,
    handle: Handle,
    render_ctx: RenderCtx,
    pub refused_options: Vec<String>,
    stopping: std::sync::Arc<AtomicBool>,
    speed_bits: std::sync::Arc<std::sync::atomic::AtomicU64>,
    event_thread: Option<std::thread::JoinHandle<()>>,
}

// Handle utilisé depuis le thread principal (rendu/commandes)
// et le thread d'événements (wait_event seul), comme le
// recommande la documentation libmpv.
unsafe impl Send for Mpv {}

impl Mpv {
    pub fn new() -> Result<Self, String> {
        // Vidéo en ligne façon Nami : hook yt-dlp actif
        // seulement si notre copie vérifiée est installée,
        // pointé sur elle seule (jamais le PATH système).
        // Absente : `ytdl=no` des options de base, aucun
        // exécutable externe lancé.
        if crate::ytdlp::is_installed() {
            let script_opts = crate::ytdlp::script_opts_value(
                &crate::ytdlp::exe_path());
            Self::new_with_overrides(&[
                ("ytdl", "yes"),
                ("script-opts", &script_opts),
            ])
        } else {
            Self::new_with_overrides(&[])
        }
    }

    /// Comme `new`, avec des options remplacées avant
    /// initialisation (sonde de performance : `vo=null`,
    /// `ao=null` pour décoder sans écran ni son). Une
    /// surcharge remplace l'option de même nom, jamais un
    /// doublon posé après coup.
    pub fn new_with_overrides(overrides: &[(&str, &str)]) -> Result<Self, String> {
        let api = std::sync::Arc::new(load_api()?);
        let handle = unsafe { (api.create)() };
        if handle.is_null() {
            return Err("mpv_create a échoué".into());
        }
        let mut mpv = Mpv { api, handle, render_ctx: std::ptr::null_mut(), refused_options: Vec::new(), stopping: std::sync::Arc::new(AtomicBool::new(false)), speed_bits: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(1.0f64.to_bits())), event_thread: None };
        let options: Vec<(&str, &str)> = OPTIONS
            .iter()
            .map(|(name, value)| {
                overrides
                    .iter()
                    .find(|(n, _)| n == name)
                    .map(|(_, v)| (*name, *v))
                    .unwrap_or((*name, *value))
            })
            .chain(
                overrides
                    .iter()
                    .filter(|(n, _)| !OPTIONS.iter().any(|(name, _)| name == n))
                    .copied(),
            )
            .collect();
        for (name, value) in &options {
            let n = CString::new(*name).unwrap();
            let v = CString::new(*value).unwrap();
            let rc = unsafe { (mpv.api.set_option)(mpv.handle, n.as_ptr(), v.as_ptr()) };
            if rc < 0 {
                mpv.refused_options.push(format!("{name}={value} (code {rc})"));
            }
        }
        let rc = unsafe { (mpv.api.initialize)(mpv.handle) };
        if rc < 0 {
            return Err(format!("mpv_initialize a échoué (code {rc})"));
        }
        Ok(mpv)
    }

    pub fn init_render(
        &mut self,
        on_frame: extern "C" fn(*mut c_void),
        userdata: *mut c_void,
    ) -> Result<(), String> {
        if !self.render_ctx.is_null() {
            return Ok(());
        }
        let mut init = OpenGlInitParams { get_proc_address, ctx: std::ptr::null_mut() };
        let api_type = CString::new("opengl").unwrap();
        let mut params = [
            RenderParam { kind: PARAM_API_TYPE, data: api_type.as_ptr() as *mut c_void },
            RenderParam { kind: PARAM_OPENGL_INIT, data: &mut init as *mut _ as *mut c_void },
            RenderParam { kind: 0, data: std::ptr::null_mut() },
        ];
        let rc = unsafe {
            (self.api.render_create)(&mut self.render_ctx, self.handle, params.as_mut_ptr())
        };
        if rc < 0 || self.render_ctx.is_null() {
            return Err(format!("mpv_render_context_create a échoué (code {rc})"));
        }
        unsafe { (self.api.render_callback)(self.render_ctx, Some(on_frame), userdata) };
        Ok(())
    }

    pub fn detach_callback(&self) {
        if !self.render_ctx.is_null() {
            unsafe { (self.api.render_callback)(self.render_ctx, None, std::ptr::null_mut()) };
        }
    }

    /// Contexte de rendu logiciel du second moteur
    /// miniatures (seek_thumbnails.rs) : aucun contexte
    /// GL, aucune fenêtre, image dans un tampon mémoire.
    /// À créer avant tout loadfile (contrat render.h),
    /// sur le thread qui rendra.
    pub fn init_render_sw(&mut self) -> Result<(), String> {
        if !self.render_ctx.is_null() {
            return Ok(());
        }
        let api_type = CString::new("sw").unwrap();
        let mut params = [
            RenderParam { kind: PARAM_API_TYPE, data: api_type.as_ptr() as *mut c_void },
            RenderParam { kind: 0, data: std::ptr::null_mut() },
        ];
        let rc = unsafe {
            (self.api.render_create)(&mut self.render_ctx, self.handle, params.as_mut_ptr())
        };
        if rc < 0 || self.render_ctx.is_null() {
            self.render_ctx = std::ptr::null_mut();
            return Err(format!(
                "mpv_render_context_create (logiciel) a échoué (code {rc})"
            ));
        }
        Ok(())
    }

    /// Rend l'image courante en `rgb0` (4 octets par
    /// pixel, alpha laissé à 0 par libmpv) dans `buf`,
    /// exactement `width * height * 4` octets. `false`
    /// si contexte absent, dimensions ou tampon invalides,
    /// ou refus libmpv : jamais d'écriture hors bornes.
    pub fn render_sw(&self, width: i32, height: i32, buf: &mut [u8]) -> bool {
        if self.render_ctx.is_null() || width <= 0 || height <= 0 {
            return false;
        }
        let stride = width as usize * 4;
        if buf.len() != stride * height as usize {
            return false;
        }
        let mut size = [width, height];
        let format = CString::new("rgb0").unwrap();
        let mut stride_v = stride;
        let mut params = [
            RenderParam { kind: PARAM_SW_SIZE, data: size.as_mut_ptr() as *mut c_void },
            RenderParam { kind: PARAM_SW_FORMAT, data: format.as_ptr() as *mut c_void },
            RenderParam { kind: PARAM_SW_STRIDE, data: &mut stride_v as *mut _ as *mut c_void },
            RenderParam { kind: PARAM_SW_POINTER, data: buf.as_mut_ptr() as *mut c_void },
            RenderParam { kind: 0, data: std::ptr::null_mut() },
        ];
        let rc = unsafe { (self.api.render)(self.render_ctx, params.as_mut_ptr()) };
        rc >= 0
    }

    /// Drapeaux de mise à jour du contexte de rendu
    /// (render.h) : bit 0 = nouvelle image prête. Sans
    /// cet appel avant le rendu logiciel, l'image rendue
    /// peut avoir un seek de retard (prouvé sur la DLL
    /// embarquée le 21 déc. 2026, décodage matériel).
    pub fn render_update_flags(&self) -> u64 {
        if self.render_ctx.is_null() {
            return 0;
        }
        unsafe { (self.api.render_update)(self.render_ctx) }
    }

    /// Attente d'événement bornée pour le second moteur
    /// miniatures (pas de thread d'événements dédié) :
    /// rend (identifiant, erreur, raison de fin) ou
    /// `None` au délai. La raison n'est lue que pour
    /// `MPV_EVENT_END_FILE`, immédiatement, avant tout
    /// autre `mpv_wait_event` (contrat client.h : `data`
    /// vit jusqu'au prochain appel) ; elle distingue
    /// l'ancien fichier arrêté par un `loadfile replace`
    /// (raison STOP) d'un vrai échec de chargement
    /// (raison ERROR). Jamais utilisée par le moteur
    /// principal, dont le thread d'événements possède
    /// `mpv_wait_event`.
    pub fn wait_event_raw(
        &self,
        timeout_s: f64,
    ) -> Option<(i32, i32, Option<i32>)> {
        let timeout = if timeout_s.is_finite() { timeout_s.max(0.0) } else { 0.0 };
        let ev = unsafe { (self.api.wait_event)(self.handle, timeout) };
        if ev.is_null() {
            return None;
        }
        let (id, error, data) =
            unsafe { ((*ev).event_id, (*ev).error, (*ev).data) };
        // MPV_EVENT_NONE (0) = délai écoulé sans événement.
        if id == 0 {
            return None;
        }
        let end_reason = if id == EV_END_FILE && !data.is_null() {
            Some(unsafe { (*(data as *const MpvEventEndFile)).reason })
        } else {
            None
        };
        Some((id, error, end_reason))
    }

    /// À appeler uniquement contexte GL courant (teardown Slint).
    pub fn teardown_render_gl(&mut self) {
        self.teardown_render_ctx();
    }

    /// Libère le contexte de rendu logiciel des
    /// miniatures (aucun contexte GL requis).
    pub fn teardown_render_sw(&mut self) {
        self.teardown_render_ctx();
    }

    fn teardown_render_ctx(&mut self) {
        if !self.render_ctx.is_null() {
            self.detach_callback();
            unsafe { (self.api.render_free)(self.render_ctx) };
            self.render_ctx = std::ptr::null_mut();
        }
    }

    /// Dessine l'image vidéo dans le framebuffer par défaut,
    /// sous l'interface. BeforeRendering Slint.
    pub fn render(&self, width: i32, height: i32) {
        if self.render_ctx.is_null() || width <= 0 || height <= 0 {
            return;
        }
        let mut fbo = OpenGlFbo { fbo: 0, w: width, h: height, internal_format: 0 };
        let mut flip: c_int = 1;
        let mut params = [
            RenderParam { kind: PARAM_OPENGL_FBO, data: &mut fbo as *mut _ as *mut c_void },
            RenderParam { kind: PARAM_FLIP_Y, data: &mut flip as *mut _ as *mut c_void },
            RenderParam { kind: 0, data: std::ptr::null_mut() },
        ];
        unsafe { (self.api.render)(self.render_ctx, params.as_mut_ptr()) };
    }

    pub fn command(&self, args: &[&str]) -> c_int {
        let mut cs = Vec::new();
        for a in args {
            match CString::new(*a) {
                Ok(c) => cs.push(c),
                Err(_) => return -1,
            }
        }
        let mut ptrs: Vec<*const c_char> = cs.iter().map(|s| s.as_ptr()).collect();
        ptrs.push(std::ptr::null());
        unsafe { (self.api.command)(self.handle, ptrs.as_ptr()) }
    }

    pub fn set_flag(&self, name: &str, value: bool) {
        let n = CString::new(name).unwrap();
        let mut v: c_int = value as c_int;
        unsafe {
            (self.api.set_property)(self.handle, n.as_ptr(), FORMAT_FLAG, &mut v as *mut _ as *mut c_void)
        };
    }

    pub fn set_double(&self, name: &str, value: f64) {
        let n = CString::new(name).unwrap();
        let mut v = value;
        unsafe {
            (self.api.set_property)(self.handle, n.as_ptr(), FORMAT_DOUBLE, &mut v as *mut _ as *mut c_void)
        };
    }

    /// Pose une propriété texte et rend le code libmpv
    /// (`< 0` = refusé). Un nom ou une valeur contenant un
    /// NUL est refusé ici plutôt que de paniquer.
    pub fn set_string(&self, name: &str, value: &str) -> c_int {
        let (Ok(n), Ok(v)) = (CString::new(name), CString::new(value)) else {
            return -1;
        };
        let mut ptr = v.as_ptr();
        unsafe {
            (self.api.set_property)(self.handle, n.as_ptr(), FORMAT_STRING,
                &mut ptr as *mut _ as *mut c_void)
        }
    }

    fn observe(&self, name: &str, format: c_int) {
        let n = CString::new(name).unwrap();
        let rc = unsafe { (self.api.observe)(self.handle, 0, n.as_ptr(), format) };
        if rc < 0 {
            // Jamais fatal (la relecture à l'ouverture des
            // menus reste en filet), mais jamais silencieux :
            // sans observation, pas de rafraîchissement live.
            eprintln!("[pandia-neuf] observation {name} refusée par libmpv (code {rc})");
        }
    }

    /// Thread d'événements : bloque dans mpv_wait_event,
    /// traduit en PlayerEvent, aucun polling. Se termine sur
    /// shutdown ou canal fermé.
    pub fn spawn_event_thread(&mut self, tx: SyncSender<PlayerEvent>) {
        for (name, format) in OBSERVED_PROPERTIES {
            self.observe(name, *format);
        }
        let api = self.api.clone();
        let handle = self.handle as usize;
        let stopping = self.stopping.clone();
        let speed_bits = self.speed_bits.clone();
        self.event_thread = Some(std::thread::spawn(move || {
            let handle = handle as Handle;
            loop {
                let ev = unsafe { (api.wait_event)(handle, -1.0) };
                if ev.is_null() {
                    break;
                }
                if stopping.load(Ordering::Acquire) {
                    break;
                }
                let (id, data) = unsafe { ((*ev).event_id, (*ev).data) };
                // Au plus deux événements par événement mpv
                // (Error + EndFile en cas d'erreur de lecture).
                let mut out: [Option<PlayerEvent>; 2] = [None, None];
                match id {
                    EV_SHUTDOWN => break,
                    EV_FILE_LOADED => out[0] = Some(PlayerEvent::FileLoaded),
                    EV_END_FILE => {
                        let (reason, error) = if data.is_null() {
                            (-1, 0)
                        } else {
                            let end = unsafe { &*(data as *const MpvEventEndFile) };
                            (end.reason, end.error)
                        };
                        let mut evs = end_file_events(reason, error).into_iter();
                        out[0] = evs.next();
                        out[1] = evs.next();
                    }
                    EV_PROPERTY_CHANGE if !data.is_null() => {
                        let prop = unsafe { &*(data as *const MpvEventProperty) };
                        // Nom nul : événement ignoré, jamais
                        // déréférencé. Valeur copiée par
                        // property_change_event avant le
                        // prochain mpv_wait_event.
                        out[0] = if prop.name.is_null() {
                            None
                        } else {
                            let name = unsafe { std::ffi::CStr::from_ptr(prop.name) }
                                .to_string_lossy().into_owned();
                            unsafe {
                                property_change_event(&name, prop.format, prop.data)
                            }
                        };
                    }
                    _ => {}
                }
                for ev in out.into_iter().flatten() {
                    if let PlayerEvent::Speed(v) = &ev {
                        speed_bits.store(v.to_bits(), Ordering::Release);
                    }
                    if ev.is_critical() {
                        // Critique jamais perdue : on réessaie
                        // jusqu'à place libre ou arrêt demandé
                        // (le drain UI tourne toutes les 100 ms).
                        let mut ev = ev;
                        loop {
                            match tx.try_send(ev) {
                                Ok(()) => break,
                                Err(std::sync::mpsc::TrySendError::Full(e)) => {
                                    if stopping.load(Ordering::Acquire) { break; }
                                    ev = e;
                                    std::thread::sleep(std::time::Duration::from_millis(2));
                                }
                                Err(std::sync::mpsc::TrySendError::Disconnected(_)) => break,
                            }
                        }
                    } else {
                        // Fréquent : abandonné si plein plutôt
                        // que bloquer le thread libmpv.
                        let _ = tx.try_send(ev);
                    }
                }
            }
        }));
    }

    /// Arrêt explicite : callback coupé, thread réveillé et
    /// joint, puis seulement destruction du handle.
    pub fn shutdown(&mut self) {
        self.detach_callback();
        self.stopping.store(true, Ordering::Release);
        self.wakeup();
        if let Some(th) = self.event_thread.take() {
            let _ = th.join();
        }
    }

    pub fn speed(&self) -> f64 {
        f64::from_bits(self.speed_bits.load(Ordering::Acquire))
    }

    /// Lit une propriété texte (pistes, chapitres, playlist
    /// via les propriétés `track-list/...` de libmpv).
    pub fn get_string(&self, name: &str) -> Option<String> {
        let n = CString::new(name).ok()?;
        let p = unsafe { (self.api.get_string)(self.handle, n.as_ptr()) };
        if p.is_null() { return None; }
        let out = unsafe { std::ffi::CStr::from_ptr(p) }.to_string_lossy().into_owned();
        unsafe { (self.api.free)(p as *mut c_void) };
        Some(out)
    }
    pub fn get_i64(&self, name: &str) -> Option<i64> {
        self.get_string(name).and_then(|v| v.trim().parse().ok())
    }
    pub fn get_double(&self, name: &str) -> Option<f64> {
        self.get_string(name)
            .and_then(|v| v.trim().parse::<f64>().ok())
            .filter(|v| v.is_finite())
    }

    /// Lit une propriété « liste de maps de chaînes » au
    /// format nœud libmpv (`audio-device-list` : maps
    /// `name`/`description`), copiée en valeurs possédées
    /// puis libérée par `mpv_free_node_contents`.
    ///
    /// Bornes de bon sens partout (256 entrées, 32 clés par
    /// map) : un nœud aberrant ne fige ni ne fait paniquer
    /// l'ouverture du menu. `None` si la propriété est
    /// illisible ou n'a pas la forme attendue ; les valeurs
    /// non-chaînes d'une map sont simplement ignorées.
    pub fn get_node_maps(&self, name: &str) -> Option<Vec<Vec<(String, String)>>> {
        let n = CString::new(name).ok()?;
        let mut node = MpvNode {
            u: MpvNodeUnion { string: std::ptr::null_mut() },
            format: 0,
        };
        let rc = unsafe {
            (self.api.get_property)(
                self.handle,
                n.as_ptr(),
                FORMAT_NODE,
                &mut node as *mut _ as *mut c_void,
            )
        };
        // Code retour vérifié avant toute lecture : en
        // erreur le contenu n'est pas à nous (rien lu, rien
        // libéré) ; en succès, copie possédée puis
        // mpv_free_node_contents exactement une fois, même
        // si la forme du nœud est inattendue.
        let api = &self.api;
        copy_node_contents(rc, &mut node, |node| unsafe {
            (api.free_node_contents)(node)
        })
    }

    pub fn wakeup(&self) {
        unsafe { (self.api.wakeup)(self.handle) };
    }
}

/// Garde de libération du contenu d'un nœud obtenu par
/// `mpv_get_property` : `free` est appelé exactement une
/// fois à la destruction, y compris si la copie panique
/// (fuite évitée, jamais de double libération car le
/// pointeur est pris au premier appel).
struct NodeContentsGuard<F: FnMut(*mut MpvNode)> {
    node: *mut MpvNode,
    free: Option<F>,
}

impl<F: FnMut(*mut MpvNode)> Drop for NodeContentsGuard<F> {
    fn drop(&mut self) {
        if let Some(mut free) = self.free.take() {
            free(self.node);
        }
    }
}

/// Copie un nœud `mpv_get_property` selon son code retour.
/// `rc < 0` : contenu non possédé, rien lu, `free` jamais
/// appelé. `rc >= 0` : contenu possédé quelle que soit sa
/// forme, copié en valeurs possédées puis libéré
/// exactement une fois par la garde (avant le retour, donc
/// aucune valeur retournée ne pointe dans le nœud libéré).
fn copy_node_contents(
    rc: c_int,
    node: &mut MpvNode,
    free: impl FnMut(*mut MpvNode),
) -> Option<Vec<Vec<(String, String)>>> {
    if rc < 0 {
        return None;
    }
    let guard = NodeContentsGuard {
        node: node as *mut MpvNode,
        free: Some(free),
    };
    let out = node_maps(node);
    drop(guard);
    out
}

/// Copie bornée d'un nœud tableau-de-maps-de-chaînes.
/// Tout pointeur nul ou format inattendu donne `None` (ou
/// une map partielle), jamais de déréférencement aveugle.
/// Un compteur incohérent avec ses pointeurs (`num > 0`
/// mais `values`/`keys` nul, `num < 0`) est une forme
/// aberrante : `None` en racine, entrée écartée en map,
/// plutôt qu'une liste vide fabriquée qui viderait le menu.
fn node_maps(node: &MpvNode) -> Option<Vec<Vec<(String, String)>>> {
    if node.format != FORMAT_NODE_ARRAY {
        return None;
    }
    // SAFETY : format tableau confirmé ci-dessus ; libmpv
    // garantit `list` valide jusqu'à `mpv_free_node_contents`
    // (nœud get_property) ou au prochain mpv_wait_event
    // (nœud d'événement), toujours après cette copie.
    let list = unsafe { node.u.list.as_ref() }?;
    if list.num < 0 || (list.num > 0 && list.values.is_null()) {
        return None;
    }
    if list.num == 0 {
        return Some(Vec::new());
    }
    let count = (list.num as usize).min(256);
    // SAFETY : `values` pointe sur `num` nœuds contigus
    // (contrat client.h), on en lit au plus `count`.
    let values = unsafe { std::slice::from_raw_parts(list.values, count) };
    let mut out = Vec::with_capacity(count);
    for value in values {
        if value.format != FORMAT_NODE_MAP {
            continue;
        }
        // SAFETY : format map confirmé ; même contrat que
        // ci-dessus pour `list`, `values` et `keys`.
        let Some(map) = (unsafe { value.u.list.as_ref() }) else {
            continue;
        };
        if map.num < 0
            || (map.num > 0 && (map.values.is_null() || map.keys.is_null()))
        {
            continue;
        }
        if map.num == 0 {
            out.push(Vec::new());
            continue;
        }
        let entries = (map.num as usize).min(32);
        // SAFETY : `values`/`keys` parallèles sur `num`
        // entrées (contrat client.h), bornés à `entries`.
        let map_values = unsafe { std::slice::from_raw_parts(map.values, entries) };
        let map_keys = unsafe { std::slice::from_raw_parts(map.keys, entries) };
        let mut pairs = Vec::new();
        for (key, entry) in map_keys.iter().zip(map_values) {
            if key.is_null() || entry.format != FORMAT_STRING {
                continue;
            }
            // SAFETY : chaînes C terminées par NUL fournies
            // par libmpv ; copie immédiate en String possédée.
            let key = unsafe { std::ffi::CStr::from_ptr(*key) }
                .to_string_lossy()
                .into_owned();
            // SAFETY : format chaîne confirmé ; pointeur
            // vérifié non nul avant lecture, copie immédiate.
            let text_ptr = unsafe { entry.u.string };
            if !text_ptr.is_null() {
                let text = unsafe { std::ffi::CStr::from_ptr(text_ptr) }
                    .to_string_lossy()
                    .into_owned();
                pairs.push((key, text));
            }
        }
        out.push(pairs);
    }
    Some(out)
}

impl Drop for Mpv {
    fn drop(&mut self) {
        // Ordre sûr même sans shutdown() explicite : callback
        // coupé, thread d'événements réveillé et joint, puis
        // destruction. Le render context doit avoir été libéré
        // au teardown GL (contexte courant) avant ce point.
        self.shutdown();
        unsafe { (self.api.terminate)(self.handle) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn options_totale_sans_bridage() {
        assert!(OPTIONS.contains(&("hwdec", "auto-safe")));
        assert!(OPTIONS.contains(&("profile", "gpu-hq")));
        assert!(OPTIONS.iter().any(|(n, _)| *n == "demuxer-max-bytes"));
        // Aucun script/plugin mpv par défaut ; le hook
        // yt-dlp ne s'active qu'avec notre copie vérifiée
        // installée (surcharge dans `Mpv::new`).
        assert!(OPTIONS.contains(&("ytdl", "no")));
    }
    #[test]
    fn candidats_ordonnes() {
        let c = lib_candidates();
        #[cfg(windows)]
        assert!(c.iter().any(|p| p.ends_with("libmpv-2.dll")));
        #[cfg(not(windows))]
        assert!(c.iter().any(|p| p.ends_with("libmpv.so.2")));
        // Aucun nom nu Windows (DLL planting via dossier courant).
        assert!(c.iter().all(|p| p.parent().is_some_and(|d| !d.as_os_str().is_empty())
            || !cfg!(windows)));
    }
    #[test]
    fn candidat_racine_projet_depuis_target_release() {
        // Le cas exact des vidéos du 20 déc. 2026 : exécutable
        // dans target/release, DLL à la racine du projet.
        // À côté de l'exécutable d'abord (installation), racine
        // du projet ensuite, aucun doublon.
        #[cfg(windows)]
        let root = Path::new("D:/dev/Pandia/pandia-neuf");
        #[cfg(not(windows))]
        let root = Path::new("/home/dev/Pandia/pandia-neuf");
        let exe_dir_buf = root.join("target/release");
        let exe_dir = exe_dir_buf.as_path();
        // Racine prouvée projet Cargo (Cargo.toml présent).
        let c = lib_candidates_checked(None, Some(exe_dir), |_| true);
        assert_eq!(c[0], exe_dir.join(LIBMPV_FILE));
        assert_eq!(c[1], root.join(LIBMPV_FILE));
        assert_eq!(c.iter().filter(|p| **p == c[0]).count(), 1);
        // Autres sorties Cargo du même clone, casse libre.
        for suffix in [
            "target/debug",
            "target/debug/deps",
            "target/release/examples",
            "target/x86_64-pc-windows-msvc/release",
            "target/x86_64-pc-windows-msvc/debug/deps",
            "TARGET/RELEASE",
        ] {
            let dir = root.join(suffix);
            let c = lib_candidates_checked(None, Some(&dir), |_| true);
            assert!(
                c.contains(&root.join(LIBMPV_FILE)),
                "{suffix} : {c:?}"
            );
        }
        // Forme mimée sans Cargo.toml : aucun candidat racine.
        let c = lib_candidates_checked(None, Some(exe_dir), |_| false);
        assert!(!c.contains(&root.join(LIBMPV_FILE)), "{c:?}");
        // Chemin relatif : jamais de candidat racine nu ou
        // relatif au dossier courant.
        let c = lib_candidates_checked(
            None, Some(Path::new("target/release")), |_| true);
        assert!(
            c.iter().all(|p| p != Path::new(LIBMPV_FILE)
                || !cfg!(windows)),
            "{c:?}"
        );
        assert_eq!(c[0], Path::new("target/release").join(LIBMPV_FILE));
        // Choix explicite absolu toujours premier ; relatif
        // ou nom nu ignoré (dossier courant/PATH jamais).
        #[cfg(windows)]
        let explicit = PathBuf::from("D:/choix/libmpv-2.dll");
        #[cfg(not(windows))]
        let explicit = PathBuf::from("/choix/libmpv.so.2");
        let c = lib_candidates_from(Some(explicit.clone()), Some(exe_dir));
        assert_eq!(c[0], explicit);
        let c = lib_candidates_from(
            Some(PathBuf::from("libmpv-2.dll")), Some(exe_dir));
        assert_eq!(c[0], exe_dir.join(LIBMPV_FILE));
    }
    #[test]
    fn aucun_ancetre_arbitraire_fouille() {
        // Exécutable installé, portable ou copié seul : seule
        // la DLL à côté de lui est candidate, jamais celle
        // d'un dossier parent quelconque (DLL planting).
        for dir in [
            "C:/Program Files/Pandia",
            "D:/dev/Pandia/pandia-neuf",
            "D:/films/release",
            "D:/dev/Pandia/pandia-neuf/target",
            "D:/dev/Pandia/pandia-neuf/target/release/sous-dossier",
            "D:/dev/Pandia/pandia-neuf/build/release",
        ] {
            let exe_dir = Path::new(dir);
            let c = lib_candidates_from(None, Some(exe_dir));
            let beside = exe_dir.join(LIBMPV_FILE);
            assert_eq!(
                c.iter().filter(|p| p.parent() != Some(Path::new(""))).count(),
                1,
                "{dir} : {c:?}"
            );
            assert_eq!(c[0], beside, "{dir}");
        }
    }
    #[test]
    fn notice_moteur_absent_courte_et_actionnable() {
        for lang_en in [false, true] {
            let notice = engine_unavailable_notice(lang_en);
            // Tient dans la pilule OSD, dit quoi faire, aucun
            // chemin ni erreur système brute à l'écran.
            assert!(notice.chars().count() <= 80, "{notice}");
            assert!(!notice.contains('\\') && !notice.contains('/'), "{notice}");
            assert!(notice.contains("libmpv"), "{notice}");
        }
        assert_ne!(
            engine_unavailable_notice(false),
            engine_unavailable_notice(true)
        );
    }
    #[test]
    fn incompatible_ne_bloque_pas_le_repli() {
        // Une bibliothèque chargeable sans les symboles mpv
        // (mauvaise DLL posée à côté de l'exécutable) est
        // refusée, puis le candidat suivant est bien essayé :
        // l'erreur finale rapporte les deux, dans l'ordre.
        #[cfg(windows)]
        let incompatible = PathBuf::from("kernel32.dll");
        #[cfg(not(windows))]
        let incompatible = PathBuf::from("libc.so.6");
        let absent = PathBuf::from("pandia-libmpv-absente-xyz.dll");
        let err = load_api_from(&[incompatible.clone(), absent.clone(), incompatible])
            .err()
            .expect("aucun candidat valide");
        assert!(err.contains("symbole"), "{err}");
        assert!(err.contains("pandia-libmpv-absente-xyz"), "{err}");
        assert_eq!(err.matches("symbole").count(), 1, "doublon ignoré : {err}");
    }
    #[test]
    fn proprietes_playlist_observees() {
        assert!(OBSERVED_PROPERTIES.contains(&("playlist-pos", FORMAT_INT64)));
        assert!(OBSERVED_PROPERTIES.contains(&("path", FORMAT_STRING)));
        // Fin du dernier élément : « Quitter après la fin de
        // la lecture » en dépend (keep-open=yes).
        assert!(OBSERVED_PROPERTIES.contains(&("eof-reached", FORMAT_FLAG)));
    }
    #[test]
    fn raisons_end_file() {
        // Valeurs mpv_end_file_reason (client.h).
        assert_eq!(end_file_reason(0), EndFileReason::Eof);
        assert_eq!(end_file_reason(2), EndFileReason::Stop);
        assert_eq!(end_file_reason(3), EndFileReason::Quit);
        assert_eq!(end_file_reason(4), EndFileReason::Error);
        assert_eq!(end_file_reason(5), EndFileReason::Redirect);
        assert_eq!(end_file_reason(1), EndFileReason::Unknown(1));
        assert_eq!(end_file_reason(-1), EndFileReason::Unknown(-1));
        assert_eq!(end_file_reason(99), EndFileReason::Unknown(99));
    }
    #[test]
    fn end_file_eof_contre_stop() {
        assert_eq!(
            end_file_events(END_FILE_REASON_EOF, 0),
            vec![PlayerEvent::EndFile(EndFileReason::Eof)]
        );
        assert_eq!(
            end_file_events(END_FILE_REASON_STOP, 0),
            vec![PlayerEvent::EndFile(EndFileReason::Stop)]
        );
        assert_eq!(
            end_file_events(END_FILE_REASON_REDIRECT, 0),
            vec![PlayerEvent::EndFile(EndFileReason::Redirect)]
        );
    }
    #[test]
    fn end_file_erreur_garde_evenement_error() {
        // Error explicatif d'abord (historique), puis la fin.
        assert_eq!(
            end_file_events(END_FILE_REASON_ERROR, -13),
            vec![
                PlayerEvent::Error("Lecture impossible (code libmpv -13)".into()),
                PlayerEvent::EndFile(EndFileReason::Error),
            ]
        );
    }
    #[test]
    fn proprietes_peripheriques_audio_observees() {
        assert!(OBSERVED_PROPERTIES.contains(&("audio-device", FORMAT_STRING)));
        assert!(OBSERVED_PROPERTIES.contains(&("audio-device-list", FORMAT_NODE)));
    }
    #[cfg(target_pointer_width = "64")]
    #[test]
    fn disposition_ffi_conforme_client_h() {
        // mpv_node : union (8) + format à l'offset 8.
        assert_eq!(std::mem::size_of::<MpvNode>(), 16);
        assert_eq!(std::mem::align_of::<MpvNode>(), 8);
        assert_eq!(std::mem::offset_of!(MpvNode, format), 8);
        // mpv_node_list : num, values, keys.
        assert_eq!(std::mem::size_of::<MpvNodeList>(), 24);
        assert_eq!(std::mem::offset_of!(MpvNodeList, values), 8);
        assert_eq!(std::mem::offset_of!(MpvNodeList, keys), 16);
        // mpv_event_property : name, format, data.
        assert_eq!(std::mem::size_of::<MpvEventProperty>(), 24);
        assert_eq!(std::mem::offset_of!(MpvEventProperty, format), 8);
        assert_eq!(std::mem::offset_of!(MpvEventProperty, data), 16);
    }

    fn string_node(value: &CString) -> MpvNode {
        MpvNode {
            u: MpvNodeUnion { string: value.as_ptr() as *mut c_char },
            format: FORMAT_STRING,
        }
    }

    #[test]
    fn noeud_liste_maps_copie_possedee() {
        // La copie survit à la destruction de tout le nœud
        // source : aucune valeur retournée ne pointe dedans
        // (pas de use-after-free après libération libmpv).
        let out = {
            let name_key = CString::new("name").unwrap();
            let desc_key = CString::new("description").unwrap();
            let name_val = CString::new("wasapi/{a}").unwrap();
            let desc_val = CString::new("Casque").unwrap();
            let mut map_values = [string_node(&name_val), string_node(&desc_val)];
            let mut map_keys = [
                name_key.as_ptr() as *mut c_char,
                desc_key.as_ptr() as *mut c_char,
            ];
            let mut map_list = MpvNodeList {
                num: 2,
                values: map_values.as_mut_ptr(),
                keys: map_keys.as_mut_ptr(),
            };
            let mut root_values = [MpvNode {
                u: MpvNodeUnion { list: &mut map_list },
                format: FORMAT_NODE_MAP,
            }];
            let mut root_list = MpvNodeList {
                num: 1,
                values: root_values.as_mut_ptr(),
                keys: std::ptr::null_mut(),
            };
            let root = MpvNode {
                u: MpvNodeUnion { list: &mut root_list },
                format: FORMAT_NODE_ARRAY,
            };
            node_maps(&root)
        };
        assert_eq!(
            out,
            Some(vec![vec![
                ("name".to_string(), "wasapi/{a}".to_string()),
                ("description".to_string(), "Casque".to_string()),
            ]])
        );
    }

    #[test]
    fn noeud_formes_aberrantes_sans_lecture_aveugle() {
        let empty = MpvNode {
            u: MpvNodeUnion { string: std::ptr::null_mut() },
            format: FORMAT_NONE,
        };
        assert_eq!(node_maps(&empty), None, "format NONE");
        let mut null_list = MpvNode {
            u: MpvNodeUnion { list: std::ptr::null_mut() },
            format: FORMAT_NODE_ARRAY,
        };
        assert_eq!(node_maps(&null_list), None, "list nul");
        for (num, values_null, attendu) in [
            (-1, true, None),
            (3, true, None),
            (0, true, Some(Vec::new())),
        ] {
            let mut list = MpvNodeList {
                num,
                values: if values_null {
                    std::ptr::null_mut()
                } else {
                    &mut null_list
                },
                keys: std::ptr::null_mut(),
            };
            let root = MpvNode {
                u: MpvNodeUnion { list: &mut list },
                format: FORMAT_NODE_ARRAY,
            };
            assert_eq!(node_maps(&root), attendu, "num={num}");
        }
        // Map aux clés nulles écartée, entrée non-map écartée,
        // valeur non-chaîne et clé/chaîne nulles ignorées.
        let key = CString::new("name").unwrap();
        let val = CString::new("wasapi/{a}").unwrap();
        let mut map_values = [
            string_node(&val),
            MpvNode { u: MpvNodeUnion { int64: 7 }, format: FORMAT_INT64 },
            MpvNode {
                u: MpvNodeUnion { string: std::ptr::null_mut() },
                format: FORMAT_STRING,
            },
            string_node(&val),
        ];
        let mut map_keys = [
            key.as_ptr() as *mut c_char,
            key.as_ptr() as *mut c_char,
            key.as_ptr() as *mut c_char,
            std::ptr::null_mut(),
        ];
        let mut map_list = MpvNodeList {
            num: 4,
            values: map_values.as_mut_ptr(),
            keys: map_keys.as_mut_ptr(),
        };
        let mut broken_list = MpvNodeList {
            num: 2,
            values: map_values.as_mut_ptr(),
            keys: std::ptr::null_mut(),
        };
        let mut root_values = [
            MpvNode { u: MpvNodeUnion { list: &mut map_list }, format: FORMAT_NODE_MAP },
            MpvNode { u: MpvNodeUnion { list: &mut broken_list }, format: FORMAT_NODE_MAP },
            string_node(&val),
        ];
        let mut root_list = MpvNodeList {
            num: 3,
            values: root_values.as_mut_ptr(),
            keys: std::ptr::null_mut(),
        };
        let root = MpvNode {
            u: MpvNodeUnion { list: &mut root_list },
            format: FORMAT_NODE_ARRAY,
        };
        assert_eq!(
            node_maps(&root),
            Some(vec![vec![("name".to_string(), "wasapi/{a}".to_string())]])
        );
    }

    #[test]
    fn noeud_bornes_entrees_et_cles() {
        let key = CString::new("name").unwrap();
        let val = CString::new("wasapi/{a}").unwrap();
        // 40 clés dans une map : 32 copiées au maximum.
        let mut map_values: Vec<MpvNode> =
            (0..40).map(|_| string_node(&val)).collect();
        let mut map_keys: Vec<*mut c_char> =
            (0..40).map(|_| key.as_ptr() as *mut c_char).collect();
        let mut map_list = MpvNodeList {
            num: 40,
            values: map_values.as_mut_ptr(),
            keys: map_keys.as_mut_ptr(),
        };
        // 300 entrées : 256 copiées au maximum.
        let mut root_values: Vec<MpvNode> = (0..300)
            .map(|_| MpvNode {
                u: MpvNodeUnion { list: &mut map_list as *mut MpvNodeList },
                format: FORMAT_NODE_MAP,
            })
            .collect();
        let mut root_list = MpvNodeList {
            num: 300,
            values: root_values.as_mut_ptr(),
            keys: std::ptr::null_mut(),
        };
        let root = MpvNode {
            u: MpvNodeUnion { list: &mut root_list },
            format: FORMAT_NODE_ARRAY,
        };
        let out = node_maps(&root).expect("liste bornée");
        assert_eq!(out.len(), 256);
        assert_eq!(out[0].len(), 32);
    }

    #[test]
    fn copie_noeud_code_retour_et_liberation_exactement_une_fois() {
        use std::cell::Cell;
        use std::rc::Rc;
        let malformed = || MpvNode {
            u: MpvNodeUnion { string: std::ptr::null_mut() },
            format: FORMAT_NONE,
        };
        // Erreur mpv_get_property : rien lu, rien libéré.
        let frees = Rc::new(Cell::new(0));
        let counter = frees.clone();
        let mut node = malformed();
        assert_eq!(
            copy_node_contents(-1, &mut node, move |_| {
                counter.set(counter.get() + 1)
            }),
            None
        );
        assert_eq!(frees.get(), 0);
        // Succès forme inattendue : contenu possédé, libéré
        // exactement une fois malgré le None.
        let counter = frees.clone();
        let mut node = malformed();
        assert_eq!(
            copy_node_contents(0, &mut node, move |_| {
                counter.set(counter.get() + 1)
            }),
            None
        );
        assert_eq!(frees.get(), 1);
    }

    #[test]
    fn evenement_propriete_peripheriques_audio() {
        // audio-device en chaîne, copié en valeur possédée.
        let device = CString::new("wasapi/{a}").unwrap();
        let mut ptr = device.as_ptr();
        let ev = unsafe {
            property_change_event(
                "audio-device",
                FORMAT_STRING,
                &mut ptr as *mut _ as *mut c_void,
            )
        };
        assert_eq!(
            ev,
            Some(PlayerEvent::AudioDeviceChanged(Some("wasapi/{a}".into())))
        );
        // Indisponible (NONE / data nul) signalée, pas tue.
        for (format, data) in [
            (FORMAT_NONE, std::ptr::null_mut()),
            (FORMAT_STRING, std::ptr::null_mut()),
            (FORMAT_NONE, &mut ptr as *mut _ as *mut c_void),
        ] {
            assert_eq!(
                unsafe { property_change_event("audio-device", format, data) },
                Some(PlayerEvent::AudioDeviceChanged(None))
            );
            assert_eq!(
                unsafe { property_change_event("audio-device-list", format, data) },
                Some(PlayerEvent::AudioDeviceListChanged(None))
            );
        }
        // Format inattendu : aucune lecture du pointeur.
        let mut dummy: u8 = 0;
        assert_eq!(
            unsafe {
                property_change_event(
                    "audio-device-list",
                    FORMAT_DOUBLE,
                    &mut dummy as *mut _ as *mut c_void,
                )
            },
            Some(PlayerEvent::AudioDeviceListChanged(None))
        );
        // path indisponible : toujours aucun événement.
        assert_eq!(
            unsafe {
                property_change_event("path", FORMAT_NONE, std::ptr::null_mut())
            },
            None
        );
        // Liste en nœud d'événement : copiée, jamais libérée
        // ici (le nœud reste à libmpv).
        let mut root_list = MpvNodeList {
            num: 0,
            values: std::ptr::null_mut(),
            keys: std::ptr::null_mut(),
        };
        let mut root = MpvNode {
            u: MpvNodeUnion { list: &mut root_list },
            format: FORMAT_NODE_ARRAY,
        };
        assert_eq!(
            unsafe {
                property_change_event(
                    "audio-device-list",
                    FORMAT_NODE,
                    &mut root as *mut _ as *mut c_void,
                )
            },
            Some(PlayerEvent::AudioDeviceListChanged(Some(Vec::new())))
        );
    }
}
