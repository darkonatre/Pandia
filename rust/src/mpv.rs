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

/// Charge la DLL depuis le premier chemin qui marche. Erreur
/// propre et lisible si aucun ne marche.
fn load_library(candidates: &[std::path::PathBuf]) -> Result<libloading::Library, String> {
    let mut last_err = String::new();
    for path in candidates {
        match unsafe { libloading::Library::new(path) } {
            Ok(lib) => return Ok(lib),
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
    let lib = load_library(&crate::logic::dll_candidates(exe_dir.as_deref()))?;
    macro_rules! sym {
        ($name:literal) => {{
            let s: libloading::Symbol<_> = unsafe {
                lib.get($name)
                    .map_err(|e| format!("symbole {} introuvable: {e}", stringify!($name)))?
            };
            *s
        }};
    }
    Ok(Api {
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
    })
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

    /// Coupe le callback de nouvelle image : plus aucun appel
    /// de mpv vers l'interface pendant la fermeture. À faire
    /// avant tout `render_free`, avant `terminate_destroy`, et
    /// dès que la fermeture est décidée (0.4.7).
    pub fn detach_callback(&self) {
        if !self.render_ctx.is_null() {
            unsafe {
                (self.api.render_set_callback)(self.render_ctx, None, std::ptr::null_mut())
            };
        }
    }

    /// Libère le contexte de rendu. **Uniquement** quand le
    /// contexte OpenGL de Slint est courant
    /// (`RenderingState::RenderingTeardown`) : libérer hors
    /// contexte GL courant est une des causes de fermeture
    /// coincée de l'audit. Callback coupé d'abord, contexte
    /// remis à nul pour qu'un nouveau `RenderingSetup` recrée
    /// proprement le rendu si la fenêtre réapparaît.
    pub fn teardown_render_gl(&mut self) {
        if !self.render_ctx.is_null() {
            self.detach_callback();
            unsafe { (self.api.render_free)(self.render_ctx) };
            self.render_ctx = std::ptr::null_mut();
        }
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

    fn set_property<T>(&self, name: &str, format: c_int, value: &mut T) {
        let Ok(name) = CString::new(name) else { return };
        unsafe {
            (self.api.set_property)(
                self.handle,
                name.as_ptr(),
                format,
                value as *mut _ as *mut c_void,
            )
        };
    }

    fn set_flag(&self, name: &str, enabled: bool) {
        let mut value: c_int = if enabled { 1 } else { 0 };
        self.set_property(name, FORMAT_FLAG, &mut value);
    }

    pub fn set_paused(&self, paused: bool) {
        self.set_flag("pause", paused);
    }

    pub fn set_muted(&self, muted: bool) {
        self.set_flag("mute", muted);
    }

    pub fn set_speed(&self, speed: f64) {
        let mut value = if speed.is_finite() && speed > 0.0 { speed } else { 1.0 };
        self.set_property("speed", FORMAT_DOUBLE, &mut value);
    }

    pub fn set_volume(&self, volume: f64) {
        let mut value = crate::logic::clamp_volume(volume);
        self.set_property("volume", FORMAT_DOUBLE, &mut value);
    }

    fn property<T: Copy>(&self, name: &str, format: c_int, default: T) -> Option<T> {
        let cname = CString::new(name).ok()?;
        let mut value = default;
        let rc = unsafe {
            (self.api.get_property)(
                self.handle,
                cname.as_ptr(),
                format,
                &mut value as *mut _ as *mut c_void,
            )
        };
        if rc < 0 { None } else { Some(value) }
    }

    pub fn property_f64(&self, name: &str) -> Option<f64> {
        self.property(name, FORMAT_DOUBLE, 0.0)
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
        self.property(name, FORMAT_INT64, 0)
    }

    pub fn property_flag(&self, name: &str) -> bool {
        self.property(name, FORMAT_FLAG, 0).is_some_and(|v| v != 0)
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

    /// Chapitres du film courant (`chapter-list`), bornés et triés :
    /// la logique « chapitre courant » suppose l'ordre croissant.
    pub fn chapters(&self) -> Vec<crate::logic::Chapter> {
        let count = self
            .property_i64("chapter-list/count")
            .unwrap_or(0)
            .clamp(0, 1000);
        let mut chapters = Vec::new();
        for i in 0..count {
            let base = format!("chapter-list/{i}");
            if let Some(start) = self.property_f64(&format!("{base}/time")) {
                chapters.push(crate::logic::Chapter {
                    start: crate::logic::sanitize_seconds(start),
                    title: self
                        .property_string(&format!("{base}/title"))
                        .unwrap_or_default(),
                });
            }
        }
        chapters.sort_by(|a, b| {
            a.start
                .partial_cmp(&b.start)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.title.cmp(&b.title))
        });
        chapters.dedup_by(|a, b| a.start == b.start && a.title == b.title);
        chapters
    }

    pub fn set_sub_delay(&self, delay: f64) {
        let mut value = if delay.is_finite() { delay.clamp(-10.0, 10.0) } else { 0.0 };
        self.set_property("sub-delay", FORMAT_DOUBLE, &mut value);
    }

    pub fn set_audio_delay(&self, delay: f64) {
        let mut value = if delay.is_finite() { delay.clamp(-10.0, 10.0) } else { 0.0 };
        self.set_property("audio-delay", FORMAT_DOUBLE, &mut value);
    }

    pub fn set_sub_scale(&self, scale: f64) {
        let mut value = crate::logic::subtitle_scale_step(scale, 0.0);
        self.set_property("sub-scale", FORMAT_DOUBLE, &mut value);
    }
    pub fn set_aspect_ratio(&self, ratio: &str) {
        let mut value = crate::logic::aspect_ratio_value(ratio);
        self.set_property("video-aspect-override", FORMAT_DOUBLE, &mut value);
    }
    /// Image 0.6.1 : appliquée seulement au démarrage et au
    /// changement, jamais en polling. Propriétés de l'égaliseur
    /// GPU libmpv ; `sharpen` est le masque flou du renderer GPU
    /// (pas un filtre vidéo logiciel, décodage matériel intact).
    /// Si une propriété n'existe pas dans la DLL, libmpv la
    /// refuse silencieusement : aucun plantage, effet absent.
    pub fn set_image(&self, image: &crate::logic::ImageSettings) {
        let image = image.sanitized();
        for (name, mut value) in [
            ("brightness", image.brightness),
            ("contrast", image.contrast),
            ("saturation", image.saturation),
            ("gamma", image.gamma),
        ] {
            self.set_property(name, FORMAT_INT64, &mut value);
        }
        let mut sharpen = crate::logic::sharpness_value(image.sharpness);
        self.set_property("sharpen", FORMAT_DOUBLE, &mut sharpen);
        self.command(&["set", "tone-mapping", &image.tone_mapping]);
    }
    pub fn set_secondary_subtitle(&self, id: Option<i64>) {
        match id {
            Some(id) => self.command(&["set", "secondary-sid", &id.to_string()]),
            None => self.command(&["set", "secondary-sid", "no"]),
        }
    }
    /// Capture de l'image courante (avec sous-titres affichés).
    pub fn screenshot_current(&self, path: &str) {
        self.command(&["screenshot-to-file", path, "subtitles"]);
    }

    /// Ajoute un sous-titre externe sans le sélectionner d'office
    /// (`auto` : mpv choisit selon ses règles, l'utilisateur peut
    /// changer dans le menu). Le drapeau `cached` de mpv ne se
    /// combine pas avec `auto` (il sélectionne la piste) : les
    /// doublons sont donc évités en amont, liste dédupliquée et
    /// ajout une seule fois par ouverture de film.
    pub fn add_subtitle(&self, path: &str, title: &str) {
        self.command(&["sub-add", path, "auto", title]);
    }

    /// Ajoute et choisit un sous-titre déposé par l'utilisateur.
    /// `cached` sélectionne la piste existante si le même fichier
    /// avait déjà été ajouté, au lieu d'en créer un doublon.
    pub fn add_subtitle_select(&self, path: &str, title: &str) {
        self.command(&["sub-add", path, "cached", title]);
    }

    /// Infos média lisibles pour le menu Informations.
    /// Métadonnées musique lues une seule fois au chargement
    /// (titre, artiste, album). Les clés varient selon le format
    /// (ID3, Vorbis, MP4) : variantes usuelles essayées, aucune
    /// lecture répétée ensuite, aucun polling.
    pub fn music_metadata(&self) -> (Option<String>, Option<String>, Option<String>) {
        let read = |keys: &[&str]| {
            keys.iter().find_map(|key| {
                self.property_string(&format!("metadata/by-key/{key}"))
                    .filter(|value| !value.trim().is_empty())
            })
        };
        (
            read(&["title", "Title", "TITLE"]),
            read(&["artist", "Artist", "ARTIST", "album_artist", "AlbumArtist"]),
            read(&["album", "Album", "ALBUM"]),
        )
    }

    /// Dimensions vidéo courantes (mini-lecteur au ratio réel).
    pub fn video_size(&self) -> Option<(i64, i64)> {
        let width = self.property_i64("width")?;
        let height = self.property_i64("height")?;
        (width > 0 && height > 0).then_some((width, height))
    }

    pub fn media_info(&self) -> Vec<String> {
        let mut lines = Vec::new();
        if let Some(codec) = self.property_string("video-codec") {
            let width = self.property_i64("width").unwrap_or(0);
            let height = self.property_i64("height").unwrap_or(0);
            let fps = self.property_f64("container-fps").unwrap_or(0.0);
            lines.push(format!(
                "Vidéo : {codec} · {width}×{height} · {:.0} img/s",
                fps
            ));
        }
        if let Some(codec) = self.property_string("audio-codec") {
            let channels = self.property_i64("audio-params/channel-count").unwrap_or(0);
            lines.push(format!("Audio : {codec} · {channels} canaux"));
        }
        if let Some(dropped) = self.property_i64("frame-drop-count") {
            lines.push(format!("Images perdues : {dropped}"));
        }
        if let Some(hwdec) = self.property_string("hwdec-current") {
            lines.push(format!("Décodage : {hwdec}"));
        }
        lines
    }

    /// Seconde instance invisible pour les miniatures au survol :
    /// aucun son, aucune fenêtre, caches minuscules, seek exact.
    /// Créée paresseusement, détruite quand on désactive l'option.
    pub fn new_thumbnail() -> Result<Self, String> {
        let api = load_api()?;
        let handle = unsafe { (api.create)() };
        if handle.is_null() {
            return Err("mpv_create (miniatures) a échoué".into());
        }
        let mpv = Mpv { api, handle, render_ctx: std::ptr::null_mut() };
        for (name, value) in [
            ("vo", "null"),
            ("ao", "null"),
            ("pause", "yes"),
            ("hwdec", "no"),
            ("osc", "no"),
            ("input-default-bindings", "no"),
            ("demuxer-max-bytes", "8MiB"),
            ("demuxer-max-back-bytes", "2MiB"),
            ("demuxer-readahead-secs", "0"),
            ("vd-lavc-skiploopfilter", "all"),
            ("vd-lavc-fast", "yes"),
            ("screenshot-format", "jpg"),
            ("ytdl", "no"),
            ("sub-visibility", "no"),
            ("vf", "scale=320:-2"),
            ("aid", "no"),
            ("sid", "no"),
        ] {
            mpv.option(name, value);
        }
        let rc = unsafe { (mpv.api.initialize)(mpv.handle) };
        if rc < 0 {
            return Err(format!("mpv_initialize (miniatures) a échoué (code {rc})"));
        }
        Ok(mpv)
    }

    /// Capture l'image à `position` dans `path` (jpg temporaire).
    /// Bloquant borné : à appeler depuis le thread miniatures
    /// uniquement. Vrai seulement si le JPEG est complet (début et
    /// fin valides) et de taille stable : `screenshot-to-file` est
    /// asynchrone, un fichier juste créé peut encore être tronqué.
    pub fn screenshot_at(&self, position: f64, path: &str) -> bool {
        let _ = std::fs::remove_file(path);
        self.command(&["seek", &position.to_string(), "absolute+exact"]);
        // Attendre la fin du seek, 1,5 s maximum.
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(1500);
        while self.property_flag("seeking") && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        self.command(&["screenshot-to-file", path, "video"]);
        fn complete_jpeg_len(path: &str) -> Option<u64> {
            use std::io::{Read, Seek, SeekFrom};
            let mut file = std::fs::File::open(path).ok()?;
            let len = file.metadata().ok()?.len();
            if len < 4 {
                return None;
            }
            let mut head = [0u8; 3];
            file.read_exact(&mut head).ok()?;
            if head != [0xFF, 0xD8, 0xFF] {
                return None;
            }
            let mut tail = [0u8; 2];
            file.seek(SeekFrom::Start(len - 2)).ok()?;
            file.read_exact(&mut tail).ok()?;
            (tail == [0xFF, 0xD9]).then_some(len)
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(1500);
        let mut stable: Option<(u64, std::time::Instant)> = None;
        loop {
            match complete_jpeg_len(path) {
                Some(len) => match stable {
                    Some((previous, since))
                        if previous == len
                            && since.elapsed() >= std::time::Duration::from_millis(40) =>
                    {
                        return true;
                    }
                    Some((previous, _)) if previous == len => {}
                    _ => stable = Some((len, std::time::Instant::now())),
                },
                None => stable = None,
            }
            if std::time::Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

}

impl Drop for Mpv {
    fn drop(&mut self) {
        // Fermeture fiable (0.4.7) : callback coupé d'abord,
        // dans tous les cas. Si le contexte de rendu existe
        // encore, le teardown GL n'a pas eu lieu : libérer ici,
        // hors contexte OpenGL courant, ou détruire mpv sous un
        // contexte de rendu vivant, peut coincer la sortie
        // (fenêtre cachée zombie). On fuit alors volontairement
        // contexte et handle : le processus est en train de
        // sortir, le watchdog de fermeture borne la sortie et
        // Windows récupère tout. Sans contexte de rendu
        // (miniatures, teardown déjà passé), destruction
        // normale et bornée par le même watchdog côté lecteur.
        self.detach_callback();
        if self.render_ctx.is_null() {
            unsafe { (self.api.terminate_destroy)(self.handle) };
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn dll_absente_erreur_propre_pas_de_crash() {
        let candidates = vec![
            std::path::PathBuf::from("dossier-inexistant-pandia/libmpv-2.dll"),
            std::path::PathBuf::from("autre-dossier-inexistant/libmpv-2.dll"),
        ];
        let err = super::load_library(&candidates)
            .err()
            .expect("une DLL absente doit donner une erreur");
        assert!(err.contains("libmpv-2.dll introuvable"), "{err}");
        assert!(err.contains("README"), "{err}");
    }
}
