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
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::SyncSender;
use std::sync::OnceLock;

type Handle = *mut c_void;
type RenderCtx = *mut c_void;

const FORMAT_STRING: c_int = 1;
const FORMAT_FLAG: c_int = 3;
const FORMAT_DOUBLE: c_int = 5;
const FORMAT_INT64: c_int = 4;

const PARAM_API_TYPE: c_int = 1;
const PARAM_OPENGL_INIT: c_int = 2;
const PARAM_OPENGL_FBO: c_int = 3;
const PARAM_FLIP_Y: c_int = 4;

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
/// événement Path émis, propriété sans valeur).
const OBSERVED_PROPERTIES: &[(&str, c_int)] = &[
    ("time-pos", FORMAT_DOUBLE),
    ("duration", FORMAT_DOUBLE),
    ("pause", FORMAT_FLAG),
    ("volume", FORMAT_DOUBLE),
    ("media-title", FORMAT_STRING),
    ("path", FORMAT_STRING),
    ("playlist-pos", FORMAT_INT64),
    ("frame-drop-count", FORMAT_INT64),
    ("speed", FORMAT_DOUBLE),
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

type FnCreate = unsafe extern "C" fn() -> Handle;
type FnInitialize = unsafe extern "C" fn(Handle) -> c_int;
type FnSetOption = unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> c_int;
type FnCommand = unsafe extern "C" fn(Handle, *const *const c_char) -> c_int;
type FnSetProperty = unsafe extern "C" fn(Handle, *const c_char, c_int, *mut c_void) -> c_int;
type FnObserve = unsafe extern "C" fn(Handle, u64, *const c_char, c_int) -> c_int;
type FnWaitEvent = unsafe extern "C" fn(Handle, f64) -> *mut MpvEvent;
type FnWakeup = unsafe extern "C" fn(Handle);
type FnGetString = unsafe extern "C" fn(Handle, *const c_char) -> *mut c_char;
type FnFree = unsafe extern "C" fn(*mut c_void);
type FnTerminate = unsafe extern "C" fn(Handle);
type FnRenderCreate = unsafe extern "C" fn(*mut RenderCtx, Handle, *mut RenderParam) -> c_int;
type FnRender = unsafe extern "C" fn(RenderCtx, *mut RenderParam) -> c_int;
type FnRenderFree = unsafe extern "C" fn(RenderCtx);
type FnRenderCallback =
    unsafe extern "C" fn(RenderCtx, Option<extern "C" fn(*mut c_void)>, *mut c_void);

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
    free: FnFree,
    terminate: FnTerminate,
    render_create: FnRenderCreate,
    render: FnRender,
    render_free: FnRenderFree,
    render_callback: FnRenderCallback,
}

/// Candidats libmpv, dans l'ordre : variable d'environnement,
/// dossier de l'exécutable, nom système.
pub fn lib_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(p) = std::env::var("PANDIA_LIBMPV") {
        out.push(PathBuf::from(p));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            out.push(dir.join("libmpv-2.dll"));
            out.push(dir.join("libmpv.so.2"));
        }
    }
    out.push(PathBuf::from("libmpv-2.dll"));
    out.push(PathBuf::from("libmpv.so.2"));
    out.push(PathBuf::from("libmpv.so"));
    out
}

fn load_api() -> Result<Api, String> {
    let mut last = String::new();
    let mut lib = None;
    for path in lib_candidates() {
        match unsafe { libloading::Library::new(&path) } {
            Ok(l) => { lib = Some(l); break; }
            Err(e) => last = format!("{}: {e}", path.display()),
        }
    }
    let lib = lib.ok_or_else(|| format!("libmpv introuvable ({last})"))?;
    macro_rules! sym {
        ($name:literal) => {{
            let s: libloading::Symbol<_> = unsafe {
                lib.get($name).map_err(|e| format!("symbole {} : {e}", stringify!($name)))?
            };
            *s
        }};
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
        free: sym!(b"mpv_free\0"),
        terminate: sym!(b"mpv_terminate_destroy\0"),
        render_create: sym!(b"mpv_render_context_create\0"),
        render: sym!(b"mpv_render_context_render\0"),
        render_free: sym!(b"mpv_render_context_free\0"),
        render_callback: sym!(b"mpv_render_context_set_update_callback\0"),
        _lib: lib,
    })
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

/// Options « totale » : qualité maximale, gros cache, aucun
/// bridage RAM/CPU. Refus journalisé, jamais fatal.
pub const OPTIONS: &[(&str, &str)] = &[
    ("vo", "libmpv"),
    ("hwdec", "auto-safe"),
    ("profile", "gpu-hq"),
    ("deband", "yes"),
    ("video-sync", "display-resample"),
    ("interpolation", "yes"),
    ("cache", "yes"),
    ("demuxer-max-bytes", "1073741824"),
    ("demuxer-max-back-bytes", "536870912"),
    ("keep-open", "yes"),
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
        let api = std::sync::Arc::new(load_api()?);
        let handle = unsafe { (api.create)() };
        if handle.is_null() {
            return Err("mpv_create a échoué".into());
        }
        let mut mpv = Mpv { api, handle, render_ctx: std::ptr::null_mut(), refused_options: Vec::new(), stopping: std::sync::Arc::new(AtomicBool::new(false)), speed_bits: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(1.0f64.to_bits())), event_thread: None };
        for (name, value) in OPTIONS {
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

    /// À appeler uniquement contexte GL courant (teardown Slint).
    pub fn teardown_render_gl(&mut self) {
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

    pub fn set_string(&self, name: &str, value: &str) {
        let n = CString::new(name).unwrap();
        let v = CString::new(value).unwrap();
        let mut ptr = v.as_ptr();
        unsafe {
            (self.api.set_property)(self.handle, n.as_ptr(), FORMAT_STRING,
                &mut ptr as *mut _ as *mut c_void)
        };
    }

    fn observe(&self, name: &str, format: c_int) {
        let n = CString::new(name).unwrap();
        unsafe { (self.api.observe)(self.handle, 0, n.as_ptr(), format) };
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
                        // data nul = propriété indisponible
                        // (ex. path sans fichier chargé) : aucun
                        // événement, pas de valeur de nettoyage.
                        out[0] = if prop.data.is_null() {
                            None
                        } else {
                            let name = unsafe { std::ffi::CStr::from_ptr(prop.name) }
                                .to_string_lossy().into_owned();
                            match (name.as_str(), prop.format) {
                                ("time-pos", FORMAT_DOUBLE) =>
                                    Some(PlayerEvent::Position(unsafe { *(prop.data as *const f64) })),
                                ("duration", FORMAT_DOUBLE) =>
                                    Some(PlayerEvent::Duration(unsafe { *(prop.data as *const f64) })),
                                ("volume", FORMAT_DOUBLE) =>
                                    Some(PlayerEvent::Volume(unsafe { *(prop.data as *const f64) })),
                                ("speed", FORMAT_DOUBLE) =>
                                    Some(PlayerEvent::Speed(unsafe { *(prop.data as *const f64) })),
                                ("frame-drop-count", FORMAT_INT64) =>
                                    Some(PlayerEvent::FrameDrops(unsafe { *(prop.data as *const i64) })),
                                ("playlist-pos", FORMAT_INT64) =>
                                    Some(PlayerEvent::PlaylistPos(unsafe { *(prop.data as *const i64) })),
                                ("pause", FORMAT_FLAG) =>
                                    Some(PlayerEvent::Paused(unsafe { *(prop.data as *const c_int) } != 0)),
                                ("media-title" | "path", FORMAT_STRING) => {
                                    let p = unsafe { *(prop.data as *const *const c_char) };
                                    if p.is_null() { None } else {
                                        let value = unsafe { std::ffi::CStr::from_ptr(p) }
                                            .to_string_lossy().into_owned();
                                        Some(if name == "path" {
                                            PlayerEvent::Path(value)
                                        } else {
                                            PlayerEvent::Title(value)
                                        })
                                    }
                                }
                                _ => None,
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

    pub fn wakeup(&self) {
        unsafe { (self.api.wakeup)(self.handle) };
    }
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
        // Aucun script/plugin mpv (sécurité plan tour 4).
        assert!(OPTIONS.contains(&("ytdl", "no")));
    }
    #[test]
    fn candidats_ordonnes() {
        let c = lib_candidates();
        assert!(c.iter().any(|p| p.ends_with("libmpv-2.dll")));
    }
    #[test]
    fn proprietes_playlist_observees() {
        assert!(OBSERVED_PROPERTIES.contains(&("playlist-pos", FORMAT_INT64)));
        assert!(OBSERVED_PROPERTIES.contains(&("path", FORMAT_STRING)));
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
}
