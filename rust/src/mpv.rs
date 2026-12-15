//! Liaison minimale à libmpv, chargée à l'exécution depuis `libmpv-2.dll`.
//!
//! Choix d'intégration (prototype) : **render API OpenGL** de libmpv.
//! mpv dessine chaque image dans le framebuffer OpenGL de la fenêtre Slint,
//! sous l'interface : la pilule translucide reste donc visible par-dessus
//! la vidéo, dans une seule fenêtre, sans fenêtre enfant Windows.
//! C'est l'approche recommandée par mpv (l'embedding `wid` pose des
//! problèmes de composition/z-order avec les toolkits GPU sous Windows).
//!
//! Aucune bibliothèque d'import à lier : on charge la DLL dynamiquement,
//! exactement le même fichier `libmpv-2.dll` que la version Python.

use std::ffi::{c_char, c_int, c_void, CString};
use std::sync::OnceLock;

type Handle = *mut c_void;
type RenderCtx = *mut c_void;

// Formats libmpv (client.h)
const FORMAT_STRING: c_int = 1;
const FORMAT_FLAG: c_int = 3;
const FORMAT_INT64: c_int = 4;
const FORMAT_DOUBLE: c_int = 5;

// Paramètres render API (render.h / render_gl.h)
const PARAM_API_TYPE: c_int = 1;
const PARAM_OPENGL_INIT: c_int = 2;
const PARAM_OPENGL_FBO: c_int = 3;
const PARAM_FLIP_Y: c_int = 4;

#[repr(C)]
struct RenderParam {
    kind: c_int,
    data: *mut c_void,
}

#[repr(C)]
struct OpenGlInitParams {
    get_proc_address: extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
    ctx: *mut c_void,
}

#[repr(C)]
struct OpenGlFbo {
    fbo: c_int,
    w: c_int,
    h: c_int,
    internal_format: c_int,
}

type FnCreate = unsafe extern "C" fn() -> Handle;
type FnInitialize = unsafe extern "C" fn(Handle) -> c_int;
type FnSetOptionString = unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> c_int;
type FnCommand = unsafe extern "C" fn(Handle, *const *const c_char) -> c_int;
type FnSetProperty = unsafe extern "C" fn(Handle, *const c_char, c_int, *mut c_void) -> c_int;
type FnGetProperty = unsafe extern "C" fn(Handle, *const c_char, c_int, *mut c_void) -> c_int;
type FnTerminateDestroy = unsafe extern "C" fn(Handle);
type FnFree = unsafe extern "C" fn(*mut c_void);
type FnRenderCreate = unsafe extern "C" fn(*mut RenderCtx, Handle, *mut RenderParam) -> c_int;
type FnRender = unsafe extern "C" fn(RenderCtx, *mut RenderParam) -> c_int;
type FnRenderFree = unsafe extern "C" fn(RenderCtx);
type FnRenderSetCallback =
    unsafe extern "C" fn(RenderCtx, Option<extern "C" fn(*mut c_void)>, *mut c_void);

struct Api {
    _lib: libloading::Library,
    create: FnCreate,
    initialize: FnInitialize,
    set_option_string: FnSetOptionString,
    command: FnCommand,
    set_property: FnSetProperty,
    get_property: FnGetProperty,
    terminate_destroy: FnTerminateDestroy,
    free: FnFree,
    render_create: FnRenderCreate,
    render: FnRender,
    render_free: FnRenderFree,
    render_set_callback: FnRenderSetCallback,
}

/// Essaie de charger la DLL depuis ces chemins, sans créer de lecteur.
/// Erreur propre et lisible si aucun chemin ne marche (testable partout).
pub fn check_dll(candidates: &[std::path::PathBuf]) -> Result<(), String> {
    let mut last_err = String::new();
    for path in candidates {
        match unsafe { libloading::Library::new(path) } {
            Ok(_lib) => return Ok(()),
            Err(e) => last_err = format!("{}: {e}", path.display()),
        }
    }
    Err(format!(
        "libmpv-2.dll introuvable ({last_err}). Place-la à côté de l'exécutable \
         ou dans le dossier du prototype (voir README)."
    ))
}

fn load_api() -> Result<Api, String> {
    // Ordre de recherche défini et testé dans logic::dll_candidates.
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|d| d.to_path_buf()));
    let candidates = crate::logic::dll_candidates(exe_dir.as_deref());

    let mut last_err = String::new();
    for path in &candidates {
        match unsafe { libloading::Library::new(path) } {
            Ok(lib) => {
                macro_rules! sym {
                    ($name:literal) => {{
                        let s: libloading::Symbol<_> = unsafe {
                            lib.get($name)
                                .map_err(|e| format!("symbole {} introuvable: {e}", stringify!($name)))?
                        };
                        *s
                    }};
                }
                return Ok(Api {
                    create: sym!(b"mpv_create\0"),
                    initialize: sym!(b"mpv_initialize\0"),
                    set_option_string: sym!(b"mpv_set_option_string\0"),
                    command: sym!(b"mpv_command\0"),
                    set_property: sym!(b"mpv_set_property\0"),
                    get_property: sym!(b"mpv_get_property\0"),
                    terminate_destroy: sym!(b"mpv_terminate_destroy\0"),
                    free: sym!(b"mpv_free\0"),
                    render_create: sym!(b"mpv_render_context_create\0"),
                    render: sym!(b"mpv_render_context_render\0"),
                    render_free: sym!(b"mpv_render_context_free\0"),
                    render_set_callback: sym!(b"mpv_render_context_set_update_callback\0"),
                    _lib: lib,
                });
            }
            Err(e) => last_err = format!("{}: {e}", path.display()),
        }
    }
    Err(format!(
        "libmpv-2.dll introuvable ({last_err}). Place-la à côté de l'exécutable \
         ou dans le dossier du prototype (voir README)."
    ))
}

/// Résolution des fonctions OpenGL pour mpv (wglGetProcAddress + opengl32).
extern "C" fn get_proc_address(_ctx: *mut c_void, name: *const c_char) -> *mut c_void {
    static GL: OnceLock<Option<libloading::Library>> = OnceLock::new();
    let lib = GL.get_or_init(|| unsafe { libloading::Library::new("opengl32.dll").ok() });
    let Some(lib) = lib else { return std::ptr::null_mut() };
    unsafe {
        // 1) wglGetProcAddress pour les extensions
        if let Ok(wgl) = lib.get::<unsafe extern "system" fn(*const c_char) -> *mut c_void>(
            b"wglGetProcAddress\0",
        ) {
            let p = wgl(name);
            if !p.is_null() && p as usize > 3 {
                return p;
            }
        }
        // 2) Fonctions OpenGL de base exportées par opengl32.dll
        let cname = std::ffi::CStr::from_ptr(name).to_bytes_with_nul();
        if let Ok(sym) = lib.get::<*mut c_void>(cname) {
            return *sym;
        }
    }
    std::ptr::null_mut()
}

pub struct Mpv {
    api: Api,
    handle: Handle,
    render_ctx: RenderCtx,
}

// Le prototype n'utilise mpv que depuis le thread principal (rendu inclus),
// comme le recommande la render API pour éviter les deadlocks.
unsafe impl Send for Mpv {}

impl Mpv {
    pub fn new() -> Result<Self, String> {
        let api = load_api()?;
        let handle = unsafe { (api.create)() };
        if handle.is_null() {
            return Err("mpv_create a échoué".into());
        }
        let mpv = Mpv { api, handle, render_ctx: std::ptr::null_mut() };
        // Même réglages de légèreté que la version Python validée
        // (liste définie et testée dans logic::MPV_OPTIONS).
        for (name, value) in crate::logic::MPV_OPTIONS {
            mpv.option(name, value);
        }
        let rc = unsafe { (mpv.api.initialize)(mpv.handle) };
        if rc < 0 {
            return Err(format!("mpv_initialize a échoué (code {rc})"));
        }
        Ok(mpv)
    }

    fn option(&self, name: &str, value: &str) {
        let n = CString::new(name).unwrap();
        let v = CString::new(value).unwrap();
        unsafe { (self.api.set_option_string)(self.handle, n.as_ptr(), v.as_ptr()) };
    }

    /// Crée le contexte de rendu OpenGL. À appeler quand le contexte GL
    /// de Slint est courant (RenderingState::RenderingSetup).
    pub fn init_render(&mut self, on_frame: extern "C" fn(*mut c_void), userdata: *mut c_void) -> Result<(), String> {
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
        unsafe { (self.api.render_set_callback)(self.render_ctx, Some(on_frame), userdata) };
        Ok(())
    }

    /// Dessine l'image vidéo courante dans le framebuffer par défaut (0),
    /// sous l'interface Slint. À appeler en BeforeRendering.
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

    pub fn command(&self, args: &[&str]) {
        let cstrings: Vec<CString> = args.iter().map(|a| CString::new(*a).unwrap()).collect();
        let mut ptrs: Vec<*const c_char> = cstrings.iter().map(|s| s.as_ptr()).collect();
        ptrs.push(std::ptr::null());
        unsafe { (self.api.command)(self.handle, ptrs.as_ptr()) };
    }

    /// Envoie une commande construite par `logic` (Vec<String>).
    pub fn command_owned(&self, args: &[String]) {
        let refs: Vec<&str> = args.iter().map(|a| a.as_str()).collect();
        self.command(&refs);
    }

    pub fn load(&self, path: &str) {
        self.command_owned(&crate::logic::load_command(path));
    }

    pub fn set_paused(&self, paused: bool) {
        let name = CString::new("pause").unwrap();
        let mut value: c_int = if paused { 1 } else { 0 };
        unsafe {
            (self.api.set_property)(
                self.handle,
                name.as_ptr(),
                FORMAT_FLAG,
                &mut value as *mut _ as *mut c_void,
            )
        };
    }

    pub fn set_muted(&self, muted: bool) {
        let name = CString::new("mute").unwrap();
        let mut value: c_int = if muted { 1 } else { 0 };
        unsafe {
            (self.api.set_property)(
                self.handle,
                name.as_ptr(),
                FORMAT_FLAG,
                &mut value as *mut _ as *mut c_void,
            )
        };
    }

    pub fn set_speed(&self, speed: f64) {
        let name = CString::new("speed").unwrap();
        let mut value = if speed.is_finite() && speed > 0.0 { speed } else { 1.0 };
        unsafe {
            (self.api.set_property)(
                self.handle,
                name.as_ptr(),
                FORMAT_DOUBLE,
                &mut value as *mut _ as *mut c_void,
            )
        };
    }

    pub fn set_volume(&self, volume: f64) {
        let name = CString::new("volume").unwrap();
        let mut value = crate::logic::clamp_volume(volume);
        unsafe {
            (self.api.set_property)(
                self.handle,
                name.as_ptr(),
                FORMAT_DOUBLE,
                &mut value as *mut _ as *mut c_void,
            )
        };
    }

    pub fn property_f64(&self, name: &str) -> Option<f64> {
        let cname = CString::new(name).ok()?;
        let mut value: f64 = 0.0;
        let rc = unsafe {
            (self.api.get_property)(
                self.handle,
                cname.as_ptr(),
                FORMAT_DOUBLE,
                &mut value as *mut _ as *mut c_void,
            )
        };
        if rc < 0 { None } else { Some(value) }
    }

    fn property_string(&self, name: &str) -> Option<String> {
        let cname = CString::new(name).ok()?;
        let mut value: *mut c_char = std::ptr::null_mut();
        let rc = unsafe {
            (self.api.get_property)(
                self.handle,
                cname.as_ptr(),
                FORMAT_STRING,
                &mut value as *mut _ as *mut c_void,
            )
        };
        if rc < 0 || value.is_null() {
            return None;
        }
        let text = unsafe { std::ffi::CStr::from_ptr(value) }
            .to_string_lossy()
            .into_owned();
        unsafe { (self.api.free)(value as *mut c_void) };
        if text.is_empty() { None } else { Some(text) }
    }

    fn property_i64(&self, name: &str) -> Option<i64> {
        let cname = CString::new(name).ok()?;
        let mut value: i64 = 0;
        let rc = unsafe {
            (self.api.get_property)(
                self.handle,
                cname.as_ptr(),
                FORMAT_INT64,
                &mut value as *mut _ as *mut c_void,
            )
        };
        if rc < 0 { None } else { Some(value) }
    }

    pub fn property_flag(&self, name: &str) -> bool {
        let Ok(cname) = CString::new(name) else { return false };
        let mut value: c_int = 0;
        let rc = unsafe {
            (self.api.get_property)(
                self.handle,
                cname.as_ptr(),
                FORMAT_FLAG,
                &mut value as *mut _ as *mut c_void,
            )
        };
        rc >= 0 && value != 0
    }

    /// Id de la piste courante (`aid` / `sid`), `None` si aucune
    /// (`no`, `auto` ou propriété illisible). Sert de repli quand
    /// le drapeau `selected` de `track-list` est périmé.
    pub fn selected_track_id(&self, kind: crate::logic::TrackKind) -> Option<i64> {
        match kind {
            crate::logic::TrackKind::Audio => self.property_i64("aid"),
            crate::logic::TrackKind::Subtitle => self.property_i64("sid"),
            crate::logic::TrackKind::Other => None,
        }
    }

    /// Pistes du film courant via `track-list` de libmpv.
    /// Les libellés simplifiés sont construits dans `logic`.
    pub fn tracks(&self) -> Vec<crate::logic::Track> {
        let count = self.property_i64("track-list/count").unwrap_or(0);
        let mut tracks = Vec::new();
        for i in 0..count {
            let base = format!("track-list/{i}");
            let kind = crate::logic::TrackKind::from_mpv(
                &self.property_string(&format!("{base}/type")).unwrap_or_default(),
            );
            if kind == crate::logic::TrackKind::Other {
                continue; // piste vidéo : rien à choisir dans le menu
            }
            tracks.push(crate::logic::Track {
                id: self.property_i64(&format!("{base}/id")).unwrap_or(0),
                kind,
                lang: self.property_string(&format!("{base}/lang")),
                title: self.property_string(&format!("{base}/title")),
                codec: self.property_string(&format!("{base}/codec")),
                channels: self.property_i64(&format!("{base}/demux-channel-count")),
                selected: self.property_flag(&format!("{base}/selected")),
                forced: self.property_flag(&format!("{base}/forced")),
            });
        }
        tracks
    }
}

impl Drop for Mpv {
    fn drop(&mut self) {
        unsafe {
            if !self.render_ctx.is_null() {
                (self.api.render_free)(self.render_ctx);
            }
            (self.api.terminate_destroy)(self.handle);
        }
    }
}
