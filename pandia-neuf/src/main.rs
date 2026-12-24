#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

//! Prototype 0B : composition vidéo libmpv (render API
//! OpenGL) sous l'interface Slint, barre OSC proportion IINA,
//! mesures intégrées. Local seulement, rien distribué.

use pandia_neuf::events::{EventQueue, PlayerEvent};
use pandia_neuf::history::History;
use pandia_neuf::metrics::Metrics;
use pandia_neuf::mpv::Mpv;
use pandia_neuf::settings::Settings;
use pandia_neuf::panels::{Chapter, Chapters, Playlist, PlaylistItem, Preferences, QuickSettings};
use pandia_neuf::shortcuts::{CustomShortcuts, KeyEvent};
use pandia_neuf::state::PlayerState;
use slint::{ComponentHandle, GraphicsAPI, RenderingState};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

slint::include_modules!();

static REDRAW_PENDING: AtomicBool = AtomicBool::new(false);

extern "C" fn on_mpv_frame(userdata: *mut std::ffi::c_void) {
    // Appelé par libmpv depuis son thread : on demande juste
    // un redraw à la boucle Slint, jamais de rendu direct ici.
    if REDRAW_PENDING.swap(true, Ordering::AcqRel) {
        return;
    }
    let weak = unsafe { &*(userdata as *const slint::Weak<App>) }.clone();
    let _ = slint::invoke_from_event_loop(move || {
        REDRAW_PENDING.store(false, Ordering::Release);
        if let Some(app) = weak.upgrade() {
            app.window().request_redraw();
        }
    });
}

fn is_audio(path: &std::path::Path) -> bool {
    // Adresse réseau : la requête (?token…) ne fait pas
    // partie de l'extension, un .mp3 en ligne reste audio.
    let text = path.to_string_lossy();
    let clean = text.split(['?', '#']).next().unwrap_or(&text);
    matches!(
        std::path::Path::new(clean)
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .as_deref(),
        Some("mp3" | "flac" | "ogg" | "m4a" | "wav" | "opus" | "aac")
    )
}

/// Garde anti-réentrance : exécute `f` seulement si la cellule
/// est libre, sinon rend `None` au lieu de paniquer
/// (« RefCell already borrowed », crash du 17 déc. 2026).
/// Réservé aux chemins où sauter un cycle est sans danger
/// (minuterie, rendu) ; ailleurs on extrait des valeurs
/// possédées et on relâche l'emprunt avant tout appel sortant.
fn try_with_mut<T, R>(cell: &Rc<RefCell<T>>, f: impl FnOnce(&mut T) -> R) -> Option<R> {
    cell.try_borrow_mut().ok().map(|mut v| f(&mut v))
}

fn try_with<T, R>(cell: &Rc<RefCell<T>>, f: impl FnOnce(&T) -> R) -> Option<R> {
    cell.try_borrow().ok().map(|v| f(&v))
}

/// Diagnostic des gardes tolérantes : un cycle sauté/reporté
/// est journalisé une fois par chemin, jamais en silence
/// (survie sans masquer un emprunt fautif), sans spam.
fn log_guard_skip(flag: &AtomicBool, what: &str) {
    if !flag.swap(true, Ordering::AcqRel) {
        eprintln!("[pandia-neuf] garde anti-réentrance : {what} reporté (cellule déjà empruntée)");
    }
}

static TIMER_SKIP_LOGGED: AtomicBool = AtomicBool::new(false);
static RENDER_SKIP_LOGGED: AtomicBool = AtomicBool::new(false);
/// Init rendu reportée : Slint ne réémet jamais
/// RenderingSetup, donc un Setup sauté doit être retenté
/// au frame suivant, sinon pas de vidéo en silence.
static RENDER_INIT_PENDING: AtomicBool = AtomicBool::new(false);
/// Rendu tranché : le contexte libmpv est créé (ou son
/// échec/backend non OpenGL est connu et annoncé). La
/// documentation libmpv exige le contexte de rendu AVANT
/// le démarrage de la lecture, sinon l'initialisation
/// vidéo échoue : écran noir au lancement avec un fichier
/// en argument, prouvé chez Redouane le 18 déc. 2026
/// (le même fichier ouvert ensuite dans l'app marchait).
/// Le premier média du lancement et les demandes
/// d'instance unique attendent donc ce drapeau ; en cas
/// d'échec de rendu on ouvre quand même (audio, notice
/// déjà affichée), jamais un lancement bloqué en silence.
static RENDER_SETTLED: AtomicBool = AtomicBool::new(false);

/// Moteur libmpv en cours de démarrage différé : la
/// fenêtre sans média s'affiche d'abord (double-clic =
/// fenêtre immédiate, pas une console noire pendant le
/// chargement de la DLL de 123 Mo sur HDD, vidéo du
/// 20 déc. 2026), le moteur arrive ensuite par minuterie.
/// Tant que ce drapeau est levé, « moteur absent » ne
/// doit pas afficher la notice fatale de DLL manquante.
static ENGINE_LOADING: AtomicBool = AtomicBool::new(true);
/// Moteur configuré (observations, volume, préférences)
/// après le contexte de rendu : l'API normale libmpv ne
/// doit pas précéder `mpv_render_context_create` sur le
/// thread de rendu (deadlocks documentés render.h,
/// audit conseil 20 déc. 2026).
static ENGINE_CONFIGURED: AtomicBool = AtomicBool::new(false);

/// Première phase de rendu atteinte (BeforeRendering) :
/// le moteur et les synchronisations système lourdes
/// (barre des tâches COM/sous-classe) ne démarrent
/// qu'après, jamais en concurrence avec la création du
/// contexte graphique ni avant le premier affichage.
/// Vidéo du 20 déc. 2026 : fenêtre blanche figée au
/// double-clic, aucun contenu peint, « Ne répond pas ».
static FIRST_FRAME: AtomicBool = AtomicBool::new(false);
/// Premier frame reellement presente (AfterRendering) :
/// BeforeRendering precede le paint, il ne prouve aucun
/// affichage. Les synchronisations systeme lourdes
/// (barre des taches COM/sous-classe) et les utilitaires
/// attendent ce drapeau, jamais le seul BeforeRendering
/// (fenetre blanche figee du 20 dec. 2026, journal arrete
/// apres Mpv::new OK sans aucun tick de 100 ms).
static FIRST_PRESENTED: AtomicBool = AtomicBool::new(false);
/// Compteurs de démarrage lus par le watchdog : entrée et
/// sortie du tick média distinguées, rendu et timers
/// comptés. Un gel laisse ainsi la dernière étape exacte
/// au lieu d'une fenêtre blanche muette (20 déc. 2026,
/// journal arrêté après premier tick média, aucun tick
/// principal).
static STARTUP_BEFORE_COUNT: AtomicU64 = AtomicU64::new(0);
static STARTUP_AFTER_COUNT: AtomicU64 = AtomicU64::new(0);
static STARTUP_MAIN_TICKS: AtomicU64 = AtomicU64::new(0);
static STARTUP_MEDIA_ENTRY: AtomicU64 = AtomicU64::new(0);
static STARTUP_MEDIA_EXIT: AtomicU64 = AtomicU64::new(0);
static STARTUP_UTIL_TICKS: AtomicU64 = AtomicU64::new(0);

fn startup_watchdog() {
    std::thread::spawn(move || {
        let start = Instant::now();
        let mut last_main = 0u64;
        let mut last_change = Instant::now();
        let mut logged = false;
        while start.elapsed() < std::time::Duration::from_secs(20) {
            std::thread::sleep(std::time::Duration::from_millis(100));
            let main = STARTUP_MAIN_TICKS.load(Ordering::Acquire);
            if main != last_main {
                last_main = main;
                last_change = Instant::now();
            }
            if !logged
                && start.elapsed() > std::time::Duration::from_secs(2)
                && last_change.elapsed() > std::time::Duration::from_secs(2)
            {
                logged = true;
                startup_log(&format!(
                    "watchdog gel demarrage : before={} after={} main={} media_entree={} media_sortie={} utilitaires={}",
                    STARTUP_BEFORE_COUNT.load(Ordering::Acquire),
                    STARTUP_AFTER_COUNT.load(Ordering::Acquire),
                    main,
                    STARTUP_MEDIA_ENTRY.load(Ordering::Acquire),
                    STARTUP_MEDIA_EXIT.load(Ordering::Acquire),
                    STARTUP_UTIL_TICKS.load(Ordering::Acquire),
                ));
            }
        }
    });
}

/// Journal de démarrage par étapes, réécrit à chaque
/// lancement dans le dossier de données : en sous-système
/// GUI il n'y a plus de console, un blocage au lancement
/// doit laisser la dernière étape atteinte, lisible par
/// le support, au lieu d'une fenêtre blanche muette.
/// Chaque ligne est vidée sur disque immédiatement.
static STARTUP_LOG: std::sync::OnceLock<
    Mutex<Vec<std::fs::File>>,
> = std::sync::OnceLock::new();
static STARTUP_T0: std::sync::OnceLock<Instant> =
    std::sync::OnceLock::new();

fn startup_log_init() {
    let _ = STARTUP_T0.set(Instant::now());
    let dir = Settings::data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let mut files = Vec::new();
    if let Ok(file) = std::fs::File::create(dir.join("pandia-startup.log")) {
        files.push(file);
    }
    // Miroir à côté de l'exécutable quand c'est
    // inscriptible (copie de développement, portable) :
    // le support peut le relire sans fouiller le profil.
    // Installé en dossier protégé : échec silencieux,
    // le journal du dossier de données reste la référence.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            if exe_dir != dir {
                if let Ok(file) =
                    std::fs::File::create(exe_dir.join("pandia-startup.log"))
                {
                    files.push(file);
                }
            }
        }
    }
    let _ = STARTUP_LOG.set(Mutex::new(files));
    startup_log("instance principale, journal ouvert");
    startup_watchdog();
}

fn startup_log(stage: &str) {
    #[cfg(windows)]
    {
        extern "system" {
            fn GetProcessHeap() -> *mut core::ffi::c_void;
            fn HeapValidate(
                heap: *mut core::ffi::c_void,
                flags: u32,
                mem: *const core::ffi::c_void,
            ) -> i32;
        }
        let ok = unsafe {
            HeapValidate(GetProcessHeap(), 0, core::ptr::null())
        };
        if ok == 0 {
            eprintln!("[pandia-neuf] tas invalide avant : {stage}");
            // Marqueur dans le journal : la corruption est
            // déjà là à cette étape, pas seulement détectée
            // plus tard par le gestionnaire de tas.
            let stage = format!("{stage} [TAS INVALIDE]");
            return startup_log_inner(&stage);
        }
    }
    startup_log_inner(stage);
}

fn startup_log_inner(stage: &str) {
    use std::io::Write;
    let Some(slot) = STARTUP_LOG.get() else { return };
    let elapsed = STARTUP_T0
        .get()
        .map(|t0| t0.elapsed().as_millis())
        .unwrap_or(0);
    let mut guard = lock_tolerant(slot);
    for file in guard.iter_mut() {
        let _ = writeln!(
            file,
            "[{elapsed:>6} ms] {:?} {stage}",
            std::thread::current().id()
        );
        let _ = file.flush();
    }
}

/// Demande de sortie journalisée : toute fermeture propre
/// laisse sa raison dans le journal de démarrage, pour
/// distinguer un quit voulu d'une mort spontanée sans
/// « app.run termine » (fermeture du 20 déc. 2026).
///
/// La fenêtre est masquée AVANT de quitter la boucle : c'est
/// ce qui déclenche RenderingTeardown, donc la libération du
/// contexte de rendu libmpv. Quitter sans la masquer (menu,
/// Ctrl+Q, fin de lecture) détruisait le moteur contexte
/// vivant, et libmpv interrompt alors le processus
/// (« mpv_render_context_free() not called », abort).
/// Différé d'un tour de boucle : aucun emprunt du lecteur ne
/// peut vivre pendant le teardown.
fn request_quit(reason: &str) {
    startup_log(&format!("quit demande : {reason}"));
    let posted = slint::invoke_from_event_loop(|| {
        let window = MAIN_WINDOW.with(|slot| slot.borrow().upgrade());
        if let Some(app) = window {
            let _ = app.hide();
        }
        match slint::quit_event_loop() {
            Ok(()) => startup_log("quit accepte"),
            Err(e) => startup_log(&format!("quit refuse : {e:?}")),
        }
    });
    if let Err(e) = posted {
        startup_log(&format!("quit refuse : {e:?}"));
    }
}

thread_local! {
    /// Fenêtre principale, pour la masquer avant de quitter.
    static MAIN_WINDOW: RefCell<slint::Weak<App>> =
        RefCell::new(slint::Weak::default());
}

/// Notice pendant le démarrage différé du moteur.
fn engine_loading_notice(lang_en: bool) -> &'static str {
    if lang_en {
        "Starting the video engine…"
    } else {
        "Démarrage du moteur vidéo…"
    }
}

/// Rattache la console du terminal parent (sonde
/// --perf-probe lancée depuis PowerShell) : en release
/// Windows, Pandia n'a plus de console propre, sans quoi
/// la sonde écrirait dans le vide. Hors Windows ou sans
/// terminal parent, aucun effet.
fn attach_parent_console() {
    #[cfg(windows)]
    unsafe {
        extern "system" {
            fn AttachConsole(dw_process_id: u32) -> i32;
            fn CreateFileW(
                name: *const u16,
                access: u32,
                share: u32,
                security: *mut std::ffi::c_void,
                creation: u32,
                flags: u32,
                template: *mut std::ffi::c_void,
            ) -> *mut std::ffi::c_void;
            fn SetStdHandle(which: i32, handle: *mut std::ffi::c_void) -> i32;
            fn GetStdHandle(which: i32) -> *mut std::ffi::c_void;
        }
        // Sortie déjà redirigée (tuyau SSH, fichier) :
        // handle hérité valide, on le garde tel quel.
        let inherited = GetStdHandle(-11); // STD_OUTPUT_HANDLE
        if !inherited.is_null() && inherited as isize != -1 {
            PROBE_OUTPUT.store(inherited as usize, Ordering::Release);
            return;
        }
        // ATTACH_PARENT_PROCESS = -1
        if AttachConsole(u32::MAX) == 0 {
            return;
        }
        // AttachConsole seul ne suffit pas : les handles
        // standard d'un processus GUI sont invalides et
        // Rust les met en cache. On rouvre CONOUT$ et on
        // le pose comme sortie standard et erreur, avant
        // la première impression de la sonde (prouvé chez
        // Redouane le 20 déc. 2026 : sonde muette sinon).
        let name: Vec<u16> = "CONOUT$\0".encode_utf16().collect();
        let handle = CreateFileW(
            name.as_ptr(),
            0x4000_0000, // GENERIC_WRITE
            3,           // FILE_SHARE_READ | FILE_SHARE_WRITE
            std::ptr::null_mut(),
            3, // OPEN_EXISTING
            0,
            std::ptr::null_mut(),
        );
        if !handle.is_null() && handle as isize != -1 {
            let _ = SetStdHandle(-11, handle); // STD_OUTPUT_HANDLE
            let _ = SetStdHandle(-12, handle); // STD_ERROR_HANDLE
            PROBE_OUTPUT.store(handle as usize, Ordering::Release);
        }
    }
}

/// Handle de sortie de la sonde, résolu par
/// attach_parent_console (tuyau hérité ou CONOUT$) :
/// println! d'un processus GUI Windows peut écrire dans
/// un handle invalide mis en cache, WriteFile direct non.
static PROBE_OUTPUT: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

fn probe_println(line: &str) {
    // Trace fichier systématique : en session SSH sans
    // console, un processus GUI n'a aucun handle de
    // sortie hérité ni console parente à rattacher, la
    // sonde serait muette (prouvé chez Redouane le
    // 20 déc. 2026). Le fichier reste lisible en support.
    {
        use std::io::Write;
        let dir = Settings::data_dir();
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("pandia-perf-probe.txt"))
        {
            let _ = writeln!(f, "{line}");
        }
    }
    #[cfg(windows)]
    {
        let handle = PROBE_OUTPUT.load(Ordering::Acquire);
        if handle != 0 {
            extern "system" {
                fn WriteFile(
                    handle: *mut std::ffi::c_void,
                    buffer: *const u8,
                    bytes: u32,
                    written: *mut u32,
                    overlapped: *mut std::ffi::c_void,
                ) -> i32;
            }
            let text = format!("{line}\r\n");
            let mut written = 0u32;
            let ok = unsafe {
                WriteFile(
                    handle as *mut std::ffi::c_void,
                    text.as_ptr(),
                    text.len() as u32,
                    &mut written,
                    std::ptr::null_mut(),
                )
            };
            if ok != 0 {
                return;
            }
        }
    }
    println!("{line}");
}

/// Verrou tolérant au poison : un panic passé ne doit pas
/// transformer chaque accès suivant en nouveau panic.
fn lock_tolerant<T>(mutex: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// Ligne de journal de crash (pure, testable).
fn crash_log_line(payload: &str, location: Option<(&str, u32, u32)>) -> String {
    match location {
        Some((file, line, col)) =>
            format!("[pandia-neuf] CRASH {file}:{line}:{col} : {payload}\n"),
        None => format!("[pandia-neuf] CRASH : {payload}\n"),
    }
}

/// Journalise tout panic dans le dossier de données avant de
/// laisser le comportement par défaut afficher le message :
/// un crash chez l'utilisateur laisse une trace exploitable
/// au lieu d'une fenêtre qui disparaît sans explication.
fn install_crash_log() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let payload = info.payload().downcast_ref::<&str>().map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "panic sans message".into());
        let location = info.location().map(|l| (l.file(), l.line(), l.column()));
        let line = crash_log_line(&payload, location);
        eprint!("{line}");
        // Aussi dans le journal de démarrage (miroir à côté
        // de l'exécutable, lisible par le support) : une
        // fermeture sans « app.run termine » doit dire si
        // c'est un panic et où (20 déc. 2026).
        startup_log(&format!("PANIC {:?}", std::thread::current().id()));
        startup_log(line.trim_end());
        let dir = Settings::data_dir();
        let _ = std::fs::create_dir_all(&dir);
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true)
            .open(dir.join("pandia-neuf-crash.log"))
        {
            let _ = f.write_all(line.as_bytes());
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(exe_dir) = exe.parent() {
                if exe_dir != dir {
                    if let Ok(mut f) = std::fs::OpenOptions::new()
                        .create(true).append(true)
                        .open(exe_dir.join("pandia-neuf-crash.log"))
                    {
                        let _ = f.write_all(line.as_bytes());
                    }
                }
            }
        }
        default_hook(info);
    }));
}

/// Retire une entrée d'historique par indice réel :
/// chemin unique du panneau/fenêtre Historique. Entrée
/// seulement, jamais le fichier ; persistance atomique
/// immédiate, échec = retour à l'historique d'avant et
/// notice claire, rien de différent entre l'écran et
/// le disque.
fn remove_history_entry_at(
    app: &App,
    history: &Rc<RefCell<History>>,
    history_path: &std::path::Path,
    index: usize,
) -> bool {
    let backup = history.borrow().clone();
    let removed = history.borrow_mut().remove_entry(index);
    let Some((entry, _count)) = removed else { return false };
    let snapshot = history.borrow().clone();
    match snapshot.save_to(history_path) {
        Ok(()) => {
            app.set_notice(if app.get_lang_en() {
                format!(
                    "Removed from history: {} (file kept)",
                    entry.media_title())
            } else {
                format!(
                    "Retiré de l'historique : {} (fichier conservé)",
                    entry.media_title())
            }.into());
        }
        Err(e) => {
            eprintln!("[pandia-neuf] historique non sauvegardé : {e}");
            *history.borrow_mut() = backup;
            app.set_notice(video_notice(
                "Retrait non sauvegardé : historique inchangé",
                "Removal not saved: history unchanged",
                app.get_lang_en()).into());
        }
    }
    true
}


/// Chemin d'un récent, extrait en valeur possédée : l'emprunt
/// de l'historique est relâché avant tout appel qui le réemprunte
/// en écriture (open_path). Régression crash 17 déc. 2026.
/// Désarme « Tout effacer » (état pur history.rs) et
/// réaffiche le libellé normal : fermeture ou changement
/// de panneau, délai écoulé, contexte modifié.
fn disarm_history_clear(
    app: &App,
    cell: &Rc<std::cell::Cell<pandia_neuf::history::ClearConfirm>>,
) {
    let mut confirm = cell.get();
    confirm.disarm();
    cell.set(confirm);
    app.set_history_clear_armed(false);
}

/// Garde taille et position de la fenêtre historique
/// pour le prochain lancement (bornées, history.rs :
/// la fenêtre rouvre où on l'a laissée, ramenée dans
/// l'écran le plus proche si celui-ci a disparu).
/// Maximisée ou réduite : géométrie précédente gardée
/// telle quelle (celle de l'écran entier ou du réduit
/// n'est pas celle à rouvrir). Position illisible :
/// ancienne position conservée, taille quand même
/// gardée. Échec dit en journal seulement : ne jamais
/// bloquer une fermeture pour une géométrie.
fn save_history_window_geometry(window: &HistoryWindow) {
    if window.window().is_maximized()
        || window.window().is_minimized()
    {
        return;
    }
    use slint::winit_030::WinitWindowAccessor;
    let size = window.window().size();
    let scale = window.window().scale_factor().max(0.1);
    let position = window
        .window()
        .with_winit_window(|w| w.outer_position().ok())
        .flatten();
    let previous = pandia_neuf::history::HistoryWindowGeometry::load_from(
        &pandia_neuf::history::HistoryWindowGeometry::file(),
    );
    let (x, y) = match position {
        Some(pos) => (
            Some(pos.x as f32 / scale),
            Some(pos.y as f32 / scale),
        ),
        None => (previous.x, previous.y),
    };
    let kept = pandia_neuf::history::HistoryWindowGeometry::clamped(
        size.width as f32 / scale,
        size.height as f32 / scale,
        x,
        y,
    );
    if let Err(e) = kept.save_to(
        &pandia_neuf::history::HistoryWindowGeometry::file(),
    ) {
        eprintln!("[pandia-neuf] géométrie fenêtre historique non gardée : {e}");
    }
}

/// Pose la position gardée de la fenêtre historique,
/// bornée à la zone de travail de l'écran le plus proche
/// de cette position (écran débranché = ramenée visible
/// sur l'écran restant le plus proche, jamais perdue).
/// `false` si la fenêtre système n'existe pas encore
/// (avant premier affichage) : l'appelant réessaie après
/// `show`. Sans position gardée, rien à poser (`true`).
fn restore_history_window_position(
    window: &HistoryWindow,
    kept: pandia_neuf::history::HistoryWindowGeometry,
) -> bool {
    use slint::winit_030::{winit, WinitWindowAccessor};
    let (Some(x), Some(y)) = (kept.x, kept.y) else {
        return true;
    };
    let scale = window.window().scale_factor().max(0.1);
    let work = work_rect_near(
        scale,
        x + kept.w / 2.0,
        y + kept.h / 2.0,
        monitor_rect(window.window(), scale),
    );
    let Some((x, y)) =
        kept.restore_position(work.x, work.y, work.w, work.h)
    else {
        return true;
    };
    window
        .window()
        .with_winit_window(|w| {
            w.set_outer_position(
                winit::dpi::LogicalPosition::new(x, y),
            );
        })
        .is_some()
}

/// Même contrat que la fenêtre historique pour les
/// Réglages séparés : géométrie bornée gardée entre
/// lancements, maximisée/réduite jamais écrasée,
/// position illisible = ancienne position conservée.
fn save_settings_window_geometry(window: &SettingsWindow) {
    if window.window().is_maximized()
        || window.window().is_minimized()
    {
        return;
    }
    use slint::winit_030::WinitWindowAccessor;
    let size = window.window().size();
    let scale = window.window().scale_factor().max(0.1);
    let position = window
        .window()
        .with_winit_window(|w| w.outer_position().ok())
        .flatten();
    let previous =
        pandia_neuf::settings_window::SettingsWindowGeometry::load_from(
            &pandia_neuf::settings_window::SettingsWindowGeometry::file(),
        );
    let (x, y) = match position {
        Some(pos) => (
            Some(pos.x as f32 / scale),
            Some(pos.y as f32 / scale),
        ),
        None => (previous.x, previous.y),
    };
    let kept =
        pandia_neuf::settings_window::SettingsWindowGeometry::clamped(
            size.width as f32 / scale,
            size.height as f32 / scale,
            x,
            y,
        );
    if let Err(e) = kept.save_to(
        &pandia_neuf::settings_window::SettingsWindowGeometry::file(),
    ) {
        eprintln!("[pandia-neuf] géométrie fenêtre réglages non gardée : {e}");
    }
}

fn restore_settings_window_position(
    window: &SettingsWindow,
    kept: pandia_neuf::settings_window::SettingsWindowGeometry,
) -> bool {
    use slint::winit_030::{winit, WinitWindowAccessor};
    let (Some(x), Some(y)) = (kept.x, kept.y) else {
        return true;
    };
    let scale = window.window().scale_factor().max(0.1);
    let work = work_rect_near(
        scale,
        x + kept.w / 2.0,
        y + kept.h / 2.0,
        monitor_rect(window.window(), scale),
    );
    let Some((x, y)) =
        kept.restore_position(work.x, work.y, work.w, work.h)
    else {
        return true;
    };
    window
        .window()
        .with_winit_window(|w| {
            w.set_outer_position(
                winit::dpi::LogicalPosition::new(x, y),
            );
        })
        .is_some()
}

fn recent_path(history: &History, index: Option<usize>) -> Option<String> {
    match index {
        Some(i) => history.recents.get(i).map(|r| r.path.clone()),
        None => history.recents.first().map(|r| r.path.clone()),
    }
}

/// Arme la confirmation corbeille partagée (fichier en
/// cours du menu Fichier, ou entrée d'historique façon
/// IINA cahier §4) : éligibilité fraîche, identité
/// capturée à l'ouverture, message nommant le fichier,
/// focus initial sur Annuler. Refus = notice dite, rien
/// n'est supprimé, lecture intacte. `true` si la modale
/// est ouverte.
fn arm_delete_confirmation(
    app: &App,
    pending_delete: &Rc<RefCell<Option<(
        pandia_neuf::trash::DeleteCandidate,
        pandia_neuf::trash::FileIdentity,
        bool,
    )>>>,
    delete_confirm: &Rc<std::cell::Cell<pandia_neuf::trash::DeleteConfirm>>,
    path: &str,
    from_history: bool,
    has_media: bool,
    history_window: Option<&HistoryWindow>,
) -> bool {
    let verdict = if from_history {
        // Forme réseau refusée avant sonde disque.
        pandia_neuf::trash::history_candidate(path)
    } else {
        pandia_neuf::trash::eligibility(
            has_media,
            Some(path),
            pandia_neuf::trash::file_facts(std::path::Path::new(path)),
        )
    };
    let candidate = match verdict {
        Ok(candidate) => candidate,
        Err(refusal) => {
            app.set_notice(
                refusal.message_lang(app.get_lang_en()).into());
            return false;
        }
    };
    let identity = match pandia_neuf::trash::capture_identity_lang(
        std::path::Path::new(&candidate.path),
        app.get_lang_en(),
    ) {
        Ok(identity) => identity,
        Err(e) => {
            app.set_notice(e.message().to_string().into());
            return false;
        }
    };
    let message = pandia_neuf::trash::confirmation_message_lang(
        &candidate.file_name,
        candidate.readonly,
        app.get_lang_en(),
    );
    *pending_delete.borrow_mut() = Some((candidate, identity, from_history));
    let mut confirm = delete_confirm.get();
    confirm.reset();
    delete_confirm.set(confirm);
    // Modale dans la fenêtre émettrice : historique
    // séparé = sa propre confirmation, jamais un saut
    // vers la fenêtre principale.
    match history_window {
        Some(window) => {
            window.set_delete_message(message.into());
            window.set_delete_focus_trash(false);
            window.set_delete_open(true);
        }
        None => {
            app.set_delete_message(message.into());
            app.set_delete_focus_trash(false);
            app.set_delete_open(true);
        }
    }
    true
}

/// Empreinte d'une sidebar : chemins de toutes les lignes
/// dans l'ordre, en valeurs possédées. Capturée à
/// l'ouverture du menu de ligne, revérifiée à l'action
/// (context_menu::RowTarget) : liste changée, même entre
/// doublons du même chemin, = refus plutôt que mauvaise
/// occurrence.
fn row_snapshot(
    kind: pandia_neuf::context_menu::RowKind,
    playlist: &Playlist,
    history: &History,
) -> Vec<String> {
    use pandia_neuf::context_menu::RowKind;
    match kind {
        RowKind::Playlist => playlist
            .items()
            .iter()
            .map(|item| item.path.to_string_lossy().into_owned())
            .collect(),
        RowKind::History => history
            .recents
            .iter()
            .map(|entry| entry.path.clone())
            .collect(),
    }
}

/// Lignes affichables d'un niveau de menu : coche, libellé
/// dynamique, chevron de cascade et raccourci affiché sont
/// composés ici ; grisés et séparateurs partent en champs
/// pour le rendu (texte atténué, trait de séparation).
fn menu_rows(items: &[pandia_neuf::menus::MenuItem]) -> Vec<MenuRow> {
    items.iter().map(|it| MenuRow {
        // Libellé seul : coche, chevron de cascade et
        // raccourci sont dessinés/placés par MenuPanel
        // (formes Slint), jamais collés en glyphes texte
        // que la police peut rendre en rectangle (défaut
        // signalé par Redouane le 21 déc. 2026).
        label: if it.separator { String::new() } else { it.label.clone() }.into(),
        enabled: it.enabled && !it.separator,
        separator: it.separator,
        accessible_label: if it.separator { String::new() } else { it.label.clone() }.into(),
        checkable: it.checked.is_some(),
        checked: it.checked == Some(true),
        has_submenu: !it.submenu.is_empty(),
        shortcut: it.shortcut.clone().unwrap_or_default().into(),
    }).collect()
}

/// Vue possédée des deux panneaux visibles (menu + cascade),
/// extraite de l'état de navigation avant tout appel
/// interface : aucun emprunt ne traverse un `set_*`.
struct MenuView {
    family: i32,
    title: String,
    rows: Vec<MenuRow>,
    selected: i32,
    /// Menu contextuel du clic droit : aucune famille
    /// surlignée, panda dans le titre, panneau ancré au
    /// point du clic.
    context: bool,
    /// Menu de ligne playlist/historique : clic droit
    /// extérieur distingué côté interface.
    row_context: bool,
    /// Menu chemin du titre : bouton titre déplié côté
    /// interface tant qu'il est ouvert.
    title_context: bool,
    anchor: Option<(f32, f32)>,
    /// Titre, lignes, sélection et ligne du parent (pour
    /// aligner la cascade dessus).
    sub: Option<(String, Vec<MenuRow>, i32, usize)>,
}

fn menu_view(nav: &pandia_neuf::menu_nav::MenuNav) -> MenuView {
    let start = nav.visible_start();
    let left = nav.level(start).expect("niveau visible");
    let sub = nav.level(start + 1).map(|level| (
        level.title.clone(),
        menu_rows(&level.items),
        level.selected.map(|i| i as i32).unwrap_or(-1),
        left.selected.unwrap_or(0),
    ));
    MenuView {
        family: if nav.is_context() { -1 } else { nav.family() as i32 },
        title: left.title.clone(),
        rows: menu_rows(&left.items),
        selected: left.selected.map(|i| i as i32).unwrap_or(-1),
        context: nav.is_context(),
        row_context: nav.is_row_context(),
        title_context: nav.is_title_context(),
        anchor: nav.anchor(),
        sub,
    }
}

/// Ne republie un modèle de lignes que s'il a changé : le
/// survol traverse les lignes sans réinitialiser le
/// défilement du panneau (le `changed items` de l'interface
/// ne part que sur un vrai changement de contenu).
fn set_menu_rows(current: slint::ModelRc<MenuRow>, rows: Vec<MenuRow>,
                 set: impl FnOnce(slint::ModelRc<MenuRow>)) {
    use slint::Model as _;
    let unchanged = current.row_count() == rows.len()
        && rows.iter().enumerate().all(|(i, row)| {
            current.row_data(i).is_some_and(|old| {
                old.label == row.label && old.enabled == row.enabled
                    && old.separator == row.separator
                    && old.accessible_label == row.accessible_label
                    && old.checkable == row.checkable
                    && old.checked == row.checked
                    && old.has_submenu == row.has_submenu
                    && old.shortcut == row.shortcut
            })
        });
    if !unchanged {
        set(slint::ModelRc::new(slint::VecModel::from(rows)));
    }
}

/// Ligne de sidebar avec sémantique accessible honnête.
/// `kind` suit la convention de `ui/app.slint` : 0 action,
/// 1 en-tête, 2 case, 3 choix, 4 nombre, 5 texte,
/// 6 information, 7 pas à pas −/+. Le libellé visuel
/// garde sa forme IINA ;
/// le libellé accessible, la description et la valeur sont
/// séparés pour que Narrator ne lise ni glyphes ni doublons.
#[allow(clippy::too_many_arguments)]
fn panel_row(label: String, accessible_label: String,
             description: String, value: String, kind: i32,
             checkable: bool, checked: bool, header: bool,
             enabled: bool) -> PanelRow {
    PanelRow {
        label: label.into(),
        accessible_label: accessible_label.into(),
        description: description.into(),
        value: value.into(),
        kind, checkable, checked, header, enabled,
        browse: false,
        browse_label: "".into(),
        missing: false,
        selected: false,
        expanded: false,
        selected_rank: -1,
        step_value: 0.0,
        step_min: 0.0,
        step_max: 0.0,
        step_step: 1.0,
        step_precision: 1.0,
        step_suffix: "".into(),
        step_signed: false,
        eq_gains: Default::default(),
        eq_values: Default::default(),
        eq_labels: Default::default(),
        can_move_up: false,
        can_move_down: false,
        favorite: false,
    }
}

/// Bloc égaliseur vertical dédié façon IINA (kind 8) :
/// une seule ligne haute portant les 10 gains assainis,
/// leurs valeurs exactes sans suffixe pour le champ noir
/// de chaque colonne et les étiquettes de fréquences.
/// Remplace les dix anciennes lignes horizontales ; les
/// rappels de bande gardent leurs indices 3+bande pour
/// `apply_quick_slider`, `quick_slider_value` et le
/// champ numérique, la réinitialisation devient la
/// ligne 4 du panneau Audio.
fn panel_equalizer(gains: [f64; 10], user: &[pandia_neuf::equalizer::EqUserPreset], lang_en: bool) -> PanelRow {
    use pandia_neuf::equalizer as eq;
    let gains = eq::sanitize_gains(gains);
    let mut row = panel_row(
        if lang_en { "Equalizer" } else { "Égaliseur" }.into(),
        if lang_en { "10-band equalizer" } else { "Égaliseur 10 bandes" }.into(),
        if lang_en {
            "Vertical sliders from 32 hertz to 16 kilohertz, between minus 12 and plus 12 decibels"
        } else {
            "Curseurs verticaux de 32 hertz à 16 kilohertz, entre moins 12 et plus 12 décibels"
        }.into(),
        eq::preset_label_with_user_lang(gains, user, lang_en).into(),
        8, false, false, false, true);
    row.eq_gains = slint::ModelRc::new(
        slint::VecModel::from(
            gains.iter().map(|g| *g as f32).collect::<Vec<_>>()));
    row.eq_values = slint::ModelRc::new(
        slint::VecModel::from(
            gains.iter()
                .map(|g| slint::SharedString::from(
                    eq::format_gain_value(*g)))
                .collect::<Vec<_>>()));
    row.eq_labels = slint::ModelRc::new(
        slint::VecModel::from(
            eq::EQ_BAND_LABELS.iter()
                .map(|l| slint::SharedString::from(*l))
                .collect::<Vec<_>>()));
    row
}

/// Ligne pas à pas (kind 7) : curseur glissant visible
/// façon IINA quand `min < max` (ajustements vidéo,
/// bandes d'égaliseur, positions de sous-titres :
/// libellé court, piste, valeur à droite, glisser et
/// Narrator en vrai slider), sinon boutons −/+ seuls
/// (préréglage égaliseur). Bornes, pas Narrator, suffixe
/// et signe portés par la ligne pour que l'interface
/// annonce et affiche la vraie plage sans la deviner.
#[allow(clippy::too_many_arguments)]
fn panel_stepper(label: String, accessible_label: String,
                 description: String, value: String,
                 step_value: f64, step_min: f64,
                 step_max: f64, step_step: f64,
                 step_suffix: &str,
                 step_signed: bool) -> PanelRow {
    let mut row = panel_row(label, accessible_label,
                            description, value, 7,
                            false, false, false, true);
    row.step_value = step_value as f32;
    row.step_min = step_min as f32;
    row.step_max = step_max as f32;
    row.step_step = step_step as f32;
    row.step_suffix = step_suffix.into();
    row.step_signed = step_signed;
    row
}

/// Même curseur à précision fractionnaire (délais
/// 0,1 s) : le pas Narrator reste porté par
/// `panel_stepper`, seule la quantification du glisser
/// change, un seul modèle de ligne.
#[allow(clippy::too_many_arguments)]
fn panel_stepper_precise(label: String, accessible_label: String,
                 description: String, value: String,
                 step_value: f64, step_min: f64,
                 step_max: f64, step_step: f64,
                 step_precision: f64,
                 step_suffix: &str,
                 step_signed: bool) -> PanelRow {
    let mut row = panel_stepper(label, accessible_label,
        description, value, step_value, step_min, step_max,
        step_step, step_suffix, step_signed);
    row.step_precision = step_precision as f32;
    row
}

/// Ligne interrupteur des cartes rapides façon IINA :
/// libellé visuel = le nom seul, l'interrupteur dessiné
/// montre l'état ; Narrator entend le nom, la
/// description, la valeur et l'état coché séparément.
fn panel_toggle(label: &str, description: &str, on: bool,
                lang_en: bool) -> PanelRow {
    let state = match (on, lang_en) {
        (true, true) => "on",
        (false, true) => "off",
        (true, false) => "activé",
        (false, false) => "coupé",
    };
    panel_row(
        label.to_string(),
        label.to_string(),
        description.to_string(),
        state.into(),
        2, true, on, false, true)
}

/// Valeur du thème du panneau rapide : Système/Clair/
/// Sombre en français (source `theme::theme_label`),
/// System/Light/Dark en anglais, même choix persisté.
fn quick_theme_label(choice: usize, lang_en: bool)
    -> &'static str {
    if lang_en {
        match choice { 1 => "Light", 2 => "Dark", _ => "System" }
    } else {
        pandia_neuf::theme::theme_label(choice)
    }
}

/// Refus d'ajustement fenêtre-vidéo du panneau rapide :
/// même ordre de raisons que `layout::fit_refusal`
/// (source française), texte anglais quand l'interface
/// est en anglais, `None` si l'action peut partir.
fn quick_fit_refusal(ctx: pandia_neuf::layout::FitContext,
                     lang_en: bool) -> Option<&'static str> {
    if !lang_en {
        return pandia_neuf::layout::fit_refusal(ctx);
    }
    if ctx.music {
        Some("Fit window to video: size locked in music mode")
    } else if ctx.mini {
        Some("Fit window to video: size locked in mini player")
    } else if ctx.fullscreen {
        Some("Fit window to video: exit full screen first")
    } else if !ctx.has_media || ctx.audio_only || !ctx.has_video {
        Some("Fit window to video: only with a video playing")
    } else {
        None
    }
}

/// Format d'image du panneau rapide : seuls
/// « Automatique » et la virgule de « 2,35:1 » changent
/// en anglais, les ratios chiffrés sont identiques.
fn quick_aspect_label(label: &'static str, lang_en: bool)
    -> &'static str {
    match (label, lang_en) {
        ("Automatique", true) => "Automatic",
        ("2,35:1", true) => "2.35:1",
        _ => label,
    }
}

/// Notices après clic des lignes Layout du panneau
/// rapide : même action et même persistance, seul le
/// texte suit la langue de l'interface ; français
/// inchangé quand `lang_en` est faux.
fn quick_theme_notice(choice: usize, lang_en: bool)
    -> String {
    if lang_en {
        format!("Theme: {}",
                quick_theme_label(choice, true))
    } else {
        format!("Thème : {}",
                quick_theme_label(choice, false))
    }
}

fn quick_fit_success_notice(w: i32, h: i32,
                            lang_en: bool) -> String {
    if lang_en {
        format!("Window fitted to video: {w}×{h}")
    } else {
        format!("Fenêtre ajustée à la vidéo : {w}×{h}")
    }
}

/// Message futur inconnu des traductions bornées : en
/// interface anglaise, il n'est plus servi tel quel sans
/// contexte ; un cadre anglais contextuel dit ce qui
/// n'a pas abouti et conserve le détail d'origine mot pour
/// mot (diagnostic, rien d'inventé ni de perdu). Le
/// français ne passe jamais par ici.
fn unknown_message_en(context: &str, original: &str)
    -> String {
    format!("{context} Details: {original}")
}

/// Traduction bornée des refus connus de
/// `fit_window_to_video` (ceux de `layout::fit_refusal`,
/// mêmes textes anglais que `quick_fit_refusal`, plus
/// les dimensions inconnues) : le menu Vidéo garde le
/// français d'origine, un refus inconnu est encadré en
/// anglais avec son détail conservé.
fn quick_fit_refusal_notice(refusal: &str,
                            lang_en: bool) -> String {
    if !lang_en {
        return refusal.to_string();
    }
    match refusal {
        "Ajuster la fenêtre à la vidéo : taille verrouillée en mode musique" =>
            "Fit window to video: size locked in music mode".into(),
        "Ajuster la fenêtre à la vidéo : taille verrouillée en mini-lecteur" =>
            "Fit window to video: size locked in mini player".into(),
        "Ajuster la fenêtre à la vidéo : sortir du plein écran d'abord" =>
            "Fit window to video: exit full screen first".into(),
        "Ajuster la fenêtre à la vidéo : seulement avec une vidéo en cours" =>
            "Fit window to video: only with a video playing".into(),
        "Ajuster la fenêtre à la vidéo : dimensions de la vidéo inconnues pour le moment" =>
            "Fit window to video: video dimensions unknown for now".into(),
        _ => unknown_message_en(
            "Fit window to video could not be completed.",
            refusal),
    }
}

fn quick_controls_notice(position: i32, lang_en: bool)
    -> String {
    if lang_en {
        format!("Controls position: {}", match position {
            1 => "docked at the bottom",
            2 => "docked at the top",
            _ => "floating",
        })
    } else {
        format!("Position des contrôles : {}",
                match position {
                    1 => "dockée en bas",
                    2 => "dockée en haut",
                    _ => "flottante",
                })
    }
}

fn quick_sidebar_notice(settings: bool, left: bool,
                        lang_en: bool) -> String {
    match (settings, lang_en) {
        (true, true) => format!(
            "Settings sidebar: {}",
            if left { "left" } else { "right" }),
        (false, true) => format!(
            "Playlist/Chapters sidebar: {}",
            if left { "left" } else { "right" }),
        (true, false) => format!(
            "Sidebar Réglages : {}",
            if left { "gauche" } else { "droite" }),
        (false, false) => format!(
            "Sidebar Playlist/Chapitres : {}",
            if left { "gauche" } else { "droite" }),
    }
}

/// Notices du menu Vidéo et de ses éditeurs : même
/// action, même persistance, seul le texte suit la
/// langue ; français inchangé quand `lang_en` est faux.
fn video_notice<'a>(fr: &'a str, en: &'a str,
                    lang_en: bool) -> &'a str {
    if lang_en { en } else { fr }
}

fn video_size_locked_notice(lang_en: bool) -> &'static str {
    video_notice(
        "Taille verrouillée en mode musique/mini",
        "Size locked in music/mini mode", lang_en)
}

fn video_aspect_lock_notice(state: u8, lang_en: bool)
    -> &'static str {
    match (state, lang_en) {
        (0, true) => "Aspect lock off: window is free",
        (0, false) =>
            "Verrouillage de l’aspect coupé : fenêtre libre",
        (1, true) => "Window aspect locked to the video",
        (1, false) =>
            "Aspect de la fenêtre verrouillé sur le film",
        (_, true) =>
            "Aspect lock: only with a video playing",
        (_, false) =>
            "Verrouillage de l’aspect : seulement avec une vidéo en cours",
    }
}

fn panel_action(label: String, accessible_label: String,
                description: String, value: String) -> PanelRow {
    panel_row(label, accessible_label, description, value,
              0, false, false, false, true)
}

/// Action de panneau grisée honnêtement aux bornes
/// (monter déjà en haut, descendre déjà en bas) :
/// visible mais inactive, raison dans la description.
fn panel_action_enabled(label: String, accessible_label: String,
                        description: String, enabled: bool) -> PanelRow {
    panel_row(label, accessible_label, description,
              String::new(), 0, false, false, false, enabled)
}

fn panel_value(label: String, accessible_label: &str,
               value: String, kind: i32) -> PanelRow {
    panel_row(label, accessible_label.to_string(),
              String::new(), value, kind,
              false, false, false, true)
}

/// Publie l'état du menu (ou sa fermeture, lignes conservées
/// pour le fondu de sortie). `scroll_root` est le défilement
/// du panneau de gauche, pour aligner la cascade sur la
/// ligne du parent même quand le menu est défilé.
fn publish_menu(app: &App, view: Option<MenuView>, scroll_root: f32) {
    let Some(view) = view else {
        app.set_menu_sub_open(false);
        app.set_menu_family_index(-1);
        app.set_menu_row_context(false);
        app.set_menu_title_context(false);
        app.set_menu_open(false);
        return;
    };
    // Un menu de famille réveille l'OSC (sa barre doit être
    // là) ; le menu contextuel, lui, naît sur la vidéo sans
    // faire surgir barre ni OSC masqués.
    if !view.context {
        app.set_osc_visible(true);
    }
    app.set_menu_family_index(view.family);
    app.set_menu_context(view.context);
    app.set_menu_row_context(view.row_context);
    app.set_menu_title_context(view.title_context);
    if app.get_menu_title().as_str() != view.title {
        app.set_menu_title(view.title.into());
    }
    // Géométrie des panneaux, même largeur que l'interface :
    // resserrée sur fenêtre étroite pour que la cascade
    // tienne à côté du menu au lieu de le recouvrir.
    let k = app.get_k();
    let size = app.window().size();
    let scale = app.window().scale_factor().max(0.1);
    let (win_w, win_h) = (size.width as f32 / scale, size.height as f32 / scale);
    let panel_w = pandia_neuf::layout::ChromeDensity::menu_panel_w(win_w);
    // Densité chrome (compact OSC/menus) : même modèle pur
    // que les propriétés Slint, aucune constante recopiée.
    let chrome = pandia_neuf::layout::chrome_density(app.get_compact_interface());
    let root_len = view.rows.len();
    let root_separators = view.rows.iter().filter(|r| r.separator).count();
    // Préfixe séparateurs avant chaque rangée, gardé avant
    // le déplacement des lignes vers le modèle Slint :
    // alignement cascade au pixel, séparateurs fins compris.
    let mut separators_before = Vec::with_capacity(view.rows.len() + 1);
    let mut seen = 0usize;
    for row in &view.rows {
        separators_before.push(seen);
        if row.separator { seen += 1; }
    }
    separators_before.push(seen);
    app.set_menu_separator_count(root_separators as i32);
    app.set_menu_selected_separators_before(view.rows.iter()
        .take(view.selected.max(0) as usize)
        .filter(|r| r.separator).count() as i32);
    let root_h = chrome.menu_panel_h(root_len, root_separators)
        .min((win_h - 16.0).max(chrome.menu_panel_h(0, 0)));
    // Famille : sous la barre. Contextuel : au point du clic
    // droit, borné dans la fenêtre (context_menu.rs).
    let (root_x, root_y) = match (view.context, view.anchor) {
        (true, Some((click_x, click_y))) => {
            pandia_neuf::context_menu::clamp_context_position(
                win_w, win_h, click_x, click_y, panel_w, root_h, 8.0)
        }
        // Famille : panneau ancré sous son titre dans la
        // barre (layout::menu_family_x), jamais figé à
        // gauche ; le survol d'une autre famille le fait
        // glisser sous le nouveau titre.
        _ => (chrome.menu_family_x(view.family, win_w, panel_w, k,
                                    app.get_music_mode()
                                        || app.get_mini_mode()),
              if app.get_has_media() { chrome.osc_top_y() * k } else { chrome.menu_bar_h * k }),
    };
    app.set_menu_x(root_x);
    app.set_menu_y(root_y);
    set_menu_rows(app.get_menu_items(), view.rows,
                  |rows| app.set_menu_items(rows));
    app.set_menu_selected(view.selected);
    match view.sub {
        Some((title, rows, selected, parent_row)) => {
            if app.get_menu_sub_title().as_str() != title {
                app.set_menu_sub_title(title.into());
            }
            let sub_len = rows.len();
            let sub_separators = rows.iter().filter(|r| r.separator).count();
            app.set_menu_sub_separator_count(sub_separators as i32);
            app.set_menu_sub_selected_separators_before(rows.iter()
                .take(selected.max(0) as usize)
                .filter(|r| r.separator).count() as i32);
            set_menu_rows(app.get_menu_sub_items(), rows,
                          |rows| app.set_menu_sub_items(rows));
            app.set_menu_sub_selected(selected);
            // Géométrie pure testée (menu_nav::cascade_position) :
            // à droite du parent, retournée à gauche si la
            // fenêtre est étroite, bornée dans la fenêtre.
            // Le parent est le panneau publié ci-dessus :
            // barre de menus ou point du clic droit.
            let panel_h = chrome.menu_panel_h(sub_len, sub_separators)
                .min((win_h - 16.0).max(chrome.menu_panel_h(0, 0)));
            let separators_before_parent = separators_before
                .get(parent_row).copied().unwrap_or(root_separators);
            let desired_y = root_y + parent_row as f32 * chrome.menu_row_h
                - separators_before_parent as f32 * (chrome.menu_row_h - 9.0)
                - scroll_root;
            let (x, y) = pandia_neuf::menu_nav::cascade_position(
                win_w, win_h, root_x, panel_w, desired_y,
                panel_w, panel_h, 8.0);
            app.set_menu_sub_x(x);
            app.set_menu_sub_y(y);
            app.set_menu_sub_open(true);
        }
        None => app.set_menu_sub_open(false),
    }
    app.set_menu_open(true);
}

/// Ouvre un dossier (ou révèle un fichier) dans l'Explorateur /
/// Finder / gestionnaire de fichiers du système.
/// Afficher un chemin de ligne dans l'Explorateur,
/// refus dits : flux distant, fichier disparu. Chemin
/// unique du menu de ligne et du menu de ligne historique.
fn show_path_in_explorer(app: &App, path: &str) {
    if path.contains("://") {
        app.set_notice(video_notice(
            "Flux distant : rien à afficher dans l’Explorateur",
            "Remote stream: nothing to show in Explorer",
            app.get_lang_en()).into());
    } else if !std::path::Path::new(path).exists() {
        app.set_notice(video_notice(
            "Fichier introuvable : rien à afficher dans l’Explorateur",
            "File not found: nothing to show in Explorer",
            app.get_lang_en()).into());
    } else if let Err(e) =
        open_in_explorer(std::path::Path::new(path), true, app.get_lang_en())
    {
        app.set_notice(e.into());
    }
}

fn open_in_explorer(path: &std::path::Path, reveal: bool, lang_en: bool) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut c = std::process::Command::new("explorer");
        if reveal {
            // Guillemets internes exigés par l'analyseur
            // d'Explorer dès que le chemin contient un espace.
            c.arg(format!("/select,\"{}\"", path.display()));
        } else {
            c.arg(path);
        }
        c
    };
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut c = std::process::Command::new("open");
        if reveal {
            c.arg("-R");
        }
        c.arg(path);
        c
    };
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let mut command = {
        let mut c = std::process::Command::new("xdg-open");
        if reveal {
            c.arg(path.parent().unwrap_or(path));
        } else {
            c.arg(path);
        }
        c
    };
    command
        .spawn()
        .map(|_| ())
        .map_err(|e| if lang_en {
            format!("Could not open: {e}")
        } else {
            format!("Ouverture impossible : {e}")
        })
}

/// Copie du texte dans le presse-papiers système (clip / pbcopy /
/// wl-copy / xclip). `false` si aucun outil n'a accepté.
/// Copie hors thread UI : l'outil externe (clip/pbcopy/…)
/// peut traîner, l'interface ne doit jamais geler pour une
/// copie. Résultat rendu par `on_done` sur un thread
/// de travail ; à l'appelant de revenir sur l'UI.
fn copy_to_clipboard_async(
    text: String,
    on_done: impl FnOnce(bool) + Send + 'static,
) {
    std::thread::spawn(move || on_done(copy_to_clipboard(&text)));
}

fn copy_to_clipboard(text: &str) -> bool {
    use std::io::Write;
    #[cfg(target_os = "windows")]
    let candidates: &[&[&str]] = &[&["clip"]];
    #[cfg(target_os = "macos")]
    let candidates: &[&[&str]] = &[&["pbcopy"]];
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let candidates: &[&[&str]] = &[&["wl-copy"], &["xclip", "-selection", "clipboard"], &["xsel", "--clipboard", "--input"]];
    for candidate in candidates {
        let Ok(mut child) = std::process::Command::new(candidate[0])
            .args(&candidate[1..])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
        else {
            continue;
        };
        let written = match child.stdin.take() {
            Some(mut stdin) => stdin.write_all(text.as_bytes()).is_ok(),
            None => false,
        };
        // Attente bornée : un outil presse-papiers bloqué ne
        // doit jamais figer l'interface (thread UI).
        let deadline = std::time::Instant::now()
            + std::time::Duration::from_secs(2);
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    if written && status.success() {
                        return true;
                    }
                    break;
                }
                Ok(None) if std::time::Instant::now() < deadline => {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
            }
        }
    }
    false
}

/// Ouvre une nouvelle fenêtre Pandia (nouveau processus) sur un
/// fichier ou une adresse. L'argument interne exact en tête
/// contourne l'instance unique : geste explicite des menus,
/// jamais présent dans les associations de fichiers, donc un
/// double-clic va toujours à l'instance déjà ouverte.
fn spawn_new_window(arg: &str, lang_en: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| if lang_en {
        format!("Could not open a new window: {e}")
    } else {
        format!("Nouvelle fenêtre impossible : {e}")
    })?;
    std::process::Command::new(exe)
        .arg(pandia_neuf::single_instance::NEW_WINDOW_ARG)
        .arg(arg)
        .spawn()
        .map(|_| ())
        .map_err(|e| if lang_en {
            format!("Could not open a new window: {e}")
        } else {
            format!("Nouvelle fenêtre impossible : {e}")
        })
}

/// Identité du média courant pour le menu chemin du
/// titre : un chemin relatif est rattaché lexicalement au
/// dossier courant du processus (celui du lancement, qui
/// a résolu l'ouverture) et une URI `file://` décodée en
/// chemin, sans sonde disque ni résolution de liens.
fn resolve_title_identity(current: &str) -> String {
    let current = current.trim();
    if current.is_empty()
        || pandia_neuf::launch::is_stream_url(current)
    {
        return current.to_string();
    }
    // Même résolution que listes/collage : `file://`
    // décodé en chemin, relatif joint au dossier courant,
    // schéma étranger refusé (repli sur la valeur brute,
    // le modèle dira si elle est affichable).
    let base = std::env::current_dir().unwrap_or_default();
    pandia_neuf::launch::resolve_playlist_entry(current, &base)
        .unwrap_or_else(|| current.to_string())
}

/// Choisit un fichier et l'ouvre dans une nouvelle fenêtre.
fn pick_and_spawn_new_window(app: &App) {
    if let Some(path) = rfd::FileDialog::new()
        .add_filter(if app.get_lang_en() { "Media" } else { "Médias" }, &["mkv", "mp4", "avi", "mov", "webm", "mp3", "flac", "ogg", "m4a", "wav"])
        .pick_file()
    {
        if let Err(e) = spawn_new_window(&path.to_string_lossy(), app.get_lang_en()) {
            app.set_notice(e.into());
        }
    }
}

/// Verdict du dossier de paquets surveillé (Réglages >
/// Général > Mises à jour) : un paquet plus récent complet
/// attend, rien de proposable, ou dossier inutilisable
/// avec raison affichable. Lecture seule, bornée, locale :
/// aucun réseau (UNC et lettre mappée refusés avant tout
/// accès, junctions revérifiées après canonisation), un
/// niveau de sous-dossiers, VERSION.txt plafonné. Jamais
/// d'application automatique : le démarrage prévient, le
/// menu confirme puis applique par le flux manuel.
/// Pièces réellement présentes dans un paquet : fichier
/// ordinaire non vide, jamais un lien (un VERSION.txt ou
/// un exe en symlink vers le réseau serait suivi par les
/// lectures suivantes et refusé par update.ps1 de toute
/// façon). `symlink_metadata` ne suit pas le lien.
fn present_package_files(dir: &std::path::Path) -> Vec<&'static str> {
    pandia_neuf::update_trigger::REQUIRED_PACKAGE_FILES
        .iter()
        .copied()
        .filter(|name| {
            std::fs::symlink_metadata(dir.join(name))
                .map(|meta| {
                    meta.is_file() && !meta.file_type().is_symlink() && meta.len() > 0
                })
                .unwrap_or(false)
        })
        .collect()
}

/// Notes de version d'un paquet, lues bornées et sans
/// lien comme VERSION.txt ; absentes ou invalides =
/// aucune note, jamais un refus du paquet (anciens
/// paquets sans le fichier restent proposables).
fn read_package_notes(
    dir: &std::path::Path,
    candidate: &pandia_neuf::install::Version,
) -> Vec<String> {
    use pandia_neuf::update_trigger as ut;
    let path = dir.join(ut::RELEASE_NOTES_FILE);
    let Ok(meta) = std::fs::symlink_metadata(&path) else {
        return Vec::new();
    };
    if !meta.is_file()
        || meta.file_type().is_symlink()
        || meta.len() == 0
        || meta.len() > ut::MAX_RELEASE_NOTES_BYTES
    {
        return Vec::new();
    }
    std::fs::read_to_string(&path)
        .map(|text| ut::parse_release_notes(&text, candidate))
        .unwrap_or_default()
}

enum WatchedUpdate {
    Found(
        std::path::PathBuf,
        pandia_neuf::install::Version,
        Vec<String>,
    ),
    None,
    Invalid(String),
}


fn current_install_dir(local_app_data: &str) -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let parent = exe.parent()?;
    let manifest_path = parent.join("install-manifest.txt");
    let manifest = std::fs::symlink_metadata(&manifest_path).ok()
        .filter(|meta| meta.is_file() && !meta.file_type().is_symlink()
            && meta.len() <= 64 * 1024)
        .and_then(|_| std::fs::read_to_string(&manifest_path).ok());
    pandia_neuf::update_trigger::installed_dir_from_exe(
        &exe.to_string_lossy(), local_app_data, manifest.as_deref())
        .map(|_| parent.to_path_buf())
}

fn scan_watched_update(
    folder: &str,
    current: &pandia_neuf::install::Version,
    local_app_data: &str,
    lang_en: bool,
) -> WatchedUpdate {
    use pandia_neuf::update_trigger as ut;
    let current_dir = current_install_dir(local_app_data);
    let current_dir_text = current_dir.as_ref()
        .map(|dir| dir.to_string_lossy().into_owned());
    let folder = folder.trim();
    if folder.is_empty() {
        return WatchedUpdate::None;
    }
    // Formes réseau à slashs mixtes et chemins relatifs
    // refusés lexicalement, avant tout accès : un relatif
    // dépendrait du dossier courant du lancement, et
    // canoniser une forme réseau accède déjà au serveur.
    if folder.starts_with("\\/") || folder.starts_with("/\\")
        || pandia_neuf::launch::is_network_path(folder, drive_is_remote)
    {
        return WatchedUpdate::Invalid(video_notice(
            "le dossier des paquets est un dossier réseau, ignoré pour ne jamais figer le démarrage",
            "the package folder is a network folder, ignored so startup never freezes",
            lang_en).to_string());
    }
    let absolute = folder.starts_with('/')
        || pandia_neuf::launch::drive_letter_root(folder).is_some();
    if !absolute {
        return WatchedUpdate::Invalid(video_notice(
            "le dossier des paquets doit être un chemin absolu local, par exemple D:\\paquets",
            "the package folder must be a local absolute path, for example D:\\paquets",
            lang_en).to_string());
    }
    let root = match std::fs::canonicalize(folder) {
        Ok(root) => root,
        Err(e) => {
            return WatchedUpdate::Invalid(if lang_en {
                format!("package folder unreadable ({e})")
            } else {
                format!("dossier des paquets illisible ({e})")
            });
        }
    };
    if pandia_neuf::launch::is_network_path(&root.to_string_lossy(), drive_is_remote)
        || ut::package_is_current_install_dir(&root.to_string_lossy(), local_app_data, current_dir_text.as_deref())
    {
        return WatchedUpdate::Invalid(video_notice(
            "le dossier des paquets pointe sur le réseau ou sur l'installation actuelle",
            "the package folder points to the network or to the current installation",
            lang_en).to_string());
    }
    // Le dossier lui-même peut être un paquet, ou contenir
    // des paquets en sous-dossiers directs. Trié puis borné :
    // choix déterministe, jamais de balayage récursif.
    let mut dirs = vec![root.clone()];
    if let Ok(entries) = std::fs::read_dir(&root) {
        // Énumération bornée avant collecte/tri : pointer
        // le réglage sur un dossier énorme ne doit pas
        // figer le démarrage.
        let mut subdirs: Vec<std::path::PathBuf> = entries
            .take(1024)
            .flatten()
            .filter(|entry| entry.file_type().map(|t| t.is_dir()).unwrap_or(false))
            .map(|entry| entry.path())
            .collect();
        subdirs.sort();
        subdirs.truncate(ut::MAX_WATCHED_PACKAGES - 1);
        dirs.extend(subdirs);
    }
    let mut candidates: Vec<(String, String, Vec<&str>)> = Vec::new();
    for dir in dirs {
        let Ok(dir) = std::fs::canonicalize(&dir) else { continue };
        if pandia_neuf::launch::is_network_path(&dir.to_string_lossy(), drive_is_remote)
            || ut::package_is_current_install_dir(&dir.to_string_lossy(), local_app_data, current_dir_text.as_deref())
        {
            continue;
        }
        let version_file = dir.join("VERSION.txt");
        let Ok(meta) = std::fs::symlink_metadata(&version_file) else { continue };
        if !meta.is_file() || meta.file_type().is_symlink()
            || meta.len() == 0 || meta.len() > ut::MAX_VERSION_BYTES
        {
            continue;
        }
        let Ok(version_text) = std::fs::read_to_string(&version_file) else { continue };
        let present = present_package_files(&dir);
        candidates.push((dir.to_string_lossy().into_owned(), version_text, present));
    }
    let borrowed: Vec<(&str, &str, &[&str])> = candidates
        .iter()
        .map(|(dir, text, present)| (dir.as_str(), text.as_str(), present.as_slice()))
        .collect();
    match ut::choose_best_package(current, borrowed) {
        Some((dir, version)) => {
            let dir = std::path::PathBuf::from(dir);
            let notes = read_package_notes(&dir, &version);
            WatchedUpdate::Found(dir, version, notes)
        }
        None => WatchedUpdate::None,
    }
}

/// Menu Pandia > Rechercher des mises à jour… façon IINA,
/// en local honnête : aucun canal réseau n'est configuré, donc
/// l'utilisateur choisit le dossier d'un paquet local. Version
/// strictement supérieure et pièces d'intégrité exigées avant
/// confirmation ; ensuite un relais PowerShell visible attend
/// la fermeture de ce Pandia, applique le paquet via son
/// update.ps1 (sauvegarde, SHA256, rollback) et relance.
/// Aucun emprunt ne traverse les dialogues ni le lancement.
fn check_local_update(app: &App, update_folder: &str) {
    use pandia_neuf::update_trigger as ut;
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(e) => {
            app.set_notice(if app.get_lang_en() {
                format!("Update impossible: {e}")
            } else {
                format!("Mise à jour impossible : {e}")
            }.into());
            return;
        }
    };
    let local_app_data = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let current_dir = current_install_dir(&local_app_data);
    if current_dir.is_none() {
        app.set_notice(video_notice(
            "Mise à jour seulement depuis le Pandia installé (cette copie n'est pas l'installée). Rien modifié.",
            "Updates only from the installed Pandia (this copy is not the installed one). Nothing changed.",
            app.get_lang_en()).into());
        return;
    }
    let current = match pandia_neuf::install::Version::parse(
        pandia_neuf::version::current(),
    ) {
        Some(v) => v,
        None => {
            app.set_notice(video_notice(
                "Version actuelle illisible : mise à jour refusée.",
                "Current version unreadable: update refused.",
                app.get_lang_en()).into());
            return;
        }
    };
    // Dossier surveillé d'abord : un paquet plus récent
    // complet qui y attend est proposé directement (la
    // confirmation ci-dessous reste obligatoire). Sinon,
    // choix manuel comme avant, raison dite si le dossier
    // surveillé est inutilisable ou sans nouveauté.
    let chosen = match scan_watched_update(update_folder, &current, &local_app_data,
        app.get_lang_en()) {
        WatchedUpdate::Found(package, _, _) => package,
        watched => {
            if !update_folder.trim().is_empty() {
                let reason = match watched {
                    WatchedUpdate::Invalid(reason) => {
                        if app.get_lang_en() {
                            format!("Could not check the watched folder: {reason}. Choose a package manually.")
                        } else {
                            format!("Vérification du dossier surveillé impossible : {reason}. Choisis un paquet à la main.")
                        }
                    }
                    _ => video_notice(
                        "Aucune mise à jour plus récente dans le dossier surveillé. Choisis un paquet à la main.",
                        "No newer update in the watched folder. Choose a package manually.",
                        app.get_lang_en()).to_string(),
                };
                app.set_notice(reason.into());
            }
            let Some(chosen) = rfd::FileDialog::new()
                .set_title(video_notice(
                    "Choisir le dossier du paquet de mise à jour Pandia",
                    "Choose the Pandia update package folder",
                    app.get_lang_en()))
                .pick_folder()
            else {
                return; // Annulation : rien, en silence.
            };
            chosen
        }
    };
    // Canoniser : junctions/symlinks résolus avant toute
    // comparaison au dossier d'installation.
    let package = match std::fs::canonicalize(&chosen) {
        Ok(p) => p,
        Err(e) => {
            app.set_notice(if app.get_lang_en() {
                format!("Package folder unreadable: {e}. Nothing changed.")
            } else {
                format!("Dossier du paquet illisible : {e}. Rien modifié.")
            }.into());
            return;
        }
    };
    if ut::package_is_current_install_dir(
        &package.to_string_lossy(), &local_app_data,
        current_dir.as_ref().map(|dir| dir.to_string_lossy()).as_deref()) {
        app.set_notice(video_notice(
            "Ce dossier est l'installation actuelle, pas un paquet de mise à jour. Rien modifié.",
            "This folder is the current installation, not an update package. Nothing changed.",
            app.get_lang_en()).into());
        return;
    }
    let present = present_package_files(&package);
    // VERSION.txt plafonné et sans lien, comme au scan du
    // dossier surveillé : un fichier énorme ou un symlink
    // n'est pas un paquet.
    let version_text = std::fs::symlink_metadata(package.join("VERSION.txt"))
        .ok()
        .filter(|meta| {
            meta.is_file() && !meta.file_type().is_symlink()
                && meta.len() > 0 && meta.len() <= ut::MAX_VERSION_BYTES
        })
        .and_then(|_| std::fs::read_to_string(package.join("VERSION.txt")).ok())
        .unwrap_or_default();
    let candidate = match ut::assess_package_lang(&current, &version_text, &present,
        app.get_lang_en()) {
        Ok(v) => v,
        Err(reason) => {
            app.set_notice(reason.into());
            return;
        }
    };
    let notes = read_package_notes(&package, &candidate);
    let notes_block = if notes.is_empty() {
        video_notice(
            "Aucune note fournie pour ce paquet.\n\n",
            "No notes provided for this package.\n\n",
            app.get_lang_en()).to_string()
    } else {
        let joined = notes
            .iter()
            .map(|note| format!("- {note}"))
            .collect::<Vec<_>>()
            .join("\n");
        if app.get_lang_en() {
            format!(
                "Notes provided by the package (unverified origin):\n{joined}\n\n")
        } else {
            format!(
                "Notes fournies par le paquet (origine non vérifiée) :\n{joined}\n\n")
        }
    };
    let confirmed = rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Info)
        .set_title(video_notice(
            "Mise à jour de Pandia", "Pandia update",
            app.get_lang_en()))
        .set_description(if app.get_lang_en() {
            format!(
                "Package {candidate} found (current Pandia: {current}).\n\
                 Package folder: {}\n\n\
                 {notes_block}\
                 Pandia will close, apply the update with a backup \
                 and automatic rollback if it fails, then reopen.\n\
                 Package integrity is checked by SHA256 fingerprint \
                 (this is not a signature: only continue if this folder \
                 comes from you).\n\nContinue?",
                package.display())
        } else {
            format!(
                "Paquet {candidate} trouvé (Pandia actuel : {current}).\n\
                 Dossier du paquet : {}\n\n\
                 {notes_block}\
                 Pandia va se fermer, appliquer la mise à jour avec sauvegarde \
                 et retour arrière automatique en cas d'échec, puis se rouvrir.\n\
                 L'intégrité du paquet est vérifiée par empreinte SHA256 \
                 (ce n'est pas une signature : ne continue que si ce dossier \
                 vient de toi).\n\nContinuer ?",
                package.display())
        })
        .set_buttons(rfd::MessageButtons::YesNo)
        .show();
    if confirmed != rfd::MessageDialogResult::Yes {
        app.set_notice(video_notice(
            "Mise à jour annulée : rien modifié.",
            "Update cancelled: nothing changed.",
            app.get_lang_en()).into());
        return;
    }
    launch_update_relay(app, &exe, &package, None);
}

/// Relais d'application partagé paquet local / paquet
/// réseau téléchargé et vérifié : script installé copié en
/// temporaire exclusif, attente de fermeture bornée,
/// `update.ps1` (sauvegarde, SHA256, rollback, relance).
/// Le `update.ps1` du paquet n'est jamais exécuté tel
/// quel : c'est le script installé qui vérifie le paquet.
fn launch_update_relay(
    app: &App,
    exe: &std::path::Path,
    package: &std::path::Path,
    // Empreintes du manifeste signé pour un paquet
    // réseau : le relais les revérifie après la fermeture
    // de Pandia, avant update.ps1. None = paquet local,
    // intégrité SHA256 interne seulement, déjà dite.
    expected_hashes: Option<String>,
) {
    use pandia_neuf::update_trigger as ut;
    // Script de confiance : la copie installée de update.ps1,
    // copiée en temporaire (lancée depuis l'installation, elle
    // se remplacerait elle-même et se refuse). Le update.ps1
    // du paquet n'est jamais exécuté tel quel : c'est le script
    // installé qui vérifie les empreintes du paquet.
    let installed_script = exe
        .parent()
        .map(|dir| dir.join("update.ps1"))
        .unwrap_or_default();
    if !installed_script.is_file() {
        app.set_notice(video_notice(
            "update.ps1 installé absent : réinstalle Pandia depuis un paquet complet. Rien modifié.",
            "Installed update.ps1 missing: reinstall Pandia from a complete package. Nothing changed.",
            app.get_lang_en()).into());
        return;
    }
    // Création exclusive, nom imprévisible : jamais d'écrasement
    // d'un fichier pré-créé dans le temporaire.
    let script_bytes = match std::fs::read(&installed_script) {
        Ok(bytes) => bytes,
        Err(e) => {
            app.set_notice(if app.get_lang_en() {
                format!("Installed update script unreadable: {e}. Nothing changed.")
            } else {
                format!("Script de mise à jour installé illisible : {e}. Rien modifié.")
            }.into());
            return;
        }
    };
    let mut script = std::path::PathBuf::new();
    let mut created = false;
    for attempt in 0..16u64 {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        script = std::env::temp_dir().join(format!(
            "pandia-update-relay-{}-{}-{}.ps1",
            std::process::id(),
            stamp,
            attempt
        ));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&script)
        {
            Ok(mut file) => {
                use std::io::Write;
                if file.write_all(&script_bytes).is_ok() {
                    created = true;
                    break;
                }
            }
            Err(_) => continue,
        }
    }
    if !created {
        app.set_notice(video_notice(
            "Copie temporaire du script de mise à jour impossible. Rien modifié.",
            "Could not make a temporary copy of the update script. Nothing changed.",
            app.get_lang_en()).into());
        return;
    }
    let command = match &expected_hashes {
        Some(_) => format!(
            "{}\n{}",
            pandia_neuf::update_network::RELAY_VERIFY_SCRIPT,
            ut::HELPER_SCRIPT
        ),
        None => ut::HELPER_SCRIPT.to_string(),
    };
    let spawned = std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &command,
        ])
        .env("PANDIA_UPDATE_PID", std::process::id().to_string())
        .env("PANDIA_UPDATE_EXE", exe)
        .env("PANDIA_UPDATE_SCRIPT", &script)
        .env("PANDIA_UPDATE_PACKAGE", package)
        .env("PANDIA_UPDATE_INSTALL_DIR",
            exe.parent().unwrap_or(package))
        // Langue de l'interface pour les messages du
        // relais : 'en' = anglais, sinon français.
        .env(
            "PANDIA_UPDATE_LANG",
            if app.get_lang_en() { "en" } else { "fr" },
        )
        .env(
            "PANDIA_UPDATE_EXPECTED_SHA256",
            expected_hashes.as_deref().unwrap_or_default(),
        )
        .spawn();
    match spawned {
        Ok(_) => {
            // Le relais attend cette fermeture (borne 120 s).
            request_quit("relais mise a jour");
        }
        Err(e) => {
            let _ = std::fs::remove_file(&script);
            app.set_notice(if app.get_lang_en() {
                format!("Could not start the update relay: {e}. Nothing changed.")
            } else {
                format!("Relais de mise à jour impossible à lancer : {e}. Rien modifié.")
            }.into());
        }
    }
}

/// Canal réseau façon Sparkle : manifeste signé vérifié
/// avant téléchargement, bandeau existant réutilisé,
/// progression panda bleu, installation par le relais
/// éprouvé. Désactivé tant qu'aucune adresse HTTPS et
/// aucune clé publique ne sont configurées : le dossier
/// local reste alors la seule voie, sans doublon.
static NETWORK_PENDING: Mutex<
    Option<(
        pandia_neuf::update_network::NetworkConfig,
        pandia_neuf::update_network::Manifest,
    )>,
> = Mutex::new(None);
static NETWORK_BUSY: pandia_neuf::update_network::BusyFlag =
    pandia_neuf::update_network::BusyFlag::new();
static NETWORK_CANCEL: AtomicBool = AtomicBool::new(false);
/// Génération du manifeste en attente : incrémentée à
/// chaque invalidation (Plus tard, Ignorer, réglage de
/// mise à jour changé). Un résultat de vérification
/// lancé avant l'invalidation est jeté à l'arrivée,
/// jamais réaffiché après coup.
static NETWORK_GENERATION: AtomicU64 = AtomicU64::new(0);

/// Jette le manifeste réseau en attente et masque le
/// bandeau : après Plus tard/Ignorer/réglage changé, il
/// ne doit plus pouvoir être installé depuis un état
/// périmé. Une nouvelle vérification le reproposera si
/// toujours valable.
fn clear_network_pending(app: Option<&App>) {
    *lock_tolerant(&NETWORK_PENDING) = None;
    NETWORK_GENERATION.fetch_add(1, Ordering::AcqRel);
    if let Some(app) = app {
        app.set_update_banner_version("".into());
    }
}

/// Vrai pour les réglages qui invalident un manifeste
/// en attente dès qu'ils changent.
fn is_update_setting(field_id: &str) -> bool {
    matches!(
        field_id,
        "general.update_manifest_url"
            | "general.update_channel"
            | "general.update_public_key"
            | "general.ignored_update_version"
            | "general.check_updates"
    )
}

/// Configuration réseau fraîche relue depuis le disque :
/// au moment d'installer, les réglages en mémoire
/// peuvent avoir changé pendant le téléchargement.
fn fresh_network_config_from_disk(
) -> (pandia_neuf::update_network::NetworkConfig, String) {
    let mut prefs = Preferences::new();
    if let Ok(text) =
        std::fs::read_to_string(Settings::data_dir().join("preferences.txt"))
    {
        prefs.deserialize(&text);
    }
    (
        network_config(
            &pref_text(&prefs, "general.update_manifest_url"),
            pref_choice(&prefs, "general.update_channel"),
            &pref_text(&prefs, "general.update_public_key"),
        ),
        pref_text(&prefs, "general.ignored_update_version"),
    )
}

/// Trace de la dernière vérification réseau lancée :
/// borne la vérification automatique de démarrage à
/// une par intervalle, sans donnée personnelle.
fn last_network_check() -> Option<u64> {
    std::fs::read_to_string(
        Settings::data_dir().join("update-last-check.txt"),
    )
    .ok()
    .and_then(|text| text.trim().parse().ok())
}

fn record_network_check() {
    let _ = std::fs::write(
        Settings::data_dir().join("update-last-check.txt"),
        pandia_neuf::update_network::now_unix().to_string(),
    );
}

/// Trace locale des verdicts réseau non affichés
/// (vérification automatique au démarrage) : journal de
/// l'application, borné, sans donnée personnelle ni URL
/// complète — distinguer « désactivé » de « en panne »
/// sans bruit à l'écran façon Sparkle.
fn update_log(message: &str) {
    use std::io::Write;
    let path = Settings::data_dir().join("pandia-neuf.log");
    if std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0) > 1024 * 1024 {
        return;
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(
            file,
            "[{}] mise à jour réseau : {message}",
            pandia_neuf::update_network::now_unix()
        );
    }
}

fn network_config(
    manifest_url: &str,
    channel_index: usize,
    public_key: &str,
) -> pandia_neuf::update_network::NetworkConfig {
    pandia_neuf::update_network::NetworkConfig::resolve(
        manifest_url,
        if channel_index == 1 {
            pandia_neuf::install::UpdateChannel::Beta
        } else {
            pandia_neuf::install::UpdateChannel::Stable
        },
        public_key,
    )
}

/// Vrai si le canal réseau est le chemin à suivre (configuré
/// ou configuré de travers, à dire honnêtement en manuel) ;
/// faux si rien n'est configuré, le local prend le relais.
fn network_configured(
    config: &pandia_neuf::update_network::NetworkConfig,
) -> bool {
    !matches!(config.validate(), Ok(false))
}

fn installed_current_version(
    app: &App,
    // Faux au démarrage automatique : une copie non
    // installée (développement, portable) ne doit pas
    // afficher d'avertissement à chaque lancement, le
    // verdict part seulement au journal. Vrai en manuel
    // et à l'installation, où l'utilisateur agit.
    notify: bool,
) -> Option<(
    std::path::PathBuf,
    pandia_neuf::install::Version,
)> {
    let exe = std::env::current_exe().ok()?;
    let local_app_data = std::env::var("LOCALAPPDATA").unwrap_or_default();
    if current_install_dir(&local_app_data).is_none() {
        if notify {
            app.set_notice(video_notice(
                "Mise à jour seulement depuis le Pandia installé (cette copie n'est pas l'installée). Rien modifié.",
                "Updates only from the installed Pandia (this copy is not the installed one). Nothing changed.",
                app.get_lang_en()).into());
        } else {
            update_log("copie non installée : vérification de démarrage ignorée");
        }
        return None;
    }
    let current =
        pandia_neuf::install::Version::parse(pandia_neuf::version::current())?;
    Some((exe, current))
}

/// Vérification manuelle des mises à jour, entrée de
/// menu façon Nami : canal réseau signé s'il est
/// configuré (chaque verdict dit, jamais borné par
/// l'intervalle de démarrage), sinon dossier de paquets
/// local choisi ou surveillé. Le réglage de vérification
/// automatique ne bloque pas le geste manuel explicite.
/// Aucun téléchargement ni installation sans les
/// confirmations existantes.
fn check_updates_manually(
    app: &App,
    prefs: &std::rc::Rc<std::cell::RefCell<Preferences>>,
) {
    let (manifest_url, channel, public_key, ignored, folder) = {
        let pr = prefs.borrow();
        (
            pref_text(&pr, "general.update_manifest_url"),
            pref_choice(&pr, "general.update_channel"),
            pref_text(&pr, "general.update_public_key"),
            pref_text(&pr, "general.ignored_update_version"),
            pref_text(&pr, "general.update_folder"),
        )
    };
    let network = network_config(&manifest_url, channel, &public_key);
    if network_configured(&network) {
        check_network_update(app, network, ignored, true);
    } else {
        check_local_update(app, &folder);
    }
}

/// Vérification réseau hors thread interface, une seule
/// tentative : au démarrage les échecs sont silencieux
/// (façon Sparkle, pas de bruit hors ligne) et bornés à
/// une par intervalle, en manuel chaque verdict est dit
/// et toujours immédiat. Disponible = bandeau existant,
/// jamais de téléchargement sans confirmation. Le garde
/// d'occupation tombe avec le résultat, panique comprise.
fn check_network_update(
    app: &App,
    config: pandia_neuf::update_network::NetworkConfig,
    ignored_update: String,
    manual: bool,
) {
    if let Err(reason) =
        config.validate_lang(app.get_lang_en()) {
        if manual {
            app.set_notice(reason.into());
        } else {
            update_log(&reason);
        }
        return;
    }
    let Some((_, current)) = installed_current_version(app, manual) else {
        return;
    };
    if !manual
        && !pandia_neuf::update_network::startup_check_due(
            last_network_check(),
            pandia_neuf::update_network::now_unix(),
        )
    {
        update_log("vérification de démarrage déjà faite récemment : ignorée");
        return;
    }
    let Some(busy) = NETWORK_BUSY.try_acquire() else {
        if manual {
            app.set_notice(video_notice(
                "Vérification de mise à jour déjà en cours.",
                "Update check already in progress.",
                app.get_lang_en()).into());
        }
        return;
    };
    record_network_check();
    if manual {
        app.set_notice(video_notice(
            "Vérification des mises à jour…",
            "Checking for updates…",
            app.get_lang_en()).into());
    }
    let generation = NETWORK_GENERATION.load(Ordering::Acquire);
    let lang_en = app.get_lang_en();
    let weak = app.as_weak();
    std::thread::spawn(move || {
        let result = std::panic::catch_unwind(
            std::panic::AssertUnwindSafe(|| {
                let transport =
                    pandia_neuf::update_network::UreqTransport::new();
                let cancel = AtomicBool::new(false);
                pandia_neuf::update_network::check_lang(
                    &config,
                    &current,
                    pandia_neuf::update_network::now_unix(),
                    &transport,
                    &cancel,
                    lang_en,
                )
            }),
        )
        .unwrap_or_else(|_| {
            Err(video_notice(
                "Vérification de mise à jour interrompue par une erreur interne : rien téléchargé.",
                "Update check interrupted by an internal error: nothing downloaded.",
                lang_en).to_string())
        });
        let _ = slint::invoke_from_event_loop(move || {
            // Le garde tombe à la fin de cette fermeture,
            // ou avec elle si elle n'est jamais exécutée.
            let _busy = busy;
            if NETWORK_GENERATION.load(Ordering::Acquire) != generation {
                update_log(
                    "résultat de vérification périmé (réglage ou bandeau changé) : jeté",
                );
                return;
            }
            let Some(app) = weak.upgrade() else { return };
            use pandia_neuf::update_network::CheckOutcome;
            match result {
                Ok(CheckOutcome::Available(manifest)) => {
                    let version = manifest.version.clone();
                    let notes = if manifest.notes.is_empty() {
                        video_notice(
                            "Notes signées : aucune note fournie.",
                            "Signed notes: no notes provided.",
                            app.get_lang_en()).to_string()
                    } else {
                        let joined = manifest
                            .notes
                            .iter()
                            .take(2)
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(" · ");
                        if app.get_lang_en() {
                            format!("Signed notes: {joined}")
                        } else {
                            format!("Notes signées : {joined}")
                        }
                    };
                    *lock_tolerant(&NETWORK_PENDING) =
                        Some((config, *manifest));
                    if manual
                        || pandia_neuf::update_trigger::should_offer_update(
                            &version,
                            &ignored_update,
                        )
                    {
                        app.set_update_banner_notes(notes.into());
                        app.set_update_banner_version(
                            version.to_string().into(),
                        );
                    }
                    if manual {
                        app.set_notice(if app.get_lang_en() {
                            format!(
                                "Pandia {version} available: use Install in the banner to download the signed package.")
                        } else {
                            format!(
                                "Pandia {version} disponible : Installer dans le bandeau pour télécharger le paquet signé.")
                        }.into());
                    }
                }
                Ok(CheckOutcome::UpToDate) => {
                    // Plus rien de plus récent : un ancien
                    // manifeste en attente est périmé.
                    clear_network_pending(Some(&app));
                    if manual {
                        app.set_notice(video_notice(
                            "Pandia est à jour sur ce canal.",
                            "Pandia is up to date on this channel.",
                            app.get_lang_en()).into());
                    }
                }
                Ok(CheckOutcome::Refused(reason)) => {
                    clear_network_pending(Some(&app));
                    if manual {
                        app.set_notice(reason.into());
                    } else {
                        update_log(&reason);
                    }
                }
                Err(reason) => {
                    if manual {
                        app.set_notice(reason.into());
                    } else {
                        update_log(&reason);
                    }
                }
            }
        });
    });
}

/// Installer depuis le bandeau, canal réseau : confirmation
/// éclairée (version, notes signées, taille), téléchargement
/// reprenable avec progression panda bleu et annulation,
/// re-vérification complète, seconde confirmation avant
/// fermeture, puis relais éprouvé (sauvegarde, rollback,
/// relance). Annuler ou refuser ne modifie rien.
fn install_network_update(app: &App) {
    let pending = lock_tolerant(&NETWORK_PENDING).clone();
    let Some((_config, manifest)) = pending else {
        app.set_notice(video_notice(
            "Aucune mise à jour réseau vérifiée en attente : relance la vérification.",
            "No verified network update pending: run the check again.",
            app.get_lang_en()).into());
        return;
    };
    let Some((exe, current)) = installed_current_version(app, true) else {
        return;
    };
    // Re-jugement complet avant confirmation, sur la
    // configuration fraîche relue du disque : expiration,
    // version, canal, adresse/clé changées, version
    // ignorée entre-temps. Périmé = jeté et dit.
    let (fresh_config, ignored) = fresh_network_config_from_disk();
    if ignored.trim() == manifest.version.to_string() {
        clear_network_pending(Some(app));
        app.set_notice(video_notice(
            "Cette version est ignorée dans les réglages : rien téléchargé.",
            "This version is ignored in settings: nothing downloaded.",
            app.get_lang_en()).into());
        return;
    }
    if let Err(reason) = pandia_neuf::update_network::revalidate_pending_lang(
        &fresh_config,
        &manifest,
        &current,
        pandia_neuf::update_network::now_unix(),
        app.get_lang_en(),
    ) {
        clear_network_pending(Some(app));
        app.set_notice(reason.into());
        return;
    }
    let config = fresh_config;
    let Some(busy) = NETWORK_BUSY.try_acquire() else {
        app.set_notice(video_notice(
            "Mise à jour déjà en cours.",
            "Update already in progress.",
            app.get_lang_en()).into());
        return;
    };
    let notes_block = if manifest.notes.is_empty() {
        video_notice(
            "Aucune note fournie.\n\n",
            "No notes provided.\n\n",
            app.get_lang_en()).to_string()
    } else {
        let joined = manifest
            .notes
            .iter()
            .map(|note| format!("- {note}"))
            .collect::<Vec<_>>()
            .join("\n");
        if app.get_lang_en() {
            format!(
                "Release notes (signed manifest):\n{joined}\n\n")
        } else {
            format!(
                "Notes de version (manifeste signé) :\n{joined}\n\n")
        }
    };
    let host = manifest.host_display_lang(app.get_lang_en());
    let confirmed = rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Info)
        .set_title(video_notice(
            "Mise à jour de Pandia", "Pandia update",
            app.get_lang_en()))
        .set_description(if app.get_lang_en() {
            format!(
                "Pandia {} is available (current: {current}, {} channel).\n\n\
                 {notes_block}\
                 Download of about {} MB from {host} \
                 (files may be redirected over HTTPS to a \
                 CDN delivery host), manifest signature \
                 already verified, each file rechecked by \
                 SHA-256 fingerprint. Nothing will be installed without a second \
                 confirmation once the package is ready.\n\nDownload?",
                manifest.version,
                match manifest.channel {
                    pandia_neuf::install::UpdateChannel::Stable => "stable",
                    pandia_neuf::install::UpdateChannel::Beta => "beta",
                },
                manifest.total_size() / (1024 * 1024))
        } else {
            format!(
                "Pandia {} est disponible (actuel : {current}, canal {}).\n\n\
                 {notes_block}\
                 Téléchargement d'environ {} Mo depuis {host} \
                 (les fichiers peuvent être redirigés en HTTPS vers un \
                 hébergeur de diffusion CDN), signature du manifeste \
                 déjà vérifiée, chaque fichier revérifié par empreinte \
                 SHA-256. Rien ne sera installé sans une seconde \
                 confirmation une fois le paquet prêt.\n\nTélécharger ?",
                manifest.version,
                match manifest.channel {
                    pandia_neuf::install::UpdateChannel::Stable => "stable",
                    pandia_neuf::install::UpdateChannel::Beta => "bêta",
                },
                manifest.total_size() / (1024 * 1024))
        })
        .set_buttons(rfd::MessageButtons::YesNo)
        .show();
    if confirmed != rfd::MessageDialogResult::Yes {
        drop(busy);
        app.set_notice(video_notice(
            "Mise à jour annulée : rien téléchargé ni modifié.",
            "Update cancelled: nothing downloaded or changed.",
            app.get_lang_en()).into());
        return;
    }
    NETWORK_CANCEL.store(false, Ordering::Release);
    let staging_parent = Settings::data_dir().join("update-download");
    // Ménage des stagings des anciennes versions avant
    // de télécharger : le disque ne s'empile pas.
    pandia_neuf::update_network::clean_old_staging(
        &staging_parent,
        &manifest.version,
    );
    let staging = staging_parent.join(manifest.version.to_string());
    app.set_update_progress_label(
        if app.get_lang_en() {
            format!(
                "Downloading Pandia {}… (Esc to cancel)",
                manifest.version)
        } else {
            format!(
                "Téléchargement de Pandia {}… (Échap pour annuler)",
                manifest.version)
        }
        .into(),
    );
    app.set_update_progress_percent(0.0);
    let lang_en = app.get_lang_en();
    let weak = app.as_weak();
    std::thread::spawn(move || {
        let weak_progress = weak.clone();
        let mut displayed = 0.0f32;
        let mut last = Instant::now();
        let mut last_sent = Instant::now()
            - std::time::Duration::from_millis(200);
        let result = std::panic::catch_unwind(
            std::panic::AssertUnwindSafe(|| {
                let transport =
                    pandia_neuf::update_network::UreqTransport::new();
                pandia_neuf::update_network::download_lang(
                    &config,
                    &manifest,
                    &current,
                    pandia_neuf::update_network::now_unix(),
                    &staging,
                    &transport,
                    &NETWORK_CANCEL,
                    &mut |done, total| {
                        let target = if total == 0 {
                            100.0
                        } else {
                            done as f32 * 100.0 / total as f32
                        };
                        let dt = last.elapsed().as_millis() as u64;
                        last = Instant::now();
                        displayed = pandia_neuf::install::smooth_percent(
                            displayed, target, dt.max(16),
                        );
                        if target >= 100.0 {
                            displayed = 100.0;
                        }
                        if last_sent.elapsed()
                            >= std::time::Duration::from_millis(100)
                            || target >= 100.0
                        {
                            last_sent = Instant::now();
                            let weak = weak_progress.clone();
                            let percent = displayed;
                            let _ = slint::invoke_from_event_loop(move || {
                                if let Some(app) = weak.upgrade() {
                                    app.set_update_progress_percent(percent);
                                }
                            });
                        }
                    },
                    lang_en,
                )
            }),
        )
        .unwrap_or_else(|_| {
            Err(video_notice(
                "Téléchargement interrompu par une erreur interne : rien installé, la reprise repartira des morceaux déjà reçus.",
                "Download interrupted by an internal error: nothing installed, resuming will reuse the parts already received.",
                lang_en).to_string())
        });
        let _ = slint::invoke_from_event_loop(move || {
            // Le garde tombe à la fin de cette fermeture,
            // ou avec elle si elle n'est jamais exécutée.
            let _busy = busy;
            let Some(app) = weak.upgrade() else { return };
            app.set_update_progress_percent(-1.0);
            match result {
                Ok(package) => {
                    if let Err(reason) =
                        pandia_neuf::update_network::verify_staging_lang(
                            &manifest, &package, app.get_lang_en(),
                        )
                    {
                        app.set_notice(reason.into());
                        return;
                    }
                    let confirmed = rfd::MessageDialog::new()
                        .set_level(rfd::MessageLevel::Info)
                        .set_title(video_notice(
                            "Mise à jour de Pandia", "Pandia update",
                            app.get_lang_en()))
                        .set_description(if app.get_lang_en() {
                            format!(
                                "Package {} downloaded from {} and verified \
                                 (manifest signature and fingerprint of \
                                 each file).\n\n\
                                 Pandia will close, apply the update \
                                 with a backup and automatic rollback \
                                 if it fails, then reopen.\n\nContinue?",
                                manifest.version,
                                manifest.host_display_lang(app.get_lang_en()))
                        } else {
                            format!(
                                "Paquet {} téléchargé depuis {} et vérifié \
                                 (signature du manifeste et empreinte de \
                                 chaque fichier).\n\n\
                                 Pandia va se fermer, appliquer la mise à jour \
                                 avec sauvegarde et retour arrière automatique \
                                 en cas d'échec, puis se rouvrir.\n\nContinuer ?",
                                manifest.version,
                                manifest.host_display_lang(app.get_lang_en()))
                        })
                        .set_buttons(rfd::MessageButtons::YesNo)
                        .show();
                    if confirmed != rfd::MessageDialogResult::Yes {
                        app.set_notice(video_notice(
                            "Paquet prêt et conservé : Installer dans le bandeau reprendra sans retélécharger. Rien modifié.",
                            "Package ready and kept: Install in the banner will resume without downloading again. Nothing changed.",
                            app.get_lang_en()).into());
                        return;
                    }
                    // Re-jugements au dernier moment :
                    // configuration fraîche (réglages
                    // changés pendant le téléchargement ou
                    // la confirmation), expiration, version,
                    // puis staging intact. Rien n'a pu
                    // changer sans être vu.
                    let (fresh_config, ignored) =
                        fresh_network_config_from_disk();
                    let current_now =
                        pandia_neuf::install::Version::parse(
                            pandia_neuf::version::current(),
                        );
                    let rejudged = match current_now {
                        Some(current_now)
                            if ignored.trim()
                                != manifest.version.to_string() =>
                        {
                            pandia_neuf::update_network::revalidate_pending_lang(
                                &fresh_config,
                                &manifest,
                                &current_now,
                                pandia_neuf::update_network::now_unix(),
                                app.get_lang_en(),
                            )
                        }
                        _ => Err(video_notice(
                            "Mise à jour réseau en attente refusée (version ignorée ou actuelle illisible) : rien installé.",
                            "Pending network update refused (ignored version or current version unreadable): nothing installed.",
                            app.get_lang_en()).to_string()),
                    };
                    if let Err(reason) = rejudged {
                        clear_network_pending(Some(&app));
                        app.set_notice(reason.into());
                        return;
                    }
                    if let Err(reason) =
                        pandia_neuf::update_network::verify_staging_lang(
                            &manifest, &package, app.get_lang_en(),
                        )
                    {
                        app.set_notice(reason.into());
                        return;
                    }
                    // Empreintes signées transmises au
                    // relais : revérifiées après fermeture
                    // de Pandia, avant update.ps1.
                    let expected =
                        pandia_neuf::update_network::expected_hashes_env(
                            &manifest,
                        );
                    clear_network_pending(Some(&app));
                    launch_update_relay(&app, &exe, &package, Some(expected));
                }
                Err(reason) => {
                    update_log(&reason);
                    app.set_notice(reason.into());
                }
            }
        });
    });
}

/// Premier plan permanent de la fenêtre Slint (pas celui de mpv,
/// dont la vidéo est composée dans cette fenêtre).
fn set_always_on_top(app: &App, on: bool) {
    use slint::winit_030::{winit, WinitWindowAccessor};
    app.window().with_winit_window(|w| {
        w.set_window_level(if on {
            winit::window::WindowLevel::AlwaysOnTop
        } else {
            winit::window::WindowLevel::Normal
        });
    });
}

/// Bascule du premier plan permanent choisi par
/// l’utilisateur, partagée par le menu Vidéo et
/// l’épingle de la barre de titre fine (cahier §1) :
/// une seule logique, aucun doublon. Musique/mini
/// flottent déjà toujours : le réglage utilisateur ne
/// change pas sous la présentation, il reprendra à la
/// sortie, et l’épingle reste bleue.
fn toggle_user_always_on_top(
    app: &App,
    always_on_top: &std::cell::Cell<bool>,
    forced: bool,
) {
    if forced {
        app.set_notice(if app.get_lang_en() {
            "Always on top in music/mini mode".into()
        } else {
            "Premier plan permanent en mode musique/mini".into()
        });
        return;
    }
    let on = !always_on_top.get();
    always_on_top.set(on);
    app.set_pin_on_top(on);
    set_always_on_top(app, on);
    app.set_notice(match (on, app.get_lang_en()) {
        (true, true) => "Window always on top".into(),
        (true, false) => "Fenêtre au premier plan".into(),
        (false, true) => "Always on top off".into(),
        (false, false) => "Premier plan permanent coupé".into(),
    });
}

/// Ramène la fenêtre au premier plan et lui donne le focus.
fn focus_window(app: &App) {
    use slint::winit_030::WinitWindowAccessor;
    app.window().set_minimized(false);
    app.window().with_winit_window(|w| w.focus_window());
}

/// Taille logique courante de la fenêtre (pixels Slint,
/// DPI déjà appliqué par Slint).
fn logical_window_size(app: &App) -> pandia_neuf::aspect_lock::WindowSize {
    let size = app.window().size();
    let scale = app.window().scale_factor().max(0.1);
    pandia_neuf::aspect_lock::WindowSize::new(
        size.width as f32 / scale,
        size.height as f32 / scale,
    )
}

/// Bornes du verrou d'aspect : planchers du modèle pur,
/// plafond à l'écran courant (marges pour bordures, barre
/// de titre et barre des tâches), repli large si l'écran
/// est inconnu — le système borne alors, et le modèle
/// n'insiste pas (voir aspect_lock.rs).
fn window_bounds(app: &App) -> pandia_neuf::aspect_lock::SizeBounds {
    use slint::winit_030::WinitWindowAccessor;
    let mut bounds = pandia_neuf::aspect_lock::SizeBounds::default();
    let scale = app.window().scale_factor().max(0.1);
    if let Some(Some(monitor)) = app
        .window()
        .with_winit_window(|w| w.current_monitor())
    {
        let size = monitor.size();
        if size.width > 0 && size.height > 0 {
            bounds.max_w = (size.width as f32 / scale * 0.99).max(bounds.min_w);
            bounds.max_h = (size.height as f32 / scale * 0.94).max(bounds.min_h);
        }
    }
    bounds
}

/// Suspension du verrou d'aspect dans le contexte courant.
/// Le panneau latéral est un recouvrement qui ne change
/// pas la géométrie vidéo : il ne suspend pas.
fn aspect_suspension(
    app: &App,
    has_media: bool,
    music: bool,
) -> pandia_neuf::aspect_lock::Suspension {
    pandia_neuf::aspect_lock::Suspension {
        fullscreen: app.window().is_fullscreen(),
        maximized: app.window().is_maximized(),
        mini_or_pip: app.get_mini_mode(),
        minimized: app.window().is_minimized(),
        no_video: !has_media || music,
    }
}

/// Taille d'affichage réelle du film (`dwidth`/`dheight`
/// libmpv) ; `None` si libmpv absent ou taille pas encore
/// connue. Lecture ponctuelle à l'activation et au
/// chargement d'un fichier, jamais en polling. Le ratio
/// en est déduit par `aspect_lock::ratio_from_display`.
fn display_dims(
    player: &Rc<RefCell<Option<Mpv>>>,
) -> Option<(i64, i64)> {
    let player = player.borrow();
    let m = player.as_ref()?;
    match (m.get_i64("dwidth"), m.get_i64("dheight")) {
        (Some(w), Some(h)) if w > 0 && h > 0 => Some((w, h)),
        _ => None,
    }
}

/// Bascule du verrou d'aspect, chemin unique du menu
/// Vidéo et du panneau Layout IINA (cahier §5) : même
/// revérification au clic, mêmes notices, aucune
/// logique dupliquée. `known_video_extra` = piste vidéo
/// connue du contexte de menu quand libmpv ne donne pas
/// encore la taille d'affichage (repli ratio fenêtre).
fn toggle_aspect_lock(
    app: &App,
    player: &Rc<RefCell<Option<Mpv>>>,
    lock_cell: &Rc<std::cell::Cell<pandia_neuf::aspect_lock::AspectLock>>,
    has_media: bool,
    known_video_extra: bool,
) {
    let mut lock = lock_cell.get();
    if lock.is_enabled() {
        // Retour libre immédiat, aucune taille imposée.
        lock.deactivate();
        lock_cell.set(lock);
        app.set_notice(video_aspect_lock_notice(
            0, app.get_lang_en()).into());
        return;
    }
    // Revérifié au clic (menu/panneau peut être périmé) :
    // vidéo en cours seulement, pas sans média, pas audio
    // seul/musique.
    let current = logical_window_size(app);
    let dims = display_dims(player);
    let known_video = dims.is_some() || known_video_extra;
    let ratio = if has_media && !app.get_audio_only()
        && known_video {
        pandia_neuf::aspect_lock::ratio_from_display(
            dims.map(|d| d.0),
            dims.map(|d| d.1),
            current,
        )
    } else {
        None
    };
    match ratio {
        Some(ratio) => {
            let suspended = aspect_suspension(
                app, has_media, app.get_audio_only())
                .is_suspended();
            let snap = lock.activate(
                ratio, current,
                window_bounds(app), suspended);
            lock_cell.set(lock);
            if let Some(snap) = snap {
                apply_window_size(app, lock_cell, snap);
            }
            app.set_notice(video_aspect_lock_notice(
                1, app.get_lang_en()).into());
        }
        None => app.set_notice(video_aspect_lock_notice(
            2, app.get_lang_en()).into()),
    }
}

/// Écrit la chaîne audio `af` entière (égaliseur +
/// normalisation gérés) : commande `af set` / `af clr ""`,
/// jamais la propriété — la commande vérifie la
/// recréation de la chaîne audio et annule si le filtre
/// échoue, au lieu de laisser un son cassé en silence.
fn set_af_chain(player: &Rc<RefCell<Option<Mpv>>>, value: &str) -> bool {
    match player.borrow().as_ref() {
        Some(m) if value.trim().is_empty() => m.command(&["af", "clr", ""]) >= 0,
        Some(m) => m.command(&["af", "set", value]) >= 0,
        None => false,
    }
}

/// Applique de nouveaux gains d'égaliseur : persistés
/// d'abord (preferences.txt), puis chaîne gérée
/// égaliseur + normalisation réécrite en une fois, sans
/// toucher à la lecture. Média en cours : commande
/// `af set`/`clr` vérifiée par mpv (échec = ancienne
/// chaîne gardée par mpv, notice honnête, gains quand
/// même enregistrés pour le prochain lancement). Sans
/// média : propriété `af` posée pour le prochain fichier.
/// Sans libmpv : persistance seule, dite en notice si un
/// message de succès était prévu. Remplace toute chaîne
/// audio en cours, comme l'ancien interrupteur et la
/// normalisation.
fn apply_equalizer_gains(
    app: &App,
    prefs: &Rc<RefCell<Preferences>>,
    player: &Rc<RefCell<Option<Mpv>>>,
    has_media: bool,
    gains: [f64; 10],
    notice: Option<String>,
    persist: bool,
) {
    let gains = pandia_neuf::equalizer::sanitize_gains(gains);
    let chain = {
        let mut pr = prefs.borrow_mut();
        pr.equalizer_gains = gains;
        pandia_neuf::equalizer::managed_audio_chain(
            pref_bool(&pr, "audio.normalize", false),
            gains,
        )
    };
    // Pendant le glisser d'une bande, la chaîne suit en
    // direct mais le disque n'est écrit qu'au
    // relâchement (`persist`), pas à chaque décibel.
    if persist {
        save_prefs(prefs);
    }
    let has_player = player.borrow().is_some();
    let applied = if has_media && has_player {
        set_af_chain(player, &chain)
    } else {
        match player.borrow().as_ref() {
            Some(m) => m.set_string("af", &chain) >= 0,
            None => false,
        }
    };
    if applied {
        if let Some(notice) = notice {
            app.set_notice(notice.into());
        }
    } else if has_player {
        app.set_notice(if app.get_lang_en() {
            "Equalizer saved, but not applied to the current sound"
        } else {
            "Égaliseur enregistré, mais non appliqué au son en cours"
        }.into());
    } else if notice.is_some() {
        app.set_notice(if app.get_lang_en() {
            "Equalizer saved for the next launch"
        } else {
            "Égaliseur enregistré pour le prochain lancement"
        }.into());
    }
}

/// Décode une action égaliseur du panneau rapide Audio
/// (indices des lignes : 2 préréglage, 3 bloc vertical,
/// 4 réinitialiser, 5 enregistrer un profil utilisateur,
/// 6 supprimer le profil courant ; `delta` = sens du pas, clic de
/// ligne = +1). Les bandes passent par les rappels
/// 3+bande de `apply_quick_slider`, jamais par le clic
/// de la ligne bloc. `None` hors égaliseur.
fn equalizer_panel_action(
    prefs: &Rc<RefCell<Preferences>>,
    idx: usize,
    delta: i32,
    lang_en: bool,
) -> Option<([f64; 10], Option<String>)> {
    use pandia_neuf::equalizer as eq;
    let mut gains = eq::sanitize_gains(prefs.borrow().equalizer_gains);
    match idx {
        2 => {
            let user = prefs.borrow().equalizer_user_presets.clone();
            gains = eq::cycle_preset_with_user(gains, &user, delta);
            let notice = format!(
                "{} : {}",
                if lang_en { "Equalizer" } else { "Égaliseur" },
                eq::preset_label_with_user_lang(gains, &user, lang_en)
            );
            Some((gains, Some(notice)))
        }
        4 => Some((
            [0.0; 10],
            Some(if lang_en {
                "Equalizer reset to flat".into()
            } else {
                "Égaliseur réinitialisé à plat".into()
            }),
        )),
        // Enregistrer le réglage courant comme profil
        // utilisateur : gains inchangés, la persistance
        // de l'appelant écrit aussi la liste des profils.
        5 => {
            let saved = {
                let mut pr = prefs.borrow_mut();
                let mut next = pr.equalizer_user_preset_next;
                let saved = eq::save_user_preset_counted(
                    &mut pr.equalizer_user_presets,
                    gains,
                    &mut next,
                );
                pr.equalizer_user_preset_next = next;
                saved
            };
            let notice = match saved {
                Some(name) => format!(
                    "{} : {}",
                    if lang_en {
                        "Equalizer profile saved"
                    } else {
                        "Profil égaliseur enregistré"
                    },
                    eq::user_preset_display_name(&name, lang_en)
                ),
                None => if lang_en {
                    "Equalizer profile already saved or limit reached"
                } else {
                    "Profil égaliseur déjà enregistré ou limite atteinte"
                }.to_string(),
            };
            Some((gains, Some(notice)))
        }
        // Supprimer le profil utilisateur courant : le
        // son entendu ne change pas, seul le nom sort
        // du parcours des préréglages.
        6 => {
            let deleted = eq::delete_user_preset(
                &mut prefs.borrow_mut().equalizer_user_presets,
                gains,
            );
            let notice = match deleted {
                Some(name) => format!(
                    "{} : {}",
                    if lang_en {
                        "Equalizer profile deleted"
                    } else {
                        "Profil égaliseur supprimé"
                    },
                    eq::user_preset_display_name(&name, lang_en)
                ),
                None => if lang_en {
                    "No user profile to delete"
                } else {
                    "Aucun profil utilisateur à supprimer"
                }.to_string(),
            };
            Some((gains, Some(notice)))
        }
        _ => None,
    }
}

/// Pose absolue d'une bande d'égaliseur depuis le
/// curseur glissant (indices 3..12, valeur déjà arrondie
/// au décibel par l'interface, rebornée ici). `None`
/// hors bandes. Aucune notice : la valeur se lit dans la
/// ligne et chez Narrator, pas en OSD à chaque décibel.
fn equalizer_panel_set(
    prefs: &Rc<RefCell<Preferences>>,
    idx: usize,
    value: f64,
) -> Option<[f64; 10]> {
    use pandia_neuf::equalizer as eq;
    if !(3..=12).contains(&idx) {
        return None;
    }
    let mut gains = eq::sanitize_gains(prefs.borrow().equalizer_gains);
    eq::set_band(&mut gains, idx - 3, value.round())?;
    Some(gains)
}

/// Applique la pose absolue d'un curseur du panneau
/// rapide (glisser, Narrator SetValue) ou son pas
/// Narrator converti en pose par l'appelant. Onglets :
/// 1 Vidéo indices 3..7 ajustements -100..100, 2 Audio
/// indice 0 délai -10..10 s au dixième et indices 3..12
/// bandes d'égaliseur -12..12 dB, 3 Sous-titres indice 0
/// taille 50..200 %, indice 1 délai au dixième et
/// indices 2 et 4 positions 0..100.
/// `final_value` faux pendant le glisser : application
/// directe à libmpv, ni sauvegarde disque ni notice ;
/// vrai au relâchement, à l'annulation Échap (valeur de
/// départ), au pas et à SetValue : sauvegarde et notice
/// une seule fois. Valeur aberrante ou indice hors
/// curseur : rien, jamais un réglage inventé. Renvoie
/// vrai si un curseur a été appliqué ; la republication
/// des lignes reste à l'appelant (jamais pendant le
/// glisser, les lignes ne bougent pas sous le pointeur).
#[allow(clippy::too_many_arguments)]
fn apply_quick_slider(
    app: &App,
    prefs: &Rc<RefCell<Preferences>>,
    quick: &Rc<RefCell<QuickSettings>>,
    player: &Rc<RefCell<Option<Mpv>>>,
    has_media: bool,
    tab: i32,
    idx: usize,
    value: f64,
    final_value: bool,
) -> bool {
    if !value.is_finite() {
        return false;
    }
    match tab {
        1 if (3..=7).contains(&idx) => {
            let value = value.round().clamp(
                pandia_neuf::panels::ADJUSTMENT_MIN as f64,
                pandia_neuf::panels::ADJUSTMENT_MAX as f64,
            ) as i32;
            let props = {
                let mut q = quick.borrow_mut();
                match idx {
                    3 => q.set_brightness(value),
                    4 => q.set_contrast(value),
                    5 => q.set_saturation(value),
                    6 => q.set_gamma(value),
                    _ => q.set_hue(value),
                };
                q.to_mpv_properties()
            };
            if let Some(m) = player.borrow().as_ref() {
                for (k, v) in props {
                    m.set_string(k, &v);
                }
            }
            true
        }
        2 if idx == 0 => {
            // Délai audio façon IINA : quantifié au
            // dixième ici aussi, jamais la fraction brute
            // d'un SetValue Narrator.
            let value = pandia_neuf::panels::slider_quantize(
                value,
                pandia_neuf::panels::DELAY_MIN_SECS,
                pandia_neuf::panels::DELAY_MAX_SECS,
                pandia_neuf::panels::DELAY_DRAG_STEP_SECS,
            );
            let props = {
                let mut q = quick.borrow_mut();
                q.set_audio_delay_secs(value);
                q.to_mpv_properties()
            };
            if let Some(m) = player.borrow().as_ref() {
                for (k, v) in props {
                    m.set_string(k, &v);
                }
            }
            true
        }
        2 => {
            let Some(gains) = equalizer_panel_set(prefs, idx, value)
            else {
                return false;
            };
            apply_equalizer_gains(
                app, prefs, player, has_media, gains, None,
                final_value,
            );
            true
        }
        3 if idx == 0 || idx == 1 => {
            // Taille en pour cent (50..200, facteur mpv à
            // l'application) et délai au dixième : même
            // quantification que le glisser.
            let props = {
                let mut q = quick.borrow_mut();
                if idx == 0 {
                    let percent =
                        pandia_neuf::panels::slider_quantize(
                            value,
                            pandia_neuf::panels::SUB_SCALE_MIN_PERCENT,
                            pandia_neuf::panels::SUB_SCALE_MAX_PERCENT,
                            1.0,
                        );
                    q.set_sub_scale(percent / 100.0);
                } else {
                    let value =
                        pandia_neuf::panels::slider_quantize(
                            value,
                            pandia_neuf::panels::DELAY_MIN_SECS,
                            pandia_neuf::panels::DELAY_MAX_SECS,
                            pandia_neuf::panels::DELAY_DRAG_STEP_SECS,
                        );
                    q.set_sub_delay_secs(value);
                }
                q.to_mpv_properties()
            };
            if let Some(m) = player.borrow().as_ref() {
                for (k, v) in props {
                    m.set_string(k, &v);
                }
            }
            true
        }
        3 if idx == 2 || idx == 4 => {
            let (pos, secondary) = {
                let mut q = quick.borrow_mut();
                if idx == 2 {
                    (q.set_sub_pos(value.round()), false)
                } else {
                    (q.set_secondary_sub_pos(value.round()), true)
                }
            };
            let props = quick.borrow().to_mpv_properties();
            if let Some(m) = player.borrow().as_ref() {
                for (k, v) in props {
                    m.set_string(k, &v);
                }
            }
            if final_value {
                let field = if secondary {
                    "subtitles.secondary_position"
                } else {
                    "subtitles.position"
                };
                if let Some(f) =
                    prefs.borrow_mut().field_mut(field)
                {
                    f.set_number(pos);
                }
                save_prefs(prefs);
                app.set_notice(if app.get_lang_en() {
                    if secondary {
                        format!(
                            "Secondary subtitle position: {} %",
                            pos as i32
                        )
                    } else {
                        format!(
                            "Subtitle position: {} %",
                            pos as i32
                        )
                    }
                } else if secondary {
                    format!(
                        "Position du sous-titre secondaire : {} %",
                        pos as i32
                    )
                } else {
                    format!(
                        "Position des sous-titres : {} %",
                        pos as i32
                    )
                }
                .into());
            }
            true
        }
        _ => false,
    }
}

/// Valeur courante d'un curseur du panneau rapide, pour
/// convertir un pas Narrator (-1/+1) en pose absolue au
/// pas du domaine (10 vidéo, 0,5 s délais, 1 dB,
/// 5 % taille/positions). `None` hors
/// curseur.
fn quick_slider_value(
    prefs: &Rc<RefCell<Preferences>>,
    quick: &Rc<RefCell<QuickSettings>>,
    tab: i32,
    idx: usize,
) -> Option<(f64, f64)> {
    let q = quick.borrow();
    match tab {
        1 => match idx {
            3 => Some((q.brightness() as f64, 10.0)),
            4 => Some((q.contrast() as f64, 10.0)),
            5 => Some((q.saturation() as f64, 10.0)),
            6 => Some((q.gamma() as f64, 10.0)),
            7 => Some((q.hue() as f64, 10.0)),
            _ => None,
        },
        2 if idx == 0 => Some((
            q.audio_delay_secs(),
            pandia_neuf::panels::DELAY_NARRATOR_STEP_SECS,
        )),
        2 if (3..=12).contains(&idx) => {
            let gains = pandia_neuf::equalizer::sanitize_gains(
                prefs.borrow().equalizer_gains,
            );
            Some((gains[idx - 3], 1.0))
        }
        3 => match idx {
            0 => Some((
                q.sub_scale() * 100.0,
                pandia_neuf::panels::SUB_SCALE_NARRATOR_STEP_PERCENT,
            )),
            1 => Some((
                q.sub_delay_secs(),
                pandia_neuf::panels::DELAY_NARRATOR_STEP_SECS,
            )),
            2 => Some((q.sub_pos(), pandia_neuf::panels::SUB_POS_STEP)),
            4 => Some((
                q.secondary_sub_pos(),
                pandia_neuf::panels::SUB_POS_STEP,
            )),
            _ => None,
        },
        _ => None,
    }
}

/// Collecte l'instantané de l'inspecteur fichier
/// (inspector.rs) : propriétés libmpv réelles du média en
/// cours, lues ponctuellement à l'ouverture puis une fois
/// par seconde panneau ouvert — jamais en polling fermé.
/// Chaque propriété illisible reste `None` (« — » ou ligne
/// omise côté composition), aucun chiffre inventé. Bornes
/// anti-gel identiques aux menus (512 pistes, 1 000
/// chapitres) ; le nettoyage des textes du fichier et les
/// plafonds d'affichage vivent dans inspector.rs.
fn collect_inspector(
    m: &Mpv,
    current_path: &str,
) -> pandia_neuf::inspector::InspectorSnapshot {
    use pandia_neuf::inspector::{InspectorSnapshot, InspectorTrack};
    let text = |name: &str| {
        m.get_string(name).filter(|v| !v.trim().is_empty())
    };
    let number = |name: &str| {
        text(name).and_then(|v| v.trim().parse::<f64>().ok())
    };
    let path = text("path").or_else(|| {
        if current_path.trim().is_empty() {
            None
        } else {
            Some(current_path.to_string())
        }
    });
    let file_name = text("filename").or_else(|| {
        path.as_deref().and_then(|p| {
            std::path::Path::new(p)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
        })
    });
    // Dimensions source : paramètres décodés d'abord,
    // affichées à part.
    let (video_width, video_height) =
        match (m.get_i64("video-params/w"), m.get_i64("video-params/h")) {
            (Some(w), Some(h)) => (Some(w), Some(h)),
            _ => (m.get_i64("width"), m.get_i64("height")),
        };
    let n = m.get_i64("track-list/count").unwrap_or(0).clamp(0, 512);
    let mut tracks = Vec::new();
    for i in 0..n {
        let kind = text(&format!("track-list/{i}/type")).unwrap_or_default();
        if !matches!(kind.as_str(), "video" | "audio" | "sub") {
            continue;
        }
        let yes = |name: &str| {
            m.get_string(&format!("track-list/{i}/{name}")).as_deref()
                == Some("yes")
        };
        tracks.push(InspectorTrack {
            kind,
            id: m.get_i64(&format!("track-list/{i}/id")).unwrap_or(0),
            lang: text(&format!("track-list/{i}/lang")),
            title: text(&format!("track-list/{i}/title"))
                .or_else(|| text(&format!("track-list/{i}/external-filename"))
                    .and_then(|f| pandia_neuf::menus::file_menu_label(&f))),
            codec: text(&format!("track-list/{i}/codec")),
            selected: yes("selected"),
            external: yes("external"),
            forced: yes("forced"),
            is_default: yes("default"),
            width: m.get_i64(&format!("track-list/{i}/demux-w")),
            height: m.get_i64(&format!("track-list/{i}/demux-h")),
            fps: number(&format!("track-list/{i}/demux-fps")),
            channels: m.get_i64(&format!("track-list/{i}/demux-channel-count")),
            sample_rate: m.get_i64(&format!("track-list/{i}/demux-samplerate")),
            bitrate_bps: m.get_i64(&format!("track-list/{i}/demux-bitrate")),
        });
    }
    let chapter_count =
        m.get_i64("chapter-list/count").unwrap_or(0).clamp(0, 1000);
    let chapters = (0..chapter_count)
        .map(|i| {
            (
                text(&format!("chapter-list/{i}/title"))
                    .unwrap_or_default(),
                number(&format!("chapter-list/{i}/time")).unwrap_or(0.0),
            )
        })
        .collect();
    InspectorSnapshot {
        file_name,
        path,
        format: text("file-format"),
        file_size_bytes: m.get_i64("file-size"),
        duration_s: number("duration"),
        position_s: number("time-pos"),
        paused: m.get_string("pause").as_deref() == Some("yes"),
        speed: number("speed"),
        video_codec: text("video-codec"),
        video_width,
        video_height,
        display_width: m.get_i64("dwidth"),
        display_height: m.get_i64("dheight"),
        fps: number("container-fps")
            .filter(|v| *v > 0.0)
            .or_else(|| number("estimated-vf-fps")),
        fps_estimated: number("container-fps")
            .filter(|v| *v > 0.0)
            .is_none(),
        video_bitrate_bps: m.get_i64("video-bitrate"),
        pixel_format: text("video-params/pixelformat"),
        hwdec_current: text("hwdec-current"),
        audio_codec: text("audio-codec"),
        audio_channels: m.get_i64("audio-params/channel-count"),
        audio_channel_layout: text("audio-params/channels"),
        audio_sample_rate: m.get_i64("audio-params/samplerate"),
        audio_bitrate_bps: m.get_i64("audio-bitrate"),
        audio_format: text("audio-params/format"),
        tracks,
        chapters,
        current_chapter: m
            .get_i64("chapter")
            .and_then(|c| usize::try_from(c).ok()),
    }
}

/// Publie les lignes de la fenêtre Inspecteur séparée
/// seulement si elles ont changé : le rafraîchissement
/// par seconde (position, chapitre courant) ne
/// réinitialise pas le défilement quand rien n'a bougé,
/// comme les menus. Aucun média = lignes vides et état
/// honnête, jamais les infos du film précédent. Langue
/// et animations synchronisées depuis la fenêtre
/// principale ; notice transitoire (copie) prioritaire
/// sur les compteurs jusqu'au prochain geste.
fn publish_inspector(
    app: &App,
    window: &InspectorWindow,
    snapshot: Option<&pandia_neuf::inspector::InspectorSnapshot>,
    query: &str,
    status_override: Option<&str>,
) {
    use slint::Model as _;
    let en = app.get_lang_en();
    let all = snapshot
        .map(|snap| {
            pandia_neuf::inspector::inspector_rows_lang(snap, en)
        })
        .unwrap_or_default();
    let total = all.len();
    let visible =
        pandia_neuf::inspector::visible_rows(&all, query);
    let shown = visible.len();
    let rows: Vec<InspectorRow> = visible
        .iter()
        .map(|row| InspectorRow {
            label: row.label.clone().into(),
            value: row.value.clone().into(),
            header: row.header,
            accessible_label:
                pandia_neuf::inspector::accessible_label(row).into(),
        })
        .collect();
    let current = window.get_rows();
    let unchanged = current.row_count() == rows.len()
        && rows.iter().enumerate().all(|(i, row)| {
            current.row_data(i).is_some_and(|old| {
                old.label == row.label
                    && old.value == row.value
                    && old.header == row.header
                    && old.accessible_label
                        == row.accessible_label
            })
        });
    if !unchanged {
        window.set_rows(slint::ModelRc::new(
            slint::VecModel::from(rows),
        ));
    }
    let filtering = !query.trim().is_empty();
    let status = status_override.map(str::to_string).unwrap_or_else(|| {
        pandia_neuf::inspector::status_text(
            snapshot.is_some(), shown, total, filtering, en,
        )
    });
    window.set_status(status.into());
    window.set_empty_text(
        pandia_neuf::inspector::empty_text(
            snapshot.is_some(), filtering, en,
        )
        .into(),
    );
    window.set_lang_en(en);
    copy_palette(&app.global::<Palette>(), &window.global::<Palette>());
    window.set_animations_enabled(app.get_animations_enabled());
    if window.get_query().as_str() != query {
        window.set_query(query.into());
    }
}

/// OSD heure actuelle façon IINA (touche O, menu Lecture,
/// menu contextuel vidéo : un seul chemin). Position/durée
/// depuis l'état suivi (événements libmpv), heure locale
/// système ; sans média, l'heure seule.
fn show_time_notice(app: &App, state: &RefCell<PlayerState>) {
    let media = {
        let s = state.borrow();
        s.has_media.then_some((s.position_s, s.duration_s))
    };
    app.set_notice(
        pandia_neuf::osd_time::osd_message(
            pandia_neuf::osd_time::local_clock(), media)
            .into());
}

/// Demande une taille à la fenêtre en la signalant au
/// verrou d'aspect comme nôtre : son observation ne sera
/// pas prise pour un tirage de l'utilisateur.
fn apply_window_size(
    app: &App,
    lock: &Rc<std::cell::Cell<pandia_neuf::aspect_lock::AspectLock>>,
    size: pandia_neuf::aspect_lock::WindowSize,
) {
    let mut state = lock.get();
    state.note_programmatic(size);
    lock.set(state);
    app.window()
        .set_size(slint::LogicalSize::new(size.w, size.h));
}

/// Première ouverture d'un film (fichier et URL, même
/// chemin) : agrandit seulement depuis l'état vide petit
/// vers la cible layout bornée à l'écran, position ramenée
/// dans la zone de travail si l'agrandissement débordait.
/// Maximisé, plein écran, réduit, fenêtre déjà grande,
/// musique/mini, transition musique en cours ou média déjà
/// présent : géométrie en cours intacte, jamais le
/// rétrécissement 1280×720 inconditionnel du défaut écran
/// du 22 déc. (état vide plein écran réduit aux deux tiers).
fn grow_window_for_open(
    app: &App,
    lock: &Rc<std::cell::Cell<pandia_neuf::aspect_lock::AspectLock>>,
    had_media: bool,
    transitioned: bool,
    music_active: bool,
    mini: bool,
) {
    if had_media || transitioned || music_active || mini {
        return;
    }
    let rect = window_rect(app);
    let bounds = window_bounds(app);
    let Some((w, h)) = pandia_neuf::layout::open_media_window_size(
        rect.w,
        rect.h,
        bounds.max_w,
        bounds.max_h,
        app.window().is_fullscreen(),
        app.window().is_maximized(),
        app.window().is_minimized(),
    ) else {
        return;
    };
    let work = work_rect(app);
    let (x, y) = pandia_neuf::layout::clamp_window_position(
        rect.x, rect.y, w, h, work.x, work.y, work.w, work.h,
    );
    if (x - rect.x).abs() > 0.5 || (y - rect.y).abs() > 0.5 {
        use slint::winit_030::{winit, WinitWindowAccessor};
        app.window().with_winit_window(|win| {
            win.set_outer_position(
                winit::dpi::LogicalPosition::new(x, y),
            );
        });
    }
    apply_window_size(
        app,
        lock,
        pandia_neuf::aspect_lock::WindowSize::new(w, h),
    );
}

/// Contexte + taille native pour « Ajuster la fenêtre à
/// la vidéo » (Layout IINA) : lecture ponctuelle
/// `dwidth`/`dheight`, aucun emprunt vivant au retour.
fn fit_context(
    app: &App,
    player: &Rc<RefCell<Option<Mpv>>>,
    has_media: bool,
    audio_only: bool,
    music: bool,
    mini: bool,
) -> (pandia_neuf::layout::FitContext, Option<(i64, i64)>) {
    let dims = display_dims(player);
    (
        pandia_neuf::layout::FitContext {
            has_media,
            audio_only,
            has_video: dims.is_some(),
            music,
            mini,
            fullscreen: app.window().is_fullscreen(),
        },
        dims,
    )
}

/// Ajuste la fenêtre à la vidéo (panneau rapide Mise en
/// page et menu Vidéo, même chemin) : refus honnête sans
/// toucher la fenêtre — maximisé compris — hors vidéo
/// réelle ou en musique/mini/plein écran ; sinon taille
/// native bornée à l'écran par le modèle pur, sidebar
/// contenue ajoutée à la largeur totale quand le
/// bord-à-bord est coupé et le panneau ouvert, position
/// ramenée dans la zone de travail si l'agrandissement
/// débordait, maximisé retiré seulement une fois l'action
/// validée, taille signalée au verrou d'aspect comme
/// nôtre via `apply_window_size`.
fn fit_window_to_video(
    app: &App,
    player: &Rc<RefCell<Option<Mpv>>>,
    lock: &Rc<std::cell::Cell<pandia_neuf::aspect_lock::AspectLock>>,
    has_media: bool,
    audio_only: bool,
    music: bool,
    mini: bool,
) -> Result<(f32, f32), &'static str> {
    let (ctx, dims) = fit_context(app, player, has_media, audio_only, music, mini);
    if let Some(refusal) = pandia_neuf::layout::fit_refusal(ctx) {
        return Err(refusal);
    }
    let Some((video_w, video_h)) = dims else {
        return Err(
            "Ajuster la fenêtre à la vidéo : seulement avec une vidéo en cours",
        );
    };
    let bounds = window_bounds(app);
    // Bord-à-bord coupé : les deux sidebars ouvertes sont
    // contenues hors de la zone vidéo, leurs largeurs
    // réglées s'ajoutent à la totale (point fixe layout).
    let sidebar_settings: Vec<f32> = if app.get_edge_to_edge() {
        Vec::new()
    } else {
        let (playlist, settings) = sidebar_slots(app);
        [playlist, settings]
            .into_iter()
            .flatten()
            .map(|slot| slot.setting)
            .collect()
    };
    let Some((w, h)) = pandia_neuf::layout::fit_window_size(
        video_w as f32,
        video_h as f32,
        bounds.min_w,
        bounds.min_h,
        bounds.max_w,
        bounds.max_h,
        &sidebar_settings,
    ) else {
        return Err(
            "Ajuster la fenêtre à la vidéo : dimensions de la vidéo inconnues pour le moment",
        );
    };
    let was_maximized = app.window().is_maximized();
    if was_maximized {
        app.window().set_maximized(false);
    } else {
        // Position seulement si l'agrandissement déborde :
        // déplacement minimal dans la zone de travail.
        // Maximisé : la géométrie rapportée est celle de
        // l'écran, la position restaurée par le système
        // fera foi, on ne la devine pas.
        let rect = window_rect(app);
        let work = work_rect(app);
        let (x, y) = pandia_neuf::layout::clamp_window_position(
            rect.x, rect.y, w, h, work.x, work.y, work.w, work.h,
        );
        if (x - rect.x).abs() > 0.5 || (y - rect.y).abs() > 0.5 {
            use slint::winit_030::{winit, WinitWindowAccessor};
            app.window().with_winit_window(|win| {
                win.set_outer_position(
                    winit::dpi::LogicalPosition::new(x, y),
                );
            });
        }
    }
    apply_window_size(
        app,
        lock,
        pandia_neuf::aspect_lock::WindowSize::new(w, h),
    );
    Ok((w, h))
}


/// Taille de fenêtre au clavier façon Nami (Ctrl+0/1/2
/// moitié/taille réelle/double, Ctrl+3 ajustement à
/// l'écran, Ctrl+-/Ctrl+= plus petit/plus grand ×1/1,1
/// et ×1,1) : centrée dans la zone de travail, bornée
/// dedans au ratio de la vidéo, sidebars contenues
/// ajoutées comme l'ajustement des réglages rapides
/// (même modèle pur, aucun doublon). Musique/mini/plein
/// écran/réduit : refus dit, fenêtre intacte ; moitié/
/// réelle/double/écran exigent une vidéo réelle, plus
/// petit/plus grand gardent le ratio courant sans média.
/// Maximisé : restauré d'abord, comme Nami. Succès
/// silencieux, le redimensionnement se voit.
fn resize_window_keyboard(
    app: &App,
    player: &Rc<RefCell<Option<Mpv>>>,
    lock: &Rc<std::cell::Cell<pandia_neuf::aspect_lock::AspectLock>>,
    has_media: bool,
    audio_only: bool,
    music: bool,
    mini: bool,
    action: &str,
) {
    let en = app.get_lang_en();
    let refusal = if music {
        Some(video_notice(
            "Taille de fenêtre : verrouillée en mode musique",
            "Window size: locked in music mode", en))
    } else if mini {
        Some(video_notice(
            "Taille de fenêtre : verrouillée en mini-lecteur",
            "Window size: locked in mini player", en))
    } else if app.window().is_fullscreen() {
        Some(video_notice(
            "Taille de fenêtre : sortir du plein écran d'abord",
            "Window size: exit full screen first", en))
    } else if app.window().is_minimized() {
        Some(video_notice(
            "Taille de fenêtre : fenêtre réduite",
            "Window size: window minimized", en))
    } else {
        None
    };
    if let Some(refusal) = refusal {
        app.set_notice(refusal.into());
        return;
    }
    let dims = display_dims(player);
    let needs_video = matches!(
        action,
        "window-half" | "window-actual" | "window-double"
            | "window-fit-screen"
    );
    if needs_video && (!has_media || audio_only || dims.is_none()) {
        app.set_notice(video_notice(
            "Taille de fenêtre : seulement avec une vidéo en cours",
            "Window size: only with a video playing", en).into());
        return;
    }
    let bounds = window_bounds(app);
    let work = work_rect(app);
    let max_w = bounds.max_w.min(work.w).max(bounds.min_w);
    let max_h = bounds.max_h.min(work.h).max(bounds.min_h);
    let sidebar_settings: Vec<f32> = if app.get_edge_to_edge() {
        Vec::new()
    } else {
        let (playlist, settings) = sidebar_slots(app);
        [playlist, settings]
            .into_iter()
            .flatten()
            .map(|slot| slot.setting)
            .collect()
    };
    let rect = window_rect(app);
    let (target_w, aspect_w, aspect_h) = match action {
        "window-half" | "window-actual" | "window-double"
        | "window-fit-screen" => {
            let (vw, vh) = dims.expect("vidéo vérifiée");
            let target = match action {
                "window-half" => vw as f32 * 0.5,
                "window-double" => vw as f32 * 2.0,
                "window-fit-screen" => 32_768.0,
                _ => vw as f32,
            };
            (target, vw as f32, vh as f32)
        }
        _ => {
            // Plus petit/plus grand : largeur vidéo
            // courante (totale moins sidebars contenues)
            // × facteur, ratio vidéo si connu, sinon
            // ratio courant de la fenêtre.
            let sidebar_now: f32 = sidebar_settings
                .iter()
                .map(|setting| {
                    pandia_neuf::layout::sidebar_display_width(
                        *setting, 1.0, rect.w)
                })
                .sum::<f32>()
                .min(rect.w * 0.9);
            let factor = if action == "window-bigger" {
                1.1
            } else {
                1.0 / 1.1
            };
            let (aw, ah) = match dims {
                Some((vw, vh)) if has_media && !audio_only => {
                    (vw as f32, vh as f32)
                }
                _ => (rect.w, rect.h),
            };
            ((rect.w - sidebar_now).max(1.0) * factor, aw, ah)
        }
    };
    let Some((w, h)) = pandia_neuf::layout::window_size_at_aspect(
        target_w, aspect_w, aspect_h,
        bounds.min_w, bounds.min_h, max_w, max_h,
        &sidebar_settings,
    ) else {
        app.set_notice(video_notice(
            "Taille de fenêtre : dimensions inconnues pour le moment",
            "Window size: dimensions unknown right now", en).into());
        return;
    };
    if app.window().is_maximized() {
        app.window().set_maximized(false);
    }
    let (x, y) = pandia_neuf::layout::centered_window_position(
        work.x, work.y, work.w, work.h, w, h,
    );
    {
        use slint::winit_030::{winit, WinitWindowAccessor};
        app.window().with_winit_window(|win| {
            win.set_outer_position(
                winit::dpi::LogicalPosition::new(x, y),
            );
        });
    }
    apply_window_size(
        app,
        lock,
        pandia_neuf::aspect_lock::WindowSize::new(w, h),
    );
}

/// Rectangle fenêtre courant pour le mode musique
/// (music_mode.rs) : position extérieure et taille
/// intérieure en pixels logiques. Restaurer ce couple rend
/// la fenêtre exactement où et comme elle était, bordures
/// constantes du système comprises.
fn window_rect(app: &App) -> pandia_neuf::music_mode::WindowRect {
    window_rect_known(app).unwrap_or_else(|| {
        let scale = app.window().scale_factor().max(0.1);
        let size = app.window().size();
        pandia_neuf::music_mode::WindowRect::new(
            0.0,
            0.0,
            size.width as f32 / scale,
            size.height as f32 / scale,
        )
    })
}

/// Même rectangle, mais `None` si le système ne donne pas
/// la position extérieure : lecture unique et atomique
/// pour qui doit distinguer « fenêtre à l'origine » de
/// « position inconnue » (détection de la main pendant un
/// glissement : un repli à l'origine y ressemblerait à un
/// déplacement géant et re-ciblerait à tort).
fn window_rect_known(app: &App) -> Option<pandia_neuf::music_mode::WindowRect> {
    use slint::winit_030::WinitWindowAccessor;
    let scale = app.window().scale_factor().max(0.1);
    let size = app.window().size();
    let position = app
        .window()
        .with_winit_window(|w| w.outer_position().ok())
        .flatten()?;
    Some(pandia_neuf::music_mode::WindowRect::new(
        position.x as f32 / scale,
        position.y as f32 / scale,
        size.width as f32 / scale,
        size.height as f32 / scale,
    ))
}

/// Zone de travail de l'écran de la fenêtre (sans barre
/// des tâches) en pixels logiques.
fn work_rect(app: &App) -> pandia_neuf::music_mode::WindowRect {
    let scale = app.window().scale_factor().max(0.1);
    let current = window_rect(app);
    work_rect_near(
        scale,
        current.x + current.w / 2.0,
        current.y + current.h / 2.0,
        monitor_rect(app.window(), scale),
    )
}

/// Rectangle de l'écran courant d'une fenêtre (winit),
/// en pixels logiques ; `None` si inconnu. Repli de
/// `work_rect_near` hors Windows ou si l'API échoue.
fn monitor_rect(
    window: &slint::Window,
    scale: f32,
) -> Option<pandia_neuf::music_mode::WindowRect> {
    use pandia_neuf::music_mode::WindowRect;
    use slint::winit_030::WinitWindowAccessor;
    let monitor = window
        .with_winit_window(|w| w.current_monitor())
        .flatten()?;
    let pos = monitor.position();
    let size = monitor.size();
    if size.width == 0 || size.height == 0 {
        return None;
    }
    Some(WindowRect::new(
        pos.x as f32 / scale,
        pos.y as f32 / scale,
        size.width as f32 / scale,
        size.height as f32 / scale,
    ))
}

/// Zone de travail (sans barre des tâches) de l'écran le
/// plus proche d'un point logique, en pixels logiques.
/// Sous Windows : `MonitorFromPoint` au point puis
/// `GetMonitorInfoW` (`rcWork`) — l'écran réel du point,
/// pas seulement le principal (`SPI_GETWORKAREA` ne
/// connaît que lui : un film sur le second écran verrait
/// le carré musique sauter sur le premier, et une
/// position gardée sur un écran débranché doit retomber
/// sur l'écran restant le plus proche). Replis : écran
/// courant fourni, puis 1920×1080 à l'origine (le modèle
/// pur borne ensuite, jamais de fenêtre perdue).
fn work_rect_near(
    scale: f32,
    center_x: f32,
    center_y: f32,
    fallback: Option<pandia_neuf::music_mode::WindowRect>,
) -> pandia_neuf::music_mode::WindowRect {
    use pandia_neuf::music_mode::WindowRect;
    #[cfg(target_os = "windows")]
    {
        #[repr(C)]
        #[derive(Clone, Copy)]
        struct WinRect {
            left: i32,
            top: i32,
            right: i32,
            bottom: i32,
        }
        #[repr(C)]
        struct MonitorInfo {
            cb_size: u32,
            rc_monitor: WinRect,
            rc_work: WinRect,
            dw_flags: u32,
        }
        #[repr(C)]
        struct WinPoint {
            x: i32,
            y: i32,
        }
        #[link(name = "user32")]
        extern "system" {
            fn MonitorFromPoint(
                point: WinPoint,
                flags: u32,
            ) -> *mut std::ffi::c_void;
            fn GetMonitorInfoW(
                monitor: *mut std::ffi::c_void,
                info: *mut MonitorInfo,
            ) -> i32;
        }
        // Centre physique visé ; réduit ou écran disparu,
        // le moniteur le plus proche (DEFAULTTONEAREST = 2)
        // reste un repli honnête.
        let point = WinPoint {
            x: (center_x * scale) as i32,
            y: (center_y * scale) as i32,
        };
        let monitor = unsafe { MonitorFromPoint(point, 2) };
        if !monitor.is_null() {
            let mut info = MonitorInfo {
                cb_size: std::mem::size_of::<MonitorInfo>() as u32,
                rc_monitor: WinRect { left: 0, top: 0, right: 0, bottom: 0 },
                rc_work: WinRect { left: 0, top: 0, right: 0, bottom: 0 },
                dw_flags: 0,
            };
            let ok = unsafe { GetMonitorInfoW(monitor, &mut info) };
            let work = info.rc_work;
            if ok != 0 && work.right > work.left && work.bottom > work.top {
                return WindowRect::new(
                    work.left as f32 / scale,
                    work.top as f32 / scale,
                    (work.right - work.left) as f32 / scale,
                    (work.bottom - work.top) as f32 / scale,
                );
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (scale, center_x, center_y);
    fallback.unwrap_or_else(|| WindowRect::new(0.0, 0.0, 1920.0, 1080.0))
}

/// Contexte fenêtre complet pour une décision musique/mini.
fn window_context(app: &App) -> pandia_neuf::music_mode::WindowContext {
    pandia_neuf::music_mode::WindowContext {
        current: window_rect(app),
        work: work_rect(app),
        fullscreen: app.window().is_fullscreen(),
        maximized: app.window().is_maximized(),
        minimized: app.window().is_minimized(),
    }
}

/// Contraintes fenêtre (redimensionnable, minimums,
/// maximums) posées sur la fenêtre winit sous-jacente.
fn set_window_constraints(
    app: &App,
    resizable: bool,
    min: Option<(f32, f32)>,
    max: Option<(f32, f32)>,
) {
    use slint::winit_030::{winit, WinitWindowAccessor};
    app.window().with_winit_window(|w| {
        w.set_resizable(resizable);
        w.set_min_inner_size(min.map(|(w, h)| winit::dpi::LogicalSize::new(w, h)));
        w.set_max_inner_size(max.map(|(w, h)| winit::dpi::LogicalSize::new(w, h)));
    });
}

/// Pose un rectangle fenêtre (position extérieure + taille
/// intérieure), taille signalée au verrou d'aspect comme
/// nôtre. Contraintes et maximisé sont l'affaire de
/// l'appelant : pendant un glissement, les contraintes
/// restent relâchées jusqu'à l'arrivée.
fn place_window_rect(
    app: &App,
    lock: &Rc<std::cell::Cell<pandia_neuf::aspect_lock::AspectLock>>,
    rect: pandia_neuf::music_mode::WindowRect,
) {
    use slint::winit_030::{winit, WinitWindowAccessor};
    app.window().with_winit_window(|w| {
        w.set_outer_position(winit::dpi::LogicalPosition::new(rect.x, rect.y));
    });
    apply_window_size(
        app,
        lock,
        pandia_neuf::aspect_lock::WindowSize::new(rect.w, rect.h),
    );
}

/// Contraintes + premier plan de la présentation musique/
/// mini obtenue, lus dans le modèle pur : carré musique
/// figé à 300 (spécification install.rs) ou dépliée figée
/// à la hauteur de liste affichée (tirée par le bord bas,
/// aperçu de glisser compris, cahier §8 — sinon le système
/// ramènerait l'aperçu à la hauteur préférée en plein
/// geste), mini libre au-dessus de son minimum, normale
/// entièrement libre (un minimum imposé casserait le
/// retour exact d'une petite fenêtre d'avant). Rend
/// (musique active, mini, hauteur préférée) pour les
/// propriétés d'interface. Pendant un glissement de
/// fenêtre, appelée seulement à l'arrivée : posées avant,
/// les contraintes figées ramèneraient la fenêtre d'un
/// coup et tueraient l'animation.
fn apply_music_constraints(
    app: &App,
    music: &Rc<RefCell<pandia_neuf::music_mode::MusicMode>>,
    user_always_on_top: bool,
) -> (bool, bool, f32) {
    let (active, mini, spec, always_on_top, playlist_expanded, shown_h, pref_h) = {
        let music = music.borrow();
        (
            music.is_active(),
            music.is_mini(),
            music.window_spec(),
            music.effective_always_on_top(user_always_on_top),
            music.playlist_expanded(),
            music.playlist_shown_height(),
            music.playlist_height(),
        )
    };
    if active && !mini && spec.mode == pandia_neuf::install::WindowMode::Music {
        let music_h = if playlist_expanded {
            spec.min_w + shown_h.max(0.0)
        } else {
            spec.min_h
        };
        set_window_constraints(
            app,
            spec.resizable,
            Some((spec.min_w, music_h)),
            Some((spec.min_w, music_h)),
        );
    } else if mini {
        set_window_constraints(app, spec.resizable, Some((spec.min_w, spec.min_h)), None);
    } else {
        set_window_constraints(app, true, None, None);
    }
    set_always_on_top(app, always_on_top);
    (active, mini, pref_h)
}

/// Glissement de fenêtre musique/mini façon IINA : une
/// seule minuterie d'interface (16 ms, ~15 pas sur
/// 240 ms), génération pour qu'un glissement remplacé ou
/// annulé ne pose plus jamais un rectangle périmé.
struct WindowAnimation {
    timer: slint::Timer,
    generation: u64,
    running: bool,
}

thread_local! {
    static WINDOW_ANIMATION: RefCell<WindowAnimation> = RefCell::new(WindowAnimation {
        timer: slint::Timer::default(),
        generation: 0,
        running: false,
    });
}

/// Un glissement de fenêtre est-il en cours ? Le poll de
/// suivi musique (100 ms) le laisse finir : observer un
/// rectangle intermédiaire corromprait la hauteur de liste
/// affichée ou déclencherait un recadrage qui lutterait
/// contre l'animation.
fn window_animation_running() -> bool {
    WINDOW_ANIMATION.with(|anim| anim.try_borrow().is_ok_and(|anim| anim.running))
}

/// Annule le glissement en cours (pose instantanée,
/// état vide, geste utilisateur : le plus récent gagne).
fn cancel_window_animation() {
    WINDOW_ANIMATION.with(|anim| {
        if let Ok(mut anim) = anim.try_borrow_mut() {
            anim.generation = anim.generation.wrapping_add(1);
            anim.running = false;
            anim.timer.stop();
        }
    });
}

/// Lance le glissement `from` -> `to` (240 ms ease-in-out,
/// modèle pur `animated_rect`) : contraintes relâchées
/// pendant le trajet, rectangle exact et contraintes de la
/// présentation posés à l'arrivée. Un nouveau glissement
/// ou une pose instantanée le remplace depuis la position
/// courante, jamais de saut arrière. Déplacée à la main
/// pendant le trajet (barre de titre tirée), la fenêtre
/// suit la main : à chaque pas, la position relue est
/// comparée au dernier rectangle posé et la trajectoire
/// est re-ciblée du même delta (modèle pur
/// `retarget_window_animation`), taille d'arrivée exacte
/// gardée — la main n'est plus écrasée par l'arrivée.
fn start_window_animation(
    app: &App,
    music: &Rc<RefCell<pandia_neuf::music_mode::MusicMode>>,
    lock: &Rc<std::cell::Cell<pandia_neuf::aspect_lock::AspectLock>>,
    user_always_on_top: bool,
    from: pandia_neuf::music_mode::WindowRect,
    to: pandia_neuf::music_mode::WindowRect,
) {
    set_window_constraints(app, true, None, None);
    let weak = app.as_weak();
    let music = music.clone();
    let lock = lock.clone();
    let started = std::time::Instant::now();
    // Trajectoire re-ciblable : départ/arrivée décalés si la
    // main déplace la fenêtre pendant le trajet, dernier
    // rectangle posé par nous pour distinguer la main de
    // l'arrondi DPI (au départ, la fenêtre est à `from`).
    let mut from = from;
    let mut to = to;
    let mut last_applied = from;
    WINDOW_ANIMATION.with(|anim| {
        let mut anim = anim.borrow_mut();
        anim.generation = anim.generation.wrapping_add(1);
        let generation = anim.generation;
        anim.running = true;
        anim.timer.start(
            slint::TimerMode::Repeated,
            std::time::Duration::from_millis(16),
            move || {
                let current = WINDOW_ANIMATION.with(|anim| {
                    anim.try_borrow()
                        .is_ok_and(|anim| anim.running && anim.generation == generation)
                });
                if !current {
                    return;
                }
                let Some(app) = weak.upgrade() else {
                    cancel_window_animation();
                    return;
                };
                if app.window().is_fullscreen()
                    || app.window().is_maximized()
                    || app.window().is_minimized()
                {
                    // Plein écran/maximisé/réduit forcé pendant
                    // le trajet : le système reprend la main,
                    // le glissement s'arrête sans lutter et les
                    // contraintes de la présentation reviennent.
                    cancel_window_animation();
                    apply_music_constraints(&app, &music, user_always_on_top);
                    return;
                }
                // Main sur la fenêtre pendant le trajet ?
                // Position relue en une seule lecture
                // atomique (`window_rect_known` : inconnue =
                // aucun re-ciblage, jamais un repli à
                // l'origine pris pour un déplacement géant).
                // Re-ciblage du même delta : la fenêtre finit
                // là où la main l'a mise, à la taille exacte
                // prévue. Si la minuterie n'a pas tourné
                // pendant un glisser système modal, le
                // premier pas après relâchement voit le delta
                // entier et pose l'arrivée décalée d'un coup
                // (elapsed passé).
                if let Some(actual) = window_rect_known(&app) {
                    if let Some((new_from, new_to)) =
                        pandia_neuf::music_mode::retarget_window_animation(
                            last_applied,
                            actual,
                            from,
                            to,
                        )
                    {
                        from = new_from;
                        to = new_to;
                    }
                }
                let elapsed = started.elapsed().as_millis() as u64;
                let rect = pandia_neuf::music_mode::animated_rect(from, to, elapsed);
                place_window_rect(&app, &lock, rect);
                last_applied = rect;
                if elapsed >= pandia_neuf::music_mode::WINDOW_ANIM_MS {
                    // Arrivée exacte déjà posée ci-dessus
                    // (animated_rect rend `to`), contraintes
                    // de la présentation maintenant seulement.
                    cancel_window_animation();
                    apply_music_constraints(&app, &music, user_always_on_top);
                }
            },
        );
    });
}

/// Applique une transition musique/mini décidée par le
/// modèle pur : bascule discrète marquée `animate` =
/// glissement de fenêtre 240 ms façon IINA (contraintes
/// différées à l'arrivée, propriétés d'interface et
/// premier plan immédiats pour que le contenu suive),
/// sinon pose instantanée comme avant (glisser du bord,
/// état vide, réglage Animations coupé, maximisé/plein
/// écran/réduit). Le verrou d'aspect est prévenu de
/// chaque taille posée par nous, pas intermédiaires
/// compris.
fn apply_music_transition(
    app: &App,
    music: &Rc<RefCell<pandia_neuf::music_mode::MusicMode>>,
    transition: pandia_neuf::music_mode::Transition,
    user_always_on_top: bool,
    lock: &Rc<std::cell::Cell<pandia_neuf::aspect_lock::AspectLock>>,
) {
    use pandia_neuf::music_mode::WindowAction;
    let place = |rect: pandia_neuf::music_mode::WindowRect, maximized: bool| {
        cancel_window_animation();
        set_window_constraints(app, true, None, None);
        if app.window().is_maximized() {
            app.window().set_maximized(false);
        }
        place_window_rect(app, lock, rect);
        if maximized {
            app.window().set_maximized(true);
        }
    };
    // Destination géométrique éventuelle et son maximisé.
    let target = match transition.action {
        WindowAction::MusicSquare(rect)
        | WindowAction::MusicPlaylist(rect)
        | WindowAction::Mini(rect) => Some((rect, false)),
        WindowAction::Restore { rect, maximized } => Some((rect, maximized)),
        _ => None,
    };
    let mut animating = false;
    if let Some((rect, maximized)) = target {
        let from = window_rect(app);
        if transition.animate
            && pandia_neuf::music_mode::should_animate_window(
                from,
                rect,
                app.get_animations_enabled(),
                maximized,
                app.window().is_fullscreen(),
                app.window().is_maximized(),
                app.window().is_minimized(),
            )
        {
            start_window_animation(app, music, lock, user_always_on_top, from, rect);
            animating = true;
        } else {
            place(rect, maximized);
        }
    } else {
        match transition.action {
            WindowAction::None => {}
            WindowAction::Welcome => {
                // État vide recadré dans la zone de travail : un
                // carré musique ancré bas-droite ne doit pas
                // rouvrir l'état vide à moitié hors écran.
                let work = work_rect(app);
                let current = window_rect(app);
                let rect = pandia_neuf::music_mode::WindowRect::new(
                    current
                        .x
                        .clamp(work.x, (work.x + work.w - pandia_neuf::layout::EMPTY_W).max(work.x)),
                    current
                        .y
                        .clamp(work.y, (work.y + work.h - pandia_neuf::layout::EMPTY_H).max(work.y)),
                    pandia_neuf::layout::EMPTY_W,
                    pandia_neuf::layout::EMPTY_H,
                );
                if app.window().is_fullscreen() {
                    app.window().set_fullscreen(false);
                }
                place(rect, false);
            }
            WindowAction::LeaveFullscreen => {
                cancel_window_animation();
                app.window().set_fullscreen(false);
            }
            WindowAction::LeaveMaximized => {
                cancel_window_animation();
                app.window().set_maximized(false);
            }
            _ => unreachable!("destination géométrique traitée ci-dessus"),
        }
    }
    if animating || (transition.action == WindowAction::None && window_animation_running()) {
        // Glissement en cours : premier plan et propriétés
        // d'interface immédiats, contraintes figées
        // différées à l'arrivée (start_window_animation).
        // Une transition sans action (notice) pendant le
        // glissement ne doit pas non plus les reposer.
        let (active, mini, always_on_top, pref_h) = {
            let music = music.borrow();
            (
                music.is_active(),
                music.is_mini(),
                music.effective_always_on_top(user_always_on_top),
                music.playlist_height(),
            )
        };
        set_always_on_top(app, always_on_top);
        app.set_music_mode(active);
        app.set_mini_mode(mini);
        app.set_music_list_h(pref_h);
    } else {
        let (active, mini, pref_h) = apply_music_constraints(app, music, user_always_on_top);
        app.set_music_mode(active);
        app.set_mini_mode(mini);
        // Curseur accessible de la prise basse : toujours la
        // hauteur préférée du modèle, jamais une copie figée.
        app.set_music_list_h(pref_h);
    }
    if let Some(notice) = transition.notice {
        app.set_notice(notice.into());
    }
}

/// Titre/artiste/album et pochette du morceau en cours,
/// lus dans libmpv (`metadata/by-key/…`, piste `albumart`
/// sélectionnée) et composés par le modèle pur. Lecture
/// ponctuelle au changement de fichier puis toutes les 5 s
/// en présentation audio (tags tardifs), jamais en polling
/// pendant un film.
fn collect_music_info(
    m: &Mpv,
    fallback_title: &str,
) -> (pandia_neuf::music_mode::MusicInfo, bool) {
    let tag = |name: &str| m.get_string(&format!("metadata/by-key/{name}"));
    let info = pandia_neuf::music_mode::music_info(
        tag("title").as_deref(),
        tag("artist").as_deref(),
        tag("album_artist").as_deref(),
        tag("album").as_deref(),
        fallback_title,
    );
    let count = m.get_i64("track-list/count").unwrap_or(0).clamp(0, 512);
    let cover = (0..count).any(|i| {
        m.get_string(&format!("track-list/{i}/type")).as_deref() == Some("video")
            && m.get_string(&format!("track-list/{i}/albumart")).as_deref() == Some("yes")
            && m.get_string(&format!("track-list/{i}/selected")).as_deref() == Some("yes")
    });
    (info, cover)
}

/// Même contrat que Réglages/Historique pour la
/// fenêtre Journal séparée (cahier §10) : géométrie
/// bornée gardée entre lancements, maximisée/réduite
/// jamais écrasée, position illisible = ancienne
/// position conservée.
fn save_log_window_geometry(window: &LogWindow) {
    if window.window().is_maximized()
        || window.window().is_minimized()
    {
        return;
    }
    use slint::winit_030::WinitWindowAccessor;
    let size = window.window().size();
    let scale = window.window().scale_factor().max(0.1);
    let position = window
        .window()
        .with_winit_window(|w| w.outer_position().ok())
        .flatten();
    let previous =
        pandia_neuf::log_window::LogWindowGeometry::load_from(
            &pandia_neuf::log_window::LogWindowGeometry::file(),
        );
    let (x, y) = match position {
        Some(pos) => (
            Some(pos.x as f32 / scale),
            Some(pos.y as f32 / scale),
        ),
        None => (previous.x, previous.y),
    };
    let kept =
        pandia_neuf::log_window::LogWindowGeometry::clamped(
            size.width as f32 / scale,
            size.height as f32 / scale,
            x,
            y,
        );
    if let Err(e) = kept.save_to(
        &pandia_neuf::log_window::LogWindowGeometry::file(),
    ) {
        eprintln!("[pandia-neuf] géométrie fenêtre journal non gardée : {e}");
    }
}

fn restore_log_window_position(
    window: &LogWindow,
    kept: pandia_neuf::log_window::LogWindowGeometry,
) -> bool {
    use slint::winit_030::{winit, WinitWindowAccessor};
    let (Some(x), Some(y)) = (kept.x, kept.y) else {
        return true;
    };
    let scale = window.window().scale_factor().max(0.1);
    let work = work_rect_near(
        scale,
        x + kept.w / 2.0,
        y + kept.h / 2.0,
        monitor_rect(window.window(), scale),
    );
    let Some((x, y)) =
        kept.restore_position(work.x, work.y, work.w, work.h)
    else {
        return true;
    };
    window
        .window()
        .with_winit_window(|w| {
            w.set_outer_position(
                winit::dpi::LogicalPosition::new(x, y),
            );
        })
        .is_some()
}

/// Même contrat que Journal/Réglages/Historique pour la
/// fenêtre Inspecteur séparée (cahier §10) : géométrie
/// bornée gardée entre lancements, maximisée/réduite
/// jamais écrasée, position illisible = ancienne
/// position conservée.
fn save_inspector_window_geometry(window: &InspectorWindow) {
    if window.window().is_maximized()
        || window.window().is_minimized()
    {
        return;
    }
    use slint::winit_030::WinitWindowAccessor;
    let size = window.window().size();
    let scale = window.window().scale_factor().max(0.1);
    let position = window
        .window()
        .with_winit_window(|w| w.outer_position().ok())
        .flatten();
    let previous =
        pandia_neuf::inspector::InspectorWindowGeometry::load_from(
            &pandia_neuf::inspector::InspectorWindowGeometry::file(),
        );
    let (x, y) = match position {
        Some(pos) => (
            Some(pos.x as f32 / scale),
            Some(pos.y as f32 / scale),
        ),
        None => (previous.x, previous.y),
    };
    let kept =
        pandia_neuf::inspector::InspectorWindowGeometry::clamped(
            size.width as f32 / scale,
            size.height as f32 / scale,
            x,
            y,
        );
    if let Err(e) = kept.save_to(
        &pandia_neuf::inspector::InspectorWindowGeometry::file(),
    ) {
        eprintln!("[pandia-neuf] géométrie fenêtre inspecteur non gardée : {e}");
    }
}

fn restore_inspector_window_position(
    window: &InspectorWindow,
    kept: pandia_neuf::inspector::InspectorWindowGeometry,
) -> bool {
    use slint::winit_030::{winit, WinitWindowAccessor};
    let (Some(x), Some(y)) = (kept.x, kept.y) else {
        return true;
    };
    let scale = window.window().scale_factor().max(0.1);
    let work = work_rect_near(
        scale,
        x + kept.w / 2.0,
        y + kept.h / 2.0,
        monitor_rect(window.window(), scale),
    );
    let Some((x, y)) =
        kept.restore_position(work.x, work.y, work.w, work.h)
    else {
        return true;
    };
    window
        .window()
        .with_winit_window(|w| {
            w.set_outer_position(
                winit::dpi::LogicalPosition::new(x, y),
            );
        })
        .is_some()
}

/// État partagé de la fenêtre Journal : seul état de
/// l'interface en `Arc` (le reste reste `Rc` mono-
/// thread), parce que la lecture du journal (2 Mio
/// bornés, classement et pliage de 2000 lignes) tourne
/// sur un thread dédié et revient par
/// `invoke_from_event_loop`. Le thread de lecture ne
/// touche jamais cet état : il lit le fichier, puis la
/// fermeture mise en file sur le thread interface
/// vérifie génération et ouverture avant d'installer
/// l'instantané et de publier. Tous les accès effectifs
/// ont donc lieu sur le thread interface ; atomiques et
/// mutex ne servent qu'à faire traverser l'état à la
/// fermeture `Send`, aucun verrou ne traverse un appel
/// interface.
struct LogWindowShared {
    open: Arc<AtomicBool>,
    loading: AtomicBool,
    /// Génération de lecture : incrémentée à chaque
    /// ouverture/actualisation, un résultat plus ancien
    /// est jeté (log_window::accepts_result).
    generation: AtomicU64,
    /// Génération de l'instantané installé, pour
    /// l'empreinte de republication des lignes.
    snapshot_generation: AtomicU64,
    filter: Arc<AtomicI32>,
    query: Arc<Mutex<String>>,
    snapshot: Arc<Mutex<pandia_neuf::log_window::LogSnapshot>>,
    status_override: Arc<Mutex<Option<String>>>,
    published: Mutex<
        Option<pandia_neuf::log_window::LogRowsFingerprint>,
    >,
}

/// Publication de la fenêtre Journal : lignes
/// affichées (plafond dit, log_window.rs), compteurs/
/// état honnêtes ou « Lecture du journal… », langue et
/// animations synchronisées depuis la fenêtre
/// principale. Ensemble affiché inchangé (même
/// instantané, même langue, mêmes indices) = modèle
/// Slint non republié, aucun délégué reconstruit par
/// frappe ; seuls les scalaires sont remis à jour.
/// Verrous relâchés avant les set_*.
fn publish_log_window_state(
    app: &App,
    window: &LogWindow,
    shared: &LogWindowShared,
) {
    use pandia_neuf::log_window::LevelFilter;
    let en = app.get_lang_en();
    let query_text = lock_tolerant(&shared.query).clone();
    let level_filter = LevelFilter::from_index(
        shared.filter.load(Ordering::SeqCst),
    );
    let loading = shared.loading.load(Ordering::SeqCst);
    let status_override =
        lock_tolerant(&shared.status_override).clone();
    let (rows, rows_changed, status, empty, file_exists) = {
        let snap = lock_tolerant(&shared.snapshot);
        let indices = pandia_neuf::log_window::visible_indices(
            &snap,
            &query_text,
            level_filter,
        );
        let matching = indices.len();
        let displayed =
            pandia_neuf::log_window::displayed_indices(&indices);
        let fingerprint =
            pandia_neuf::log_window::LogRowsFingerprint::new(
                shared
                    .snapshot_generation
                    .load(Ordering::SeqCst),
                en,
                displayed,
            );
        let rows_changed = {
            let mut published = lock_tolerant(&shared.published);
            if published.as_ref() == Some(&fingerprint) {
                false
            } else {
                *published = Some(fingerprint);
                true
            }
        };
        let rows = if rows_changed {
            displayed
                .iter()
                .map(|&index| {
                    let line = &snap.lines[index];
                    LogWindowRow {
                        text: line.text.clone().into(),
                        level: line.level.code(),
                        accessible_label: format!(
                            "{} : {}",
                            line.level.label(en),
                            line.text
                        )
                        .into(),
                    }
                })
                .collect::<Vec<LogWindowRow>>()
        } else {
            Vec::new()
        };
        let status = if loading {
            pandia_neuf::log_window::loading_text(en).to_string()
        } else {
            status_override.unwrap_or_else(|| {
                pandia_neuf::log_window::status_text(
                    &snap,
                    displayed.len(),
                    matching,
                    en,
                )
            })
        };
        let filtering = !query_text.trim().is_empty()
            || level_filter != LevelFilter::All;
        let empty = if loading {
            pandia_neuf::log_window::loading_text(en).to_string()
        } else {
            pandia_neuf::log_window::empty_text(
                &snap, filtering, en,
            )
        };
        let file_exists = !matches!(
            snap.state,
            pandia_neuf::log_window::LogFileState::Missing
        );
        (rows, rows_changed, status, empty, file_exists)
    };
    if rows_changed {
        window.set_rows(slint::ModelRc::new(
            slint::VecModel::from(rows),
        ));
    }
    window.set_level_filter(level_filter.index());
    window.set_status(status.into());
    window.set_empty_text(empty.into());
    window.set_file_exists(file_exists);
    window.set_loading(loading);
    window.set_lang_en(en);
    copy_palette(&app.global::<Palette>(), &window.global::<Palette>());
    window.set_animations_enabled(app.get_animations_enabled());
    if window.get_query().as_str() != query_text {
        window.set_query(query_text.into());
    }
}

/// Entrée playlist libmpv : chemin ou adresse, tel
/// quel (aucun en-tête HTTP par chaîne : IPTV
/// supprimée, absent de Nami).
type MpvEntry = String;

/// `loadfile` simple, sans option par fichier.
fn loadfile_command(m: &Mpv, path: &str, flags: &str) -> i32 {
    let args = pandia_neuf::launch::mpv_loadfile_args(path, flags);
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    m.command(&refs)
}

/// Entrées libmpv d'une playlist modèle, dans l'ordre.
fn playlist_entries(pl: &Playlist) -> Vec<MpvEntry> {
    pl.items()
        .iter()
        .map(|it| it.path.to_string_lossy().into_owned())
        .collect()
}

/// Entrées libmpv pour des chemins déjà calculés
/// (corbeille : restants, reprise) : les chemins tels
/// quels, dans l'ordre donné.
fn entries_for_paths(_pl: &Playlist, paths: &[String]) -> Vec<MpvEntry> {
    paths.to_vec()
}

/// Reconstruit la playlist libmpv en miroir exact de
/// `entries`, puis joue `play_index` si demandé (sinon
/// rien ne joue : état vide, liste conservée). Sert après une
/// mise à la corbeille (élément suivant) et pour la reprise
/// après échec (même film, même place). Si l'ajout de
/// l'élément à jouer échoue, repli `loadfile replace` sur
/// lui : le bon film joue, même si le miroir est dégradé.
/// `Err` = message affichable, jamais un silence.
fn rebuild_mpv_playlist(
    player: &Rc<RefCell<Option<Mpv>>>,
    entries: &[MpvEntry],
    play_index: Option<usize>,
    paused: bool,
) -> Result<(), String> {
    let player_ref = player.borrow();
    let Some(m) = player_ref.as_ref() else {
        return Ok(()); // Sans libmpv, l'état interface fait foi.
    };
    m.command(&["stop"]);
    m.command(&["playlist-clear"]);
    let mut appended: Vec<bool> = Vec::with_capacity(entries.len());
    for path in entries {
        appended.push(loadfile_command(m, path, "append") >= 0);
    }
    let Some(index) = play_index else {
        return Ok(());
    };
    let Some(target) = entries.get(index) else {
        return Err("Élément suivant introuvable dans la liste".into());
    };
    if appended.get(index).copied().unwrap_or(false) {
        // Indice libmpv = rang parmi les ajouts réussis.
        let mpv_index = appended[..index].iter().filter(|ok| **ok).count();
        if m.command(&["playlist-play-index", &format!("{mpv_index}")]) < 0 {
            return Err("Lecture de l'élément suivant impossible".into());
        }
    } else if loadfile_command(m, target, "replace") < 0 {
        return Err("Lecture de l'élément suivant impossible".into());
    }
    m.set_flag("pause", paused);
    Ok(())
}

/// Chemins affichés d'une playlist modèle, dans l'ordre.
fn playlist_paths(pl: &Playlist) -> Vec<String> {
    pl.items()
        .iter()
        .map(|it| it.path.to_string_lossy().into_owned())
        .collect()
}

/// Cette lettre de lecteur est-elle un partage réseau
/// mappé (NAS monté en `Z:`) ? Windows :
/// `GetDriveTypeW` + verdict conservateur
/// `drive_type_is_network`, appel local
/// sans trafic réseau, résultat caché 30 s par lettre
/// (un mappage peut apparaître/disparaître en session).
/// Hors Windows : jamais, les UNC restent reconnus par
/// leur forme.
fn drive_is_remote(letter: char) -> bool {
    use std::cell::RefCell;
    use std::collections::HashMap;
    thread_local! {
        static CACHE: RefCell<HashMap<char, (bool, std::time::Instant)>> =
            RefCell::new(HashMap::new());
    }
    let now = std::time::Instant::now();
    if let Some(remote) = CACHE.with(|cache| {
        cache.borrow().get(&letter).and_then(|(remote, at)| {
            (now.duration_since(*at)
                < std::time::Duration::from_secs(30))
                .then_some(*remote)
        })
    }) {
        return remote;
    }
    #[cfg(windows)]
    let remote = {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetDriveTypeW(root: *const u16) -> u32;
        }
        let root: Vec<u16> = format!("{letter}:\\")
            .encode_utf16().chain(std::iter::once(0)).collect();
        // Verdict conservateur pur : distant, inconnu ou
        // sans racine (lettre mappée déconnectée) partent
        // en arrière-plan, jamais sur le thread interface.
        pandia_neuf::launch::drive_type_is_network(
            unsafe { GetDriveTypeW(root.as_ptr()) })
    };
    #[cfg(not(windows))]
    let remote = false;
    CACHE.with(|cache| {
        cache.borrow_mut().insert(letter, (remote, now));
    });
    remote
}

/// Revérifie les entrées déjà grisées à l'affichage :
/// fichier restauré = dégrisé sans attendre le clic.
/// Budgets séparés et curseurs tournants (plan pur
/// `plan_missing_recheck`) : 100 locaux max par affichage
/// mais en rotation, donc une playlist de 500 absents est
/// entièrement revérifiée en quelques affichages au lieu
/// de toujours re-contrôler les 100 premiers. Les chemins
/// réseau (UNC ou lettre mappée sur un NAS, serveur muet
/// = blocage long) partent sur des threads d'arrière-plan
/// bornés par la garde pure `NetworkRecheckGate` : 8 en
/// vol max dédoublonnés, timeout 10 s libérant les slots
/// (thread pendu compté zombie, plafond 16 avant de
/// fermer les lancements), refroidissement 60 s par
/// chemin expiré, générations pour qu'un résultat tardif
/// n'écrase jamais un contrôle plus récent. Résultats
/// appliqués au prochain affichage par chemin — jamais
/// d'attente sur le thread interface. Une disparition
/// depuis l'ajout reste détectée au clic et au
/// suivant/précédent, qui revérifient toujours. Une
/// adresse réseau n'est jamais absente, une liste
/// imbriquée grisée reste un repère non lisible.
fn recheck_missing_flags(pl: &mut Playlist) {
    use pandia_neuf::launch::{
        is_network_path, NetworkRecheckGate, NetworkRecheckOutcome,
    };
    use std::cell::RefCell;
    use std::sync::mpsc::{channel, Receiver, Sender};
    // (chemin, génération, absent, instant du contrôle)
    type NetworkResult = (String, u64, bool, std::time::Instant);
    thread_local! {
        static CURSORS: RefCell<(usize, usize)> =
            const { RefCell::new((0, 0)) };
        static NETWORK_TX: RefCell<Option<Sender<NetworkResult>>> =
            const { RefCell::new(None) };
        static NETWORK_RX: RefCell<Option<Receiver<NetworkResult>>> =
            const { RefCell::new(None) };
        static NETWORK_GATE: RefCell<NetworkRecheckGate> =
            RefCell::new(NetworkRecheckGate::default());
    }
    let now = std::time::Instant::now();
    // Résultats réseau arrivés : appliqués par chemin
    // (l'index a pu bouger), seulement si la génération
    // est fraîche, l'entrée toujours là et toujours
    // grisée — un réimport plus frais gagne. Un zombie
    // revenu tard est jeté sans toucher le slot actuel.
    NETWORK_RX.with(|rx| {
        let mut rx = rx.borrow_mut();
        if rx.is_none() {
            let (tx, new_rx) = channel();
            NETWORK_TX.with(|slot| *slot.borrow_mut() = Some(tx));
            *rx = Some(new_rx);
        }
        if let Some(receiver) = rx.as_ref() {
            while let Ok((path, generation, missing, checked_at)) =
                receiver.try_recv()
            {
                let outcome = NETWORK_GATE.with(|gate| {
                    gate.borrow_mut().finish(&path, generation)
                });
                if outcome != NetworkRecheckOutcome::Fresh {
                    continue;
                }
                // Résultat périmé (affichage rouvert des
                // heures après le contrôle) : jeté, la
                // revérification repartira proprement.
                if checked_at.elapsed()
                    > std::time::Duration::from_secs(30)
                {
                    continue;
                }
                if let Some(i) = pl.items().iter().position(|it| {
                    it.missing
                        && it.path.to_string_lossy() == path
                }) {
                    pl.set_missing(i, missing);
                }
            }
        }
    });
    // Timeout : les slots des contrôles pendus sur un
    // serveur muet sont libérés avant de planifier.
    NETWORK_GATE.with(|gate| {
        gate.borrow_mut().expire(now);
    });
    // Budget réseau net des contrôles en vol et des
    // zombies, chemins bloqués (en vol ou en
    // refroidissement) exclus du plan : le curseur ne
    // saute jamais une entrée qui n'a pas été lancée.
    // Classification réseau d'abord (FFI local par lettre,
    // caché), hors de tout emprunt de la garde.
    let mut entries: Vec<(bool, String, bool)> = pl.items().iter()
        .map(|it| {
            let path = it.path.to_string_lossy().into_owned();
            let network = is_network_path(&path, drive_is_remote);
            (it.missing, path, network)
        })
        .collect();
    let network_budget = NETWORK_GATE.with(|gate| {
        let gate = gate.borrow();
        for entry in &mut entries {
            if entry.2 && gate.is_blocked(&entry.1, now) {
                entry.0 = false;
            }
        }
        gate.budget()
    });
    let refs: Vec<(bool, &str, bool)> = entries.iter()
        .map(|(m, p, network)| (*m, p.as_str(), *network)).collect();
    let (local_cursor, network_cursor) = CURSORS.with(|c| *c.borrow());
    let plan = pandia_neuf::launch::plan_missing_recheck(
        &refs, local_cursor, network_cursor, 100, network_budget);
    CURSORS.with(|c| {
        *c.borrow_mut() =
            (plan.next_local_cursor, plan.next_network_cursor);
    });
    for i in plan.local {
        let missing = !std::path::Path::new(&entries[i].1).is_file();
        pl.set_missing(i, missing);
    }
    for i in plan.network {
        let path = entries[i].1.clone();
        // Réservation dans la garde, puis spawn hors de
        // tout emprunt ; spawn raté = annulation propre.
        let generation = NETWORK_GATE.with(|gate| {
            gate.borrow_mut().begin(&path, now)
        });
        let Some(generation) = generation else {
            continue;
        };
        let tx = NETWORK_TX.with(|slot| slot.borrow().clone());
        let spawned = tx.and_then(|tx| {
            let path = path.clone();
            std::thread::Builder::new()
                .name("pandia-network-recheck".into())
                .spawn(move || {
                    let missing =
                        !std::path::Path::new(&path).is_file();
                    let _ = tx.send((
                        path,
                        generation,
                        missing,
                        std::time::Instant::now(),
                    ));
                })
                .ok()
        });
        if spawned.is_none() {
            NETWORK_GATE.with(|gate| {
                gate.borrow_mut().cancel(&path, generation);
            });
        }
    }
}

/// Cible d'un suivant/précédent en sautant les absents :
/// candidats dans l'ordre pur `step_order`, existence
/// revérifiée un par un (UNC compris, geste explicite)
/// et drapeaux mis à jour au passage — un fichier
/// disparu depuis l'import est grisé et sauté, jamais
/// envoyé à libmpv. Rend (cible, absents sautés) ;
/// sans cible, les sautés comptent tous les absents
/// rencontrés dans la direction.
fn find_step_target(
    pl: &mut Playlist,
    forward: bool,
    wrap: bool,
) -> (Option<usize>, usize) {
    let order = pandia_neuf::playlist_ops::step_order(
        pl.len(), pl.current_index(), forward, wrap);
    let mut skipped = 0usize;
    for index in order {
        let path = pl.items()[index]
            .path.to_string_lossy().into_owned();
        let missing = pandia_neuf::launch::is_unplayable_local(
            &path, |p| std::path::Path::new(p).is_file());
        pl.set_missing(index, missing);
        if missing {
            skipped += 1;
        } else {
            return (Some(index), skipped);
        }
    }
    (None, skipped)
}

/// Suivant/précédent manuel (menu, raccourci, touches
/// média) : saute les entrées absentes grisées façon
/// IINA au lieu du `playlist-next` libmpv qui tenterait
/// le fichier disparu et fermerait la lecture sur
/// erreur. Rebouclage seulement en boucle liste, comme
/// libmpv. Aucun lisible dans la direction = notice
/// claire, lecture en cours inchangée.
fn play_playlist_step(
    app: &App,
    player: &Rc<RefCell<Option<Mpv>>>,
    playlist: &Rc<RefCell<Playlist>>,
    forward: bool,
) {
    let (target, skipped, current) = {
        let mut pl = playlist.borrow_mut();
        let wrap = pl.loop_mode()
            == pandia_neuf::panels::LoopMode::Playlist;
        let current = pl.current_index();
        let (target, skipped) =
            find_step_target(&mut pl, forward, wrap);
        (target, skipped, current)
    };
    match target {
        Some(index) => {
            let rc = match player.borrow().as_ref() {
                Some(m) => {
                    // Seul lisible en boucle liste : relire
                    // le courant depuis le début plutôt que
                    // dépendre d'un play-index sur lui-même.
                    let rc = if current == Some(index) {
                        m.command(&["seek", "0", "absolute"])
                    } else {
                        m.command(&[
                            "playlist-play-index",
                            &format!("{index}"),
                        ])
                    };
                    if rc >= 0 {
                        m.set_flag("pause", false);
                    }
                    rc
                }
                None => -1,
            };
            if rc < 0 {
                app.set_notice(video_notice(
                    "Lecture de cet élément impossible",
                    "Cannot play this item",
                    app.get_lang_en()).into());
            } else {
                playlist.borrow_mut().set_current(index);
                if skipped > 0 {
                    app.set_notice(
                        pandia_neuf::playlist_ops::skipped_missing_notice(
                            skipped).into());
                }
            }
        }
        None => {
            app.set_notice(if skipped > 0 {
                if app.get_lang_en() {
                    format!(
                        "No playable item {}: {}",
                        if forward { "after" } else { "before" },
                        pandia_neuf::playlist_ops::skipped_missing_notice(
                            skipped))
                } else {
                    format!(
                        "Aucun élément lisible {} : {}",
                        if forward { "après" } else { "avant" },
                        pandia_neuf::playlist_ops::skipped_missing_notice(
                            skipped))
                }
            } else if forward {
                video_notice(
                    "Fin de la liste : aucun élément après",
                    "End of the list: no item after",
                    app.get_lang_en()).into()
            } else {
                video_notice(
                    "Début de la liste : aucun élément avant",
                    "Start of the list: no item before",
                    app.get_lang_en()).into()
            }.into());
        }
    }
}

/// Chemins réels de la playlist libmpv, dans l'ordre.
/// `None` si illisible ou aberrante (borne anti-gel) :
/// l'appelant refuse alors de toucher à quoi que ce soit
/// plutôt que deviner l'état du lecteur.
/// Chemins + indice de l'élément en cours libmpv
/// (`playlist-pos`, -1 = aucun). L'ordre seul ne suffit
/// pas : deux listes identiques peuvent jouer un autre
/// élément que celui affiché en bleu, et retirer
/// « current » supprimerait le mauvais film.
fn mpv_playlist_state(m: &Mpv) -> Option<(Vec<String>, Option<usize>)> {
    let count = m.get_i64("playlist-count")?;
    if !(0..=10_000).contains(&count) {
        return None;
    }
    let mut paths = Vec::with_capacity(count as usize);
    for i in 0..count {
        paths.push(m.get_string(&format!("playlist/{i}/filename"))?);
    }
    let pos = m.get_i64("playlist-pos")?;
    let current = if pos < 0 {
        None
    } else if pos < count {
        Some(pos as usize)
    } else {
        return None;
    };
    Some((paths, current))
}

/// Indice courant libmpv attendu. `Exact` pendant la
/// lecture ; `SameOrNone` hors lecture, où libmpv peut
/// légitimement n'avoir aucun courant (`playlist-pos`
/// -1 après arrêt) mais jamais un autre élément que
/// celui affiché.
#[derive(Clone, Copy)]
enum ExpectedCurrent {
    Exact(Option<usize>),
    SameOrNone(Option<usize>),
}

impl ExpectedCurrent {
    fn matches(self, pos: Option<usize>) -> bool {
        match self {
            Self::Exact(expected) => expected == pos,
            Self::SameOrNone(expected) => pos.is_none() || expected == pos,
        }
    }

    fn for_state(has_media: bool, current: Option<usize>) -> Self {
        if has_media {
            Self::Exact(current)
        } else {
            Self::SameOrNone(current)
        }
    }
}


/// Raisons de synchronisation playlist/boucle produites
/// en français par les helpers internes : traduction
/// exacte par message connu, inconnu encadré en anglais
/// avec détail conservé, français inchangé.
fn playlist_reason_lang(message: &str, lang_en: bool) -> String {
    if !lang_en { return message.to_string(); }
    match message {
        "Playlist du lecteur illisible : rien n'a été changé." =>
            "Player playlist unreadable: nothing was changed.".into(),
        "La liste du lecteur diffère de celle affichée : rien n'a été changé, rouvre les fichiers pour repartir proprement." =>
            "The player list differs from the one shown: nothing was changed, reopen the files to start clean.".into(),
        "Playlist du lecteur illisible après l'action : vérifie la liste avant de continuer." =>
            "Player playlist unreadable after the action: check the list before continuing.".into(),
        "Ordre appliqué, élément en cours resynchronisé sur le lecteur." =>
            "Order applied, current item resynced to the player.".into(),
        "Le lecteur a refusé l'action : liste inchangée." =>
            "The player refused the action: list unchanged.".into(),
        "Le lecteur a refusé l'action : ordre d'origine restauré." =>
            "The player refused the action: original order restored.".into(),
        "Le lecteur n'a pas suivi l'ordre demandé : liste resynchronisée sur son ordre réel." =>
            "The player did not follow the requested order: list resynced to its actual order.".into(),
        "Ordre impossible à appliquer sans ambiguïté : liste inchangée." =>
            "Order cannot be applied unambiguously: list unchanged.".into(),
        "Élément suivant introuvable dans la liste : rien retiré." =>
            "Next item not found in the list: nothing removed.".into(),
        "Lecture de l'élément suivant impossible : rien retiré." =>
            "Could not play the next item: nothing removed.".into(),
        "Élément suivant introuvable dans la liste" =>
            "Next item not found in the list".into(),
        "Lecture de l'élément suivant impossible" =>
            "Could not play the next item".into(),
        "Boucle refusée par le lecteur : mode précédent conservé." =>
            "Loop refused by the player: previous mode kept.".into(),
        "Boucle incertaine : vérifie les coches du menu Lecture." =>
            "Loop uncertain: check the marks in the Playback menu.".into(),
        other => unknown_message_en(
            "Player playlist message.", other),
    }
}

/// Issue d'une synchronisation playlist modèle -> libmpv.
enum PlaylistSync {
    /// libmpv relue conforme à la cible : modèle validable.
    Applied,
    /// Rien n'a été changé côté libmpv (refus avant ou
    /// restauration vérifiée) : modèle inchangé.
    Refused(String),
    /// libmpv a un ordre réel différent, ni l'ancien ni la
    /// cible : le modèle doit être resynchronisé dessus.
    Diverged(Vec<String>, Option<usize>, String),
}

/// Vérifie le miroir avant mutation : la playlist libmpv
/// doit déjà être exactement `before`, sinon on refuse
/// (un élément ajouté en échec plus tôt a pu dégrader le
/// miroir ; agir à l'aveugle déplacerait le mauvais film).
fn check_playlist_mirror(
    m: &Mpv,
    before: &[String],
    expected_current: ExpectedCurrent,
) -> Result<(), PlaylistSync> {
    use pandia_neuf::playlist_ops::same_order;
    match mpv_playlist_state(m) {
        None => Err(PlaylistSync::Refused(
            "Playlist du lecteur illisible : rien n'a été changé.".into(),
        )),
        Some((actual, pos))
            if same_order(&actual, before)
                && expected_current.matches(pos) =>
        {
            Ok(())
        }
        Some(_) => Err(PlaylistSync::Refused(
            "La liste du lecteur diffère de celle affichée : rien n'a été changé, rouvre les fichiers pour repartir proprement.".into(),
        )),
    }
}

/// Après mutation libmpv, relit l'ordre réel : conforme à
/// `target` = appliqué ; sinon tentative de restauration
/// de `before` par réordonnancement vérifié (mêmes
/// éléments seulement), puis refus honnête ou divergence
/// resynchronisable.
fn verify_playlist_after(
    m: &Mpv,
    before: &[String],
    target: &[String],
    current_before: ExpectedCurrent,
    expected_current: ExpectedCurrent,
) -> PlaylistSync {
    use pandia_neuf::playlist_ops::{plan_reorder, same_order};
    let Some((actual, pos)) = mpv_playlist_state(m) else {
        return PlaylistSync::Refused(
            "Playlist du lecteur illisible après l'action : vérifie la liste avant de continuer.".into(),
        );
    };
    if same_order(&actual, target) {
        if expected_current.matches(pos) {
            return PlaylistSync::Applied;
        }
        // Ordre appliqué mais courant déplacé entre-temps
        // (fin de piste pendant les commandes) : accepter
        // l'ordre et resynchroniser le curseur plutôt que
        // défaire un réordonnancement correct.
        return PlaylistSync::Diverged(
            actual,
            pos,
            "Ordre appliqué, élément en cours resynchronisé sur le lecteur.".into(),
        );
    }
    if same_order(&actual, before) {
        return PlaylistSync::Refused(
            "Le lecteur a refusé l'action : liste inchangée.".into(),
        );
    }
    if let Some(plan) = plan_reorder(&actual, before) {
        let mut ok = true;
        for (from, to) in plan {
            if m.command(&["playlist-move", &from.to_string(), &to.to_string()]) < 0 {
                ok = false;
                break;
            }
        }
        if ok {
            if let Some((restored, restored_pos)) = mpv_playlist_state(m) {
                if same_order(&restored, before)
                    && current_before.matches(restored_pos)
                {
                    return PlaylistSync::Refused(
                        "Le lecteur a refusé l'action : ordre d'origine restauré.".into(),
                    );
                }
            }
        }
    }
    match mpv_playlist_state(m) {
        Some((actual, pos)) => PlaylistSync::Diverged(
            actual,
            pos,
            "Le lecteur n'a pas suivi l'ordre demandé : liste resynchronisée sur son ordre réel.".into(),
        ),
        None => PlaylistSync::Refused(
            "Playlist du lecteur illisible après l'action : vérifie la liste avant de continuer.".into(),
        ),
    }
}

/// Réordonne la playlist libmpv de `before` vers `target`
/// (mélange, restauration, monter/descendre) sans
/// interrompre la lecture : commandes `playlist-move`
/// planifiées par `playlist_ops`, relecture de contrôle.
fn sync_playlist_reorder(
    player: &Rc<RefCell<Option<Mpv>>>,
    before: &[String],
    target: &[String],
    current_before: ExpectedCurrent,
    current_after: ExpectedCurrent,
) -> PlaylistSync {
    use pandia_neuf::playlist_ops::plan_reorder;
    let player_ref = player.borrow();
    let Some(m) = player_ref.as_ref() else {
        return PlaylistSync::Applied; // Sans libmpv, le modèle fait foi.
    };
    if let Err(sync) = check_playlist_mirror(m, before, current_before) {
        return sync;
    }
    let Some(plan) = plan_reorder(before, target) else {
        return PlaylistSync::Refused(
            "Ordre impossible à appliquer sans ambiguïté : liste inchangée.".into(),
        );
    };
    for (from, to) in plan {
        if m.command(&["playlist-move", &from.to_string(), &to.to_string()]) < 0 {
            break;
        }
    }
    verify_playlist_after(m, before, target, current_before, current_after)
}

/// Mode de boucle réellement posé dans libmpv, relu tel
/// quel (`None` sans lecteur). Source de vérité au moment
/// de basculer : le modèle peut être en retard si un menu
/// a changé la boucle entre-temps.
fn read_loop_mode(
    player: &Rc<RefCell<Option<Mpv>>>,
) -> Option<pandia_neuf::panels::LoopMode> {
    let player_ref = player.borrow();
    let m = player_ref.as_ref()?;
    Some(pandia_neuf::panels::LoopMode::from_mpv(
        m.get_string("loop-file").as_deref() == Some("inf"),
        m.get_string("loop-playlist").as_deref() == Some("inf"),
    ))
}

/// Pose un mode de boucle exclusif façon IINA dans libmpv
/// (`loop-file`/`loop-playlist`, jamais les deux), relit
/// les deux propriétés et ne valide que si elles disent
/// exactement le mode demandé. Échec : retour arrière
/// vers le mode relu avant, lui aussi revérifié ; si même
/// le retour arrière échoue, le message le dit sans
/// prétendre un état. Sans lecteur, le modèle fait foi.
fn apply_loop_mode(
    player: &Rc<RefCell<Option<Mpv>>>,
    mode: pandia_neuf::panels::LoopMode,
) -> Result<(), String> {
    let player_ref = player.borrow();
    let Some(m) = player_ref.as_ref() else {
        return Ok(());
    };
    let read = |m: &Mpv| {
        pandia_neuf::panels::LoopMode::from_mpv(
            m.get_string("loop-file").as_deref() == Some("inf"),
            m.get_string("loop-playlist").as_deref() == Some("inf"),
        )
    };
    let before = read(m);
    let pose = |m: &Mpv, target: pandia_neuf::panels::LoopMode| {
        target
            .mpv_properties()
            .iter()
            .all(|(name, value)| m.set_string(name, value) >= 0)
    };
    if pose(m, mode) && read(m) == mode {
        return Ok(());
    }
    if pose(m, before) && read(m) == before {
        Err("Boucle refusée par le lecteur : mode précédent conservé.".into())
    } else {
        Err("Boucle incertaine : vérifie les coches du menu Lecture.".into())
    }
}

/// Retire un élément de la playlist libmpv, relecture de
/// contrôle à la clé. Cas de l'élément en cours pendant
/// la lecture : `play_after` est l'indice cible du
/// prochain lisible (absents grisés sautés, calculé par
/// l'appelant existence revérifiée) ; suivant immédiat
/// lisible = `playlist-remove current` (libmpv
/// enchaîne, pause restaurée) ; sinon reconstruction
/// jouant `play_after`, ou aucun courant si plus rien
/// n'est lisible (liste conservée grisée) ; seul élément
/// = arrêt puis retrait. Hors lecture, retrait par
/// indice sans rien lancer.
fn sync_playlist_removal(
    player: &Rc<RefCell<Option<Mpv>>>,
    before: &[String],
    target_entries: &[MpvEntry],
    remove_index: usize,
    current: Option<usize>,
    has_media: bool,
    paused: bool,
    play_after: Option<usize>,
) -> PlaylistSync {
    // Chemins cibles pour les vérifications miroir.
    let target: Vec<String> = target_entries.to_vec();
    let target = target.as_slice();
    {
        let player_ref = player.borrow();
        let Some(m) = player_ref.as_ref() else {
            return PlaylistSync::Applied;
        };
        if let Err(sync) = check_playlist_mirror(
            m, before, ExpectedCurrent::for_state(has_media, current))
        {
            return sync;
        }
        if target.is_empty() {
            if has_media {
                // Retrait d'abord : `playlist-remove
                // current` arrête la lecture et retire
                // l'entrée. Arrêter avant risquerait de
                // perdre le « current » et de laisser
                // l'entrée en place, lecture coupée.
                m.command(&["playlist-remove", "current"]);
                m.command(&["stop"]);
            } else {
                m.command(&["playlist-remove", &remove_index.to_string()]);
            }
            return verify_playlist_after(
                m, before, target,
                ExpectedCurrent::for_state(has_media, current),
                ExpectedCurrent::Exact(None));
        }
        if has_media && current == Some(remove_index) {
            if play_after == Some(remove_index)
                && remove_index + 1 < before.len() {
                // Pause forcée pendant le retrait pour ne
                // pas laisser partir le suivant en pleine
                // pause demandée, puis état restauré.
                let real_paused = match m.get_string("pause").as_deref() {
                    Some("yes") => true,
                    Some("no") => false,
                    _ => paused,
                };
                m.set_flag("pause", true);
                m.command(&["playlist-remove", "current"]);
                m.set_flag("pause", real_paused);
                return verify_playlist_after(
                    m, before, target,
                    ExpectedCurrent::Exact(current),
                    ExpectedCurrent::Exact(Some(remove_index)));
            }
            // Suivant absent(s) à sauter, précédent à
            // reprendre ou plus rien de lisible :
            // reconstruction ci-dessous, emprunt relâché
            // avant l'appel.
        } else {
            m.command(&["playlist-remove", &remove_index.to_string()]);
            let after = current.map(|cur| {
                if remove_index < cur { cur - 1 } else { cur }
            });
            return verify_playlist_after(
                m, before, target,
                ExpectedCurrent::for_state(has_media, current),
                ExpectedCurrent::for_state(has_media, after));
        }
    }
    // Élément en cours retiré sans enchaînement direct
    // possible : jouer le prochain lisible calculé
    // (ou rien), pause respectée, miroir reconstruit
    // par le chemin déjà prouvé de la corbeille. Les
    // absents restent dans le miroir, grisés.
    match rebuild_mpv_playlist(player, target_entries, play_after, paused) {
        Ok(()) => {
            let player_ref = player.borrow();
            match player_ref.as_ref() {
                Some(m) => verify_playlist_after(
                    m, before, target,
                    ExpectedCurrent::Exact(current),
                    ExpectedCurrent::Exact(play_after)),
                None => PlaylistSync::Applied,
            }
        }
        Err(message) => PlaylistSync::Refused(message),
    }
}

/// Retire une sélection multiple de la playlist libmpv,
/// relecture de contrôle à la clé. Toujours des
/// `playlist-remove` en indices décroissants (chaque
/// retrait ne décale que les indices déjà traités, les
/// métadonnées des restants sont conservées — pas de
/// reconstruction). Courant épargné : la lecture n'est
/// jamais interrompue. Courant retiré pendant la
/// lecture : bascule d'abord sur le prochain lisible
/// (`playlist-play-index`, pause forcée puis restaurée)
/// ou `stop` si plus rien de lisible, puis les retraits
/// — jamais `playlist-remove current` en chaîne, qui
/// enchaînerait sur un élément lui-même sélectionné ou
/// absent. Cible vide en lecture : `stop` puis retraits
/// par indices connus. Hors lecture : retraits seuls,
/// rien n'est lancé.
fn sync_playlist_removal_multi(
    player: &Rc<RefCell<Option<Mpv>>>,
    before: &[String],
    target: &[String],
    remove_indices: &[usize],
    current: Option<usize>,
    has_media: bool,
    paused: bool,
    play_after: Option<usize>,
) -> PlaylistSync {
    let player_ref = player.borrow();
    let Some(m) = player_ref.as_ref() else {
        return PlaylistSync::Applied;
    };
    if let Err(sync) = check_playlist_mirror(
        m, before, ExpectedCurrent::for_state(has_media, current))
    {
        return sync;
    }
    let current_removed = current
        .is_some_and(|cur| remove_indices.contains(&cur));
    if has_media && current_removed {
        match play_after {
            Some(target_index) => {
                // Indice du prochain lisible dans la liste
                // d'avant : le target_index-ième restant.
                let kept: Vec<usize> = (0..before.len())
                    .filter(|i| !remove_indices.contains(i))
                    .collect();
                let Some(before_index) = kept.get(target_index) else {
                    return PlaylistSync::Refused(
                        "Élément suivant introuvable dans la liste : rien retiré.".into());
                };
                let real_paused = match m.get_string("pause").as_deref() {
                    Some("yes") => true,
                    Some("no") => false,
                    _ => paused,
                };
                m.set_flag("pause", true);
                if m.command(&["playlist-play-index",
                               &before_index.to_string()]) < 0 {
                    m.set_flag("pause", real_paused);
                    return PlaylistSync::Refused(
                        "Lecture de l'élément suivant impossible : rien retiré.".into());
                }
                for index in remove_indices.iter().rev() {
                    m.command(&["playlist-remove", &index.to_string()]);
                }
                m.set_flag("pause", real_paused);
                return verify_playlist_after(
                    m, before, target,
                    ExpectedCurrent::Exact(current),
                    ExpectedCurrent::Exact(Some(target_index)));
            }
            None => {
                // Plus rien de lisible (ou liste vide) :
                // arrêt d'abord, retraits ensuite, aucun
                // voisin absent ou retiré n'est ouvert.
                m.command(&["stop"]);
                for index in remove_indices.iter().rev() {
                    m.command(&["playlist-remove", &index.to_string()]);
                }
                return verify_playlist_after(
                    m, before, target,
                    ExpectedCurrent::Exact(current),
                    ExpectedCurrent::Exact(None));
            }
        }
    }
    for index in remove_indices.iter().rev() {
        m.command(&["playlist-remove", &index.to_string()]);
    }
    let after = pandia_neuf::playlist_ops::current_after_removals(
        current, remove_indices);
    verify_playlist_after(
        m, before, target,
        ExpectedCurrent::for_state(has_media, current),
        ExpectedCurrent::for_state(has_media, after))
}

/// Vide la playlist libmpv sauf l'élément en cours
/// (`playlist-clear` libmpv garde exactement celui-là),
/// relecture de contrôle à la clé.
fn sync_playlist_clear(
    player: &Rc<RefCell<Option<Mpv>>>,
    before: &[String],
    target: &[String],
    keep_index: usize,
    current_before: ExpectedCurrent,
) -> PlaylistSync {
    let player_ref = player.borrow();
    let Some(m) = player_ref.as_ref() else {
        return PlaylistSync::Applied;
    };
    if let Err(sync) = check_playlist_mirror(m, before, current_before) {
        return sync;
    }
    // `playlist-clear` garde l'élément en cours libmpv ;
    // hors lecture sans courant libmpv, il viderait tout,
    // élément « conservé » compris. Dans ce cas, retrait
    // explicite par indices descendants sauf le conservé.
    let mpv_current = mpv_playlist_state(m).and_then(|(_, pos)| pos);
    if mpv_current == Some(keep_index) {
        m.command(&["playlist-clear"]);
    } else {
        for i in (0..before.len()).rev() {
            if i != keep_index {
                m.command(&["playlist-remove", &i.to_string()]);
            }
        }
    }
    verify_playlist_after(
        m, before, target, current_before,
        match current_before {
            ExpectedCurrent::Exact(_) => ExpectedCurrent::Exact(Some(0)),
            ExpectedCurrent::SameOrNone(_) => {
                ExpectedCurrent::SameOrNone(Some(0))
            }
        })
}

/// Resynchronise le modèle affiché sur l'ordre réel
/// libmpv après une divergence : mêmes éléments
/// réordonnés si possible, élément en cours suivi par
/// position réelle libmpv, mélange et boucle préservés. `false` si l'ordre réel contient
/// un élément inconnu du modèle : on ne fabrique rien.
fn resync_playlist_model(
    pl: &mut Playlist,
    actual: &[String],
    actual_current: Option<usize>,
) -> bool {
    use pandia_neuf::launch::dedup_key;
    let mut pool: Vec<Option<PlaylistItem>> =
        pl.items().iter().cloned().map(Some).collect();
    let mut items = Vec::with_capacity(actual.len());
    for path in actual {
        let key = dedup_key(path);
        let Some(slot) = pool
            .iter_mut()
            .find(|s| s.as_ref().is_some_and(|it| dedup_key(&it.path.to_string_lossy()) == key))
        else {
            return false;
        };
        items.push(slot.take().expect("slot vérifié non vide"));
    }
    // Position réelle libmpv : avec des doublons, elle
    // désigne la bonne occurrence ; aucun courant réel =
    // aucun courant modèle, jamais recréé artificiellement.
    // Mélange et boucle préservés par resync_to.
    pl.resync_to(items, actual_current);
    true
}

fn pref_bool(pr:&Preferences,id:&str,d:bool)->bool{pr.field(id).and_then(|f|f.as_bool()).unwrap_or(d)}
fn pref_num(pr:&Preferences,id:&str,d:f64)->f64{pr.field(id).and_then(|f|f.as_number()).unwrap_or(d)}
fn pref_text(pr:&Preferences,id:&str)->String{pr.field(id).and_then(|f|f.as_text()).unwrap_or("").to_string()}
fn pref_choice(pr:&Preferences,id:&str)->usize{match pr.field(id).map(|f|&f.value){Some(pandia_neuf::panels::SettingValue::Choice(c))=>*c,_=>0}}
fn osd_settings(pr:&Preferences)->pandia_neuf::osd_settings::OsdSettings{
    pandia_neuf::osd_settings::OsdSettings::sanitized(
        pref_bool(pr,"interface.osd_enabled",true),
        pref_bool(pr,"interface.osd_show_start",true),
        pref_bool(pr,"interface.osd_show_seek",true),
        pref_bool(pr,"interface.osd_show_volume",true),
        pref_bool(pr,"interface.osd_show_speed",true),
        pref_num(pr,"interface.osd_hide_delay",3.0),
        pref_num(pr,"interface.osd_text_size",20.0))
}


fn thumbnail_settings(pr:&Preferences)->pandia_neuf::seek_thumbnails::ThumbnailSettings{
    pandia_neuf::seek_thumbnails::ThumbnailSettings::sanitized(
        pref_bool(pr,"interface.thumbnails_enabled",true),
        pref_bool(pr,"interface.thumbnails_remote",false),
        pref_bool(pr,"interface.thumbnails_cache",true),
        pref_num(pr,"interface.thumbnail_width",
            pandia_neuf::seek_thumbnails::WIDTH_DEFAULT_PT as f64))
}

/// État interface des miniatures de seek
/// (seek_thumbnails.rs) : cache mémoire, échecs bornés,
/// thread de travail paresseux. Mono-thread comme les
/// autres cellules ; le second moteur vit dans son
/// thread, jamais sur le thread interface.
struct SeekThumbUi {
    cache: pandia_neuf::seek_thumbnails::ThumbCache,
    failures: pandia_neuf::seek_thumbnails::FailureTracker,
    worker: Option<pandia_neuf::seek_thumbnails::ThumbWorker>,
    rx: Option<std::sync::mpsc::Receiver<pandia_neuf::seek_thumbnails::ThumbResponse>>,
    hover_key: Option<pandia_neuf::seek_thumbnails::ThumbKey>,
    shown_key: Option<pandia_neuf::seek_thumbnails::ThumbKey>,
    pending_key: Option<pandia_neuf::seek_thumbnails::ThumbKey>,
    /// Rapport h/l de la dernière miniature de la source
    /// courante, pour réserver la bonne hauteur de bulle
    /// avant l'arrivée de l'image suivante.
    aspect: f32,
    source: String,
    /// Classification distante de la dernière source
    /// classée : `GetDriveTypeW` ne doit pas partir à
    /// chaque mouvement de souris sur la timeline.
    remote_source: String,
    remote: bool,
    spawn_failed: bool,
}

impl SeekThumbUi {
    fn new() -> Self {
        Self {
            cache: pandia_neuf::seek_thumbnails::ThumbCache::new(),
            failures: pandia_neuf::seek_thumbnails::FailureTracker::new(),
            worker: None,
            rx: None,
            hover_key: None,
            shown_key: None,
            pending_key: None,
            aspect: 9.0 / 16.0,
            source: String::new(),
            remote_source: String::new(),
            remote: false,
            spawn_failed: false,
        }
    }
}

fn collapse_seek_thumb(app: &App) {
    if app.get_seek_hover_thumb_h() > 0.0 || app.get_seek_hover_thumb_ready() {
        app.set_seek_hover_thumb_h(0.0);
        app.set_seek_hover_thumb_w(0.0);
        app.set_seek_hover_thumb_ready(false);
    }
}

fn publish_seek_thumb(
    app: &App,
    image: &pandia_neuf::seek_thumbnails::ThumbImage,
    settings: pandia_neuf::seek_thumbnails::ThumbnailSettings,
) {
    let mut buffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(
        image.width, image.height);
    buffer.make_mut_bytes().copy_from_slice(&image.rgba);
    let (w_pt, h_pt) = pandia_neuf::seek_thumbnails::display_size_pt(
        settings.width_pt, image.aspect_h_over_w());
    let k = app.get_k();
    app.set_seek_hover_thumb(slint::Image::from_rgba8(buffer));
    app.set_seek_hover_thumb_w(w_pt * k);
    app.set_seek_hover_thumb_h(h_pt * k);
    app.set_seek_hover_thumb_ready(true);
    // Première image portrait : la bulle réservée au
    // rapport 16/9 se resserre tout de suite, centrée
    // sur le curseur, sans attendre un mouvement.
    let old_w = app.get_seek_hover_width();
    if old_w > 0.0 {
        let win_w = app.window().size().width as f32
            / app.window().scale_factor().max(0.1);
        let new_w = (pandia_neuf::seek_preview::thumb_bubble_width_pt(w_pt)
            * k)
            .min((win_w - 16.0).max(0.0));
        let center = app.get_seek_hover_x() + old_w / 2.0;
        let max_x = (win_w - new_w - 8.0).max(8.0);
        app.set_seek_hover_width(new_w);
        app.set_seek_hover_x((center - new_w / 2.0).clamp(8.0, max_x));
    }
}

/// Met à jour la miniature pour l'instant survolé et
/// rend la largeur de bulle cible en points (240
/// historique, élargie si miniature large). Tout échec
/// ou interdiction retombe sur la bulle heure +
/// chapitre seule, sans message d'erreur.
fn update_seek_thumbnail(
    app: &App,
    ui: &Rc<RefCell<SeekThumbUi>>,
    prefs: &Rc<RefCell<Preferences>>,
    source: &str,
    audio_only: bool,
    transform: &str,
    seconds: f64,
    duration: f64,
) -> f32 {
    use pandia_neuf::seek_thumbnails as thumbs;
    let settings = thumbnail_settings(&prefs.borrow());
    let remote = {
        let mut ui = ui.borrow_mut();
        if ui.remote_source != source {
            ui.remote_source = source.to_string();
            ui.remote = thumbs::is_remote_source(source)
                || pandia_neuf::launch::is_network_path(
                    source, drive_is_remote);
        }
        ui.remote
    };
    let allowed = settings.enabled
        && !audio_only
        && !source.trim().is_empty()
        && (!remote || settings.remote);
    if !allowed {
        let mut ui = ui.borrow_mut();
        ui.hover_key = None;
        ui.shown_key = None;
        ui.pending_key = None;
        if let Some(worker) = ui.worker.as_mut() {
            worker.cancel();
        }
        drop(ui);
        collapse_seek_thumb(app);
        return pandia_neuf::seek_preview::BUBBLE_WIDTH_PT;
    }
    let bucket = thumbs::bucket_of(seconds, duration);
    let key = thumbs::ThumbKey {
        source: source.to_string(),
        bucket,
        width_px: settings.render_width_px(app.get_k()),
        transform: transform.to_string(),
    };
    let mut ui = ui.borrow_mut();
    if ui.source != source {
        ui.source = source.to_string();
        ui.aspect = 9.0 / 16.0;
        ui.shown_key = None;
        ui.pending_key = None;
        if let Some(worker) = ui.worker.as_mut() {
            worker.cancel();
        }
    }
    let (display_w_pt, display_h_pt) =
        thumbs::display_size_pt(settings.width_pt, ui.aspect);
    let bubble_width_pt =
        pandia_neuf::seek_preview::thumb_bubble_width_pt(display_w_pt);
    if ui.hover_key.as_ref() == Some(&key)
        && (ui.shown_key.as_ref() == Some(&key)
            || ui.pending_key.as_ref() == Some(&key))
    {
        return bubble_width_pt;
    }
    ui.hover_key = Some(key.clone());
    if settings.cache {
        if let Some(image) = ui.cache.get(&key) {
            ui.aspect = image.aspect_h_over_w();
            ui.shown_key = Some(key);
            ui.pending_key = None;
            let (w_pt, _) = thumbs::display_size_pt(
                settings.width_pt, image.aspect_h_over_w());
            drop(ui);
            publish_seek_thumb(app, &image, settings);
            return pandia_neuf::seek_preview::thumb_bubble_width_pt(w_pt);
        }
    }
    if ui.spawn_failed || !ui.failures.may_request(&key) {
        ui.shown_key = None;
        ui.pending_key = None;
        drop(ui);
        collapse_seek_thumb(app);
        return pandia_neuf::seek_preview::BUBBLE_WIDTH_PT;
    }
    if ui.worker.is_none() {
        match thumbs::ThumbWorker::spawn() {
            Some((worker, rx)) => {
                ui.worker = Some(worker);
                ui.rx = Some(rx);
            }
            None => {
                ui.spawn_failed = true;
                drop(ui);
                collapse_seek_thumb(app);
                return pandia_neuf::seek_preview::BUBBLE_WIDTH_PT;
            }
        }
    }
    let request_seconds = thumbs::bucket_seconds(bucket, duration);
    let sent = ui
        .worker
        .as_mut()
        .is_some_and(|worker| worker.request(key.clone(), request_seconds, duration, settings.cache));
    if !sent {
        ui.spawn_failed = true;
        ui.worker = None;
        ui.rx = None;
        drop(ui);
        collapse_seek_thumb(app);
        return pandia_neuf::seek_preview::BUBBLE_WIDTH_PT;
    }
    ui.pending_key = Some(key);
    // Hauteur réservée tout de suite (rapport connu de
    // la source) : la bulle ne saute pas à l'arrivée de
    // l'image. L'image précédente de la même source
    // reste visible pendant le scrub, comme IINA.
    let keep_previous = ui
        .shown_key
        .as_ref()
        .is_some_and(|shown| shown.source == source);
    if !keep_previous {
        ui.shown_key = None;
    }
    drop(ui);
    let k = app.get_k();
    app.set_seek_hover_thumb_w(display_w_pt * k);
    app.set_seek_hover_thumb_h(display_h_pt * k);
    if !keep_previous {
        app.set_seek_hover_thumb_ready(false);
    }
    bubble_width_pt
}

/// Draine les réponses du thread miniatures (minuterie
/// 16 ms) : image publiée si elle vise encore le survol
/// courant, mise en cache si le réglage l'autorise,
/// échec = bulle repliée sans bruit.
fn poll_seek_thumbnails(
    app: &App,
    ui: &Rc<RefCell<SeekThumbUi>>,
    prefs: &Rc<RefCell<Preferences>>,
) {
    use pandia_neuf::seek_thumbnails as thumbs;
    let responses: Vec<thumbs::ThumbResponse> = {
        let ui = ui.borrow();
        let Some(rx) = ui.rx.as_ref() else { return };
        let mut out = Vec::new();
        while let Ok(response) = rx.try_recv() {
            out.push(response);
            if out.len() >= 8 {
                break;
            }
        }
        out
    };
    if responses.is_empty() {
        return;
    }
    let settings = thumbnail_settings(&prefs.borrow());
    for response in responses {
        match response {
            thumbs::ThumbResponse::Ready(image) => {
                let publish = {
                    let mut ui = ui.borrow_mut();
                    ui.failures.record_success(&image.key.source);
                    if ui.pending_key.as_ref() == Some(&image.key) {
                        ui.pending_key = None;
                    }
                    if ui.source == image.key.source {
                        ui.aspect = image.aspect_h_over_w();
                    }
                    if settings.cache {
                        ui.cache.insert(image.clone());
                    }
                    let publish = ui.hover_key.as_ref() == Some(&image.key)
                        && settings.enabled;
                    if publish {
                        ui.shown_key = Some(image.key.clone());
                    }
                    publish
                };
                if publish {
                    publish_seek_thumb(app, &image, settings);
                }
            }
            thumbs::ThumbResponse::Failed(key) => {
                let collapse = {
                    let mut ui = ui.borrow_mut();
                    ui.failures.record_failure(&key);
                    if ui.pending_key.as_ref() == Some(&key) {
                        ui.pending_key = None;
                    }
                    // Échec du pas survolé : l'image
                    // précédente de la même source reste
                    // affichée, jamais de flash vide ; on
                    // ne replie que sans image à montrer.
                    let keep_previous = ui.shown_key.as_ref().is_some_and(
                        |shown| shown.source == key.source && shown != &key);
                    let collapse = ui.hover_key.as_ref() == Some(&key)
                        && !keep_previous;
                    if collapse {
                        ui.shown_key = None;
                    }
                    collapse
                };
                if collapse {
                    collapse_seek_thumb(app);
                }
            }
        }
    }
}

/// OSD enrichi façon IINA : libellé + barre de progression
/// typée, seulement si la catégorie est activée. La barre
/// est liée au libellé exact : une notice ordinaire qui
/// remplace le message ne garde jamais une barre périmée.
fn show_osd_progress(app:&App,prefs:&Rc<RefCell<Preferences>>,cat:pandia_neuf::osd_settings::OsdCategory,label:String,fraction:Option<f64>)->bool{
    if !osd_settings(&prefs.borrow()).should_show(cat) { return false; }
    app.set_osd_tick(-1.0); app.set_osd_muted(false);
    app.set_osd_generation(app.get_osd_generation().wrapping_add(1));
    app.set_osd_progress_label(label.clone().into());
    app.set_osd_progress(fraction.map(|f|f.clamp(0.0,1.0) as f32).unwrap_or(-1.0));
    app.set_notice(label.into());
    true
}
fn max_volume(prefs:&Rc<RefCell<Preferences>>)->f64{
    let m=pref_num(&prefs.borrow(),"audio.max_volume",130.0);
    if m.is_finite() { m.clamp(50.0,200.0) } else { 130.0 }
}
fn show_volume_osd(app:&App,prefs:&Rc<RefCell<Preferences>>,volume:f64,muted:bool){
    let max=max_volume(prefs); let volume=volume.clamp(0.0,max);
    let label=if app.get_lang_en() {
        if muted { format!("Muted · volume {}%",volume.round() as i64) } else { format!("Volume: {}%",volume.round() as i64) }
    } else if muted { format!("Son coupé · volume {} %",volume.round() as i64) } else { format!("Volume : {} %",volume.round() as i64) };
    if show_osd_progress(app,prefs,pandia_neuf::osd_settings::OsdCategory::Volume,label,
        pandia_neuf::osd_settings::volume_fraction(volume,max)) {
        app.set_osd_tick(if max>100.0 {(100.0/max) as f32} else {-1.0});
        app.set_osd_muted(muted);
    }
}
fn show_speed_osd(app:&App,prefs:&Rc<RefCell<Preferences>>,speed:f64){
    if show_osd_progress(app,prefs,pandia_neuf::osd_settings::OsdCategory::Speed,
        if app.get_lang_en() {
            format!("Speed: {}×",pandia_neuf::menus::fr_number(speed).replace(',', "."))
        } else {
            format!("Vitesse : {}×",pandia_neuf::menus::fr_number(speed))
        },
        pandia_neuf::osd_settings::speed_fraction(speed)) {
        app.set_osd_tick(1.0/3.0);
    }
}

/// État OSD capture actionnable (screenshot.rs) : une seule
/// capture annoncée à la fois, génération croissante pour
/// qu'une écriture lente ne remplace jamais une capture plus
/// récente.
type ScreenshotState =
    Rc<RefCell<Option<pandia_neuf::screenshot::ScreenshotActions>>>;

/// Événements capture hors thread interface : réservation du
/// chemin (dossier possiblement réseau) et attente d'écriture
/// libmpv se font en arrière-plan, la commande libmpv et la
/// publication OSD reviennent sur le thread UI par minuterie.
enum ScreenshotEvent {
    Prepared {
        generation: u64,
        path: std::path::PathBuf,
        reserved: pandia_neuf::trash::FileIdentity,
        format: pandia_neuf::screenshot::ScreenshotFormat,
        lang_en: bool,
    },
    Ready {
        generation: u64,
        path: std::path::PathBuf,
        identity: pandia_neuf::trash::FileIdentity,
        lang_en: bool,
    },
    Failed {
        generation: u64,
        message: String,
        placeholder: Option<(
            std::path::PathBuf,
            pandia_neuf::trash::FileIdentity,
        )>,
        lang_en: bool,
    },
}

fn clear_screenshot_actions(app: &App, state: &ScreenshotState) {
    *state.borrow_mut() = None;
    app.set_screenshot_actions_open(false);
    app.set_screenshot_focus(-1);
}

/// Lance une capture façon IINA : chemin unique réservé hors
/// interface, puis `screenshot-to-file` sous-titres compris
/// (même contenu que l'ancien `screenshot`), écriture prouvée
/// avant l'OSD Révéler/Éditer/Supprimer.
fn take_screenshot(
    app: &App,
    prefs: &Rc<RefCell<Preferences>>,
    generation: &Rc<std::cell::Cell<u64>>,
    tx: &std::sync::mpsc::Sender<ScreenshotEvent>,
) {
    let lang_en = app.get_lang_en();
    if !app.get_has_media() {
        app.set_notice(if lang_en {
            "No media to screenshot".into()
        } else {
            "Aucun média à capturer".into()
        });
        return;
    }
    let next = generation.get().wrapping_add(1).max(1);
    generation.set(next);
    let (folder, format) = {
        let pr = prefs.borrow();
        (
            pref_text(&pr, "general.screenshot_folder"),
            pandia_neuf::screenshot::ScreenshotFormat::from_choice(
                pref_choice(&pr, "video.screenshot_format"),
            ),
        )
    };
    let title = app.get_media_title().to_string();
    app.set_notice(if lang_en {
        "Taking screenshot…".into()
    } else {
        "Capture en cours…".into()
    });
    let tx = tx.clone();
    std::thread::spawn(move || {
        let current_dir = std::env::current_dir()
            .unwrap_or_else(|_| Settings::data_dir());
        let dir = pandia_neuf::screenshot::screenshot_dir(
            &folder,
            &current_dir,
        );
        // Unique court : `create_new` + séquence de
        // collision protègent déjà contre tout écrasement,
        // un long identifiant ne ferait qu'allonger le
        // chemin complet.
        let unique = format!(
            "{}-{}",
            next,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() % 1_000_000)
                .unwrap_or(0)
        );
        let event = match pandia_neuf::screenshot::reserve_screenshot_path_with_identity(
            &dir, &title, format, &unique,
        ) {
            Ok((path, reserved)) => ScreenshotEvent::Prepared {
                generation: next,
                path,
                reserved,
                format,
                lang_en,
            },
            Err(e) => ScreenshotEvent::Failed {
                generation: next,
                message: format!(
                    "Capture impossible dans le dossier choisi : {e}"
                ),
                placeholder: None,
                lang_en,
            },
        };
        let _ = tx.send(event);
    });
}

/// Sauvegarde des préférences sur instantané possédé :
/// l'emprunt ne traverse jamais l'E/S disque.
fn save_prefs(prefs: &Rc<RefCell<Preferences>>) {
    let snapshot = prefs.borrow().clone();
    let _ = snapshot.save_to(&Settings::data_dir().join("preferences.txt"));
}

/// Largeur logique de la fenêtre (physique / DPI Slint,
/// jamais remultipliée) pour le plafond 90 % du glisser.
fn window_logical_w(app: &App) -> f32 {
    app.window().size().width as f32 / app.window().scale_factor().max(0.1)
}

/// État des deux sidebars simultanées lu sur l'interface
/// (modèle pur `layout::DualPanels`) : emplacement
/// Playlist/Chapitres/Historique (1, onglets façon
/// Nami), emplacement réglages rapides (2), focus
/// clavier. L'ancien panneau historique séparé (3),
/// inouvrable, est purgé.
fn dual_panels(app: &App) -> pandia_neuf::layout::DualPanels {
    pandia_neuf::layout::DualPanels {
        playlist_open: app.get_playlist_open(),
        settings_panel: app.get_settings_panel(),
        focus: app.get_panel_focus(),
    }
}

fn apply_dual_panels(
    app: &App,
    state: pandia_neuf::layout::DualPanels,
) {
    app.set_playlist_open(state.playlist_open);
    app.set_settings_panel(state.settings_panel);
    app.set_panel_focus(state.focus);
}

/// Ouvre un panneau dans son emplacement sans fermer
/// l'autre famille (deux sidebars simultanées façon IINA),
/// onglet posé, focus au panneau ouvert.
fn open_panel(app: &App, panel: i32, tab: i32) {
    apply_dual_panels(app, dual_panels(app).open(panel));
    match panel {
        1 => app.set_playlist_tab(tab),
        2 => app.set_settings_tab(tab),
        _ => {}
    }
}

/// Bascule un panneau : ouvert = fermé lui seul, fermé =
/// ouvert à l'onglet donné sans toucher l'autre famille.
fn toggle_panel(app: &App, panel: i32, tab: i32) {
    if dual_panels(app).is_open(panel) {
        apply_dual_panels(app, dual_panels(app).close(panel));
    } else {
        open_panel(app, panel, tab);
    }
}

fn close_panel_slot(app: &App, panel: i32) {
    apply_dual_panels(app, dual_panels(app).close(panel));
}

fn close_all_panels(app: &App) {
    apply_dual_panels(app, dual_panels(app).close_all());
}

fn any_panel_open(app: &App) -> bool {
    dual_panels(app).any_open()
}

/// Panneau focalisé et son onglet, pour le clavier et les
/// menus qui visent un seul panneau à la fois.
fn focused_panel(app: &App) -> (i32, i32) {
    let focus = app.get_panel_focus();
    let tab = match focus {
        1 => app.get_playlist_tab(),
        2 => app.get_settings_tab(),
        _ => 0,
    };
    (focus, tab)
}

/// Onglet Historique de la sidebar
/// playlist/chapitres/historique affiché (façon Nami) :
/// seule surface sidebar de l'historique, la fenêtre
/// séparée Ctrl+H restant distincte.
fn history_sidebar_open(app: &App) -> bool {
    app.get_playlist_open() && app.get_playlist_tab() == 2
}

/// Emplacements géométriques des sidebars ouvertes pour
/// `layout::dual_sidebar_layout` : playlist exclue quand
/// elle est la liste musique dépliée pleine largeur sous
/// le carré, réglages comptés même en musique.
fn sidebar_slots(
    app: &App,
) -> (
    Option<pandia_neuf::layout::SidebarSlot>,
    Option<pandia_neuf::layout::SidebarSlot>,
) {
    use pandia_neuf::layout::SidebarSlot;
    let playlist = (app.get_playlist_open() && !app.get_music_mode())
        .then(|| SidebarSlot {
            left: app.get_sidebar_playlist_left(),
            setting: app.get_sidebar_playlist_w(),
        });
    let settings = (app.get_settings_panel() != 0).then(|| SidebarSlot {
        left: app.get_sidebar_settings_left(),
        setting: app.get_sidebar_w(),
    });
    (playlist, settings)
}

fn dual_sidebar_geometry(
    app: &App,
    window_w: f32,
    k: f32,
) -> pandia_neuf::layout::DualSidebarLayout {
    let (playlist, settings) = sidebar_slots(app);
    pandia_neuf::layout::dual_sidebar_layout(
        window_w, k, playlist, settings)
}


fn set_sidebar_family_width(app: &App, panel: i32, width: f32) {
    if panel == 1 {
        app.set_sidebar_playlist_w(width);
    } else {
        app.set_sidebar_w(width);
    }
}

fn sidebar_family_left(app: &App, panel: i32) -> bool {
    if panel == 1 {
        app.get_sidebar_playlist_left()
    } else {
        app.get_sidebar_settings_left()
    }
}

/// Largeur affichée de l'autre sidebar ouverte (0 fermée),
/// pour le plafond du glisser : le total des deux ne
/// dépasse jamais 90 % de la fenêtre.
fn other_sidebar_display(app: &App, panel: i32, window_w: f32) -> f32 {
    let geometry = dual_sidebar_geometry(app, window_w, app.get_k());
    if panel == 1 {
        geometry.settings_w
    } else {
        geometry.playlist_w
    }
}

/// Applique et persiste une largeur de sidebar issue du
/// glisser ou du double-clic, par famille (1 playlist,
/// 2 réglages) : réglage propre à la famille, affichage
/// immédiat, écriture disque une seule fois par geste
/// (jamais par pixel).
fn persist_sidebar_width(
    app: &App,
    prefs: &Rc<RefCell<Preferences>>,
    panel: i32,
    width: f32,
) {
    let width = pandia_neuf::layout::sidebar_width(width);
    let kind = pandia_neuf::layout::sidebar_kind(panel);
    match kind {
        pandia_neuf::layout::SidebarKind::PlaylistChapters => {
            app.set_sidebar_playlist_w(width)
        }
        pandia_neuf::layout::SidebarKind::Settings => {
            app.set_sidebar_w(width)
        }
    }
    let id = pandia_neuf::layout::sidebar_width_pref_id(kind);
    if let Some(f) = prefs.borrow_mut().field_mut(id) {
        f.set_number(width as f64);
    }
    save_prefs(prefs);
}

/// Hauteur logique de la fenêtre, même conversion que
/// `window_logical_w`.
fn window_logical_h(app: &App) -> f32 {
    app.window().size().height as f32 / app.window().scale_factor().max(0.1)
}

/// Position de la barre OSC flottante pour un delta de
/// glisser, modèle pur `layout::osc_drag_position_snapped`
/// (centre, bord bas, aimants tenus pour les repères) :
/// zone vidéo restante (sidebar ouverte comprise, liste
/// musique dépliée pleine largeur exclue par l'appelant),
/// largeur/hauteur affichées de la barre. Aucun emprunt ne
/// traverse : valeurs possédées lues sur l'interface.
fn osc_dragged_position(
    app: &App,
    start: (f32, f32),
    delta_x: f32,
    delta_y: f32,
) -> (f32, f32, bool, bool) {
    let window_w = window_logical_w(app);
    let zone_w =
        dual_sidebar_geometry(app, window_w, app.get_k()).video_w;
    let osc_w = (460.0 * app.get_k()).min((zone_w - 32.0).max(0.0)).max(0.0);
    let osc_h = pandia_neuf::layout::chrome_density(app.get_compact_interface())
        .osc_float_h
        * app.get_k();
    pandia_neuf::layout::osc_drag_position_snapped(
        start.0,
        start.1,
        delta_x,
        delta_y,
        zone_w,
        window_logical_h(app),
        osc_w,
        osc_h,
        app.get_k(),
    )
}

/// Applique et persiste une position de barre flottante
/// issue du glisser ou du double-clic : réglages
/// `interface.osc_center_x` / `osc_bottom_y` en pourcents,
/// affichage immédiat, écriture disque une seule fois par
/// geste et seulement si la position change.
fn persist_osc_position(
    app: &App,
    prefs: &Rc<RefCell<Preferences>>,
    position: (f32, f32),
) {
    let position = pandia_neuf::layout::osc_position_sanitized(position.0, position.1);
    app.set_osc_center_frac(position.0);
    app.set_osc_bottom_frac(position.1);
    // Dixième de pourcent : la relecture des réglages
    // replace la barre à ~1 px près, jamais un saut visible.
    let center_pct = (position.0 * 1000.0).round() / 10.0;
    let bottom_pct = (position.1 * 1000.0).round() / 10.0;
    let current_center = pref_num(&prefs.borrow(), "interface.osc_center_x", 50.0);
    let current_bottom = pref_num(&prefs.borrow(), "interface.osc_bottom_y", 90.0);
    if (current_center - center_pct as f64).abs() < 0.05
        && (current_bottom - bottom_pct as f64).abs() < 0.05
    {
        return;
    }
    {
        let mut pr = prefs.borrow_mut();
        if let Some(f) = pr.field_mut("interface.osc_center_x") {
            f.set_number(center_pct as f64);
        }
        if let Some(f) = pr.field_mut("interface.osc_bottom_y") {
            f.set_number(bottom_pct as f64);
        }
    }
    save_prefs(prefs);
}

/// Persiste une hauteur de playlist musique issue du
/// glisser, du double-clic ou du curseur accessible :
/// réglage `interface.music_playlist_height`, affichage du
/// curseur accessible immédiat, écriture disque une seule
/// fois par geste et seulement si la valeur change.
fn persist_music_playlist_height(
    app: &App,
    prefs: &Rc<RefCell<Preferences>>,
    height: f32,
) {
    let height = pandia_neuf::music_mode::playlist_height(height);
    app.set_music_list_h(height);
    let current = pref_num(&prefs.borrow(), "interface.music_playlist_height", 300.0);
    if (current - height as f64).abs() < 0.5 {
        return;
    }
    if let Some(f) = prefs.borrow_mut().field_mut("interface.music_playlist_height") {
        f.set_number(height as f64);
    }
    save_prefs(prefs);
}

/// Applique le résultat d'un geste de hauteur playlist
/// (music_mode.rs) : masquage automatique = panneau fermé
/// d'abord (sinon la réconciliation de la minuterie
/// rouvrirait la liste), persistance si le geste change la
/// préférence, transition fenêtre, signal « relâcher
/// masquerait » sur la prise. Aucun emprunt ne traverse un
/// appel interface : le résultat est possédé.
#[allow(clippy::too_many_arguments)]
fn apply_music_list_result(
    app: &App,
    music: &Rc<RefCell<pandia_neuf::music_mode::MusicMode>>,
    prefs: &Rc<RefCell<Preferences>>,
    result: pandia_neuf::music_mode::PlaylistHeightResult,
    user_always_on_top: bool,
    lock: &Rc<std::cell::Cell<pandia_neuf::aspect_lock::AspectLock>>,
) {
    app.set_music_list_would_hide(result.would_hide);
    if result.close_panel {
        close_panel_slot(app, 1);
    }
    if let Some(height) = result.persist {
        persist_music_playlist_height(app, prefs, height);
    }
    if result.transition.action != pandia_neuf::music_mode::WindowAction::None
        || result.transition.notice.is_some()
    {
        apply_music_transition(app, music, result.transition, user_always_on_top, lock);
    }
}

/// Applique un choix Audio > Périphérique de sortie :
/// libmpv d'abord (`audio-device`, effet immédiat), puis
/// persistance dans le réglage existant
/// `audio.output_device` (même valeur, donc Réglages et
/// prochain lancement cohérents), puis notice OSD.
///
/// Périphérique disparu entre l'ouverture du menu et le
/// clic (liste relue ici) : message clair, rien tenté.
/// Refus libmpv : précédent réappliqué puis relu
/// (logique pure `audio_devices::apply_with_verified_rollback`) ;
/// retour arrière vérifié ou échoué, rien n'est persisté
/// dans les deux cas, et l'échec du retour arrière est dit
/// comme un état incohérent, jamais masqué. Sans libmpv,
/// le choix est seulement persisté et la notice le dit
/// honnêtement.
fn apply_audio_device(
    app: &App,
    player: &Rc<RefCell<Option<Mpv>>>,
    prefs: &Rc<RefCell<Preferences>>,
    name: &str,
    label: &str,
) {
    use pandia_neuf::audio_devices::{
        apply_with_verified_rollback, device_still_present, parse_audio_devices,
        preference_value, refusal_notice, AUTO_DEVICE,
    };
    let player_ref = player.borrow();
    if let Some(m) = player_ref.as_ref() {
        if name != AUTO_DEVICE {
            match m.get_node_maps("audio-device-list") {
                Some(maps) => {
                    let fresh = parse_audio_devices(&maps);
                    if !device_still_present(&fresh, name) {
                        app.set_notice(if app.get_lang_en() {
                            format!(
                                "Device not found, it may have been unplugged: {label}. Nothing was changed.")
                        } else {
                            format!(
                                "Périphérique introuvable, il a peut-être été débranché : {label}. Rien n'a été changé.")
                        }.into());
                        return;
                    }
                }
                // Liste illisible au clic : on ne conclut pas
                // à un débranchement, l'application vérifiée
                // ci-dessous (relecture + retour arrière)
                // reste la protection.
                None => eprintln!(
                    "[pandia-neuf] audio-device-list illisible au clic, application vérifiée seule"
                ),
            }
        }
        let previous = m.get_string("audio-device");
        let outcome = apply_with_verified_rollback(
            name,
            previous.as_deref(),
            |value| m.set_string("audio-device", value),
            || m.get_string("audio-device"),
        );
        if !outcome.should_persist() {
            eprintln!(
                "[pandia-neuf] périphérique audio refusé ({label}) : {outcome:?}, rien persisté"
            );
            if let Some(notice) = refusal_notice(label, &outcome) {
                app.set_notice(notice.into());
            }
            return;
        }
    }
    let libmpv_present = player_ref.is_some();
    drop(player_ref);
    {
        let mut pr = prefs.borrow_mut();
        if let Some(field) = pr.field_mut("audio.output_device") {
            field.set_text(preference_value(name).to_string());
        }
    }
    let snapshot = prefs.borrow().clone();
    match snapshot.save_to(&Settings::data_dir().join("preferences.txt")) {
        Ok(()) if libmpv_present => {
            app.set_notice(if app.get_lang_en() {
                format!("Audio output: {label}")
            } else {
                format!("Sortie audio : {label}")
            }.into());
        }
        Ok(()) => {
            app.set_notice(if app.get_lang_en() {
                format!(
                    "Audio output saved for the next launch: {label}")
            } else {
                format!(
                    "Sortie audio enregistrée pour le prochain lancement : {label}")
            }.into());
        }
        Err(e) if libmpv_present => {
            eprintln!("[pandia-neuf] périphérique audio non sauvegardé : {e}");
            app.set_notice(if app.get_lang_en() {
                format!(
                    "Audio output applied but setting not saved: {label}")
            } else {
                format!(
                    "Sortie audio appliquée mais réglage non sauvegardé : {label}")
            }.into());
        }
        Err(e) => {
            eprintln!("[pandia-neuf] périphérique audio non sauvegardé : {e}");
            app.set_notice(video_notice(
                "Réglage de sortie audio non sauvegardé",
                "Audio output setting not saved",
                app.get_lang_en()).into());
        }
    }
}

// --- Choix de pistes par fichier (façon IINA) ---
// Choix explicite mémorisé dans track-choices.txt, réappliqué
// après chargement ; il gagne sur alang/slang. Sans choix
// mémorisé, les langues préférées décident ; sans langue
// préférée présente, on ne touche pas au défaut du fichier.
use pandia_neuf::tracks::{AvailableTrack, SavedTrack, TrackChoices, TrackKind};

fn read_available_tracks(m: &Mpv, kind: TrackKind) -> Vec<AvailableTrack> {
    let n = m.get_i64("track-list/count").unwrap_or(0).clamp(0, 512);
    let mut out = Vec::new();
    for i in 0..n {
        if m.get_string(&format!("track-list/{i}/type")).as_deref() != Some(kind.mpv_type()) {
            continue;
        }
        let Some(id) = m.get_i64(&format!("track-list/{i}/id")).filter(|id| *id > 0) else {
            continue;
        };
        let yes = |name: &str| {
            m.get_string(&format!("track-list/{i}/{name}")).as_deref() == Some("yes")
        };
        out.push(AvailableTrack {
            id,
            lang: m.get_string(&format!("track-list/{i}/lang")),
            title: m.get_string(&format!("track-list/{i}/title")),
            external_filename: m.get_string(&format!("track-list/{i}/external-filename")),
            is_default: yes("default"),
            is_forced: yes("forced"),
        });
    }
    out
}

fn save_track_choice(
    store: &Rc<RefCell<TrackChoices>>,
    path: &str,
    kind: TrackKind,
    choice: Option<SavedTrack>,
) {
    if path.is_empty() {
        return;
    }
    // Relecture disque avant écriture : les choix d'une
    // autre fenêtre ouverte ne sont pas écrasés.
    let mut fresh = TrackChoices::load_from(&TrackChoices::file());
    fresh.set(path, kind, choice);
    let snapshot = {
        let mut s = store.borrow_mut();
        *s = fresh;
        s.clone()
    };
    if let Err(e) = snapshot.save_to(&TrackChoices::file()) {
        eprintln!("[pandia-neuf] choix de piste non sauvegardé : {e}");
    }
}

/// Capture la sélection courante libmpv comme choix explicite
/// (après cycle ou ajout externe, où l'id n'est pas connu
/// d'avance). Aucune piste sélectionnée = « aucune » explicite.
fn capture_selected_track(
    m: &Mpv,
    store: &Rc<RefCell<TrackChoices>>,
    path: &str,
    kind: TrackKind,
) {
    let available = read_available_tracks(m, kind);
    // Illisible ou id absent de track-list : ne rien
    // mémoriser (jamais un faux « aucune » explicite).
    let raw = m.get_string(kind.mpv_property());
    let choice = match raw.as_deref() {
        Some("no") => None,
        Some(v) => match v.parse::<i64>() {
            Ok(id) if id > 0 => match available.iter().position(|t| t.id == id)
                .and_then(|ordinal| SavedTrack::capture(&available, ordinal)) {
                Some(saved) => Some(saved),
                None => return,
            },
            _ => return,
        },
        None => return,
    };
    save_track_choice(store, path, kind, choice);
}

/// Ajoute des sous-titres externes déposés : le premier
/// accepté est sélectionné, les suivants restent en réserve
/// dans la liste des pistes. Rend le nombre ajouté. Le choix
/// est mémorisé pour ce fichier, comme un ajout par menu.
fn add_subtitle_files(
    m: &Mpv,
    store: &Rc<RefCell<TrackChoices>>,
    path: &str,
    subtitles: &[String],
) -> usize {
    // Déjà chargé : resélectionner, jamais empiler un doublon.
    let existing: Vec<(i64, String)> =
        read_available_tracks(m, TrackKind::Subtitle).into_iter()
            .filter_map(|t| t.external_filename.map(|ext| (t.id, ext)))
            .collect();
    let mut added = 0usize;
    for sub in subtitles {
        if let Some(id) =
            pandia_neuf::launch::existing_subtitle_id(&existing, sub)
        {
            if added == 0
                && m.command(&["set", "sid", &id.to_string()]) >= 0
            {
                added += 1;
            }
            continue;
        }
        let flag = if added == 0 { "select" } else { "cached" };
        if m.command(&["sub-add", sub, flag]) >= 0 {
            added += 1;
        } else {
            eprintln!("[pandia-neuf] sous-titre déposé refusé : {sub}");
        }
    }
    if added > 0 && !path.is_empty() {
        capture_selected_track(m, store, path, TrackKind::Subtitle);
    }
    added
}

/// Retire le choix mémorisé d'un emplacement (retour au
/// comportement par défaut, pas « aucune piste ») :
/// même relecture disque que `save_track_choice`, pour
/// ne pas écraser les choix d'une autre fenêtre.
/// `true` si un choix existait.
fn clear_track_choice(
    store: &Rc<RefCell<TrackChoices>>,
    path: &str,
    kind: TrackKind,
) -> bool {
    if path.is_empty() {
        return false;
    }
    let mut fresh = TrackChoices::load_from(&TrackChoices::file());
    let existed = fresh.clear_slot(path, kind);
    let snapshot = {
        let mut s = store.borrow_mut();
        *s = fresh;
        s.clone()
    };
    if existed {
        if let Err(e) = snapshot.save_to(&TrackChoices::file()) {
            eprintln!("[pandia-neuf] retrait de choix non sauvegardé : {e}");
        }
    }
    existed
}

/// État sous-titres d'une ligne playlist, capturé à
/// l'ouverture du menu contextuel (scan du dossier une
/// seule fois, porté par la cible ; le refresh du menu
/// réutilise cette capture, jamais de re-scan). Flux,
/// audio seul, non-vidéo, réseau (UNC ou lettre mappée)
/// et absent sont grisés avec raison, sans aucun scan :
/// seul un dossier local de vidéo lisible est scanné,
/// borné (`launch::scan_associated_subtitles`).
/// Blocage sous-titres d'une ligne, sans aucun scan
/// (partagé capture à l'ouverture / revérification au
/// dispatch de l'ajout manuel).
fn subtitle_block_of(
    path: &str,
    missing: bool,
) -> Option<pandia_neuf::context_menu::SubtitleBlock> {
    use pandia_neuf::context_menu::SubtitleBlock;
    let p = std::path::Path::new(path);
    if pandia_neuf::launch::is_stream_url(path) {
        Some(SubtitleBlock::Stream)
    } else if pandia_neuf::launch::is_audio_path(p) {
        Some(SubtitleBlock::AudioOnly)
    } else if !pandia_neuf::launch::is_media_path(p) {
        Some(SubtitleBlock::NotVideo)
    } else if pandia_neuf::launch::is_network_path(path, drive_is_remote) {
        Some(SubtitleBlock::Network)
    } else if missing {
        Some(SubtitleBlock::Missing)
    } else {
        None
    }
}

fn capture_row_subtitles(
    path: &str,
    missing: bool,
) -> pandia_neuf::context_menu::RowSubtitles {
    use pandia_neuf::context_menu::{RowSubtitles, SubtitleBlock};
    // Association mémorisée relue sur disque : une autre
    // fenêtre a pu la poser entre-temps.
    let memorized = TrackChoices::load_from(&TrackChoices::file())
        .saved_external(path, TrackKind::Subtitle);
    let p = std::path::Path::new(path);
    let block = subtitle_block_of(path, missing);
    if let Some(block) = block {
        return RowSubtitles {
            associated: Vec::new(),
            memorized,
            block: Some(block),
            truncated: false,
        };
    }
    let (associated, truncated) =
        pandia_neuf::launch::scan_associated_subtitles(p);
    RowSubtitles {
        block: associated.is_empty().then_some(SubtitleBlock::NoneFound),
        associated,
        memorized,
        truncated,
    }
}

/// Associe un fichier de sous-titres à un film de la
/// playlist (menu contextuel §6) : film en cours =
/// ajout + sélection immédiats par le flux existant
/// (dédoublonné, choix mémorisé) ; autre film =
/// association en attente mémorisée pour CE film, sans
/// interrompre la lecture, appliquée à sa lecture par
/// `apply_track_choices` (externe ré-ajouté). Rend la
/// notice à afficher, honnête dans les deux cas.
fn associate_row_subtitle(
    player: &Rc<RefCell<Option<Mpv>>>,
    store: &Rc<RefCell<TrackChoices>>,
    is_current: bool,
    film_path: &str,
    subtitle: &str,
    lang_en: bool,
) -> String {
    let name = std::path::Path::new(subtitle)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| subtitle.to_string());
    if is_current {
        if let Some(m) = player.borrow().as_ref() {
            if add_subtitle_files(
                m, store, film_path, &[subtitle.to_string()]) > 0
            {
                return if lang_en {
                    format!("Subtitles added: {name}")
                } else {
                    format!("Sous-titres ajoutés : {name}")
                };
            }
            return if lang_en {
                format!("Subtitle file refused: {name}")
            } else {
                format!("Fichier de sous-titres refusé : {name}")
            };
        }
    }
    save_track_choice(
        store,
        film_path,
        TrackKind::Subtitle,
        Some(SavedTrack::pending_external(subtitle)),
    );
    if lang_en {
        format!("Subtitles linked to this film: {name} (used when it plays)")
    } else {
        format!(
            "Sous-titre associé à ce film : {name} (utilisé à sa lecture)")
    }
}

/// Une option mpv avancée explicite `alang=…`/`slang=…`
/// gagne sur le panneau (elle est émise après dans mpv).
fn advanced_language_override(options: &str, key: &str) -> Option<Vec<String>> {
    options.lines().filter_map(|line| {
        let (k, v) = line.split_once('=')?;
        if k.trim() == key { Some(preferred_languages(v)) } else { None }
    }).last()
}

fn preferred_languages(text: &str) -> Vec<String> {
    text.split([',', ';', ' ', '\t'])
        .map(|t| t.trim().to_ascii_lowercase())
        .filter(|t| !t.is_empty())
        .collect()
}

/// Réapplique audio/sous-titres/secondaire pour ce fichier.
/// Une piste externe mémorisée absente est ré-ajoutée si le
/// fichier externe existe encore.
fn apply_track_choices(
    m: &Mpv,
    choices: Option<pandia_neuf::tracks::FileTrackChoices>,
    audio_preferred: &[String],
    subtitle_preferred: &[String],
) {
    for (kind, preferred) in [
        (TrackKind::Audio, audio_preferred),
        (TrackKind::Subtitle, subtitle_preferred),
        (TrackKind::SecondarySubtitle, subtitle_preferred),
    ] {
        let saved = choices.as_ref().map(|c| c.slot(kind).clone()).unwrap_or(None);
        let available = read_available_tracks(m, kind);
        // Externe mémorisée disparue : ré-ajout avant décision.
        if pandia_neuf::tracks::resolve_saved(&saved, &available).is_none() {
            if let Some(Some(track)) = &saved {
                if let Some(ext) = &track.external_filename {
                    if std::path::Path::new(ext).exists() {
                        let (command, flag) = match kind {
                            TrackKind::Audio => ("audio-add", "select"),
                            TrackKind::Subtitle => ("sub-add", "select"),
                            TrackKind::SecondarySubtitle => ("sub-add", "cached"),
                        };
                        let rc = m.command(&[command, ext, flag]);
                        if rc < 0 {
                            eprintln!("[pandia-neuf] {command} refusé (rc={rc}) : {ext}");
                        }
                    }
                }
            }
        }
        let available = read_available_tracks(m, kind);
        // La secondaire ne suit pas les langues préférées
        // toute seule : seul un choix explicite l'active.
        let decision = if kind == TrackKind::SecondarySubtitle {
            pandia_neuf::tracks::resolve_saved(&saved, &available)
        } else {
            pandia_neuf::tracks::decide(&saved, preferred, &available)
        };
        if let Some(choice) = decision {
            // Jamais la même piste en principale et secondaire.
            let choice = if kind == TrackKind::SecondarySubtitle {
                match choice {
                    Some(id) if m.get_string("sid")
                        .and_then(|v| v.parse::<i64>().ok()) == Some(id) => Some(None),
                    other => Some(other),
                }
            } else { Some(choice) };
            if let Some(choice) = choice {
                let value = choice.map(|id| id.to_string()).unwrap_or_else(|| "no".into());
                let rc = m.command(&["set", kind.mpv_property(), &value]);
                if rc < 0 {
                    eprintln!("[pandia-neuf] set {}={value} refusé (rc={rc})",
                        kind.mpv_property());
                }
            }
        }
    }
}

/// Sélection depuis un sous-menu pistes : `n` est le rang
/// 1-based dans le menu, l'identifiant libmpv réel est lu
/// dans track-list (jamais supposé égal au rang), puis le
/// choix explicite est mémorisé pour ce fichier.
fn select_track_menu(
    player: &Rc<RefCell<Option<Mpv>>>,
    store: &Rc<RefCell<TrackChoices>>,
    current_path: &Rc<RefCell<String>>,
    kind: TrackKind,
    n: usize,
) {
    let available = {
        let player_ref = player.borrow();
        match player_ref.as_ref() {
            Some(m) => read_available_tracks(m, kind),
            None => return,
        }
    };
    let Some(track) = available.get(n.saturating_sub(1)) else { return };
    let Some(saved) = SavedTrack::capture(&available, n - 1) else { return };
    let id = track.id;
    let rc = {
        let player_ref = player.borrow();
        match player_ref.as_ref() {
            Some(m) => m.command(&["set", kind.mpv_property(), &id.to_string()]),
            None => -1,
        }
    };
    if rc >= 0 {
        save_track_choice(store, current_path.borrow().as_str(), kind, Some(saved));
    }
}

/// Publication unique de la palette : thème choisi,
/// Système Windows vivant, et contraste élevé Windows
/// qui prime sur les deux (accessibilité). Chaque
/// fenêtre Slint a sa propre instance de global, donc
/// toutes passent par ici ou par `copy_palette`.
fn publish_palette(
    palette: &Palette,
    theme: pandia_neuf::theme::EffectiveTheme,
) {
    use pandia_neuf::theme::EffectiveTheme;
    let rgb = |value: u32| slint::Color::from_rgb_u8(
        (value >> 16) as u8, (value >> 8) as u8, value as u8);
    match theme {
        EffectiveTheme::Light => {
            palette.set_light(true);
            palette.set_high_contrast(false);
        }
        EffectiveTheme::Dark => {
            palette.set_light(false);
            palette.set_high_contrast(false);
        }
        EffectiveTheme::HighContrast(colors) => {
            palette.set_hc_window(rgb(colors.window));
            palette.set_hc_window_text(rgb(colors.window_text));
            palette.set_hc_highlight(rgb(colors.highlight));
            palette.set_hc_highlight_text(rgb(colors.highlight_text));
            palette.set_hc_hotlight(rgb(colors.hotlight));
            palette.set_hc_gray_text(rgb(colors.gray_text));
            palette.set_high_contrast(true);
        }
    }
}

fn copy_palette(from: &Palette, to: &Palette) {
    to.set_light(from.get_light());
    to.set_hc_window(from.get_hc_window());
    to.set_hc_window_text(from.get_hc_window_text());
    to.set_hc_highlight(from.get_hc_highlight());
    to.set_hc_highlight_text(from.get_hc_highlight_text());
    to.set_hc_hotlight(from.get_hc_hotlight());
    to.set_hc_gray_text(from.get_hc_gray_text());
    to.set_high_contrast(from.get_high_contrast());
}

fn current_theme(choice: usize) -> pandia_neuf::theme::EffectiveTheme {
    pandia_neuf::theme::effective_theme(
        choice,
        pandia_neuf::theme::system_light(),
        pandia_neuf::theme::system_high_contrast(),
    )
}

fn apply_preferences(app:&App, prefs:&Rc<RefCell<Preferences>>, player:&Rc<RefCell<Option<Mpv>>>, osc_delay_ms:&Rc<std::cell::Cell<u64>>, shortcuts:&Rc<std::cell::Cell<CustomShortcuts>>) {
    // Instantané possédé complet, emprunt relâché avant le
    // premier set_* / appel libmpv (anti-réentrance).
    let (animations, theme, show_title, osc_pos, hide_cursor, lang_en,
         sidebar_w, sidebar_playlist_w,
         sidebar_settings_left, sidebar_playlist_left,
         edge_to_edge, compact_interface, glass, osc_tools,
         history_group_folder,
         osc_delay, osc_center, osc_bottom, sc_specs, props, log, osd_text_size) = {
        let pr = prefs.borrow();
        let log = if pref_bool(&pr,"advanced.logging",false) {
            Settings::data_dir().join("pandia-neuf.log").to_string_lossy().into_owned()
        } else { String::new() };
        (pref_bool(&pr,"interface.animations",true),
         current_theme(pref_choice(&pr,"interface.theme")),
         pref_bool(&pr,"interface.show_title_bar",true),
         pref_choice(&pr,"interface.osc_position") as i32,
         pref_bool(&pr,"interface.hide_cursor",true),
         pref_choice(&pr,"general.language")==2,
         pref_num(&pr,"interface.sidebar_width",360.0) as f32,
         pref_num(&pr,"interface.sidebar_width_playlist",360.0) as f32,
         pref_choice(&pr,pandia_neuf::layout::sidebar_pref_id(
             pandia_neuf::layout::SidebarKind::Settings))==1,
         pref_choice(&pr,pandia_neuf::layout::sidebar_pref_id(
             pandia_neuf::layout::SidebarKind::PlaylistChapters))==1,
         pref_bool(&pr,"interface.edge_to_edge",true),
         pref_bool(&pr,"interface.compact_interface",false),
         pandia_neuf::theme::GlassMaterials {
             osc: pref_bool(&pr,"interface.glass_osc",true),
             osd: pref_bool(&pr,"interface.glass_osd",true),
             sidebar: pref_bool(
                 &pr,"interface.glass_sidebar",true),
         },
         // Barre d'outils OSC personnalisable : modèle
         // pur, absent/illisible = outil affiché.
         pandia_neuf::layout::OscTools::from_options(
             pandia_neuf::layout::OSC_TOOL_PREF_IDS.map(
                 |id| pr.field(id).and_then(|f| f.as_bool()))),
         pref_choice(&pr,"interface.history_grouping")==1,
         (pref_num(&pr,"interface.osc_hide_delay",3.0)*1000.0) as u64,
         pref_num(&pr,"interface.osc_center_x",50.0) as f32 / 100.0,
         pref_num(&pr,"interface.osc_bottom_y",90.0) as f32 / 100.0,
         [pref_text(&pr,"shortcuts.play_pause"),
          pref_text(&pr,"shortcuts.fullscreen"),
          pref_text(&pr,"shortcuts.next"),
          pref_text(&pr,"shortcuts.previous"),
          pref_text(&pr,"shortcuts.chapter_next"),
          pref_text(&pr,"shortcuts.chapter_previous"),
          pref_text(&pr,"shortcuts.mute"),
          pref_text(&pr,"shortcuts.screenshot")],
         pr.mpv_properties(), log, osd_settings(&pr).text_size as f32)
    };
    app.set_animations_enabled(animations);
    publish_palette(&app.global::<Palette>(), theme);
    app.set_show_title(show_title);
    app.set_osc_position(osc_pos);
    // Barre flottante déplaçable : fractions assainies,
    // l'affichage borne la barre entière dans la zone.
    let (osc_center, osc_bottom) =
        pandia_neuf::layout::osc_position_sanitized(osc_center, osc_bottom);
    app.set_osc_center_frac(osc_center);
    app.set_osc_bottom_frac(osc_bottom);
    app.set_hide_cursor(hide_cursor);
    app.set_lang_en(lang_en);
    app.set_sidebar_w(sidebar_w);
    app.set_sidebar_playlist_w(sidebar_playlist_w);
    // Positions par famille (Layout IINA) : publier les
    // deux côtés, chaque sidebar simultanée garde le sien.
    // Bascule d'une famille ouverte = saut direct sans
    // traversée d'écran (drapeau par famille posé avant le
    // changement), l'autre sidebar ne bouge pas ; fermée,
    // elle reste garée hors écran de son nouveau côté.
    if app.get_sidebar_playlist_left() != sidebar_playlist_left {
        app.set_playlist_side_switch(true);
    }
    if app.get_sidebar_settings_left() != sidebar_settings_left {
        app.set_settings_side_switch(true);
    }
    app.set_sidebar_settings_left(sidebar_settings_left);
    app.set_sidebar_playlist_left(sidebar_playlist_left);
    app.set_edge_to_edge(edge_to_edge);
    app.set_compact_interface(compact_interface);
    app.set_glass_osc(glass.osc);
    app.set_glass_osd(glass.osd);
    app.set_glass_sidebar(glass.sidebar);
    // Outils OSC publiés à chaque application des
    // préférences : basculer un interrupteur dans
    // Réglages met la barre à jour sans relance.
    app.set_osc_tool_pip(osc_tools.pip);
    app.set_osc_tool_playlist(osc_tools.playlist);
    app.set_osc_tool_quick_settings(osc_tools.quick_settings);
    app.set_osc_tool_fullscreen(osc_tools.fullscreen);
    app.set_history_group_folder(history_group_folder);
    app.set_osd_text_size(osd_text_size);
    // Échelle réelle du curseur volume OSC (entaille
    // 100 % si max > 100), republiée à chaque application.
    app.set_volume_max(max_volume(prefs) as f32);
    osc_delay_ms.set(osc_delay);
    shortcuts.set(CustomShortcuts::from_specs(
        sc_specs.each_ref().map(|v| v.as_str())));
    if let Some(m)=player.borrow().as_ref() {
        for (k,v) in props { m.set_string(&k,&v); }
        m.set_string("log-file",&log);
    }
}
/// HWND de la fenêtre principale pour SMTC
/// (smtc.rs), via winit ; 0 hors Windows ou fenêtre
/// pas encore créée — l'initialisation SMTC attend
/// alors un cycle suivant, sans rien prétendre.
/// Matériau Mica des fenêtres secondaires
/// (taskbar::apply_secondary_backdrop), posé après
/// chaque affichage : HWND relu à chaque fois, donc
/// un HWND recréé ou un contraste élevé activé
/// entre deux ouvertures est toujours respecté.
fn apply_secondary_mica<T: slint::ComponentHandle>(window: &T) {
    #[cfg(windows)]
    {
        use slint::winit_030::{winit, WinitWindowAccessor};
        use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let hwnd = window
            .window()
            .with_winit_window(|w| {
                w.window_handle().ok().and_then(|handle| match handle.as_raw() {
                    RawWindowHandle::Win32(win32) => Some(win32.hwnd.get()),
                    _ => None,
                })
            })
            .flatten()
            .unwrap_or(0);
        pandia_neuf::taskbar::apply_secondary_backdrop(
            hwnd,
            pandia_neuf::theme::system_high_contrast().is_some(),
        );
    }
    #[cfg(not(windows))]
    {
        let _ = window;
    }
}

fn window_hwnd(app: &App) -> isize {
    #[cfg(windows)]
    {
        use slint::winit_030::{winit, WinitWindowAccessor};
        use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        app.window()
            .with_winit_window(|w| {
                w.window_handle().ok().and_then(|handle| match handle.as_raw() {
                    RawWindowHandle::Win32(win32) => Some(win32.hwnd.get()),
                    _ => None,
                })
            })
            .flatten()
            .unwrap_or(0)
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        0
    }
}

/// Fermeture par le bouton × de la ligne unique :
/// même chemin que la croix native (`WM_CLOSE` vers
/// la fenêtre, donc `on_close_requested` : géométries
/// des fenêtres secondaires sauvées, masquages, quit
/// propre), jamais un quit direct qui sauterait ces
/// sauvegardes. Hors Windows / sans HWND : quit
/// demandé directement, rien d'autre à sauver ici.
fn request_window_close(app: &App) {
    #[cfg(windows)]
    {
        let hwnd = window_hwnd(app);
        if hwnd != 0 {
            #[link(name = "user32")]
            extern "system" {
                fn PostMessageW(
                    hwnd: isize,
                    msg: u32,
                    wparam: usize,
                    lparam: isize,
                ) -> i32;
            }
            // WM_CLOSE (0x0010). Sûr : HWND de notre
            // fenêtre principale vivante, message sans
            // pointeur ; échec = repli quit ci-dessous.
            if unsafe { PostMessageW(hwnd, 0x0010, 0, 0) } != 0 {
                return;
            }
        }
    }
    let _ = app;
    request_quit("bouton fermer ligne unique");
}

/// Fenêtre de Pandia au premier plan ? Vrai si la
/// fenêtre foreground appartient à ce processus : les
/// fenêtres séparées (Réglages, Historique…) et les
/// dialogues natifs comptent donc comme actifs, seule
/// une autre application rend Pandia inactif. `None`
/// hors Windows ou premier plan illisible : le modèle
/// garde sa dernière valeur connue.
fn pandia_foreground() -> Option<bool> {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        extern "system" {
            fn GetForegroundWindow() -> isize;
            fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GetCurrentProcessId() -> u32;
        }
        // Sûr : lectures Win32 sans pointeur conservé,
        // pid écrit dans une variable locale.
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd == 0 {
                return None;
            }
            let mut pid = 0u32;
            if GetWindowThreadProcessId(hwnd, &mut pid) == 0 || pid == 0 {
                return None;
            }
            Some(pid == GetCurrentProcessId())
        }
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Tags titre/artiste/album du média courant pour
/// l'overlay SMTC, lus dans libmpv
/// (`metadata/by-key/…`) au changement de fichier
/// puis toutes les 5 s (tags tardifs), jamais en
/// polling serré. Emprunt déjà pris ou libmpv absent :
/// tags vides, le titre d'état fera foi.
fn collect_smtc_tags(
    player: &Rc<RefCell<Option<Mpv>>>,
) -> (Option<String>, Option<String>, Option<String>, Option<String>) {
    let Ok(player) = player.try_borrow() else {
        return (None, None, None, None);
    };
    let Some(m) = player.as_ref() else {
        return (None, None, None, None);
    };
    let tag = |name: &str| m.get_string(&format!("metadata/by-key/{name}"));
    (tag("title"), tag("artist"), tag("album_artist"), tag("album"))
}

/// Synchronise l'enregistrement des touches média avec
/// la présence d'un média (media_keys.rs) : enregistre
/// à l'ouverture, désinscrit à la fermeture — sans
/// média les touches restent aux autres programmes —
/// retente toutes les 5 s les touches prises (média
/// ouvert) comme les désinscriptions refusées (média
/// fermé), annonce un échec d'enregistrement une seule
/// fois par ensemble de touches et seulement quand
/// l'essai du thread est terminé (`seq` avancé, pas
/// d'état périmé relu), et annonce l'indisponibilité
/// si le thread dédié est mort.
#[allow(clippy::too_many_arguments)]
fn sync_media_keys(
    app: &App,
    media_keys: &Rc<RefCell<pandia_neuf::media_keys::MediaKeys>>,
    desired: bool,
    last_desired: &mut bool,
    last_attempt: &mut Option<Instant>,
    attempt_seq: &mut Option<u64>,
    last_noticed: &mut Vec<pandia_neuf::media_keys::MediaKey>,
    unavailable_noticed: &mut bool,
) {
    if desired != *last_desired {
        *attempt_seq = Some(media_keys.borrow().status().seq);
        media_keys.borrow_mut().set_enabled(desired);
        *last_desired = desired;
        *last_attempt = Some(Instant::now());
        if !desired {
            last_noticed.clear();
            *unavailable_noticed = false;
        }
    } else {
        let status = media_keys.borrow().status();
        let to_retry = if desired {
            status.failed.len()
        } else {
            status.stuck.len()
        };
        let since_ms = last_attempt
            .map(|t| u64::try_from(t.elapsed().as_millis()).unwrap_or(u64::MAX))
            .unwrap_or(u64::MAX);
        // Échec connu : nouvel essai à 5 s. Synchronisation
        // en attente sans échec connu (demande perdue en
        // route) : réémission à 500 ms. Jamais vers un
        // thread mort (son id pourrait être réutilisé) :
        // l'indisponibilité est annoncée ci-dessous.
        let pending = status.alive
            && pandia_neuf::media_keys::sync_pending(
                desired, status.registered, &status.failed, &status.stuck,
            )
            && since_ms >= pandia_neuf::media_keys::PENDING_RETRY_MS;
        if status.alive
            && (pandia_neuf::media_keys::should_retry(to_retry, since_ms) || pending)
        {
            *attempt_seq = Some(status.seq);
            media_keys.borrow_mut().set_enabled(desired);
            *last_attempt = Some(Instant::now());
        }
    }
    if desired {
        let (supported, status) = {
            let keys = media_keys.borrow();
            (keys.supported(), keys.status())
        };
        if supported && !status.alive {
            if !*unavailable_noticed {
                app.set_notice(
                    pandia_neuf::media_keys::unavailable_notice(app.get_lang_en())
                        .into(),
                );
                *unavailable_noticed = true;
            }
            return;
        }
        *unavailable_noticed = false;
        let attempt_done = attempt_seq.map(|seq| status.seq != seq).unwrap_or(true);
        if attempt_done
            && pandia_neuf::media_keys::should_notice(&status.failed, last_noticed)
        {
            if let Some(notice) = pandia_neuf::media_keys::failure_notice(
                &status.failed,
                app.get_lang_en(),
            ) {
                app.set_notice(notice.into());
            }
            *last_noticed = status.failed;
        } else if status.failed.is_empty() {
            last_noticed.clear();
        }
    }
}

/// État des modales, source unique pour les gardes qui
/// refusent un changement de média sous édition (dépôt,
/// instance unique) : une future modale s'ajoute ici et
/// dans `ModalState`, pas dans chaque liste recopiée.
fn modal_state(app: &App) -> pandia_neuf::launch::ModalState {
    pandia_neuf::launch::ModalState {
        delete: app.get_delete_open(),
        text_edit: app.get_text_edit_open(),
        url: app.get_url_open(),
    }
}

/// Ouverture d'un dépôt de fichiers ou d'un collage
/// presse-papiers façon IINA : même chemin exact dans
/// les deux cas (scan de dossier borné globalement,
/// listes dépliées, premier média en lecture, reste en
/// file, sous-titres seuls sur le film en cours ou en
/// attente du FileLoaded, ignorés annoncés). `source`
/// nomme le geste dans les notices (« ce dépôt » /
/// « ce collage »), `extra_ignored` porte les écartés
/// déjà comptés par l'analyse du texte collé.
#[allow(clippy::too_many_arguments)]
fn open_dropped_or_pasted(
    app: &App,
    items: Vec<String>,
    extra_ignored: usize,
    source: &str,
    open_launch_items: &Rc<dyn Fn(Vec<pandia_neuf::launch::LaunchItem>)>,
    player: &Rc<RefCell<Option<Mpv>>>,
    track_store: &Rc<RefCell<TrackChoices>>,
    current_path: &Rc<RefCell<String>>,
    pending_drop_subtitles: &Rc<RefCell<(Vec<String>, Option<Instant>)>>,
) {
    // Sous modale : refusé franchement (launch::ModalState)
    // — changer de média sous suppression/édition
    // corrompait l'état en cours à l'annulation.
    if modal_state(app).blocks_drop() {
        app.set_notice(video_notice(
            "Fermez d'abord la fenêtre ouverte pour ouvrir un fichier",
            "Close the open window first to open a file",
            app.get_lang_en()).into());
        return;
    }
    let mut scan_budget = 5000usize;
    let mut expanded: Vec<pandia_neuf::launch::LaunchItem> = Vec::new();
    let mut scan_ignored = 0usize;
    for item in &items {
        let (paths, ignored) =
            pandia_neuf::launch::expand_dropped_path(
                std::path::Path::new(item), &mut scan_budget);
        expanded.extend(paths);
        scan_ignored += ignored;
    }
    let mut plan = pandia_neuf::launch::classify_dropped(expanded);
    plan.ignored += scan_ignored + extra_ignored;
    if plan.media.is_empty() && plan.subtitles.is_empty() {
        app.set_notice(if app.get_lang_en() {
            format!(
                "Nothing openable in {} (no film, no subtitles)",
                match source {
                    "ce collage" => "this paste",
                    "ce dépôt" => "this drop",
                    other => other,
                })
        } else {
            format!(
                "Rien d'ouvrable dans {source} (ni film, ni sous-titres)")
        }.into());
        return;
    }
    if plan.media.is_empty() {
        // Sous-titres seuls : sur le film en cours.
        if !app.get_has_media() {
            app.set_notice(video_notice(
                "Ouvrez d'abord un film pour y ajouter ces sous-titres",
                "Open a film first to add these subtitles to it",
                app.get_lang_en()).into());
            return;
        }
        let path = current_path.borrow().clone();
        let added = match player.borrow().as_ref() {
            Some(m) => add_subtitle_files(
                m, track_store, &path, &plan.subtitles),
            None => 0,
        };
        app.set_notice(if added > 0 {
            video_notice(
                "Sous-titres ajoutés au film",
                "Subtitles added to the film",
                app.get_lang_en()).into()
        } else {
            video_notice(
                "Fichier de sous-titres refusé",
                "Subtitle file rejected",
                app.get_lang_en()).into()
        });
        return;
    }
    if !plan.subtitles.is_empty() {
        let mut pending = pending_drop_subtitles.borrow_mut();
        pending.0.extend(plan.subtitles.iter().cloned());
        pending.1 = Some(Instant::now());
    }
    // Ignorés annoncés, jamais comptés en silence :
    // surplus de listes d'un dossier, non-médias,
    // doublons, prose collée. La notice de file posée
    // par l'ouverture est gardée et complétée.
    let ignored = plan.ignored;
    let notice_before = app.get_notice().to_string();
    open_launch_items(plan.media);
    if ignored > 0 {
        let current = app.get_notice().to_string();
        let suffix = if app.get_lang_en() {
            format!(
                "{ignored} item(s) ignored in {}",
                match source {
                    "ce collage" => "this paste",
                    "ce dépôt" => "this drop",
                    other => other,
                })
        } else {
            format!(
                "{ignored} élément(s) ignoré(s) dans {source}")
        };
        app.set_notice(if current.is_empty()
            || current == notice_before {
            suffix
        } else {
            format!("{current} · {suffix}")
        }.into());
    }
}


/// Sonde de performance en ligne de commande :
/// `--perf-probe <secondes 1..120> <fichier>` décode le
/// fichier en temps réel avec sorties nulles (aucun écran,
/// aucun son), échantillonne RAM/CPU et imprime les mesures
/// sans aucun chemin. Sert au support et aux preuves en
/// session invisible (SSH) : décodage réel, rendu non mesuré
/// et dit comme tel. Toute autre forme d'arguments passe au
/// lancement normal ; une sonde mal formée est refusée net,
/// jamais interprétée comme un fichier à ouvrir.
fn parse_perf_probe(args: &[String]) -> Option<Result<(u64, String), String>> {
    if args.first().map(String::as_str) != Some("--perf-probe") {
        return None;
    }
    let usage = "usage : --perf-probe <secondes 1..120> <fichier>".to_string();
    if args.len() != 3 {
        return Some(Err(usage));
    }
    let seconds: u64 = match args[1].parse() {
        Ok(v) if (1..=120).contains(&v) => v,
        _ => return Some(Err(usage)),
    };
    if args[2].trim().is_empty() {
        return Some(Err(usage));
    }
    Some(Ok((seconds, args[2].clone())))
}

fn run_perf_probe(seconds: u64, path: &str) -> Result<(), Box<dyn std::error::Error>> {
    let _ = std::fs::remove_file(
        Settings::data_dir().join("pandia-perf-probe.txt"));
    let mut mpv = Mpv::new_with_overrides(&[("vo", "null"), ("ao", "null")])
        .map_err(|e| format!("sonde : libmpv indisponible ({e})"))?;
    if !mpv.refused_options.is_empty() {
        eprintln!("[pandia-neuf] sonde : options refusées : {}", mpv.refused_options.join(", "));
    }
    if mpv.command(&["loadfile", path]) < 0 {
        return Err("sonde : loadfile refusé par libmpv".into());
    }
    let mut metrics = Metrics::new();
    metrics.sample();
    let deadline = Instant::now() + std::time::Duration::from_secs(seconds);
    while Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(250));
        metrics.sample();
        if let Some(drops) = mpv.get_i64("frame-drop-count") {
            metrics.record_frame_drops(drops);
        }
    }
    metrics.sample();
    let position = mpv.get_double("time-pos");
    let duration = mpv.get_double("duration");
    let hwdec = mpv.get_string("hwdec-current").unwrap_or_else(|| "inconnu".into());
    let video_fps = mpv.get_double("estimated-vf-fps").or_else(|| mpv.get_double("container-fps"));
    let decoder_drops = mpv.get_i64("decoder-frame-drop-count");
    let mistimed = mpv.get_i64("mistimed-frame-count");
    probe_println(&format!(
        "[pandia-neuf] sonde performance {seconds} s (décodage réel temps réel, sorties nulles, rendu écran non mesuré) : {}",
        metrics.summary()
    ));
    probe_println(&format!(
        "[pandia-neuf] sonde lecture : position {} / durée {} · hwdec-current {hwdec} · vidéo {} img/s estimées · images perdues décodeur {} · en retard {}",
        position.map(|v| format!("{v:.1} s")).unwrap_or_else(|| "n/d".into()),
        duration.map(|v| format!("{v:.1} s")).unwrap_or_else(|| "n/d".into()),
        video_fps.map(|v| format!("{v:.1}")).unwrap_or_else(|| "n/d".into()),
        decoder_drops.map(|v| v.to_string()).unwrap_or_else(|| "n/d".into()),
        mistimed.map(|v| v.to_string()).unwrap_or_else(|| "n/d".into()),
    ));
    mpv.shutdown();
    // Avancée prouvée, ou fin de fichier atteinte pour un
    // clip plus court que la sonde (position = durée).
    let advanced = position.is_some_and(|pos| pos > 0.5);
    let finished = match (position, duration) {
        (Some(pos), Some(dur)) => dur > 0.0 && pos >= dur - 0.25,
        _ => false,
    };
    if advanced || finished {
        Ok(())
    } else {
        Err("sonde : la lecture n'a pas avancé (fichier illisible ou décodage bloqué)".into())
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Sonde de performance avant identité Shell, instance
    // unique et fenêtre : elle ne doit ni ouvrir l'interface
    // ni transmettre ses arguments à une instance en cours.
    let raw_args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    if let Some(probe) = parse_perf_probe(&raw_args) {
        attach_parent_console();
        let (seconds, path) = probe?;
        return run_perf_probe(seconds, &path);
    }
    // Identité Shell stable (jump_list.rs) avant tout le
    // reste, instance unique et fenêtre comprises : la
    // barre des tâches groupe Pandia et rattache Jump
    // List/récents au raccourci installé portant le même
    // AppUserModelID. Mode de données déterminé d'abord
    // (lecture bornée du marqueur portable, aucune
    // interface) : portable/surcharge pose une identité
    // distincte, jamais celle de l'installé. Échec non
    // bloquant journalisé et mémorisé : il interdira
    // tout ajout aux Récents Windows de la session.
    let data_mode = Settings::data_dir_and_mode().1;
    let shell_identity_ok =
        pandia_neuf::jump_list::set_app_user_model_id(data_mode);
    // Instance unique façon IINA, avant fenêtre, réglages et
    // historique : si Pandia tourne déjà, cette invocation lui
    // transmet ses fichiers/adresses (ou un simple retour au
    // premier plan) puis quitte sans rien toucher d'autre.
    // Nouvelle fenêtre explicite et repli documentés dans
    // single_instance.rs. Arguments lus en perteux : un chemin
    // non UTF-8 ne doit pas paniquer le lancement.
    let gate = pandia_neuf::single_instance::gate(
        std::env::args_os()
            .skip(1)
            .map(|a| a.to_string_lossy().into_owned())
            .collect(),
    );
    if gate.forwarded {
        return Ok(());
    }
    let pandia_neuf::single_instance::GateOutcome {
        items: launch_items,
        guard: primary_guard,
        notice: gate_notice,
        ..
    } = gate;
    install_crash_log();
    startup_log_init();
    let boot = Instant::now();
    let settings_path = Settings::data_dir().join("settings.txt");
    let settings = Settings::load_from(&settings_path);

    let history_path = History::file();
    let history = Rc::new(RefCell::new(History::load_from(&history_path)));
    // Confirmation en deux temps de « Tout effacer » du
    // panneau Historique (état pur history.rs, Copy en Cell
    // comme le verrou d'aspect) : désarmée à la fermeture
    // ou au changement de panneau et après le délai.
    let history_clear_confirm: Rc<
        std::cell::Cell<pandia_neuf::history::ClearConfirm>,
    > = Rc::new(std::cell::Cell::new(
        pandia_neuf::history::ClearConfirm::new(),
    ));
    // Recherche + groupes par date du panneau Historique
    // façon IINA (history.rs) : requête, groupes repliés et
    // carte lignes affichées → entrées réelles, pour que
    // clic, retrait et clic droit visent toujours la bonne
    // entrée même filtrée ou repliée.
    let history_query: Rc<RefCell<String>> =
        Rc::new(RefCell::new(String::new()));
    // Clés de groupes repliés, préfixées par mode
    // (date:/folder:) : replier un dossier ne replie
    // jamais une date, et inversement.
    let history_collapsed: Rc<RefCell<Vec<String>>> =
        Rc::new(RefCell::new(Vec::new()));
    let history_row_map: Rc<
        RefCell<Vec<pandia_neuf::history::HistoryRow>>,
    > = Rc::new(RefCell::new(Vec::new()));
    // Carte lignes affichées → entrées réelles de la
    // Carte ligne affichée -> entrée réelle de la
    // sidebar playlist (liste plate, recherche et
    // filtre favoris, panels::playlist_display_rows) :
    // clic, sélection, glisser, survol et menu de ligne
    // la relisent, aucun indice affiché ne vise un
    // voisin.
    let playlist_row_map: Rc<RefCell<Vec<usize>>> =
        Rc::new(RefCell::new(Vec::new()));
    // Recherche playlist : requête seule, filtrage pur
    // côté panels.rs.
    let playlist_query: Rc<RefCell<String>> =
        Rc::new(RefCell::new(String::new()));
    // Filtre favoris seulement : état de session, les
    // favoris eux-mêmes sont persistés en empreintes
    // dans les préférences (jamais les adresses).
    let playlist_favorites_only =
        Rc::new(std::cell::Cell::new(false));
    // Recherches récentes playlist, fichier séparé de
    // l'historique : pastilles requête vide seulement,
    // Entrée ou clic pastille enregistre/remonte.
    let playlist_searches = Rc::new(RefCell::new(
        pandia_neuf::history::RecentSearches::load_from(
            &pandia_neuf::history::RecentSearches::playlist_file(),
        ),
    ));
    // Recherches récentes persistées + fenêtre historique
    // séparée façon IINA (cahier §4) : même état partagé
    // que le panneau latéral, ouvert/fermé suivi ici pour
    // les gardes des callbacks historique.
    let history_searches = Rc::new(RefCell::new(
        pandia_neuf::history::RecentSearches::load_from(
            &pandia_neuf::history::RecentSearches::file(),
        ),
    ));
    let history_window_open =
        Rc::new(std::cell::Cell::new(false));
    // Entrée sélectionnée dans la fenêtre historique :
    // même modèle pur par identité de chemin que la
    // sidebar (history::HistorySelection), instance
    // distincte. Clic simple/flèches sélectionnent,
    // double-clic/Entrée ouvrent, Suppr retire, Maj+F10
    // ouvre le menu, façon tableau IINA. Différence
    // assumée : la fenêtre garde une sélection cachée
    // par la recherche (pas de reconcile à la
    // republication), la sidebar la retire.
    let history_selected: Rc<RefCell<
        pandia_neuf::history::HistorySelection,
    >> = Rc::new(RefCell::new(
        pandia_neuf::history::HistorySelection::default(),
    ));
    // Sélection clavier de la sidebar historique
    // (panneau 3), même modèle : une entrée devenue
    // invisible retire la sélection à la republication
    // des lignes.
    let history_sidebar_selection: Rc<RefCell<
        pandia_neuf::history::HistorySelection,
    >> = Rc::new(RefCell::new(
        pandia_neuf::history::HistorySelection::default(),
    ));
    // Fenêtre Réglages séparée remodelée Nami : page
    // choisie et carte lignes affichées → identifiants
    // de champs réels, aucune recherche. Édition texte
    // issue de cette fenêtre
    // suivie à part : un raccourci refusé rouvre sa
    // modale, jamais celle de la fenêtre principale.
    let settings_window_open =
        Rc::new(std::cell::Cell::new(false));
    let settings_page =
        Rc::new(std::cell::Cell::new(0usize));
    let settings_row_map: Rc<RefCell<Vec<
        pandia_neuf::settings_window::SettingsDisplayRow,
    >>> = Rc::new(RefCell::new(Vec::new()));
    let text_edit_from_settings =
        Rc::new(std::cell::Cell::new(false));
    // Fenêtre Journal séparée façon IINA (cahier §10) :
    // instantané borné relu en arrière-plan à
    // l'ouverture et au bouton Actualiser (thread
    // dédié, génération anti-périmé, LogWindowShared),
    // recherche et filtre niveau gardés dans la
    // session, notice transitoire (copie, Explorateur,
    // repli de lecture) remplaçant les compteurs
    // jusqu'au prochain geste.
    let log_window_open = Arc::new(AtomicBool::new(false));
    let log_query = Arc::new(Mutex::new(String::new()));
    let log_level_filter = Arc::new(AtomicI32::new(
        pandia_neuf::log_window::LevelFilter::All.index(),
    ));
    let log_snapshot = Arc::new(Mutex::new(
        pandia_neuf::log_window::LogSnapshot::default(),
    ));
    let log_status_override =
        Arc::new(Mutex::new(None::<String>));
    let log_shared = Arc::new(LogWindowShared {
        open: log_window_open.clone(),
        loading: AtomicBool::new(false),
        generation: AtomicU64::new(0),
        snapshot_generation: AtomicU64::new(0),
        filter: log_level_filter.clone(),
        query: log_query.clone(),
        snapshot: log_snapshot.clone(),
        status_override: log_status_override.clone(),
        published: Mutex::new(None),
    });
    // Fenêtre Inspecteur séparée façon IINA (cahier
    // §10) : instantané libmpv partagé entre la
    // minuterie (rafraîchissement 1 s fenêtre ouverte),
    // la recherche et la copie ; aucun média = `None`,
    // état vide honnête. Notice transitoire de copie en
    // `Arc` pour revenir du thread presse-papiers.
    let inspector_window_open =
        Rc::new(std::cell::Cell::new(false));
    let inspector_query: Rc<RefCell<String>> =
        Rc::new(RefCell::new(String::new()));
    let inspector_snapshot: Rc<RefCell<Option<
        pandia_neuf::inspector::InspectorSnapshot,
    >>> = Rc::new(RefCell::new(None));
    let inspector_status_override =
        Arc::new(Mutex::new(None::<String>));
    // Génération de copie : un résultat presse-papiers
    // plus ancien que le dernier geste (recherche,
    // fermeture, réouverture) est jeté.
    let inspector_copy_generation =
        Arc::new(AtomicU64::new(0));
    let track_store = Rc::new(RefCell::new(
        TrackChoices::load_from(&TrackChoices::file())));
    let current_path: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));
    // Reprise attachée à l'identité du média + péremption
    // (resume.rs) : un loadfile échoué ne laisse plus une
    // position armée pour le média suivant.
    let pending_resume: Rc<RefCell<Option<pandia_neuf::resume::PendingResume>>> =
        Rc::new(RefCell::new(None));
    // Suppression en attente de confirmation (candidat et
    // identité du fichier figés à l'ouverture de la modale,
    // revérifiés à la confirmation : fichier en cours
    // changé, ou fichier remplacé/modifié au même chemin
    // pendant la modale = annulation, rien n'est supprimé).
    let pending_delete: Rc<RefCell<Option<(
        pandia_neuf::trash::DeleteCandidate,
        pandia_neuf::trash::FileIdentity,
        bool,
    )>>> = Rc::new(RefCell::new(None));
    // Focus clavier de la confirmation corbeille (état pur
    // trash.rs) : Annuler à chaque ouverture, basculé par
    // Tab/Maj+Tab/flèches, affiché par l'anneau monochrome.
    let delete_confirm: Rc<std::cell::Cell<pandia_neuf::trash::DeleteConfirm>> =
        Rc::new(std::cell::Cell::new(
            pandia_neuf::trash::DeleteConfirm::new(),
        ));
    // Notice à afficher au prochain FileLoaded à la place
    // de « Reprise à… » (échec de corbeille puis reprise :
    // la raison de l'échec ne doit pas être écrasée).
    let pending_notice: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    // Sous-titres déposés avec un film : appliqués à son
    // FileLoaded (avant, ils iraient au film précédent).
    // (sous-titres, instant du dépôt) : périmés après 60 s
    // sans FileLoaded, ils ne doivent pas atterrir sur un
    // film ouvert plus tard sans rapport.
    let pending_drop_subtitles: Rc<RefCell<(Vec<String>, Option<Instant>)>> =
        Rc::new(RefCell::new((Vec::new(), None)));

    startup_log("avant App::new");
    let app = App::new()?;
    startup_log("App::new OK");
    // Fenêtre historique séparée 800×600 façon IINA
    // (cahier §4), créée masquée, montrée par le menu
    // Fichier / Maj+Ctrl+H. La fermer la masque sans
    // quitter Pandia ; fermer la fenêtre principale la
    // masque aussi puis quitte proprement (sinon la
    // boucle d'événements survivrait à la lecture).
    let history_window = HistoryWindow::new()?;
    // Taille et position gardées (history.rs) : taille
    // posée tout de suite, position à la première
    // ouverture (la fenêtre système peut ne pas exister
    // avant le premier affichage), bornée à l'écran le
    // plus proche. Ensuite la fenêtre masquée garde sa
    // place toute seule dans la session.
    let history_geometry = Rc::new(std::cell::Cell::new(
        pandia_neuf::history::HistoryWindowGeometry::load_from(
            &pandia_neuf::history::HistoryWindowGeometry::file(),
        ),
    ));
    let history_position_restored =
        Rc::new(std::cell::Cell::new(false));
    {
        let kept = history_geometry.get();
        history_window.window().set_size(slint::LogicalSize::new(
            kept.w, kept.h,
        ));
    }
    // Fenêtre Réglages séparée 900×640 remodelée Nami,
    // créée masquée, montrée par le menu
    // Pandia, le menu Sous-titres (page Sous-titres) et
    // le raccourci réglages. La fermer la masque sans
    // quitter Pandia.
    let settings_window = SettingsWindow::new()?;
    let settings_geometry = Rc::new(std::cell::Cell::new(
        pandia_neuf::settings_window::SettingsWindowGeometry::load_from(
            &pandia_neuf::settings_window::SettingsWindowGeometry::file(),
        ),
    ));
    let settings_position_restored =
        Rc::new(std::cell::Cell::new(false));
    {
        let kept = settings_geometry.get();
        settings_window.window().set_size(slint::LogicalSize::new(
            kept.w, kept.h,
        ));
    }
    // Fenêtre Journal séparée façon IINA (cahier §10),
    // créée masquée, montrée par Fenêtre > Affichage
    // des journaux / Ctrl+L. La fermer la masque sans
    // quitter Pandia.
    let log_window = LogWindow::new()?;
    let log_geometry = Rc::new(std::cell::Cell::new(
        pandia_neuf::log_window::LogWindowGeometry::load_from(
            &pandia_neuf::log_window::LogWindowGeometry::file(),
        ),
    ));
    let log_position_restored =
        Rc::new(std::cell::Cell::new(false));
    {
        let kept = log_geometry.get();
        log_window.window().set_size(slint::LogicalSize::new(
            kept.w, kept.h,
        ));
    }
    // Fenêtre Inspecteur séparée façon IINA (cahier
    // §10), créée masquée, montrée par Fenêtre >
    // Inspecteur / Ctrl+I. La fermer la masque sans
    // quitter Pandia ni arrêter le film.
    let inspector_window = InspectorWindow::new()?;
    let inspector_geometry = Rc::new(std::cell::Cell::new(
        pandia_neuf::inspector::InspectorWindowGeometry::load_from(
            &pandia_neuf::inspector::InspectorWindowGeometry::file(),
        ),
    ));
    let inspector_position_restored =
        Rc::new(std::cell::Cell::new(false));
    {
        let kept = inspector_geometry.get();
        inspector_window.window().set_size(
            slint::LogicalSize::new(kept.w, kept.h),
        );
    }
    startup_log("fenetres secondaires creees");
    // Publication de la fenêtre Inspecteur : lignes
    // filtrées, compteurs/état honnêtes, ensemble
    // inchangé non republié (publish_inspector).
    let publish_inspector_window: Rc<dyn Fn()> = {
        let weak = app.as_weak();
        let weak_window = inspector_window.as_weak();
        let query = inspector_query.clone();
        let snapshot = inspector_snapshot.clone();
        let status_override = inspector_status_override.clone();
        Rc::new(move || {
            if let (Some(app), Some(window)) =
                (weak.upgrade(), weak_window.upgrade())
            {
                let query_text = query.borrow().clone();
                let snap = snapshot.borrow().clone();
                let notice =
                    lock_tolerant(&status_override).clone();
                publish_inspector(
                    &app,
                    &window,
                    snap.as_ref(),
                    &query_text,
                    notice.as_deref(),
                );
            }
        })
    };
    // Publication de la fenêtre Journal
    // (publish_log_window_state) : lignes affichées
    // plafonnées, compteurs/état honnêtes, ensemble
    // inchangé non republié.
    let publish_log_window: Rc<dyn Fn()> = {
        let weak = app.as_weak();
        let weak_window = log_window.as_weak();
        let shared = log_shared.clone();
        Rc::new(move || {
            if let (Some(app), Some(window)) =
                (weak.upgrade(), weak_window.upgrade())
            {
                publish_log_window_state(&app, &window, &shared);
            }
        })
    };
    // Relecture bornée du journal réel (log_window.rs)
    // hors thread interface : à l'ouverture et au
    // bouton Actualiser, jamais en polling. État
    // « Lecture du journal… » publié tout de suite
    // (anciennes lignes gardées dessous), thread dédié,
    // retour par invoke_from_event_loop ; génération
    // dépassée ou fenêtre fermée entre-temps = résultat
    // jeté sans publication ni résurrection. Échec de
    // démarrage du thread = repli synchrone dit dans le
    // pied, jamais silencieux.
    let reload_log_window: Rc<dyn Fn()> = {
        let weak = app.as_weak();
        let weak_window = log_window.as_weak();
        let shared = log_shared.clone();
        Rc::new(move || {
            let generation = shared
                .generation
                .fetch_add(1, Ordering::SeqCst)
                + 1;
            shared.loading.store(true, Ordering::SeqCst);
            *lock_tolerant(&shared.status_override) = None;
            let (Some(app), Some(window)) =
                (weak.upgrade(), weak_window.upgrade())
            else {
                shared.loading.store(false, Ordering::SeqCst);
                return;
            };
            let en = app.get_lang_en();
            publish_log_window_state(&app, &window, &shared);
            let path =
                Settings::data_dir().join("pandia-neuf.log");
            let fallback_path = path.clone();
            let shared_thread = shared.clone();
            let weak_thread = weak.clone();
            let weak_window_thread = weak_window.clone();
            let spawned = std::thread::Builder::new()
                .name("pandia-log-read".into())
                .spawn(move || {
                    // Panic de lecture borné : instantané
                    // illisible honnête plutôt qu'un état
                    // Lecture… coincé sans résultat.
                    let snapshot = std::panic::catch_unwind(
                        std::panic::AssertUnwindSafe(|| {
                            pandia_neuf::log_window::read_log_snapshot(
                                &path,
                            )
                        }),
                    )
                    .unwrap_or_else(|_| {
                        pandia_neuf::log_window::LogSnapshot {
                            state: pandia_neuf::log_window::LogFileState::Unreadable(
                                "lecture interrompue".into(),
                            ),
                            ..Default::default()
                        }
                    });
                    let _ = slint::invoke_from_event_loop(
                        move || {
                            if !pandia_neuf::log_window::accepts_result(
                                shared_thread
                                    .generation
                                    .load(Ordering::SeqCst),
                                generation,
                                shared_thread
                                    .open
                                    .load(Ordering::SeqCst),
                            ) {
                                // Périmé : une lecture plus
                                // récente est en vol, son
                                // état Lecture… reste. Fermée
                                // à génération courante : on
                                // éteint Lecture… sans rien
                                // publier ni rouvrir.
                                if shared_thread
                                    .generation
                                    .load(Ordering::SeqCst)
                                    == generation
                                {
                                    shared_thread.loading.store(
                                        false,
                                        Ordering::SeqCst,
                                    );
                                }
                                return;
                            }
                            *lock_tolerant(
                                &shared_thread.snapshot,
                            ) = snapshot;
                            shared_thread
                                .snapshot_generation
                                .fetch_add(1, Ordering::SeqCst);
                            shared_thread
                                .loading
                                .store(false, Ordering::SeqCst);
                            if let (Some(app), Some(window)) = (
                                weak_thread.upgrade(),
                                weak_window_thread.upgrade(),
                            ) {
                                publish_log_window_state(
                                    &app,
                                    &window,
                                    &shared_thread,
                                );
                                window.invoke_scroll_to_end();
                            }
                        },
                    );
                });
            if let Err(e) = spawned {
                eprintln!(
                    "[pandia-neuf] thread lecture journal impossible : {e}"
                );
                let snapshot =
                    pandia_neuf::log_window::read_log_snapshot(
                        &fallback_path,
                    );
                if pandia_neuf::log_window::accepts_result(
                    shared.generation.load(Ordering::SeqCst),
                    generation,
                    shared.open.load(Ordering::SeqCst),
                ) {
                    *lock_tolerant(&shared.snapshot) = snapshot;
                    shared
                        .snapshot_generation
                        .fetch_add(1, Ordering::SeqCst);
                    shared
                        .loading
                        .store(false, Ordering::SeqCst);
                    *lock_tolerant(&shared.status_override) =
                        Some(
                            pandia_neuf::log_window::spawn_fallback_text(
                                en,
                                &e.to_string(),
                            ),
                        );
                    publish_log_window_state(
                        &app, &window, &shared,
                    );
                    window.invoke_scroll_to_end();
                } else if shared
                    .generation
                    .load(Ordering::SeqCst)
                    == generation
                {
                    shared
                        .loading
                        .store(false, Ordering::SeqCst);
                }
            }
        })
    };
    {
        let weak_window = history_window.as_weak();
        let open_flag = history_window_open.clone();
        let position_restored = history_position_restored.clone();
        let weak_settings = settings_window.as_weak();
        let settings_open = settings_window_open.clone();
        let settings_restored = settings_position_restored.clone();
        let weak_log = log_window.as_weak();
        let log_open = log_window_open.clone();
        let log_restored = log_position_restored.clone();
        let weak_inspector = inspector_window.as_weak();
        let inspector_open = inspector_window_open.clone();
        let inspector_restored =
            inspector_position_restored.clone();
        app.window().on_close_requested(move || {
            open_flag.set(false);
            settings_open.set(false);
            log_open.store(false, Ordering::SeqCst);
            inspector_open.set(false);
            if let Some(window) = weak_window.upgrade() {
                // Jamais ouverte de la session : ne pas
                // écraser la géométrie gardée par celle
                // d'une fenêtre jamais affichée (position
                // système par défaut, pas celle de
                // l'utilisateur).
                if position_restored.get() {
                    save_history_window_geometry(&window);
                }
                let _ = window.hide();
            }
            if let Some(window) = weak_settings.upgrade() {
                if settings_restored.get() {
                    save_settings_window_geometry(&window);
                }
                let _ = window.hide();
            }
            if let Some(window) = weak_log.upgrade() {
                if log_restored.get() {
                    save_log_window_geometry(&window);
                }
                let _ = window.hide();
            }
            if let Some(window) = weak_inspector.upgrade() {
                if inspector_restored.get() {
                    save_inspector_window_geometry(&window);
                }
                let _ = window.hide();
            }
            startup_log("fermeture fenetre principale demandee");
            request_quit("fermeture fenetre principale");
            slint::CloseRequestResponse::HideWindow
        });
    }
    {
        let weak = app.as_weak();
        let weak_window = history_window.as_weak();
        let open_flag = history_window_open.clone();
        let clear_confirm = history_clear_confirm.clone();
        history_window.window().on_close_requested(move || {
            open_flag.set(false);
            if let Some(window) = weak_window.upgrade() {
                save_history_window_geometry(&window);
            }
            if let Some(app) = weak.upgrade() {
                disarm_history_clear(&app, &clear_confirm);
            }
            slint::CloseRequestResponse::HideWindow
        });
    }
    {
        let weak_window = settings_window.as_weak();
        let open_flag = settings_window_open.clone();
        settings_window.window().on_close_requested(move || {
            open_flag.set(false);
            if let Some(window) = weak_window.upgrade() {
                save_settings_window_geometry(&window);
            }
            slint::CloseRequestResponse::HideWindow
        });
    }
    {
        let weak_window = log_window.as_weak();
        let open_flag = log_window_open.clone();
        log_window.window().on_close_requested(move || {
            open_flag.store(false, Ordering::SeqCst);
            if let Some(window) = weak_window.upgrade() {
                save_log_window_geometry(&window);
            }
            slint::CloseRequestResponse::HideWindow
        });
    }
    {
        let weak = app.as_weak();
        let weak_window = inspector_window.as_weak();
        let open_flag = inspector_window_open.clone();
        inspector_window.window().on_close_requested(move || {
            open_flag.set(false);
            if let Some(window) = weak_window.upgrade() {
                save_inspector_window_geometry(&window);
            }
            if let Some(app) = weak.upgrade() {
                app.set_inspector_open(false);
            }
            slint::CloseRequestResponse::HideWindow
        });
    }
    // État vide sans média : petite fenêtre 560x440,
    // pas un plein écran.
    app.window().set_size(slint::LogicalSize::new(
        pandia_neuf::layout::EMPTY_W,
        pandia_neuf::layout::EMPTY_H,
    ));
    startup_log("etat vide publie");
    let state = Rc::new(RefCell::new(PlayerState::new()));
    let metrics = Rc::new(RefCell::new(Metrics::new()));
    let osc_deadline = Rc::new(RefCell::new(Instant::now()));
    let osc_delay_ms = Rc::new(std::cell::Cell::new(2500u64));
    // Raccourcis résolus (shortcuts.rs), relus à chaque
    // apply_preferences : Cell car CustomShortcuts est Copy,
    // aucun emprunt ne traverse un appel interface.
    let shortcuts = Rc::new(std::cell::Cell::new(
        CustomShortcuts::from_specs(
            pandia_neuf::shortcuts::DEFAULTS.map(|(_, v)| v))));
    let playlist = Rc::new(RefCell::new(Playlist::new()));
    // OSD capture actionnable : état annoncé, génération et
    // canal des événements hors interface (screenshot.rs).
    let screenshot_state: ScreenshotState =
        Rc::new(RefCell::new(None));
    let screenshot_generation =
        Rc::new(std::cell::Cell::new(0u64));
    let (screenshot_tx, screenshot_rx) =
        std::sync::mpsc::channel::<ScreenshotEvent>();
    let quick = Rc::new(RefCell::new(QuickSettings::new()));
    let prefs = Rc::new(RefCell::new({
        let mut pr = Preferences::new();
        if let Ok(t) = std::fs::read_to_string(Settings::data_dir().join("preferences.txt")) { pr.deserialize(&t); }
        pr
    }));
    // Position des sous-titres : le panneau rapide part
    // de la préférence persistée, jamais d'un 100 fictif
    // si Redouane l'avait remontée avant de fermer.
    quick.borrow_mut().set_sub_pos(pref_num(
        &prefs.borrow(), "subtitles.position",
        pandia_neuf::panels::SUB_POS_DEFAULT));
    quick.borrow_mut().set_secondary_sub_pos(pref_num(
        &prefs.borrow(), "subtitles.secondary_position",
        pandia_neuf::panels::SECONDARY_SUB_POS_DEFAULT));
    // État de navigation des menus (menu_nav.rs) : pile
    // menu + cascade, sélection partagée souris/clavier.
    // Défilement du panneau de gauche, pour aligner la
    // cascade sur la ligne du parent.
    let menu_nav: Rc<RefCell<Option<pandia_neuf::menu_nav::MenuNav>>> =
        Rc::new(RefCell::new(None));
    let menu_scroll = Rc::new(std::cell::Cell::new(0.0f32));
    // Point du dernier clic droit sur la vidéo, consommé par
    // l'ouverture du menu contextuel (sentinelle
    // context_menu::OPEN_CONTEXT_SENTINEL).
    let context_anchor: Rc<std::cell::Cell<Option<(f32, f32)>>> =
        Rc::new(std::cell::Cell::new(None));
    // Ligne visée par le menu contextuel playlist/historique
    // (identité revérifiée à l'action, context_menu.rs).
    let row_target: Rc<
        RefCell<Option<pandia_neuf::context_menu::RowTarget>>,
    > = Rc::new(RefCell::new(None));
    // Média visé par le menu chemin du titre (identité
    // revérifiée à l'action, context_menu.rs).
    let title_target: Rc<
        RefCell<Option<pandia_neuf::context_menu::TitlePathTarget>>,
    > = Rc::new(RefCell::new(None));
    // Dernière navigation clavier : le survol est ignoré
    // 300 ms après, le temps que le défilement de révélation
    // se pose sans voler la sélection au clavier.
    let menu_keyboard_at: Rc<std::cell::Cell<Option<Instant>>> =
        Rc::new(std::cell::Cell::new(None));
    // Survol différé : viser la cascade en diagonale traverse
    // les lignes voisines du parent ; leur fermeture attend
    // 300 ms (délai d'intention des menus natifs), annulée si
    // le pointeur entre dans la cascade ou sur un parent.
    let menu_hover_pending: Rc<std::cell::Cell<Option<(usize, usize)>>> =
        Rc::new(std::cell::Cell::new(None));
    let menu_hover_timer = Rc::new(slint::Timer::default());
    let editing_field: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));
    // Dernier contexte de menu construit (bornes des ids dynamiques),
    // premier-plan permanent, et cible de la saisie d'adresse.
    let menu_context: Rc<RefCell<pandia_neuf::menus::MenuContext>> =
        Rc::new(RefCell::new(Default::default()));
    let always_on_top = Rc::new(std::cell::Cell::new(false));
    // Mode musique + mini/PiP (music_mode.rs) : présentation
    // carrée 300, retour exact, interactions mini/plein
    // écran décidées par le modèle pur, appliquées par
    // apply_music_transition. Session seulement, jamais
    // persisté : un lancement repart en fenêtre normale.
    let music_mode: Rc<RefCell<pandia_neuf::music_mode::MusicMode>> =
        Rc::new(RefCell::new(pandia_neuf::music_mode::MusicMode::new()));
    // Verrou d'aspect de session (aspect_lock.rs, Copy en
    // Cell comme le premier plan) : coupé au lancement,
    // jamais persisté.
    let aspect_lock = Rc::new(std::cell::Cell::new(
        pandia_neuf::aspect_lock::AspectLock::new()));
    // Glisser du bord d'une sidebar : famille (1 playlist,
    // 2 réglages) et largeur de réglage capturées à la
    // prise, None hors glisser. Cell Copy, aucun emprunt
    // ne traverse un appel interface.
    let sidebar_drag: Rc<std::cell::Cell<Option<(i32, f32)>>> =
        Rc::new(std::cell::Cell::new(None));
    // Glisser de la barre OSC flottante : fractions de
    // départ capturées à la prise, None hors glisser.
    let osc_drag: Rc<std::cell::Cell<Option<(f32, f32)>>> =
        Rc::new(std::cell::Cell::new(None));
    let chapters: Rc<RefCell<Chapters>> = Rc::new(RefCell::new(Chapters::new([])));

    // Invariant anti-crash (audit 17 déc. soir) : toutes les
    // cellules ci-dessus sont mono-thread (boucle Slint). Un
    // emprunt ne traverse jamais un appel interface, dialogue,
    // E/S ou invoke_* : on extrait des valeurs possédées, on
    // relâche, puis on agit. Seule exception assumée : l'emprunt
    // du lecteur pendant une commande libmpv, qui ne rappelle
    // jamais Rust synchroniquement (le callback de rendu mpv
    // passe par invoke_from_event_loop, donc en file). Les
    // chemins sautables (minuterie, rendu) utilisent try_with*.
    // Film cliqué pendant le démarrage du moteur : mis en
    // attente, ouvert dès que moteur et rendu sont prêts,
    // jamais perdu en silence (audit conseil 20 déc. 2026).
    let pending_engine_open: Rc<
        RefCell<Option<pandia_neuf::launch::LaunchItem>>,
    > = Rc::new(RefCell::new(None));
    let player: Rc<RefCell<Option<Mpv>>> = Rc::new(RefCell::new(None));
    // Événements libmpv -> file coalescente -> interface.
    let (tx, rx) = std::sync::mpsc::sync_channel::<PlayerEvent>(256);
    app.set_volume(settings.volume as f32);
    apply_preferences(&app,&prefs,&player,&osc_delay_ms,&shortcuts);
    startup_log("preferences appliquees");
    app.set_notice(engine_loading_notice(app.get_lang_en()).into());
    // Démarrage différé du moteur : la fenêtre sans média
    // doit apparaître dès le double-clic, avant le
    // chargement de libmpv (DLL de 123 Mo sur HDD +
    // initialisation audio : plusieurs secondes à froid,
    // pendant lesquelles l'ancien lancement ne montrait
    // qu'une console noire, vidéo du 20 déc. 2026). La
    // minuterie part après le premier affichage ; le
    // contexte de rendu est réarmé à l'arrivée du moteur
    // (RENDER_INIT_PENDING, retenté en BeforeRendering),
    // et le lancement avec fichier attend RENDER_SETTLED
    // comme avant, donc aucun écran noir nouveau.
    // Chargement du moteur sur un thread séparé, lancé
    // seulement à la première phase de rendu
    // (BeforeRendering, voir le notificateur plus bas) :
    // jamais en concurrence avec la création du contexte
    // graphique ni avant le premier affichage de
    // l'état vide (fenêtre blanche figée du 20 déc. 2026).
    // Aucune minuterie nouvelle pour sa réception (une
    // minuterie libérée/arrêtée dans son rappel faisait
    // paniquer Slint, being_activated, prouvé chez
    // Redouane le 20 déc. 2026) : la minuterie principale
    // existante (100 ms) draine ce canal et installe le
    // moteur sur le thread interface.
    let (engine_tx, engine_rx) =
        std::sync::mpsc::channel::<Result<Mpv, String>>();
    let engine_tx: Rc<
        RefCell<Option<std::sync::mpsc::Sender<Result<Mpv, String>>>>,
    > = Rc::new(RefCell::new(Some(engine_tx)));
    let engine_rx: Rc<
        RefCell<Option<std::sync::mpsc::Receiver<Result<Mpv, String>>>>,
    > = Rc::new(RefCell::new(Some(engine_rx)));
    // Minuterie capture : reçoit réservation et fin
    // d'écriture hors interface, commande libmpv et publie
    // l'OSD actionnable sur le thread UI. Une génération
    // dépassée par une capture plus récente ne publie rien.
    let _screenshot_timer = {
        let weak = app.as_weak();
        let player = player.clone();
        let state = screenshot_state.clone();
        let generation = screenshot_generation.clone();
        let tx = screenshot_tx.clone();
        let timer = Rc::new(slint::Timer::default());
        timer.start(
            slint::TimerMode::Repeated,
            std::time::Duration::from_millis(50),
            move || {
                while let Ok(event) = screenshot_rx.try_recv() {
                    let Some(app) = weak.upgrade() else { return };
                    match event {
                        ScreenshotEvent::Prepared {
                            generation: gen,
                            path,
                            reserved,
                            format,
                            lang_en,
                        } => {
                            let path_text =
                                path.to_string_lossy().to_string();
                            let code = match player.borrow().as_ref() {
                                Some(m) => m.command(&[
                                    "screenshot-to-file",
                                    &path_text,
                                    "subtitles",
                                ]),
                                None => -1,
                            };
                            if code < 0 {
                                pandia_neuf::screenshot::remove_reserved_placeholder(
                                    &path, &reserved);
                                if gen == generation.get() {
                                    clear_screenshot_actions(
                                        &app, &state);
                                    app.set_notice(if lang_en {
                                        "Screenshot impossible".into()
                                    } else {
                                        "Capture impossible".into()
                                    });
                                }
                            } else {
                                let tx = tx.clone();
                                std::thread::spawn(move || {
                                    let event =
                                        match pandia_neuf::screenshot::wait_for_screenshot(
                                            &path,
                                            format,
                                            &reserved,
                                            std::time::Duration::from_secs(5),
                                        ) {
                                            Ok(identity) => {
                                                ScreenshotEvent::Ready {
                                                    generation: gen,
                                                    path,
                                                    identity,
                                                    lang_en,
                                                }
                                            }
                                            Err(message) => {
                                                ScreenshotEvent::Failed {
                                                    generation: gen,
                                                    message,
                                                    placeholder: Some((
                                                        path, reserved,
                                                    )),
                                                    lang_en,
                                                }
                                            }
                                        };
                                    let _ = tx.send(event);
                                });
                            }
                        }
                        ScreenshotEvent::Ready {
                            generation: gen,
                            path,
                            identity,
                            lang_en,
                        } => {
                            if gen != generation.get() {
                                continue;
                            }
                            let label =
                                pandia_neuf::screenshot::saved_label(
                                    lang_en)
                                .to_string();
                            *state.borrow_mut() = Some(
                                pandia_neuf::screenshot::ScreenshotActions {
                                    generation: gen,
                                    label: label.clone(),
                                    path,
                                    identity,
                                },
                            );
                            app.set_osd_progress(-1.0);
                            app.set_osd_generation(
                                app.get_osd_generation()
                                    .wrapping_add(1));
                            app.set_screenshot_focus(-1);
                            app.set_screenshot_actions_open(true);
                            app.set_notice(label.into());
                        }
                        ScreenshotEvent::Failed {
                            generation: gen,
                            message,
                            placeholder,
                            lang_en,
                        } => {
                            if let Some((path, reserved)) = placeholder {
                                pandia_neuf::screenshot::remove_reserved_placeholder(
                                    &path, &reserved);
                            }
                            if gen == generation.get() {
                                clear_screenshot_actions(&app, &state);
                                app.set_notice(if lang_en {
                                    format!("Screenshot failed: {message}")
                                        .into()
                                } else {
                                    message.into()
                                });
                            }
                        }
                    }
                }
            },
        );
        timer
    };
    // Miniatures de seek (seek_thumbnails.rs) : état
    // interface + minuterie de réception 16 ms (suivi
    // en direct de la souris, un try_recv borné par
    // tick, coût négligeable), même
    // patron que la capture. Le thread de travail et son
    // second moteur muet naissent paresseusement au
    // premier survol autorisé, jamais au démarrage.
    let seek_thumb_ui = Rc::new(RefCell::new(SeekThumbUi::new()));
    let _seek_thumb_timer = {
        let weak = app.as_weak();
        let ui = seek_thumb_ui.clone();
        let prefs = prefs.clone();
        let timer = Rc::new(slint::Timer::default());
        timer.start(
            slint::TimerMode::Repeated,
            std::time::Duration::from_millis(16),
            move || {
                if let Some(app) = weak.upgrade() {
                    poll_seek_thumbnails(&app, &ui, &prefs);
                }
            },
        );
        timer
    };
    // Hauteur playlist musique restaurée du réglage
    // persisté : le premier dépliage la retrouve, le
    // curseur accessible l'annonce.
    {
        let pref_h = pref_num(&prefs.borrow(), "interface.music_playlist_height", 300.0) as f32;
        music_mode.borrow_mut().set_playlist_height_pref(pref_h);
        app.set_music_list_h(music_mode.borrow().playlist_height());
    }
    // Notice d'instance unique (repli fenêtre séparée…) :
    // complétée de la même façon, jamais écrasée en silence.
    if let Some(notice) = gate_notice {
        let existing = app.get_notice().to_string();
        if existing.is_empty() {
            app.set_notice(notice.into());
        } else {
            app.set_notice(format!("{existing} · {notice}").into());
        }
    }
    // Données non inscriptibles (portable sur support protégé,
    // profil verrouillé) : dit franchement, aucun repli
    // silencieux vers un autre emplacement.
    {
        let (data_dir, data_mode) = Settings::data_dir_and_mode();
        if !Settings::data_dir_writable(&data_dir) {
            let notice = match (data_mode, app.get_lang_en()) {
                (pandia_neuf::settings::DataMode::Portable, false) =>
                    "Mode portable : dossier de données non inscriptible, réglages et historique ne seront pas conservés",
                (pandia_neuf::settings::DataMode::Portable, true) =>
                    "Portable mode: data folder not writable, settings and history will not be kept",
                (_, true) =>
                    "Data folder not writable: settings and history will not be kept",
                _ =>
                    "Dossier de données non inscriptible : réglages et historique ne seront pas conservés",
            };
            let existing = app.get_notice().to_string();
            if existing.is_empty() {
                app.set_notice(notice.into());
            } else {
                app.set_notice(format!("{existing} · {notice}").into());
            }
        }
    }
    // Utilitaires au démarrage DIFFÉRÉS après le premier
    // affichage (20 déc. 2026, fenêtre blanche figée chez
    // Redouane, journal arrêté après App::new) : vérification
    // bibliothèque (exists() séquentiel sur les récents, un
    // chemin réseau/mappé mort peut attendre le timeout SMB
    // par chemin), purge cache, rotation journal et scan
    // mise à jour ne doivent jamais précéder le premier
    // paint ni app.run. Minuterie répétée gardée vivante,
    // drapeau one-shot, aucun arrêt/libération dans le rappel
    // (being_activated Slint).
    let _startup_utilities_timer = {
        let weak = app.as_weak();
        let prefs = prefs.clone();
        let history = history.clone();
        let history_path = history_path.clone();
        let done = Rc::new(std::cell::Cell::new(false));
        let timer = Rc::new(slint::Timer::default());
        timer.start(
            slint::TimerMode::Repeated,
            std::time::Duration::from_millis(100),
            move || {
                STARTUP_UTIL_TICKS.fetch_add(1, Ordering::AcqRel);
                if done.get()
                    || !FIRST_PRESENTED.load(Ordering::Acquire)
                {
                    return;
                }
                done.set(true);
                startup_log("utilitaires demarrage : debut");
                let Some(app) = weak.upgrade() else { return };
    { // Utilitaires au démarrage + vérification bibliothèque.
        // Valeurs extraites puis emprunt relâché avant toute
        // E/S et tout appel interface (anti-réentrance).
        let (clear_cache, days, verify_library, check_updates, update_folder, ignored_update, update_manifest_url, update_channel, update_public_key) = {
            let pr=prefs.borrow();
            (pref_bool(&pr,"utilities.clear_cache_on_start",false),
             pref_num(&pr,"utilities.keep_logs_days",7.0),
             pref_bool(&pr,"utilities.verify_library_on_start",true),
             pref_bool(&pr,"general.check_updates",true),
             pref_text(&pr,"general.update_folder"),
             pref_text(&pr,"general.ignored_update_version"),
             pref_text(&pr,"general.update_manifest_url"),
             pref_choice(&pr,"general.update_channel"),
             pref_text(&pr,"general.update_public_key"))
        };
        if clear_cache {
            // Renommer d'abord (instantané), supprimer sur
            // un thread : un gros cache ne gèle jamais
            // l'interface. Échec de renommage = cache laissé
            // tel quel, jamais de suppression synchrone.
            let cache = Settings::data_dir().join("cache");
            let trash = Settings::data_dir().join(format!(
                "cache-a-supprimer-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0)));
            if std::fs::rename(&cache, &trash).is_ok() {
                std::thread::spawn(move || {
                    let _ = std::fs::remove_dir_all(&trash);
                });
            }
        }
        let log=Settings::data_dir().join("pandia-neuf.log");
        if let Ok(meta)=std::fs::metadata(&log) {
            if let Ok(modified)=meta.modified() {
                if modified.elapsed().map(|e|e.as_secs() as f64>days*86400.0).unwrap_or(false) { let _=std::fs::remove_file(&log); }
            }
        }
        if verify_library {
            let snapshot = {
                let mut h=history.borrow_mut();
                let before=h.recents.len();
                h.recents.retain(|r| r.path.contains("://")
                    || pandia_neuf::launch::is_network_path(&r.path, drive_is_remote)
                    || std::path::Path::new(&r.path).exists());
                if h.recents.len()!=before { Some(h.clone()) } else { None }
            };
            if let Some(snapshot)=snapshot { let _=snapshot.save_to(&history_path); }
        }
        // Vérification mise à jour au démarrage façon
        // Sparkle : canal réseau signé s'il est configuré
        // (hors thread, échecs silencieux), sinon dossier
        // de paquets local surveillé. Copie installée
        // seulement (une copie de développement ne peut
        // pas s'appliquer le paquet, prévenir serait
        // trompeur). Bandeau actionnable (Installer /
        // Plus tard / Ignorer cette version), jamais
        // d'installation automatique ; rien de plus récent
        // ou version ignorée = silence.
        let network = network_config(
            &update_manifest_url, update_channel, &update_public_key);
        if check_updates && network_configured(&network) {
            check_network_update(&app, network, ignored_update.clone(), false);
        } else if check_updates && !update_folder.trim().is_empty() {
            let local_app_data = std::env::var("LOCALAPPDATA").unwrap_or_default();
            let installed = std::env::current_exe()
                .map(|_| current_install_dir(&local_app_data).is_some())
                .unwrap_or(false);
            if installed {
                if let Some(current) = pandia_neuf::install::Version::parse(
                    pandia_neuf::version::current(),
                ) {
                    let notice = match scan_watched_update(
                        &update_folder, &current, &local_app_data,
                        app.get_lang_en(),
                    ) {
                        WatchedUpdate::Found(_, candidate, notes) => {
                            if pandia_neuf::update_trigger::should_offer_update(
                                &candidate, &ignored_update,
                            ) {
                                app.set_update_banner_notes(
                                    pandia_neuf::update_trigger::release_notes_excerpt_lang(
                                        &notes, app.get_lang_en(),
                                    )
                                    .into(),
                                );
                                app.set_update_banner_version(
                                    candidate.to_string().into());
                            }
                            None
                        }
                        WatchedUpdate::Invalid(reason) => Some(
                            if app.get_lang_en() {
                                format!(
                                    "Update check skipped: {reason}.")
                            } else {
                                format!(
                                    "Vérification des mises à jour ignorée : {reason}.")
                            }),
                        WatchedUpdate::None => None,
                    };
                    if let Some(notice) = notice {
                        let existing = app.get_notice().to_string();
                        if existing.is_empty() {
                            app.set_notice(notice.into());
                        } else {
                            app.set_notice(format!("{existing} · {notice}").into());
                        }
                    }
                }
            }
        }
    }
                startup_log("utilitaires demarrage : fin");
            },
        );
        timer
    };
    startup_log("utilitaires differes armes");
    let _timer = {
        let weak = app.as_weak();
        let state = state.clone();
        let metrics = metrics.clone();
        let osc_deadline = osc_deadline.clone();
        let player_timer = player.clone();
        let history_timer = history.clone();
        let current_timer = current_path.clone();
        let resume_timer = pending_resume.clone();
        let notice_timer = pending_notice.clone();
        let history_path_timer = history_path.clone();
        let playlist_timer = playlist.clone();
        let prefs_timer = prefs.clone();
        let quick_timer = quick.clone();
        let track_store_timer = track_store.clone();
        let chapters_timer = chapters.clone();
        let drop_subtitles_timer = pending_drop_subtitles.clone();
        let menu_nav_timer = menu_nav.clone();
        let aspect_lock_timer = aspect_lock.clone();
        let music_timer = music_mode.clone();
        let always_on_top_timer = always_on_top.clone();
        let player_aspect_timer = player.clone();
        let history_clear_timer = history_clear_confirm.clone();
        let history_window_open_timer = history_window_open.clone();
        let history_window_timer = history_window.as_weak();
        let inspector_open_timer = inspector_window_open.clone();
        let inspector_window_timer = inspector_window.as_weak();
        let inspector_query_timer = inspector_query.clone();
        let inspector_snapshot_timer = inspector_snapshot.clone();
        let inspector_status_timer =
            inspector_status_override.clone();
        let settings_window_timer = settings_window.as_weak();
        let log_window_timer = log_window.as_weak();
        let settings_open_timer = settings_window_open.clone();
        let log_open_timer = log_window_open.clone();
        let mut theme_ticks = 0u32;
        // Amorce au thème déjà appliqué par
        // apply_preferences : le premier tick de relecture
        // (~5 s) ne republie rien si Windows n'a pas
        // changé, au lieu d'une publication forcée vers
        // quatre fenêtres jamais montrées (fermeture après
        // quelques secondes du 20 déc. 2026).
        let mut last_theme: Option<pandia_neuf::theme::EffectiveTheme> =
            Some(current_theme(pref_choice(
                &prefs_timer.borrow(), "interface.theme")));
        let screenshot_timer_state = screenshot_state.clone();
        let engine_rx_timer = engine_rx.clone();
        let engine_tx_timer = engine_tx.clone();
        let event_tx_timer = tx.clone();
        let mut last_save = Instant::now();
        // Dernier couple chemin/position écrit : en pause,
        // rien n'a bougé, aucune écriture disque.
        let mut last_saved: Option<(String, i64)> = None;
        let mut notice_seen = String::new(); let mut notice_gen_seen = 0i32; let mut notice_since = Instant::now();
        let mut track_apply_pending = false;
        let mut chapters_pending = false;
        let mut chapter_ticks_duration = 0.0f64;
        let mut track_applied_path = String::new();
        let mut track_applied_at: Option<Instant> = None;
        let mut last_win_size = (0.0f32, 0.0f32);
        // Ratio du verrou à recapturer au prochain fichier
        // vidéo chargé (événement, pas de polling libmpv).
        let mut aspect_refresh_pending = false;
        // Inspecteur : grâce anti-vacillation, et
        // rafraîchissement une fois par seconde
        // (10 cycles) tant qu'il est ouvert.
        // Métadonnées musique : clé du dernier morceau
        // collecté et âge de la collecte (relecture 5 s en
        // présentation audio pour les tags tardifs).
        let mut music_info_key = String::new();
        let mut music_info_ticks = 0u32;
        // Marge vidéo basse libmpv appliquée pour la
        // playlist musique dépliée (pochette dans le carré
        // du haut, jamais centrée sur les 600) : ratio
        // mémorisé pour n'écrire qu'au changement.
        let mut music_margin_applied = 0.0f64;
        // Marges latérales libmpv du bord-à-bord coupé
        // (Layout IINA) : (gauche, droite) appliquées,
        // écrites seulement au changement, comme la marge
        // basse musique qu'elles ne touchent pas.
        let mut edge_margins_applied = (0.0f64, 0.0f64);
        // Heure + batterie plein écran : âge du libellé
        // (relecture 1 s quand la pilule est affichée,
        // immédiate à son apparition) et visibilité du
        // cycle précédent pour détecter l'apparition.
        let mut fs_status_ticks = 0u32;
        let mut fs_status_was_shown = false;
        // Pause/reprise façon IINA (pause_conditions.rs) :
        // modèle pur observé à chaque cycle, réglages
        // relus à chaque cycle (opt-in coupés par défaut).
        let mut pause_conditions =
            pandia_neuf::pause_conditions::PauseConditions::new();
        // Pause veille/verrouillage (taskbar.rs) : le
        // message Windows pause immédiatement, avant la
        // suspension — le cycle de 100 ms peut ne plus
        // tourner. Seulement si le réglage est coché et
        // la lecture tournait : une pause manuelle n'est
        // ni touchée ni adoptée. Le modèle pur adopte
        // cette pause au cycle suivant (média comparé)
        // et la reprend au réveil/déverrouillage.
        let system_pause_pending: Rc<RefCell<Option<String>>> =
            Rc::new(RefCell::new(None));
        {
            let player_away = player_timer.clone();
            let state_away = state.clone();
            let prefs_away = prefs_timer.clone();
            let current_away = current_timer.clone();
            let pending_away = system_pause_pending.clone();
            pandia_neuf::taskbar::set_system_away_handler(Some(Box::new(
                move |away| {
                    if !away {
                        return;
                    }
                    let enabled = prefs_away.try_borrow()
                        .map(|pr| pref_bool(
                            &pr, "general.pause_on_system_away", false))
                        .unwrap_or(false);
                    if !enabled {
                        return;
                    }
                    let playing = state_away.try_borrow()
                        .map(|s| s.has_media && !s.paused)
                        .unwrap_or(false);
                    if !playing {
                        return;
                    }
                    if let Ok(player) = player_away.try_borrow() {
                        if let Some(m) = player.as_ref() {
                            m.set_flag("pause", true);
                            *pending_away.borrow_mut() =
                                Some(current_away.borrow().clone());
                        }
                    }
                },
            )));
        }
        let system_pause_timer = system_pause_pending.clone();
        let mut inspector_absent_ticks = 0u32;
        let mut inspector_refresh_ticks = 0u32;
        // Dernier instantané inspecteur + chemin associé :
        // le rafraîchissement par seconde ne met à jour que
        // position/état/chapitre courant (aucune relecture
        // des pistes), la collecte complète n'a lieu qu'au
        // changement de fichier pendant l'ouverture.
        let mut inspector_full_ticks = 0u32;
        let mut inspector_cache: Option<(
            String,
            pandia_neuf::inspector::InspectorSnapshot,
        )> = None;
        let mut aspect_refresh_tries = 0u32;
        // Récents Windows / Jump List (jump_list.rs) :
        // confirmation différée du chargement, doublon
        // consécutif sauté, réglage historique relu à la
        // décision. Session seulement, aucun chemin loggé.
        // Mode portable/surcharge : aucun ajout aux Récents
        // Windows (ils vivent dans le profil de l'hôte).
        // Échec de pose d'identité au démarrage : aucun
        // ajout non plus (jump_list.rs). Mode et verdict
        // figés pour le processus, comme le dossier de
        // données (settings.rs).
        let mut recent_tracker =
            pandia_neuf::jump_list::RecentTracker::with_shell_allowed(
                pandia_neuf::jump_list::recents_allowed(
                    data_mode, shell_identity_ok));
        // Retour du worker Shell borné (jump_list.rs) :
        // l'ajout tourne hors thread interface (NAS pendu
        // sans gel UI, un en vol + un en file), le tick
        // draine les retours et marque les clés réussies.
        let (recent_done_tx, recent_done_rx) =
            std::sync::mpsc::channel::<
                pandia_neuf::jump_list::RecentCompletion>();
        // Minuterie d'interface 100 ms : elle ne lit que le
        // canal d'événements (aucun polling libmpv) et met à
        // jour la ligne de mesures du prototype.
        let timer = slint::Timer::default();
        let mut first_tick_logged = false;
        // Dernière position effective des sous-titres
        // envoyée à libmpv (remontée OSC comprise) : on
        // n'écrit que sur changement, jamais à chaque tick.
        let mut sub_pos_applied: Option<f64> = None;
        let mut sub_pos_had_media = false;
        timer.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(100), move || {
            let main_tick = STARTUP_MAIN_TICKS.fetch_add(1, Ordering::AcqRel) + 1;
            if !first_tick_logged {
                first_tick_logged = true;
                startup_log("timer principal : premier tick");
            }
            // Moteur lancé seulement boucle UI prouvée
            // vivante : premier frame rendu ET trois ticks
            // principaux. Le lancer dans BeforeRendering le
            // faisait concourir avec le premier paint/swap
            // femtovg et l'initialisation GPU libmpv
            // (fenêtre blanche figée du 20 déc. 2026,
            // journal arrêté après premier tick média).
            if main_tick >= 3
                && FIRST_PRESENTED.load(Ordering::Acquire)
            {
                if let Some(tx) = engine_tx_timer.borrow_mut().take() {
                    startup_log("moteur : lancement apres boucle UI vivante");
                    std::thread::spawn(move || {
                        startup_log("thread moteur : debut Mpv::new");
                        let result = Mpv::new();
                        startup_log(match &result {
                            Ok(_) => "thread moteur : Mpv::new OK",
                            Err(_) => "thread moteur : Mpv::new ECHEC",
                        });
                        let _ = tx.send(result);
                    });
                }
            }
            let Some(app) = weak.upgrade() else { return };
            // Arrivée du moteur différé : installation sur
            // le thread interface, une seule fois. Volume
            // courant et préférences relues à jour, rendu
            // réarmé, notice de démarrage effacée ; échec =
            // notice fatale persistante et rendu tranché
            // pour débloquer un lancement en attente.
            if ENGINE_LOADING.load(Ordering::Acquire) {
                let received = {
                    let mut slot = engine_rx_timer.borrow_mut();
                    match slot.as_ref().map(|rx| rx.try_recv()) {
                        Some(Ok(result)) => {
                            *slot = None;
                            Some(result)
                        }
                        Some(Err(std::sync::mpsc::TryRecvError::Empty)) => None,
                        Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                            *slot = None;
                            Some(Err("thread moteur interrompu".to_string()))
                        }
                        None => None,
                    }
                };
                if let Some(result) = received {
                    startup_log("moteur recu, installation");
                    match result {
                        Ok(m) => {
                            if !m.refused_options.is_empty() {
                                eprintln!("[pandia-neuf] options refusées par libmpv : {:?}", m.refused_options);
                            }
                            // Installation seule ici :
                            // observations, volume et
                            // préférences attendent le
                            // contexte de rendu (bloc
                            // ENGINE_CONFIGURED ci-dessous),
                            // aucune API normale libmpv
                            // avant mpv_render_context_create
                            // sur le thread de rendu.
                            *player_timer.borrow_mut() = Some(m);
                            ENGINE_LOADING.store(false, Ordering::Release);
                            if app.get_notice().as_str()
                                == engine_loading_notice(app.get_lang_en())
                                || app.get_notice().as_str()
                                    == engine_loading_notice(false)
                                || app.get_notice().as_str()
                                    == engine_loading_notice(true)
                            {
                                app.set_notice("".into());
                            }
                            RENDER_INIT_PENDING.store(true, Ordering::Release);
                            app.window().request_redraw();
                        }
                        Err(e) => {
                            ENGINE_LOADING.store(false, Ordering::Release);
                            ENGINE_CONFIGURED.store(true, Ordering::Release);
                            eprintln!("[pandia-neuf] {e}");
                            app.set_notice(
                                pandia_neuf::mpv::engine_unavailable_notice(
                                    app.get_lang_en()).into());
                            RENDER_SETTLED.store(true, Ordering::Release);
                        }
                    }
                }
            }
            // Configuration du moteur, une seule fois,
            // après le contexte de rendu tranché :
            // observations + thread d'événements, volume
            // courant, options des préférences (moteur
            // seulement, jamais réapplication entière de
            // l'interface dans un rappel de minuterie,
            // crash invalid key prouvé le 20 déc. 2026).
            if RENDER_SETTLED.load(Ordering::Acquire)
                && !ENGINE_CONFIGURED.load(Ordering::Acquire)
                && player_timer
                    .try_borrow()
                    .map(|p| p.is_some())
                    .unwrap_or(false)
            {
                ENGINE_CONFIGURED.store(true, Ordering::Release);
                startup_log("configuration moteur : debut");
                if let Some(m) = player_timer.borrow_mut().as_mut() {
                    m.spawn_event_thread(event_tx_timer.clone());
                    m.set_double("volume", app.get_volume() as f64);
                }
                let (props, log) = {
                    let pr = prefs_timer.borrow();
                    let log = if pref_bool(&pr, "advanced.logging", false) {
                        Settings::data_dir()
                            .join("pandia-neuf.log")
                            .to_string_lossy()
                            .into_owned()
                    } else {
                        String::new()
                    };
                    (pr.mpv_properties(), log)
                };
                if let Some(m) = player_timer.borrow().as_ref() {
                    for (k, v) in props {
                        m.set_string(&k, &v);
                    }
                    m.set_string("log-file", &log);
                }
                startup_log("configuration moteur : fin");
            }
            // Anti-réentrance : aucun emprunt RefCell ne traverse
            // un appel interface/libmpv/E/S. On collecte les
            // effets de bord, on mute l'état par emprunts courts,
            // puis on applique les effets emprunts relâchés.
            // Si l'état est déjà emprunté (callback réentrant),
            // on reporte ce cycle SANS consommer le canal :
            // aucun événement n'est perdu, ils seront traités
            // au cycle suivant au lieu de paniquer.
            if state.try_borrow().is_err() { log_guard_skip(&TIMER_SKIP_LOGGED, "cycle minuterie"); return; }
            // Thème vivant : relecture Windows toutes les
            // 5 s (50 cycles), Système comme contraste
            // élevé (il peut s'activer sous Clair/Sombre),
            // appliqué sans relance à toutes les fenêtres.
            // Publication seulement sur changement réel :
            // aucun repaint périodique inutile. Les
            // fenêtres séparées copient la palette à leur
            // publication, donc aucune ne reste en retard.
            theme_ticks += 1;
            if theme_ticks >= 50 {
                theme_ticks = 0;
                let choice = pref_choice(&prefs_timer.borrow(), "interface.theme");
                let theme = current_theme(choice);
                if last_theme == Some(theme) {
                    // Rien n'a changé côté Windows.
                } else {
                last_theme = Some(theme);
                startup_log("theme : publication debut");
                publish_palette(&app.global::<Palette>(), theme);
                // Fenêtres secondaires ouvertes seulement :
                // fermées, elles recopient la palette à
                // l'ouverture (copy_palette), inutile de
                // réveiller quatre fenêtres jamais montrées.
                if history_window_open_timer.get() {
                    if let Some(w) = history_window_timer.upgrade() { publish_palette(&w.global::<Palette>(), theme); }
                }
                if settings_open_timer.get() {
                    if let Some(w) = settings_window_timer.upgrade() { publish_palette(&w.global::<Palette>(), theme); }
                }
                if log_open_timer.load(Ordering::SeqCst) {
                    if let Some(w) = log_window_timer.upgrade() { publish_palette(&w.global::<Palette>(), theme); }
                }
                if inspector_open_timer.get() {
                    if let Some(w) = inspector_window_timer.upgrade() { publish_palette(&w.global::<Palette>(), theme); }
                }
                startup_log("theme : publication fin");
                }
            }
            let mut queue = EventQueue::new(256);
            while let Ok(ev) = rx.try_recv() {
                queue.push(ev);
            }
            let mut notice: Option<String> = None;
            let mut has_media_ui: Option<bool> = None;
            let mut audio_only_ui: Option<bool> = None;
            // Transitions musique/mini décidées pendant le
            // drain, appliquées dans l'ordre après lui
            // (aucun emprunt ne traverse l'application).
            let mut music_transitions: Vec<pandia_neuf::music_mode::Transition> =
                Vec::new();
            let mut resume_seek: Option<f64> = None;
            let mut playlist_next: Option<usize> = None;
            let mut dropped_subtitles: Vec<String> = Vec::new();
            let mut quit = false;
            for ev in queue.drain() {
                match ev {
                    PlayerEvent::Position(p) => state.borrow_mut().position_s = p,
                    PlayerEvent::Duration(d) => state.borrow_mut().duration_s = d,
                    PlayerEvent::Paused(p) => state.borrow_mut().paused = p,
                    PlayerEvent::Volume(v) => state.borrow_mut().volume = v,
                    PlayerEvent::Muted(v) => state.borrow_mut().muted = v,
                    PlayerEvent::Speed(v) => state.borrow_mut().speed = v,
                    PlayerEvent::Buffered(v) => {
                        state.borrow_mut().buffered_ahead_s = v;
                    }
                    PlayerEvent::Title(t) => {
                        if !t.is_empty() { state.borrow_mut().title = t; }
                    }
                    PlayerEvent::FileLoaded => {
                        // Média réellement chargé : armer
                        // l'ajout aux récents Windows sur
                        // l'identité courante, tranché après
                        // stabilisation (jump_list.rs) —
                        // jamais une simple tentative.
                        recent_tracker.on_file_loaded(
                            &current_timer.borrow().clone(),
                            Instant::now());
                        let (subs, at) = std::mem::take(
                            &mut *drop_subtitles_timer.borrow_mut());
                        dropped_subtitles = match at {
                            Some(at) if at.elapsed().as_secs() <= 60 => subs,
                            _ => Vec::new(),
                        };
                        track_apply_pending = true;
                        chapters_pending = true;
                        aspect_refresh_pending = true;
                        aspect_refresh_tries = 0;
                        chapter_ticks_duration = 0.0;
                        has_media_ui = Some(true);
                        notice = Some(String::new());
                        // Reprise : décision différée (resume.rs)
                        // après stabilisation Path/PlaylistPos,
                        // identité vérifiée — jamais de seek sur
                        // un autre média que celui visé.
                        if let Some(pending) =
                            resume_timer.borrow_mut().as_mut()
                        {
                            pending.mark_loaded(Instant::now());
                        }
                        // Notice prioritaire (échec de corbeille
                        // puis reprise) : elle remplace le
                        // message de reprise, le seek reste.
                        if let Some(priority) = notice_timer.borrow_mut().take() {
                            notice = Some(priority);
                        }
                    }
                    PlayerEvent::PlaylistPos(pos) => {
                        if pos >= 0 {
                            let item = {
                                let mut pl = playlist_timer.borrow_mut();
                                pl.set_current(pos as usize);
                                pl.items().get(pos as usize).cloned()
                            };
                            if let Some(it) = item {
                                *current_timer.borrow_mut() =
                                    it.path.to_string_lossy().into_owned();
                                // Morceau/film suivant : la
                                // présentation suit le fichier
                                // (MP3 = carré auto, film après
                                // MP3 auto = retour fenêtre film,
                                // musique manuelle = inchangée).
                                let had_media = state.borrow().has_media;
                                let audio = is_audio(&it.path);
                                state.borrow_mut().open_media(it.title.clone(), audio);
                                let ctx = window_context(&app);
                                music_transitions.push(
                                    music_timer.borrow_mut().on_media(audio, had_media, &ctx));
                                has_media_ui = Some(true);
                            }
                        }
                    }
                    PlayerEvent::Path(path) => {
                        if !path.is_empty() {
                            // Path tardif juste après FileLoaded :
                            // réappliquer pour le bon fichier.
                            if track_applied_at.is_some_and(|at| at.elapsed().as_secs() < 2)
                                && track_applied_path != path {
                                track_apply_pending = true;
                            }
                            *current_timer.borrow_mut() = path.clone();
                            let mut pl = playlist_timer.borrow_mut();
                            if let Some(i) = pl.items().iter()
                                .position(|it| it.path.to_string_lossy() == path)
                            { pl.set_current(i); }
                        }
                    }
                    PlayerEvent::EndFile(reason) => {
                        use pandia_neuf::events::EndFileReason;
                        match reason {
                            EndFileReason::Eof => {
                                // Pas d'effacement de reprise ici :
                                // EndFile de l'ancien média arrive
                                // après l'armement du nouveau
                                // (loadfile replace) et effacerait
                                // une reprise légitime. Identité +
                                // péremption (resume.rs) tranchent.
                                // Enchaînement en sautant les
                                // absents grisés façon IINA :
                                // jamais `playlist-next` libmpv
                                // sur un fichier disparu (erreur
                                // = retour à l'état vide). Rebouclage
                                // seulement en boucle liste.
                                let (target, skipped) = {
                                    let mut pl =
                                        playlist_timer.borrow_mut();
                                    let wrap = pl.loop_mode()
                                        == pandia_neuf::panels::LoopMode::Playlist;
                                    find_step_target(
                                        &mut pl, true, wrap)
                                };
                                if let Some(index) = target {
                                    // libmpv enchaîne déjà seul sur
                                    // l'élément suivant : le relancer
                                    // ici le rechargeait ou le
                                    // ramenait à zéro juste après son
                                    // démarrage. On n'intervient que
                                    // pour sauter un absent.
                                    if skipped > 0 {
                                        playlist_next = Some(index);
                                    }
                                    if skipped > 0 {
                                        // Notice prioritaire du
                                        // prochain FileLoaded,
                                        // sinon il l'effacerait.
                                        let mut pending =
                                            notice_timer.borrow_mut();
                                        if pending.is_none() {
                                            *pending = Some(
                                                pandia_neuf::playlist_ops::skipped_missing_notice(
                                                    skipped));
                                        }
                                    }
                                } else if state.borrow().has_media
                                    && pref_bool(&prefs_timer.borrow(),
                                        "general.quit_after_playback", false) {
                                    quit = true;
                                } else {
                                    state.borrow_mut().paused = true;
                                    if skipped > 0 {
                                        notice = Some(if app.get_lang_en() {
                                            format!(
                                                "End of the list: {}",
                                                pandia_neuf::playlist_ops::skipped_missing_notice(
                                                    skipped))
                                        } else {
                                            format!(
                                                "Fin de la liste : {}",
                                                pandia_neuf::playlist_ops::skipped_missing_notice(
                                                    skipped))
                                        });
                                    }
                                }
                            }
                            EndFileReason::Redirect => {}
                            _ => { state.borrow_mut().paused = true; }
                        }
                    }
                    PlayerEvent::EofReached(reached) => {
                        // Jamais en boucle, jamais s'il reste
                        // un élément lisible après : eof-reached
                        // peut passer à vrai avant le
                        // rebouclage ou l'enchaînement libmpv,
                        // quitter serait un bug.
                        let no_next = reached && {
                            let mut pl = playlist_timer.borrow_mut();
                            pl.loop_mode()
                                == pandia_neuf::panels::LoopMode::Off
                                && find_step_target(&mut pl, true, false)
                                    .0
                                    .is_none()
                        };
                        if no_next
                            && state.borrow().has_media
                            && pref_bool(&prefs_timer.borrow(),
                                "general.quit_after_playback", false)
                        {
                            quit = true;
                        }
                    }
                    PlayerEvent::Error(e) => {
                        // Chargement qui n'a pas tenu : aucun
                        // ajout aux récents Windows.
                        recent_tracker.on_error();
                        // Une notice de reprise en attente ne
                        // doit pas resurgir sur un autre film.
                        // La reprise armée, elle, est tranchée
                        // par identité/péremption : un Error
                        // tardif de l'ancien média ne doit pas
                        // effacer celle du nouveau.
                        *notice_timer.borrow_mut() = None;
                        state.borrow_mut().close_media();
                        has_media_ui = Some(false);
                        audio_only_ui = Some(false);
                        notice = Some(e);
                        // Erreur : retour à l'état vide propre,
                        // musique/mini oubliés, premier plan
                        // rendu au réglage utilisateur.
                        music_transitions.push(music_timer.borrow_mut().on_close());
                    }
                    PlayerEvent::FrameDrops(d) => {
                        try_with_mut(&metrics, |m| m.record_frame_drops(d));
                        // Images perdues en masse : notice
                        // honnête une seule fois par média.
                        // L'ancien message promettait de
                        // couper une interpolation déjà
                        // inactive (audit 23 déc. 2026).
                        let mut s = state.borrow_mut();
                        if d > 120 && !s.dropped_frames_notice_shown {
                            s.dropped_frames_notice_shown = true;
                            notice = Some(video_notice(
                                "Images perdues : la lecture a du mal à suivre",
                                "Dropped frames: playback is struggling to keep up",
                                app.get_lang_en()).into());
                            eprintln!("[pandia-neuf] frame-drop-count={d}");
                        }
                    }
                    // Périphériques audio : le menu plat ne
                    // les liste plus (absents de Nami), le
                    // choix vit aux réglages rapides, relu à
                    // l'ouverture ; aucun rafraîchissement.
                    PlayerEvent::AudioDeviceChanged(_)
                    | PlayerEvent::AudioDeviceListChanged(_) => {}
                }
            }
            // Choix de pistes du fichier chargé : après le
            // drain, current_path reflète le dernier Path /
            // PlaylistPos du même cycle.
            if track_apply_pending {
                let path = current_timer.borrow().clone();
                if !path.is_empty() {
                    track_apply_pending = false;
                    track_applied_path = path.clone();
                    track_applied_at = Some(Instant::now());
                    let choices = track_store_timer.borrow().get(&path).cloned();
                    let (audio_pref, sub_pref) = {
                        let pr = prefs_timer.borrow();
                        let advanced = pref_text(&pr, "advanced.mpv_options");
                        (advanced_language_override(&advanced, "alang")
                            .unwrap_or_else(|| preferred_languages(
                                &pref_text(&pr, "audio.preferred_languages"))),
                         advanced_language_override(&advanced, "slang")
                            .unwrap_or_else(|| preferred_languages(
                                &pref_text(&pr, "subtitles.preferred_languages"))))
                    };
                    if let Some(m) = player_timer.borrow().as_ref() {
                        apply_track_choices(m, choices, &audio_pref, &sub_pref);
                    }
                }
            }
            // Sous-titres déposés avec ce film : après les
            // choix mémorisés, le dépôt explicite gagne.
            if !dropped_subtitles.is_empty() {
                let path = current_timer.borrow().clone();
                let added = match player_timer.borrow().as_ref() {
                    Some(m) => add_subtitle_files(
                        m, &track_store_timer, &path, &dropped_subtitles),
                    None => 0,
                };
                if added > 0 {
                    notice = Some(match notice.take() {
                        Some(prev) if !prev.is_empty() =>
                            if app.get_lang_en() {
                                format!("{prev} · Dropped subtitles added")
                            } else {
                                format!("{prev} · Sous-titres déposés ajoutés")
                            },
                        _ => video_notice(
                            "Sous-titres déposés ajoutés",
                            "Dropped subtitles added",
                            app.get_lang_en()).into(),
                    });
                }
            }
            // Chapitres du fichier chargé, pour l'aperçu de
            // seek et ses repères (borne anti-gel 1 000).
            if chapters_pending {
                chapters_pending = false;
                let list = player_timer.borrow().as_ref().map(|m| {
                    let n = m.get_i64("chapter-list/count")
                        .unwrap_or(0).clamp(0, 1000) as usize;
                    (0..n).map(|i| {
                        let t = m.get_string(&format!("chapter-list/{i}/title"))
                            .unwrap_or_else(|| format!("Chapitre {}", i + 1));
                        let at: f64 = m.get_string(&format!("chapter-list/{i}/time"))
                            .and_then(|v| v.parse().ok()).unwrap_or(0.0);
                        Chapter { title: t, start_secs: at }
                    }).collect::<Vec<_>>()
                });
                if let Some(list) = list {
                    let loaded = Chapters::new(list);
                    chapter_ticks_duration = state.borrow().duration_s;
                    let fractions = pandia_neuf::seek_preview::chapter_fractions(
                        &loaded, chapter_ticks_duration);
                    *chapters_timer.borrow_mut() = loaded;
                    app.set_chapter_fractions(
                        slint::ModelRc::new(slint::VecModel::from(fractions)));
                }
            }
            // Durée arrivée après FileLoaded : recalculer les
            // repères une fois, pas à chaque cycle.
            {
                let duration = state.borrow().duration_s;
                if duration > 0.0 && (duration - chapter_ticks_duration).abs() > 0.5 {
                    chapter_ticks_duration = duration;
                    let fractions = {
                        let ch = chapters_timer.borrow();
                        pandia_neuf::seek_preview::chapter_fractions(&ch, duration)
                    };
                    app.set_chapter_fractions(
                        slint::ModelRc::new(slint::VecModel::from(fractions)));
                }
            }
            // Récents Windows / Jump List (jump_list.rs) :
            // ajout seulement si le chargement confirmé est
            // toujours le média courant après stabilisation
            // et si l'historique est activé à cet instant.
            // Dispatch hors thread interface sur le worker
            // borné, retours drainés ici ; historique coupé
            // = attente en file jetée. Aucun emprunt vivant
            // pendant le dispatch.
            {
                let current = current_timer.borrow().clone();
                let has_media = state.borrow().has_media;
                let record = pref_bool(
                    &prefs_timer.borrow(),
                    "general.record_history", true);
                if !record {
                    recent_tracker.cancel_queued();
                }
                pandia_neuf::jump_list::drain_recent_completions(
                    &mut recent_tracker,
                    &recent_done_rx,
                    &recent_done_tx);
                if let Some(job) = recent_tracker.poll(
                    &current, has_media, record, Instant::now())
                {
                    pandia_neuf::jump_list::dispatch_recent_job(
                        &mut recent_tracker, job, &recent_done_tx);
                }
            }
            // Décision de reprise (resume.rs) : identité du
            // média courant vérifiée après stabilisation.
            {
                use pandia_neuf::resume::ResumeDecision;
                let current = current_timer.borrow().clone();
                let decision = resume_timer.borrow().as_ref()
                    .map(|pending| pending.decision(&current, Instant::now()));
                match decision {
                    Some(ResumeDecision::Seek(at)) => {
                        *resume_timer.borrow_mut() = None;
                        resume_seek = Some(at);
                        if notice.as_deref().is_none_or(|n| n.is_empty())
                            && osd_settings(&prefs_timer.borrow()).should_show(
                                pandia_neuf::osd_settings::OsdCategory::Start)
                        {
                            notice = Some(if app.get_lang_en() {
                                format!(
                                    "Resumed at {}",
                                    pandia_neuf::fmt_time(at))
                            } else {
                                format!(
                                    "Reprise à {}",
                                    pandia_neuf::fmt_time(at))
                            });
                        }
                    }
                    Some(ResumeDecision::Discard) => {
                        *resume_timer.borrow_mut() = None;
                    }
                    _ => {}
                }
            }
            // Effets libmpv, aucun emprunt d'état vivant.
            if let Some(at) = resume_seek {
                if let Some(m) = player_timer.borrow().as_ref() {
                    m.command(&["seek", &format!("{at}"), "absolute"]);
                }
            }
            if let Some(index) = playlist_next {
                // Seul lisible en boucle liste : relecture
                // depuis le début (seek), pas play-index
                // sur l'élément déjà courant en fin.
                let restart = playlist_timer.borrow()
                    .current_index() == Some(index);
                if let Some(m) = player_timer.borrow().as_ref() {
                    if restart {
                        m.command(&["seek", "0", "absolute"]);
                    } else {
                        m.command(&[
                            "playlist-play-index",
                            &format!("{index}"),
                        ]);
                    }
                    m.set_flag("pause", false);
                }
                playlist_timer.borrow_mut().set_current(index);
            }
            state.borrow_mut().sanitize();
            // Instantané d'état possédé pour l'interface et la
            // sauvegarde de reprise (toutes les 5 s de lecture).
            // Transitions musique du drain, puis observation
            // périodique (capture différée plein écran/
            // maximisé, suivi du carré déplacé, recadrage si
            // le système a maximisé le carré).
            for transition in music_transitions {
                apply_music_transition(
                    &app, &music_timer, transition,
                    always_on_top_timer.get(), &aspect_lock_timer);
            }
            // Glissement de fenêtre en cours : le poll attend
            // l'arrivée, un rectangle intermédiaire observé
            // corromprait la hauteur affichée ou lutterait
            // contre l'animation (240 ms, au plus 3 cycles).
            if !window_animation_running() {
                let ctx = window_context(&app);
                let transition = music_timer.borrow_mut().poll(&ctx);
                if transition.action != pandia_neuf::music_mode::WindowAction::None
                    || transition.notice.is_some()
                {
                    apply_music_transition(
                        &app, &music_timer, transition,
                        always_on_top_timer.get(), &aspect_lock_timer);
                }
            }
            // Playlist musique dépliée (cahier §8) :
            // hauteur préférée relue du réglage (édition dans
            // les Réglages prise en compte au prochain
            // dépliage, jamais en plein glisser), puis
            // réconciliation panneau playlist ouvert/fermé
            // avec la géométrie dépliée/carré, tous chemins
            // confondus (menu, raccourci, Échap, croix) ; le
            // bouton zone basse synchronise en plus
            // immédiatement au geste.
            {
                let pref_h = pref_num(
                    &prefs_timer.borrow(),
                    "interface.music_playlist_height",
                    300.0,
                ) as f32;
                music_timer.borrow_mut().set_playlist_height_pref(pref_h);
                let ctx = window_context(&app);
                let transition = music_timer
                    .borrow_mut()
                    .sync_playlist(app.get_playlist_open(), &ctx);
                if transition.action != pandia_neuf::music_mode::WindowAction::None {
                    apply_music_transition(
                        &app, &music_timer, transition,
                        always_on_top_timer.get(), &aspect_lock_timer);
                }
            }
            // Pochette/film au-dessus de la zone basse
            // musique permanente : marge basse libmpv égale
            // à la zone 96/88 × k, plus la playlist affichée
            // quand elle est dépliée (hauteur tirée et aperçu
            // compris), remise à zéro en mini ou à la sortie
            // musique. Écriture au changement seulement.
            {
                let desired = music_timer.borrow()
                    .bottom_margin_ratio(app.get_compact_interface()) as f64;
                if (desired - music_margin_applied).abs() > 0.001 {
                    if let Some(m) = player_timer.borrow().as_ref() {
                        m.set_double("video-margin-ratio-bottom", desired);
                    }
                    music_margin_applied = desired;
                }
            }
            // Vidéo bord à bord coupée (Layout IINA) :
            // contenue hors du panneau ouvert par la marge
            // latérale libmpv du côté du panneau, selon sa
            // largeur affichée et la fenêtre courantes
            // (redimensionnement et glisser du bord suivis
            // au cycle suivant). Réactivé, panneau fermé ou
            // musique/mini (carré verrouillé, pochette pleine) : marges à zéro. La
            // marge basse musique ci-dessus est indépendante
            // et reste telle quelle.
            {
                let win_w = logical_window_size(&app).w;
                let (playlist_slot, settings_slot) =
                    sidebar_slots(&app);
                let desired = pandia_neuf::layout::edge_to_edge_margins(
                    app.get_edge_to_edge(),
                    music_timer.borrow().playlist_expanded()
                        || music_timer.borrow().is_active()
                        || music_timer.borrow().is_mini(),
                    playlist_slot,
                    settings_slot,
                    pandia_neuf::layout::proportion_k(win_w),
                    win_w,
                );
                if (desired.0 - edge_margins_applied.0).abs() > 0.0005
                    || (desired.1 - edge_margins_applied.1).abs() > 0.0005
                {
                    if let Some(m) = player_timer.borrow().as_ref() {
                        // Zéro d'abord : un changement de
                        // côté ne doit jamais montrer une
                        // image à double marge.
                        if desired.0 == 0.0 {
                            m.set_double("video-margin-ratio-left", desired.0);
                            m.set_double("video-margin-ratio-right", desired.1);
                        } else {
                            m.set_double("video-margin-ratio-right", desired.1);
                            m.set_double("video-margin-ratio-left", desired.0);
                        }
                    }
                    edge_margins_applied = desired;
                }
            }
            let music_active = music_timer.borrow().is_active();
            let music_mini = music_timer.borrow().is_mini();
            // Miroir présentation dans l'état composé :
            // musique = carré actif, sinon vidéo/état vide.
            {
                let mut s = state.borrow_mut();
                s.mode = if !s.has_media {
                    pandia_neuf::state::MainMode::Welcome
                } else if music_active {
                    pandia_neuf::state::MainMode::Music
                } else {
                    pandia_neuf::state::MainMode::Video
                };
            }
            let (has_media, paused, speed, title, progress, pos_s, dur_s, volume, muted, music) = {
                let s = state.borrow();
                (s.has_media, s.paused, s.speed, s.title.clone(), s.progress(),
                 s.position_s, s.duration_s, s.volume, s.muted,
                 // Pochette/panda affichés : fichier audio ou
                 // carré musique sur un film (image masquée).
                 s.audio_only || music_active)
            };
            // Pause/reprise façon IINA (pause_conditions.rs) :
            // observation du cycle, action libmpv sans
            // emprunt vivant. Réglages coupés par défaut :
            // aucun effet tant que l'utilisateur n'a pas
            // coché. Jamais de reprise d'une pause manuelle.
            {
                use pandia_neuf::pause_conditions::{Action, Config, Observation};
                let config = {
                    let pr = prefs_timer.borrow();
                    Config {
                        pause_minimized: pref_bool(
                            &pr, "general.pause_when_minimized", false),
                        pause_inactive: pref_bool(
                            &pr, "general.pause_when_inactive", false),
                        play_on_fullscreen_enter: pref_bool(
                            &pr, "general.play_on_fullscreen_enter", false),
                        pause_on_fullscreen_exit: pref_bool(
                            &pr, "general.pause_on_fullscreen_exit", false),
                        pause_on_system_away: pref_bool(
                            &pr, "general.pause_on_system_away", false),
                    }
                };
                let media_id = current_timer.borrow().clone();
                // Pause posée au message Windows pour ce
                // média précis, consommée une fois : un
                // changement de média entre le message et
                // ce cycle ne la fait pas adopter par la
                // nouvelle piste.
                let system_pause_applied = system_pause_timer
                    .borrow_mut()
                    .take()
                    .is_some_and(|pending| pending == media_id);
                let action = pause_conditions.observe(&config, &Observation {
                    media_id,
                    has_media,
                    paused,
                    minimized: app.window().is_minimized(),
                    active: pandia_foreground(),
                    fullscreen: app.window().is_fullscreen(),
                    system_away: pandia_neuf::taskbar::system_away(),
                    system_pause_applied,
                });
                match action {
                    Action::Pause => {
                        if let Some(m) = player_timer.borrow().as_ref() {
                            m.set_flag("pause", true);
                        }
                    }
                    Action::Resume => {
                        if let Some(m) = player_timer.borrow().as_ref() {
                            m.set_flag("pause", false);
                        }
                    }
                    Action::None => {}
                }
            }
            if has_media && last_save.elapsed().as_secs() >= 5 {
                last_save = Instant::now();
                let path = current_timer.borrow().clone();
                let record = pref_bool(&prefs_timer.borrow(), "general.record_history", true);
                let saved = (path.clone(), pos_s as i64);
                if !path.is_empty() && record
                    && last_saved.as_ref() != Some(&saved)
                {
                    last_saved = Some(saved);
                    let snapshot = {
                        let mut h = history_timer.borrow_mut();
                        h.update_progress(&path, pos_s, dur_s);
                        h.clone()
                    };
                    let _ = snapshot.save_to(&history_path_timer);
                }
            }
            // Interface : plus aucun emprunt vivant ici.
            if let Some(v) = has_media_ui { app.set_has_media(v); }
            if let Some(v) = audio_only_ui { app.set_audio_only(v); }
            if let Some(n) = notice { app.set_notice(n.into()); }
            app.set_paused(paused);
            app.set_speed(speed as f32);
            app.set_audio_only(music);
            app.set_music_mode(music_active);
            app.set_mini_mode(music_mini);
            // Titre/artiste/pochette du morceau : collecte au
            // changement de fichier puis toutes les 5 s en
            // présentation audio (tags/piste albumart
            // tardifs), publication seulement si ça change.
            // Pendant un film hors musique : aucune lecture.
            if has_media && music {
                music_info_ticks += 1;
                let key = format!("{}\n{}", current_timer.borrow().clone(), title);
                if key != music_info_key || music_info_ticks >= 50 {
                    music_info_key = key;
                    music_info_ticks = 0;
                    if let Some((info, cover)) = player_timer.borrow().as_ref()
                        .map(|m| collect_music_info(m, &title))
                    {
                        if app.get_music_title().as_str() != info.title {
                            app.set_music_title(info.title.into());
                        }
                        if app.get_music_subtitle().as_str() != info.subtitle {
                            app.set_music_subtitle(info.subtitle.into());
                        }
                        if app.get_music_cover() != cover {
                            app.set_music_cover(cover);
                        }
                    }
                }
            } else {
                music_info_key.clear();
                music_info_ticks = 0;
                if app.get_music_cover() {
                    app.set_music_cover(false);
                }
            }
            // Fenêtre Inspecteur séparée ouverte : instantané
            // rafraîchi une fois par seconde pour une
            // position et un chapitre courant vivants
            // (publication seulement si les lignes changent,
            // défilement préservé). Média disparu durablement
            // (fin de playlist, retour sans média, erreur) :
            // la fenêtre reste ouverte sur l'état vide
            // honnête après la même grâce de 5 cycles, puis
            // repart au média suivant.
            // Fermée : aucune lecture libmpv, aucun polling.
            if inspector_open_timer.get() && !has_media {
                inspector_absent_ticks += 1;
            } else {
                inspector_absent_ticks = 0;
            }
            if inspector_open_timer.get()
                && inspector_absent_ticks >= 5
            {
                inspector_absent_ticks = 0;
                if inspector_snapshot_timer.borrow().is_some() {
                    *inspector_snapshot_timer.borrow_mut() = None;
                    *lock_tolerant(&inspector_status_timer) = None;
                    inspector_cache = None;
                    if let Some(window) =
                        inspector_window_timer.upgrade()
                    {
                        let query_text =
                            inspector_query_timer.borrow().clone();
                        publish_inspector(
                            &app, &window, None, &query_text, None,
                        );
                    }
                }
            } else if inspector_open_timer.get() && has_media {
                inspector_refresh_ticks += 1;
                if inspector_refresh_ticks >= 10 {
                    inspector_refresh_ticks = 0;
                    // Clé de cache : chemin + titre (un flux
                    // sans chemin local se distingue par son
                    // titre, un épisode par son chemin).
                    let path = format!(
                        "{}\n{}", current_timer.borrow().clone(), title);
                    // Collecte complète aussi toutes les 5 s :
                    // pistes/métadonnées arrivées après
                    // l'ouverture (démuxer lent, sous-titre
                    // externe, hwdec) ne restent pas périmées.
                    inspector_full_ticks += 1;
                    let cached = inspector_full_ticks < 5
                        && inspector_cache.as_ref()
                            .is_some_and(|(cached_path, _)| *cached_path == path);
                    if !cached {
                        inspector_full_ticks = 0;
                        // Nouveau média : l'ancienne notice de
                        // copie ne décrit plus ces lignes.
                        if inspector_cache.as_ref().is_some_and(
                            |(cached_path, _)| *cached_path != path)
                        {
                            *lock_tolerant(
                                &inspector_status_timer) = None;
                        }
                    }
                    let snapshot = if cached {
                        // Même fichier : position/état depuis
                        // l'état déjà suivi, chapitre courant
                        // relu seul (une propriété), pistes et
                        // chapitres de l'instantané inchangés.
                        let chapter = player_timer.borrow().as_ref()
                            .and_then(|m| m.get_i64("chapter"))
                            .and_then(|c| usize::try_from(c).ok());
                        if let Some((_, snapshot)) = inspector_cache.as_mut() {
                            snapshot.position_s = Some(pos_s);
                            // Durée redevenue inconnue (flux) :
                            // « — » honnête, pas l'ancien chiffre.
                            snapshot.duration_s =
                                (dur_s > 0.0).then_some(dur_s);
                            snapshot.paused = paused;
                            snapshot.speed = Some(speed);
                            snapshot.current_chapter = chapter;
                            Some(snapshot.clone())
                        } else {
                            None
                        }
                    } else if let Some(snapshot) =
                        player_timer.borrow().as_ref()
                            .map(|m| collect_inspector(m, &current_timer.borrow().clone()))
                    {
                        // Fichier changé fenêtre ouverte (épisode
                        // suivant) : collecte complète, jamais
                        // les infos de l'ancien film.
                        inspector_cache =
                            Some((path, snapshot.clone()));
                        Some(snapshot)
                    } else {
                        None
                    };
                    if let Some(snapshot) = snapshot {
                        *inspector_snapshot_timer.borrow_mut() =
                            Some(snapshot.clone());
                        if let Some(window) =
                            inspector_window_timer.upgrade()
                        {
                            let query_text =
                                inspector_query_timer.borrow().clone();
                            let notice = lock_tolerant(
                                &inspector_status_timer).clone();
                            publish_inspector(
                                &app,
                                &window,
                                Some(&snapshot),
                                &query_text,
                                notice.as_deref(),
                            );
                        }
                    }
                }
            } else {
                inspector_refresh_ticks = 0;
                if !inspector_open_timer.get() {
                    inspector_cache = None;
                }
            }
            // Titre centré façon IINA : nom propre du
            // média, jamais la queue technique du fichier
            // (« Clayface 2026 1h48min », capture 23 déc.
            // 15 h) ; la durée vit dans la barre de
            // lecture. Un vrai titre différent du nom de
            // fichier n'est jamais tronqué.
            let display_title =
                pandia_neuf::menus::clean_media_label(
                    &current_timer.borrow(), Some(&title))
                .unwrap_or_else(|| title.clone());
            app.set_media_title(display_title.into());
            app.set_progress(progress);
            // Zone tampon distincte, flux réseau à durée
            // connue seulement (state::buffered_progress).
            app.set_buffered_progress(state.borrow()
                .buffered_progress(pandia_neuf::launch::is_stream_url(
                    &current_timer.borrow())));
            app.set_pos_label(pandia_neuf::fmt_time(pos_s).into());
            // Curseur seek accessible : secondes arrondies,
            // republiées seulement au changement pour ne pas
            // reconstruire l'arbre UIA à chaque tick.
            let pos_secs = if pos_s.is_finite() && pos_s > 0.0 {
                pos_s.round() as f32
            } else { 0.0 };
            if (app.get_pos_secs() - pos_secs).abs() >= 0.5 {
                app.set_pos_secs(pos_secs);
            }
            let dur_secs = if dur_s.is_finite() && dur_s > 0.0 {
                dur_s.round() as f32
            } else { 0.0 };
            if (app.get_dur_secs() - dur_secs).abs() >= 0.5 {
                app.set_dur_secs(dur_secs);
            }
            // Étiquette durée totale/restant : préférence
            // unique, basculée au clic sur l'étiquette ou
            // dans Réglages > Interface.
            app.set_dur_label(pandia_neuf::osd_time::duration_label(
                pos_s, dur_s,
                pref_bool(&prefs_timer.borrow(),
                    "interface.show_remaining_time", false)).into());
            app.set_volume(volume as f32);
            app.set_muted(muted);
            let win = app.window().size();
            let scale = app.window().scale_factor().max(0.1);
            let (w, h) = (win.width as f32 / scale, win.height as f32 / scale);
            // Musique : l'échelle suit le carré réel
            // proportionnel à l'écran (384/300 sur 1920),
            // sinon fenêtre agrandie mais contrôles restés
            // à l'échelle 300. Hors musique, proportion
            // fenêtre habituelle.
            app.set_k(if music_active {
                music_timer.borrow().size()
                    / pandia_neuf::music_mode::MUSIC_SIZE
            } else {
                pandia_neuf::layout::proportion_k(w)
            });
            // Fenêtre redimensionnée menu ouvert : la cascade
            // serait mal placée, on ferme comme les menus
            // natifs plutôt que de la laisser flotter.
            if app.get_menu_open() && last_win_size.0 > 0.0
                && ((w - last_win_size.0).abs() > 1.0
                    || (h - last_win_size.1).abs() > 1.0) {
                *menu_nav_timer.borrow_mut() = None;
                publish_menu(&app, None, 0.0);
            }
            // Verrou d'aspect : même minuterie existante,
            // aucun polling nouveau. Nouveau fichier :
            // ratio recapturé d'abord (forme du nouveau
            // film), puis observation/correction du tirage.
            {
                let mut lock = aspect_lock_timer.get();
                if lock.is_enabled() {
                    let suspension = aspect_suspension(&app, has_media, music);
                    let bounds = window_bounds(&app);
                    let current = pandia_neuf::aspect_lock::WindowSize::new(w, h);
                    if aspect_refresh_pending && has_media && !music {
                        // Sans repli fenêtre ici : un ratio
                        // illisible garde l'ancien (voir
                        // refresh_ratio), taille nulle = pas
                        // de repli possible. Si libmpv n'a pas
                        // encore décodé (dwidth/dheight absents),
                        // on réessaie au tick suivant, borné à
                        // ~5 s : jamais l'ancien ratio gardé
                        // pour toujours, jamais de lecture sans fin.
                        let dims = display_dims(&player_aspect_timer);
                        aspect_refresh_tries += 1;
                        if dims.is_some() || aspect_refresh_tries >= 50 {
                            aspect_refresh_pending = false;
                        }
                        if let Some(snap) = lock.refresh_ratio(
                            pandia_neuf::aspect_lock::ratio_from_display(
                                dims.map(|d| d.0),
                                dims.map(|d| d.1),
                                pandia_neuf::aspect_lock::WindowSize::new(0.0, 0.0),
                            ),
                            current,
                            bounds,
                            suspension.is_suspended(),
                        ) {
                            aspect_lock_timer.set(lock);
                            apply_window_size(&app, &aspect_lock_timer, snap);
                            lock = aspect_lock_timer.get();
                        }
                    }
                    if let Some(corrected) =
                        lock.on_observed(current, suspension, bounds)
                    {
                        aspect_lock_timer.set(lock);
                        apply_window_size(&app, &aspect_lock_timer, corrected);
                    } else {
                        aspect_lock_timer.set(lock);
                    }
                } else {
                    aspect_refresh_pending = false;
                }
            }
            last_win_size = (w, h);
            // Échantillon RAM/CPU borné (2/s dans metrics.rs),
            // emprunt court, aucun appel interface dedans.
            try_with_mut(&metrics, |m| m.sample());
            let metrics_line = metrics.borrow().summary();
            app.set_metrics_line(metrics_line.into());
            // « Tout effacer » armé : désarmé dès que le
            // panneau Historique n'est plus affiché (quel que
            // soit le chemin de fermeture) ou que le délai de
            // confirmation est écoulé, libellé réaffiché.
            if app.get_history_clear_armed()
                && ((!history_sidebar_open(&app)
                        && !history_window_open_timer.get())
                    || history_clear_timer
                        .get()
                        .expired(pandia_neuf::history::now_unix()))
            {
                disarm_history_clear(&app, &history_clear_timer);
                if let Some(window) =
                    history_window_timer.upgrade()
                {
                    window.set_clear_armed(false);
                }
            }
            // OSD : sortie après le délai réglé (défaut 3 s),
            // fondu de sortie 500 ms côté UI (IINA). L'OSD
            // capture actionnable vit au moins 8 s, gardée au
            // survol et au focus clavier, et meurt dès qu'une
            // autre notice remplace son libellé exact.
            let notice = app.get_notice().to_string();
            if !notice.is_empty() && notice != app.get_osd_progress_label().as_str() {
                app.set_osd_progress(-1.0);
            }
            let screenshot_live = {
                let state = screenshot_timer_state.borrow();
                match state.as_ref() {
                    Some(actions) if actions.lives_under(&notice) => {
                        true
                    }
                    Some(_) => {
                        drop(state);
                        clear_screenshot_actions(
                            &app, &screenshot_timer_state);
                        false
                    }
                    None => false,
                }
            };
            // Moteur absent (DLL introuvable partout) : la
            // notice fatale est persistante et revient après
            // toute autre notice, dans la langue courante.
            // Sans elle, l'état vide propre puis le film noir
            // ne disent pas la cause (vidéos du 20 déc. 2026).
            let engine_missing = !ENGINE_LOADING.load(Ordering::Acquire)
                && player_timer
                    .try_borrow()
                    .map(|p| p.is_none())
                    .unwrap_or(false);
            let engine_notice =
                pandia_neuf::mpv::engine_unavailable_notice(
                    app.get_lang_en());
            if engine_missing
                && (notice.is_empty()
                    || notice == engine_notice
                    || notice == pandia_neuf::mpv::engine_unavailable_notice(false)
                    || notice == pandia_neuf::mpv::engine_unavailable_notice(true))
            {
                if notice != engine_notice {
                    app.set_notice(engine_notice.into());
                }
                notice_seen = engine_notice.to_string();
                notice_since = Instant::now();
            }
            let notice_gen = app.get_osd_generation();
            if notice != notice_seen || notice_gen != notice_gen_seen { notice_seen = notice.clone(); notice_gen_seen = notice_gen; notice_since = Instant::now(); }
            else if screenshot_live
                && (app.get_screenshot_actions_hover()
                    || app.get_screenshot_focus() >= 0) {
                notice_since = Instant::now();
            }
            else if !notice.is_empty() {
                let settings =
                    osd_settings(&prefs_timer.borrow());
                // Raison d'échec de vérification au
                // démarrage : gardée 10 s, le délai OSD
                // ordinaire (3 s) ne laisse pas le temps de
                // la lire. Le bandeau de version, lui, est
                // persistant jusqu'au choix de l'utilisateur.
                let update_notice =
                    notice.starts_with("Vérification des mises à jour ignorée")
                        || notice.starts_with("Update check skipped");
                let delay = if screenshot_live {
                    settings.hide_delay_s.max(8.0)
                } else if update_notice {
                    settings.hide_delay_s.max(10.0)
                } else {
                    settings.hide_delay_s
                };
                if notice_since.elapsed().as_secs_f64() >= delay {
                    if screenshot_live {
                        clear_screenshot_actions(
                            &app, &screenshot_timer_state);
                    }
                    app.set_notice("".into());
                }
            }
            // Auto-masquage façon IINA : visible en pause,
            // fondu 250 ms après 2,5 s sans pointeur en lecture.
            // En docké (positions 1/2), `osc_visible` ne pilote
            // plus que titre fin, barre de menus et curseur
            // (et en dockée haute titre/menus restent affichés
            // côté UI, sinon trou au-dessus de la barre) : la
            // barre elle-même reste toujours visible côté UI
            // (`osc-shown`), zones actives comprises.
            // Jamais pendant un menu, un panneau ou une modale :
            // la barre de menus s'éteignait sous un menu ouvert
            // (familles invisibles et désactivées), et l'OSC
            // disparaissait derrière la sidebar en cours d'usage.
            let deadline = *osc_deadline.borrow();
            if has_media && !paused && !app.get_seek_hover_visible()
                && !app.get_menu_open() && !any_panel_open(&app)
                && !app.get_url_open() && !app.get_text_edit_open()
                && !app.get_delete_open()
                && Instant::now() > deadline {
                app.set_osc_visible(false);
            } else if has_media {
                app.set_osc_visible(true);
            }
            // Sous-titre au-dessus de la barre basse visible,
            // façon IINA : remontée temporaire calculée du
            // haut réel de la barre (flottante à sa fraction
            // basse, dockée basse pleine hauteur de barre),
            // retour exact à la position choisie au masquage.
            // Jamais en musique ni en dockée haute, le
            // réglage persisté n'est jamais touché.
            {
                // Nouveau média ou lecteur arrivé : libmpv a
                // pu réinitialiser sub-pos, le cache repart
                // pour réécrire la valeur effective une fois.
                if has_media && !sub_pos_had_media {
                    sub_pos_applied = None;
                }
                sub_pos_had_media = has_media;
                let pos = app.get_osc_position();
                let shown_bottom = has_media && !music_active
                    && (pos == 1
                        || (pos == 0 && app.get_osc_visible()));
                let win = app.window().size();
                let scale = app.window().scale_factor().max(0.1);
                let win_h = win.height as f32 / scale;
                let osc_top_frac = if pos == 1 {
                    // Dockée basse : hauteur de barre dockée
                    // (rangée + timeline, miroir app.slint).
                    let dock_h = (if app.get_compact_interface() {
                        38.0
                    } else { 44.0 }) * app.get_k();
                    if win_h > 0.0 {
                        ((win_h - dock_h) / win_h) as f64
                    } else { 1.0 }
                } else {
                    // Flottante : bas à osc-bottom-frac de la
                    // fenêtre, hauteur OSC_H × k (layout.rs).
                    let bottom = app.get_osc_bottom_frac() as f64;
                    let float_h = if app.get_compact_interface() {
                        60.0
                    } else { pandia_neuf::layout::OSC_H };
                    let h_frac = if win_h > 0.0 {
                        (float_h * app.get_k() / win_h) as f64
                    } else { 0.0 };
                    bottom - h_frac
                };
                let effective = pandia_neuf::panels::effective_sub_pos(
                    quick_timer.borrow().sub_pos(),
                    shown_bottom,
                    osc_top_frac,
                );
                // Transition douce façon IINA, jamais de saut
                // sec : au plus 6 % par tick de 100 ms vers la
                // cible, arrivée exacte ensuite.
                let stepped = match sub_pos_applied {
                    Some(current) if (effective - current).abs() > 6.0 => {
                        current + 6.0 * (effective - current).signum()
                    }
                    _ => effective,
                };
                if sub_pos_applied != Some(stepped) {
                    if let Some(m) = player_timer.borrow().as_ref() {
                        m.set_double("sub-pos", stepped);
                        sub_pos_applied = Some(stepped);
                    }
                }
            }
            // Heure + batterie plein écran façon IINA
            // (fullscreen_status.rs) : publié après la
            // décision d'auto-masquage ci-dessus, donc en
            // phase exacte avec l'OSC dans le même cycle.
            // Heure/batterie relues seulement pilule
            // affichée, une fois par seconde (immédiat à
            // l'apparition) ; libellé republié seulement
            // s'il change, aucun redessin gratuit.
            {
                let fullscreen = app.window().is_fullscreen();
                if app.get_fullscreen() != fullscreen {
                    app.set_fullscreen(fullscreen);
                }
                // Glyphe □/❐ de la ligne unique : état
                // maximisé réel republié sur changement.
                let maximized = app.window().is_maximized();
                if app.get_window_maximized() != maximized {
                    app.set_window_maximized(maximized);
                }
                let shown = pandia_neuf::fullscreen_status::should_show(
                    fullscreen, has_media, app.get_osc_visible(),
                    app.get_osc_position(), music_active, music_mini);
                if shown {
                    fs_status_ticks += 1;
                    if !fs_status_was_shown || fs_status_ticks >= 10 {
                        fs_status_ticks = 0;
                        let label = pandia_neuf::fullscreen_status::status_label(
                            pandia_neuf::osd_time::local_clock(),
                            pandia_neuf::fullscreen_status::system_battery(),
                            app.get_lang_en());
                        if app.get_fullscreen_status().as_str() != label {
                            app.set_fullscreen_status(label.into());
                        }
                    }
                } else {
                    fs_status_ticks = 0;
                }
                fs_status_was_shown = shown;
            }
            if quit { request_quit("fin de lecture"); }
        });
        timer
    };

    // Composition : rendu libmpv en BeforeRendering, sous l'UI.
    {
        let mut weak_slot: Option<Box<slint::Weak<App>>> = None;
        let weak = app.as_weak();
        let player = player.clone();
        let metrics = metrics.clone();
        app.window().set_rendering_notifier(move |st, api| {
            let weak_ptr = weak_slot.get_or_insert_with(|| Box::new(weak.clone())).as_mut() as *mut slint::Weak<App> as *mut std::ffi::c_void;
            let Some(app) = weak.upgrade() else { return };
            match st {
                RenderingState::RenderingSetup => {
                    startup_log("RenderingSetup");
                    if let GraphicsAPI::NativeOpenGL { .. } = api {
                        // try_ : si un callback tient déjà le
                        // lecteur, on saute plutôt que paniquer ;
                        // l'erreur est affichée emprunt relâché.
                        // Moteur pas encore arrivé
                        // (démarrage différé) : init en
                        // attente, surtout pas « tranché »,
                        // sinon le premier film partirait
                        // sans contexte de rendu.
                        let attempt = try_with_mut(&player, |slot| {
                            slot.as_mut().map(|m| {
                                m.init_render(on_mpv_frame, weak_ptr).err()
                            })
                        });
                        match attempt {
                            None => {
                                RENDER_INIT_PENDING.store(true, Ordering::Release);
                                log_guard_skip(&RENDER_SKIP_LOGGED, "init rendu (retentée au frame suivant)");
                            }
                            Some(None) => {
                                RENDER_INIT_PENDING.store(true, Ordering::Release);
                            }
                            Some(Some(err)) => {
                                RENDER_SETTLED.store(true, Ordering::Release);
                                if let Some(e) = err { app.set_notice(e.into()); }
                            }
                        }
                    } else {
                        RENDER_SETTLED.store(true, Ordering::Release);
                        app.set_notice(video_notice(
                            "Backend non OpenGL : relancer avec SLINT_BACKEND=winit-femtovg",
                            "Non-OpenGL backend: relaunch with SLINT_BACKEND=winit-femtovg",
                            app.get_lang_en()).into());
                    }
                }
                RenderingState::BeforeRendering => {
                    STARTUP_BEFORE_COUNT.fetch_add(1, Ordering::AcqRel);
                    if !FIRST_FRAME.swap(true, Ordering::AcqRel) {
                        startup_log("premier BeforeRendering");
                        // Aucun lancement moteur ici : il
                        // attend la boucle UI prouvée vivante
                        // (timer principal), jamais en
                        // concurrence avec paint/swap.
                    }
                    if RENDER_INIT_PENDING.load(Ordering::Acquire) {
                        let engine_here = player
                            .try_borrow()
                            .map(|p| p.is_some())
                            .unwrap_or(false);
                        if engine_here {
                            startup_log("init_render : debut");
                        }
                        let attempt = try_with_mut(&player, |slot| {
                            slot.as_mut().map(|m| {
                                m.init_render(on_mpv_frame, weak_ptr).err()
                            })
                        });
                        if engine_here {
                            startup_log("init_render : fin");
                        }
                        if let Some(Some(err)) = attempt {
                            RENDER_INIT_PENDING.store(false, Ordering::Release);
                            RENDER_SETTLED.store(true, Ordering::Release);
                            if let Some(e) = err { app.set_notice(e.into()); }
                        }
                    }
                    if app.get_has_media() {
                        let size = app.window().size();
                        let t = Instant::now();
                        let rendered = try_with(&player, |slot| {
                            if let Some(m) = slot.as_ref() {
                                m.render(size.width as i32, size.height as i32);
                                true
                            } else { false }
                        });
                        if rendered.is_none() {
                            log_guard_skip(&RENDER_SKIP_LOGGED, "frame rendu");
                        }
                        if rendered.unwrap_or(false) {
                            let elapsed = t.elapsed();
                            try_with_mut(&metrics, |m| {
                                m.record_render((size.width, size.height), elapsed);
                            });
                        }
                    }
                }
                RenderingState::AfterRendering => {
                    STARTUP_AFTER_COUNT.fetch_add(1, Ordering::AcqRel);
                    if !FIRST_PRESENTED.swap(true, Ordering::AcqRel) {
                        startup_log("premier AfterRendering");
                    }
                }
                RenderingState::RenderingTeardown => {
                    // Dernière chance de libérer le contexte GL :
                    // emprunt direct assumé (même thread, aucun
                    // autre emprunt ne peut vivre ici), sauter
                    // fuirait les ressources GL en silence.
                    if let Some(m) = player.borrow_mut().as_mut() {
                        m.teardown_render_gl();
                    }
                    weak_slot.take();
                    RENDER_INIT_PENDING.store(false, Ordering::Release);
                    RENDER_SETTLED.store(false, Ordering::Release);
                    REDRAW_PENDING.store(false, Ordering::Release);
                }
                _ => {}
            }
        })?;
    }

    // Ouverture d'un élément porté (chemin + titre/durée
    // annoncés par une liste) : le titre de la liste sert
    // à la sidebar, à l'historique et au titre affiché,
    // sinon repli nom de fichier comme avant.
    let open_item: Rc<dyn Fn(pandia_neuf::launch::LaunchItem)> = {
        let player = player.clone();
        let pending_engine_open = pending_engine_open.clone();
        let state = state.clone();
        let weak = app.as_weak();
        let history = history.clone();
        let history_path = history_path.clone();
        let current_path = current_path.clone();
        let pending_resume = pending_resume.clone();
        let playlist_open = playlist.clone();
        let prefs_open = prefs.clone();
        let aspect_lock_open = aspect_lock.clone();
        let music_open = music_mode.clone();
        let always_on_top_open = always_on_top.clone();
        Rc::new(move |item: pandia_neuf::launch::LaunchItem| {
            // Sans moteur, ouvrir ne doit pas basculer en
            // état média noir/transparent sans cause : on
            // reste où on est, notice fatale persistante,
            // ni historique ni playlist touchés.
            if player.try_borrow().map(|p| p.is_none()).unwrap_or(false) {
                if let Some(app) = weak.upgrade() {
                    if ENGINE_LOADING.load(Ordering::Acquire) {
                        *pending_engine_open.borrow_mut() =
                            Some(item.clone());
                        app.set_notice(
                            engine_loading_notice(
                                app.get_lang_en()).into());
                    } else {
                        app.set_notice(
                            pandia_neuf::mpv::engine_unavailable_notice(
                                app.get_lang_en()).into());
                    }
                }
                return;
            }
            let path = std::path::PathBuf::from(&item.path);
            let title = item.display_title();
            // Fichier local absent (historique, récents,
            // disparition depuis la sélection) : notice
            // claire, rien d'autre ne bouge — ni lecture
            // en cours, ni historique, ni élément courant.
            // Les entrées absentes d'une liste passent par
            // la file grisée, jamais par ici.
            if pandia_neuf::launch::is_unplayable_local(
                &item.path,
                |p| std::path::Path::new(p).is_file())
            {
                if let Some(app) = weak.upgrade() {
                    app.set_notice(
                        pandia_neuf::playlist_ops::unplayable_click_notice(
                            &item.path, &title,
                            std::path::Path::new(&item.path)
                                .is_file()).into());
                }
                return;
            }
            let key = path.to_string_lossy().into_owned();
            let (resume_enabled, record) = {
                let pr = prefs_open.borrow();
                (pref_bool(&pr,"general.resume_playback",true),
                 pref_bool(&pr,"general.record_history",true))
            };
            let resume = if resume_enabled {
                history.borrow().find(&key).and_then(|r| r.resume_at())
            } else { None };
            *pending_resume.borrow_mut() = resume.and_then(|at| {
                pandia_neuf::resume::PendingResume::arm(&key, at, Instant::now())
            });
            *current_path.borrow_mut() = key.clone();
            if record {
                let snapshot = {
                    let mut h = history.borrow_mut();
                    h.touch(&key, &title, is_audio(&path));
                    h.clone()
                };
                let _ = snapshot.save_to(&history_path);
            }
            let (idx, is_new, total) = {
                let mut pl = playlist_open.borrow_mut();
                let entry = PlaylistItem::new(
                    path.clone(), title.clone(), item.duration_secs);
                let (i, added) = pl.add_or_enrich(entry);
                pl.set_current(i);
                (i, added, pl.len())
            };
            // Présentation selon le fichier : MP3 = carré
            // musique automatique, film après MP3 automatique
            // = retour fenêtre film, musique manuelle =
            // inchangée (music_mode.rs). Décidée maintenant,
            // appliquée seulement si libmpv accepte.
            let had_media = state.borrow().has_media;
            let audio = is_audio(&path);
            state.borrow_mut().open_media(title, audio);
            let music_transition = weak.upgrade().map(|app| {
                let ctx = window_context(&app);
                music_open.borrow_mut().on_media(audio, had_media, &ctx)
            });
            let mut rc = 0;
            if let Some(m) = player.borrow().as_ref() {
                // Playlist mpv synchronisée : append si nouveau,
                // puis playlist-play-index (chaînage natif mpv).
                let mpv_len = m.get_i64("playlist-count").unwrap_or(0);
                if total==1 || mpv_len==0 {
                    rc = loadfile_command(
                        m, &path.to_string_lossy(), "replace");
                } else {
                    if is_new { rc = loadfile_command(m, &path.to_string_lossy(), "append"); }
                    if rc>=0 { rc = m.command(&["playlist-play-index", &format!("{idx}")]); }
                }
                m.set_flag("pause", false);
            }
            if let Some(app) = weak.upgrade() {
                // Transition appliquée même si libmpv refuse :
                // le contrôleur a déjà décidé, l'événement
                // d'erreur refermera proprement sans média —
                // jamais un état musique actif sur une fenêtre
                // restée grande.
                let transitioned = music_transition.is_some_and(|t| {
                    let acted = t.action
                        != pandia_neuf::music_mode::WindowAction::None;
                    apply_music_transition(
                        &app, &music_open, t,
                        always_on_top_open.get(), &aspect_lock_open);
                    acted
                });
                if rc < 0 {
                    app.set_notice(if app.get_lang_en() {
                        format!("Could not open (code {rc})")
                    } else {
                        format!("Ouverture impossible (code {rc})")
                    }.into());
                } else {
                    app.set_has_media(true);
                    // Fenêtre de lecture façon IINA : agrandie
                    // seulement depuis l'état vide petit, jamais
                    // rétrécie (maximisé/plein écran/grande
                    // fenêtre conservés, helper partagé URL).
                    grow_window_for_open(
                        &app, &aspect_lock_open, had_media,
                        transitioned,
                        music_open.borrow().is_active(),
                        music_open.borrow().is_mini());
                }
                app.set_osc_visible(true);
                app.window().request_redraw();
            }
        })
    };
    // File d'attente façon IINA (ouverture multiple) : les
    // éléments suivants rejoignent la playlist et la playlist
    // mpv en `append`, sans voler la lecture en cours.
    // Doublons déjà en liste enrichis ; absents d'une liste
    // gardés grisés, jamais écartés en silence.
    // `announce` faux = mise en file silencieuse comptée
    // (ajout du dossier : une seule notice pour l'ensemble,
    // jamais deux notices partielles qui s'écrasent).
    let queue_items_counted: Rc<
        dyn Fn(Vec<pandia_neuf::launch::LaunchItem>, bool) -> usize,
    > = {
        let player = player.clone();
        let playlist_q = playlist.clone();
        let weak = app.as_weak();
        Rc::new(move |items: Vec<pandia_neuf::launch::LaunchItem>,
                      announce: bool| {
            let mut queued = 0usize;
            let mut queued_missing = 0usize;
            for item in items {
                // Pas de vérification d'existence ici (thread
                // interface, disque lent) : l'import a déjà
                // marqué les absents (`missing`), et libmpv
                // accepte un absent en playlist sans l'ouvrir
                // — le miroir modèle/libmpv reste exact, la
                // navigation saute les grisés avant tout
                // envoi au lecteur.
                let path = std::path::PathBuf::from(&item.path);
                // Déjà en liste : pas de doublon mpv, mais le
                // titre/durée annoncés enrichissent l'entrée
                // si elle n'avait que le repli nom de fichier,
                // et l'état d'absence le plus frais gagne.
                if playlist_q.borrow().items().iter().any(|it| pandia_neuf::launch::dedup_key(&it.path.to_string_lossy()) == pandia_neuf::launch::dedup_key(&item.path)) {
                    let mut entry = PlaylistItem::new(
                        path, item.display_title(), item.duration_secs);
                    entry.missing = item.missing;
                    playlist_q.borrow_mut().add_or_enrich(entry);
                    continue;
                }
                // Sans lecteur, rien n'est mis en file ni compté.
                // Toujours append : la playlist mpv reste le
                // miroir exact de la playlist affichée, même si
                // le premier loadfile n'est pas encore compté
                // par mpv. Append ne vole pas la lecture.
                let rc = match player.borrow().as_ref() {
                    Some(m) => loadfile_command(
                        m, &item.path, "append"),
                    None => continue,
                };
                if rc < 0 {
                    continue;
                }
                let mut entry = PlaylistItem::new(
                    path,
                    item.display_title(),
                    item.duration_secs,
                );
                entry.missing = item.missing;
                if playlist_q.borrow_mut().add(entry) {
                    queued += 1;
                    if item.missing {
                        queued_missing += 1;
                    }
                }
            }
            if announce && queued > 0 {
                if let Some(app) = weak.upgrade() {
                    app.set_notice(if queued_missing > 0 {
                        if app.get_lang_en() {
                            format!(
                                "{queued} file(s) queued in the playlist, including {queued_missing} missing greyed out")
                        } else {
                            format!(
                                "{queued} fichier(s) en file dans la                              playlist, dont {queued_missing}                              introuvable(s) grisé(s)")
                        }
                    } else if app.get_lang_en() {
                        format!(
                            "{queued} file(s) queued in the playlist")
                    } else {
                        format!(
                            "{queued} fichier(s) en file dans la playlist")
                    }.into());
                }
            }
            queued
        })
    };
    let queue_items: Rc<dyn Fn(Vec<pandia_neuf::launch::LaunchItem>)> = {
        let queue_items_counted = queue_items_counted.clone();
        Rc::new(move |items| {
            queue_items_counted(items, true);
        })
    };

    // Ajout automatique du dossier façon IINA (cahier
    // §7 Général, réglage `general.auto_add_folder`
    // activé par défaut) : ouvrir UN fichier local met
    // les médias de même famille de son dossier dans la
    // playlist, ordre naturel, fichier ouvert à sa place
    // (avant en file, puis lui, puis après : la playlist
    // affichée et le miroir libmpv restent dans l'ordre
    // du dossier). Gardes : réglage coupé, flux, non-média,
    // dossier réseau (UNC/lettre mappée, jamais de scan
    // qui gèle), fichier absent, moteur pas encore prêt
    // (l'ouverture en attente garde le fichier seul) ou
    // dossier sans autre média = ouverture seule comme
    // avant. Les ouvertures multiples ne passent pas par
    // ici ; une liste dépliée à un seul média suit le
    // même chemin qu'un fichier seul.
    let open_with_folder: Rc<
        dyn Fn(pandia_neuf::launch::LaunchItem),
    > = {
        let open_item = open_item.clone();
        let queue_items_counted = queue_items_counted.clone();
        let prefs_folder = prefs.clone();
        let player_folder = player.clone();
        let weak_folder = app.as_weak();
        Rc::new(move |item: pandia_neuf::launch::LaunchItem| {
            let enabled = pref_bool(
                &prefs_folder.borrow(), "general.auto_add_folder", true);
            let path = std::path::Path::new(&item.path);
            if !enabled
                || pandia_neuf::launch::is_stream_url(&item.path)
                || !pandia_neuf::launch::is_media_path(path)
                || pandia_neuf::launch::is_network_path(
                    &item.path, drive_is_remote)
                || !path.is_file()
                || player_folder
                    .try_borrow()
                    .map(|p| p.is_none())
                    .unwrap_or(true)
            {
                open_item(item);
                return;
            }
            let (folder, truncated) =
                pandia_neuf::launch::scan_same_folder_media(path);
            // Dossier tronqué dit, jamais tu : la notice
            // part après l'ouverture (elle écrase celle
            // de mise en file, plus importante).
            let truncated_notice = |app: &App| {
                app.set_notice(if app.get_lang_en() {
                    "Very large folder: folder playlist may be incomplete"
                        .to_string()
                } else {
                    "Dossier très grand : liste du dossier                      peut-être incomplète".to_string()
                }.into());
            };
            let chosen_key =
                pandia_neuf::launch::dedup_key(&item.path);
            let Some(index) = folder.iter().position(|candidate| {
                pandia_neuf::launch::dedup_key(candidate) == chosen_key
            }) else {
                open_item(item);
                if truncated {
                    if let Some(app) = weak_folder.upgrade() {
                        truncated_notice(&app);
                    }
                }
                return;
            };
            if folder.len() <= 1 {
                open_item(item);
                if truncated {
                    if let Some(app) = weak_folder.upgrade() {
                        truncated_notice(&app);
                    }
                }
                return;
            }
            let to_items = |paths: &[String]| {
                paths.iter()
                    .map(|candidate| {
                        pandia_neuf::launch::LaunchItem::new(
                            candidate.clone())
                    })
                    .collect::<Vec<_>>()
            };
            let queued_before =
                queue_items_counted(to_items(&folder[..index]), false);
            open_item(item);
            let queued_after =
                queue_items_counted(to_items(&folder[index + 1..]), false);
            let queued = queued_before + queued_after;
            if queued > 0 {
                if let Some(app) = weak_folder.upgrade() {
                    app.set_notice(if app.get_lang_en() {
                        format!(
                            "Folder playlist: {queued} other file(s)                              queued, previous/next ready")
                    } else {
                        format!(
                            "Liste du dossier : {queued} autre(s)                              fichier(s) en file, précédent/suivant prêts")
                    }.into());
                }
            }
            if truncated {
                if let Some(app) = weak_folder.upgrade() {
                    truncated_notice(&app);
                }
            }
        })
    };
    // Récents, historique et menus ouvrent un fichier
    // seul : même ajout du dossier, aucun titre annoncé,
    // repli nom de fichier habituel.
    let open_path: Rc<dyn Fn(std::path::PathBuf)> = {
        let open_with_folder = open_with_folder.clone();
        Rc::new(move |path: std::path::PathBuf| {
            open_with_folder(pandia_neuf::launch::LaunchItem::new(
                path.to_string_lossy().into_owned()));
        })
    };

    // Ouverture d'une adresse portée : titre annoncé par
    // une liste si présent, sinon adresse sans identifiants
    // (jamais le userinfo affiché, comme queue_title).
    let open_url_item: Rc<dyn Fn(pandia_neuf::launch::LaunchItem)> = {
        let player = player.clone();
        let state = state.clone();
        let weak = app.as_weak();
        let playlist_url = playlist.clone();
        let aspect_lock_url = aspect_lock.clone();
        let music_url = music_mode.clone();
        let always_on_top_url = always_on_top.clone();
        let current_url = current_path.clone();
        let resume_url = pending_resume.clone();
        Rc::new(move |item: pandia_neuf::launch::LaunchItem| {
            let url = item.path.trim().to_string();
            if url.is_empty() { return; }
            let title = item.display_title();
            // Adresse audio (.mp3…) : même carré automatique
            // qu'un fichier local ; flux vidéo : film.
            // Nouvelle adresse = nouveau média : aucune
            // reprise armée pour un autre fichier ne doit
            // seeker ce flux, et l'identité courante suit.
            *resume_url.borrow_mut() = None;
            *current_url.borrow_mut() = url.clone();
            let had_media = state.borrow().has_media;
            let audio = is_audio(std::path::Path::new(&url));
            state.borrow_mut().open_media(title.clone(), audio);
            let music_transition = weak.upgrade().map(|app| {
                let ctx = window_context(&app);
                music_url.borrow_mut().on_media(audio, had_media, &ctx)
            });
            let (idx,is_new,total)={
                let mut pl=playlist_url.borrow_mut();
                let entry=PlaylistItem::new(
                    std::path::PathBuf::from(url.clone()), title,
                    item.duration_secs);
                let (i,added)=pl.add_or_enrich(entry);
                pl.set_current(i);
                (i,added,pl.len())};
            let mut rc = 0;
            if let Some(m) = player.borrow().as_ref() {
                if total==1 {
                    rc=loadfile_command(m,&url,"replace");
                }
                else {
                    // Déjà en liste : aucun append mpv en
                    // double, on saute à son index.
                    if is_new { rc=loadfile_command(m,&url,"append"); }
                    if rc>=0 { rc=m.command(&["playlist-play-index",&format!("{idx}")]); }
                }
                m.set_flag("pause", false);
            }
            if let Some(app) = weak.upgrade() {
                let transitioned = music_transition.is_some_and(|t| {
                    let acted = t.action
                        != pandia_neuf::music_mode::WindowAction::None;
                    apply_music_transition(
                        &app, &music_url, t,
                        always_on_top_url.get(), &aspect_lock_url);
                    acted
                });
                if rc < 0 {
                    app.set_notice(if app.get_lang_en() {
                        format!("Could not open address (code {rc})")
                    } else {
                        format!("Adresse impossible (code {rc})")
                    }.into());
                } else {
                    app.set_has_media(true);
                    grow_window_for_open(
                        &app, &aspect_lock_url, had_media,
                        transitioned,
                        music_url.borrow().is_active(),
                        music_url.borrow().is_mini());
                }
            }
        })
    };
    // Point d'entrée unique d'une sélection portée
    // (dialogue, dépôt, lancement, instance unique) : le
    // premier lisible joue, les autres attendent en file
    // dans l'ordre, titres et durées annoncés suivent
    // partout. Les entrées absentes d'une liste façon
    // IINA sont mises en file grisées à leur place,
    // avant comme après le premier lisible, jamais
    // jouées ni écartées. Existence revérifiée ici : un
    // fichier disparu depuis l'import devient grisé, un
    // restauré redevient lisible. Une adresse en tête
    // des lisibles passe par l'ouverture d'adresse :
    // jamais de fenêtre surprise pour un fichier déposé
    // ou transmis (même garde que l'instance unique).
    let open_launch_items: Rc<
        dyn Fn(Vec<pandia_neuf::launch::LaunchItem>),
    > = {
        let open_item = open_item.clone();
        let open_with_folder = open_with_folder.clone();
        let open_url_item = open_url_item.clone();
        let queue_items = queue_items.clone();
        let weak = app.as_weak();
        Rc::new(move |items: Vec<pandia_neuf::launch::LaunchItem>| {
            // Un seul élément porté (dialogue, dépôt,
            // lancement, instance unique, coller) :
            // ajout du dossier façon IINA. Plusieurs
            // éléments = ordre donné respecté, aucun
            // scan de dossier.
            if items.len() == 1
                && !pandia_neuf::launch::is_stream_url(&items[0].path)
            {
                let item = items.into_iter().next()
                    .expect("un élément présent");
                open_with_folder(item);
                return;
            }
            let mut items = items;
            for item in &mut items {
                item.missing =
                    pandia_neuf::launch::is_unplayable_local(
                        &item.path,
                        |p| std::path::Path::new(p).is_file());
            }
            let Some(first_playable) =
                items.iter().position(|item| !item.missing)
            else {
                // Rien de lisible : tout part en file grisé,
                // lecture en cours inchangée, notice claire.
                let missing = items.len();
                if missing > 0 {
                    queue_items(items);
                    if let Some(app) = weak.upgrade() {
                        app.set_notice(
                            pandia_neuf::playlist_ops::no_playable_notice(
                                missing).into());
                    }
                }
                return;
            };
            let rest = items.split_off(first_playable + 1);
            let mut head = items;
            let first = head.pop().expect("premier lisible présent");
            // Absents avant le premier lisible : en file
            // d'abord, l'ordre affiché reste celui de la
            // liste d'origine.
            if !head.is_empty() {
                queue_items(head);
            }
            if pandia_neuf::launch::is_stream_url(&first.path) {
                open_url_item(first);
            } else {
                open_item(first);
            }
            queue_items(rest);
        })
    };

    {
        // Champ adresse : une liste locale tapée (chemin ou
        // file://) se déplie comme au lancement, titres et
        // absents grisés compris, au lieu d'un loadfile sur
        // le .m3u lui-même. Flux réseau (HLS .m3u8 compris)
        // gardent la voie adresse.
        let open_url_item = open_url_item.clone();
        let open_launch_items = open_launch_items.clone();
        let weak = app.as_weak();
        app.on_open_url(move |url| {
            let input = url.trim().to_string();
            if let Some((items, _ignored)) =
                pandia_neuf::launch::address_playlist_items(
                    &input,
                    |item| std::path::Path::new(item).is_file(),
                )
            {
                if items.is_empty() {
                    if let Some(app) = weak.upgrade() {
                        app.set_notice(video_notice(
                            "Liste de lecture introuvable ou sans média : rien n'a été ouvert.",
                            "Playlist not found or without media: nothing was opened.",
                            app.get_lang_en()).into());
                    }
                } else {
                    open_launch_items(items);
                }
                return;
            }
            open_url_item(pandia_neuf::launch::LaunchItem::new(input));
        });
    }


    {
        let open_launch_items = open_launch_items.clone();
        let weak = app.as_weak();
        app.on_open_file(move || {
            // Sélection multiple façon IINA : le premier joue,
            // les autres attendent dans la playlist.
            // Listes comprises : choisir un .m3u/.pls le
            // déplie en ses médias, comme au lancement et
            // au dépôt (expand_playlist_items).
            let mut extensions: Vec<&str> =
                pandia_neuf::launch::MEDIA_EXTENSIONS.to_vec();
            extensions.extend(pandia_neuf::launch::PLAYLIST_EXTENSIONS);
            let lang_en = weak.upgrade()
                .map(|app| app.get_lang_en()).unwrap_or(false);
            if let Some(paths) = rfd::FileDialog::new()
                .add_filter(if lang_en { "Media" } else { "Médias" }, &extensions)
                .pick_files()
            {
                let (expanded, _ignored) =
                    pandia_neuf::launch::expand_playlist_items(
                        paths.iter().map(|p| {
                            pandia_neuf::launch::LaunchItem::new(
                                p.to_string_lossy().into_owned())
                        }).collect(),
                        |item| std::path::Path::new(item).is_file(),
                    );
                open_launch_items(
                    pandia_neuf::launch::launch_items(expanded));
            }
        });
    }
    {
        // Bandeau mise à jour façon Sparkle : Installer
        // réutilise le flux manuel confirmé (re-scan,
        // confirmation, sauvegarde, rollback) et garde le
        // bandeau si l'utilisateur annule ; Plus tard le
        // masque pour la session ; Ignorer persiste la
        // version exacte (réglage réinitialisable) et ne
        // masque qu'après écriture prouvée.
        let weak = app.as_weak();
        let prefs = prefs.clone();
        app.on_update_banner_action(move |action| {
            let Some(app) = weak.upgrade() else { return };
            let version = app.get_update_banner_version().to_string();
            if version.is_empty() {
                return;
            }
            use pandia_neuf::update_trigger::UpdateBannerAction;
            match pandia_neuf::update_trigger::parse_banner_action(&action) {
                Some(UpdateBannerAction::Later) => {
                    // Plus tard jette aussi le manifeste
                    // réseau en attente : il ne restera pas
                    // installable en douce, la prochaine
                    // vérification le reproposera.
                    let pending_version = lock_tolerant(&NETWORK_PENDING)
                        .as_ref()
                        .map(|(_, manifest)| manifest.version.to_string());
                    if pending_version.as_deref() == Some(version.as_str()) {
                        clear_network_pending(Some(&app));
                    } else {
                        app.set_update_banner_version("".into());
                    }
                }
                Some(UpdateBannerAction::IgnoreVersion) => {
                    if pandia_neuf::install::Version::parse(&version).is_none() {
                        app.set_update_banner_version("".into());
                        return;
                    }
                    {
                        let mut pr = prefs.borrow_mut();
                        if let Some(field) =
                            pr.field_mut("general.ignored_update_version")
                        {
                            field.set_text(version.clone());
                        }
                    }
                    let snapshot = prefs.borrow().clone();
                    match snapshot.save_to(
                        &Settings::data_dir().join("preferences.txt"),
                    ) {
                        Ok(()) => {
                            // Ignorer jette le manifeste en
                            // attente de cette version.
                            let pending_version =
                                lock_tolerant(&NETWORK_PENDING)
                                    .as_ref()
                                    .map(|(_, manifest)| {
                                        manifest.version.to_string()
                                    });
                            if pending_version.as_deref()
                                == Some(version.as_str())
                            {
                                clear_network_pending(Some(&app));
                            } else {
                                app.set_update_banner_version("".into());
                            }
                            app.set_notice(if app.get_lang_en() {
                                format!(
                                    "Version {version} ignored: it will no longer be offered at startup. A newer one will be.")
                            } else {
                                format!(
                                    "Version {version} ignorée : elle ne sera plus proposée au démarrage. Une plus récente le sera.")
                            }.into());
                        }
                        Err(e) => {
                            app.set_notice(if app.get_lang_en() {
                                format!(
                                    "Ignored version not saved ({e}): the banner stays, nothing is hidden silently.")
                            } else {
                                format!(
                                    "Version ignorée non enregistrée ({e}) : le bandeau reste, rien n'est masqué en silence.")
                            }.into());
                        }
                    }
                }
                Some(UpdateBannerAction::Install) => {
                    let network_pending = lock_tolerant(&NETWORK_PENDING)
                        .as_ref()
                        .map(|(_, manifest)| manifest.version.to_string())
                        == Some(version.clone());
                    if network_pending {
                        install_network_update(&app);
                    } else {
                        let update_folder =
                            pref_text(&prefs.borrow(), "general.update_folder");
                        check_local_update(&app, &update_folder);
                    }
                }
                None => {}
            }
        });
    }
    {
        app.on_update_download_cancel(move || {
            NETWORK_CANCEL.store(true, Ordering::Release);
        });
    }
    {
        let player = player.clone();
        app.on_toggle_pause(move || {
            if let Some(m) = player.borrow().as_ref() {
                m.command(&["cycle", "pause"]);
            }
        });
    }
    {
        let player = player.clone();
        let state = state.clone();
        app.on_seek_fraction(move |f| {
            let d = state.borrow().duration_s;
            if d > 0.0 {
                if let Some(m) = player.borrow().as_ref() {
                    m.command(&["seek", &format!("{}", (f as f64).clamp(0.0, 1.0) * d), "absolute"]);
                }
            }
        });
    }
    {
        let weak = app.as_weak();
        let state = state.clone();
        let chapters = chapters.clone();
        let seek_thumb_ui = seek_thumb_ui.clone();
        let prefs = prefs.clone();
        let current_path = current_path.clone();
        let player = player.clone();
        app.on_seek_hover(move |f| {
            let Some(app) = weak.upgrade() else { return };
            let duration = state.borrow().duration_s;
            let preview = {
                let ch = chapters.borrow();
                pandia_neuf::seek_preview::seek_preview(f, duration, &ch)
            };
            match preview {
                Some(p) => {
                    let chapter = p.chapter_label.unwrap_or_default();
                    // Miniature du moment survolé façon
                    // IINA (seek_thumbnails.rs) : demande
                    // bornée au second moteur muet, image
                    // ou repli bulle seule, largeur de
                    // bulle adaptée à la miniature.
                    // Transformation manuelle du moteur
                    // principal (aspect, crop, rotation)
                    // reflétée dans la miniature.
                    let transform = match player.borrow().as_ref() {
                        Some(m) => pandia_neuf::seek_thumbnails::normalize_transform(
                            &m.get_string("video-aspect-override")
                                .unwrap_or_default(),
                            &m.get_string("video-crop").unwrap_or_default(),
                            m.get_i64("video-rotate").unwrap_or(0),
                        ),
                        None => String::new(),
                    };
                    let bubble_width_pt = update_seek_thumbnail(
                        &app,
                        &seek_thumb_ui,
                        &prefs,
                        current_path.borrow().as_str(),
                        state.borrow().audio_only,
                        &transform,
                        p.seconds,
                        duration,
                    );
                    let window_w = app.window().size().width as f32
                        / app.window().scale_factor().max(0.1);
                    // Sidebars ouvertes : la barre (dockée
                    // pleine zone, flottante dans la zone,
                    // déplacée ou centrée) vise la zone vidéo
                    // restante entre les deux panneaux ; la
                    // bulle suit la même zone et le centre
                    // réel de la barre
                    // (layout::dual_sidebar_layout,
                    // bubble_geometry_osc).
                    let geometry = dual_sidebar_geometry(
                        &app, window_w, app.get_k());
                    let (zone_x, zone_w) =
                        (geometry.video_x, geometry.video_w);
                    // Musique : la bulle vise la piste de la
                    // zone basse permanente, quel que soit le
                    // réglage OSC docké de la vidéo.
                    let (bubble_x, bubble_w) = if app.get_music_mode() {
                        pandia_neuf::seek_preview::bubble_geometry_music(
                            window_w,
                            app.get_k(),
                            p.fraction,
                            bubble_width_pt,
                        )
                    } else {
                        pandia_neuf::seek_preview::bubble_geometry_osc_width(
                            zone_x,
                            zone_w,
                            app.get_k(),
                            p.fraction,
                            // Même définition que l'UI :
                            // 1/2 dockées, le reste flottant.
                            matches!(app.get_osc_position(), 1 | 2),
                            app.get_osc_center_frac(),
                            // Même barre d'outils que
                            // l'écran : la bulle dockée vise
                            // la piste réellement dessinée.
                            pandia_neuf::layout::OscTools {
                                pip: app.get_osc_tool_pip(),
                                playlist: app.get_osc_tool_playlist(),
                                quick_settings:
                                    app.get_osc_tool_quick_settings(),
                                fullscreen: app.get_osc_tool_fullscreen(),
                            },
                            bubble_width_pt,
                        )
                    };
                    // Anti-flood : micro-mouvements sans changement
                    // visible ne réécrivent pas les propriétés UI.
                    // Le libellé heure change chaque seconde, donc
                    // la bulle suit le curseur sans retard visible.
                    // La position de la bulle fait partie du
                    // contrôle : barre déplacée entre deux
                    // survols, même fraction, bulle replacée.
                    if app.get_seek_hover_visible()
                        && (app.get_seek_hover_fraction() - p.fraction).abs() < 0.001
                        && app.get_seek_hover_time().as_str() == p.time_label
                        && app.get_seek_hover_chapter().as_str() == chapter
                        && (app.get_seek_hover_x() - bubble_x).abs() < 0.5
                        && (app.get_seek_hover_width() - bubble_w).abs() < 0.5
                    {
                        return;
                    }
                    app.set_seek_hover_x(bubble_x);
                    app.set_seek_hover_width(bubble_w);
                    app.set_seek_hover_fraction(p.fraction);
                    app.set_seek_hover_time(p.time_label.into());
                    app.set_seek_hover_chapter(chapter.into());
                    app.set_seek_hover_visible(true);
                }
                None => app.set_seek_hover_visible(false),
            }
        });
    }
    {
        let weak = app.as_weak();
        let seek_thumb_ui = seek_thumb_ui.clone();
        app.on_seek_hover_end(move || {
            // Fin de survol : annuler le travail
            // invisible (préchargement des voisins)
            // au lieu de le laisser concurrencer la
            // lecture ; cache et image affichée gardés
            // pour un re-survol immédiat.
            {
                let mut ui = seek_thumb_ui.borrow_mut();
                ui.hover_key = None;
                ui.pending_key = None;
                if let Some(worker) = ui.worker.as_mut() {
                    worker.cancel();
                }
            }
            if let Some(app) = weak.upgrade() {
                app.set_seek_hover_visible(false);
            }
        });
    }
    {
        let player = player.clone();
        app.on_seek_rel(move |s| {
            if let Some(m) = player.borrow().as_ref() {
                m.command(&["seek", &format!("{s}"), "relative"]);
            }
        });
    }
    {
        let player = player.clone();
        let prefs = prefs.clone();
        app.on_set_volume(move |v| {
            if let Some(m) = player.borrow().as_ref() {
                // Borne = volume maximal réglé, comme
                // l'échelle du curseur (plus de 130 en dur
                // qui plafonnait un max réglé à 200).
                m.set_double("volume",
                    (v as f64).clamp(0.0, max_volume(&prefs)));
            }
        });
    }
    {
        let weak = app.as_weak();
        let music_fs = music_mode.clone();
        app.on_toggle_fullscreen(move || {
            if let Some(app) = weak.upgrade() {
                // Carré musique : pas de plein écran (la
                // pochette plein écran n'est pas le mode
                // musique IINA), refus dit. Sortie d'un plein
                // écran forcé de l'extérieur : toujours
                // permise, la minuterie recadre en carré.
                if music_fs.borrow().is_active() && !app.window().is_fullscreen() {
                    app.set_notice(video_notice(
                        "Plein écran indisponible en mode musique",
                        "Full screen unavailable in music mode",
                        app.get_lang_en()).into());
                    return;
                }
                let fs = !app.window().is_fullscreen();
                app.window().set_fullscreen(fs);
            }
        });
    }

    {
        let weak = app.as_weak();
        let osc_deadline = osc_deadline.clone();
        let osc_delay_ms = osc_delay_ms.clone();
        app.on_pointer_activity(move || {
            *osc_deadline.borrow_mut() =
                Instant::now() + std::time::Duration::from_millis(osc_delay_ms.get());
            if let Some(app) = weak.upgrade() {
                app.set_osc_visible(true);
            }
        });
    }
    // Panneaux + menus : rendu générique depuis les modèles
    // purs (menus.rs / panels.rs), actions branchées sur mpv.
    let refresh_panel = {
        let weak = app.as_weak();
        let playlist = playlist.clone(); let quick = quick.clone();
        let state = state.clone();
        let current_path = current_path.clone();
        let prefs = prefs.clone(); let history = history.clone();
        let chapters = chapters.clone(); let player = player.clone();
        let history_clear_confirm = history_clear_confirm.clone();
        let history_query = history_query.clone();
        let history_collapsed = history_collapsed.clone();
        let history_row_map = history_row_map.clone();
        let playlist_row_map = playlist_row_map.clone();
        let playlist_query = playlist_query.clone();
        let playlist_favorites_only =
            playlist_favorites_only.clone();
        let playlist_searches = playlist_searches.clone();
        let history_searches = history_searches.clone();
        let history_window_open = history_window_open.clone();
        let history_selected = history_selected.clone();
        let history_sidebar_selection =
            history_sidebar_selection.clone();
        let weak_window = history_window.as_weak();
        let settings_window_open = settings_window_open.clone();
        let settings_page = settings_page.clone();
        let settings_row_map = settings_row_map.clone();
        let weak_settings_window = settings_window.as_weak();
        let log_window_open = log_window_open.clone();
        let weak_log_window = log_window.as_weak();
        let publish_log = publish_log_window.clone();
        let aspect_lock_refresh = aspect_lock.clone();
        Rc::new(move || {
            let Some(app) = weak.upgrade() else { return };
            // Glisser d'un curseur du panneau rapide : les
            // lignes ne sont pas reconstruites sous le
            // pointeur, la valeur locale Slint pilote la
            // pastille ; le relâchement final republie.
            if app.get_quick_slider_dragging()
                || app.get_quick_slider_editing()
            {
                return;
            }
            let panels = dual_panels(&app);
            // Journal ouvert : langue/animations changées
            // ailleurs republiées (compteurs retraduits),
            // sinon aucun recalcul des lignes.
            if log_window_open.load(Ordering::SeqCst) {
                if let Some(window) = weak_log_window.upgrade() {
                    if window.get_lang_en() != app.get_lang_en()
                        || window.get_animations_enabled()
                            != app.get_animations_enabled()
                    {
                        publish_log();
                    }
                }
            }
            // « Tout effacer » ne survit ni à la fermeture ni
            // au changement de panneau, fenêtre historique
            // fermée comprise.
            if !(panels.playlist_open && app.get_playlist_tab() == 2)
                && !history_window_open.get() {
                disarm_history_clear(&app, &history_clear_confirm);
            }
            // Historique calculé une fois, publié au panneau
            // latéral et à la fenêtre séparée (même carte
            // lignes → entrées, mêmes groupes/recherche) :
            // colonnes Média / Progression / Lu le côté
            // fenêtre, ligne composée côté panneau.
            let history_panel_items = {
                let en = app.get_lang_en();
                let now = pandia_neuf::history::now_unix();
                let grouping = if app.get_history_group_folder() {
                    pandia_neuf::history::HistoryGrouping::FolderSite
                } else {
                    pandia_neuf::history::HistoryGrouping::Date
                };
                let query = history_query.borrow().clone();
                let (rows, panel_items, window_rows, count,
                     selected_row, selected_top,
                     sidebar_selected_row) = {
                    let hist = history.borrow();
                    let rows = pandia_neuf::history::history_rows(
                        &hist.recents,
                        &query,
                        now,
                        &history_collapsed.borrow(),
                        grouping,
                        en,
                    );
                    // Sélection sidebar réconciliée à chaque
                    // republication : encore visible = ligne
                    // bleue, disparue (recherche, repli,
                    // regroupement, retrait, effacement) =
                    // sélection retirée, jamais déplacée en
                    // silence sur un autre film.
                    let sidebar_selected = history_sidebar_selection
                        .borrow_mut()
                        .reconcile(&hist.recents, &rows);
                    let panel_items = rows.iter().enumerate()
                        .map(|(display_row, row)| {
                        use pandia_neuf::history::HistoryRow;
                        match row {
                            HistoryRow::Header {
                                label, count, collapsed, ..
                            } => {
                                let mut item = panel_row(
                                format!(
                                    "{} {label} · {count}",
                                    if *collapsed {
                                        "\u{25b8}"
                                    } else {
                                        "\u{25be}"
                                    }),
                                format!(
                                    "{label}, {count} {}",
                                    if en {
                                        if *count > 1 {
                                            "items"
                                        } else {
                                            "item"
                                        }
                                    } else if *count > 1 {
                                        "éléments"
                                    } else {
                                        "élément"
                                    }),
                                if en {
                                    if *collapsed {
                                        "Collapsed group, activate to expand"
                                    } else {
                                        "Expanded group, activate to collapse"
                                    }
                                } else if *collapsed {
                                    "Groupe replié, activer pour déplier"
                                } else {
                                    "Groupe déplié, activer pour replier"
                                }.into(),
                                count.to_string(),
                                1, false, false, true, true);
                                item.expanded = !collapsed;
                                item
                            }
                            HistoryRow::Entry { index } => {
                                let r = &hist.recents[*index];
                                let label = r.panel_label(now);
                                let mut item = panel_action(
                                    label.clone(),
                                    r.media_title().to_string(),
                                    label,
                                    r.progress_label());
                                item.selected =
                                    sidebar_selected
                                        == Some(display_row);
                                item
                            }
                        }
                    }).collect::<Vec<PanelRow>>();
                    let window_rows = rows.iter().map(|row| {
                        use pandia_neuf::history::HistoryRow;
                        match row {
                            HistoryRow::Header {
                                label, count, collapsed, ..
                            } => HistoryWindowRow {
                                media: label.clone().into(),
                                progress: "".into(),
                                played: "".into(),
                                header: true,
                                collapsed: *collapsed,
                                count: *count as i32,
                                accessible_label: format!(
                                    "{label}, {count}").into(),
                            },
                            HistoryRow::Entry { index } => {
                                let r = &hist.recents[*index];
                                HistoryWindowRow {
                                    media: r.media_title()
                                        .to_string().into(),
                                    progress: r.progress_label()
                                        .into(),
                                    played: r.played_column(now, en)
                                        .into(),
                                    header: false,
                                    collapsed: false,
                                    count: 0,
                                    accessible_label:
                                        r.panel_label(now).into(),
                                }
                            }
                        }
                    }).collect::<Vec<HistoryWindowRow>>();
                    // Fenêtre : pas de reconcile (sélection
                    // cachée par la recherche gardée), juste
                    // la ligne affichée si visible et son
                    // ordonnée pour le défilement minimal.
                    let window_selected = history_selected
                        .borrow()
                        .display_row(&hist.recents, &rows);
                    let selected_top = window_selected
                        .map(|row| {
                            pandia_neuf::history::history_window_row_top(
                                &rows, row)
                        })
                        .unwrap_or(0.0);
                    (rows, panel_items, window_rows,
                     hist.recents.len() as i32,
                     window_selected
                         .map(|row| row as i32)
                         .unwrap_or(-1),
                     selected_top,
                     sidebar_selected
                         .map(|row| row as i32)
                         .unwrap_or(-1))
                };
                // Compteur recherche historique : entrées
                // des lignes affichées (recherche = groupes
                // dépliés) sur total réel, aucun second
                // filtrage ; vide sans requête réelle.
                let history_results = rows.iter()
                    .filter(|row| matches!(
                        row,
                        pandia_neuf::history::HistoryRow::Entry { .. }))
                    .count();
                let history_results_label =
                    pandia_neuf::panels::history_search_results_label(
                        history_results,
                        count.max(0) as usize,
                        &query,
                        en,
                    ).unwrap_or_default();
                let history_results_accessible =
                    pandia_neuf::panels::history_search_results_label_full(
                        history_results,
                        count.max(0) as usize,
                        &query,
                        en,
                    ).unwrap_or_default();
                app.set_history_search_results(
                    history_results_label.clone().into());
                app.set_history_search_results_accessible(
                    history_results_accessible.clone().into());
                *history_row_map.borrow_mut() = rows;
                app.set_history_count(count);
                app.set_history_selected_row(sidebar_selected_row);
                app.set_history_recent_searches(
                    slint::ModelRc::new(slint::VecModel::from(
                        history_searches.borrow().items.iter()
                            .take(5)
                            .map(slint::SharedString::from)
                            .collect::<Vec<_>>())));
                if app.get_history_query().as_str() != query {
                    app.set_history_query(query.clone().into());
                }
                if let Some(window) = weak_window.upgrade() {
                    window.set_rows(slint::ModelRc::new(
                        slint::VecModel::from(window_rows)));
                    window.set_count(count);
                    // Même compteur que la sidebar, même
                    // compte : la fenêtre séparée ne filtre
                    // plus sans dire combien il reste.
                    window.set_search_results(
                        history_results_label.into());
                    window.set_search_results_accessible(
                        history_results_accessible.into());
                    // Ordonnée avant la ligne : le
                    // défilement minimal lit les deux.
                    window.set_selected_top(selected_top);
                    window.set_selected_row(selected_row);
                    window.set_lang_en(en);
    copy_palette(&app.global::<Palette>(), &window.global::<Palette>());
                    window.set_animations_enabled(
                        app.get_animations_enabled());
                    window.set_group_folder(
                        app.get_history_group_folder());
                    window.set_clear_armed(
                        app.get_history_clear_armed());
                    window.set_notice(app.get_notice());
                    if window.get_query().as_str() != query {
                        window.set_query(query.into());
                    }
                    let searches: Vec<slint::SharedString> =
                        history_searches.borrow().items.iter()
                            .map(|item| item.clone().into())
                            .collect();
                    window.set_recent_searches(
                        slint::ModelRc::new(
                            slint::VecModel::from(searches)));
                }
                panel_items
            };
            // Panneau fermé : garder le contenu affiché pour le
            // glissement de sortie 240 ms (sinon sidebar vide
            // qui glisse). Invisible hors écran ensuite, clics
            // coupés côté UI quand panel == 0. La fenêtre
            // historique, elle, vient d'être publiée ci-dessus.
            // Fenêtre Réglages séparée publiée avant le
            // retour panneau fermé : elle vit même sidebar
            // fermée. Lignes de la page choisie calculées
            // par le modèle pur, valeurs composées ici,
            // emprunt relâché avant les set_*.
            if settings_window_open.get() {
                if let Some(window) = weak_settings_window.upgrade() {
                    let en = app.get_lang_en();
                    let (categories, display, rows, title,
                         selected, default_visible) = {
                        let pr = prefs.borrow();
                        let selected = settings_page.get()
                            .min(pr.pages.len().saturating_sub(1));
                        let display =
                            pandia_neuf::settings_window::settings_display_rows_lang(
                                &pr, selected, en);
                        let categories = pr.pages.iter()
                            .map(|page| SettingsCategory {
                                label: pandia_neuf::settings_window::page_title_lang(
                                    page.id, page.title, en).into(),
                                // Glyphe dessiné côté interface
                                // par identifiant stable de page,
                                // jamais un symbole texte rendu
                                // par la police ni un index.
                                icon_kind: pandia_neuf::settings_window::category_icon_kind(page.id),
                                accessible_label: pandia_neuf::settings_window::page_title_lang(
                                    page.id, page.title, en).into(),
                            }).collect::<Vec<_>>();
                        let rows = display.iter().map(|row| {
                            if let Some(header) = &row.header {
                                return panel_row(
                                    header.clone(), header.clone(),
                                    String::new(), String::new(),
                                    1, false, false, true, false);
                            }
                            // Ligne d'action « Vérifier
                            // maintenant » façon Nami
                            // (kind 9) : bouton puis statut
                            // « Version X » secondaire,
                            // aucun champ du modèle.
                            if row.field_id.as_deref() == Some(
                                pandia_neuf::settings_window::CHECK_UPDATES_NOW_ID)
                            {
                                let label =
                                    pandia_neuf::settings_window::check_updates_now_label(en);
                                let version =
                                    pandia_neuf::version::current();
                                return panel_row(
                                    label.to_string(),
                                    if en {
                                        format!("{label}, current version {version}")
                                    } else {
                                        format!("{label}, version actuelle {version}")
                                    },
                                    String::new(),
                                    format!("Version {version}"),
                                    9, false, false, false, true);
                            }
                            let Some(field) = row.field_id.as_deref()
                                .and_then(|id| pr.field(id)) else {
                                // Carte périmée : ligne
                                // désactivée qui garde les
                                // indices alignés, jamais un
                                // autre champ édité.
                                let unavailable = if en {
                                    "This setting is unavailable"
                                } else {
                                    "Réglage indisponible"
                                };
                                return panel_row(
                                    unavailable.into(),
                                    unavailable.into(),
                                    String::new(), String::new(),
                                    6, false, false, false, false);
                            };
                            use pandia_neuf::panels::SettingKind;
                            let (v, kind, checkable, checked) =
                                match &field.kind {
                                    SettingKind::Bool => {
                                        let b = field.as_bool()
                                            .unwrap_or(false);
                                        (match (b, en) {
                                             (true, true) => "on",
                                             (false, true) => "off",
                                             (true, false) => "activé",
                                             (false, false) => "coupé",
                                         }.into(),
                                         2, true, b)
                                    }
                                    SettingKind::Choice(_) => (
                                        pandia_neuf::settings_window::field_choice_label_lang(
                                            field, en)
                                            .unwrap_or_default()
                                            .to_string(),
                                        3, false, false),
                                    SettingKind::Number { unit, .. } => (
                                        field.as_number().map(|n| {
                                            if unit.is_empty() {
                                                format!("{n}")
                                            } else {
                                                format!("{n} {}", pandia_neuf::settings_window::unit_lang(unit, en))
                                            }
                                        }).unwrap_or_default(),
                                        4, false, false),
                                    SettingKind::Text => (
                                        // Raccourcis : valeur
                                        // stockée française
                                        // affichée Space /
                                        // Shift+Right en anglais,
                                        // sans toucher au stocké.
                                        if field.id.starts_with("shortcuts.") {
                                            pandia_neuf::shortcuts::display_spec(
                                                field.as_text().unwrap_or_default(), en)
                                        } else {
                                            field.as_text()
                                                .unwrap_or_default()
                                                .to_string()
                                        },
                                        5, false, false),
                                };
                            // Aucune description visible
                            // (Nami) ; Narrator garde la seule
                            // raison hors périmètre, qui dit
                            // pourquoi le champ ne s'applique pas.
                            let description =
                                pandia_neuf::settings_window::scope_reason_lang(
                                    field, en)
                                    .unwrap_or_default().to_string();
                            let label =
                                pandia_neuf::settings_window::field_label_lang(
                                    field, en);
                            let browse =
                                pandia_neuf::settings_window::browse_folder_field(field.id);
                            let mut row = panel_row(
                                label.to_string(),
                                label.to_string(),
                                description, v,
                                kind, checkable, checked, false, true);
                            if browse {
                                row.browse = true;
                                // Narrator entend le champ et
                                // le dossier actuel, comme la
                                // valeur visible sous le libellé.
                                let current = field.as_text()
                                    .unwrap_or("").trim();
                                row.browse_label = match (en, current.is_empty()) {
                                    (true, true) => format!(
                                        "Browse… — {}, no folder chosen",
                                        label),
                                    (true, false) => format!(
                                        "Browse… — {}, currently {current}",
                                        label),
                                    (false, true) => format!(
                                        "Parcourir… — {}, aucun dossier choisi",
                                        label),
                                    (false, false) => format!(
                                        "Parcourir… — {}, actuellement {current}",
                                        label),
                                }.into();
                            }
                            row
                        }).collect::<Vec<PanelRow>>();
                        let page = &pr.pages[selected];
                        let title =
                            pandia_neuf::settings_window::page_title_lang(
                                page.id, page.title, en).to_string();
                        (categories, display, rows, title,
                         selected, selected == 0)
                    };
                    *settings_row_map.borrow_mut() = display;
                    settings_page.set(selected);
                    window.set_categories(slint::ModelRc::new(
                        slint::VecModel::from(categories)));
                    window.set_rows(slint::ModelRc::new(
                        slint::VecModel::from(rows)));
                    window.set_selected_page(selected as i32);
                    window.set_page_title(title.into());
                    window.set_default_apps_visible(default_visible);
                    window.set_lang_en(en);
    copy_palette(&app.global::<Palette>(), &window.global::<Palette>());
                    window.set_animations_enabled(
                        app.get_animations_enabled());
                    window.set_notice(app.get_notice());
                }
            }
            // Durées playlist apprises des sources déjà
            // connues, façon IINA : historique de lecture
            // (films déjà lus) et durée réelle du média en
            // cours. Sans cela, une playlist née de
            // l'ajout automatique du dossier affichait
            // « durée inconnue » pour des films connus.
            // Idempotent et borné (historique plafonné),
            // aucune durée inventée ni écrasée.
            {
                // Priorité déterministe : durée annoncée par
                // la liste (jamais écrasée, modèle), puis
                // durée réelle du média en cours, puis
                // historique. La première connue gagne.
                let mut known: Vec<(String, f64)> = Vec::new();
                let live = state.borrow().duration_s;
                let current = current_path.borrow().clone();
                if live > 0.0 && !current.is_empty() {
                    known.push((current, live));
                }
                known.extend(history
                    .borrow()
                    .recents
                    .iter()
                    .filter(|r| r.duration_s > 0.0)
                    .map(|r| (r.path.clone(), r.duration_s)));
                if !known.is_empty() {
                    playlist.borrow_mut().learn_durations(
                        known.iter().map(|(p, d)| (p.as_str(), *d)));
                }
            }
            // Contenu construit par emplacement : les deux
            // sidebars simultanées publient chacune titre,
            // onglets et lignes. Emplacement fermé : contenu
            // gardé tel quel pour le glissement de sortie,
            // republication à la réouverture.
            let build_panel =
                |panel: i32, tab: i32| -> (&str, Vec<String>, Vec<PanelRow>) {
                    match panel {
                1 => {
                    if tab == 2 {
                        // Onglet Historique façon Nami, même
                        // sidebar que playlist et chapitres :
                        // lignes groupées déjà composées,
                        // carte playlist vidée pour qu'aucun
                        // callback périmé ne remappe dessus.
                        playlist_row_map.borrow_mut().clear();
                        (if app.get_lang_en() { "Playlist, chapters and history" } else { "Playlist, chapitres et historique" }, vec!["Playlist".into(),
                              if app.get_lang_en() { "Chapters".into() } else { "Chapitres".into() },
                              if app.get_lang_en() { "History".into() } else { "Historique".into() }],
                         history_panel_items.clone())
                    } else if tab == 1 {
                        // Onglet Chapitres : aucune ligne
                        // playlist affichée, carte vidée
                        // pour qu'aucun callback périmé ne
                        // remappe sur d'anciennes lignes.
                        playlist_row_map.borrow_mut().clear();
                        // Chapitres réels libmpv
                        let list = player.borrow().as_ref().map(|m| {
                            // Borne anti-gel, comme les menus.
                            let n = m.get_i64("chapter-list/count")
                                .unwrap_or(0).clamp(0, 1000) as usize;
                            (0..n).map(|i| {
                                let t = m.get_string(&format!("chapter-list/{i}/title"))
                                    .unwrap_or_else(|| format!("Chapitre {}", i+1));
                                let at: f64 = m.get_string(&format!("chapter-list/{i}/time"))
                                    .and_then(|v| v.parse().ok()).unwrap_or(0.0);
                                Chapter { title: t, start_secs: at }
                            }).collect::<Vec<_>>()
                        });
                        if let Some(list) = list {
                            *chapters.borrow_mut() = Chapters::new(list);
                        }
                        (if app.get_lang_en() { "Playlist, chapters and history" } else { "Playlist, chapitres et historique" }, vec!["Playlist".into(),
                              if app.get_lang_en() { "Chapters".into() } else { "Chapitres".into() },
                              if app.get_lang_en() { "History".into() } else { "Historique".into() }],
                         chapters.borrow().chapters().iter().enumerate().map(|(i,c)| {
                             let at = pandia_neuf::fmt_time(c.start_secs);
                             panel_action(
                                 format!("{}  {}  {}", i+1, at, c.title),
                                 c.title.clone(),
                                 format!("Début à {at}"), at)
                         }).collect())
                    } else {
                        // Entrées grisées revérifiées à
                        // l'affichage : restauré = dégrisé
                        // (borné, voir recheck_missing_flags).
                        recheck_missing_flags(
                            &mut playlist.borrow_mut());
                        let pl = playlist.borrow();
                        // Liste plate (aucun groupe IPTV,
                        // absent de Nami) : lignes
                        // affichées et carte de remappage
                        // publiée pour tous les callbacks,
                        // recherche par titre et filtre
                        // favoris compris.
                        let display_rows =
                            pandia_neuf::panels::playlist_display_rows(
                                pl.items(),
                                &playlist_query.borrow(),
                                playlist_favorites_only.get(),
                                &prefs.borrow()
                                    .playlist_favorites,
                            );
                        *playlist_row_map.borrow_mut() =
                            display_rows.clone();
                        // Rang parmi les sélectionnées
                        // visibles : la géométrie du glisser
                        // compte des lignes affichées, les
                        // sélectionnées filtrées n'y
                        // prennent pas de place.
                        let mut visible_ranks =
                            vec![-1i32; display_rows.len()];
                        let mut visible_rank = 0i32;
                        for (display, index) in
                            display_rows.iter().enumerate()
                        {
                            if pl.is_selected(*index) {
                                visible_ranks[display] =
                                    visible_rank;
                                visible_rank += 1;
                            }
                        }
                        (if app.get_lang_en() { "Playlist, chapters and history" } else { "Playlist, chapitres et historique" }, vec!["Playlist".into(),
                              if app.get_lang_en() { "Chapters".into() } else { "Chapitres".into() },
                              if app.get_lang_en() { "History".into() } else { "Historique".into() }],
                         display_rows.iter().enumerate().map(|(display, i)| {
                             let i = *i;
                             let it = &pl.items()[i];
                             let current = pl.current_index() == Some(i);
                             let selected = pl.is_selected(i);
                             // Durée annoncée par la liste
                             // d'origine, visible à côté du
                             // titre ; inconnue = rien, jamais
                             // une fausse durée.
                             let duration = it.duration_secs
                                 .filter(|d| *d > 0.0)
                                 .map(pandia_neuf::fmt_time);
                             let mut row = panel_action(
                                 // Durée portée par `value`,
                                 // affichée à droite dans
                                 // l'interface : un titre long
                                 // ne la tronque jamais.
                                 format!("{}. {}", i+1, it.title),
                                 it.title.clone(),
                                 // Absent : Narrator entend
                                 // l'absence et la sortie,
                                 // jamais un titre muet.
                                 match (it.missing, current, &duration) {
                                     (true, _, Some(d)) => format!(
                                         "Fichier introuvable, \
                                          non lisible, retirable \
                                          de la liste, durée \
                                          annoncée {d}"),
                                     (true, _, None) =>
                                         "Fichier introuvable, \
                                          non lisible, retirable \
                                          de la liste"
                                             .into(),
                                     (false, true, Some(d)) => format!(
                                         "En cours de lecture, durée {d}"),
                                     (false, true, None) =>
                                         "En cours de lecture".into(),
                                     (false, false, Some(d)) =>
                                         format!("Durée {d}"),
                                     (false, false, None) =>
                                         String::new(),
                                 },
                                 match &duration {
                                     _ if it.missing =>
                                         "Introuvable".into(),
                                     Some(d) => d.clone(),
                                     None if current => "En cours".into(),
                                     None => String::new(),
                                 });
                            row.favorite =
                                pandia_neuf::panels::playlist_is_favorite(
                                    &prefs.borrow()
                                        .playlist_favorites,
                                    it);
                            row.missing = it.missing;
                             row.selected = selected;
                             row.can_move_up = i > 0;
                             row.can_move_down =
                                 i + 1 < pl.len();
                             // Rang dans la sélection visible :
                             // le glisser multi-lignes calcule
                             // le bord affiché du bloc déposé.
                             row.selected_rank =
                                 visible_ranks[display];
                             // Narrator entend les deux états
                             // sans confusion : en cours dans
                             // la description ci-dessus,
                             // sélection dite ici, toujours
                             // (sélectionné ou non).
                             row.description = format!(
                                 "{}{}",
                                 if row.description.is_empty() {
                                     String::new()
                                 } else {
                                     format!("{}, ", row.description)
                                 },
                                 if selected {
                                     "sélectionné"
                                 } else {
                                     "non sélectionné"
                                 }).into();
                             row
                         }).collect())
                    }
                }
                2 => {
                    let q = quick.borrow();
                    let lang_en = app.get_lang_en();
                    let animations = app.get_animations_enabled();
                    // Panneau Layout IINA (cahier §5) :
                    // compact, bord-à-bord et ajustement
                    // fenêtre-vidéo, mêmes réglages/action
                    // que Réglages Interface et menu Vidéo.
                    let compact = app.get_compact_interface();
                    let edge = app.get_edge_to_edge();
                    let (fit_ctx, fit_dims) = fit_context(
                        &app, &player,
                        app.get_has_media(), app.get_audio_only(),
                        app.get_music_mode(), app.get_mini_mode(),
                    );
                    let fit_refusal =
                        quick_fit_refusal(fit_ctx, lang_en);
                    let theme_value = quick_theme_label(
                        pref_choice(&prefs.borrow(),
                            "interface.theme"), lang_en);
                    let aspect_value = quick_aspect_label(
                        q.aspect_ratio.label(), lang_en);
                    let items = match tab {
                        0 => vec![
                            panel_row(
                                if lang_en {
                                    format!("Theme: {theme_value}")
                                } else {
                                    format!("Thème : {theme_value}")
                                },
                                if lang_en { "Theme" } else { "Thème" }.into(),
                                if lang_en {
                                    "System follows Windows, Light and Dark are forced; click to change"
                                } else {
                                    "Système suit Windows, Clair et Sombre sont forcés ; clic pour changer"
                                }.into(),
                                theme_value.into(),
                                3, false, false, false, true),
                            panel_row(
                                if lang_en { "Compact interface" } else { "Interface compacte" }.into(),
                                if lang_en { "Compact interface" } else { "Interface compacte" }.into(),
                                if lang_en {
                                    "Tightens panels, the control bar and menus"
                                } else {
                                    "Resserre panneaux, barre de contrôle et menus"
                                }.into(),
                                match (compact, lang_en) {
                                    (true, true) => "on",
                                    (false, true) => "off",
                                    (true, false) => "activée",
                                    (false, false) => "coupée",
                                }.into(),
                                2, true, compact, false, true),
                            panel_row(
                                if lang_en { "Edge-to-edge video" } else { "Vidéo bord à bord" }.into(),
                                if lang_en { "Edge-to-edge video" } else { "Vidéo bord à bord" }.into(),
                                match (edge, lang_en) {
                                    (true, true) =>
                                        "The video extends under the open sidebar",
                                    (false, true) =>
                                        "The video stays contained outside the open sidebar",
                                    (true, false) =>
                                        "La vidéo passe sous le panneau latéral ouvert",
                                    (false, false) =>
                                        "La vidéo reste contenue hors du panneau latéral ouvert",
                                }.into(),
                                match (edge, lang_en) {
                                    (true, true) => "on",
                                    (false, true) => "off",
                                    (true, false) => "activée",
                                    (false, false) => "coupée",
                                }.into(),
                                2, true, edge, false, true),
                            panel_toggle(
                                if lang_en { "Controls glass" } else { "Verre des contrôles" },
                                if lang_en {
                                    "Translucent floating bar tinted by the video; off, solid opaque background"
                                } else {
                                    "Barre flottante translucide teintée par la vidéo ; coupé, fond opaque uni"
                                },
                                app.get_glass_osc(), lang_en),
                            panel_toggle(
                                if lang_en { "Messages glass" } else { "Verre des messages" },
                                if lang_en {
                                    "Translucent on-screen messages tinted by the video; off, solid opaque background"
                                } else {
                                    "Messages à l'écran translucides teintés par la vidéo ; coupé, fond opaque uni"
                                },
                                app.get_glass_osd(), lang_en),
                            panel_toggle(
                                if lang_en { "Sidebar glass" } else { "Verre du panneau latéral" },
                                if lang_en {
                                    "Translucent sidebar tinted by the video; off, solid opaque background"
                                } else {
                                    "Panneau latéral translucide teinté par la vidéo ; coupé, fond opaque uni"
                                },
                                app.get_glass_sidebar(), lang_en),
                            panel_row(
                                match fit_dims {
                                    Some((w, h)) if fit_refusal.is_none() =>
                                        if lang_en {
                                            format!("Fit window to video ({w}×{h})")
                                        } else {
                                            format!("Ajuster la fenêtre à la vidéo ({w}×{h})")
                                        },
                                    _ => if lang_en {
                                        "Fit window to video".into()
                                    } else {
                                        "Ajuster la fenêtre à la vidéo".into()
                                    },
                                },
                                if lang_en { "Fit window to video" } else { "Ajuster la fenêtre à la vidéo" }.into(),
                                match (fit_refusal, fit_dims) {
                                    (Some(refusal), _) => refusal.into(),
                                    (None, Some((w, h))) => if lang_en {
                                        format!("Native video size, {w} by {h}, bounded to the screen")
                                    } else {
                                        format!("Taille native de la vidéo, {w} par {h}, bornée à l'écran")
                                    },
                                    (None, None) => String::new(),
                                },
                                match fit_dims {
                                    Some((w, h)) => format!("{w}×{h}"),
                                    None => String::new(),
                                },
                                0, false, false, false, fit_refusal.is_none()),
                            panel_toggle(
                                if lang_en { "Lock window aspect ratio" } else { "Verrouiller l'aspect de la fenêtre" },
                                if lang_en {
                                    "The window keeps the film's shape when resized; only while a video is playing"
                                } else {
                                    "La fenêtre garde la forme du film quand on la redimensionne ; vidéo en cours seulement"
                                },
                                aspect_lock_refresh.get().is_enabled(), lang_en),
                            panel_row(
                                "Animations".into(),
                                "Animations".into(), String::new(),
                                match (animations, lang_en) {
                                    (true, true) => "on",
                                    (false, true) => "off",
                                    (true, false) => "activées",
                                    (false, false) => "coupées",
                                }.into(),
                                2, true, animations, false, true),
                            panel_value(
                                if lang_en {
                                    format!("Bar: {}", match app.get_osc_position() {
                                        1 => "docked at the bottom",
                                        2 => "docked at the top",
                                        _ => "floating",
                                    })
                                } else {
                                    format!("Barre : {}", match app.get_osc_position() {
                                        1 => "dockée en bas",
                                        2 => "dockée en haut",
                                        _ => "flottante",
                                    })
                                },
                                if lang_en { "Controls position" } else { "Position des contrôles" },
                                if lang_en {
                                    format!("{} — click to change",
                                        match app.get_osc_position() {
                                            1 => "docked at the bottom",
                                            2 => "docked at the top",
                                            _ => "floating",
                                        })
                                } else {
                                    format!("{} — clic pour changer",
                                        match app.get_osc_position() {
                                            1 => "dockée en bas",
                                            2 => "dockée en haut",
                                            _ => "flottante",
                                        })
                                }, 3),
                            // Positions par famille (Layout
                            // IINA §5) : Réglages et Playlist/
                            // Chapitres chacun leur côté, clic
                            // bascule la famille visée seule.
                            panel_value(
                                if lang_en {
                                    format!("Settings sidebar: {} {}",
                                        if app.get_sidebar_settings_left() { "left" } else { "right" },
                                        app.get_sidebar_w() as i32)
                                } else {
                                    format!("Sidebar Réglages : {} {}",
                                        if app.get_sidebar_settings_left() { "gauche" } else { "droite" },
                                        app.get_sidebar_w() as i32)
                                },
                                if lang_en { "Settings sidebar" } else { "Sidebar Réglages" },
                                if lang_en {
                                    format!("{}, {} pixels — click to switch sides",
                                        if app.get_sidebar_settings_left() { "left" } else { "right" },
                                        app.get_sidebar_w() as i32)
                                } else {
                                    format!("{}, {} pixels — clic pour changer de côté",
                                        if app.get_sidebar_settings_left() { "gauche" } else { "droite" },
                                        app.get_sidebar_w() as i32)
                                }, 4),
                            panel_value(
                                if lang_en {
                                    format!("Playlist sidebar: {} {}",
                                        if app.get_sidebar_playlist_left() { "left" } else { "right" },
                                        app.get_sidebar_playlist_w() as i32)
                                } else {
                                    format!("Sidebar Playlist : {} {}",
                                        if app.get_sidebar_playlist_left() { "gauche" } else { "droite" },
                                        app.get_sidebar_playlist_w() as i32)
                                },
                                if lang_en { "Playlist/Chapters sidebar" } else { "Sidebar Playlist/Chapitres" },
                                if lang_en {
                                    format!("{}, {} pixels — click to switch sides",
                                        if app.get_sidebar_playlist_left() { "left" } else { "right" },
                                        app.get_sidebar_playlist_w() as i32)
                                } else {
                                    format!("{}, {} pixels — clic pour changer de côté",
                                        if app.get_sidebar_playlist_left() { "gauche" } else { "droite" },
                                        app.get_sidebar_playlist_w() as i32)
                                }, 4),
                        ],
                        1 => vec![
                            panel_value(
                                if lang_en {
                                    format!("Aspect ratio: {aspect_value}")
                                } else {
                                    format!("Format d'image : {aspect_value}")
                                },
                                if lang_en { "Aspect ratio" } else { "Format d'image" },
                                aspect_value.to_string(), 3),
                            panel_value(
                                if lang_en {
                                    format!("Rotation: {}°", q.rotation.degrees())
                                } else {
                                    format!("Rotation : {}°", q.rotation.degrees())
                                },
                                "Rotation",
                                if lang_en {
                                    format!("{} degrees", q.rotation.degrees())
                                } else {
                                    format!("{} degrés", q.rotation.degrees())
                                }, 3),
                            panel_value(
                                if lang_en {
                                    format!("Speed: {}×", q.speed())
                                } else {
                                    format!("Vitesse : {}×", q.speed())
                                },
                                if lang_en { "Speed" } else { "Vitesse" },
                                format!("{}×", q.speed()), 4),
                            // Ajustements d'image en curseurs
                            // glissants façon IINA (indices
                            // 3..7, -100..100, pas Narrator 10,
                            // glisser au point près).
                            panel_stepper(if lang_en { "Brightness" } else { "Luminosité" }.into(),
                                if lang_en { "Brightness" } else { "Luminosité" }.into(),
                                if lang_en { "Between minus 100 and plus 100, slider, click to increase by 10" } else { "Entre moins 100 et plus 100, curseur glissant, clic pour augmenter de 10" }.into(),
                                format!("{}", q.brightness()),
                                q.brightness() as f64,
                                pandia_neuf::panels::ADJUSTMENT_MIN as f64,
                                pandia_neuf::panels::ADJUSTMENT_MAX as f64,
                                10.0, "", true),
                            panel_stepper(if lang_en { "Contrast" } else { "Contraste" }.into(),
                                if lang_en { "Contrast" } else { "Contraste" }.into(),
                                if lang_en { "Between minus 100 and plus 100, slider, click to increase by 10" } else { "Entre moins 100 et plus 100, curseur glissant, clic pour augmenter de 10" }.into(),
                                format!("{}", q.contrast()),
                                q.contrast() as f64,
                                pandia_neuf::panels::ADJUSTMENT_MIN as f64,
                                pandia_neuf::panels::ADJUSTMENT_MAX as f64,
                                10.0, "", true),
                            panel_stepper(if lang_en { "Saturation" } else { "Saturation" }.into(),
                                if lang_en { "Saturation" } else { "Saturation" }.into(),
                                if lang_en { "Between minus 100 and plus 100, slider, click to increase by 10" } else { "Entre moins 100 et plus 100, curseur glissant, clic pour augmenter de 10" }.into(),
                                format!("{}", q.saturation()),
                                q.saturation() as f64,
                                pandia_neuf::panels::ADJUSTMENT_MIN as f64,
                                pandia_neuf::panels::ADJUSTMENT_MAX as f64,
                                10.0, "", true),
                            panel_stepper(if lang_en { "Gamma" } else { "Gamma" }.into(),
                                if lang_en { "Gamma" } else { "Gamma" }.into(),
                                if lang_en { "Between minus 100 and plus 100, slider, click to increase by 10" } else { "Entre moins 100 et plus 100, curseur glissant, clic pour augmenter de 10" }.into(),
                                format!("{}", q.gamma()),
                                q.gamma() as f64,
                                pandia_neuf::panels::ADJUSTMENT_MIN as f64,
                                pandia_neuf::panels::ADJUSTMENT_MAX as f64,
                                10.0, "", true),
                            panel_stepper(if lang_en { "Hue" } else { "Teinte" }.into(),
                                if lang_en { "Hue" } else { "Teinte" }.into(),
                                if lang_en { "Between minus 100 and plus 100, slider, click to increase by 10" } else { "Entre moins 100 et plus 100, curseur glissant, clic pour augmenter de 10" }.into(),
                                format!("{}", q.hue()),
                                q.hue() as f64,
                                pandia_neuf::panels::ADJUSTMENT_MIN as f64,
                                pandia_neuf::panels::ADJUSTMENT_MAX as f64,
                                10.0, "", true),
                            panel_action(
                                if lang_en { "Reset image" } else { "Réinitialiser l'image" }.into(),
                                if lang_en { "Reset image" } else { "Réinitialiser l'image" }.into(),
                                String::new(), String::new()),
                        ],
                        2 => {
                            // Égaliseur vertical dédié façon
                            // IINA (equalizer.rs) : préréglage
                            // dérivé des gains persistés, bloc
                            // 10 bandes verticales ±12 dB au
                            // pas de 1 dB, réinitialisation à
                            // plat. Lignes : 0 délai, 1 volume,
                            // 2 préréglage, 3 bloc vertical,
                            // 4 réinitialiser ; rappels de
                            // bande 3+bande inchangés pour
                            // glisser, molette, clavier,
                            // Narrator et champ numérique.
                            use pandia_neuf::equalizer as eq;
                            let gains = eq::sanitize_gains(
                                prefs.borrow().equalizer_gains);
                            let user_presets = prefs
                                .borrow()
                                .equalizer_user_presets
                                .clone();
                            let lang_en = app.get_lang_en();
                            let preset_name = eq::preset_label_with_user_lang(
                                gains, &user_presets, lang_en);
                            let mut rows = vec![
                            // Délai en curseur glissant
                            // façon IINA (cahier §5, champ
                            // délai) : -10..10 s au dixième,
                            // entaille au zéro, anciennes
                            // rangées +/− retirées sans
                            // doublon, clic libellé +0,1 s.
                            panel_stepper_precise(
                                if lang_en { "Delay" } else { "Délai" }.into(),
                                if lang_en { "Audio delay" } else { "Délai audio" }.into(),
                                if lang_en {
                                    "Between minus 10 and plus 10 seconds, slider in tenths of a second, click to increase by 0.1 second"
                                } else {
                                    "Entre moins 10 et plus 10 secondes, curseur glissant au dixième de seconde, clic pour augmenter de 0,1 seconde"
                                }.into(),
                                pandia_neuf::panels::format_delay_secs(q.audio_delay_secs()),
                                q.audio_delay_secs(),
                                pandia_neuf::panels::DELAY_MIN_SECS,
                                pandia_neuf::panels::DELAY_MAX_SECS,
                                pandia_neuf::panels::DELAY_NARRATOR_STEP_SECS,
                                pandia_neuf::panels::DELAY_DRAG_STEP_SECS,
                                " s", true),
                            panel_value(format!("Volume{} {} %", if lang_en { "" } else { " :" }, app.get_volume() as i32),
                                "Volume", format!("{} %", app.get_volume() as i32), 4),
                            panel_stepper(
                                if lang_en {
                                    format!("Equalizer preset: {preset_name}")
                                } else {
                                    format!("Préréglage égaliseur : {preset_name}")
                                },
                                if lang_en { "Equalizer preset" } else { "Préréglage de l'égaliseur" }.into(),
                                if lang_en {
                                    format!(
                                        "22 IINA-style presets and {} user profile(s), minus and plus buttons to browse, click for the next one",
                                        user_presets.len())
                                } else {
                                    format!(
                                        "22 préréglages façon IINA et {} profil(s) utilisateur, boutons moins et plus pour parcourir, clic pour le suivant",
                                        user_presets.len())
                                },
                                preset_name.clone().into(),
                                0.0, 0.0, 0.0, 1.0, "", false),
                            panel_equalizer(gains, &user_presets, lang_en),
                            ];
                            rows.push(panel_action_enabled(
                                if lang_en { "Reset equalizer" } else { "Réinitialiser l'égaliseur" }.into(),
                                if lang_en { "Reset equalizer to flat" } else { "Réinitialiser l'égaliseur à plat" }.into(),
                                if eq::is_flat(gains) {
                                    if lang_en { "Already flat" } else { "Déjà plat" }.into()
                                } else {
                                    String::new()
                                },
                                !eq::is_flat(gains)));
                            // Profils utilisateur : enregistrer
                            // seulement un réglage personnalisé
                            // non déjà nommé, supprimer
                            // seulement le profil courant.
                            let is_user = eq::user_preset_index(
                                gains, &user_presets).is_some();
                            let can_save = !is_user
                                && eq::preset_index(gains).is_none()
                                && user_presets.len()
                                    < eq::EQ_USER_PRESETS_MAX;
                            rows.push(panel_action_enabled(
                                if lang_en { "Save as profile" } else { "Enregistrer comme profil" }.into(),
                                if lang_en { "Save the equalizer setting as a user profile" } else { "Enregistrer le réglage égaliseur comme profil utilisateur" }.into(),
                                if can_save {
                                    if lang_en { "The current setting becomes a profile browsed after the IINA presets" } else { "Le réglage courant devient un profil parcouru après les préréglages IINA" }.into()
                                } else if is_user {
                                    if lang_en { "Already saved as a profile" } else { "Déjà enregistré comme profil" }.into()
                                } else if user_presets.len()
                                    >= eq::EQ_USER_PRESETS_MAX
                                {
                                    if lang_en { "Profile limit reached" } else { "Limite de profils atteinte" }.into()
                                } else {
                                    if lang_en { "Adjust a band to create a profile" } else { "Réglez une bande pour créer un profil" }.into()
                                },
                                can_save));
                            if is_user {
                                rows.push(panel_action_enabled(
                                    if lang_en {
                                        format!("Delete profile {preset_name}")
                                    } else {
                                        format!("Supprimer le profil {preset_name}")
                                    },
                                    if lang_en {
                                        format!("Delete equalizer profile {preset_name}")
                                    } else {
                                        format!("Supprimer le profil égaliseur {preset_name}")
                                    },
                                    if lang_en { "The current sound does not change" } else { "Le son actuel ne change pas" }.into(),
                                    true));
                            }
                            rows
                        }
                        _ => vec![
                            // Taille et délai en curseurs
                            // glissants façon IINA (cahier
                            // §5 : échelle et délai des
                            // sous-titres), anciennes
                            // rangées +/− retirées sans
                            // doublon. Indices : 0 taille,
                            // 1 délai, 2 position, 3 reset,
                            // 4 secondaire, 5 reset.
                            panel_stepper(
                                if lang_en { "Size" } else { "Taille" }.into(),
                                if lang_en { "Subtitle size" } else { "Taille des sous-titres" }.into(),
                                if lang_en {
                                    "Between 50 and 200 percent, slider to the nearest percent, click to increase by 10 percent"
                                } else {
                                    "Entre 50 et 200 pour cent, curseur glissant au pour cent près, clic pour augmenter de 10 pour cent"
                                }.into(),
                                format!("{} %", (q.sub_scale()*100.0).round() as i32),
                                q.sub_scale() * 100.0,
                                pandia_neuf::panels::SUB_SCALE_MIN_PERCENT,
                                pandia_neuf::panels::SUB_SCALE_MAX_PERCENT,
                                pandia_neuf::panels::SUB_SCALE_NARRATOR_STEP_PERCENT,
                                " %", false),
                            panel_stepper_precise(
                                if lang_en { "Delay" } else { "Délai" }.into(),
                                if lang_en { "Subtitle delay" } else { "Délai des sous-titres" }.into(),
                                if lang_en {
                                    "Between minus 10 and plus 10 seconds, slider in tenths of a second, click to increase by 0.1 second"
                                } else {
                                    "Entre moins 10 et plus 10 secondes, curseur glissant au dixième de seconde, clic pour augmenter de 0,1 seconde"
                                }.into(),
                                pandia_neuf::panels::format_delay_secs(q.sub_delay_secs()),
                                q.sub_delay_secs(),
                                pandia_neuf::panels::DELAY_MIN_SECS,
                                pandia_neuf::panels::DELAY_MAX_SECS,
                                pandia_neuf::panels::DELAY_NARRATOR_STEP_SECS,
                                pandia_neuf::panels::DELAY_DRAG_STEP_SECS,
                                " s", true),
                            // Position verticale façon IINA
                            // (cahier §5) : 100 = bas, monter
                            // diminue. Même préférence que
                            // Réglages > Sous-titres, gardée
                            // après fermeture.
                            // Positions en curseurs glissants
                            // (indices 2 et 4, 0 haut, 100 bas,
                            // pas Narrator 5, glisser au pour
                            // cent près), réinitialisations
                            // gardées en actions séparées.
                            panel_stepper("Position".into(),
                                if lang_en { "Subtitle vertical position" } else { "Position verticale des sous-titres" }.into(),
                                if lang_en {
                                    "0 at the top of the frame, 100 at the bottom, slider to the nearest percent, click to move down by 5 percent"
                                } else {
                                    "0 en haut de l'image, 100 en bas, curseur glissant au pour cent près, clic pour descendre de 5 pour cent"
                                }.into(),
                                format!("{} %", q.sub_pos() as i32),
                                q.sub_pos(),
                                pandia_neuf::panels::SUB_POS_MIN,
                                pandia_neuf::panels::SUB_POS_MAX,
                                pandia_neuf::panels::SUB_POS_STEP,
                                " %", false),
                            panel_action_enabled(
                                if lang_en { "Position: reset (bottom)" } else { "Position : réinitialiser (bas)" }.into(),
                                if lang_en { "Move subtitles to the bottom of the frame" } else { "Remettre les sous-titres en bas de l'image" }.into(),
                                if q.sub_pos() != pandia_neuf::panels::SUB_POS_DEFAULT {
                                    String::new()
                                } else if lang_en {
                                    "Already at the bottom of the frame".into()
                                } else {
                                    "Déjà en bas de l'image".into()
                                },
                                q.sub_pos() != pandia_neuf::panels::SUB_POS_DEFAULT),
                            // Secondaire façon IINA/mpv :
                            // haut par défaut, même curseur,
                            // même persistance partagée.
                            panel_stepper(
                                if lang_en { "Secondary" } else { "Secondaire" }.into(),
                                if lang_en { "Secondary subtitle vertical position" } else { "Position verticale du sous-titre secondaire" }.into(),
                                if lang_en {
                                    "0 at the top of the frame, 100 at the bottom, slider to the nearest percent, click to move down by 5 percent"
                                } else {
                                    "0 en haut de l'image, 100 en bas, curseur glissant au pour cent près, clic pour descendre de 5 pour cent"
                                }.into(),
                                format!("{} %", q.secondary_sub_pos() as i32),
                                q.secondary_sub_pos(),
                                pandia_neuf::panels::SUB_POS_MIN,
                                pandia_neuf::panels::SUB_POS_MAX,
                                pandia_neuf::panels::SUB_POS_STEP,
                                " %", false),
                            panel_action_enabled(
                                if lang_en { "Secondary: reset (top)" } else { "Secondaire : réinitialiser (haut)" }.into(),
                                if lang_en { "Move the secondary subtitle to the top of the frame" } else { "Remettre le sous-titre secondaire en haut de l'image" }.into(),
                                if q.secondary_sub_pos() != pandia_neuf::panels::SECONDARY_SUB_POS_DEFAULT {
                                    String::new()
                                } else if lang_en {
                                    "Already at the top of the frame".into()
                                } else {
                                    "Déjà en haut de l'image".into()
                                },
                                q.secondary_sub_pos() != pandia_neuf::panels::SECONDARY_SUB_POS_DEFAULT),
                        ],
                    };
                    (if lang_en { "Quick Settings" } else { "Réglages rapides" },
                     if lang_en {
                         vec!["Layout".into(), "Video".into(),
                              "Audio".into(), "Subtitles".into()]
                     } else {
                         vec!["Mise en page".into(), "Vidéo".into(),
                              "Audio".into(), "Sous-titres".into()]
                     }, items)
                }
                        _ => ("", vec![], vec![]),
                    }
                };
            if panels.playlist_open {
                let (title, tabs, items) =
                    build_panel(1, app.get_playlist_tab());
                app.set_playlist_title(title.into());
                app.set_playlist_tabs(slint::ModelRc::new(
                    slint::VecModel::from(tabs.into_iter()
                        .map(slint::SharedString::from)
                        .collect::<Vec<_>>())));
                app.set_playlist_items(slint::ModelRc::new(
                    slint::VecModel::from(items)));
            }
            if panels.settings_panel != 0 {
                let (title, tabs, items) = build_panel(
                    panels.settings_panel, app.get_settings_tab());
                app.set_settings_title(title.into());
                app.set_settings_tabs(slint::ModelRc::new(
                    slint::VecModel::from(tabs.into_iter()
                        .map(slint::SharedString::from)
                        .collect::<Vec<_>>())));
                app.set_settings_items(slint::ModelRc::new(
                    slint::VecModel::from(items)));
            }
            // État playlist pour les actions de sidebar :
            // seulement onglet Playlist, sinon aucune
            // action de ligne ni pied de panneau.
            if panels.playlist_open && app.get_playlist_tab() == 0 {
                let pl = playlist.borrow();
                app.set_playlist_mode(true);
                if app.get_playlist_query().as_str()
                    != playlist_query.borrow().as_str()
                {
                    app.set_playlist_query(
                        playlist_query.borrow().clone().into());
                }
                // Compteur de recherche : entrées visibles
                // des lignes affichées sur total réel,
                // aucun second filtrage. Sans requête,
                // aucun compteur.
                let search_results =
                    playlist_row_map.borrow().len();
                app.set_playlist_search_results(
                    pandia_neuf::panels::playlist_search_results_label(
                        search_results,
                        pl.items().len(),
                        &playlist_query.borrow(),
                        app.get_lang_en(),
                    ).unwrap_or_default().into());
                app.set_playlist_search_results_accessible(
                    pandia_neuf::panels::playlist_search_results_label_full(
                        search_results,
                        pl.items().len(),
                        &playlist_query.borrow(),
                        app.get_lang_en(),
                    ).unwrap_or_default().into());
                app.set_playlist_recent_searches(
                    slint::ModelRc::new(slint::VecModel::from(
                        playlist_searches.borrow().items.iter()
                            .take(5)
                            .map(slint::SharedString::from)
                            .collect::<Vec<_>>())));
                app.set_playlist_favorites_only(
                    playlist_favorites_only.get());
                let fav_present =
                    pandia_neuf::panels::playlist_favorites_present_count(
                        pl.items(),
                        &prefs.borrow().playlist_favorites);
                app.set_playlist_favorites_count(
                    fav_present as i32);
                app.set_playlist_favorites_accessible(
                    pandia_neuf::panels::playlist_favorites_filter_label(
                        fav_present,
                        playlist_favorites_only.get(),
                        app.get_lang_en()).into());
                app.set_playlist_shuffled(pl.is_shuffled());
                app.set_playlist_loop_mode(match pl.loop_mode() {
                    pandia_neuf::panels::LoopMode::Off => 0,
                    pandia_neuf::panels::LoopMode::File => 1,
                    pandia_neuf::panels::LoopMode::Playlist => 2,
                });
                // Pied honnête : avec une sélection, le
                // nombre et la durée de la sélection ;
                // sans, le total de la liste.
                let en = app.get_lang_en();
                app.set_playlist_total(pl.selection_label(en)
                    .unwrap_or_else(|| pl.total_duration_label(en))
                    .into());
                app.set_playlist_total_accessible(
                    pl.selection_label_full(en)
                        .unwrap_or_else(|| {
                            pl.total_duration_label_full(en)
                        })
                        .into());
                app.set_playlist_selection_count(
                    pl.selected_count() as i32);
                // Sélection visible seule pour la
                // géométrie du glisser (filtrées exclues).
                app.set_playlist_visible_selection_count(
                    playlist_row_map.borrow().iter()
                        .filter(|index| pl.is_selected(**index))
                        .count() as i32);
                app.set_playlist_sort_mode(match pl.sort_mode() {
                    None => 0,
                    Some(pandia_neuf::panels::SortMode::ByName) => 1,
                    Some(pandia_neuf::panels::SortMode::ByPath) => 2,
                });
                // Courant en coordonnée affichée :
                // recherche et filtre décalent les
                // lignes, le glyphe en cours vise la
                // vraie ligne.
                app.set_panel_current_index(
                    pl.current_index()
                        .and_then(|i| {
                            pandia_neuf::panels::playlist_display_row_of_entry(
                                &playlist_row_map.borrow(), i)
                        })
                        .map(|row| row as i32)
                        .unwrap_or(-1));
            } else {
                app.set_playlist_mode(false);
                app.set_playlist_search_results("".into());
                app.set_playlist_search_results_accessible("".into());
                app.set_playlist_recent_searches(
                    slint::ModelRc::new(slint::VecModel::from(
                        Vec::<slint::SharedString>::new())));
                app.set_playlist_favorites_only(false);
                app.set_playlist_favorites_count(0);
                app.set_playlist_favorites_accessible("".into());
                app.set_playlist_shuffled(false);
                app.set_playlist_loop_mode(0);
                app.set_playlist_total("".into());
                app.set_playlist_total_accessible("".into());
                app.set_playlist_selection_count(0);
                app.set_playlist_visible_selection_count(0);
                app.set_playlist_sort_mode(0);
                app.set_panel_current_index(-1);
            }
            // Actions historique seulement sur son panneau :
            // retrait au survol et pied « Tout effacer ».
            app.set_history_mode(
                panels.playlist_open && app.get_playlist_tab() == 2);
        })
    };
    // Ouverture de la fenêtre historique séparée façon
    // IINA (menu Fichier, Maj+Ctrl+H) : publie l'état
    // partagé, montre la fenêtre 800×600, focus sur la
    // recherche. Déjà ouverte : premier plan seulement,
    // jamais une seconde fenêtre.
    let open_history_window: Rc<dyn Fn()> = {
        let weak_window = history_window.as_weak();
        let open_flag = history_window_open.clone();
        let refresh = refresh_panel.clone();
        let geometry = history_geometry.clone();
        let position_restored = history_position_restored.clone();
        Rc::new(move || {
            let Some(window) = weak_window.upgrade() else {
                return;
            };
            open_flag.set(true);
            refresh();
            // Première ouverture : position gardée posée
            // avant affichage si la fenêtre système existe
            // déjà, sinon juste après (saut unique, jamais
            // ensuite : la fenêtre masquée garde sa place).
            if !position_restored.get()
                && restore_history_window_position(
                    &window, geometry.get())
            {
                position_restored.set(true);
            }
            if let Err(e) = window.show() {
                open_flag.set(false);
                eprintln!(
                    "[pandia-neuf] fenêtre historique : {e}");
                return;
            }
            apply_secondary_mica(&window);
            if !position_restored.get() {
                restore_history_window_position(
                    &window, geometry.get());
                position_restored.set(true);
            }
            {
                use slint::winit_030::WinitWindowAccessor;
                window.window().with_winit_window(|w| {
                    w.focus_window();
                });
            }
            window.invoke_focus_search();
        })
    };
    // Ouverture de la fenêtre Réglages séparée Nami :
    // page demandée, géométrie gardée restaurée à la
    // première ouverture, focus contenu.
    // Déjà ouverte : même fenêtre au premier plan, jamais
    // une seconde.
    let open_settings_window: Rc<dyn Fn(usize)> = {
        let weak_window = settings_window.as_weak();
        let open_flag = settings_window_open.clone();
        let page = settings_page.clone();
        let refresh = refresh_panel.clone();
        let geometry = settings_geometry.clone();
        let position_restored = settings_position_restored.clone();
        Rc::new(move |requested_page| {
            let Some(window) = weak_window.upgrade() else {
                return;
            };
            page.set(requested_page.min(10));
            open_flag.set(true);
            refresh();
            if !position_restored.get()
                && restore_settings_window_position(
                    &window, geometry.get())
            {
                position_restored.set(true);
            }
            if let Err(e) = window.show() {
                open_flag.set(false);
                eprintln!("[pandia-neuf] fenêtre réglages : {e}");
                return;
            }
            apply_secondary_mica(&window);
            if !position_restored.get() {
                restore_settings_window_position(
                    &window, geometry.get());
                position_restored.set(true);
            }
            {
                use slint::winit_030::WinitWindowAccessor;
                window.window().with_winit_window(|w| {
                    w.focus_window();
                });
            }
            window.invoke_focus_content();
        })
    };
    // Ouverture de la fenêtre Journal séparée façon
    // IINA (cahier §10 ; Fenêtre > Affichage des
    // journaux, Ctrl+L) : journal relu à chaque
    // ouverture, géométrie gardée restaurée à la
    // première, focus recherche. Déjà ouverte : même
    // fenêtre relue au premier plan, jamais une
    // seconde.
    let open_log_window: Rc<dyn Fn()> = {
        let weak_window = log_window.as_weak();
        let open_flag = log_window_open.clone();
        let reload = reload_log_window.clone();
        let geometry = log_geometry.clone();
        let position_restored = log_position_restored.clone();
        Rc::new(move || {
            let Some(window) = weak_window.upgrade() else {
                return;
            };
            open_flag.store(true, Ordering::SeqCst);
            reload();
            if !position_restored.get()
                && restore_log_window_position(
                    &window, geometry.get())
            {
                position_restored.set(true);
            }
            if let Err(e) = window.show() {
                open_flag.store(false, Ordering::SeqCst);
                eprintln!("[pandia-neuf] fenêtre journal : {e}");
                return;
            }
            apply_secondary_mica(&window);
            if !position_restored.get() {
                restore_log_window_position(
                    &window, geometry.get());
                position_restored.set(true);
            }
            {
                use slint::winit_030::WinitWindowAccessor;
                window.window().with_winit_window(|w| {
                    w.focus_window();
                });
            }
            window.invoke_focus_search();
            window.invoke_scroll_to_end();
        })
    };
    // Bascule de la fenêtre Inspecteur séparée façon
    // IINA (Fenêtre > Inspecteur, Ctrl+I) : ouverte =
    // masquée sans arrêter le film, fermée = montrée au
    // premier plan avec instantané frais, ou état vide
    // honnête sans média. Non modale : aucune autre
    // fenêtre ni aucun dépôt n'est bloqué par elle.
    let toggle_inspector_window: Rc<dyn Fn()> = {
        let weak = app.as_weak();
        let weak_window = inspector_window.as_weak();
        let open_flag = inspector_window_open.clone();
        let snapshot = inspector_snapshot.clone();
        let status_override = inspector_status_override.clone();
        let copy_generation = inspector_copy_generation.clone();
        let publish = publish_inspector_window.clone();
        let geometry = inspector_geometry.clone();
        let position_restored =
            inspector_position_restored.clone();
        let player = player.clone();
        let current_path = current_path.clone();
        let state = state.clone();
        Rc::new(move || {
            let (Some(app), Some(window)) =
                (weak.upgrade(), weak_window.upgrade())
            else {
                return;
            };
            copy_generation.fetch_add(1, Ordering::SeqCst);
            if open_flag.get() {
                open_flag.set(false);
                app.set_inspector_open(false);
                save_inspector_window_geometry(&window);
                let _ = window.hide();
                return;
            }
            let has_media = state.borrow().has_media;
            let collected = if has_media {
                player.borrow().as_ref().map(|m| {
                    collect_inspector(
                        m, &current_path.borrow().clone())
                })
            } else {
                None
            };
            *snapshot.borrow_mut() = collected;
            *lock_tolerant(&status_override) =
                if has_media && player.borrow().is_none() {
                    Some(if app.get_lang_en() {
                        "libmpv unavailable".into()
                    } else {
                        "libmpv indisponible".into()
                    })
                } else {
                    None
                };
            open_flag.set(true);
            app.set_inspector_open(true);
            publish();
            if !position_restored.get()
                && restore_inspector_window_position(
                    &window, geometry.get())
            {
                position_restored.set(true);
            }
            if let Err(e) = window.show() {
                open_flag.set(false);
                app.set_inspector_open(false);
                eprintln!("[pandia-neuf] fenêtre inspecteur : {e}");
                return;
            }
            apply_secondary_mica(&window);
            if !position_restored.get() {
                restore_inspector_window_position(
                    &window, geometry.get());
                position_restored.set(true);
            }
            {
                use slint::winit_030::WinitWindowAccessor;
                window.window().with_winit_window(|w| {
                    w.focus_window();
                });
            }
            window.invoke_focus_search();
        })
    };
    {
        // Gestes de la fenêtre Journal : recherche,
        // filtre niveau, actualiser, copier toutes les
        // lignes correspondantes (plafond d'affichage
        // non appliqué à la copie), ouvrir le dossier
        // (ancien geste Explorateur conservé en bouton
        // secondaire),
        // fermeture = masquage.
        let weak = app.as_weak();
        let weak_window = log_window.as_weak();
        let open_flag = log_window_open.clone();
        let query = log_query.clone();
        let filter = log_level_filter.clone();
        let snapshot = log_snapshot.clone();
        let status_override = log_status_override.clone();
        let shared = log_shared.clone();
        let publish = publish_log_window.clone();
        let reload = reload_log_window.clone();
        {
            let open_flag = open_flag.clone();
            let query = query.clone();
            let status_override = status_override.clone();
            let publish = publish.clone();
            log_window.on_query_changed(move |text| {
                if !open_flag.load(Ordering::SeqCst) { return; }
                *lock_tolerant(&query) = text.to_string();
                *lock_tolerant(&status_override) = None;
                publish();
            });
        }
        {
            let open_flag = open_flag.clone();
            let filter = filter.clone();
            let status_override = status_override.clone();
            let publish = publish.clone();
            log_window.on_level_filter_changed(move |index| {
                if !open_flag.load(Ordering::SeqCst) { return; }
                filter.store(
                    pandia_neuf::log_window::LevelFilter::from_index(
                        index,
                    )
                    .index(),
                    Ordering::SeqCst,
                );
                *lock_tolerant(&status_override) = None;
                publish();
            });
        }
        {
            let open_flag = open_flag.clone();
            let weak_window = weak_window.clone();
            log_window.on_refresh(move || {
                if open_flag.load(Ordering::SeqCst) {
                    reload();
                    if let Some(window) = weak_window.upgrade() {
                        window.invoke_scroll_to_end();
                    }
                }
            });
        }
        {
            let weak = weak.clone();
            let open_flag = open_flag.clone();
            let query = query.clone();
            let filter = filter.clone();
            let snapshot = snapshot.clone();
            let shared = shared.clone();
            let weak_window = weak_window.clone();
            log_window.on_copy_visible(move || {
                if !open_flag.load(Ordering::SeqCst)
                    || shared.loading.load(Ordering::SeqCst)
                {
                    return;
                }
                let Some(app) = weak.upgrade() else { return };
                let en = app.get_lang_en();
                let generation =
                    shared.generation.load(Ordering::SeqCst);
                let query_text = lock_tolerant(&query).clone();
                let (text, count) = {
                    let snap = lock_tolerant(&snapshot);
                    let visible =
                        pandia_neuf::log_window::visible_lines(
                            &snap,
                            &query_text,
                            pandia_neuf::log_window::LevelFilter::from_index(
                                filter.load(Ordering::SeqCst),
                            ),
                        );
                    (
                        pandia_neuf::log_window::visible_text(
                            &visible,
                        ),
                        visible.len(),
                    )
                };
                if count == 0 { return; }
                // Copie hors thread UI, résultat dit
                // dans le pied de cette fenêtre si elle
                // est toujours ouverte sur la même
                // génération et hors lecture (Weak et
                // état partagé Arc traversent les
                // threads, jamais les Rc d'état).
                let weak_window = weak_window.clone();
                let shared = shared.clone();
                copy_to_clipboard_async(text, move |ok| {
                    let _ = slint::invoke_from_event_loop(move || {
                        if !shared.open.load(Ordering::SeqCst)
                            || shared.loading.load(Ordering::SeqCst)
                            || shared
                                .generation
                                .load(Ordering::SeqCst)
                                != generation
                        {
                            return;
                        }
                        if let Some(window) = weak_window.upgrade() {
                            window.set_status(
                                if ok && en {
                                    format!("{count} line(s) copied")
                                } else if ok {
                                    format!("{count} ligne(s) copiée(s)")
                                } else if en {
                                    "Copy failed".into()
                                } else {
                                    "Copie impossible".into()
                                }
                                .into(),
                            );
                        }
                    });
                });
            });
        }
        {
            let weak = weak.clone();
            let open_flag = open_flag.clone();
            let status_override = status_override.clone();
            let publish = publish.clone();
            log_window.on_open_folder(move || {
                if !open_flag.load(Ordering::SeqCst) { return; }
                let Some(app) = weak.upgrade() else { return };
                let en = app.get_lang_en();
                let log = Settings::data_dir()
                    .join("pandia-neuf.log");
                let outcome = if log.exists() {
                    open_in_explorer(&log, true, en)
                } else {
                    Err(if en {
                        "No log yet (enable it in Settings > Advanced)"
                            .into()
                    } else {
                        "Aucun journal pour le moment (activation dans Réglages > Avancé)"
                            .into()
                    })
                };
                if let Err(e) = outcome {
                    *lock_tolerant(&status_override) = Some(e);
                    publish();
                }
            });
        }
        {
            let weak_window = weak_window.clone();
            let open_flag = open_flag.clone();
            log_window.on_close_window(move || {
                open_flag.store(false, Ordering::SeqCst);
                if let Some(window) = weak_window.upgrade() {
                    save_log_window_geometry(&window);
                    let _ = window.hide();
                }
            });
        }
    }
    {
        // Gestes de la fenêtre Inspecteur : recherche
        // accents pliés, copie des lignes visibles hors
        // thread UI (résultat dans le pied, génération
        // vérifiée), fermeture = masquage sans quitter.
        let weak = app.as_weak();
        let weak_window = inspector_window.as_weak();
        let open_flag = inspector_window_open.clone();
        let query = inspector_query.clone();
        let snapshot = inspector_snapshot.clone();
        let status_override = inspector_status_override.clone();
        let copy_generation = inspector_copy_generation.clone();
        let publish = publish_inspector_window.clone();
        {
            let open_flag = open_flag.clone();
            let query = query.clone();
            let status_override = status_override.clone();
            let copy_generation = copy_generation.clone();
            let publish = publish.clone();
            inspector_window.on_query_changed(move |text| {
                if !open_flag.get() { return; }
                copy_generation.fetch_add(1, Ordering::SeqCst);
                *query.borrow_mut() = text.to_string();
                *lock_tolerant(&status_override) = None;
                publish();
            });
        }
        {
            let weak = weak.clone();
            let weak_window = weak_window.clone();
            let open_flag = open_flag.clone();
            let query = query.clone();
            let snapshot = snapshot.clone();
            let status_override = status_override.clone();
            let copy_generation = copy_generation.clone();
            inspector_window.on_copy_visible(move || {
                if !open_flag.get() { return; }
                let Some(app) = weak.upgrade() else { return };
                let en = app.get_lang_en();
                let generation =
                    copy_generation.load(Ordering::SeqCst);
                let query_text = query.borrow().clone();
                let snap = snapshot.borrow().clone();
                let Some(snap) = snap else { return };
                let all =
                    pandia_neuf::inspector::inspector_rows_lang(
                        &snap, en);
                let visible =
                    pandia_neuf::inspector::visible_rows(
                        &all, &query_text);
                if visible.is_empty() { return; }
                let count = visible.len();
                let text =
                    pandia_neuf::inspector::visible_text(&visible);
                let weak_window = weak_window.clone();
                let status_override = status_override.clone();
                let copy_generation = copy_generation.clone();
                copy_to_clipboard_async(text, move |ok| {
                    let status_override = status_override.clone();
                    let copy_generation = copy_generation.clone();
                    let weak_window = weak_window.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        if copy_generation.load(Ordering::SeqCst)
                            != generation
                        {
                            return;
                        }
                        let message = if ok && en {
                            format!("{count} line(s) copied")
                        } else if ok {
                            format!("{count} ligne(s) copiée(s)")
                        } else if en {
                            "Copy failed".into()
                        } else {
                            "Copie impossible".into()
                        };
                        *lock_tolerant(&status_override) =
                            Some(message.clone());
                        if let Some(window) =
                            weak_window.upgrade()
                        {
                            window.set_status(message.into());
                        }
                    });
                });
            });
        }
        {
            let weak = weak.clone();
            let weak_window = weak_window.clone();
            let open_flag = open_flag.clone();
            let copy_generation = copy_generation.clone();
            inspector_window.on_close_window(move || {
                copy_generation.fetch_add(1, Ordering::SeqCst);
                open_flag.set(false);
                if let Some(window) = weak_window.upgrade() {
                    save_inspector_window_geometry(&window);
                    let _ = window.hide();
                }
                if let Some(app) = weak.upgrade() {
                    app.set_inspector_open(false);
                }
            });
        }
    }
    {
        // Gestes de la fenêtre Réglages : page, champ par
        // identifiant stable (carte du modèle pur),
        // Applications par défaut, fermeture =
        // masquage, édition texte déléguée au même
        // gestionnaire que la fenêtre principale.
        let weak = app.as_weak();
        let weak_window = settings_window.as_weak();
        let open_flag = settings_window_open.clone();
        let page = settings_page.clone();
        let row_map = settings_row_map.clone();
        let prefs = prefs.clone();
        let player = player.clone();
        let osc_delay_ms = osc_delay_ms.clone();
        let shortcuts = shortcuts.clone();
        let editing_field = editing_field.clone();
        let text_from_settings = text_edit_from_settings.clone();
        let refresh = refresh_panel.clone();
        let quick = quick.clone();
        {
            let open_flag = open_flag.clone();
            let page = page.clone();
            let refresh = refresh.clone();
            settings_window.on_page_clicked(move |index| {
                if !open_flag.get() { return; }
                page.set((index.max(0) as usize).min(10));
                refresh();
            });
        }
        {
            let weak = weak.clone();
            let weak_window = weak_window.clone();
            let open_flag = open_flag.clone();
            let row_map = row_map.clone();
            let prefs = prefs.clone();
            let player = player.clone();
            let osc_delay_ms = osc_delay_ms.clone();
            let shortcuts = shortcuts.clone();
            let editing_field = editing_field.clone();
            let text_from_settings = text_from_settings.clone();
            let refresh = refresh.clone();
            let quick = quick.clone();
            settings_window.on_row_clicked(move |index| {
                if !open_flag.get() { return; }
                let Some(app) = weak.upgrade() else { return };
                let Some(field_id) = row_map.borrow()
                    .get(index.max(0) as usize)
                    .and_then(|row| row.field_id.clone()) else {
                    return;
                };
                // Bouton « Vérifier maintenant » façon
                // Nami : même geste manuel que l'entrée
                // de menu, aucun moteur dupliqué, aucune
                // persistance, confirmations existantes
                // gardées. La notice du verdict est
                // resynchronisée dans cette fenêtre au
                // rafraîchissement.
                if field_id
                    == pandia_neuf::settings_window::CHECK_UPDATES_NOW_ID
                {
                    check_updates_manually(&app, &prefs);
                    refresh();
                    return;
                }
                // Bascule/cycle par identifiant stable,
                // application immédiate gardée.
                let mut notice: Option<String> = None;
                let mut animations_ui: Option<bool> = None;
                let mut text_edit: Option<(String, String, String)> = None;
                {
                    let mut pr = prefs.borrow_mut();
                    let Some(field) = pr.field_mut(&field_id) else {
                        return;
                    };
                    if field.scope.is_out_of_scope() {
                        let en = app.get_lang_en();
                        notice = Some(if en {
                            format!(
                                "{}: out of scope for the player",
                                pandia_neuf::settings_window::field_label_lang(
                                    field, true))
                        } else {
                            format!(
                                "{} : hors périmètre du lecteur",
                                field.label)
                        });
                    } else if let Some(b) = field.as_bool() {
                        field.set_bool(!b);
                        if field.id == "interface.animations" {
                            animations_ui = Some(!b);
                        }
                    } else if let pandia_neuf::panels::SettingKind::Choice(opts) = field.kind {
                        let cur = if let pandia_neuf::panels::SettingValue::Choice(c) = field.value { c } else { 0 };
                        field.set_choice((cur + 1) % opts.len().max(1));
                    } else if let pandia_neuf::panels::SettingKind::Number { step, min, max, .. } = field.kind {
                        if let Some(v) = field.as_number() {
                            let nv = if v + step > max { min } else { v + step };
                            field.set_number(nv);
                        }
                    } else {
                        text_edit = Some((
                            field.id.to_string(),
                            pandia_neuf::settings_window::field_label_lang(
                                field, app.get_lang_en()).to_string(),
                            // Modale raccourci ouverte dans
                            // la langue affichée ; la
                            // sauvegarde recanonise.
                            if field.id.starts_with("shortcuts.") {
                                pandia_neuf::shortcuts::display_spec(
                                    field.as_text().unwrap_or(""),
                                    app.get_lang_en())
                            } else {
                                field.as_text().unwrap_or("").to_string()
                            },
                        ));
                    }
                }
                if is_update_setting(&field_id) {
                    clear_network_pending(Some(&app));
                }
                if let Some(n) = notice { app.set_notice(n.into()); }
                if let Some(v) = animations_ui {
                    app.set_animations_enabled(v);
                }
                if let Some((id, label, value)) = text_edit {
                    *editing_field.borrow_mut() = id;
                    text_from_settings.set(true);
                    if let Some(window) = weak_window.upgrade() {
                        window.set_text_edit_label(label.into());
                        window.set_text_edit_value(value.into());
                        window.set_text_edit_open(true);
                        window.invoke_focus_text_edit();
                    }
                }
                save_prefs(&prefs);
                if field_id == "shortcuts.profile" {
                    let prof = pref_choice(
                        &prefs.borrow(), "shortcuts.profile");
                    let vals: &[(&str, &str)] = match prof {
                        1 => &[("shortcuts.play_pause", "Espace"), ("shortcuts.fullscreen", "F"), ("shortcuts.next", ">"), ("shortcuts.previous", "<"), ("shortcuts.chapter_next", "PageDown"), ("shortcuts.chapter_previous", "PageUp"), ("shortcuts.mute", "M"), ("shortcuts.screenshot", "S")],
                        0 => &[("shortcuts.play_pause", "Espace"), ("shortcuts.fullscreen", "F"), ("shortcuts.next", "Maj+Droite"), ("shortcuts.previous", "Maj+Gauche"), ("shortcuts.chapter_next", "PageDown"), ("shortcuts.chapter_previous", "PageUp"), ("shortcuts.mute", "M"), ("shortcuts.screenshot", "S")],
                        _ => &[],
                    };
                    {
                        let mut pr = prefs.borrow_mut();
                        for (id, v) in vals {
                            if let Some(f) = pr.field_mut(id) {
                                f.set_text(*v);
                            }
                        }
                    }
                    save_prefs(&prefs);
                }
                apply_preferences(
                    &app, &prefs, &player, &osc_delay_ms, &shortcuts);
                // Position des sous-titres éditée ici :
                // le panneau rapide affiche la même
                // valeur, jamais l'ancienne.
                if field_id == "subtitles.position" {
                    quick.borrow_mut().set_sub_pos(pref_num(
                        &prefs.borrow(), "subtitles.position",
                        pandia_neuf::panels::SUB_POS_DEFAULT));
                }
                if field_id == "subtitles.secondary_position" {
                    quick.borrow_mut().set_secondary_sub_pos(pref_num(
                        &prefs.borrow(), "subtitles.secondary_position",
                        pandia_neuf::panels::SECONDARY_SUB_POS_DEFAULT));
                }
                refresh();
            });
        }
        {
            // « Parcourir… » des deux champs dossier
            // (captures, paquets de mise à jour) :
            // sélecteur de dossier natif rfd déjà
            // utilisé partout, départ = valeur actuelle
            // si elle existe, annulation = rien ne
            // change. Le choix repasse par l'édition
            // texte validée : même persistance et mêmes
            // effets (création du dossier de captures,
            // application des préférences) qu'une saisie.
            let weak = weak.clone();
            let open_flag = open_flag.clone();
            let row_map = row_map.clone();
            let prefs = prefs.clone();
            let editing_field = editing_field.clone();
            let text_from_settings = text_from_settings.clone();
            let refresh = refresh.clone();
            settings_window.on_browse_clicked(move |index| {
                if !open_flag.get() { return; }
                let Some(app) = weak.upgrade() else { return };
                // editing_field est partagé avec la modale
                // de la fenêtre principale : ne jamais
                // l'écraser pendant une édition en cours,
                // sinon sa validation écrirait dans le
                // champ dossier.
                if app.get_text_edit_open() {
                    app.set_notice(if app.get_lang_en() {
                        "Finish the current edit first".into()
                    } else {
                        "Termine d'abord l'édition en cours".into()
                    });
                    refresh();
                    return;
                }
                let Some(field_id) = row_map.borrow()
                    .get(index.max(0) as usize)
                    .and_then(|row| row.field_id.clone()) else {
                    return;
                };
                if !pandia_neuf::settings_window::browse_folder_field(&field_id) {
                    return;
                }
                let (label, current) = {
                    let pr = prefs.borrow();
                    let Some(field) = pr.field(&field_id) else {
                        return;
                    };
                    if field.scope.is_out_of_scope() { return; }
                    (pandia_neuf::settings_window::field_label_lang(
                        field, app.get_lang_en()).to_string(),
                     field.as_text().unwrap_or("").to_string())
                };
                let mut dialog = rfd::FileDialog::new()
                    .set_title(if app.get_lang_en() {
                        format!("Browse… — {label}")
                    } else {
                        format!("Parcourir… — {label}")
                    });
                if let Some(start) =
                    pandia_neuf::settings_window::browse_start_dir(&current)
                {
                    dialog = dialog.set_directory(start);
                }
                let chosen = dialog.pick_folder();
                // Fenêtre fermée pendant le sélecteur :
                // le choix ne s'applique plus à rien.
                if !open_flag.get() { return; }
                let Some(text) = pandia_neuf::settings_window::browse_outcome(
                    &field_id, chosen) else {
                    return; // Annulation : rien, en silence.
                };
                *editing_field.borrow_mut() = field_id;
                text_from_settings.set(true);
                app.invoke_text_edit_accepted(text.into());
            });
        }
        {
            // Réglages > Général : Applications par défaut
            // Windows (default_apps.rs), choix jamais forcé,
            // résultat dit dans cette fenêtre via la notice
            // synchronisée au refresh.
            let weak = weak.clone();
            let open_flag = open_flag.clone();
            let refresh = refresh.clone();
            settings_window.on_open_default_apps(move || {
                if !open_flag.get() { return; }
                let Some(app) = weak.upgrade() else { return };
                let outcome =
                    pandia_neuf::default_apps::open_default_apps();
                app.set_notice(
                    pandia_neuf::default_apps::notice(
                        outcome, app.get_lang_en()).into());
                refresh();
            });
        }
        {
            let weak_window = weak_window.clone();
            let open_flag = open_flag.clone();
            settings_window.on_close_window(move || {
                open_flag.set(false);
                if let Some(window) = weak_window.upgrade() {
                    save_settings_window_geometry(&window);
                    let _ = window.hide();
                }
            });
        }
        {
            let weak = weak.clone();
            settings_window.on_text_edit_accepted(move |text| {
                if let Some(app) = weak.upgrade() {
                    app.invoke_text_edit_accepted(text);
                }
            });
        }
        {
            let weak = weak.clone();
            settings_window.on_text_edit_cancelled(move || {
                if let Some(app) = weak.upgrade() {
                    app.invoke_text_edit_cancelled();
                }
            });
        }
    }
    {
        // Actions OSD capture façon IINA : identité revérifiée
        // avant chaque geste, corbeille récupérable seulement,
        // aucune action sur un fichier remplacé entre-temps.
        let weak = app.as_weak();
        let screenshot_action_state = screenshot_state.clone();
        app.on_screenshot_action(move |action| {
            let Some(app) = weak.upgrade() else { return };
            let lang_en = app.get_lang_en();
            if action.as_str() == "dismiss" {
                clear_screenshot_actions(
                    &app, &screenshot_action_state);
                app.set_notice("".into());
                return;
            }
            let Some(actions) =
                screenshot_action_state.borrow().clone()
            else {
                return;
            };
            if !actions.lives_under(&app.get_notice()) {
                clear_screenshot_actions(
                    &app, &screenshot_action_state);
                return;
            }
            if let Err(message) = actions.verify() {
                clear_screenshot_actions(
                    &app, &screenshot_action_state);
                app.set_notice(message.into());
                return;
            }
            let result: Result<String, String> = match action.as_str() {
                "reveal" => open_in_explorer(&actions.path, true, lang_en)
                    .map(|_| if lang_en {
                        "Screenshot revealed in Explorer".into()
                    } else {
                        "Capture révélée dans l'Explorateur".into()
                    }),
                "edit" => pandia_neuf::screenshot::open_for_edit(
                    &actions.path)
                .map(|outcome| match (outcome, lang_en) {
                    (
                        pandia_neuf::screenshot::EditOutcome::Editor,
                        false,
                    ) => "Capture ouverte dans l'éditeur d'image".into(),
                    (
                        pandia_neuf::screenshot::EditOutcome::Editor,
                        true,
                    ) => "Screenshot opened in the image editor".into(),
                    (
                        pandia_neuf::screenshot::EditOutcome::DefaultApp,
                        false,
                    ) => "Capture ouverte dans l'application par défaut (aucun éditeur enregistré)".into(),
                    (
                        pandia_neuf::screenshot::EditOutcome::DefaultApp,
                        true,
                    ) => "Screenshot opened in the default app (no editor registered)".into(),
                }),
                "delete" => {
                    let path_text =
                        actions.path.to_string_lossy().to_string();
                    match pandia_neuf::trash::history_candidate(
                        &path_text)
                    {
                        Err(refusal) => {
                            Err(refusal.message_lang(lang_en).to_string())
                        }
                        Ok(_) => {
                            pandia_neuf::trash::move_to_trash_verified_lang(
                                &actions.path,
                                &actions.identity,
                                lang_en,
                            )
                            .map(|_| if lang_en {
                                "Screenshot moved to trash".into()
                            } else {
                                "Capture mise à la corbeille".into()
                            })
                            .map_err(|e| e.message().to_string())
                        }
                    }
                }
                _ => return,
            };
            clear_screenshot_actions(
                &app, &screenshot_action_state);
            app.set_notice(match result {
                Ok(message) => message.into(),
                Err(message) => message.into(),
            });
        });
    }
    {
        let weak = app.as_weak(); let refresh = refresh_panel.clone();
        let music_tool = music_mode.clone();
        let state_tool = state.clone();
        let always_on_top_tool = always_on_top.clone();
        let aspect_lock_tool = aspect_lock.clone();
        let player_tool = player.clone();
        app.on_tool_clicked(move |name| {
            let Some(app) = weak.upgrade() else { return };
            match name.as_str() {
                "playlist" => {
                    toggle_panel(&app, 1, 0);
                    // En musique, déplier/replier tout de suite
                    // au geste (hauteur préférée / carré, §8) ;
                    // la minuterie réconcilie les autres chemins.
                    let ctx = window_context(&app);
                    let transition = music_tool
                        .borrow_mut()
                        .sync_playlist(app.get_playlist_open(), &ctx);
                    if transition.action
                        != pandia_neuf::music_mode::WindowAction::None
                    {
                        apply_music_transition(
                            &app, &music_tool, transition,
                            always_on_top_tool.get(), &aspect_lock_tool);
                    }
                }
                "quick" => toggle_panel(&app, 2, 1),
                // Mini (music_mode.rs, pas un vrai PiP séparé :
                // un seul contexte libmpv) : depuis la musique,
                // suspension au même endroit et retour au carré
                // exact ; depuis un film, hauteur selon son
                // rapport lu au geste, retour exact taille et
                // position, premier plan rendu au réglage.
                "pip" => {
                    let ctx = window_context(&app);
                    let aspect = if state_tool.borrow().audio_only {
                        None
                    } else {
                        display_dims(&player_tool)
                            .map(|(w, h)| w as f32 / h as f32)
                    };
                    let transition = music_tool
                        .borrow_mut()
                        .toggle_mini_aspect(&ctx, aspect);
                    apply_music_transition(
                        &app, &music_tool, transition,
                        always_on_top_tool.get(), &aspect_lock_tool);
                }
                // Épingle de la barre de titre fine :
                // même bascule que Vidéo > Flotter.
                "pin" => {
                    let forced = {
                        let music = music_tool.borrow();
                        music.is_active() || music.is_mini()
                    };
                    toggle_user_always_on_top(
                        &app, &always_on_top_tool, forced);
                }
                // Retour fenêtre principale depuis la zone
                // basse musique (cahier §8) : même bascule
                // complète que le menu Vidéo > Mode musique,
                // retour exact taille/position ; inerte hors
                // musique, jamais une entrée surprise.
                "music-return" => {
                    if music_tool.borrow().is_active() {
                        let (has_media, audio) = {
                            let s = state_tool.borrow();
                            (s.has_media, s.audio_only)
                        };
                        let ctx = window_context(&app);
                        let transition = music_tool.borrow_mut()
                            .toggle_manual(has_media, audio, &ctx);
                        apply_music_transition(
                            &app, &music_tool, transition,
                            always_on_top_tool.get(),
                            &aspect_lock_tool);
                        app.set_audio_only(
                            audio || music_tool.borrow().is_active());
                    }
                }
                _ => {}
            }
            refresh();
        });
    }
    {
        // Boutons fenêtre de la ligne unique fusionnée
        // (window_chrome.rs) : décision pure selon
        // l'état réel, application ici seulement.
        // Agrandir en musique/mini = même refus dit
        // que le menu Fenêtre ; plein écran, restaurer
        // en sort et réduire en sort puis réduit ;
        // fermer suit le chemin de la croix native.
        let weak = app.as_weak();
        let music_control = music_mode.clone();
        app.on_window_control(move |name| {
            let Some(app) = weak.upgrade() else { return };
            let music_or_mini = {
                let music = music_control.borrow();
                music.is_active() || music.is_mini()
            };
            use pandia_neuf::window_chrome::ControlAction;
            match pandia_neuf::window_chrome::control_action(
                name.as_str(),
                app.window().is_fullscreen(),
                music_or_mini,
            ) {
                ControlAction::Minimize => {
                    app.window().set_minimized(true)
                }
                ControlAction::ToggleMaximize => {
                    let maximized = app.window().is_maximized();
                    app.window().set_maximized(!maximized);
                }
                ControlAction::ExitFullscreen => {
                    app.window().set_fullscreen(false)
                }
                ControlAction::ExitFullscreenAndMinimize => {
                    app.window().set_fullscreen(false);
                    app.window().set_minimized(true);
                }
                ControlAction::Close => request_window_close(&app),
                ControlAction::LockedNotice => {
                    app.set_notice(video_size_locked_notice(
                        app.get_lang_en()).into())
                }
                ControlAction::None => {}
            }
        });
    }
    {
        // Glisser de la ligne unique au seuil franchi :
        // boucle de déplacement native Windows via
        // winit (`WM_NCLBUTTONDOWN` HTCAPTION : snap au
        // bord, démaximisation au glisser), jamais un
        // déplacement maison. Plein écran déjà écarté
        // côté Slint, revérifié ici.
        let weak = app.as_weak();
        app.on_window_drag_start(move || {
            let Some(app) = weak.upgrade() else { return };
            if app.window().is_fullscreen() {
                return;
            }
            use slint::winit_030::WinitWindowAccessor;
            app.window().with_winit_window(|w| {
                let _ = w.drag_window();
            });
        });
    }
    {
        // Menu système natif au clic droit sur la zone
        // vide de la ligne unique, au point du clic :
        // winit le construit depuis WS_SYSMENU et
        // grise déplacer/taille/agrandir selon l'état.
        let weak = app.as_weak();
        app.on_window_system_menu(move |x, y| {
            let Some(app) = weak.upgrade() else { return };
            use slint::winit_030::{winit, WinitWindowAccessor};
            app.window().with_winit_window(|w| {
                w.show_window_menu(winit::dpi::LogicalPosition::new(
                    x as f64, y as f64));
            });
        });
    }
    {
        let weak = app.as_weak(); let refresh = refresh_panel.clone();
        let music_close = music_mode.clone();
        let always_on_top_close = always_on_top.clone();
        let aspect_lock_close = aspect_lock.clone();
        app.on_close_panel(move |panel| {
            if let Some(app) = weak.upgrade() {
                close_panel_slot(&app, panel);
                // Croix playlist en musique dépliée :
                // replier au carré immédiatement ; croix
                // réglages : la liste musique reste dépliée.
                let ctx = window_context(&app);
                let transition = music_close.borrow_mut()
                    .sync_playlist(app.get_playlist_open(), &ctx);
                if transition.action
                    != pandia_neuf::music_mode::WindowAction::None
                {
                    apply_music_transition(
                        &app, &music_close, transition,
                        always_on_top_close.get(), &aspect_lock_close);
                }
            }
            refresh();
        });
    }
    {
        // Glisser du bord libre de la sidebar façon IINA :
        // logique pure layout::sidebar_drag_width (bornes
        // 300-500, conversion k, plafond 90 % sans
        // écrasement, carré musique inerte). Affichage en
        // direct à moved, persistance à ended seulement,
        // restauration sans écriture si annulation ou
        // panneau fermé en plein glisser (Échap). Double-clic
        // = retour 360. Réglages et réglages rapides relus
        // par refresh après chaque geste terminé.
        let weak = app.as_weak(); let drag = sidebar_drag.clone();
        let prefs_start = prefs.clone();
        app.on_sidebar_drag_started(move |panel| {
            let Some(app) = weak.upgrade() else { return };
            if !dual_panels(&app).is_open(panel) {
                drag.set(None); return;
            }
            let id = pandia_neuf::layout::sidebar_width_pref_id(
                pandia_neuf::layout::sidebar_kind(panel));
            let start = pandia_neuf::layout::sidebar_width(
                pref_num(&prefs_start.borrow(), id, 360.0) as f32);
            drag.set(Some((panel, start)));
        });
        let weak = app.as_weak(); let drag = sidebar_drag.clone();
        app.on_sidebar_drag_moved(move |panel, delta| {
            let Some(app) = weak.upgrade() else { return };
            let Some((drag_panel, start)) = drag.get() else { return };
            if drag_panel != panel
                || !dual_panels(&app).is_open(panel) { return; }
            let window_w = window_logical_w(&app);
            set_sidebar_family_width(&app, panel,
                pandia_neuf::layout::sidebar_drag_width_dual(
                    start, delta, app.get_k(), window_w,
                    sidebar_family_left(&app, panel),
                    other_sidebar_display(&app, panel, window_w)));
        });
        let weak = app.as_weak(); let drag = sidebar_drag.clone();
        let prefs_end = prefs.clone(); let refresh = refresh_panel.clone();
        app.on_sidebar_drag_ended(move |panel, delta| {
            let Some(app) = weak.upgrade() else { return };
            let Some((drag_panel, start)) = drag.take() else { return };
            if drag_panel != panel { return; }
            if !dual_panels(&app).is_open(panel) {
                set_sidebar_family_width(&app, panel, start);
                return;
            }
            let window_w = window_logical_w(&app);
            let width = pandia_neuf::layout::sidebar_drag_width_dual(
                start, delta, app.get_k(), window_w,
                sidebar_family_left(&app, panel),
                other_sidebar_display(&app, panel, window_w));
            if width != start {
                persist_sidebar_width(&app, &prefs_end, panel, width);
                refresh();
            } else {
                set_sidebar_family_width(&app, panel, start);
            }
        });
        let weak = app.as_weak(); let drag = sidebar_drag.clone();
        app.on_sidebar_drag_cancelled(move |panel| {
            let Some(app) = weak.upgrade() else { return };
            if let Some((drag_panel, start)) = drag.take() {
                if drag_panel == panel {
                    set_sidebar_family_width(&app, panel, start);
                }
            }
        });
        let weak = app.as_weak(); let drag = sidebar_drag.clone();
        let prefs_reset = prefs.clone(); let refresh = refresh_panel.clone();
        app.on_sidebar_reset(move |panel| {
            let Some(app) = weak.upgrade() else { return };
            if !dual_panels(&app).is_open(panel) { return; }
            drag.set(None);
            let width = pandia_neuf::layout::sidebar_reset_width();
            let id = pandia_neuf::layout::sidebar_width_pref_id(
                pandia_neuf::layout::sidebar_kind(panel));
            let current = pref_num(&prefs_reset.borrow(),
                id, 360.0) as f32;
            if current != width {
                persist_sidebar_width(&app, &prefs_reset, panel, width);
                refresh();
            } else {
                set_sidebar_family_width(&app, panel, width);
            }
        });
    }
    {
        // Curseur accessible de largeur de sidebar :
        // mêmes bornes et même persistance que le glisser
        // souris, pas de 10 px côté Narrator.
        let weak = app.as_weak(); let prefs_width = prefs.clone();
        let refresh = refresh_panel.clone();
        app.on_sidebar_set_width(move |panel, width| {
            let Some(app) = weak.upgrade() else { return };
            if !dual_panels(&app).is_open(panel)
                || !width.is_finite() { return; }
            // Même plafond que le glisser : total des deux
            // sidebars ≤ 90 % de la fenêtre, aucune largeur
            // invisible persistée par le curseur accessible.
            let window_w = window_logical_w(&app);
            let other = other_sidebar_display(&app, panel, window_w);
            let cap = ((window_w * 0.9 - other)
                / app.get_k().clamp(1.0, 1.38)).floor();
            if cap < pandia_neuf::layout::SIDEBAR_MIN { return; }
            let width = pandia_neuf::layout::sidebar_width(width)
                .min(cap);
            let id = pandia_neuf::layout::sidebar_width_pref_id(
                pandia_neuf::layout::sidebar_kind(panel));
            let current = pref_num(&prefs_width.borrow(),
                id, 360.0) as f32;
            if current != width {
                persist_sidebar_width(&app, &prefs_width, panel, width);
                refresh();
            } else {
                set_sidebar_family_width(&app, panel, width);
            }
        });
    }
    {
        // Glisser du fond de la barre OSC flottante façon
        // IINA (cahier §2) : modèle pur
        // layout::osc_drag_position_snapped (aimantation
        // centre et bord bas par défaut 5 pt × k, repères
        // bleus pendant le glisser, barre entière dans la
        // zone vidéo et la
        // fenêtre). Aperçu en direct à moved sans écrire le
        // disque, persistance à ended seulement,
        // restauration sans persister à cancelled ou si le
        // mode change en plein glisser (dockée/musique).
        // Double-clic fond = retour centre 50 % / bas 90 %.
        let osc_floating = |app: &App| {
            !matches!(app.get_osc_position(), 1 | 2) && !app.get_music_mode()
        };
        let weak = app.as_weak(); let drag = osc_drag.clone();
        app.on_osc_drag_started(move || {
            let Some(app) = weak.upgrade() else { return };
            app.set_osc_snap_center(false);
            app.set_osc_snap_bottom(false);
            if !osc_floating(&app) { drag.set(None); return; }
            drag.set(Some(pandia_neuf::layout::osc_position_sanitized(
                app.get_osc_center_frac(), app.get_osc_bottom_frac())));
        });
        let weak = app.as_weak(); let drag = osc_drag.clone();
        app.on_osc_drag_moved(move |dx, dy| {
            let Some(app) = weak.upgrade() else { return };
            let Some(start) = drag.get() else { return };
            if !osc_floating(&app) { return; }
            let position = osc_dragged_position(&app, start, dx, dy);
            app.set_osc_center_frac(position.0);
            app.set_osc_bottom_frac(position.1);
            app.set_osc_snap_center(position.2);
            app.set_osc_snap_bottom(position.3);
        });
        let weak = app.as_weak(); let drag = osc_drag.clone();
        let prefs_end = prefs.clone(); let refresh = refresh_panel.clone();
        app.on_osc_drag_ended(move |dx, dy| {
            let Some(app) = weak.upgrade() else { return };
            let Some(start) = drag.take() else { return };
            app.set_osc_snap_center(false);
            app.set_osc_snap_bottom(false);
            if !osc_floating(&app) {
                app.set_osc_center_frac(start.0);
                app.set_osc_bottom_frac(start.1);
                return;
            }
            let position = osc_dragged_position(&app, start, dx, dy);
            persist_osc_position(&app, &prefs_end, (position.0, position.1));
            refresh();
        });
        let weak = app.as_weak(); let drag = osc_drag.clone();
        app.on_osc_drag_cancelled(move || {
            let Some(app) = weak.upgrade() else { return };
            app.set_osc_snap_center(false);
            app.set_osc_snap_bottom(false);
            if let Some(start) = drag.take() {
                app.set_osc_center_frac(start.0);
                app.set_osc_bottom_frac(start.1);
            }
        });
        let weak = app.as_weak(); let drag = osc_drag.clone();
        let prefs_reset = prefs.clone(); let refresh = refresh_panel.clone();
        app.on_osc_reset(move || {
            let Some(app) = weak.upgrade() else { return };
            if !osc_floating(&app) { return; }
            drag.set(None);
            app.set_osc_snap_center(false);
            app.set_osc_snap_bottom(false);
            persist_osc_position(&app, &prefs_reset, (
                pandia_neuf::layout::OSC_DEFAULT_CENTER_FRAC,
                pandia_neuf::layout::OSC_DEFAULT_BOTTOM_FRAC));
            refresh();
        });
        // Navigation Tab/Maj+Tab des boutons OSC :
        // modèle pur layout::osc_focus_step, l'interface
        // publie le masque des zones atteignables et
        // applique l'indice rendu (-1 = retour lecteur).
        app.on_osc_focus_step(move |current, shift, mask| {
            pandia_neuf::layout::osc_focus_step(current, shift, mask.max(0) as u32)
        });
    }
    {
        // Glisser du bord bas de la playlist musique
        // dépliée façon IINA (cahier §8) : logique pure
        // music_mode.rs (bornes 200–zone de travail, ancrage
        // bas, masquage auto sous 200 au relâchement,
        // préférence gardée). Aperçu en direct à moved sans
        // écrire le disque, persistance à ended seulement,
        // restauration sans persister si Échap/annulation.
        // Double-clic = retour 300, curseur accessible =
        // même hauteur absolue. Sélection et lecture de la
        // liste ne sont jamais touchées par le geste.
        let weak = app.as_weak();
        let music_drag = music_mode.clone();
        app.on_music_list_drag_started(move || {
            let Some(app) = weak.upgrade() else { return };
            let ctx = window_context(&app);
            music_drag.borrow_mut().begin_playlist_drag(&ctx);
        });
        let weak = app.as_weak();
        let music_drag = music_mode.clone();
        let prefs_drag = prefs.clone();
        let always_on_top_drag = always_on_top.clone();
        let aspect_lock_drag = aspect_lock.clone();
        app.on_music_list_drag_moved(move |delta| {
            let Some(app) = weak.upgrade() else { return };
            let ctx = window_context(&app);
            let result = music_drag.borrow_mut().drag_playlist_to(delta, &ctx);
            apply_music_list_result(
                &app, &music_drag, &prefs_drag, result,
                always_on_top_drag.get(), &aspect_lock_drag);
        });
        let weak = app.as_weak();
        let music_drag = music_mode.clone();
        let prefs_drag = prefs.clone();
        let always_on_top_drag = always_on_top.clone();
        let aspect_lock_drag = aspect_lock.clone();
        let refresh = refresh_panel.clone();
        app.on_music_list_drag_ended(move |delta| {
            let Some(app) = weak.upgrade() else { return };
            let ctx = window_context(&app);
            let result = music_drag.borrow_mut().end_playlist_drag(delta, &ctx);
            let changed = result.persist.is_some() || result.close_panel;
            apply_music_list_result(
                &app, &music_drag, &prefs_drag, result,
                always_on_top_drag.get(), &aspect_lock_drag);
            if changed { refresh(); }
        });
        let weak = app.as_weak();
        let music_drag = music_mode.clone();
        let always_on_top_drag = always_on_top.clone();
        let aspect_lock_drag = aspect_lock.clone();
        app.on_music_list_drag_cancelled(move || {
            let Some(app) = weak.upgrade() else { return };
            app.set_music_list_would_hide(false);
            let ctx = window_context(&app);
            let transition = music_drag.borrow_mut().cancel_playlist_drag(&ctx);
            if transition.action != pandia_neuf::music_mode::WindowAction::None {
                apply_music_transition(
                    &app, &music_drag, transition,
                    always_on_top_drag.get(), &aspect_lock_drag);
            }
        });
        let weak = app.as_weak();
        let music_drag = music_mode.clone();
        let prefs_drag = prefs.clone();
        let always_on_top_drag = always_on_top.clone();
        let aspect_lock_drag = aspect_lock.clone();
        let refresh = refresh_panel.clone();
        app.on_music_list_reset(move || {
            let Some(app) = weak.upgrade() else { return };
            if !app.get_playlist_open() { return; }
            let ctx = window_context(&app);
            let result = music_drag.borrow_mut().reset_playlist_height(&ctx);
            apply_music_list_result(
                &app, &music_drag, &prefs_drag, result,
                always_on_top_drag.get(), &aspect_lock_drag);
            refresh();
        });
        let weak = app.as_weak();
        let music_drag = music_mode.clone();
        let prefs_drag = prefs.clone();
        let always_on_top_drag = always_on_top.clone();
        let aspect_lock_drag = aspect_lock.clone();
        let refresh = refresh_panel.clone();
        app.on_music_list_set_height(move |height| {
            let Some(app) = weak.upgrade() else { return };
            if !app.get_playlist_open() || !height.is_finite() { return; }
            let ctx = window_context(&app);
            let result = music_drag.borrow_mut().set_playlist_height(height, &ctx);
            apply_music_list_result(
                &app, &music_drag, &prefs_drag, result,
                always_on_top_drag.get(), &aspect_lock_drag);
            refresh();
        });
    }
    {
        let weak = app.as_weak(); let refresh = refresh_panel.clone();
        app.on_panel_tab_clicked(move |panel, i| {
            if let Some(app) = weak.upgrade() {
                match panel {
                    1 => app.set_playlist_tab(i),
                    2 => app.set_settings_tab(i),
                    _ => {}
                }
            }
            refresh();
        });
    }
    {
        // Actions sidebar playlist façon IINA : monter,
        // descendre, déplacer au glisser (MoveTo), retirer,
        // mélanger/restaurer, vider sauf en cours. Le
        // modèle est modifié sur copie, libmpv est
        // synchronisée puis relue, et la copie n'est
        // validée que si l'ordre réel confirme la cible
        // (playlist_ops) : jamais de liste affichée qui
        // mente sur ce que le lecteur jouera ensuite. Un
        // seul gestionnaire pour les deux callbacks
        // (playlist-action et playlist-move-to) : le
        // glisser réutilise exactement la même
        // synchronisation, pas une seconde implémentation.
        use pandia_neuf::playlist_ops::PlaylistAction;
        let weak = app.as_weak(); let refresh = refresh_panel.clone();
        let playlist_outer = playlist.clone();
        let playlist = playlist.clone(); let player = player.clone();
        let state = state.clone(); let current_path = current_path.clone();
        let music_playlist = music_mode.clone();
        let always_on_top_playlist = always_on_top.clone();
        let aspect_lock_playlist = aspect_lock.clone();
        let handle_playlist_action: Rc<dyn Fn(PlaylistAction)> =
            Rc::new(move |action| {
            let Some(app) = weak.upgrade() else { return };
            // Callback périmé après changement d'onglet :
            // aucune action playlist hors de sa sidebar.
            if !app.get_playlist_open() || app.get_playlist_tab() != 0 {
                return;
            }
            let before_model = playlist.borrow().clone();
            let before = playlist_paths(&before_model);
            let current = before_model.current_index();
            let has_media = app.get_has_media();
            let paused = state.borrow().paused;
            let mut after_model = before_model.clone();
            let mut notice: Option<String> = None;
            let mut go_empty = false;
            // Plus rien de lisible après retrait du
            // courant : état vide, mais sidebar conservée
            // ouverte sur les entrées grisées restantes.
            let mut go_empty_keep_panel = false;
            let sync = match action {
                PlaylistAction::MoveUp(i) => {
                    if i == 0 || i >= after_model.len() {
                        return;
                    }
                    after_model.move_item(i, i - 1);
                    sync_playlist_reorder(
                        &player, &before, &playlist_paths(&after_model),
                        ExpectedCurrent::for_state(has_media, current),
                        ExpectedCurrent::for_state(
                            has_media, after_model.current_index()))
                }
                PlaylistAction::MoveDown(i) => {
                    if i + 1 >= after_model.len() {
                        return;
                    }
                    after_model.move_item(i, i + 1);
                    sync_playlist_reorder(
                        &player, &before, &playlist_paths(&after_model),
                        ExpectedCurrent::for_state(has_media, current),
                        ExpectedCurrent::for_state(
                            has_media, after_model.current_index()))
                }
                PlaylistAction::PlayNext(i) => {
                    // Ligne saisie dans une sélection de
                    // plusieurs : tout le bloc lisible
                    // passe juste après le courant (ordre
                    // relatif gardé, courant/absentes
                    // exclus), même synchronisation relue.
                    if after_model.is_selected(i)
                        && after_model.selected_count() > 1
                    {
                        let Some(n) =
                            after_model.play_next_selected()
                        else {
                            app.set_notice(if app.get_lang_en() {
                                "Already next, missing, or nothing playing".into()
                            } else {
                                "Déjà ensuite, introuvables, ou rien en cours de lecture".into()
                            });
                            return;
                        };
                        let loop_file = after_model.loop_mode()
                            == pandia_neuf::panels::LoopMode::File;
                        notice = Some(match (n, app.get_lang_en(), loop_file) {
                            (1, false, false) =>
                                "1 élément jouera ensuite".into(),
                            (1, true, false) =>
                                "1 item will play next".into(),
                            (1, false, true) =>
                                "1 élément jouera ensuite, après la boucle du fichier en cours".into(),
                            (1, true, true) =>
                                "1 item will play next, after the current file loop".into(),
                            (_, false, false) => format!(
                                "{n} éléments joueront ensuite"),
                            (_, true, false) => format!(
                                "{n} items will play next"),
                            (_, false, true) => format!(
                                "{n} éléments joueront ensuite, après la boucle du fichier en cours"),
                            (_, true, true) => format!(
                                "{n} items will play next, after the current file loop"),
                        });
                        sync_playlist_reorder(
                            &player, &before, &playlist_paths(&after_model),
                            ExpectedCurrent::for_state(has_media, current),
                            ExpectedCurrent::for_state(
                                has_media, after_model.current_index()))
                    } else {
                    // « Jouer ensuite » façon IINA : juste
                    // après le courant, lecture jamais
                    // interrompue, même synchronisation
                    // libmpv relue que monter/descendre.
                    // Sans effet (en cours, déjà le suivant,
                    // absent, rien en cours) : refus dit.
                    let title = after_model.items().get(i)
                        .map(|item| item.title.clone());
                    if !after_model.play_next(i) {
                        app.set_notice(if app.get_lang_en() {
                            "Already playing, already next, missing, or nothing playing".into()
                        } else {
                            "Déjà en cours, déjà le suivant, introuvable, ou rien en cours de lecture".into()
                        });
                        return;
                    }
                    // Boucle fichier active : libmpv répète
                    // le courant, la promesse « ensuite »
                    // vaut après la boucle, dite honnêtement.
                    let loop_file = after_model.loop_mode()
                        == pandia_neuf::panels::LoopMode::File;
                    notice = Some(match (title, app.get_lang_en(), loop_file) {
                        (Some(title), false, false) => {
                            format!("« {title} » jouera ensuite")
                        }
                        (Some(title), true, false) => {
                            format!("“{title}” will play next")
                        }
                        (Some(title), false, true) => format!(
                            "« {title} » jouera ensuite, après la boucle du fichier en cours"),
                        (Some(title), true, true) => format!(
                            "“{title}” will play next, after the current file loop"),
                        (None, false, _) => "Jouera ensuite".into(),
                        (None, true, _) => "Will play next".into(),
                    });
                    sync_playlist_reorder(
                        &player, &before, &playlist_paths(&after_model),
                        ExpectedCurrent::for_state(has_media, current),
                        ExpectedCurrent::for_state(
                            has_media, after_model.current_index()))
                    }
                }
                PlaylistAction::MoveTo { from, to } => {
                    // Glisser déposé : identité ou indices
                    // hors liste (liste changée pendant le
                    // geste) = rien, ni modèle ni libmpv.
                    if pandia_neuf::playlist_ops::move_to_target(
                        from, to, after_model.len()).is_none() {
                        return;
                    }
                    // Glisser multi-lignes façon IINA :
                    // saisir une ligne d'une sélection de
                    // plusieurs déplace tout le bloc (ordre
                    // relatif gardé, absentes comprises) ;
                    // saisir hors sélection déplace la
                    // seule ligne, sélection intacte.
                    // Dépôt sans changement d'ordre : rien,
                    // ni modèle ni libmpv.
                    if after_model.is_selected(from)
                        && after_model.selected_count() > 1
                    {
                        if !after_model.move_selected_to(from, to) {
                            return;
                        }
                        // Annonce du résultat (notice = live
                        // region) : combien ont bougé, dite
                        // seulement si libmpv confirme.
                        notice = Some(if app.get_lang_en() {
                            format!("{} items moved",
                                after_model.selected_count())
                        } else {
                            format!("{} éléments déplacés",
                                after_model.selected_count())
                        });
                    } else {
                        after_model.move_item(from, to);
                    }
                    sync_playlist_reorder(
                        &player, &before, &playlist_paths(&after_model),
                        ExpectedCurrent::for_state(has_media, current),
                        ExpectedCurrent::for_state(
                            has_media, after_model.current_index()))
                }
                PlaylistAction::MoveSelectedUp
                | PlaylistAction::MoveSelectedDown => {
                    // Pas clavier/menu du bloc sélectionné
                    // (Alt+flèches, Monter/Descendre les N) :
                    // même modèle et même synchronisation
                    // relue que le glisser multi-lignes.
                    let up = matches!(
                        action, PlaylistAction::MoveSelectedUp);
                    let n = after_model.selected_count();
                    if n == 0 {
                        app.set_notice(if app.get_lang_en() {
                            "Select items first (Ctrl+click)".into()
                        } else {
                            "Sélectionnez d’abord des éléments (Ctrl+clic)".into()
                        });
                        return;
                    }
                    if !after_model.move_selection(up) {
                        app.set_notice(match (up, app.get_lang_en()) {
                            (true, false) => {
                                "Aucun élément sélectionné ne peut monter".into()
                            }
                            (false, false) => {
                                "Aucun élément sélectionné ne peut descendre".into()
                            }
                            (true, true) => {
                                "No selected item can move up".into()
                            }
                            (false, true) => {
                                "No selected item can move down".into()
                            }
                        });
                        return;
                    }
                    notice = Some(if n == 1 {
                        if app.get_lang_en() {
                            "1 item moved".into()
                        } else {
                            "1 élément déplacé".into()
                        }
                    } else if app.get_lang_en() {
                        format!("{n} items moved")
                    } else {
                        format!("{n} éléments déplacés")
                    });
                    sync_playlist_reorder(
                        &player, &before, &playlist_paths(&after_model),
                        ExpectedCurrent::for_state(has_media, current),
                        ExpectedCurrent::for_state(
                            has_media, after_model.current_index()))
                }
                PlaylistAction::ToggleShuffle => {
                    if after_model.is_shuffled() {
                        after_model.unshuffle();
                        notice = Some(video_notice(
                            "Ordre d'origine restauré",
                            "Original order restored",
                            app.get_lang_en()).into());
                    } else {
                        if after_model.len() <= 2 {
                            app.set_notice(video_notice(
                                "Il faut au moins 3 éléments pour mélanger",
                                "At least 3 items are needed to shuffle",
                                app.get_lang_en()).into());
                            return;
                        }
                        let seed = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_nanos() as u64)
                            .unwrap_or(0)
                            ^ (std::process::id() as u64) << 32
                            ^ after_model.len() as u64;
                        after_model.shuffle(seed);
                        notice = Some(video_notice(
                            "Playlist mélangée — l'élément en cours reste à sa place",
                            "Playlist shuffled — the current item stays in place",
                            app.get_lang_en()).into());
                    }
                    sync_playlist_reorder(
                        &player, &before, &playlist_paths(&after_model),
                        ExpectedCurrent::for_state(has_media, current),
                        ExpectedCurrent::for_state(
                            has_media, after_model.current_index()))
                }
                PlaylistAction::Remove(i) => {
                    let Some(item) = after_model.items().get(i).cloned() else {
                        return;
                    };
                    after_model.remove(i);
                    if after_model.is_empty() {
                        after_model.clear_current();
                        go_empty = has_media;
                    }
                    // Retrait du courant en lecture : prochain
                    // lisible en sautant les absents grisés
                    // (existence revérifiée), sinon précédent
                    // lisible, sinon état vide sidebar ouverte.
                    // Jamais libmpv envoyé sur un absent.
                    let mut play_after = None;
                    if has_media && current == Some(i)
                        && !after_model.is_empty()
                    {
                        let order: Vec<usize> =
                            (i..after_model.len())
                                .chain((0..i.min(after_model.len()))
                                    .rev())
                                .collect();
                        for index in order {
                            let path = after_model.items()[index]
                                .path.to_string_lossy().into_owned();
                            let missing =
                                pandia_neuf::launch::is_unplayable_local(
                                    &path,
                                    |p| std::path::Path::new(p)
                                        .is_file());
                            after_model.set_missing(index, missing);
                            if !missing {
                                play_after = Some(index);
                                break;
                            }
                        }
                        match play_after {
                            Some(index) => {
                                after_model.set_current(index);
                            }
                            None => {
                                after_model.clear_current();
                                go_empty_keep_panel = true;
                            }
                        }
                    } else if !has_media
                        && after_model.current_item()
                            .is_some_and(|it| it.missing)
                    {
                        // Hors lecture, le courant ne doit pas
                        // désigner une entrée grisée.
                        after_model.clear_current();
                    }
                    notice = Some(if go_empty_keep_panel {
                        if app.get_lang_en() {
                            format!(
                                "Removed from the list: {} (file kept) · no playable item left, greyed entries kept",
                                item.title)
                        } else {
                            format!(
                                "Retiré de la liste : {} (fichier \
                                 conservé) · aucun élément lisible \
                                 restant, entrées grisées conservées",
                                item.title)
                        }
                    } else if app.get_lang_en() {
                        format!(
                            "Removed from the list: {} (file kept)",
                            item.title)
                    } else {
                        format!(
                            "Retiré de la liste : {} (fichier conservé)",
                            item.title)
                    });
                    sync_playlist_removal(
                        &player, &before, &playlist_entries(&after_model),
                        i, current, has_media, paused, play_after)
                }
                PlaylistAction::RemoveSelected => {
                    // Retrait de la sélection multiple
                    // (bouton Retirer, Suppr) : mêmes règles
                    // que le retrait unitaire, en lot. Les
                    // fichiers restent sur le disque.
                    let remove_indices = before_model.selected_indices();
                    if remove_indices.is_empty() {
                        return;
                    }
                    let current_removed = current
                        .is_some_and(|cur| remove_indices.contains(&cur));
                    // Point d'insertion laissé par le retrait
                    // du courant : nombre de restants avant
                    // lui, là où le suivant prend sa place.
                    let insertion = current.map(|cur| {
                        cur - remove_indices
                            .iter()
                            .filter(|i| **i < cur)
                            .count()
                    }).unwrap_or(0);
                    let removed = after_model.remove_selected();
                    debug_assert_eq!(removed.len(), remove_indices.len());
                    if after_model.is_empty() {
                        after_model.clear_current();
                        go_empty = has_media;
                    }
                    let mut play_after = None;
                    if has_media && current_removed
                        && !after_model.is_empty()
                    {
                        // Prochain lisible depuis le point
                        // d'insertion, absents grisés sautés
                        // (existence revérifiée), sinon
                        // précédent lisible, sinon état vide
                        // sidebar ouverte. Jamais libmpv
                        // envoyé sur un absent ni un retiré.
                        for index in pandia_neuf::playlist_ops::removal_play_order(
                            after_model.len(), insertion)
                        {
                            let path = after_model.items()[index]
                                .path.to_string_lossy().into_owned();
                            let missing =
                                pandia_neuf::launch::is_unplayable_local(
                                    &path,
                                    |p| std::path::Path::new(p)
                                        .is_file());
                            after_model.set_missing(index, missing);
                            if !missing {
                                play_after = Some(index);
                                break;
                            }
                        }
                        match play_after {
                            Some(index) => {
                                after_model.set_current(index);
                            }
                            None => {
                                after_model.clear_current();
                                go_empty_keep_panel = true;
                            }
                        }
                    } else if !has_media
                        && after_model.current_item()
                            .is_some_and(|it| it.missing)
                    {
                        after_model.clear_current();
                    }
                    let n = removed.len();
                    notice = Some(if go_empty_keep_panel {
                        if app.get_lang_en() {
                            format!(
                                "{n} item(s) removed from the list (files kept) · no playable item left, greyed entries kept")
                        } else {
                            format!(
                                "{n} élément(s) retiré(s) de la liste \
                                 (fichiers conservés) · aucun élément \
                                 lisible restant, entrées grisées conservées")
                        }
                    } else if n == 1 {
                        if app.get_lang_en() {
                            format!(
                                "Removed from the list: {} (file kept)",
                                removed[0].title)
                        } else {
                            format!(
                                "Retiré de la liste : {} (fichier conservé)",
                                removed[0].title)
                        }
                    } else if app.get_lang_en() {
                        format!(
                            "{n} items removed from the list (files kept)")
                    } else {
                        format!(
                            "{n} éléments retirés de la liste \
                             (fichiers conservés)")
                    });
                    sync_playlist_removal_multi(
                        &player, &before, &playlist_paths(&after_model),
                        &remove_indices, current, has_media, paused,
                        play_after)
                }
                PlaylistAction::ClearExceptCurrent => {
                    if before_model.current_item().is_none() {
                        app.set_notice(video_notice(
                            "Aucun élément en cours à conserver",
                            "No current item to keep",
                            app.get_lang_en()).into());
                        return;
                    }
                    if !after_model.retain_only_current() {
                        return;
                    }
                    notice = Some(video_notice(
                        "Liste vidée, élément en cours conservé",
                        "List cleared, current item kept",
                        app.get_lang_en()).into());
                    sync_playlist_clear(
                        &player, &before, &playlist_paths(&after_model),
                        current.unwrap_or(0),
                        ExpectedCurrent::for_state(has_media, current))
                }
                PlaylistAction::SortByName | PlaylistAction::SortByPath => {
                    // Barre du bas playlist façon IINA : tri
                    // naturel, courant suivi par position,
                    // même synchronisation libmpv relue que
                    // monter/descendre/glisser. Déjà triée =
                    // notice honnête, aucun ordre touché.
                    if after_model.len() < 2 {
                        app.set_notice(video_notice(
                            "Il faut au moins 2 éléments pour trier",
                            "At least 2 items are needed to sort",
                            app.get_lang_en()).into());
                        return;
                    }
                    let by_name = matches!(action, PlaylistAction::SortByName);
                    let changed = if by_name {
                        after_model.sort_by_name()
                    } else {
                        after_model.sort_by_path()
                    };
                    if !changed {
                        // Ordre inchangé mais indicateur de
                        // tri posé par le modèle : le valider
                        // et rafraîchir, sinon le bouton actif
                        // ne s'allumerait jamais sur une liste
                        // déjà triée.
                        *playlist.borrow_mut() = after_model;
                        app.set_notice(match (by_name, app.get_lang_en()) {
                            (true, false) =>
                                "Playlist déjà triée par nom".into(),
                            (true, true) =>
                                "Playlist already sorted by name".into(),
                            (false, true) =>
                                "Playlist already sorted by path".into(),
                            (false, false) =>
                                "Playlist déjà triée par chemin".into(),
                        });
                        refresh();
                        return;
                    }
                    let base = match (by_name, app.get_lang_en()) {
                        (true, false) =>
                            "Playlist triée par nom — lecture en cours inchangée",
                        (true, true) =>
                            "Playlist sorted by name — current playback unchanged",
                        (false, true) =>
                            "Playlist sorted by path — current playback unchanged",
                        (false, false) =>
                            "Playlist triée par chemin — lecture en cours inchangée",
                    };
                    notice = Some(if before_model.is_shuffled() {
                        if app.get_lang_en() {
                            format!("{base} · shuffled order replaced")
                        } else {
                            format!("{base} · ordre mélangé remplacé")
                        }
                    } else {
                        base.into()
                    });
                    sync_playlist_reorder(
                        &player, &before, &playlist_paths(&after_model),
                        ExpectedCurrent::for_state(has_media, current),
                        ExpectedCurrent::for_state(
                            has_media, after_model.current_index()))
                }
                PlaylistAction::CycleLoop => {
                    // Boucle exclusive façon IINA, mode relu
                    // dans libmpv avant de tourner (un menu a
                    // pu le changer), posé puis revérifié ;
                    // refus = modèle jeté, ancien mode gardé.
                    if let Some(real) = read_loop_mode(&player) {
                        after_model.set_loop_mode(real);
                    }
                    let mode = after_model.cycle_loop_mode();
                    notice = Some(match (mode, app.get_lang_en()) {
                        (pandia_neuf::panels::LoopMode::Off, false) => {
                            "Boucle désactivée".into()
                        }
                        (pandia_neuf::panels::LoopMode::Off, true) => {
                            "Loop off".into()
                        }
                        (pandia_neuf::panels::LoopMode::File, false) => {
                            "Boucler le fichier en cours".into()
                        }
                        (pandia_neuf::panels::LoopMode::File, true) => {
                            "Loop current file".into()
                        }
                        (pandia_neuf::panels::LoopMode::Playlist, false) => {
                            "Boucler la playlist".into()
                        }
                        (pandia_neuf::panels::LoopMode::Playlist, true) => {
                            "Loop playlist".into()
                        }
                    });
                    match apply_loop_mode(&player, mode) {
                        Ok(()) => PlaylistSync::Applied,
                        Err(message) => PlaylistSync::Refused(message),
                    }
                }
            };
            match sync {
                PlaylistSync::Applied => {
                    let new_current = after_model
                        .current_item()
                        .map(|it| it.path.to_string_lossy().into_owned());
                    let new_title = after_model
                        .current_item()
                        .map(|it| it.title.clone());
                    // Retrait de l'élément en cours : le
                    // film change tout de suite, l'ancien
                    // temps ne doit pas être sauvegardé sur
                    // le nouveau fichier avant ses
                    // événements libmpv.
                    let film_changed = (matches!(action, PlaylistAction::Remove(i)
                        if has_media && current == Some(i))
                        || (matches!(action, PlaylistAction::RemoveSelected)
                            && has_media
                            && current.is_some_and(|cur| {
                                before_model.selected_indices()
                                    .contains(&cur)
                            })))
                        && !go_empty && !go_empty_keep_panel;
                    *playlist.borrow_mut() = after_model;
                    if film_changed {
                        let mut st = state.borrow_mut();
                        st.position_s = 0.0;
                        st.duration_s = 0.0;
                        if let Some(title) = new_title {
                            st.title = title;
                        }
                    }
                    if go_empty || go_empty_keep_panel {
                        state.borrow_mut().close_media();
                        current_path.borrow_mut().clear();
                        app.set_has_media(false);
                        app.set_audio_only(false);
                                if go_empty {
                            close_all_panels(&app);
                        }
                        let transition = music_playlist.borrow_mut().on_close();
                        apply_music_transition(
                            &app, &music_playlist, transition,
                            always_on_top_playlist.get(), &aspect_lock_playlist);
                    } else if has_media {
                        if let Some(path) = new_current {
                            *current_path.borrow_mut() = path;
                        }
                    }
                    if let Some(notice) = notice {
                        app.set_notice(notice.into());
                    }
                }
                PlaylistSync::Refused(message) => {
                    app.set_notice(playlist_reason_lang(
                        &message, app.get_lang_en()).into());
                }
                PlaylistSync::Diverged(actual, actual_current, message) => {
                    let mut pl = playlist.borrow_mut();
                    if resync_playlist_model(&mut pl, &actual, actual_current) {
                        let item = pl.current_item().cloned();
                        drop(pl);
                        // État lecteur resynchronisé sur le
                        // courant réel : chemin, titre, ou
                        // retour sans média si libmpv n'a plus
                        // de courant pendant la lecture.
                        match item {
                            Some(item) if has_media => {
                                *current_path.borrow_mut() =
                                    item.path.to_string_lossy().into_owned();
                                let mut st = state.borrow_mut();
                                if st.title != item.title {
                                    st.title = item.title;
                                    st.position_s = 0.0;
                                    st.duration_s = 0.0;
                                }
                            }
                            None if has_media => {
                                state.borrow_mut().close_media();
                                current_path.borrow_mut().clear();
                                app.set_has_media(false);
                                app.set_audio_only(false);
                                                close_all_panels(&app);
                                let transition = music_playlist.borrow_mut().on_close();
                                apply_music_transition(
                                    &app, &music_playlist, transition,
                                    always_on_top_playlist.get(), &aspect_lock_playlist);
                            }
                            _ => {}
                        }
                        app.set_notice(playlist_reason_lang(
                            &message, app.get_lang_en()).into());
                    } else {
                        drop(pl);
                        app.set_notice(video_notice(
                            "La liste du lecteur contient un élément inconnu : rouvre les fichiers pour repartir proprement.",
                            "The player list contains an unknown item: reopen the files to start cleanly.",
                            app.get_lang_en()).into());
                    }
                }
            }
            refresh();
            });
        {
            let handle = handle_playlist_action.clone();
            let playlist_row_map_action = playlist_row_map.clone();
            let weak_add = app.as_weak();
            let playlist_add = playlist_outer.clone();
            let queue_add = queue_items.clone();
            let open_add = open_launch_items.clone();
            let refresh_add = refresh_panel.clone();
            let prefs_favorites = prefs.clone();
            let favorites_only_state =
                playlist_favorites_only.clone();
            app.on_playlist_action(move |action, index| {
                // Recherche active : les actions globales
                // (tri, mélange, vider, retirer la
                // sélection) agiraient sur des entrées
                // cachées par le filtre, effet surprise
                // refusé et dit ; boucle, ajout et actions
                // de ligne visible restent permis.
                if matches!(action.as_str(),
                    "sort-name" | "sort-path" | "shuffle"
                    | "clear" | "remove-selected"
                    | "move-selected-up"
                    | "move-selected-down")
                {
                    if let Some(app) = weak_add.upgrade() {
                        if !app.get_playlist_query().is_empty()
                            || favorites_only_state.get()
                        {
                            app.set_notice(video_notice(
                                "Efface la recherche et le filtre favoris pour trier, mélanger, vider ou retirer la sélection : ces actions visent toute la liste, entrées cachées comprises.",
                                "Clear the search and the favorites filter to sort, shuffle, clear or remove the selection: those actions affect the whole list, hidden items included.",
                                app.get_lang_en()).into());
                            return;
                        }
                    }
                }
                // Favoris playlist : étoile par ligne
                // (empreinte persistée, adresse jamais
                // écrite) et filtre favoris seulement.
                // Hors onglet Playlist, callback périmé
                // ignoré ; plafond dit, jamais d'éviction.
                if action.as_str() == "favorites-only"
                    && index == 0
                {
                    let Some(app) = weak_add.upgrade()
                    else { return };
                    if !app.get_playlist_open()
                        || app.get_playlist_tab() != 0
                    {
                        return;
                    }
                    favorites_only_state.set(
                        !favorites_only_state.get());
                    refresh_add();
                    return;
                }
                if action.as_str() == "favorite" {
                    let Some(app) = weak_add.upgrade()
                    else { return };
                    if !app.get_playlist_open()
                        || app.get_playlist_tab() != 0
                    {
                        return;
                    }
                    let Ok(display) = usize::try_from(index)
                    else { return };
                    let Some(real) =
                        pandia_neuf::panels::playlist_entry_at_display(
                            &playlist_row_map_action.borrow(),
                            display)
                    else { return };
                    let result = {
                        let pl = playlist_add.borrow();
                        pl.items().get(real).map(|item| {
                            pandia_neuf::panels::toggle_playlist_favorite(
                                &mut prefs_favorites.borrow_mut()
                                    .playlist_favorites,
                                item)
                        })
                    };
                    match result {
                        Some(Some(_)) => {
                            save_prefs(&prefs_favorites);
                        }
                        Some(None) => {
                            app.set_notice(video_notice(
                                "Favoris pleins : retire un favori avant d'en ajouter un autre.",
                                "Favorites are full: remove a favorite before adding another.",
                                app.get_lang_en()).into());
                        }
                        None => return,
                    }
                    refresh_add();
                    return;
                }
                // Ajouter (barre du bas façon IINA) : dialogue
                // fichiers, listes .m3u/.pls dépliées comme à
                // l'ouverture. Liste non vide = file d'attente
                // sans voler la lecture ; liste vide = le
                // premier joue. Doublons déjà en liste : dits,
                // jamais un silence.
                if action.as_str() == "add" && index == 0 {
                    let Some(app) = weak_add.upgrade() else { return };
                    if !app.get_playlist_open() || app.get_playlist_tab() != 0 {
                        return;
                    }
                    let mut extensions: Vec<&str> =
                        pandia_neuf::launch::MEDIA_EXTENSIONS.to_vec();
                    extensions.extend(pandia_neuf::launch::PLAYLIST_EXTENSIONS);
                    let Some(paths) = rfd::FileDialog::new()
                        .add_filter(if app.get_lang_en() { "Media" } else { "Médias" }, &extensions)
                        .pick_files()
                    else {
                        return;
                    };
                    let (expanded, _ignored) =
                        pandia_neuf::launch::expand_playlist_items(
                            paths.iter().map(|p| {
                                pandia_neuf::launch::LaunchItem::new(
                                    p.to_string_lossy().into_owned())
                            }).collect(),
                            |item| std::path::Path::new(item).is_file(),
                        );
                    let items = pandia_neuf::launch::launch_items(expanded);
                    if items.is_empty() {
                        app.set_notice(video_notice(
                            "Aucun média lisible dans la sélection : rien ajouté.",
                            "No playable media in the selection: nothing added.",
                            app.get_lang_en()).into());
                        return;
                    }
                    if playlist_add.borrow().is_empty() {
                        open_add(items);
                    } else {
                        let before_len = playlist_add.borrow().len();
                        queue_add(items);
                        if playlist_add.borrow().len() == before_len {
                            app.set_notice(video_notice(
                                "Déjà dans la playlist : rien ajouté.",
                                "Already in the playlist: nothing added.",
                                app.get_lang_en()).into());
                        }
                    }
                    refresh_add();
                    return;
                }
                // Lignes affichées → indices réels :
                // monter/descendre/retirer visent l'entrée
                // réelle sous l'en-tête de groupe, jamais
                // le voisin. En-tête ou ligne périmée :
                // rien. Actions sans indice inchangées.
                let index = match action.as_str() {
                    "up" | "down" | "remove" | "play-next" => {
                        let Ok(display) = usize::try_from(index)
                        else { return };
                        match pandia_neuf::panels::playlist_entry_at_display(
                            &playlist_row_map_action.borrow(), display)
                        {
                            Some(real) => real as i32,
                            None => return,
                        }
                    }
                    _ => index,
                };
                if let Some(action) =
                    PlaylistAction::parse(action.as_str(), index) {
                    handle(action);
                }
            });
        }
        {
            let playlist_row_map_drag = playlist_row_map.clone();
            app.on_playlist_move_to(move |from, to| {
                // Glisser en coordonnées affichées →
                // indices réels (en-têtes compris :
                // déposer sur un en-tête vise le début
                // de son tronçon, panels::playlist_drag_real).
                let (Ok(from), Ok(to)) =
                    (usize::try_from(from), usize::try_from(to))
                else { return };
                let Some((from, to)) =
                    pandia_neuf::panels::playlist_drag_real(
                        &playlist_row_map_drag.borrow(), from, to)
                else { return };
                if let Some(action) = PlaylistAction::parse_move_to(
                    from as i32, to as i32) {
                    handle_playlist_action(action);
                }
            });
        }
        {
            // Ctrl+clic / Maj+clic façon IINA : sélection
            // seule, jamais de lecture, jamais libmpv. La
            // logique (bascule, plage depuis l'ancre) vit
            // dans le modèle pur ; ici on gate le panneau
            // et on rafraîchit l'affichage.
            let weak = app.as_weak();
            let playlist = playlist_outer.clone();
            let refresh = refresh_panel.clone();
            let playlist_row_map_select = playlist_row_map.clone();
            app.on_playlist_select_click(move |index, ctrl, shift| {
                let Some(app) = weak.upgrade() else { return };
                if !app.get_playlist_open() || app.get_playlist_tab() != 0 {
                    return;
                }
                let Ok(display) = usize::try_from(index) else { return };
                // Ligne affichée → entrée réelle ; un
                // en-tête ne se sélectionne jamais.
                let Some(index) =
                    pandia_neuf::panels::playlist_entry_at_display(
                        &playlist_row_map_select.borrow(), display)
                else { return };
                if playlist.borrow_mut().select_click(index, ctrl, shift) {
                    refresh();
                }
            });
        }
    }
    {
        // Historique gérable façon IINA : retrait d'une
        // entrée au survol et « Tout effacer » en deux
        // temps. Seules les entrées d'historique partent :
        // jamais le fichier sur le disque, ni la playlist
        // en cours, ni les choix de pistes. Persistance
        // atomique immédiate ; sauvegarde en échec = retour
        // à l'historique d'avant, notice claire, rien de
        // différent entre l'écran et le disque.
        let weak = app.as_weak(); let refresh = refresh_panel.clone();
        let history = history.clone(); let history_path = history_path.clone();
        let history_clear_confirm = history_clear_confirm.clone();
        let history_row_map = history_row_map.clone();
        let history_window_open = history_window_open.clone();
        let history_sidebar_selection =
            history_sidebar_selection.clone();
        let history_selected = history_selected.clone();
        app.on_history_remove(move |index| {
            let Some(app) = weak.upgrade() else { return };
            // Callback périmé après fermeture/changement de
            // panneau : aucune action hors de l'Historique.
            if !history_sidebar_open(&app)
                && !history_window_open.get()
            {
                return;
            }
            let Ok(row) = usize::try_from(index) else { return };
            // Ligne affichée → entrée réelle (groupes et
            // recherche décalent les indices) ; en-tête de
            // groupe : rien à retirer.
            let index = match history_row_map.borrow().get(row) {
                Some(pandia_neuf::history::HistoryRow::Entry {
                    index,
                }) => *index,
                _ => return,
            };
            // Le contexte change : un « Tout effacer » armé
            // ne doit pas survivre au retrait d'une entrée.
            disarm_history_clear(&app, &history_clear_confirm);
            // Sidebar : retirer la ligne sélectionnée
            // (Suppr, ✕ ou menu) passe la sélection au
            // voisin visible pour enchaîner les Suppr ;
            // retirer une autre ligne ne la déplace pas.
            // Sauvegarde en échec = entrée restaurée et
            // sélection toujours là, aucun voisin inventé.
            let was_selected = history_sidebar_open(&app)
                && history_sidebar_selection.borrow().display_row(
                    &history.borrow().recents,
                    &history_row_map.borrow(),
                ) == Some(row);
            // Même voisin dans la fenêtre séparée : Suppr
            // enchaîné y sélectionne l'entrée suivante.
            let was_selected_window = history_window_open.get()
                && history_selected.borrow().display_row(
                    &history.borrow().recents,
                    &history_row_map.borrow(),
                ) == Some(row);
            if remove_history_entry_at(&app, &history, &history_path, index) {
                refresh();
                let mut moved = false;
                if was_selected {
                    moved |= history_sidebar_selection
                        .borrow_mut()
                        .reconcile_after_removal(
                            &history.borrow().recents,
                            &history_row_map.borrow(),
                            row,
                            true,
                        )
                        .is_some();
                }
                if was_selected_window {
                    moved |= history_selected
                        .borrow_mut()
                        .reconcile_after_removal(
                            &history.borrow().recents,
                            &history_row_map.borrow(),
                            row,
                            true,
                        )
                        .is_some();
                }
                if moved {
                    refresh();
                }
            }
        });
    }
    {
        let weak = app.as_weak(); let refresh = refresh_panel.clone();
        let history = history.clone(); let history_path = history_path.clone();
        let history_clear_confirm = history_clear_confirm.clone();
        let history_window_open = history_window_open.clone();
        let history_selected = history_selected.clone();
        app.on_history_clear(move || {
            use pandia_neuf::history::ClearPress;
            let Some(app) = weak.upgrade() else { return };
            if !history_sidebar_open(&app)
                && !history_window_open.get()
            {
                disarm_history_clear(&app, &history_clear_confirm);
                return;
            }
            let has_entries = !history.borrow().recents.is_empty();
            let mut confirm = history_clear_confirm.get();
            let press = confirm.press(
                pandia_neuf::history::now_unix(), has_entries);
            history_clear_confirm.set(confirm);
            match press {
                ClearPress::Nothing => {
                    app.set_history_clear_armed(false);
                }
                ClearPress::Armed => {
                    // Premier clic : libellé de confirmation
                    // seulement, rien n'est effacé.
                    app.set_history_clear_armed(true);
                }
                ClearPress::Confirmed => {
                    app.set_history_clear_armed(false);
                    let backup = history.borrow().clone();
                    history.borrow_mut().clear();
                    let snapshot = history.borrow().clone();
                    match snapshot.save_to(&history_path) {
                        Ok(()) => {
                            // Sélection fenêtre oubliée : un
                            // même chemin relu plus tard ne
                            // doit pas ressusciter sélectionné.
                            history_selected.borrow_mut().clear();
                            app.set_notice(video_notice(
                            "Historique effacé (fichiers et playlist conservés)",
                            "History cleared (files and playlist kept)",
                            app.get_lang_en()).into())
                        }
                        Err(e) => {
                            eprintln!(
                                "[pandia-neuf] historique non sauvegardé : {e}");
                            *history.borrow_mut() = backup;
                            app.set_notice(video_notice(
                                "Effacement non sauvegardé : historique inchangé",
                                "Clearing not saved: history unchanged",
                                app.get_lang_en()).into());
                        }
                    }
                    refresh();
                }
            }
        });
    }
    {
        // Recherche playlist : chaque frappe refiltre,
        // groupes dépliés pendant la recherche
        // (panels.rs) ; hors onglet Playlist, callback
        // périmé ignoré. Le glisser de réordonnancement
        // est coupé dans l'interface pendant la
        // recherche (liste complète seulement).
        let weak = app.as_weak(); let refresh = refresh_panel.clone();
        let playlist_query = playlist_query.clone();
        app.on_playlist_query_changed(move |query| {
            let Some(app) = weak.upgrade() else { return };
            if !app.get_playlist_open()
                || app.get_playlist_tab() != 0
            {
                return;
            }
            *playlist_query.borrow_mut() = query.to_string();
            refresh();
        });
    }
    {
        // Recherches récentes playlist : Entrée et clic
        // pastille enregistrent/remontent (dédup casse/
        // accents, plafond du modèle), effacement séparé
        // de l'historique. Hors onglet Playlist, callback
        // périmé ignoré ; sauvegarde atomique du modèle.
        let weak = app.as_weak(); let refresh = refresh_panel.clone();
        let playlist_searches = playlist_searches.clone();
        app.on_playlist_record_search(move |query| {
            let Some(app) = weak.upgrade() else { return };
            if !app.get_playlist_open()
                || app.get_playlist_tab() != 0
            {
                return;
            }
            let changed = playlist_searches.borrow_mut()
                .add(query.as_str());
            if changed {
                let snapshot = playlist_searches.borrow().clone();
                let _ = snapshot.save_to(
                    &pandia_neuf::history::RecentSearches::playlist_file());
                refresh();
            }
        });
    }
    {
        let weak = app.as_weak(); let refresh = refresh_panel.clone();
        let playlist_searches = playlist_searches.clone();
        app.on_playlist_clear_recent_searches(move || {
            let Some(app) = weak.upgrade() else { return };
            if !app.get_playlist_open()
                || app.get_playlist_tab() != 0
            {
                return;
            }
            if playlist_searches.borrow_mut().clear() > 0 {
                let snapshot = playlist_searches.borrow().clone();
                let _ = snapshot.save_to(
                    &pandia_neuf::history::RecentSearches::playlist_file());
                refresh();
            }
        });
    }
    {
        // Recherche historique façon IINA : chaque frappe
        // refiltre (groupes dépliés pendant la recherche,
        // history.rs) ; un « Tout effacer » armé ne survit
        // pas au changement de contexte. Hors panneau
        // Historique, callback périmé ignoré.
        let weak = app.as_weak(); let refresh = refresh_panel.clone();
        let history_query = history_query.clone();
        let history_clear_confirm = history_clear_confirm.clone();
        let history_window_open = history_window_open.clone();
        app.on_history_query_changed(move |query| {
            let Some(app) = weak.upgrade() else { return };
            if !history_sidebar_open(&app)
                && !history_window_open.get()
            {
                return;
            }
            disarm_history_clear(&app, &history_clear_confirm);
            *history_query.borrow_mut() = query.to_string();
            refresh();
        });
    }
    {
        // Recherches récentes sidebar Historique : même
        // modèle/fichier que fenêtre séparée, rollback si
        // sauvegarde échoue, callback périmé ignoré.
        let weak = app.as_weak(); let refresh = refresh_panel.clone();
        let history_searches = history_searches.clone();
        app.on_history_record_search(move |query| {
            let Some(app) = weak.upgrade() else { return };
            if !history_sidebar_open(&app) { return; }
            let backup = history_searches.borrow().clone();
            if !history_searches.borrow_mut().add(query.as_str()) { return; }
            let snapshot = history_searches.borrow().clone();
            if snapshot.save_to(&pandia_neuf::history::RecentSearches::file()).is_err() {
                *history_searches.borrow_mut() = backup;
                app.set_notice(video_notice(
                    "Recherche non gardée : sauvegarde en échec",
                    "Search not kept: saving failed",
                    app.get_lang_en()).into());
            }
            refresh();
        });
    }
    {
        let weak = app.as_weak(); let refresh = refresh_panel.clone();
        let history_searches = history_searches.clone();
        app.on_history_clear_recent_searches(move || {
            let Some(app) = weak.upgrade() else { return };
            if !history_sidebar_open(&app) { return; }
            let backup = history_searches.borrow().clone();
            if history_searches.borrow_mut().clear() == 0 { return; }
            let snapshot = history_searches.borrow().clone();
            if snapshot.save_to(&pandia_neuf::history::RecentSearches::file()).is_err() {
                *history_searches.borrow_mut() = backup;
                app.set_notice(video_notice(
                    "Recherches récentes non effacées : sauvegarde en échec",
                    "Recent searches not cleared: saving failed",
                    app.get_lang_en()).into());
            }
            refresh();
        });
    }
    {
        // Tout développer/replier les groupes de date de
        // l'historique, façon IINA. Pendant une recherche
        // les groupes restent dépliés à l'écran ; l'état
        // choisi s'applique au retour sans recherche.
        let weak = app.as_weak(); let refresh = refresh_panel.clone();
        let history_collapsed = history_collapsed.clone();
        let history_clear_confirm = history_clear_confirm.clone();
        let history = history.clone();
        let history_window_open = history_window_open.clone();
        app.on_history_expand_all(move |expand| {
            let Some(app) = weak.upgrade() else { return };
            if !history_sidebar_open(&app)
                && !history_window_open.get()
            {
                return;
            }
            disarm_history_clear(&app, &history_clear_confirm);
            if expand {
                // Déplier le mode courant seulement : le
                // repli de l'autre mode est gardé.
                let prefix = if app.get_history_group_folder() {
                    "folder:"
                } else {
                    "date:"
                };
                history_collapsed.borrow_mut()
                    .retain(|k| !k.starts_with(prefix));
            } else {
                // Tout replier = clés réelles du mode
                // courant, recherche ignorée.
                let grouping = if app.get_history_group_folder() {
                    pandia_neuf::history::HistoryGrouping::FolderSite
                } else {
                    pandia_neuf::history::HistoryGrouping::Date
                };
                let keys: Vec<String> =
                    pandia_neuf::history::history_rows(
                        &history.borrow().recents, "",
                        pandia_neuf::history::now_unix(), &[],
                        grouping, app.get_lang_en())
                    .into_iter()
                    .filter_map(|row| match row {
                        pandia_neuf::history::HistoryRow::Header {
                            key, ..
                        } => Some(key),
                        _ => None,
                    })
                    .collect();
                let mut collapsed = history_collapsed.borrow_mut();
                for key in keys {
                    if !collapsed.contains(&key) {
                        collapsed.push(key);
                    }
                }
            }
            refresh();
        });
    }
    {
        // Bascule groupes historique Date / Dossier-site
        // façon IINA : même réglage que Réglages >
        // Interface, persisté, repli de chaque mode gardé.
        let weak = app.as_weak(); let refresh = refresh_panel.clone();
        let prefs = prefs.clone();
        let history_clear_confirm = history_clear_confirm.clone();
        let history_window_open = history_window_open.clone();
        app.on_history_grouping(move |folder| {
            let Some(app) = weak.upgrade() else { return };
            if !history_sidebar_open(&app)
                && !history_window_open.get()
            {
                return;
            }
            disarm_history_clear(&app, &history_clear_confirm);
            app.set_history_group_folder(folder);
            if let Some(f) = prefs.borrow_mut()
                .field_mut("interface.history_grouping")
            {
                f.set_choice(if folder { 1 } else { 0 });
            }
            save_prefs(&prefs);
            refresh();
        });
    }
    {
        // Gestes de la fenêtre historique séparée : aucun
        // état nouveau, chaque geste repart vers le
        // callback historique existant (mêmes gardes,
        // même persistance) ou vers open_path. Seules les
        // recherches récentes ont leur propre écriture
        // atomique, avec retour arrière si elle échoue.
        let weak = app.as_weak();
        let weak_window = history_window.as_weak();
        let refresh = refresh_panel.clone();
        let history = history.clone();
        let history_query = history_query.clone();
        let history_collapsed = history_collapsed.clone();
        let history_row_map = history_row_map.clone();
        let history_searches = history_searches.clone();
        let history_clear_confirm = history_clear_confirm.clone();
        let history_window_open = history_window_open.clone();
        let open_path = open_path.clone();
        // Retient une recherche validée et la persiste ;
        // échec d'écriture = liste d'avant restaurée et
        // notice, jamais un écart écran/disque.
        let record_search: Rc<dyn Fn(&str)> = {
            let weak = weak.clone();
            let refresh = refresh.clone();
            let history_searches = history_searches.clone();
            Rc::new(move |query: &str| {
                let backup = history_searches.borrow().clone();
                let changed =
                    history_searches.borrow_mut().add(query);
                if !changed {
                    return;
                }
                let snapshot = history_searches.borrow().clone();
                if let Err(e) = snapshot.save_to(
                    &pandia_neuf::history::RecentSearches::file(),
                ) {
                    eprintln!(
                        "[pandia-neuf] recherches récentes non sauvegardées : {e}");
                    *history_searches.borrow_mut() = backup;
                    if let Some(app) = weak.upgrade() {
                        app.set_notice(video_notice(
                            "Recherche non gardée : sauvegarde en échec",
                            "Search not kept: saving failed",
                            app.get_lang_en()).into());
                    }
                }
                refresh();
            })
        };
        {
            let weak = weak.clone();
            history_window.on_query_changed(move |query| {
                let Some(app) = weak.upgrade() else { return };
                app.set_history_query(query.clone());
                app.invoke_history_query_changed(query);
            });
        }
        {
            let record_search = record_search.clone();
            history_window.on_record_search(move |query| {
                record_search(&query);
            });
        }
        {
            let weak = weak.clone();
            let record_search = record_search.clone();
            history_window.on_recent_search(move |query| {
                let Some(app) = weak.upgrade() else { return };
                app.set_history_query(query.clone());
                app.invoke_history_query_changed(query.clone());
                record_search(&query);
            });
        }
        {
            let weak = weak.clone();
            let refresh = refresh.clone();
            let history_searches = history_searches.clone();
            history_window.on_clear_recent_searches(move || {
                let backup = history_searches.borrow().clone();
                if backup.items.is_empty() {
                    return;
                }
                let snapshot = {
                    let mut searches =
                        history_searches.borrow_mut();
                    searches.clear();
                    searches.clone()
                };
                if let Err(e) = snapshot.save_to(
                    &pandia_neuf::history::RecentSearches::file(),
                ) {
                    eprintln!(
                        "[pandia-neuf] recherches récentes non sauvegardées : {e}");
                    *history_searches.borrow_mut() = backup;
                    if let Some(app) = weak.upgrade() {
                        app.set_notice(video_notice(
                            "Recherches récentes non effacées : sauvegarde en échec",
                            "Recent searches not cleared: saving failed",
                            app.get_lang_en()).into());
                    }
                }
                refresh();
            });
        }
        {
            let weak = weak.clone();
            history_window.on_grouping(move |folder| {
                if let Some(app) = weak.upgrade() {
                    app.invoke_history_grouping(folder);
                }
            });
        }
        {
            let weak = weak.clone();
            history_window.on_expand_all(move |expand| {
                if let Some(app) = weak.upgrade() {
                    app.invoke_history_expand_all(expand);
                }
            });
        }
        {
            let weak = weak.clone();
            let weak_window = weak_window.clone();
            history_window.on_clear(move || {
                let Some(app) = weak.upgrade() else { return };
                app.invoke_history_clear();
                // L'armement ne republie pas tout : le
                // libellé de confirmation suit tout de suite.
                if let Some(window) = weak_window.upgrade() {
                    window.set_clear_armed(
                        app.get_history_clear_armed());
                    window.set_notice(app.get_notice());
                }
            });
        }
        {
            let weak = weak.clone();
            history_window.on_row_remove(move |row| {
                if let Some(app) = weak.upgrade() {
                    app.invoke_history_remove(row);
                }
            });
        }
        {
            // Clic simple : en-tête replié/déplié, entrée
            // sélectionnée. Double-clic ou Entrée : ouvrir.
            // Suppr : retirer la sélection. Même chemin
            // pour les trois gestes d'ouverture.
            let history_window_open = history_window_open.clone();
            let activate_row: Rc<dyn Fn(i32, bool)> = {
                let weak = weak.clone();
                let refresh = refresh.clone();
                let record_search = record_search.clone();
                let history = history.clone();
                let history_query = history_query.clone();
                let history_collapsed = history_collapsed.clone();
                let history_row_map = history_row_map.clone();
                let history_clear_confirm =
                    history_clear_confirm.clone();
                let history_selected = history_selected.clone();
                let open_path = open_path.clone();
                let history_window_open =
                    history_window_open.clone();
                Rc::new(move |row: i32, open: bool| {
                    let Some(app) = weak.upgrade() else {
                        return;
                    };
                    if !history_window_open.get() {
                        return;
                    }
                    let Ok(row) = usize::try_from(row) else {
                        return;
                    };
                    disarm_history_clear(
                        &app, &history_clear_confirm);
                    match history_row_map.borrow().get(row).cloned() {
                        Some(pandia_neuf::history::HistoryRow::Header {
                            key, ..
                        }) => {
                            if open {
                                return;
                            }
                            let mut collapsed =
                                history_collapsed.borrow_mut();
                            if let Some(pos) = collapsed
                                .iter()
                                .position(|k| *k == key)
                            {
                                collapsed.remove(pos);
                            } else {
                                collapsed.push(key);
                            }
                            drop(collapsed);
                            refresh();
                        }
                        Some(pandia_neuf::history::HistoryRow::Entry {
                            index,
                        }) => {
                            let path = recent_path(
                                &history.borrow(),
                                Some(index));
                            let Some(path) = path else {
                                return;
                            };
                            history_selected.borrow_mut()
                                .select_display_row(
                                    &history.borrow().recents,
                                    &history_row_map.borrow(),
                                    row,
                                );
                            if !open {
                                refresh();
                                return;
                            }
                            // Ouvrir un résultat valide la
                            // recherche en cours : elle
                            // rejoint les récentes.
                            let query =
                                history_query.borrow().clone();
                            if !query.trim().is_empty() {
                                record_search(&query);
                            }
                            open_path(
                                std::path::PathBuf::from(path));
                            // Le film passe devant : la
                            // fenêtre historique reste
                            // ouverte derrière, comme IINA.
                            focus_window(&app);
                            refresh();
                        }
                        None => {}
                    }
                })
            };
            {
                let activate_row = activate_row.clone();
                history_window.on_row_clicked(move |row| {
                    activate_row(row, false);
                });
            }
            {
                let activate_row = activate_row.clone();
                history_window.on_row_double_clicked(move |row| {
                    activate_row(row, true);
                });
            }
            // Ligne affichée de la sélection, si elle est
            // encore affichée (recherche/repli peuvent la
            // cacher : Entrée/Suppr ne font alors rien).
            let selected_row: Rc<dyn Fn() -> Option<i32>> = {
                let history = history.clone();
                let history_row_map = history_row_map.clone();
                let history_selected = history_selected.clone();
                Rc::new(move || {
                    history_selected.borrow()
                        .display_row(
                            &history.borrow().recents,
                            &history_row_map.borrow(),
                        )
                        .map(|row| row as i32)
                })
            };
            {
                let activate_row = activate_row.clone();
                let selected_row = selected_row.clone();
                history_window.on_open_selected(move || {
                    if let Some(row) = selected_row() {
                        activate_row(row, true);
                    }
                });
            }
            {
                let weak = weak.clone();
                let selected_row = selected_row.clone();
                history_window.on_remove_selected(move || {
                    let (Some(app), Some(row)) =
                        (weak.upgrade(), selected_row())
                    else {
                        return;
                    };
                    app.invoke_history_remove(row);
                });
            }
            // Menu contextuel d'entrée de la fenêtre :
            // sélectionne la ligne visée puis ouvre le
            // panneau au point du clic droit ; l'action
            // revérifie la ligne affichée (carte partagée)
            // avant tout geste, comme le menu du panneau.
            // Ouvreur de menu partagé clic droit / Maj+F10 :
            // sélectionne la ligne, revérifie l'entrée,
            // surligne Ouvrir au clavier.
            let open_context_menu: Rc<dyn Fn(i32, f32, f32)> = {
            let weak_window = weak_window.clone();
            let refresh = refresh.clone();
            let history = history.clone();
            let history_row_map = history_row_map.clone();
            let history_selected = history_selected.clone();
            let history_window_open = history_window_open.clone();
            Rc::new(move |row, x, y| {
                    if !history_window_open.get() {
                        return;
                    }
                    if weak_window.upgrade()
                        .is_some_and(|w| w.get_delete_open())
                    {
                        return;
                    }
                    let Ok(row_usize) = usize::try_from(row)
                    else {
                        return;
                    };
                    let index = match history_row_map
                        .borrow().get(row_usize).cloned()
                    {
                        Some(pandia_neuf::history::HistoryRow::Entry {
                            index,
                        }) => index,
                        _ => return,
                    };
                    history_selected.borrow_mut()
                        .select_display_row(
                            &history.borrow().recents,
                            &history_row_map.borrow(),
                            row_usize,
                        );
                    refresh();
                    if let Some(window) = weak_window.upgrade() {
                        let trash_enabled = recent_path(
                            &history.borrow(), Some(index))
                            .is_some_and(|path| {
                                pandia_neuf::trash::history_trash_enabled(&path)
                            });
                        window.set_context_trash_enabled(trash_enabled);
                        window.set_context_row(row);
                        window.set_context_x(x);
                        window.set_context_y(y);
                        window.set_context_selected(0);
                        window.set_context_open(true);
                    }
                })
            };
            {
                let open_context_menu = open_context_menu.clone();
                history_window.on_row_context_menu(
                    move |row, x, y| {
                        open_context_menu(row, x, y);
                    });
            }
            {
                // Maj+F10 / touche Menu : menu de la
                // sélection visible, ancre juste sous sa
                // ligne calculée côté UI (défilement
                // compris), bornée par le rendu du menu.
                // Sans sélection visible, rien d'inventé.
                let selected_row = selected_row.clone();
                let open_context_menu = open_context_menu.clone();
                history_window.on_context_menu_selected(move |y| {
                    let Some(row) = selected_row() else {
                        return;
                    };
                    open_context_menu(row, 28.0, y);
                });
            }
            {
                // Flèches/Page : même modèle que la
                // sidebar, entrées visibles seulement,
                // sélection cachée = repart de la première
                // ou dernière visible. Menu/confirmation
                // ouverts : le clavier leur appartient
                // (gardé aussi côté UI). Page = page
                // visible réelle : le sens seul vient de
                // l'UI, le pas est calculé ici depuis la
                // hauteur défilante réelle de la fenêtre
                // et la hauteur d'entrée du rendu.
                let weak = weak.clone();
                let weak_window = weak_window.clone();
                let refresh = refresh.clone();
                let history = history.clone();
                let history_row_map = history_row_map.clone();
                let history_selected = history_selected.clone();
                let history_window_open =
                    history_window_open.clone();
                let history_clear_confirm =
                    history_clear_confirm.clone();
                let move_selection: Rc<dyn Fn(i32)> = {
                    let weak = weak.clone();
                    let weak_window = weak_window.clone();
                    Rc::new(move |delta| {
                        let Some(app) = weak.upgrade() else {
                            return;
                        };
                        if !history_window_open.get()
                            || weak_window.upgrade().is_some_and(|w| {
                                w.get_delete_open()
                                    || w.get_context_open()
                            })
                        {
                            return;
                        }
                        disarm_history_clear(
                            &app, &history_clear_confirm);
                        history_selected.borrow_mut().move_by(
                            &history.borrow().recents,
                            &history_row_map.borrow(),
                            delta,
                        );
                        refresh();
                    })
                };
                {
                    let move_selection = move_selection.clone();
                    history_window.on_move_selection(
                        move |delta| move_selection(delta));
                }
                {
                    let weak_window = weak_window.clone();
                    history_window.on_move_selection_page(
                        move |down| {
                            let step = weak_window.upgrade()
                                .map(|w| {
                                    pandia_neuf::history::page_step(
                                        w.get_list_viewport_h(),
                                        pandia_neuf::history::HISTORY_WINDOW_ENTRY_H,
                                    )
                                })
                                .unwrap_or(
                                    pandia_neuf::history::PAGE_STEP_FALLBACK);
                            move_selection(
                                if down { step } else { -step });
                        });
                }
            }
            {
                let weak = weak.clone();
                let weak_window = weak_window.clone();
                let refresh = refresh.clone();
                let history = history.clone();
                let history_row_map = history_row_map.clone();
                let history_selected = history_selected.clone();
                let history_window_open =
                    history_window_open.clone();
                let history_clear_confirm =
                    history_clear_confirm.clone();
                history_window.on_select_edge(move |last| {
                    let Some(app) = weak.upgrade() else {
                        return;
                    };
                    if !history_window_open.get()
                        || weak_window.upgrade().is_some_and(|w| {
                            w.get_delete_open()
                                || w.get_context_open()
                        })
                    {
                        return;
                    }
                    disarm_history_clear(
                        &app, &history_clear_confirm);
                    history_selected.borrow_mut().select_edge(
                        &history.borrow().recents,
                        &history_row_map.borrow(),
                        last,
                    );
                    refresh();
                });
            }
            {
            let weak = weak.clone();
            let weak_window = weak_window.clone();
            let history = history.clone();
            let history_row_map = history_row_map.clone();
            let activate_row = activate_row.clone();
            let pending_delete = pending_delete.clone();
            let delete_confirm = delete_confirm.clone();
            history_window.on_context_action(move |action| {
                let Some(app) = weak.upgrade() else { return };
                let Some(window) = weak_window.upgrade()
                else {
                    return;
                };
                let row = window.get_context_row();
                let Ok(row_usize) = usize::try_from(row)
                else {
                    return;
                };
                let index = match history_row_map
                    .borrow().get(row_usize).cloned()
                {
                    Some(pandia_neuf::history::HistoryRow::Entry {
                        index,
                    }) => index,
                    _ => {
                        app.set_notice(
                            video_notice(
                                "La liste a changé : rouvre le menu de la ligne",
                                "The list has changed: reopen the row menu",
                                app.get_lang_en()).into());
                        return;
                    }
                };
                let Some(path) = recent_path(
                    &history.borrow(), Some(index))
                else {
                    return;
                };
                match action.as_str() {
                    "open" => activate_row(row, true),
                    "new-window" => {
                        if let Err(e) = spawn_new_window(&path, app.get_lang_en()) {
                            app.set_notice(e.into());
                            window.set_notice(app.get_notice());
                        }
                    }
                    "explorer" => {
                        if path.contains("://") {
                            app.set_notice(video_notice(
                                "Flux distant : rien à afficher dans l’Explorateur",
                                "Remote stream: nothing to show in Explorer",
                                app.get_lang_en()).into());
                            window.set_notice(app.get_notice());
                        } else if !std::path::Path::new(&path)
                            .exists()
                        {
                            app.set_notice(video_notice(
                                "Fichier introuvable : rien à afficher dans l’Explorateur",
                                "File not found: nothing to show in Explorer",
                                app.get_lang_en()).into());
                            window.set_notice(app.get_notice());
                        } else if let Err(e) = open_in_explorer(
                            std::path::Path::new(&path), true,
                            app.get_lang_en())
                        {
                            app.set_notice(e.into());
                            window.set_notice(app.get_notice());
                        }
                    }
                    "remove" => app.invoke_history_remove(row),
                    "trash" => {
                        // Confirmation dans cette fenêtre
                        // historique, historique gardé ouvert.
                        if !arm_delete_confirmation(
                            &app, &pending_delete, &delete_confirm,
                            &path, true, false, Some(&window))
                        {
                            window.set_notice(app.get_notice());
                        }
                    }
                    _ => {}
                }
            });
            }
        }
        {
            // Confirmation corbeille de la fenêtre
            // historique : même candidat partagé que la
            // principale, notice relue dans l'historique.
            let weak = weak.clone();
            let weak_window = weak_window.clone();
            history_window.on_delete_cancelled(move || {
                if let Some(app) = weak.upgrade() {
                    app.invoke_delete_cancelled();
                }
                if let Some(window) = weak_window.upgrade() {
                    window.set_notice(video_notice("Suppression annulée", "Deletion cancelled", window.get_lang_en()).into());
                }
            });
        }
        {
            let weak = weak.clone();
            let weak_window = weak_window.clone();
            history_window.on_delete_confirmed(move || {
                let Some(app) = weak.upgrade() else { return };
                app.invoke_delete_confirmed();
                if let Some(window) = weak_window.upgrade() {
                    window.set_notice(app.get_notice());
                }
            });
        }
        {
            let weak_window = weak_window.clone();
            let delete_confirm = delete_confirm.clone();
            history_window.on_delete_key(move |name, shift, modified| {
                let Some(window) = weak_window.upgrade() else {
                    return 0;
                };
                if !window.get_delete_open() {
                    return 0;
                }
                use pandia_neuf::trash::{
                    DeleteConfirmKey, DeleteConfirmOutcome,
                };
                let mut confirm = delete_confirm.get();
                let outcome = confirm.handle_key(
                    DeleteConfirmKey::from_name(&name, shift, modified));
                delete_confirm.set(confirm);
                window.set_delete_focus_trash(confirm.trash_focused());
                match outcome {
                    DeleteConfirmOutcome::None => 0,
                    DeleteConfirmOutcome::Cancel => 1,
                    DeleteConfirmOutcome::Confirm => 2,
                }
            });
        }
        {
            let weak = weak.clone();
            let weak_window = weak_window.clone();
            let clear_confirm = history_clear_confirm.clone();
            let history_window_open = history_window_open.clone();
            history_window.on_close_window(move || {
                history_window_open.set(false);
                if let Some(app) = weak.upgrade() {
                    disarm_history_clear(&app, &clear_confirm);
                }
                if let Some(window) = weak_window.upgrade() {
                    if window.get_delete_open() {
                        window.set_delete_open(false);
                        if let Some(app) = weak.upgrade() {
                            app.invoke_delete_cancelled();
                        }
                    }
                    window.set_clear_armed(false);
                    save_history_window_geometry(&window);
                    let _ = window.hide();
                }
            });
        }
    }
    {
        let weak = app.as_weak(); let refresh = refresh_panel.clone();
        let playlist = playlist.clone(); let quick = quick.clone(); let prefs = prefs.clone();
        let history = history.clone(); let player = player.clone(); let chapters = chapters.clone();
        let open_path = open_path.clone(); let osc_delay_ms = osc_delay_ms.clone();
        let player_apply = player.clone(); let shortcuts = shortcuts.clone();
        let history_clear_confirm = history_clear_confirm.clone();
        let history_row_map = history_row_map.clone();
        let history_collapsed = history_collapsed.clone();
        let history_sidebar_selection =
            history_sidebar_selection.clone();
        let playlist_row_map_panel = playlist_row_map.clone();
        let state_panel = state.clone();
        let music_panel = music_mode.clone();
        let aspect_lock_panel = aspect_lock.clone();
        app.on_panel_item(move |panel, i| {
            let Some(app) = weak.upgrade() else { return };
            // Callback périmé d'un panneau fermé : rien,
            // l'autre sidebar ouverte n'est pas visée.
            if !dual_panels(&app).is_open(panel) { return; }
            let tab = match panel {
                1 => app.get_playlist_tab(),
                _ => app.get_settings_tab(),
            };
            let idx = i.max(0) as usize;
            match (panel, tab) {
                (1, 0) => {
                    // Ligne affichée → entrée réelle
                    // (liste plate, recherche/filtre).
                    let Some(idx) = playlist_row_map_panel
                        .borrow().get(idx).copied()
                    else { return };
                    // Entrée absente grisée façon IINA :
                    // existence revérifiée au clic (restauré
                    // = lecture normale), absent = notice
                    // claire, courant et lecture inchangés,
                    // jamais d'envoi à libmpv.
                    let clicked = {
                        let mut pl = playlist.borrow_mut();
                        let item = pl.items().get(idx).cloned();
                        if let Some(it) = &item {
                            let missing =
                                pandia_neuf::launch::is_unplayable_local(
                                    &it.path.to_string_lossy(),
                                    |p| std::path::Path::new(p)
                                        .is_file());
                            pl.set_missing(idx, missing);
                        }
                        item.map(|it| {
                            let missing = pl.items()
                                .get(idx).is_some_and(|i| i.missing);
                            (it, missing)
                        })
                    };
                    if let Some((it, missing)) = clicked {
                        // Clic simple façon IINA : la ligne
                        // devient la sélection (ancre posée),
                        // absente grisée comprise — Suppr et
                        // Retirer peuvent alors la viser. La
                        // lecture ci-dessous est inchangée.
                        playlist.borrow_mut()
                            .select_click(idx, false, false);
                        if missing {
                            app.set_notice(
                                pandia_neuf::playlist_ops::unplayable_click_notice(
                                    &it.path.to_string_lossy(),
                                    &it.title,
                                    it.path.is_file()).into());
                        } else {
                            playlist.borrow_mut().set_current(idx);
                            open_path(it.path);
                        }
                    }
                }
                (1, 1) => { let chapter=chapters.borrow().chapters().get(idx).cloned(); if let Some(c)=chapter {
                                if let Some(m)=player.borrow().as_ref() { m.command(&["seek", &format!("{}", c.start_secs), "absolute"]); } } }
                // Panneau Layout IINA : 1 compact, 2
                // bord-à-bord, 3/4/5 verre OSC/OSD/sidebar,
                // 6 ajuster fenêtre-vidéo, 7 verrou aspect,
                // 8 animations, 9 position des contrôles,
                // 10/11 côtés sidebar par famille
                // (0 thème cyclable). Réglages
                // persistés puis apply_preferences, comme
                // Réglages Interface ; l'ajustement passe
                // par le même chemin que le menu Vidéo,
                // refus dit en notice, fenêtre intacte.
                (2, 0) => { match idx {
                            0 => { let cur = pref_choice(&prefs.borrow(),"interface.theme");
                            let v = pandia_neuf::theme::theme_next(cur);
                            if let Some(f)=prefs.borrow_mut().field_mut("interface.theme") { f.set_choice(v); }
                            save_prefs(&prefs);
                            apply_preferences(&app,&prefs,&player_apply,&osc_delay_ms,&shortcuts);
                            app.set_notice(quick_theme_notice(
                                v, app.get_lang_en()).into()); }
                            1 => { let v=!app.get_compact_interface();
                            if let Some(f)=prefs.borrow_mut().field_mut("interface.compact_interface") { f.set_bool(v); }
                            save_prefs(&prefs);
                            apply_preferences(&app,&prefs,&player_apply,&osc_delay_ms,&shortcuts); }
                            2 => { let v=!app.get_edge_to_edge();
                            if let Some(f)=prefs.borrow_mut().field_mut("interface.edge_to_edge") { f.set_bool(v); }
                            save_prefs(&prefs);
                            apply_preferences(&app,&prefs,&player_apply,&osc_delay_ms,&shortcuts); }
                            3 => { let v=!app.get_glass_osc();
                            if let Some(f)=prefs.borrow_mut().field_mut("interface.glass_osc") { f.set_bool(v); }
                            save_prefs(&prefs);
                            apply_preferences(&app,&prefs,&player_apply,&osc_delay_ms,&shortcuts); }
                            4 => { let v=!app.get_glass_osd();
                            if let Some(f)=prefs.borrow_mut().field_mut("interface.glass_osd") { f.set_bool(v); }
                            save_prefs(&prefs);
                            apply_preferences(&app,&prefs,&player_apply,&osc_delay_ms,&shortcuts); }
                            5 => { let v=!app.get_glass_sidebar();
                            if let Some(f)=prefs.borrow_mut().field_mut("interface.glass_sidebar") { f.set_bool(v); }
                            save_prefs(&prefs);
                            apply_preferences(&app,&prefs,&player_apply,&osc_delay_ms,&shortcuts); }
                            6 => {
                            let (has_media, audio_only) = {
                                let st = state_panel.borrow();
                                (st.has_media, st.audio_only)
                            };
                            match fit_window_to_video(
                                &app, &player, &aspect_lock_panel,
                                has_media, audio_only,
                                music_panel.borrow().is_active(),
                                music_panel.borrow().is_mini(),
                            ) {
                                Ok((w, h)) => app.set_notice(
                                    quick_fit_success_notice(
                                        w.round() as i32,
                                        h.round() as i32,
                                        app.get_lang_en()).into()),
                                Err(refusal) => app.set_notice(
                                    quick_fit_refusal_notice(
                                        refusal,
                                        app.get_lang_en()).into()),
                            } }
                            7 => {
                            // Même chemin que le menu Vidéo
                            // toggle_aspect_lock, revérifié
                            // au clic, refus dit en notice.
                            toggle_aspect_lock(
                                &app, &player,
                                &aspect_lock_panel,
                                state_panel.borrow().has_media,
                                false); }
                            8 => { let v=!app.get_animations_enabled(); app.set_animations_enabled(v);
                            if let Some(f)=prefs.borrow_mut().field_mut("interface.animations") { f.set_bool(v); }
                            save_prefs(&prefs); }
                            9 => { let v=(app.get_osc_position()+1).rem_euclid(3);
                            if let Some(f)=prefs.borrow_mut().field_mut("interface.osc_position") { f.set_choice(v as usize); }
                            save_prefs(&prefs);
                            apply_preferences(&app,&prefs,&player_apply,&osc_delay_ms,&shortcuts);
                            app.set_notice(quick_controls_notice(
                                v, app.get_lang_en()).into()); }
                            // 10/11 : positions par famille
                            // (Layout IINA), deux sidebars
                            // simultanées : basculer une
                            // famille ouverte la déplace en
                            // saut direct sans traversée,
                            // l'autre sidebar reste en place
                            // (même côté = côte à côte).
                            10 => { let v=!app.get_sidebar_settings_left();
                            app.set_settings_side_switch(true);
                            app.set_sidebar_settings_left(v);
                            if let Some(f)=prefs.borrow_mut().field_mut(pandia_neuf::layout::sidebar_pref_id(pandia_neuf::layout::SidebarKind::Settings)) { f.set_choice(if v {1} else {0}); }
                            save_prefs(&prefs);
                            app.set_notice(quick_sidebar_notice(
                                true, v, app.get_lang_en()).into()); }
                            11 => { let v=!app.get_sidebar_playlist_left();
                            app.set_playlist_side_switch(true);
                            app.set_sidebar_playlist_left(v);
                            if let Some(f)=prefs.borrow_mut().field_mut(pandia_neuf::layout::sidebar_pref_id(pandia_neuf::layout::SidebarKind::PlaylistChapters)) { f.set_choice(if v {1} else {0}); }
                            save_prefs(&prefs);
                            // Notice du nouveau côté, lue
                            // aussi par Narrator (OSD live),
                            // playlist ouverte ou non.
                            app.set_notice(quick_sidebar_notice(
                                false, v, app.get_lang_en()).into()); }
                            _ => {} } }
                (2, 1) => { let mut q=quick.borrow_mut();
                            match idx { 0=>{ let all=pandia_neuf::panels::AspectRatio::ALL; let i=all.iter().position(|a| *a==q.aspect_ratio).unwrap_or(0); q.aspect_ratio=all[(i+1)%all.len()]; } 1=>{ q.rotation=q.rotation.cycle(); }
                                2=>{ let cur=q.speed(); { let v=if cur>=2.0 {0.5} else {cur*1.25}; q.set_speed(v); } }
                                3=>{ { let v=q.brightness()+10; q.set_brightness(v); }; } 4=>{ { let v=q.contrast()+10; q.set_contrast(v); }; }
                                5=>{ { let v=q.saturation()+10; q.set_saturation(v); }; } 6=>{ { let v=q.gamma()+10; q.set_gamma(v); }; }
                                7=>{ { let v=q.hue()+10; q.set_hue(v); }; } _=>{ q.reset_adjustments(); } }
                            let props=q.to_mpv_properties(); drop(q); if let Some(m)=player.borrow().as_ref() { for (k,v) in props { m.set_string(k,&v); } } }
                (2, 2) => {
                            // Égaliseur (2 préréglage, 3 bloc
                            // vertical inerte au clic de ligne,
                            // 4 réinitialiser) : clic = pas +1
                            // du préréglage ou réinitialisation,
                            // bandes par leurs colonnes.
                            if let Some((gains, notice)) =
                                equalizer_panel_action(&prefs, idx, 1, app.get_lang_en())
                            {
                                apply_equalizer_gains(
                                    &app, &prefs, &player_apply,
                                    state_panel.borrow().has_media,
                                    gains, notice, true);
                            } else {
                            let mut q=quick.borrow_mut();
                            match idx { 0=>{ { let v=pandia_neuf::panels::slider_quantize(q.audio_delay_secs()+0.1, pandia_neuf::panels::DELAY_MIN_SECS, pandia_neuf::panels::DELAY_MAX_SECS, pandia_neuf::panels::DELAY_DRAG_STEP_SECS); q.set_audio_delay_secs(v); }; } _=>{} }
                            let props=q.to_mpv_properties(); drop(q); if let Some(m)=player.borrow().as_ref() { for (k,v) in props { m.set_string(k,&v); } } } }
                (2, _) => { let mut q=quick.borrow_mut();
                            // Taille/délai/positions en
                            // curseurs (0, 1, 2 et 4,
                            // glisser/pas/SetValue par
                            // apply_quick_slider, clic de
                            // libellé = avancer d'un pas
                            // historique), réinitiali-
                            // sations 3 bas et 5 haut : même
                            // préférence que Réglages >
                            // Sous-titres, écrite tout de suite
                            // pour survivre à la fermeture.
                            let mut new_pos: Option<f64> = None;
                            let mut new_secondary_pos: Option<f64> = None;
                            match idx { 0=>{ { let v=pandia_neuf::panels::slider_quantize(q.sub_scale()*100.0+10.0, pandia_neuf::panels::SUB_SCALE_MIN_PERCENT, pandia_neuf::panels::SUB_SCALE_MAX_PERCENT, 1.0)/100.0; q.set_sub_scale(v); }; }
                                1=>{ { let v=pandia_neuf::panels::slider_quantize(q.sub_delay_secs()+0.1, pandia_neuf::panels::DELAY_MIN_SECS, pandia_neuf::panels::DELAY_MAX_SECS, pandia_neuf::panels::DELAY_DRAG_STEP_SECS); q.set_sub_delay_secs(v); }; }
                                2=>{ let v=pandia_neuf::panels::sub_pos_step(q.sub_pos(),1); new_pos=Some(q.set_sub_pos(v)); }
                                3=>{ new_pos=Some(q.set_sub_pos(pandia_neuf::panels::SUB_POS_DEFAULT)); }
                                4=>{ let v=pandia_neuf::panels::secondary_sub_pos_step(q.secondary_sub_pos(),1); new_secondary_pos=Some(q.set_secondary_sub_pos(v)); }
                                5=>{ new_secondary_pos=Some(q.set_secondary_sub_pos(pandia_neuf::panels::SECONDARY_SUB_POS_DEFAULT)); }
                                _=>{} }
                            let props=q.to_mpv_properties(); drop(q);
                            if let Some(pos)=new_pos {
                                if let Some(f)=prefs.borrow_mut().field_mut("subtitles.position") { f.set_number(pos); }
                                save_prefs(&prefs);
                                app.set_notice(if app.get_lang_en() {
                                    format!("Subtitle position: {} %", pos as i32)
                                } else {
                                    format!("Position des sous-titres : {} %", pos as i32)
                                }.into());
                            }
                            if let Some(pos)=new_secondary_pos {
                                if let Some(f)=prefs.borrow_mut().field_mut("subtitles.secondary_position") { f.set_number(pos); }
                                save_prefs(&prefs);
                                app.set_notice(if app.get_lang_en() {
                                    format!("Secondary subtitle position: {} %", pos as i32)
                                } else {
                                    format!("Position du sous-titre secondaire : {} %", pos as i32)
                                }.into());
                            }
                            if let Some(m)=player.borrow().as_ref() { for (k,v) in props { m.set_string(k,&v); } } }
                (1, 2) => { // Ouvrir une ligne désarme un
                            // « Tout effacer » en attente.
                            // Ligne affichée → entrée réelle ;
                            // en-tête de groupe = replier/déplier
                            // sans toucher à la lecture.
                            disarm_history_clear(&app, &history_clear_confirm);
                            match history_row_map.borrow().get(idx).cloned() {
                                Some(pandia_neuf::history::HistoryRow::Header { key, .. }) => {
                                    let mut collapsed =
                                        history_collapsed.borrow_mut();
                                    if let Some(pos) = collapsed
                                        .iter()
                                        .position(|k| *k == key)
                                    {
                                        collapsed.remove(pos);
                                    } else {
                                        collapsed.push(key);
                                    }
                                }
                                Some(pandia_neuf::history::HistoryRow::Entry { index }) => {
                                    // Clic (ou Entrée clavier,
                                    // même callback) : la ligne
                                    // devient la sélection
                                    // sidebar avant l'ouverture,
                                    // comme le clic playlist.
                                    history_sidebar_selection
                                        .borrow_mut()
                                        .select_display_row(
                                            &history.borrow().recents,
                                            &history_row_map.borrow(),
                                            idx,
                                        );
                                    let path = recent_path(
                                        &history.borrow(),
                                        Some(index));
                                    if let Some(path) = path {
                                        open_path(
                                            std::path::PathBuf::from(path));
                                    }
                                }
                                None => {}
                            } }
                _ => {}
            }
            refresh();
        });
    }
    {
        // Pas des curseurs et boutons −/+ du panneau
        // rapide (incrément/décrément Narrator, boutons du
        // préréglage égaliseur) : même application bornée
        // que le glisser (apply_quick_slider), pas du
        // domaine lu dans quick_slider_value. Callback
        // périmé d'un panneau fermé : rien.
        let weak = app.as_weak();
        let refresh = refresh_panel.clone();
        let prefs = prefs.clone();
        let quick_step = quick.clone();
        let player = player.clone();
        let state_step = state.clone();
        app.on_panel_step(move |panel, i, delta| {
            let Some(app) = weak.upgrade() else { return };
            if panel != 2 { return; }
            if !dual_panels(&app).is_open(panel) { return; }
            let idx = i.max(0) as usize;
            let tab = app.get_settings_tab();
            // Préréglage égaliseur : boutons −/+ seuls,
            // parcours des 22 préréglages comme avant.
            if tab == 2 && idx == 2 {
                if let Some((gains, notice)) =
                    equalizer_panel_action(&prefs, idx, delta.signum(), app.get_lang_en())
                {
                    apply_equalizer_gains(
                        &app, &prefs, &player,
                        state_step.borrow().has_media,
                        gains, notice, true);
                    refresh();
                }
                return;
            }
            if let Some((current, step)) =
                quick_slider_value(&prefs, &quick_step, tab, idx)
            {
                let value = current
                    + delta.signum() as f64 * step;
                if apply_quick_slider(
                    &app, &prefs, &quick_step, &player,
                    state_step.borrow().has_media,
                    tab, idx, value, true,
                ) {
                    refresh();
                }
            }
        });
    }
    {
        // Pose absolue d'un curseur du panneau rapide :
        // glisser (final faux, application directe sans
        // republication des lignes sous le pointeur ni
        // sauvegarde à chaque pas), relâchement et
        // annulation Échap (final vrai, sauvegarde et
        // republication), Narrator SetValue (final vrai).
        // Callback périmé d'un panneau fermé : rien.
        let weak = app.as_weak();
        let refresh = refresh_panel.clone();
        let prefs = prefs.clone();
        let quick_set = quick.clone();
        let player = player.clone();
        let state_set = state.clone();
        app.on_panel_set(move |panel, i, value, final_value| {
            let Some(app) = weak.upgrade() else { return };
            if panel != 2 { return; }
            if !dual_panels(&app).is_open(panel) { return; }
            let idx = i.max(0) as usize;
            let tab = app.get_settings_tab();
            if apply_quick_slider(
                &app, &prefs, &quick_set, &player,
                state_set.borrow().has_media,
                tab, idx, value as f64, final_value,
            ) && final_value
            {
                refresh();
            }
        });
    }
    {
        // Champ numérique noir d'un curseur du panneau
        // rapide : texte analysé par le modèle pur, puis
        // même pose bornée/quantifiée que le glisser.
        // Saisie invalide ou ligne hors curseur : notice
        // honnête et republication de la valeur réelle,
        // jamais un réglage inventé. Callback périmé
        // d'un panneau fermé : rien.
        let weak = app.as_weak();
        let refresh = refresh_panel.clone();
        let prefs = prefs.clone();
        let quick_text = quick.clone();
        let player = player.clone();
        let state_text = state.clone();
        app.on_panel_set_text(move |panel, i, text| {
            let Some(app) = weak.upgrade() else { return };
            if panel != 2 { return; }
            if !dual_panels(&app).is_open(panel) { return; }
            let idx = i.max(0) as usize;
            let tab = app.get_settings_tab();
            let applied = pandia_neuf::panels::parse_slider_input(&text)
                .is_some_and(|value| {
                    apply_quick_slider(
                        &app, &prefs, &quick_text, &player,
                        state_text.borrow().has_media,
                        tab, idx, value, true,
                    )
                });
            if !applied {
                app.set_notice(if app.get_lang_en() {
                    "Invalid value: nothing changed"
                } else {
                    "Valeur invalide : rien n'a changé"
                }.into());
            }
            refresh();
        });
    }
    {
        let weak=app.as_weak(); let prefs=prefs.clone(); let editing_field=editing_field.clone();
        let player=player.clone(); let osc_delay_ms=osc_delay_ms.clone(); let refresh=refresh_panel.clone();
        let shortcuts=shortcuts.clone();
        let weak_settings_window=settings_window.as_weak();
        let text_from_settings=text_edit_from_settings.clone();
        app.on_text_edit_accepted(move |text| {
            let id=editing_field.borrow().clone();
            if id.is_empty() { return; }
            if id=="lecture.aller_a" {
                // « Aller à… » : secondes ou mm:ss, validé par le
                // registre pur avant tout seek.
                match pandia_neuf::actions::parse_goto_time(&text) {
                    Some(at) => {
                        if let Some(m)=player.borrow().as_ref() {
                            m.command(&["seek", &format!("{at}"), "absolute"]);
                        }
                        if osd_settings(&prefs.borrow())
                            .should_show(pandia_neuf::osd_settings::OsdCategory::Seek) {
                            if let Some(app)=weak.upgrade() {
                                app.set_notice(if app.get_lang_en() {
                                    format!("Go to {}", pandia_neuf::fmt_time(at))
                                } else {
                                    format!("Aller à {}", pandia_neuf::fmt_time(at))
                                }.into());
                            }
                        }
                    }
                    None => if let Some(app)=weak.upgrade() {
                        app.set_notice(video_notice("Temps invalide : secondes ou mm:ss (ex. 1:30)", "Invalid time: seconds or mm:ss (e.g. 1:30)", app.get_lang_en()).into());
                    },
                }
                return;
            }
            if id.starts_with("shortcuts.") {
                // Raccourci personnalisé : validé (forme,
                // réservés menus, doublon avec les 7 autres)
                // avant sauvegarde ; refus = notice, rien
                // n'est écrit. Accepté = profil Personnalisé,
                // sinon le profil IINA/mpv l'écraserait.
                let en = weak.upgrade().map(|a| a.get_lang_en()).unwrap_or(false);
                let verdict = pandia_neuf::shortcuts::validate_spec_lang(&text, en).and_then(|binding| {
                    let pr=prefs.borrow();
                    let doublon = pandia_neuf::shortcuts::DEFAULTS.iter()
                        .filter(|(autre,_)| *autre != id)
                        .filter_map(|(autre,_)| pr.field(autre).and_then(|f| f.as_text()))
                        .filter_map(pandia_neuf::shortcuts::parse_binding)
                        .any(|autre| pandia_neuf::shortcuts::conflicts(&binding,&autre));
                    if doublon { Err(if en { "Shortcut already used by another action: choose another one" } else { "Raccourci déjà pris par une autre action : choisis-en un autre" }) }
                    else { Ok(binding) }
                });
                if let Err(message)=verdict {
                    if let Some(app)=weak.upgrade() { app.set_notice(message.into()); }
                    // Saisie venue des Réglages : rouvrir sa
                    // modale avec le message et la saisie,
                    // pour corriger sans tout retaper.
                    if text_from_settings.get() {
                        if let Some(window)=weak_settings_window.upgrade() {
                            window.set_text_edit_label(message.into());
                            window.set_text_edit_value(text.clone());
                            window.set_text_edit_open(true);
                            window.invoke_focus_text_edit();
                        }
                    }
                    refresh();
                    return;
                }
                text_from_settings.set(false);
                // Forme stockée canonique unique, quelle
                // que soit la langue de saisie.
                let stored = verdict.as_ref()
                    .map(pandia_neuf::shortcuts::canonical_spec)
                    .unwrap_or_else(|_| text.trim().to_string());
                { let mut pr=prefs.borrow_mut();
                  if let Some(f)=pr.field_mut(&id) { f.set_text(stored.clone()); }
                  if let Some(f)=pr.field_mut("shortcuts.profile") { f.set_choice(2); } }
                save_prefs(&prefs);
                if let Some(app)=weak.upgrade() {
                    apply_preferences(&app,&prefs,&player,&osc_delay_ms,&shortcuts);
                    app.set_notice(if en {
                        format!("Shortcut saved: {}",
                            pandia_neuf::shortcuts::display_spec(&stored, true))
                    } else {
                        format!("Raccourci enregistré : {}",
                            pandia_neuf::shortcuts::display_spec(&stored, false))
                    }.into());
                }
                refresh();
                return;
            }
            { let mut pr=prefs.borrow_mut(); if let Some(f)=pr.field_mut(&id) { f.set_text(text.to_string()); } }
            save_prefs(&prefs);
            if is_update_setting(&id) {
                if let Some(app)=weak.upgrade() { clear_network_pending(Some(&app)); }
            }
            if id=="utilities.export_folder" && !text.trim().is_empty() {
                let dir=std::path::PathBuf::from(text.trim());
                let _=std::fs::create_dir_all(&dir);
                let serialized = prefs.borrow().serialize();
                let content=format!("# Export Pandia neuf\n{}\n# Historique\n{}", serialized,
                    std::fs::read_to_string(pandia_neuf::history::History::file()).unwrap_or_default());
                match pandia_neuf::atomic_write::write_atomic(
                    &dir.join("pandia-neuf-export.txt"), content.as_bytes()) {
                    Ok(())=> if let Some(app)=weak.upgrade(){ app.set_notice(video_notice("Export écrit dans le dossier choisi", "Export written to the chosen folder", app.get_lang_en()).into()); },
                    Err(e)=> if let Some(app)=weak.upgrade(){ app.set_notice(if app.get_lang_en() {
                        format!("Export impossible: {e}")
                    } else {
                        format!("Export impossible : {e}")
                    }.into()); },
                }
            }
            if id=="general.screenshot_folder" && !text.trim().is_empty() { let _=std::fs::create_dir_all(text.trim()); }
            text_from_settings.set(false);
            if let Some(app)=weak.upgrade() { apply_preferences(&app,&prefs,&player,&osc_delay_ms,&shortcuts); }
            refresh();
        });
    }
    {
        // Annuler/Échap de la modale d'édition : rien
        // n'est enregistré en douce plus tard.
        let text_from_settings=text_edit_from_settings.clone();
        app.on_text_edit_cancelled(move || {
            text_from_settings.set(false);
        });
    }
    {
        let player=player.clone(); let prefs=prefs.clone(); let weak=app.as_weak();
        let act=move |which:&str, app:&App| {
            let choice=pref_choice(&prefs.borrow(),which);
            match choice { 0=>{ if which=="controls.double_click_action" { app.invoke_toggle_fullscreen(); } else if let Some(m)=player.borrow().as_ref(){m.command(&["cycle","pause"]);} }
                1=>{ if which=="controls.double_click_action" { if let Some(m)=player.borrow().as_ref(){m.command(&["cycle","pause"]);} } else { app.invoke_toggle_fullscreen(); } }
                _=>{} }
        };
        let act2=act.clone(); let weak2=weak.clone();
        app.on_video_click(move || { if let Some(app)=weak.upgrade(){ act("controls.click_action",&app);} });
        app.on_video_double_click(move || { if let Some(app)=weak2.upgrade(){ act2("controls.double_click_action",&app);} });
    }
    {
        let player=player.clone(); let prefs=prefs.clone(); let weak=app.as_weak(); let state=state.clone();
        app.on_video_scroll(move |delta| {
            let (gestures, sens, action) = {
                let pr=prefs.borrow();
                (pref_bool(&pr,"controls.gestures",true),
                 pref_num(&pr,"controls.scroll_sensitivity",1.0),
                 pref_choice(&pr,"controls.scroll_action"))
            };
            if !gestures { return; }
            match action {
                0=> if let Some(m)=player.borrow().as_ref(){ let d=delta as f64/20.0*sens; m.command(&["add","volume",&format!("{d}")]);
                    if let Some(app)=weak.upgrade(){ let (v,mu)={let mut st=state.borrow_mut();st.volume=(st.volume+d).clamp(0.0,max_volume(&prefs));(st.volume,st.muted)}; show_volume_osd(&app,&prefs,v,mu); } },
                1=> if let Some(m)=player.borrow().as_ref(){ m.command(&["seek",&format!("{}",delta as f64/20.0*sens),"relative"]); },
                _=>{}
            }
        });
    }
    {
        // Clic droit sur la vidéo ou l'état vide : même
        // liste plate que le bouton « Menu », ancrée au
        // point du clic. Garde pure
        // (context_menu::should_open_context) : aucune
        // modale ouverte, sinon rien ne se passe — jamais
        // une pause, jamais un empilement sur
        // corbeille/édition/adresse.
        // L'ouverture réutilise le gestionnaire de menu
        // (même contexte libmpv, même dispatch) via la
        // sentinelle.
        let weak = app.as_weak();
        let context_anchor = context_anchor.clone();
        app.on_video_context_menu(move |x, y| {
            let Some(app) = weak.upgrade() else { return };
            let modal_open = app.get_delete_open()
                || app.get_text_edit_open()
                || app.get_url_open();
            if !pandia_neuf::context_menu::should_open_context(
                modal_open)
            {
                return;
            }
            context_anchor.set(Some((x, y)));
            app.invoke_menu_family(
                pandia_neuf::context_menu::OPEN_CONTEXT_SENTINEL.into());
        });
    }
    {
        // Clic droit sur une ligne playlist/historique : menu
        // de ligne façon IINA, ancré au point du clic. Garde
        // pure (should_open_row_context) : sidebar playlist
        // ou historique et aucune modale ouverte, aucun média
        // exigé (historique sans média), jamais une
        // pause ni la lecture immédiate. L'identité de la
        // ligne est capturée ici, revérifiée à l'action ;
        // l'ouverture réutilise le gestionnaire de familles
        // via la sentinelle (instantané frais, familles pour
        // le survol de la barre).
        let weak = app.as_weak();
        let context_anchor = context_anchor.clone();
        let row_target = row_target.clone();
        let playlist = playlist.clone();
        let history = history.clone();
        let history_row_map = history_row_map.clone();
        let history_sidebar_selection =
            history_sidebar_selection.clone();
        let playlist_row_map_context = playlist_row_map.clone();
        let refresh_panel = refresh_panel.clone();
        app.on_row_context_menu(move |index, x, y| {
            let Some(app) = weak.upgrade() else { return };
            let modal_open = app.get_delete_open()
                || app.get_text_edit_open()
                || app.get_url_open();
            let Some(kind) =
                pandia_neuf::context_menu::should_open_row_context(
                    focused_panel(&app).0,
                    focused_panel(&app).1,
                    modal_open,
                )
            else {
                return;
            };
            let Ok(index) = usize::try_from(index) else { return };
            // Historique : ligne affichée → entrée réelle
            // (groupes/recherche) ; en-tête de groupe =
            // aucun menu de ligne.
            let index = if kind
                == pandia_neuf::context_menu::RowKind::History
            {
                match history_row_map.borrow().get(index) {
                    Some(
                        pandia_neuf::history::HistoryRow::Entry {
                            index,
                        },
                    ) => *index,
                    _ => return,
                }
            } else {
                // Playlist : ligne affichée → entrée
                // réelle (liste plate, recherche/filtre).
                match pandia_neuf::panels::playlist_entry_at_display(
                    &playlist_row_map_context.borrow(), index)
                {
                    Some(real) => real,
                    None => return,
                }
            };
            let snapshot = row_snapshot(
                kind,
                &playlist.borrow(),
                &history.borrow(),
            );
            let Some(identity) = snapshot.get(index).cloned() else {
                return;
            };
            // Convention Windows : clic droit sur une
            // ligne non sélectionnée la sélectionne seule
            // avant le menu ; sur une sélectionnée, toute
            // la sélection est conservée (Retirer les N).
            if kind == pandia_neuf::context_menu::RowKind::Playlist
                && !playlist.borrow().is_selected(index)
            {
                playlist.borrow_mut().select_click(index, false, false);
                refresh_panel();
            }
            // Même convention en sidebar historique (clic
            // droit ou Maj+F10 sur la sélection) : la ligne
            // visée devient la sélection bleue sous le
            // menu. `index` y est déjà l'entrée réelle ;
            // la ligne affichée se retrouve par la carte.
            if kind == pandia_neuf::context_menu::RowKind::History {
                if let Some(row) = pandia_neuf::history::display_row(
                    &history_row_map.borrow(), index)
                {
                    history_sidebar_selection.borrow_mut()
                        .select_display_row(
                            &history.borrow().recents,
                            &history_row_map.borrow(),
                            row,
                        );
                    refresh_panel();
                }
            }
            // Sous-titres de la ligne capturés ici, une
            // seule fois (scan local borné, jamais flux ni
            // réseau) : le refresh du menu réutilise la
            // capture, le dispatch la revérifie.
            let subtitles = if kind
                == pandia_neuf::context_menu::RowKind::Playlist
            {
                let missing = playlist.borrow().items()
                    .get(index)
                    .is_some_and(|item| item.missing);
                capture_row_subtitles(&identity, missing)
            } else {
                pandia_neuf::context_menu::RowSubtitles::default()
            };
            *row_target.borrow_mut() =
                Some(pandia_neuf::context_menu::RowTarget {
                    kind,
                    index,
                    identity,
                    snapshot,
                    subtitles,
                });
            context_anchor.set(Some((x, y)));
            app.invoke_menu_family(
                pandia_neuf::context_menu::OPEN_ROW_CONTEXT_SENTINEL
                    .into());
        });
    }
    {
        // Clic sur le panda/titre fin : menu chemin façon
        // IINA, ancré sous le titre. Garde pure
        // (should_open_title_path) : média en cours, chemin
        // connu, aucune modale ouverte ; jamais une pause.
        // L'identité du média est capturée ici (relatif
        // rattaché au dossier de lancement), revérifiée à
        // l'action ; l'ouverture réutilise le gestionnaire
        // de familles via la sentinelle.
        let weak = app.as_weak();
        let context_anchor = context_anchor.clone();
        let title_target = title_target.clone();
        let current_path = current_path.clone();
        app.on_title_path_menu(move |x, _y| {
            let Some(app) = weak.upgrade() else { return };
            let modal_open = app.get_delete_open()
                || app.get_text_edit_open()
                || app.get_url_open();
            let identity =
                resolve_title_identity(&current_path.borrow());
            if !pandia_neuf::context_menu::should_open_title_path(
                app.get_has_media(), modal_open, &identity)
            {
                return;
            }
            let Some(target) =
                pandia_neuf::context_menu::title_path_target_lang(&identity, app.get_lang_en())
            else {
                app.set_notice(if app.get_lang_en() {
                    "Media path cannot be shown".into()
                } else {
                    "Chemin du média non affichable".into()
                });
                return;
            };
            *title_target.borrow_mut() = Some(target);
            // Sous la barre de titre fine (40 × k), au point
            // du clic borné dans la fenêtre à la publication.
            context_anchor.set(Some((x, 44.0 * app.get_k())));
            app.invoke_menu_family(
                pandia_neuf::context_menu::OPEN_TITLE_PATH_SENTINEL
                    .into());
        });
    }
    // Menus : famille -> panneau + cascade (menu_nav.rs)
    {
        let weak = app.as_weak(); let state = state.clone(); let history = history.clone();
        let playlist = playlist.clone();
        let player = player.clone(); let menu_context = menu_context.clone();
        let prefs = prefs.clone();
        let always_on_top = always_on_top.clone();
        let music_menu = music_mode.clone();
        let menu_nav = menu_nav.clone(); let menu_scroll = menu_scroll.clone();
        let current_path_menu = current_path.clone();
        let context_anchor_menu = context_anchor.clone();
        let row_target_menu = row_target.clone();
        let title_target_menu = title_target.clone();
        app.on_menu_family(move |fam| {
            let Some(app) = weak.upgrade() else { return };
            // Menu unique déjà ouvert : recliquer le bouton
            // « Menu » ferme. Exceptions : la sentinelle du
            // clic droit reconstruit toujours la même liste
            // fraîche au nouveau point (déplacement du
            // menu), et depuis le clic droit, survoler le
            // bouton « Menu » bascule sur la même liste
            // ancrée en haut sans jamais fermer.
            let open_context =
                fam.as_str() == pandia_neuf::context_menu::OPEN_CONTEXT_SENTINEL;
            let open_row_context = fam.as_str()
                == pandia_neuf::context_menu::OPEN_ROW_CONTEXT_SENTINEL;
            let open_title_context = fam.as_str()
                == pandia_neuf::context_menu::OPEN_TITLE_PATH_SENTINEL;
            let switched = if open_context || open_row_context
                || open_title_context {
                None
            } else {
                let mut slot = menu_nav.borrow_mut();
                match slot.as_mut() {
                    Some(nav) if !nav.is_context()
                        && nav.family_label() == fam.as_str() => {
                        *slot = None;
                        Some(None)
                    }
                    Some(nav) => {
                        nav.switch_to_label(&fam, false);
                        Some(Some(menu_view(nav)))
                    }
                    None => None,
                }
            };
            if let Some(view) = switched {
                publish_menu(&app, view, menu_scroll.get());
                return;
            }
            // Instantané d'état, emprunt relâché avant libmpv.
            let (s_has_media, s_paused) = {
                let s = state.borrow();
                (s.has_media, s.paused)
            };
            // Contexte réel depuis libmpv, au plus juste
            // pour le menu plat : pistes de sous-titres
            // (libellés réels langue + titre, sélection
            // principale et secondaire) et coches boucle
            // A-B / affichage des sous-titres. Rien d'autre
            // n'est relu : les anciennes coches des menus
            // par familles (format, rotation, miroirs,
            // délais, périphériques…) sont purgées avec
            // leurs champs de contexte.
            let mut st = 0usize;
            let mut cs = None;
            let mut sub_labels: Vec<Option<String>> = Vec::new();
            let (mut hide_subs, mut loop_ab, mut hide_secondary) =
                (false, false, false);
            let mut secondary_idx = None;
            let mut sub_ids: Vec<i64> = Vec::new();
            if let Some(m) = player.borrow().as_ref() {
                // Bornes de bon sens : un compteur aberrant
                // de libmpv ne doit pas figer le menu.
                let n = m.get_i64("track-list/count")
                    .unwrap_or(0).clamp(0, 512);
                for i in 0..n {
                    let ty = m.get_string(
                        &format!("track-list/{i}/type"))
                        .unwrap_or_default();
                    if ty != "sub" { continue; }
                    let sel = m.get_string(
                        &format!("track-list/{i}/selected"))
                        .as_deref() == Some("yes");
                    let lang = m.get_string(
                        &format!("track-list/{i}/lang"));
                    // Titre de piste, sinon nom propre du
                    // fichier externe ajouté.
                    let title = m.get_string(
                        &format!("track-list/{i}/title"))
                        .filter(|t| !t.trim().is_empty())
                        .or_else(|| m.get_string(&format!(
                            "track-list/{i}/external-filename"))
                            .and_then(|f| pandia_neuf::menus::file_menu_label(&f)));
                    let label = pandia_neuf::menus::track_menu_label_lang(
                        lang.as_deref(), title.as_deref(),
                        app.get_lang_en());
                    if sel { cs = Some(st); }
                    st += 1;
                    sub_labels.push(label);
                    sub_ids.push(m.get_i64(
                        &format!("track-list/{i}/id"))
                        .unwrap_or(0));
                }
                hide_subs = m.get_string("sub-visibility")
                    .as_deref() != Some("yes");
                loop_ab = m.get_string("ab-loop-a")
                    .is_some_and(|v| v != "no" && !v.is_empty());
                hide_secondary = m.get_string(
                    "secondary-sub-visibility")
                    .is_some_and(|v| v != "yes");
                secondary_idx = m.get_string("secondary-sid")
                    .and_then(|v| v.parse::<i64>().ok())
                    .and_then(|id| sub_ids.iter().position(
                        |candidate| *candidate == id));
            }
            // Récents : titre réel ou nom de fichier
            // propre ; compteur dérivé des libellés pour
            // rester aligné par index.
            let recent_labels: Vec<Option<String>> =
                history.borrow().recents.iter()
                    .map(|r| pandia_neuf::menus::media_menu_label(
                        &r.path, Some(&r.title)))
                    .collect();
            let ctx = pandia_neuf::menus::MenuContext {
                has_media: s_has_media,
                paused: s_paused,
                fullscreen: app.window().is_fullscreen(),
                playlist_tab_open: app.get_playlist_open()
                    && app.get_playlist_tab() == 0,
                quick_settings_open:
                    app.get_settings_panel() == 2,
                mini: music_menu.borrow().is_mini(),
                music_mode: music_menu.borrow().is_active(),
                loop_ab,
                always_on_top: always_on_top.get(),
                hide_subtitles: hide_subs,
                hide_secondary_subtitles: hide_secondary,
                recent_count: recent_labels.len(),
                subtitle_track_count: st,
                recent_labels,
                subtitle_track_labels: sub_labels,
                current_subtitle_track: cs,
                current_secondary_subtitle_track: secondary_idx,
                inspector_open: app.get_inspector_open(),
                lang_en: app.get_lang_en(),
            };
            // Bornes des ids dynamiques au moment du dispatch.
            *menu_context.borrow_mut() = ctx.clone();
            // Menu unique plat façon Nami : le bouton
            // « Menu » et le clic droit affichent la même
            // liste, seul l'identifiant interne et l'ancre
            // distinguent le clic droit.
            let mut menus = pandia_neuf::menus::build_menus(&ctx);
            let context_menu = if open_context {
                Some(pandia_neuf::context_menu::context_menu_from_menus(&menus))
            } else { None };
            if open_row_context {
                // Menu de ligne composé depuis la cible
                // capturée au clic droit, revérifiée ici
                // (panneau, identité, bornes fraîches) : cible
                // périmée = aucun menu plutôt qu'un menu sur
                // la mauvaise ligne. Familles fraîches
                // incluses : survoler la barre bascule dessus.
                let target = row_target_menu.borrow().clone();
                let row = target.as_ref().and_then(|target| {
                    let current = row_snapshot(
                        target.kind,
                        &playlist.borrow(),
                        &history.borrow(),
                    );
                    if !target.still_valid(
                        dual_panels(&app),
                        app.get_playlist_tab(),
                        &current,
                    ) {
                        return None;
                    }
                    let (count, current, missing, trash_enabled, is_stream,
                         play_next_selected, browser_enabled) = match target.kind {
                        pandia_neuf::context_menu::RowKind::Playlist => {
                            let pl = playlist.borrow();
                            let item = pl.items().get(target.index);
                            let path = item.map(|i| {
                                i.path.to_string_lossy().into_owned()
                            });
                            (pl.len(), pl.current_index(),
                             item.is_some_and(|i| i.missing),
                             path.as_deref().is_some_and(|path| {
                                 pandia_neuf::trash::history_trash_enabled(path)
                             }),
                             path.as_deref().is_some_and(
                                 pandia_neuf::launch::is_stream_url),
                             if pl.is_selected(target.index)
                                 && pl.selected_count() > 1
                             {
                                 pl.play_next_selected_state()
                             } else {
                                 None
                             },
                             path.as_deref().is_some_and(
                                 pandia_neuf::launch::is_browser_url))
                        }
                        pandia_neuf::context_menu::RowKind::History => {
                            let history = history.borrow();
                            let entry = history.recents
                                .get(target.index);
                            let enabled = entry
                                .is_some_and(|entry| {
                                    pandia_neuf::trash::history_trash_enabled(&entry.path)
                                });
                            let path = entry
                                .map(|entry| entry.path.as_str());
                            (history.recents.len(), None, false, enabled,
                             path.is_some_and(
                                 pandia_neuf::launch::is_stream_url),
                             None,
                             path.is_some_and(
                                 pandia_neuf::launch::is_browser_url))
                        }
                    };
                    pandia_neuf::context_menu::row_menu_lang(
                        target.kind,
                        target.index,
                        count,
                        current,
                        missing,
                        playlist.borrow().selected_count(),
                        playlist.borrow().can_move_selection(true),
                        playlist.borrow().can_move_selection(false),
                        trash_enabled,
                        is_stream,
                        play_next_selected,
                        browser_enabled,
                        &target.subtitles,
                        target.kind
                            == pandia_neuf::context_menu::RowKind::Playlist
                            && playlist.borrow().items()
                                .get(target.index)
                                .is_some_and(|item| {
                                    pandia_neuf::panels::playlist_is_favorite(
                                        &prefs.borrow()
                                            .playlist_favorites,
                                        item)
                                }),
                        app.get_lang_en(),
                    )
                });
                let Some(row) = row else {
                    *menu_nav.borrow_mut() = None;
                    publish_menu(&app, None, 0.0);
                    return;
                };
                menus.push(row);
                let anchor = context_anchor_menu.take().unwrap_or_else(|| {
                    let size = app.window().size();
                    let scale = app.window().scale_factor().max(0.1);
                    (size.width as f32 / scale / 2.0,
                     size.height as f32 / scale / 2.0)
                });
                let view = {
                    let nav =
                        pandia_neuf::menu_nav::MenuNav::open_row_context(
                            menus, anchor);
                    let view = nav.as_ref().map(menu_view);
                    *menu_nav.borrow_mut() = nav;
                    view
                };
                menu_scroll.set(0.0);
                publish_menu(&app, view, 0.0);
            } else if open_title_context {
                // Menu chemin composé depuis la cible
                // capturée au clic titre, revérifiée ici
                // contre le média courant : média changé =
                // aucun menu plutôt qu'un menu sur l'ancien
                // fichier. Familles fraîches incluses :
                // survoler la barre bascule dessus.
                let target = title_target_menu.borrow().clone();
                let current = resolve_title_identity(
                    &current_path_menu.borrow());
                let Some(menu) = target.as_ref()
                    .filter(|target| target.still_valid(&current))
                    .map(|target| {
                        pandia_neuf::context_menu::title_path_menu_lang(
                            target, app.get_lang_en())
                    })
                else {
                    *menu_nav.borrow_mut() = None;
                    publish_menu(&app, None, 0.0);
                    return;
                };
                menus.push(menu);
                let anchor = context_anchor_menu.take().unwrap_or_else(|| {
                    (12.0 * app.get_k(), 44.0 * app.get_k())
                });
                let view = {
                    let nav =
                        pandia_neuf::menu_nav::MenuNav::open_title_context(
                            menus, anchor);
                    let view = nav.as_ref().map(menu_view);
                    *menu_nav.borrow_mut() = nav;
                    view
                };
                menu_scroll.set(0.0);
                publish_menu(&app, view, 0.0);
            } else if open_context {
                // Menu contextuel composé depuis ce même
                // instantané (coches/grisés/pistes réels),
                // ancré au point du clic droit consommé ici ;
                // sans ancre (appel incohérent), centre de la
                // fenêtre plutôt qu'un panneau perdu.
                menus.push(context_menu.expect("menu contextuel composé"));
                let anchor = context_anchor_menu.take().unwrap_or_else(|| {
                    let size = app.window().size();
                    let scale = app.window().scale_factor().max(0.1);
                    (size.width as f32 / scale / 2.0,
                     size.height as f32 / scale / 2.0)
                });
                let view = {
                    let nav = pandia_neuf::menu_nav::MenuNav::open_context(
                        menus, anchor);
                    let view = nav.as_ref().map(menu_view);
                    *menu_nav.borrow_mut() = nav;
                    view
                };
                menu_scroll.set(0.0);
                publish_menu(&app, view, 0.0);
            } else if let Some(family) =
                menus.iter().position(|m| m.label == fam.as_str())
            {
                let view = {
                    let nav = pandia_neuf::menu_nav::MenuNav::open(menus, family);
                    let view = nav.as_ref().map(menu_view);
                    *menu_nav.borrow_mut() = nav;
                    view
                };
                menu_scroll.set(0.0);
                publish_menu(&app, view, 0.0);
            }
        });
    }
    // Dispatch des menus par le registre pur (actions.rs) :
    // zéro action morte. Une feuille activable est branchée
    // ci-dessous ou dynamique validée ; une entrée grisée
    // affiche sa raison ; un id inconnu est une erreur dite,
    // jamais un fallback mort. Partagé entre clic et Entrée
    // au clavier : les deux valident le même id.
    // Veille inhibée pendant la lecture (power.rs) :
    // garde du thread d'interface, synchronisée par la
    // minuterie média plus bas, relâchée à la fermeture.
    let wake = Rc::new(RefCell::new(
        pandia_neuf::power::WakeGuard::new()));
    // Coller façon IINA (clipboard.rs) : fichiers copiés
    // dans l'Explorateur, chemins ou adresse copiés en
    // texte, ouverts par le même chemin qu'un dépôt.
    // Lecture ET analyse hors thread interface
    // (presse-papiers tenu par un autre programme, outil
    // Unix lent, sonde d'existence d'un dossier réseau),
    // résultat repris par minuterie sur le thread
    // interface, état des modales revérifié à l'arrivée :
    // un collage ne change jamais le média sous une
    // édition ouverte entre-temps.
    enum PasteOutcome {
        Items(Vec<String>, usize),
        Nothing,
        Empty,
        Unavailable,
    }
    let (paste_tx, paste_rx) =
        std::sync::mpsc::channel::<PasteOutcome>();
    let _paste_timer = {
        let weak = app.as_weak();
        let open_launch_items = open_launch_items.clone();
        let player = player.clone();
        let track_store = track_store.clone();
        let current_path = current_path.clone();
        let pending_drop_subtitles = pending_drop_subtitles.clone();
        let timer = Rc::new(slint::Timer::default());
        timer.start(
            slint::TimerMode::Repeated,
            std::time::Duration::from_millis(50),
            move || {
                while let Ok(outcome) = paste_rx.try_recv() {
                    let Some(app) = weak.upgrade() else { return };
                    let en = app.get_lang_en();
                    match outcome {
                        PasteOutcome::Items(items, ignored) => {
                            open_dropped_or_pasted(
                                &app, items, ignored, "ce collage",
                                &open_launch_items, &player,
                                &track_store, &current_path,
                                &pending_drop_subtitles);
                        }
                        PasteOutcome::Nothing => {
                            app.set_notice(if en {
                                "Nothing openable in the clipboard (no film, no address)".into()
                            } else {
                                "Rien d'ouvrable dans le presse-papiers (ni film, ni adresse)".into()
                            });
                        }
                        PasteOutcome::Empty => {
                            app.set_notice(if en {
                                "Clipboard is empty: nothing to paste".into()
                            } else {
                                "Presse-papiers vide : rien à coller".into()
                            });
                        }
                        PasteOutcome::Unavailable => {
                            app.set_notice(if en {
                                "Clipboard unreadable right now".into()
                            } else {
                                "Presse-papiers illisible pour le moment".into()
                            });
                        }
                    }
                }
            },
        );
        timer
    };
    let paste_clipboard: Rc<dyn Fn()> = {
        let weak = app.as_weak();
        Rc::new(move || {
            if let Some(app) = weak.upgrade() {
                if modal_state(&app).blocks_drop() {
                    app.set_notice(video_notice(
                        "Fermez d'abord la fenêtre ouverte pour coller",
                        "Close the open window first to paste",
                        app.get_lang_en()).into());
                    return;
                }
            }
            let tx = paste_tx.clone();
            std::thread::spawn(move || {
                use pandia_neuf::clipboard::ClipboardContent;
                let outcome = match pandia_neuf::clipboard::read_clipboard() {
                    ClipboardContent::Files(files, ignored) => {
                        PasteOutcome::Items(files, ignored)
                    }
                    ClipboardContent::Text(text) => {
                        let base = std::env::current_dir()
                            .unwrap_or_default();
                        let parsed =
                            pandia_neuf::clipboard::parse_pasted_text(
                                &text, &base,
                                |p| std::path::Path::new(p).exists(),
                                |p| std::path::Path::new(p).is_dir());
                        if parsed.items.is_empty() {
                            PasteOutcome::Nothing
                        } else {
                            PasteOutcome::Items(parsed.items, parsed.ignored)
                        }
                    }
                    ClipboardContent::Empty => PasteOutcome::Empty,
                    ClipboardContent::Unavailable => {
                        PasteOutcome::Unavailable
                    }
                };
                let _ = tx.send(outcome);
            });
        })
    };

    let dispatch_menu: Rc<dyn Fn(String)> = {
        let weak = app.as_weak();
        let player = player.clone(); let refresh = refresh_panel.clone();
        let history = history.clone(); let open_path = open_path.clone();
        let playlist = playlist.clone(); let current_path = current_path.clone();
        let prefs = prefs.clone(); let state = state.clone();
        let menu_context = menu_context.clone();
        let track_store = track_store.clone();
        let always_on_top = always_on_top.clone();
        let music_dispatch = music_mode.clone();
        let aspect_lock_dispatch = aspect_lock.clone();
        let history_clear_confirm = history_clear_confirm.clone();
        let open_settings_window = open_settings_window.clone();
        let toggle_inspector_window =
            toggle_inspector_window.clone();
        let history_searches = history_searches.clone();
        let screenshot_generation_dispatch =
            screenshot_generation.clone();
        let screenshot_tx_dispatch = screenshot_tx.clone();
        Rc::new(move |id: String| {
            let Some(app) = weak.upgrade() else { return };
            use pandia_neuf::actions::{
                classify_menu_id, validate_dynamic, DynamicMenuKind,
                DynamicParam, MenuActionClass, MenuCounts,
            };
            let cmd = |args: &[&str]| -> i32 {
                match player.borrow().as_ref() {
                    Some(m) => m.command(args),
                    None => -1,
                }
            };
            match classify_menu_id(&id) {
                None => {
                    app.set_notice(if app.get_lang_en() {
                        format!("Unknown menu entry: {id}")
                    } else {
                        format!("Entrée de menu inconnue : {id}")
                    }.into());
                }
                Some(MenuActionClass::Grisee(raison)) => {
                    app.set_notice(raison.into());
                }
                Some(MenuActionClass::ParentCascade) => {}
                Some(MenuActionClass::Dynamique(_)) => {
                    let counts = MenuCounts::from_context(&menu_context.borrow());
                    match validate_dynamic(&id, &counts) {
                        Err(raison) => app.set_notice(raison.into()),
                        Ok((kind, param)) => match (kind, param) {
                            (DynamicMenuKind::Recent, DynamicParam::Index(n)) => {
                                let path = recent_path(&history.borrow(), Some(n - 1));
                                match path {
                                    Some(path) => open_path(std::path::PathBuf::from(path)),
                                    None => app.set_notice(
                                        video_notice("Entrée hors de la liste actuelle", "Entry outside the current list", app.get_lang_en()).into()),
                                }
                            }
                            (DynamicMenuKind::PisteSousTitres, DynamicParam::Index(n)) => {
                                select_track_menu(&player, &track_store, &current_path,
                                    TrackKind::Subtitle, n);
                            }
                            (DynamicMenuKind::PisteSecondaire, DynamicParam::Index(n)) => {
                                select_track_menu(&player, &track_store, &current_path,
                                    TrackKind::SecondarySubtitle, n);
                            }
                        },
                    }
                }
                Some(MenuActionClass::Branchee) => match id.as_str() {
                    "pandia.mises_a_jour" => {
                        check_updates_manually(&app, &prefs);
                    }
                    "pandia.preferences" => {
                        open_settings_window(0);
                    }
                    // Raccourcis clavier façon Nami : page
                    // Raccourcis des Réglages (index 7,
                    // panels.rs), même fenêtre séparée.
                    "pandia.raccourcis" => {
                        open_settings_window(7);
                    }
                    // Réglages rapides façon Nami : même
                    // bascule que l'outil OSC « quick ».
                    "panneau.reglages_rapides" => {
                        app.invoke_tool_clicked("quick".into());
                    }
                    "fichier.ouvrir" => app.invoke_open_file(),
                    "fichier.ouvrir_nouvelle_fenetre" => pick_and_spawn_new_window(&app),
                    "fichier.ouvrir_url" => {
                        app.set_url_open(true);
                    }
                    "fichier.recent.vider" => {
                        disarm_history_clear(&app, &history_clear_confirm);
                        let snapshot = {
                            let mut h = history.borrow_mut();
                            h.clear();
                            h.clone()
                        };
                        let hist_ok = snapshot
                            .save_to(&pandia_neuf::history::History::file());
                        let cleared = {
                            let mut store = track_store.borrow_mut();
                            store.clear();
                            store.clone()
                        };
                        let tracks_ok = cleared.save_to(&TrackChoices::file());
                        // Recherches récentes : même geste
                        // de vie privée, effacées avec les
                        // récents (fichier séparé).
                        let searches_snapshot = {
                            let mut searches =
                                history_searches.borrow_mut();
                            searches.clear();
                            searches.clone()
                        };
                        let searches_ok = searches_snapshot.save_to(
                            &pandia_neuf::history::RecentSearches::file());
                        refresh();
                        if hist_ok.is_ok() && tracks_ok.is_ok()
                            && searches_ok.is_ok()
                        {
                            app.set_notice(video_notice("Récents vidés", "Recents cleared", app.get_lang_en()).into());
                        } else {
                            eprintln!("[pandia-neuf] vidage récents : {hist_ok:?} / {tracks_ok:?}");
                            app.set_notice(video_notice("Récents vidés à l'écran, sauvegarde en échec", "Recents cleared on screen, saving failed", app.get_lang_en()).into());
                        }
                    }
                    "fichier.fermer" => {
                        cmd(&["stop"]);
                        state.borrow_mut().close_media();
                        current_path.borrow_mut().clear();
                        app.set_has_media(false);
                        app.set_audio_only(false);
                                close_all_panels(&app);
                        let transition = music_dispatch.borrow_mut().on_close();
                        apply_music_transition(
                            &app, &music_dispatch, transition,
                            always_on_top.get(), &aspect_lock_dispatch);
                    }
                    // Lecture
                    "lecture.pause" => { cmd(&["cycle", "pause"]); }
                    "lecture.favori" => {
                        // Média en cours : même empreinte
                        // que l'étoile playlist, adresse
                        // adresse jamais écrite, plafond dit.
                        let cur = current_path.borrow().clone();
                        if !app.get_has_media() || cur.trim().is_empty() {
                            app.set_notice(video_notice(
                                "Aucun média en cours à mettre en favori.",
                                "No current media to favorite.",
                                app.get_lang_en()).into());
                        } else {
                            match pandia_neuf::panels::toggle_path_favorite(
                                &mut prefs.borrow_mut().playlist_favorites,
                                std::path::Path::new(&cur)) {
                                Some(added) => {
                                    save_prefs(&prefs);
                                    app.set_notice(video_notice(
                                        if added { "Ajouté aux favoris." } else { "Retiré des favoris." },
                                        if added { "Added to Favorites." } else { "Removed from Favorites." },
                                        app.get_lang_en()).into());
                                    refresh();
                                }
                                None => app.set_notice(video_notice(
                                    "Favoris pleins : retire un favori avant d'en ajouter un autre.",
                                    "Favorites are full: remove a favorite before adding another.",
                                    app.get_lang_en()).into()),
                            }
                        }
                    }
                    "lecture.avancer_5s" => { cmd(&["seek", "5", "relative"]); }
                    "lecture.reculer_5s" => { cmd(&["seek", "-5", "relative"]); }
                    "lecture.image_suivante" => { cmd(&["frame-step"]); }
                    "lecture.image_precedente" => { cmd(&["frame-back-step"]); }
                    "lecture.capture" => {
                        if player.borrow().is_none() {
                            app.set_notice(video_notice("libmpv indisponible : capture impossible", "libmpv unavailable: screenshot impossible", app.get_lang_en()).into());
                        } else {
                            take_screenshot(
                                &app,
                                &prefs,
                                &screenshot_generation_dispatch,
                                &screenshot_tx_dispatch,
                            );
                        }
                    }
                    "lecture.boucle_ab" => { cmd(&["ab-loop"]); }
                    "lecture.panneau_playlist" => {
                        // Playlist façon Nami : bascule,
                        // même geste que l'outil OSC
                        // (synchronisation musique comprise).
                        app.invoke_tool_clicked("playlist".into());
                    }
                    "lecture.fichier_suivant" => {
                        play_playlist_step(&app, &player, &playlist, true);
                    }
                    "lecture.fichier_precedent" => {
                        play_playlist_step(&app, &player, &playlist, false);
                    }
                    "video.plein_ecran" => app.invoke_toggle_fullscreen(),
                    "video.flotter" => {
                        let forced = {
                            let music = music_dispatch.borrow();
                            music.is_active() || music.is_mini()
                        };
                        toggle_user_always_on_top(
                            &app, &always_on_top, forced);
                    }
                    "sous_titres.piste.aucune" => {
                        if cmd(&["set", "sid", "no"]) >= 0 {
                            save_track_choice(&track_store,
                                &current_path.borrow().clone(), TrackKind::Subtitle, None);
                        }
                    }
                    "sous_titres.masquer" => { cmd(&["cycle", "sub-visibility"]); }
                    "sous_titres.secondaire.aucune" => {
                        if cmd(&["set", "secondary-sid", "no"]) >= 0 {
                            save_track_choice(&track_store,
                                &current_path.borrow().clone(),
                                TrackKind::SecondarySubtitle, None);
                        }
                    }
                    "sous_titres.masquer_secondaire" => {
                        cmd(&["cycle", "secondary-sub-visibility"]);
                    }
                    "sous_titres.ajouter_fichier" => {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter(if app.get_lang_en() { "Subtitles" } else { "Sous-titres" }, &["srt", "ass", "ssa", "vtt", "sub"])
                            .pick_file()
                        {
                            if player.borrow().is_none() {
                                app.set_notice(video_notice("libmpv indisponible", "libmpv unavailable", app.get_lang_en()).into());
                            } else if cmd(&["sub-add",
                                            &path.to_string_lossy(), "select"]) < 0 {
                                app.set_notice(video_notice("Fichier de sous-titres refusé", "Subtitle file rejected", app.get_lang_en()).into());
                            } else {
                                if let Some(m) = player.borrow().as_ref() {
                                    capture_selected_track(m, &track_store,
                                        &current_path.borrow().clone(), TrackKind::Subtitle);
                                }
                                app.set_notice(video_notice("Sous-titres ajoutés", "Subtitles added", app.get_lang_en()).into());
                            }
                        }
                    }
                    "fenetre.mini" => app.invoke_tool_clicked("pip".into()),
                    "fenetre.inspecteur" => toggle_inspector_window(),
                    // Registre et dispatch ont divergé : dit, pas simulé.
                    _ => app.set_notice(if app.get_lang_en() {
                        format!("Wired action without dispatch: {id}")
                    } else {
                        format!("Action branchée sans dispatch : {id}")
                    }.into()),
                },
            }
        })
    };

    // Confirmation corbeille : annulation sans aucun effet
    // (le candidat figé est simplement oublié, la lecture
    // n'a jamais été touchée).
    {
        let pending_delete = pending_delete.clone();
        app.on_delete_cancelled(move || {
            *pending_delete.borrow_mut() = None;
        });
    }
    // Clavier de la confirmation (logique pure trash.rs) :
    // l'interface nomme la touche, ici on applique l'état
    // et on republie le focus pour l'anneau monochrome. Rendu :
    // 0 rester ouvert, 1 annuler, 2 confirmer — la fermeture
    // et les callbacks annulé/confirmé restent côté
    // interface, comme pour le clic (inchangé).
    {
        let weak = app.as_weak();
        let delete_confirm = delete_confirm.clone();
        app.on_delete_key(move |name, shift, modified| {
            let Some(app) = weak.upgrade() else { return 0 };
            if !app.get_delete_open() {
                return 0;
            }
            use pandia_neuf::trash::{
                DeleteConfirmKey, DeleteConfirmOutcome,
            };
            let mut confirm = delete_confirm.get();
            let outcome = confirm.handle_key(DeleteConfirmKey::from_name(
                &name, shift, modified,
            ));
            delete_confirm.set(confirm);
            app.set_delete_focus_trash(confirm.trash_focused());
            match outcome {
                DeleteConfirmOutcome::None => 0,
                DeleteConfirmOutcome::Cancel => 1,
                DeleteConfirmOutcome::Confirm => 2,
            }
        });
    }
    {
        let weak = app.as_weak();
        let player = player.clone(); let state = state.clone();
        let playlist = playlist.clone(); let history = history.clone();
        let current_path = current_path.clone(); let track_store = track_store.clone();
        let chapters = chapters.clone(); let refresh = refresh_panel.clone();
        let pending_delete = pending_delete.clone();
        let pending_resume = pending_resume.clone();
        let pending_notice = pending_notice.clone();
        let pending_drop_subtitles = pending_drop_subtitles.clone();
        let music_trash = music_mode.clone();
        let always_on_top_trash = always_on_top.clone();
        let aspect_lock_trash = aspect_lock.clone();
        app.on_delete_confirmed(move || {
            let Some(app) = weak.upgrade() else { return };
            let Some((candidate, identity, from_history)) =
                pending_delete.borrow_mut().take() else { return };
            use pandia_neuf::trash::{
                eligibility, file_facts, move_to_trash_verified_lang,
                TrashError,
            };
            let lang_en = app.get_lang_en();
            // Revérification complète : le fichier en cours a
            // pu changer pendant la confirmation (fin du film,
            // dépôt…) — dans ce cas on annule, on ne supprime
            // jamais un autre fichier que celui nommé.
            let cur = current_path.borrow().clone();
            let is_current = !cur.is_empty()
                && pandia_neuf::launch::dedup_key(&cur)
                    == pandia_neuf::launch::dedup_key(&candidate.path);
            if !from_history && !is_current {
                app.set_notice(video_notice(
                    "Le fichier en cours a changé : suppression annulée, rien n'a été supprimé",
                    "The current file has changed: deletion cancelled, nothing was deleted",
                    app.get_lang_en()).into());
                return;
            }
            if from_history && !is_current {
                // Corbeille historique d'un fichier pas en
                // cours (cahier §4) : éligibilité fraîche,
                // un seul essai sans jamais arrêter le film
                // actuel, nettoyage seulement après
                // disparition prouvée. Échec = listes et
                // lecture intactes, raison dite.
                if let Err(refusal) =
                    pandia_neuf::trash::history_candidate(&candidate.path)
                {
                    app.set_notice(refusal.message_lang(lang_en).into());
                    return;
                }
                let outcome = move_to_trash_verified_lang(
                    std::path::Path::new(&candidate.path), &identity,
                    lang_en,
                ).and_then(|()| {
                    pandia_neuf::trash::confirm_gone_lang(
                        pandia_neuf::trash::probe_existence(
                            std::path::Path::new(&candidate.path),
                        ),
                        lang_en,
                    )
                });
                if let Err(e) = outcome {
                    app.set_notice(
                        format!("{} {}", e.message(), video_notice(
                            "Lecture inchangée.",
                            "Playback unchanged.", lang_en)).into(),
                    );
                    return;
                }
                // Playlist : retraits synchronisés relus
                // (courant épargné, lecture jamais coupée).
                // Sync refusée/divergente = modèle gardé tel
                // quel et dit, jamais un modèle faux.
                let key = pandia_neuf::launch::dedup_key(&candidate.path);
                let (before, indices, current, has_media, paused) = {
                    let pl = playlist.borrow();
                    let before = playlist_paths(&pl);
                    let indices: Vec<usize> = before.iter().enumerate()
                        .filter(|(_, path)| {
                            pandia_neuf::launch::dedup_key(path) == key
                        })
                        .map(|(i, _)| i)
                        .collect();
                    let s = state.borrow();
                    (before, indices, pl.current_index(),
                     s.has_media, s.paused)
                };
                let mut sync_note = String::new();
                if !indices.is_empty() {
                    let target: Vec<String> = before.iter().enumerate()
                        .filter(|(i, _)| !indices.contains(i))
                        .map(|(_, path)| path.clone())
                        .collect();
                    match sync_playlist_removal_multi(
                        &player, &before, &target, &indices,
                        current, has_media, paused, None)
                    {
                        PlaylistSync::Applied => {
                            playlist.borrow_mut().remove_matching(|it| {
                                pandia_neuf::launch::dedup_key(
                                    &it.path.to_string_lossy()) == key
                            });
                        }
                        PlaylistSync::Refused(message)
                        | PlaylistSync::Diverged(_, _, message) => {
                            sync_note = if lang_en {
                                format!(" · player playlist not synced: {}",
                                    playlist_reason_lang(&message, true))
                            } else {
                                format!(" · playlist du lecteur non synchronisée : {message}")
                            };
                        }
                    }
                }
                let hist_snapshot = {
                    let mut h = history.borrow_mut();
                    h.remove_path(&candidate.path);
                    h.clone()
                };
                let hist_ok = hist_snapshot.save_to(&History::file());
                let tracks_snapshot = {
                    let mut store = track_store.borrow_mut();
                    store.remove(&candidate.path);
                    store.clone()
                };
                let tracks_ok = tracks_snapshot.save_to(&TrackChoices::file());
                refresh();
                let mut notice = if lang_en {
                    format!("“{}” moved to trash", candidate.file_name)
                } else {
                    format!("« {} » mis à la corbeille", candidate.file_name)
                };
                notice.push_str(&sync_note);
                if hist_ok.is_err() || tracks_ok.is_err() {
                    eprintln!("[pandia-neuf] corbeille historique : nettoyage non sauvegardé {hist_ok:?} / {tracks_ok:?}");
                    notice.push_str(video_notice(
                        " · nettoyage de l'historique non sauvegardé",
                        " · history cleanup not saved", lang_en));
                }
                app.set_notice(notice.into());
                return;
            }
            let has_media = state.borrow().has_media;
            // Éligibilité fraîche exigée, mais le candidat
            // d'origine reste l'autorité (chemin nommé dans
            // la modale + identité capturée à l'ouverture) :
            // move_to_trash_verified revérifiera cette
            // identité juste avant chaque tentative.
            match eligibility(
                has_media,
                Some(&cur),
                file_facts(std::path::Path::new(&cur)),
            ) {
                Ok(_) => {}
                Err(refusal) => {
                    app.set_notice(refusal.message_lang(lang_en).into());
                    return;
                }
            }
            // Instantanés possédés avant tout appel système :
            // aucun emprunt ne traverse la corbeille.
            let (position, was_paused) = {
                let s = state.borrow();
                (s.position_s, s.paused)
            };
            let playlist_paths: Vec<String> = playlist.borrow().items().iter()
                .map(|it| it.path.to_string_lossy().into_owned()).collect();
            let plan = pandia_neuf::trash::plan_after_delete(
                &playlist_paths, &candidate.path);
            // Ordre sûr, en trois temps :
            // 1. essai sans couper la lecture (si le fichier
            //    n'est pas verrouillé en suppression, tout se
            //    fait sans interruption) ;
            // 2. échec seulement : arrêt pour libérer le
            //    verrou Windows, puis réessais courts bornés
            //    (pauses totalisant 450 ms, premier immédiat :
            //    le verrou se libère vite après stop, au-delà
            //    ce n'est presque plus libmpv et l'interface
            //    ne doit pas rester figée) ;
            // 3. échec persistant : reprise du même film à la
            //    même place, raison affichée — on ne perd pas
            //    la lecture pour une corbeille refusée.
            // Refus et annulation système ne coupent rien —
            // identité changée pendant la modale comprise
            // (fichier remplacé/modifié au même chemin :
            // move_to_trash_verified refuse avant tout appel
            // système, notice claire, lecture intacte).
            // move_to_trash_verified ne rend un succès que
            // fichier prouvé disparu (verify_outcome) : un
            // succès annoncé avec le fichier encore là
            // arrive ici en échec et suit le même chemin
            // arrêt/réessais puis reprise, sans nettoyage.
            let outcome = match move_to_trash_verified_lang(
                std::path::Path::new(&candidate.path), &identity,
                lang_en,
            ) {
                Ok(()) => Ok(()),
                Err(e @ (TrashError::Refused(_) | TrashError::Cancelled(_))) => {
                    app.set_notice(
                        format!("{} {}", e.message(), video_notice(
                            "Lecture inchangée.",
                            "Playback unchanged.", lang_en)).into(),
                    );
                    return;
                }
                Err(first) => {
                    if let Some(m) = player.borrow().as_ref() {
                        m.command(&["stop"]);
                    }
                    let mut last = Err(first);
                    for delay_ms in
                        pandia_neuf::trash::RETRY_DELAYS_AFTER_STOP_MS
                    {
                        if *delay_ms > 0 {
                            std::thread::sleep(
                                std::time::Duration::from_millis(*delay_ms),
                            );
                        }
                        // Identité revérifiée avant chaque
                        // réessai aussi : un remplacement
                        // pendant les pauses n'est pas
                        // supprimé (refus, reprise ci-dessous).
                        match move_to_trash_verified_lang(
                            std::path::Path::new(&candidate.path), &identity,
                            lang_en,
                        ) {
                            Ok(()) => { last = Ok(()); break; }
                            Err(e @ (TrashError::Refused(_) | TrashError::Cancelled(_))) => {
                                last = Err(e);
                                break;
                            }
                            Err(e) => last = Err(e),
                        }
                    }
                    last
                }
            };
            // Dernière preuve avant tout nettoyage playlist/
            // historique : le fichier doit être prouvé absent
            // à cet instant. Encore présent (ou présence
            // indéterminable) = échec ci-dessous, reprise de
            // lecture, listes intactes — et surtout pas de
            // nouvelle tentative de suppression, un fichier
            // réapparu peut être un autre fichier.
            let outcome = outcome.and_then(|()| {
                pandia_neuf::trash::confirm_gone_lang(
                    pandia_neuf::trash::probe_existence(
                        std::path::Path::new(&candidate.path),
                    ),
                    lang_en,
                )
            });
            if let Err(e) = outcome {
                // Reprise : même playlist, même place, même
                // position, même pause. La raison de l'échec
                // est la notice du FileLoaded de reprise.
                let index = pandia_neuf::trash::recovery_index(
                    &playlist_paths, &candidate.path);
                let (paths, play_index) = match index {
                    Some(i) => (playlist_paths.clone(), i),
                    None => (vec![candidate.path.clone()], 0),
                };
                if player.borrow().is_none() {
                    app.set_notice(e.message().to_string().into());
                    return;
                }
                *pending_resume.borrow_mut() = if position > 1.0 {
                    pandia_neuf::resume::PendingResume::arm(
                        &candidate.path, position, Instant::now())
                } else { None };
                *pending_notice.borrow_mut() =
                    Some(format!("{} {}", e.message(), video_notice(
                        "Lecture reprise.", "Playback resumed.",
                        lang_en)));
                // En-têtes retrouvés dans le modèle : la
                // reprise d'une chaîne ne perd pas les siens.
                let entries = entries_for_paths(&playlist.borrow(), &paths);
                if let Err(recovery) = rebuild_mpv_playlist(
                    &player, &entries, Some(play_index), was_paused,
                ) {
                    *pending_resume.borrow_mut() = None;
                    *pending_notice.borrow_mut() = None;
                    app.set_notice(if lang_en {
                        format!("{} Could not resume: {}",
                            e.message(),
                            playlist_reason_lang(&recovery, true))
                    } else {
                        format!("{} Reprise impossible : {recovery}",
                            e.message())
                    }.into());
                }
                return;
            }
            // Succès vérifié : le fichier est prouvé absent du
            // disque. Nettoyage complet puis élément suivant
            // lisible (absents grisés sautés, existence
            // revérifiée) ou état vide propre.
            let mut plan = plan;
            if let Some(start) = plan.next_index {
                let playable = (start..plan.remaining.len())
                    .find(|&i| {
                        !pandia_neuf::launch::is_unplayable_local(
                            &plan.remaining[i],
                            |p| std::path::Path::new(p).is_file())
                    });
                plan.next_index = playable;
                plan.next_path =
                    playable.map(|i| plan.remaining[i].clone());
            }
            *pending_resume.borrow_mut() = None;
            *pending_drop_subtitles.borrow_mut() = (Vec::new(), None);
            let remaining_entries =
                entries_for_paths(&playlist.borrow(), &plan.remaining);
            let rebuild = rebuild_mpv_playlist(
                &player, &remaining_entries, plan.next_index, was_paused);
            {
                let key = pandia_neuf::launch::dedup_key(&candidate.path);
                let mut pl = playlist.borrow_mut();
                pl.remove_matching(|it| {
                    pandia_neuf::launch::dedup_key(&it.path.to_string_lossy()) == key
                });
                match plan.next_index {
                    Some(i) => { pl.set_current(i); }
                    None => pl.clear_current(),
                }
            }
            let hist_snapshot = {
                let mut h = history.borrow_mut();
                h.remove_path(&candidate.path);
                h.clone()
            };
            let hist_ok = hist_snapshot.save_to(&History::file());
            let tracks_snapshot = {
                let mut store = track_store.borrow_mut();
                store.remove(&candidate.path);
                store.clone()
            };
            let tracks_ok = tracks_snapshot.save_to(&TrackChoices::file());
            *chapters.borrow_mut() = Chapters::new([]);
            app.set_chapter_fractions(
                slint::ModelRc::new(slint::VecModel::from(Vec::<f32>::new())));
            match &plan.next_path {
                Some(next) => {
                    *current_path.borrow_mut() = next.clone();
                    let title = playlist.borrow().current_item()
                        .map(|it| it.title.clone())
                        .unwrap_or_else(|| pandia_neuf::launch::queue_title(next));
                    let audio = is_audio(std::path::Path::new(next));
                    {
                        let mut s = state.borrow_mut();
                        s.open_media(title, audio);
                        s.paused = was_paused;
                    }
                    app.set_has_media(true);
                    // Élément suivant après corbeille : la
                    // présentation suit son type (MP3 carré,
                    // film retour fenêtre film).
                    let ctx = window_context(&app);
                    let transition = music_trash.borrow_mut()
                        .on_media(audio, true, &ctx);
                    apply_music_transition(
                        &app, &music_trash, transition,
                        always_on_top_trash.get(), &aspect_lock_trash);
                    app.set_audio_only(
                        audio || music_trash.borrow().is_active());
                }
                None => {
                    current_path.borrow_mut().clear();
                    {
                        let mut s = state.borrow_mut();
                        s.close_media();
                        s.title.clear();
                    }
                    app.set_has_media(false);
                    app.set_audio_only(false);
                        close_all_panels(&app);
                    let transition = music_trash.borrow_mut().on_close();
                    apply_music_transition(
                        &app, &music_trash, transition,
                        always_on_top_trash.get(), &aspect_lock_trash);
                }
            }
            refresh();
            let mut notice = match (rebuild, lang_en) {
                (Ok(()), true) =>
                    format!("“{}” moved to trash", candidate.file_name),
                (Ok(()), false) =>
                    format!("« {} » mis à la corbeille", candidate.file_name),
                (Err(e), true) => format!(
                    "“{}” moved to trash, but {}",
                    candidate.file_name,
                    playlist_reason_lang(&e, true)),
                (Err(e), false) => format!(
                    "« {} » mis à la corbeille, mais {e}", candidate.file_name),
            };
            if plan.next_path.is_some() {
                notice.push_str(video_notice(
                    " · élément suivant", " · next item", lang_en));
            }
            if hist_ok.is_err() || tracks_ok.is_err() {
                eprintln!("[pandia-neuf] corbeille : nettoyage non sauvegardé {hist_ok:?} / {tracks_ok:?}");
                notice.push_str(video_notice(
                    " · nettoyage de l'historique non sauvegardé",
                    " · history cleanup not saved", lang_en));
            }
            app.set_notice(notice.into());
        });
    }

    // Dispatch des actions de ligne (menu contextuel
    // playlist/historique) : aucune implémentation nouvelle,
    // chaque action repart vers le callback sidebar déjà
    // existant, qui revalide panneau et bornes. La cible
    // capturée à l'ouverture est revérifiée par identité :
    // liste bougée menu ouvert = refus dit, jamais une
    // action sur la mauvaise ligne. `true` = id de ligne
    // consommé (le dispatch menus n'a rien à en faire).
    let dispatch_row: Rc<dyn Fn(&str) -> bool> = {
        let weak = app.as_weak();
        let playlist = playlist.clone();
        let history = history.clone();
        let row_target = row_target.clone();
        let refresh_row = refresh_panel.clone();
        let history_row_map = history_row_map.clone();
        let playlist_row_map_dispatch = playlist_row_map.clone();
        let pending_delete = pending_delete.clone();
        let delete_confirm = delete_confirm.clone();
        let player_row = player.clone();
        let track_store_row = track_store.clone();
        let current_path_row = current_path.clone();
        let state_row = state.clone();
        let prefs_row = prefs.clone();
        Rc::new(move |id: &str| {
            use pandia_neuf::context_menu::{RowAction, RowKind};
            let Some(action) = RowAction::parse(id) else {
                return false;
            };
            let Some(app) = weak.upgrade() else { return true };
            let target = row_target.borrow_mut().take();
            let Some(target) = target else {
                app.set_notice(
                    video_notice(
                        "La liste a changé : rouvre le menu de la ligne",
                        "The list has changed: reopen the row menu",
                        app.get_lang_en()).into());
                return true;
            };
            let current = row_snapshot(
                target.kind,
                &playlist.borrow(),
                &history.borrow(),
            );
            if !target.still_valid(
                dual_panels(&app),
                app.get_playlist_tab(),
                &current,
            ) {
                app.set_notice(
                    video_notice(
                        "La liste a changé : rouvre le menu de la ligne",
                        "The list has changed: reopen the row menu",
                        app.get_lang_en()).into());
                return true;
            }
            let index = target.index as i32;
            // Historique : la cible capture l'entrée réelle,
            // mais panel-item/history-remove attendent la
            // ligne affichée (en-têtes de groupe et
            // recherche décalent les indices). Entrée plus
            // affichée menu ouvert = refus dit, jamais une
            // action sur la ligne voisine.
            let history_row = if target.kind == RowKind::History {
                match pandia_neuf::history::display_row(
                    &history_row_map.borrow(),
                    target.index,
                ) {
                    Some(row) => row as i32,
                    None => {
                        app.set_notice(
                            video_notice(
                                "La liste a changé : rouvre le menu de la ligne",
                                "The list has changed: reopen the row menu",
                                app.get_lang_en()).into());
                        return true;
                    }
                }
            } else {
                index
            };
            // Playlist : même conversion réel → affiché
            // (recherche/filtre favoris) pour panel-item
            // et playlist-action, qui attendent la ligne
            // affichée. Entrée filtrée menu ouvert :
            // refus dit.
            let playlist_row = if target.kind == RowKind::Playlist {
                match pandia_neuf::panels::playlist_display_row_of_entry(
                    &playlist_row_map_dispatch.borrow(), target.index)
                {
                    Some(row) => row as i32,
                    None => {
                        app.set_notice(
                            video_notice(
                                "La liste a changé : rouvre le menu de la ligne",
                                "The list has changed: reopen the row menu",
                                app.get_lang_en()).into());
                        return true;
                    }
                }
            } else {
                index
            };
            // Chemin de la ligne visée, les deux sidebars :
            // nouvelle fenêtre, Explorateur, corbeille et
            // copier l'adresse le partagent (menu playlist
            // complet façon IINA, cahier §6, comme
            // l'historique §4). Valeur possédée, aucun
            // emprunt ne traverse les appels système.
            let row_path: Option<String> = match target.kind {
                RowKind::Playlist => playlist.borrow().items()
                    .get(target.index)
                    .map(|item| item.path.to_string_lossy().into_owned()),
                RowKind::History => {
                    history.borrow().recents
                        .get(target.index)
                        .map(|entry| entry.path.clone())
                }
            };
            match (target.kind, action) {
                // Lire/Ouvrir : même geste que le clic gauche
                // sur la ligne.
                (RowKind::History, RowAction::Play) => {
                    app.invoke_panel_item(1, history_row)
                }
                (_, RowAction::Play) => app.invoke_panel_item(1, playlist_row),
                (RowKind::Playlist, RowAction::PlayNext) => {
                    app.invoke_playlist_action("play-next".into(), playlist_row)
                }
                (RowKind::Playlist, RowAction::MoveUp) => {
                    app.invoke_playlist_action("up".into(), playlist_row)
                }
                (RowKind::Playlist, RowAction::MoveDown) => {
                    app.invoke_playlist_action("down".into(), playlist_row)
                }
                (RowKind::Playlist, RowAction::Remove) => {
                    app.invoke_playlist_action("remove".into(), playlist_row)
                }
                // Favori au menu : même geste que
                // l'étoile (empreinte, plafond dit,
                // refresh), ligne affichée revérifiée.
                (RowKind::Playlist, RowAction::Favorite) => {
                    app.invoke_playlist_action("favorite".into(), playlist_row)
                }
                (RowKind::History, RowAction::Remove) => {
                    app.invoke_history_remove(history_row)
                }
                (_, RowAction::OpenNewWindow) => {
                    let path = row_path.clone();
                    // Entrée playlist absente grisée : refus
                    // dit même si l'id arrive hors menu.
                    let missing = target.kind == RowKind::Playlist
                        && playlist.borrow().items()
                            .get(target.index)
                            .is_some_and(|item| item.missing);
                    match path {
                        Some(_) if missing => app.set_notice(video_notice(
                            "Entrée introuvable : rien à ouvrir dans une nouvelle fenêtre",
                            "Entry not found: nothing to open in a new window",
                            app.get_lang_en()).into()),
                        Some(path) => {
                            if let Err(e) = spawn_new_window(&path, app.get_lang_en()) {
                                app.set_notice(e.into());
                            }
                        }
                        None => app.set_notice(
                            video_notice(
                                "La liste a changé : rouvre le menu de la ligne",
                                "The list has changed: reopen the row menu",
                                app.get_lang_en()).into()),
                    }
                }
                (_, RowAction::ShowExplorer) => {
                    match row_path.clone() {
                        Some(path) => {
                            show_path_in_explorer(&app, &path)
                        }
                        None => app.set_notice(
                            video_notice(
                                "La liste a changé : rouvre le menu de la ligne",
                                "The list has changed: reopen the row menu",
                                app.get_lang_en()).into()),
                    }
                }
                (_, RowAction::Trash) => {
                    let path = row_path.clone();
                    match path {
                        Some(path) => {
                            arm_delete_confirmation(
                                &app, &pending_delete,
                                &delete_confirm, &path, true, false,
                                None);
                        }
                        None => app.set_notice(
                            video_notice(
                                "La liste a changé : rouvre le menu de la ligne",
                                "The list has changed: reopen the row menu",
                                app.get_lang_en()).into()),
                    }
                }
                (RowKind::Playlist, RowAction::SelectAll) => {
                    playlist.borrow_mut().select_all();
                    refresh_row()
                }
                (RowKind::Playlist, RowAction::RemoveSelected) => {
                    app.invoke_playlist_action(
                        "remove-selected".into(), 0)
                }
                (RowKind::Playlist, RowAction::MoveSelectedUp) => {
                    app.invoke_playlist_action(
                        "move-selected-up".into(), 0)
                }
                (RowKind::Playlist, RowAction::MoveSelectedDown) => {
                    app.invoke_playlist_action(
                        "move-selected-down".into(), 0)
                }
                (_, RowAction::OpenBrowser) => {
                    // Navigateur système : http/https
                    // validé avant tout appel (rtsp/rtmp et
                    // schémas étrangers refusés dits, même
                    // si l'id arrive hors menu).
                    match row_path.clone() {
                        Some(path)
                            if pandia_neuf::launch::is_browser_url(&path) =>
                        {
                            match pandia_neuf::launch::open_in_browser(&path) {
                                Ok(()) => app.set_notice(
                                    if app.get_lang_en() {
                                        "Opened in the browser".into()
                                    } else {
                                        "Ouvert dans le navigateur".into()
                                    }),
                                Err(e) => app.set_notice(e.into()),
                            }
                        }
                        _ => app.set_notice(video_notice(
                            "Ouvrir dans le navigateur : adresse http/https seulement",
                            "Open in browser: http/https address only",
                            app.get_lang_en()).into()),
                    }
                }
                (_, RowAction::CopyAddress) => {
                    match row_path.clone() {
                        Some(path)
                            if pandia_neuf::launch::is_stream_url(&path) =>
                        {
                            let lang_en = app.get_lang_en();
                            let weak = app.as_weak();
                            copy_to_clipboard_async(path, move |ok| {
                                let _ = slint::invoke_from_event_loop(
                                    move || {
                                        if let Some(app) = weak.upgrade() {
                                            app.set_notice(match (ok, lang_en) {
                                                (true, false) => {
                                                    "Adresse copiée".into()
                                                }
                                                (true, true) => {
                                                    "Address copied".into()
                                                }
                                                (false, false) => {
                                                    "Copie impossible : presse-papiers indisponible".into()
                                                }
                                                (false, true) => {
                                                    "Copy failed: clipboard unavailable".into()
                                                }
                                            });
                                        }
                                    });
                            });
                        }
                        _ => app.set_notice(video_notice(
                            "Copier l’adresse : flux seulement",
                            "Copy address: streams only",
                            app.get_lang_en()).into()),
                    }
                }
                (RowKind::Playlist, RowAction::AssociatedSubtitle(n)) => {
                    // Associé capturé à l'ouverture, revérifié
                    // ici : rang dans la capture, fichier
                    // encore présent, association réelle au
                    // film de la ligne (empreinte de liste
                    // déjà revérifiée plus haut).
                    let film = row_path.clone().unwrap_or_default();
                    let subtitle = target.subtitles.associated
                        .get(n).cloned();
                    let valid = subtitle.as_deref().is_some_and(|sub| {
                        std::path::Path::new(sub).is_file()
                            && pandia_neuf::launch::is_associated_subtitle_name(
                                std::path::Path::new(&film)
                                    .file_name()
                                    .map(|f| f.to_string_lossy())
                                    .as_deref()
                                    .unwrap_or(""),
                                std::path::Path::new(sub)
                                    .file_name()
                                    .map(|f| f.to_string_lossy())
                                    .as_deref()
                                    .unwrap_or(""),
                            )
                    });
                    match subtitle {
                        Some(sub) if valid => {
                            let is_current = state_row.borrow().has_media
                                && current_path_row.borrow()
                                    .replace('\\', "/")
                                    .eq_ignore_ascii_case(
                                        &film.replace('\\', "/"));
                            app.set_notice(associate_row_subtitle(
                                &player_row, &track_store_row,
                                is_current, &film, &sub,
                                app.get_lang_en()).into());
                        }
                        _ => app.set_notice(video_notice(
                            "Sous-titre associé introuvable : rouvre le menu de la ligne",
                            "Associated subtitle not found: reopen the row menu",
                            app.get_lang_en()).into()),
                    }
                }
                (RowKind::Playlist, RowAction::AddSubtitle) => {
                    // Dialogue fichiers (mêmes extensions que
                    // Sous-titres > Ajouter), dossier du film
                    // si local ; revérifié : vidéo lisible,
                    // jamais flux/absent/audio.
                    let film = row_path.clone().unwrap_or_default();
                    let missing = playlist.borrow().items()
                        .get(target.index)
                        .is_some_and(|item| item.missing);
                    let can_add = subtitle_block_of(&film, missing)
                        .is_none_or(|block| block.can_add());
                    if !can_add {
                        app.set_notice(video_notice(
                            "Ajout de sous-titres impossible pour cette ligne (flux, fichier absent ou audio seul)",
                            "Cannot add subtitles for this row (stream, missing file or audio only)",
                            app.get_lang_en()).into());
                    } else {
                        let mut dialog = rfd::FileDialog::new()
                            .add_filter(if app.get_lang_en() { "Subtitles" } else { "Sous-titres" },
                                pandia_neuf::launch::SUBTITLE_EXTENSIONS);
                        if !pandia_neuf::launch::is_network_path(
                            &film, drive_is_remote)
                        {
                            if let Some(dir) =
                                std::path::Path::new(&film).parent()
                            {
                                dialog = dialog.set_directory(dir);
                            }
                        }
                        if let Some(chosen) = dialog.pick_file() {
                            let sub = chosen.to_string_lossy()
                                .into_owned();
                            if !pandia_neuf::launch::is_subtitle_path(
                                &chosen)
                            {
                                app.set_notice(video_notice(
                                    "Fichier de sous-titres refusé : extension non prise en charge",
                                    "Subtitle file rejected: unsupported extension",
                                    app.get_lang_en()).into());
                            } else {
                                let is_current =
                                    state_row.borrow().has_media
                                        && current_path_row.borrow()
                                            .replace('\\', "/")
                                            .eq_ignore_ascii_case(
                                                &film.replace('\\', "/"));
                                app.set_notice(associate_row_subtitle(
                                    &player_row, &track_store_row,
                                    is_current, &film, &sub,
                                    app.get_lang_en()).into());
                            }
                        }
                    }
                }
                (RowKind::Playlist, RowAction::RemoveSubtitle) => {
                    // Mauvais sous-titre : retire l'association
                    // mémorisée (aucun fichier supprimé),
                    // retour au comportement par défaut. Film
                    // en cours avec cette piste externe
                    // sélectionnée : re-décision immédiate
                    // (langue préférée, sinon piste par
                    // défaut du fichier, sinon aucune).
                    let film = row_path.clone().unwrap_or_default();
                    let memorized = TrackChoices::load_from(
                        &TrackChoices::file())
                        .saved_external(&film, TrackKind::Subtitle);
                    match memorized {
                        None => app.set_notice(video_notice(
                            "Aucune association de sous-titres à retirer pour ce film",
                            "No subtitle link to remove for this film",
                            app.get_lang_en()).into()),
                        Some(external) => {
                            clear_track_choice(
                                &track_store_row, &film,
                                TrackKind::Subtitle);
                            let is_current =
                                state_row.borrow().has_media
                                    && current_path_row.borrow()
                                        .replace('\\', "/")
                                        .eq_ignore_ascii_case(
                                            &film.replace('\\', "/"));
                            let mut reselected = false;
                            if is_current {
                                if let Some(m) =
                                    player_row.borrow().as_ref()
                                {
                                    let available =
                                        read_available_tracks(
                                            m, TrackKind::Subtitle);
                                    let selected = m.get_string("sid")
                                        .and_then(|v| {
                                            v.parse::<i64>().ok()
                                        });
                                    let concerned = available.iter()
                                        .any(|t| Some(t.id) == selected
                                            && t.external_filename
                                                .as_deref()
                                                .is_some_and(|e| {
                                                    e.replace('\\', "/")
                                                        .eq_ignore_ascii_case(
                                                            &external
                                                                .replace(
                                                                    '\\',
                                                                    "/"))
                                                }));
                                    if concerned {
                                        let sub_pref = {
                                            let pr = prefs_row.borrow();
                                            let advanced = pref_text(
                                                &pr,
                                                "advanced.mpv_options");
                                            advanced_language_override(
                                                &advanced, "slang")
                                                .unwrap_or_else(|| {
                                                    preferred_languages(
                                                        &pref_text(
                                                            &pr,
                                                            "subtitles.preferred_languages"))
                                                })
                                        };
                                        let decision =
                                            pandia_neuf::tracks::decide(
                                                &None, &sub_pref,
                                                &available)
                                            .and_then(|choice| choice)
                                            .or_else(|| available.iter()
                                                .find(|t| t.is_default
                                                    && t.external_filename
                                                        .is_none())
                                                .map(|t| t.id));
                                        let value = decision
                                            .map(|id| id.to_string())
                                            .unwrap_or_else(
                                                || "no".into());
                                        reselected = m.command(
                                            &["set", "sid", &value])
                                            >= 0;
                                    }
                                }
                            }
                            app.set_notice(if app.get_lang_en() {
                                if reselected {
                                    "Subtitle link removed: back to the default subtitle".into()
                                } else {
                                    "Subtitle link removed for this film (no file deleted)".into()
                                }
                            } else if reselected {
                                "Association retirée : retour au sous-titre par défaut".into()
                            } else {
                                "Association de sous-titres retirée pour ce film (aucun fichier supprimé)".into()
                            });
                        }
                    }
                }
                // Parent de cascade : jamais dispatché
                // (menu_nav ouvre le sous-menu) ; un id
                // incohérent est refusé dit.
                (_, RowAction::SubtitlesParent) => app.set_notice(video_notice(
                    "Sous-titres associés indisponibles pour cette ligne : voir la raison dans le menu",
                    "Associated subtitles unavailable for this row: see the reason in the menu",
                    app.get_lang_en()).into()),
                // Monter/Descendre, sélection et copier
                // l'adresse n'existent pas dans
                // l'historique : son menu ne les propose
                // pas, un id incohérent est refusé dit.
                (RowKind::History, _) => {
                    app.set_notice(video_notice(
                        "Action indisponible dans l’historique",
                        "Action unavailable in history",
                        app.get_lang_en()).into())
                }
            }
            true
        })
    };

    // Dispatch des actions du menu chemin du titre :
    // cible capturée au clic revérifiée contre le média
    // courant (changé menu ouvert = refus dit, jamais une
    // action sur l'ancien fichier), puis gestes existants
    // seulement : Explorateur, copie asynchrone, navigateur
    // validé, nouvelle fenêtre. Aucune sonde d'existence
    // sur un chemin réseau (NAS lent) : l'Explorateur
    // tranche ; en local, un fichier/dossier disparu est
    // dit plutôt qu'ouvert en silence au mauvais endroit.
    let dispatch_title: Rc<dyn Fn(&str) -> bool> = {
        let weak = app.as_weak();
        let title_target = title_target.clone();
        let current_path = current_path.clone();
        Rc::new(move |id: &str| {
            use pandia_neuf::context_menu::{
                TitlePathAction, TitlePathEntryKind, TitlePathKind,
            };
            let Some(action) = TitlePathAction::parse(id) else {
                return false;
            };
            let Some(app) = weak.upgrade() else { return true };
            let en = app.get_lang_en();
            let target = title_target.borrow_mut().take();
            let Some(target) = target else {
                app.set_notice(if en {
                    "Media changed: reopen the title path menu".into()
                } else {
                    "Média changé : rouvre le menu chemin du titre"
                        .into()
                });
                return true;
            };
            let current =
                resolve_title_identity(&current_path.borrow());
            if !target.still_valid(&current) {
                app.set_notice(if en {
                    "Media changed: reopen the title path menu".into()
                } else {
                    "Média changé : rouvre le menu chemin du titre"
                        .into()
                });
                return true;
            }
            let local_missing = |path: &str| {
                !pandia_neuf::launch::is_unc_path(path)
                    && !std::path::Path::new(path).exists()
            };
            // Préfixe étendu `\\?\` : l'Explorateur reçoit
            // la forme ordinaire quand elle tient dans la
            // limite historique, la forme étendue seulement
            // pour les chemins longs qui l'exigent.
            let explorer_path = |path: &str| -> String {
                if let Some(rest) = path.strip_prefix("\\\\?\\UNC\\") {
                    let ordinary = format!("\\\\{rest}");
                    if ordinary.len() < 240 {
                        return ordinary;
                    }
                } else if let Some(rest) =
                    path.strip_prefix("\\\\?\\")
                {
                    if rest.len() < 240 {
                        return rest.to_string();
                    }
                }
                path.to_string()
            };
            match action {
                TitlePathAction::Reveal => {
                    if target.kind != TitlePathKind::Local {
                        app.set_notice(video_notice(
                            "Flux distant : rien à afficher dans l’Explorateur",
                            "Remote stream: nothing to show in Explorer",
                            app.get_lang_en()).into());
                    } else if local_missing(&target.identity) {
                        app.set_notice(if en {
                            "File not found: nothing to show in Explorer"
                                .into()
                        } else {
                            "Fichier introuvable : rien à afficher dans l’Explorateur"
                                .into()
                        });
                    } else if let Err(e) = open_in_explorer(
                        std::path::Path::new(
                            &explorer_path(&target.identity)), true, en)
                    {
                        app.set_notice(e.into());
                    }
                }
                TitlePathAction::Ancestor(n) => {
                    let entry = target.entries.get(n).filter(|entry| {
                        entry.kind == TitlePathEntryKind::Ancestor
                    });
                    match (target.kind, entry) {
                        (TitlePathKind::Local, Some(entry)) => {
                            if local_missing(&entry.target) {
                                app.set_notice(if en {
                                    "Folder not found".into()
                                } else {
                                    "Dossier introuvable".into()
                                });
                            } else if let Err(e) = open_in_explorer(
                                std::path::Path::new(
                                    &explorer_path(&entry.target)),
                                false, en)
                            {
                                app.set_notice(e.into());
                            }
                        }
                        (TitlePathKind::Stream, Some(entry))
                            if pandia_neuf::launch::is_browser_url(
                                &entry.target) =>
                        {
                            match pandia_neuf::launch::open_in_browser(
                                &entry.target)
                            {
                                Ok(()) => app.set_notice(if en {
                                    "Opened in the browser".into()
                                } else {
                                    "Ouvert dans le navigateur".into()
                                }),
                                Err(e) => app.set_notice(e.into()),
                            }
                        }
                        (TitlePathKind::Stream, Some(_)) => {
                            app.set_notice(
                                TitlePathAction::Ancestor(n)
                                    .disabled_reason_lang(en)
                                    .unwrap_or(if en { "Entry unavailable" } else { "Entrée indisponible" })
                                    .into());
                        }
                        _ => app.set_notice(if en {
                            "Media changed: reopen the title path menu"
                                .into()
                        } else {
                            "Média changé : rouvre le menu chemin du titre"
                                .into()
                        }),
                    }
                }
                TitlePathAction::Copy => {
                    let stream =
                        target.kind == TitlePathKind::Stream;
                    let weak = app.as_weak();
                    copy_to_clipboard_async(
                        target.identity.clone(),
                        move |ok| {
                            let _ = slint::invoke_from_event_loop(
                                move || {
                                    if let Some(app) = weak.upgrade() {
                                        app.set_notice(match (ok, stream, en) {
                                            (true, false, false) => "Chemin copié".into(),
                                            (true, false, true) => "Path copied".into(),
                                            (true, true, false) => "Adresse copiée".into(),
                                            (true, true, true) => "Address copied".into(),
                                            (false, _, false) => "Copie impossible : presse-papiers indisponible".into(),
                                            (false, _, true) => "Copy failed: clipboard unavailable".into(),
                                        });
                                    }
                                });
                        });
                }
                TitlePathAction::OpenBrowser => {
                    if pandia_neuf::launch::is_browser_url(
                        &target.identity)
                    {
                        match pandia_neuf::launch::open_in_browser(
                            &target.identity)
                        {
                            Ok(()) => app.set_notice(if en {
                                "Opened in the browser".into()
                            } else {
                                "Ouvert dans le navigateur".into()
                            }),
                            Err(e) => app.set_notice(e.into()),
                        }
                    } else {
                        app.set_notice(
                            TitlePathAction::OpenBrowser
                                .disabled_reason_lang(en)
                                .unwrap_or(if en { "Entry unavailable" } else { "Entrée indisponible" })
                                .into());
                    }
                }
                TitlePathAction::NewWindow => {
                    if let Err(e) =
                        spawn_new_window(&target.identity, en)
                    {
                        app.set_notice(e.into());
                    }
                }
                TitlePathAction::Ellipsis
                | TitlePathAction::Info => {
                    app.set_notice(
                        action.disabled_reason_lang(en)
                            .unwrap_or(if en { "Entry unavailable" } else { "Entrée indisponible" })
                            .into());
                }
            }
            true
        })
    };

    // Gestes des panneaux de menu (survol, clic, clic
    // extérieur, défilement) : ils pilotent le même état
    // menu_nav que le clavier, puis republient la vue.
    // Aucun emprunt ne traverse un appel interface/dispatch :
    // résultat et vue possédés sont extraits d'abord.
    {
        use pandia_neuf::menu_nav::MenuOutcome;
        let weak = app.as_weak();
        let menu_nav = menu_nav.clone(); let menu_scroll = menu_scroll.clone();
        let dispatch_menu = dispatch_menu.clone();
        let dispatch_row = dispatch_row.clone();
        let dispatch_title = dispatch_title.clone();
        let menu_hover_pending = menu_hover_pending.clone();
        let menu_hover_timer = menu_hover_timer.clone();
        app.on_menu_item(move |panel, index| {
            menu_hover_pending.set(None);
            menu_hover_timer.stop();
            let Some(app) = weak.upgrade() else { return };
            let (outcome, view) = {
                let mut slot = menu_nav.borrow_mut();
                match slot.as_mut() {
                    Some(nav) => {
                        let outcome = nav.click_visible(
                            panel.max(0) as usize, index.max(0) as usize);
                        let view = if matches!(outcome, MenuOutcome::Activate(_)) {
                            *slot = None;
                            None
                        } else {
                            Some(menu_view(nav))
                        };
                        (outcome, view)
                    }
                    None => (MenuOutcome::None, None),
                }
            };
            match outcome {
                MenuOutcome::Activate(id) => {
                    publish_menu(&app, None, menu_scroll.get());
                    if !dispatch_row(&id) && !dispatch_title(&id) {
                        dispatch_menu(id);
                    }
                }
                MenuOutcome::Disabled(id) => {
                    publish_menu(&app, view, menu_scroll.get());
                    // Entrée grisée : raison de ligne (bornes
                    // playlist), sinon raison du registre,
                    // sinon indisponible dans cet état.
                    let en = app.get_lang_en();
                    if let Some(raison) =
                        pandia_neuf::context_menu::RowAction::parse(&id)
                            .and_then(|action| {
                                action.disabled_reason_lang(en)
                            })
                            .or_else(|| {
                                pandia_neuf::context_menu::TitlePathAction::parse(&id)
                                    .and_then(|action| {
                                        action.disabled_reason_lang(en)
                                    })
                            })
                    {
                        app.set_notice(raison.into());
                        return;
                    }
                    match pandia_neuf::actions::classify_menu_id(&id) {
                        Some(pandia_neuf::actions::MenuActionClass::Grisee(raison)) => {
                            app.set_notice(raison.into());
                        }
                        _ => app.set_notice(if en {
                            "Entry unavailable in this state".into()
                        } else {
                            "Entrée indisponible dans cet état".into()
                        }),
                    }
                }
                _ => publish_menu(&app, view, menu_scroll.get()),
            }
        });
    }
    {
        let weak = app.as_weak();
        let menu_nav = menu_nav.clone(); let menu_scroll = menu_scroll.clone();
        let menu_keyboard_at = menu_keyboard_at.clone();
        let menu_hover_pending = menu_hover_pending.clone();
        let menu_hover_timer = menu_hover_timer.clone();
        app.on_menu_hover(move |panel, index| {
            if menu_keyboard_at.get()
                .is_some_and(|at| at.elapsed().as_millis() < 300) {
                return;
            }
            let Some(app) = weak.upgrade() else { return };
            let (panel, index) = (panel.max(0) as usize, index.max(0) as usize);
            let would_close = {
                let slot = menu_nav.borrow();
                slot.as_ref().is_some_and(|nav| nav.hover_would_close(panel, index))
            };
            if would_close {
                // Délai d'intention : laisser le pointeur
                // atteindre la cascade en diagonale.
                menu_hover_pending.set(Some((panel, index)));
                let weak = weak.clone();
                let menu_nav = menu_nav.clone();
                let menu_scroll = menu_scroll.clone();
                let menu_keyboard_at = menu_keyboard_at.clone();
                let menu_hover_pending = menu_hover_pending.clone();
                menu_hover_timer.start(
                    slint::TimerMode::SingleShot,
                    std::time::Duration::from_millis(300),
                    move || {
                        if menu_hover_pending.get() != Some((panel, index)) {
                            return;
                        }
                        menu_hover_pending.set(None);
                        if menu_keyboard_at.get()
                            .is_some_and(|at| at.elapsed().as_millis() < 300) {
                            return;
                        }
                        let Some(app) = weak.upgrade() else { return };
                        let view = {
                            let mut slot = menu_nav.borrow_mut();
                            slot.as_mut().map(|nav| {
                                nav.hover_visible(panel, index);
                                menu_view(nav)
                            })
                        };
                        if view.is_some() {
                            publish_menu(&app, view, menu_scroll.get());
                        }
                    },
                );
                return;
            }
            menu_hover_pending.set(None);
            menu_hover_timer.stop();
            let view = {
                let mut slot = menu_nav.borrow_mut();
                slot.as_mut().map(|nav| {
                    nav.hover_visible(panel, index);
                    menu_view(nav)
                })
            };
            if view.is_some() {
                publish_menu(&app, view, menu_scroll.get());
            }
        });
    }
    {
        let weak = app.as_weak();
        let menu_nav = menu_nav.clone(); let menu_scroll = menu_scroll.clone();
        app.on_menu_close(move || {
            let Some(app) = weak.upgrade() else { return };
            *menu_nav.borrow_mut() = None;
            publish_menu(&app, None, menu_scroll.get());
        });
    }
    {
        let weak = app.as_weak();
        let menu_nav = menu_nav.clone(); let menu_scroll = menu_scroll.clone();
        app.on_menu_scrolled(move |panel, offset| {
            if panel != 0 || !offset.is_finite() {
                return;
            }
            menu_scroll.set(offset.max(0.0));
            // Cascade ouverte : elle suit la ligne du parent
            // quand le panneau de gauche défile à la molette.
            let Some(app) = weak.upgrade() else { return };
            let view = {
                let slot = menu_nav.borrow();
                slot.as_ref().map(menu_view)
                    .filter(|view| view.sub.is_some())
            };
            if view.is_some() {
                publish_menu(&app, view, menu_scroll.get());
            }
        });
    }

    {
        let player = player.clone(); let refresh = refresh_panel.clone();
        let weak = app.as_weak(); let prefs_key = prefs.clone();
        let editing_field = editing_field.clone(); let state = state.clone();
        let current_path = current_path.clone();
        let shortcuts_key = shortcuts.clone(); let weak_key = app.as_weak();
        let menu_nav_key = menu_nav.clone(); let menu_scroll_key = menu_scroll.clone();
        let menu_keyboard_at_key = menu_keyboard_at.clone();
        let menu_hover_pending_key = menu_hover_pending.clone();
        let menu_hover_timer_key = menu_hover_timer.clone();
        let menu_nav_action = menu_nav.clone();
        let dispatch_menu_key = dispatch_menu.clone();
        let dispatch_menu_action = dispatch_menu.clone();
        let dispatch_row_key = dispatch_row.clone();
        let dispatch_title_key = dispatch_title.clone();
        let music_key = music_mode.clone();
        let always_on_top_key = always_on_top.clone();
        let aspect_lock_key = aspect_lock.clone();
        let playlist_key = playlist.clone();
        let quick_key = quick.clone();
        let playlist_sel = playlist.clone();
        let refresh_sel = refresh_panel.clone();
        let open_history_window = open_history_window.clone();
        let open_settings_window = open_settings_window.clone();
        let open_log_window = open_log_window.clone();
        let toggle_inspector_window =
            toggle_inspector_window.clone();
        let paste_clipboard = paste_clipboard.clone();
        let screenshot_generation_key =
            screenshot_generation.clone();
        let screenshot_tx_key = screenshot_tx.clone();
        let history_key = history.clone();
        let history_row_map_key = history_row_map.clone();
        let history_sidebar_selection_key =
            history_sidebar_selection.clone();
        app.on_key_event(move |key, ctrl, shift, alt, meta, repeat| {
            let Some(app) = weak_key.upgrade() else { return false };
            if meta {
                return false;
            }
            use pandia_neuf::menu_nav::{MenuKey, MenuOutcome};
            // Menu ouvert à l'entrée : Suppr/Échap-sélection
            // ne doivent pas agir sous le menu (le bloc menu
            // ci-dessous le ferme pour les touches hors
            // navigation, l'état relu ensuite mentirait).
            let menu_was_open = app.get_menu_open();
            if app.get_menu_open()
                && matches!(key.as_str(),
                    "Shift" | "Control" | "Alt" | "Meta" | "CapsLock") {
                // Modificateur seul (Maj avant Maj+Tab, Ctrl
                // avant Ctrl+O) : ne ferme pas le menu.
                return true;
            }
            if app.get_menu_open() {
                // Menu ouvert : navigation modale façon menus
                // natifs. Flèches/Entrée/Échap/début/fin/
                // tabulation/première lettre pilotent menu_nav
                // (Maj ignorée sauf Maj+Tab) ; F10 referme ;
                // Ctrl/Alt/F1… ferment puis laissent le
                // raccourci agir (Ctrl+O, aide…).
                let nav_key = if ctrl || alt {
                    None
                } else {
                    match key.as_str() {
                        "Up" => Some(MenuKey::Up),
                        "Down" => Some(MenuKey::Down),
                        "Left" => Some(MenuKey::Left),
                        "Right" => Some(MenuKey::Right),
                        "Escape" => Some(MenuKey::Escape),
                        "Return" | " " => Some(MenuKey::Enter),
                        "Home" => Some(MenuKey::Home),
                        "End" => Some(MenuKey::End),
                        "Tab" => Some(MenuKey::Tab { shift }),
                        "PageDown" => Some(MenuKey::PageDown),
                        "PageUp" => Some(MenuKey::PageUp),
                        _ => {
                            let mut chars = key.chars();
                            match (chars.next(), chars.next()) {
                                (Some(c), None) if c.is_alphabetic() => {
                                    Some(MenuKey::Char(c))
                                }
                                _ => None,
                            }
                        }
                    }
                };
                if let Some(nav_key) = nav_key {
                    menu_keyboard_at_key.set(Some(Instant::now()));
                    menu_hover_pending_key.set(None);
                    menu_hover_timer_key.stop();
                    let (outcome, view) = {
                        let mut slot = menu_nav_key.borrow_mut();
                        match slot.as_mut() {
                            Some(nav) => {
                                let outcome = nav.handle_key(nav_key);
                                let view = if matches!(
                                    outcome,
                                    MenuOutcome::Close | MenuOutcome::Activate(_)
                                ) {
                                    *slot = None;
                                    None
                                } else {
                                    Some(menu_view(nav))
                                };
                                (outcome, view)
                            }
                            None => (MenuOutcome::Close, None),
                        }
                    };
                    match outcome {
                        MenuOutcome::Activate(id) => {
                            publish_menu(&app, None, menu_scroll_key.get());
                            if !dispatch_row_key(&id)
                                && !dispatch_title_key(&id)
                            {
                                dispatch_menu_key(id);
                            }
                        }
                        MenuOutcome::Close => {
                            publish_menu(&app, None, menu_scroll_key.get());
                        }
                        _ => publish_menu(&app, view, menu_scroll_key.get()),
                    }
                    return true;
                }
                // Touche hors navigation : fermer, puis laisser
                // la résolution des raccourcis décider.
                *menu_nav_key.borrow_mut() = None;
                publish_menu(&app, None, menu_scroll_key.get());
                if key.as_str() == "F10" && !ctrl && !alt {
                    return true;
                }
            } else if (key.as_str() == "F10" && shift && !ctrl && !alt)
                || (key.as_str() == "ContextMenu" && !ctrl && !alt)
            {
                // Maj+F10 / touche Menu (convention Windows) :
                // menu contextuel de la ligne sélectionnée
                // (playlist, historique) ou de la
                // vidéo, par les
                // mêmes callbacks que le clic droit, donc
                // mêmes gardes, identité revérifiée et aucune
                // pause. Sans cible, la touche est consommée
                // sans rien inventer ; F10 seul garde la
                // menu unique ci-dessous.
                let modal_open = app.get_delete_open()
                    || app.get_text_edit_open()
                    || app.get_url_open();
                let (playlist_selected, playlist_current) = {
                    let playlist = playlist_sel.borrow();
                    (
                        playlist.selected_indices().first().copied(),
                        playlist.current_index(),
                    )
                };
                // Sidebar historique : ligne affichée de la
                // sélection, seulement si encore visible
                // (recherche/repli la retirent à la
                // republication, display_row revérifie).
                let history_selected_row =
                    history_sidebar_selection_key.borrow()
                        .display_row(
                            &history_key.borrow().recents,
                            &history_row_map_key.borrow(),
                        );
                if let Some(target) =
                    pandia_neuf::context_menu::keyboard_context_target(
                        app.get_has_media(),
                        focused_panel(&app).0,
                        focused_panel(&app).1,
                        modal_open,
                        playlist_selected,
                        playlist_current,
                        history_selected_row,
                    )
                {
                    let window_w = window_logical_w(&app);
                    let geometry =
                        dual_sidebar_geometry(&app, window_w, app.get_k());
                    let panel_x = match target {
                        pandia_neuf::context_menu::KeyboardContextTarget::Playlist(_) =>
                            geometry.playlist_x,
                        pandia_neuf::context_menu::KeyboardContextTarget::History(_) =>
                            geometry.playlist_x,
                        _ => 0.0,
                    };
                    let (x, y) =
                        pandia_neuf::context_menu::keyboard_context_anchor(
                            target,
                            window_w,
                            window_logical_h(&app),
                            panel_x,
                        );
                    use pandia_neuf::context_menu::KeyboardContextTarget;
                    match target {
                        KeyboardContextTarget::Playlist(index) => {
                            app.invoke_row_context_menu(index as i32, x, y);
                        }
                        KeyboardContextTarget::History(row) => {
                            app.invoke_row_context_menu(row as i32, x, y);
                        }
                        KeyboardContextTarget::Video => {
                            app.invoke_video_context_menu(x, y);
                        }
                    }
                    // Premier élément actif sélectionné, comme
                    // F10 : flèches et Entrée ensuite.
                    let view = {
                        let mut slot = menu_nav_key.borrow_mut();
                        slot.as_mut().map(|nav| {
                            nav.select_first();
                            menu_view(nav)
                        })
                    };
                    if view.is_some() {
                        publish_menu(&app, view, menu_scroll_key.get());
                    }
                }
                return true;
            } else if key.as_str() == "F10" && !ctrl && !alt {
                // F10 ouvre le menu unique au clavier
                // (convention Windows), premier élément actif
                // sélectionné ; flèches ensuite.
                app.invoke_menu_family("Menu".into());
                let view = {
                    let mut slot = menu_nav_key.borrow_mut();
                    slot.as_mut().map(|nav| {
                        nav.select_first();
                        menu_view(nav)
                    })
                };
                publish_menu(&app, view, menu_scroll_key.get());
                return true;
            }
            // Sélection playlist façon IINA, sidebar
            // playlist ouverte seulement : Suppr retire la
            // sélection de la liste (jamais les fichiers,
            // même chemin vérifié libmpv que le bouton
            // Retirer), Échap efface la sélection sans
            // pause, sans fermer le panneau ni sortir du
            // plein écran. Sans sélection, les deux touches
            // gardent leur sens habituel ci-dessous.
            if app.get_panel_focus() == 1 && app.get_playlist_open() && app.get_playlist_tab() == 0
                && ctrl && !shift && !alt && !menu_was_open
                && matches!(key.as_str(), "a" | "A")
                && playlist_sel.borrow_mut().select_all() > 0
            {
                refresh_sel();
                return true;
            }
            // Alt+Haut/Bas sidebar playlist ouverte :
            // déplacer la sélection d'un pas, bloc entier
            // (équivalent clavier du glisser multi-lignes,
            // même chemin vérifié libmpv). Sans sélection,
            // Alt+flèches garde son sens habituel ci-dessous.
            if app.get_panel_focus() == 1 && app.get_playlist_open() && app.get_playlist_tab() == 0
                && alt && !ctrl && !shift && !menu_was_open
                && matches!(key.as_str(), "Up" | "Down")
                && playlist_sel.borrow().has_selection()
            {
                app.invoke_playlist_action(
                    if key.as_str() == "Up" {
                        "move-selected-up".into()
                    } else {
                        "move-selected-down".into()
                    }, 0);
                return true;
            }
            if app.get_panel_focus() == 1 && app.get_playlist_open() && app.get_playlist_tab() == 0
                && !ctrl && !alt && !menu_was_open
            {
                if key.as_str() == "Delete" && !shift
                    && playlist_sel.borrow().has_selection()
                {
                    app.invoke_playlist_action(
                        "remove-selected".into(), 0);
                    return true;
                }
                if key.as_str() == "Escape"
                    && playlist_sel.borrow_mut().clear_selection()
                {
                    refresh_sel();
                    return true;
                }
            }
            // Sélection clavier de la sidebar historique
            // façon IINA (panneau 3 seulement) :
            // Haut/Bas/Page/Début/Fin déplacent la ligne
            // bleue parmi les entrées visibles (en-têtes
            // sautés, repliées jamais sélectionnées),
            // Entrée ouvre par le même callback que le
            // clic, Suppr retire de l'historique seulement
            // par le même callback que le ✕/menu (jamais le
            // fichier). Échap n'est pas capté : il garde
            // son sens actuel (fermer le panneau, sans
            // pause). Champ de recherche focalisé : les
            // touches d'édition (flèches, Début/Fin, Suppr)
            // sont consommées par le champ avant d'arriver
            // ici, Entrée/Échap du champ rendent le focus
            // au lecteur comme avant, puis les flèches
            // sélectionnent. Maj/Ctrl/Alt+flèches gardent
            // leurs raccourcis de lecture, modale ouverte
            // = rien ne traverse.
            if app.get_panel_focus() == 1
                && history_sidebar_open(&app)
                && app.get_history_mode()
                && !menu_was_open && !ctrl && !alt && !shift
                && !app.get_url_open()
                && !app.get_delete_open()
                && !app.get_text_edit_open()
            {
                // Page = page visible réelle de la
                // sidebar : hauteur défilante Slint et pas
                // de ligne de la densité courante (36, ou
                // 29 en compact), modèle pur unique.
                let page = pandia_neuf::history::page_step(
                    app.get_panel_viewport_h(),
                    pandia_neuf::layout::panel_density(app.get_compact_interface())
                        .row_pitch,
                );
                // Liste historique en une colonne :
                // Haut/Bas d'une entrée, Page d'une page
                // visible, Gauche/Droite gardent leur
                // sens de lecture.
                let delta = match key.as_str() {
                    "Down" => Some(1),
                    "Up" => Some(-1),
                    "PageDown" => Some(page),
                    "PageUp" => Some(-page),
                    _ => None,
                };
                if let Some(delta) = delta {
                    let moved = history_sidebar_selection_key
                        .borrow_mut()
                        .move_by(
                            &history_key.borrow().recents,
                            &history_row_map_key.borrow(),
                            delta,
                        );
                    if moved {
                        refresh_sel();
                    }
                    // Consommée même sans mouvement (vide,
                    // tout replié, borne) : le volume et les
                    // chapitres ne bougent pas sous la
                    // sidebar ouverte.
                    return true;
                }
                if matches!(key.as_str(), "Home" | "End") {
                    let moved = history_sidebar_selection_key
                        .borrow_mut()
                        .select_edge(
                            &history_key.borrow().recents,
                            &history_row_map_key.borrow(),
                            key.as_str() == "End",
                        );
                    if moved {
                        refresh_sel();
                    }
                    return true;
                }
                if key.as_str() == "Return" {
                    let row = history_sidebar_selection_key
                        .borrow()
                        .display_row(
                            &history_key.borrow().recents,
                            &history_row_map_key.borrow(),
                        );
                    if let Some(row) = row {
                        app.invoke_panel_item(1, row as i32);
                        return true;
                    }
                }
                if key.as_str() == "Delete" {
                    let row = history_sidebar_selection_key
                        .borrow()
                        .display_row(
                            &history_key.borrow().recents,
                            &history_row_map_key.borrow(),
                        );
                    if let Some(row) = row {
                        app.invoke_history_remove(row as i32);
                        return true;
                    }
                }
            }
            // Résolution pure (shortcuts.rs) ; l'action part
            // dans le même dispatch que les menus.
            // Ctrl+D maintenu : répétitions consommées
            // sans rebascule (resolve les refuse aussi).
            if repeat && ctrl && !shift && !alt
                && key.eq_ignore_ascii_case("d") {
                return true;
            }
            let event = KeyEvent { key: &key, ctrl, shift, alt, meta, repeat };
            match pandia_neuf::shortcuts::resolve(&event, &shortcuts_key.get()) {
                Some(action) => {
                    app.invoke_key_action(action.into());
                    true
                }
                None => false,
            }
        });
        app.on_key_action(move |name| {
            let Some(app) = weak.upgrade() else { return };
            if !app.get_has_media() && !matches!(name.as_str(), "fullscreen"|"open"|"open-new-window"|"open-url"|"paste"|"settings"|"shortcuts"|"history"|"playlist"|"playlist-toggle"|"quick-settings"|"escape"|"quit"|"close"|"help"|"logs"|"minimize"|"video-filters"|"audio-filters"|"inspector"|"favorite-current") {
                return;
            }
            match name.as_str() {
                "open" => app.invoke_open_file(),
                // Ctrl+U façon Nami : même dialogue que
                // l'entrée du menu unique.
                "open-url" => {
                    app.set_url_open(true);
                }
                // Coller façon IINA, état vide compris.
                "paste" => paste_clipboard(),
                // Raccourcis affichés dans les menus (Ctrl+…).
                "open-new-window" => pick_and_spawn_new_window(&app),
                "quit" => { request_quit("raccourci quitter"); }
                "close" => {
                    if let Some(m) = player.borrow().as_ref() { m.command(&["stop"]); }
                    state.borrow_mut().close_media();
                    current_path.borrow_mut().clear();
                    app.set_has_media(false);
                    app.set_audio_only(false);
                        close_all_panels(&app);
                    let transition = music_key.borrow_mut().on_close();
                    apply_music_transition(
                        &app, &music_key, transition,
                        always_on_top_key.get(), &aspect_lock_key);
                }
                "goto" => {
                    *editing_field.borrow_mut() = "lecture.aller_a".to_string();
                    app.set_text_edit_label(video_notice("Aller à (secondes ou mm:ss)", "Go to (seconds or mm:ss)", app.get_lang_en()).into());
                    let pos = state.borrow().position_s;
                    app.set_text_edit_value(pandia_neuf::fmt_time(pos).into());
                    app.set_text_edit_open(true);
                }
                "video-filters" => { open_panel(&app, 2, 1); refresh(); }
                "audio-filters" => { open_panel(&app, 2, 2); refresh(); }
                "minimize" => app.window().set_minimized(true),
                "inspector" => toggle_inspector_window(),
                "logs" => open_log_window(),
                "help" => app.set_notice(video_notice(
                    "Espace lecture/pause · F plein écran · O heure actuelle · Maj+Droite/Gauche épisode suivant/précédent · historique : flèches + Entrée, Suppr retire · PageDown/PageUp chapitre · Ctrl+O ouvrir · Ctrl+D favori · F10 menu unique, clic droit même menu · Ctrl+U URL · Maj+Ctrl+S réglages rapides · Maj+Ctrl+P playlist · Maj+Ctrl+M mini · Maj+Ctrl+K raccourcis · F11 plein écran · Maj+F10/touche Menu menu contextuel, flèches + Entrée, Échap retour · r/R position des sous-titres · Ctrl+0/1/2/3 taille fenêtre moitié/réelle/double/écran, Ctrl+-/= plus petit/plus grand",
                    "Space play/pause · F full screen · O current time · Shift+Right/Left next/previous episode · history: arrows + Enter, Delete removes · PageDown/PageUp chapter · Ctrl+O open · Ctrl+D favorite · F10 single menu, right-click same menu · Ctrl+U URL · Shift+Ctrl+S quick settings · Shift+Ctrl+P playlist · Shift+Ctrl+M mini · Shift+Ctrl+K shortcuts · F11 full screen · Shift+F10/Menu key context menu, arrows + Enter, Esc back · r/R subtitle position · Ctrl+0/1/2/3 window half/actual/double/fit screen, Ctrl+-/= smaller/bigger",
                    app.get_lang_en()).into()),
                "show-time" => show_time_notice(&app, &state),
                // Ctrl+D : même dispatch que le menu
                // Lecture et le clic droit, notice comprise
                // même sans média.
                "favorite-current" => {
                    dispatch_menu_action("lecture.favori".into());
                }
                // Clic sur l'étiquette de durée : bascule
                // totale/restant dans la préférence unique
                // (persistée, même réglage que Réglages >
                // Interface), la minuterie réaffiche.
                "toggle-remaining" => {
                    {
                        let mut pr = prefs_key.borrow_mut();
                        let current = pref_bool(
                            &pr, "interface.show_remaining_time", false);
                        if let Some(f) = pr.field_mut(
                            "interface.show_remaining_time") {
                            f.set_bool(!current);
                        }
                    }
                    save_prefs(&prefs_key);
                }
                "pause" => if let Some(m) = player.borrow().as_ref() {
                    m.command(&["cycle", "pause"]);
                },
                "back" | "forward" => {
                    let forward = name == "forward";
                    let step = pref_num(&prefs_key.borrow(),
                        if forward {"controls.seek_forward"} else {"controls.seek_backward"},10.0);
                    if let Some(m) = player.borrow().as_ref() {
                        let delta = if forward {step} else {-step};
                        m.command(&["seek", &format!("{delta}"), "relative"]);
                        let (pos,dur)={let mut st=state.borrow_mut();let dur=st.duration_s;st.position_s=(st.position_s+delta).max(0.0);if dur>0.0 {st.position_s=st.position_s.min(dur);}(st.position_s,dur)};
                        let pct = if dur>0.0 { format!(" · {} %",(pos/dur*100.0).clamp(0.0,100.0).round() as i64) } else { String::new() };
                        show_osd_progress(&app,&prefs_key,pandia_neuf::osd_settings::OsdCategory::Seek,
                            format!("{}{}",pandia_neuf::fmt_time(pos),pct),
                            pandia_neuf::osd_settings::position_fraction(pos,dur));
                    }
                },
                "vol-up" => if let Some(m) = player.borrow().as_ref() {
                    m.command(&["add", "volume", "5"]);
                    let (v,mu)={let mut st=state.borrow_mut();st.volume=(st.volume+5.0).clamp(0.0,max_volume(&prefs_key));(st.volume,st.muted)};
                    show_volume_osd(&app,&prefs_key,v,mu);
                },
                "vol-down" => if let Some(m) = player.borrow().as_ref() {
                    m.command(&["add", "volume", "-5"]);
                    let (v,mu)={let mut st=state.borrow_mut();st.volume=(st.volume-5.0).clamp(0.0,max_volume(&prefs_key));(st.volume,st.muted)};
                    show_volume_osd(&app,&prefs_key,v,mu);
                },
                "fullscreen" => {
                    // Même garde que le bouton/menu : pas de
                    // plein écran depuis le carré musique.
                    if music_key.borrow().is_active()
                        && !app.window().is_fullscreen() {
                        app.set_notice(video_notice(
                            "Plein écran indisponible en mode musique",
                            "Full screen unavailable in music mode",
                            app.get_lang_en()).into());
                    } else {
                        let fs = !app.window().is_fullscreen();
                        app.window().set_fullscreen(fs);
                    }
                }
                // Tailles de fenêtre au clavier façon
                // Nami, aucun menu ajouté.
                "window-half" | "window-actual"
                | "window-double" | "window-fit-screen"
                | "window-smaller" | "window-bigger" => {
                    let (has_media, audio_only) = {
                        let st = state.borrow();
                        (st.has_media, st.audio_only)
                    };
                    resize_window_keyboard(
                        &app, &player, &aspect_lock_key,
                        has_media, audio_only,
                        music_key.borrow().is_active(),
                        music_key.borrow().is_mini(),
                        name.as_str(),
                    );
                }
                "mini" => app.invoke_tool_clicked("pip".into()),
                "history" => open_history_window(),
                "settings" => open_settings_window(0),
                // Maj+Ctrl+K/S/P façon Nami : page
                // Raccourcis, bascules réglages rapides
                // et playlist (mêmes outils que l'OSC).
                "shortcuts" => open_settings_window(7),
                "quick-settings" => app.invoke_tool_clicked("quick".into()),
                "playlist-toggle" => app.invoke_tool_clicked("playlist".into()),
                "playlist" => { open_panel(&app, 1, 0); refresh(); }
                "screenshot" => {
                    if player.borrow().is_none() {
                        app.set_notice(video_notice("libmpv indisponible : capture impossible", "libmpv unavailable: screenshot impossible", app.get_lang_en()).into());
                    } else {
                        take_screenshot(
                            &app,
                            &prefs_key,
                            &screenshot_generation_key,
                            &screenshot_tx_key,
                        );
                    }
                }
                "escape" => {
                    if app.get_menu_open() {
                        *menu_nav_action.borrow_mut() = None;
                        publish_menu(&app, None, 0.0);
                    }
                    else if let Some(state) =
                        dual_panels(&app).escape()
                    {
                        // Un seul niveau : le panneau
                        // focalisé d'abord, l'autre sidebar
                        // au second Échap.
                        apply_dual_panels(&app, state);
                        refresh();
                    }
                    else if app.window().is_fullscreen() {
                        app.window().set_fullscreen(false);
                    }
                }
                "mute" => if let Some(m) = player.borrow().as_ref() {
                    m.command(&["cycle", "mute"]);
                    let (v,mu)={let mut st=state.borrow_mut();st.muted=!st.muted;(st.volume,st.muted)};
                    show_volume_osd(&app,&prefs_key,v,mu);
                },
                "prev" => play_playlist_step(
                    &app, &player, &playlist_key, false),
                "chapter-next" => if let Some(m) = player.borrow().as_ref() {
                    m.command(&["add", "chapter", "1"]);
                },
                "chapter-prev" => if let Some(m) = player.borrow().as_ref() {
                    m.command(&["add", "chapter", "-1"]);
                },
                "next" => play_playlist_step(
                    &app, &player, &playlist_key, true),
                // r/R façon mpv/IINA : même pas borné et
                // même préférence que le panneau rapide,
                // notice lue par Narrator, panneau resync.
                "sub-pos-up" | "sub-pos-down" => {
                    let steps = if name.as_str() == "sub-pos-up" { -1 } else { 1 };
                    let pos = {
                        let mut q = quick_key.borrow_mut();
                        let v = pandia_neuf::panels::sub_pos_step_fine(q.sub_pos(), steps);
                        q.set_sub_pos(v)
                    };
                    if let Some(f) = prefs_key.borrow_mut().field_mut("subtitles.position") {
                        f.set_number(pos);
                    }
                    save_prefs(&prefs_key);
                    if let Some(m) = player.borrow().as_ref() {
                        m.set_double("sub-pos", pos);
                    }
                    app.set_notice(if app.get_lang_en() {
                        format!("Subtitle position: {} %", pos as i32)
                    } else {
                        format!("Position des sous-titres : {} %", pos as i32)
                    }.into());
                    refresh();
                }
                "speed-up" | "speed-down" | "speed-reset" => {
                    if let Some(m) = player.borrow().as_ref() {
                        let cur = state.borrow().speed;
                        let next = match name.as_str() {
                            "speed-up" => (cur * 1.1).clamp(0.25, 16.0),
                            "speed-down" => (cur / 1.1).clamp(0.25, 16.0),
                            _ => 1.0,
                        };
                        m.set_double("speed", next);
                        state.borrow_mut().speed = next;
                        show_speed_osd(&app,&prefs_key,next);
                    }
                }
                _ => {}
            }
        });
    }

    {
        // Glisser-déposer façon IINA : winit livre un événement
        // par fichier, on regroupe le dépôt (300 ms de calme)
        // avant d'agir — premier média joue, reste en file,
        // dossier étendu trié, sous-titres ajoutés au film.
        // Avant, chaque fichier remplaçait le précédent : un
        // dépôt de trois épisodes n'en gardait qu'un.
        use slint::winit_030::{winit, EventResult, WinitWindowAccessor};
        use pandia_neuf::launch::DropBatch;
        let batch: Rc<RefCell<DropBatch>> = Rc::new(RefCell::new(DropBatch::default()));
        let drop_timer = Rc::new(slint::Timer::default());
        let boot_drop = Instant::now();
        // Le flush se réarme lui-même si le minuteur réveille
        // trop tôt : référence à soi via une cellule partagée.
        let flush_slot: Rc<RefCell<Option<std::rc::Weak<dyn Fn()>>>> =
            Rc::new(RefCell::new(None));
        let flush: Rc<dyn Fn()> = {
            let batch = batch.clone();
            let open_launch_items = open_launch_items.clone();
            let player = player.clone();
            let track_store = track_store.clone();
            let current_path = current_path.clone();
            let pending_drop_subtitles = pending_drop_subtitles.clone();
            let weak = app.as_weak();
            let timer_weak = Rc::downgrade(&drop_timer);
            let flush_slot = flush_slot.clone();
            Rc::new(move || {
                let now_ms = u64::try_from(boot_drop.elapsed().as_millis()).unwrap_or(u64::MAX);
                let (items, batch_dropped) = {
                    let mut b = batch.borrow_mut();
                    if b.is_empty() && b.dropped_count() == 0 { return; }
                    if !b.due(now_ms) {
                        // Réveil trop tôt : réarmer pour le reste.
                        let remaining = b.remaining_ms(now_ms).max(1);
                        drop(b);
                        let again = flush_slot.borrow().as_ref()
                            .and_then(|w| w.upgrade());
                        if let (Some(timer), Some(again)) =
                            (timer_weak.upgrade(), again)
                        {
                            timer.start(slint::TimerMode::SingleShot,
                                std::time::Duration::from_millis(remaining),
                                move || again());
                        }
                        return;
                    }
                    b.take()
                };
                let Some(app) = weak.upgrade() else { return };
                open_dropped_or_pasted(
                    &app, items, batch_dropped, "ce dépôt",
                    &open_launch_items, &player, &track_store,
                    &current_path, &pending_drop_subtitles);
            })
        };
        *flush_slot.borrow_mut() = Some(Rc::downgrade(&flush));
        let weak = app.as_weak();
        app.window().on_winit_window_event(move |_window, event| {
            match event {
                winit::event::WindowEvent::HoveredFile(_) => {
                    if let Some(app) = weak.upgrade() {
                        let modal = modal_state(&app);
                        if !modal.blocks_drop() {
                            app.set_drop_hover(true);
                        }
                    }
                }
                winit::event::WindowEvent::HoveredFileCancelled => {
                    if let Some(app) = weak.upgrade() { app.set_drop_hover(false); }
                }
                winit::event::WindowEvent::DroppedFile(path) => {
                    if let Some(app) = weak.upgrade() { app.set_drop_hover(false); }
                    batch.borrow_mut().push(
                        path.to_string_lossy().into_owned(),
                        u64::try_from(boot_drop.elapsed().as_millis()).unwrap_or(u64::MAX));
                    let flush = flush.clone();
                    drop_timer.start(slint::TimerMode::SingleShot,
                        std::time::Duration::from_millis(
                            pandia_neuf::launch::DROP_BATCH_WINDOW_MS),
                        move || flush());
                }
                _ => {}
            }
            EventResult::Propagate
        });
    }

    // Lancement façon IINA (« Ouvrir avec », double-clic,
    // plusieurs fichiers d'un coup) : premier en lecture,
    // reste en file dans la playlist. Éléments déjà validés
    // par la porte d'instance unique, exactement comme
    // l'ancien filtrage d'arguments (existence avant la
    // borne de 500, chemins relatifs rendus absolus).
    // JAMAIS avant le contexte de rendu libmpv : ouvert
    // ici, avant app.run(), le premier film démarrait
    // sans VO et restait noir (prouvé chez Redouane le
    // 18 déc. 2026, deux lancements de suite ; le même
    // fichier ouvert ensuite dans l'app marchait). On
    // attend donc RENDER_SETTLED, posé par le notificateur
    // de rendu dès le premier frame ; la minuterie se
    // coupe après l'ouverture, une seule fois.
    let _startup_launch_timer = if launch_items.is_empty() {
        None
    } else {
        let pending = Rc::new(RefCell::new(Some(launch_items)));
        let weak = app.as_weak();
        let open_launch_items = open_launch_items.clone();
        let timer = Rc::new(slint::Timer::default());
        // Jamais stop() dans le propre rappel (panic
        // being_activated prouvé) : drapeau one-shot,
        // minuterie gardée vivante par le scope.
        let launch_done = Rc::new(std::cell::Cell::new(false));
        let waiting_since = Instant::now();
        timer.start(
            slint::TimerMode::Repeated,
            std::time::Duration::from_millis(25),
            move || {
                // Filet de sécurité : le drapeau tombe au
                // premier frame dans tous les chemins connus
                // (succès, erreur, non-OpenGL, retry), mais
                // un lancement ne doit jamais rester bloqué
                // en silence si un chemin futur l'oublie.
                // Passé 5 s on ouvre quand même, journalisé :
                // pire cas l'ancien écran noir, jamais un
                // double-clic sans effet.
                if !(RENDER_SETTLED.load(Ordering::Acquire)
                    && ENGINE_CONFIGURED.load(Ordering::Acquire))
                    && waiting_since.elapsed()
                        < std::time::Duration::from_secs(5)
                {
                    return;
                }
                if !RENDER_SETTLED.load(Ordering::Acquire) {
                    eprintln!(
                        "[pandia-neuf] rendu non tranché après 5 s : ouverture du lancement quand même"
                    );
                }
                if launch_done.get() {
                    return;
                }
                let Some(items) = pending.borrow_mut().take() else {
                    launch_done.set(true);
                    return;
                };
                launch_done.set(true);
                // Fenêtre déjà détruite (fermeture pendant
                // l'attente) : ne jamais ouvrir un média
                // après le teardown du rendu.
                let Some(_app) = weak.upgrade() else { return };
                open_launch_items(items);
            },
        );
        Some(timer)
    };

    // Instance unique, côté instance principale : les
    // demandes transmises par une seconde invocation sont
    // prises en charge ici, sur le thread interface, par les
    // mêmes mécanismes que le lancement (premier en lecture,
    // reste en file, vide = retour au premier plan). L'accusé
    // part après prise en charge ; si cette minuterie ne
    // tourne pas dans le délai (modale longue, gel), le
    // serveur retire la demande et la seconde invocation
    // réessaie puis replie sans doublon (single_instance.rs).
    // Revalidation à la réception : le canal ne peut ouvrir
    // que ce qu'un lancement normal ouvrirait.
    let _single_instance_timer = primary_guard.as_ref().map(|guard| {
        let queue = guard.queue();
        let weak = app.as_weak();
        let open_launch_items = open_launch_items.clone();
        let pending_engine_open = pending_engine_open.clone();
        let player_pending = player.clone();
        let timer = Rc::new(slint::Timer::default());
        timer.start(
            slint::TimerMode::Repeated,
            std::time::Duration::from_millis(150),
            move || {
                let Some(app) = weak.upgrade() else {
                    // Fermeture en cours : ne jamais accuser
                    // sans ouvrir. La demande reste en file,
                    // le serveur la retire et la seconde
                    // invocation réessaie ou replie sans perte.
                    return;
                };
                // Modale ouverte (suppression,
                // texte, adresse) : ne pas ouvrir un film sous
                // une édition en cours. La demande reste en
                // file ; passé le délai serveur elle est
                // retirée, la seconde invocation réessaie puis
                // replie en fenêtre séparée si la modale dure.
                // Rendu pas encore tranché (tout premier
                // frame) : même raison que le lancement, un
                // loadfile avant le contexte libmpv donne un
                // écran noir. La demande reste en file.
                if !(RENDER_SETTLED.load(Ordering::Acquire)
                    && ENGINE_CONFIGURED.load(Ordering::Acquire))
                {
                    return;
                }
                // Film cliqué pendant le démarrage du
                // moteur : ouvert dès moteur+rendu prêts,
                // jeté si le moteur a échoué (notice
                // fatale déjà affichée).
                if pending_engine_open.borrow().is_some()
                    && !ENGINE_LOADING.load(Ordering::Acquire)
                {
                    let engine_ready = player_pending
                        .try_borrow()
                        .map(|p| p.is_some())
                        .unwrap_or(false);
                    if let Some(item) =
                        pending_engine_open.borrow_mut().take()
                    {
                        if engine_ready {
                            open_launch_items(vec![item]);
                        }
                    }
                }
                if modal_state(&app).blocks_drop() {
                    return;
                }
                let requests =
                    queue.take_all(std::time::Instant::now());
                if requests.is_empty() {
                    return;
                }
                for request in requests {
                    focus_window(&app);
                    let cwd = std::env::current_dir().ok();
                    let items =
                        pandia_neuf::single_instance::validated_launch_items(
                            request.items.clone(),
                            cwd.as_deref(),
                            |item| std::path::Path::new(item).is_file(),
                        );
                    if items.is_empty() && !request.items.is_empty() {
                        // Fichier disparu entre l'envoi et la
                        // réception : le dire, pas accuser en
                        // silence comme un simple focus.
                        app.set_notice(video_notice(
                            "Fichier transmis introuvable : rien n'a été ouvert.",
                            "Transmitted file not found: nothing was opened.",
                            app.get_lang_en()).into());
                    }
                    open_launch_items(items);
                    request.acknowledge();
                }
            },
        );
        timer
    });

    // Touches média Windows façon IINA (media_keys.rs) :
    // lecture/pause, suivant, précédent, stop du clavier
    // pilotent Pandia en arrière-plan, mais seulement
    // pendant qu'un média est ouvert — sans média elles
    // restent aux autres programmes, Pandia fermé aussi
    // (désinscription avant les sauvegardes de sortie).
    // Chaque touche redispatch l'action de menu existante
    // (décision pure media_keys::decision, modales
    // d'édition protégées), zéro action nouvelle.
    // Minuterie 50 ms : latence imperceptible, canal
    // borné, état relu à chaque touche de la file (un
    // stop rend les suivantes inertes).
    let (media_key_tx, media_key_rx) =
        std::sync::mpsc::sync_channel::<pandia_neuf::media_keys::MediaKey>(16);
    startup_log("touches media : debut");
    let media_keys = Rc::new(RefCell::new(
        pandia_neuf::media_keys::MediaKeys::start(media_key_tx),
    ));
    startup_log("touches media : fin");
    // Now Playing Windows SMTC (smtc.rs) : overlay
    // système titre/artiste/état/position et boutons
    // routés vers les mêmes actions. SMTC actif, les
    // hotkeys globaux sont désinscrits (anti double
    // bascule, arbitrage Windows) ; SMTC indisponible,
    // repli hotkeys. Sans média, les deux sont éteints.
    let (smtc_tx, smtc_rx) =
        std::sync::mpsc::sync_channel::<pandia_neuf::smtc::SmtcButton>(16);
    let smtc = Rc::new(RefCell::new(pandia_neuf::smtc::Smtc::new(smtc_tx)));
    // Boutons de l'aperçu barre des tâches Windows et
    // progression sur l'icône (taskbar.rs), équivalent
    // du menu Dock IINA : précédent, lecture/pause,
    // suivant sous la vignette, clics redispatchés vers
    // les mêmes actions que les touches média.
    let (taskbar_tx, taskbar_rx) =
        std::sync::mpsc::sync_channel::<pandia_neuf::taskbar::ThumbButton>(16);
    let taskbar = Rc::new(RefCell::new(
        pandia_neuf::taskbar::Taskbar::new(taskbar_tx)));
    let _media_keys_timer = {
        let weak = app.as_weak();
        let state = state.clone();
        let dispatch_menu = dispatch_menu.clone();
        let media_keys = media_keys.clone();
        let smtc = smtc.clone();
        let taskbar = taskbar.clone();
        let playlist_taskbar = playlist.clone();
        let wake = wake.clone();
        let prefs_wake = prefs.clone();
        let wake_boot = Instant::now();
        let player_smtc = player.clone();
        let current_smtc = current_path.clone();
        let mut last_desired = false;
        let mut last_attempt: Option<Instant> = None;
        let mut attempt_seq: Option<u64> = None;
        let mut last_noticed: Vec<pandia_neuf::media_keys::MediaKey> = Vec::new();
        let mut unavailable_noticed = false;
        let mut smtc_tag_key = String::new();
        let mut smtc_tags: (
            Option<String>, Option<String>, Option<String>, Option<String>,
        ) = (None, None, None, None);
        let mut smtc_tag_ticks: u32 = 0;
        // Pochette SMTC mise en cache par chemin :
        // extraction au changement de fichier seulement,
        // jamais à chaque cycle ni à chaque tag relu.
        let mut smtc_cover_path = String::new();
        let mut smtc_cover: Option<
            std::sync::Arc<pandia_neuf::cover_art::CoverArt>,
        > = None;
        // Extraction sur thread dédié : un disque en
        // veille ou un partage lent ne gèle jamais
        // l'interface ; la pochette arrive par canal et
        // l'overlay est republié à son arrivée.
        // Couleur des glyphes barre des tâches : bleu
        // Pandia, ou texte système en contraste élevé
        // Windows, relu toutes les 5 s comme le thème.
        let mut taskbar_glyph_rgb = pandia_neuf::theme::system_high_contrast()
            .map(|colors| colors.window_text)
            .unwrap_or(pandia_neuf::theme::ACCENT);
        let mut taskbar_color_ticks: u32 = 0;
        let mut smtc_cover_rx: Option<
            std::sync::mpsc::Receiver<(
                String,
                Option<std::sync::Arc<pandia_neuf::cover_art::CoverArt>>,
            )>,
        > = None;
        let mut first_media_tick_logged = false;
        let mut media_was_open = false;
        let mut first_taskbar_sync_logged = false;
        let timer = Rc::new(slint::Timer::default());
        timer.start(
            slint::TimerMode::Repeated,
            std::time::Duration::from_millis(50),
            move || {
                STARTUP_MEDIA_ENTRY.fetch_add(1, Ordering::AcqRel);
                if !first_media_tick_logged {
                    first_media_tick_logged = true;
                    startup_log("timer media : premier tick");
                }
                let Some(app) = weak.upgrade() else { return };
                // État déjà emprunté (callback réentrant) :
                // reporter ce cycle sans consommer le canal,
                // aucune touche perdue ni panique.
                let Ok((has_media, paused, title, audio_only, pos_s, dur_s, speed, mode)) =
                    state.try_borrow().map(|s| {
                        (s.has_media, s.paused, s.title.clone(), s.audio_only,
                         s.position_s, s.duration_s, s.speed, s.mode)
                    })
                else {
                    STARTUP_MEDIA_EXIT.fetch_add(1, Ordering::AcqRel);
                    return;
                };
                // État vide sans média et aucun nettoyage en
                // attente : aucun appel système du tout
                // (ni HWND, ni is_minimized, ni status
                // touches, ni SMTC). Le nettoyage après
                // fermeture d'un média tourne une fois.
                if !has_media && !media_was_open {
                    STARTUP_MEDIA_EXIT.fetch_add(1, Ordering::AcqRel);
                    return;
                }
                media_was_open = has_media;
                // Veille inhibée : vidéo en lecture = écran
                // et système éveillés, audio = système seul,
                // pause/sans média/réglage coupé = relâché.
                // Réglage relu à chaque cycle : le couper
                // pendant un film relâche aussitôt.
                let prevent_sleep = prefs_wake.try_borrow()
                    .map(|pr| pref_bool(&pr, "general.prevent_sleep", true))
                    .unwrap_or(true);
                wake.borrow_mut().sync(
                    pandia_neuf::power::desired(
                        prevent_sleep, has_media, paused, audio_only,
                        !app.window().is_minimized()
                            && mode != pandia_neuf::state::MainMode::Music),
                    wake_boot.elapsed().as_millis() as u64);
                // Tags SMTC au changement de fichier puis
                // toutes les 5 s (100 cycles de 50 ms).
                if has_media {
                    smtc_tag_ticks += 1;
                    let key = format!(
                        "{}\n{}", current_smtc.borrow().clone(), title);
                    if key != smtc_tag_key || smtc_tag_ticks >= 100 {
                        smtc_tag_key = key;
                        smtc_tag_ticks = 0;
                        smtc_tags = collect_smtc_tags(&player_smtc);
                    }
                } else {
                    smtc_tag_key.clear();
                    smtc_tag_ticks = 0;
                    smtc_tags = (None, None, None, None);
                    smtc_cover_path.clear();
                    smtc_cover = None;
                    smtc_cover_rx = None;
                }
                if has_media {
                    let path = current_smtc.borrow().clone();
                    if path != smtc_cover_path {
                        smtc_cover_path = path.clone();
                        smtc_cover = None;
                        // Fichier local seulement : une URL
                        // ou un chemin absent donne None,
                        // overlay texte, rien d'inventé.
                        // Thread dédié, résultat par canal,
                        // aucun état d'interface touché.
                        let (tx, rx) = std::sync::mpsc::channel();
                        smtc_cover_rx = Some(rx);
                        std::thread::spawn(move || {
                            let cover =
                                pandia_neuf::cover_art::extract_cover(
                                    std::path::Path::new(&path),
                                );
                            let _ = tx.send((path, cover));
                        });
                    }
                    if let Some(rx) = &smtc_cover_rx {
                        if let Ok((path, cover)) = rx.try_recv() {
                            if path == smtc_cover_path {
                                smtc_cover = cover;
                            }
                            smtc_cover_rx = None;
                        }
                    }
                }
                let now_playing = has_media.then(|| {
                    pandia_neuf::smtc::NowPlaying::compose(
                        &title,
                        smtc_tags.0.as_deref(),
                        smtc_tags.1.as_deref(),
                        smtc_tags.2.as_deref(),
                        smtc_tags.3.as_deref(),
                        audio_only, paused, smtc_cover.clone(),
                        pos_s, dur_s, speed,
                    )
                });
                // Aucun emprunt vivant pendant l'appel
                // WinRT ni pendant les dispatchs suivants.
                let smtc_active = smtc
                    .borrow_mut()
                    .sync(window_hwnd(&app), now_playing.as_ref());
                let owner =
                    pandia_neuf::smtc::keys_owner(has_media, smtc_active);
                sync_media_keys(
                    &app, &media_keys,
                    owner == pandia_neuf::smtc::KeysOwner::Hotkeys,
                    &mut last_desired,
                    &mut last_attempt, &mut attempt_seq, &mut last_noticed,
                    &mut unavailable_noticed,
                );
                // Barre des tâches : boutons d'aperçu et
                // progression sur l'icône, synchronisés
                // sur le même état que SMTC. Précédent/
                // suivant grisés selon les absents connus
                // et la boucle playlist, comme l'action
                // existante ; playlist déjà empruntée =
                // cycle reporté, aucun clignotement.
                // Ligne unique sans bordure : sous-classe
                // et géométrie de hit-test publiées dès
                // l'état vide, média ou non (le tirage des
                // bords ne peut pas attendre un film) ;
                // aucun COM avant le chemin différé
                // ci-dessous. Ombre DWM de la fenêtre
                // sans bordure posée une fois (winit la
                // laisse coupée par défaut).
                {
                    let scale = app.window().scale_factor().max(0.1);
                    let music_or_mini =
                        app.get_music_mode() || app.get_mini_mode();
                    let bar_h_px = (pandia_neuf::window_chrome::menu_bar_h(
                        app.get_compact_interface(), app.get_k())
                        * scale)
                        .round() as i32;
                    let reserve_px =
                        (pandia_neuf::window_chrome::caption_reserve(
                            music_or_mini, app.get_k())
                            * scale)
                            .round() as i32;
                    let max_btn_w_px =
                        (pandia_neuf::window_chrome::caption_btn_w(
                            music_or_mini, app.get_k())
                            * scale)
                            .round() as i32;
                    // Snap Layouts Windows 11 sur le
                    // bouton agrandir : jamais en plein
                    // écran (le bouton y sort du plein
                    // écran) ni en musique/mini verrouillé.
                    let snap_enabled = !music_or_mini
                        && !app.window().is_fullscreen();
                    let (max_hover, max_pressed) = taskbar
                        .borrow_mut()
                        .sync_window_chrome(
                            window_hwnd(&app),
                            bar_h_px,
                            (pandia_neuf::window_chrome::titlebar_row_h(
                                app.get_k())
                                * scale)
                                .round() as i32,
                            reserve_px,
                            max_btn_w_px,
                            snap_enabled,
                        );
                    if app.get_maximize_hover() != max_hover {
                        app.set_maximize_hover(max_hover);
                    }
                    if app.get_maximize_pressed() != max_pressed {
                        app.set_maximize_pressed(max_pressed);
                    }
                    static CHROME_SHADOW_SET:
                        std::sync::atomic::AtomicBool =
                        std::sync::atomic::AtomicBool::new(false);
                    if !CHROME_SHADOW_SET
                        .load(std::sync::atomic::Ordering::Relaxed)
                    {
                        use slint::winit_030::WinitWindowAccessor;
                        #[cfg(windows)]
                        {
                            use slint::winit_030::winit::platform::windows::WindowExtWindows;
                            let done = app
                                .window()
                                .with_winit_window(|w| {
                                    w.set_undecorated_shadow(true);
                                })
                                .is_some();
                            if done {
                                CHROME_SHADOW_SET.store(
                                    true,
                                    std::sync::atomic::Ordering::Relaxed,
                                );
                            }
                        }
                        #[cfg(not(windows))]
                        {
                            CHROME_SHADOW_SET.store(
                                true,
                                std::sync::atomic::Ordering::Relaxed,
                            );
                        }
                    }
                }
                taskbar_color_ticks += 1;
                if taskbar_color_ticks >= 100 {
                    taskbar_color_ticks = 0;
                    taskbar_glyph_rgb =
                        pandia_neuf::theme::system_high_contrast()
                            .map(|colors| colors.window_text)
                            .unwrap_or(pandia_neuf::theme::ACCENT);
                }
                if let Ok(pl) = playlist_taskbar.try_borrow() {
                    let wrap = pl.loop_mode()
                        == pandia_neuf::panels::LoopMode::Playlist;
                    let current = pl.current_index();
                    let snapshot = pandia_neuf::taskbar::Snapshot {
                        has_media,
                        paused,
                        can_previous: pandia_neuf::taskbar::can_step(
                            pl.len(), current, false, wrap,
                            |i| pl.items()[i].missing),
                        can_next: pandia_neuf::taskbar::can_step(
                            pl.len(), current, true, wrap,
                            |i| pl.items()[i].missing),
                        position_s: pos_s,
                        duration_s: dur_s,
                        lang_en: app.get_lang_en(),
                        glyph_rgb: taskbar_glyph_rgb,
                    };
                    drop(pl);
                    // Jamais avant le premier frame
                    // presente ni sans media : COM et
                    // sous-classe barre des taches hors du
                    // chemin critique de demarrage (état vide
                    // sans media = aucun appel systeme).
                    if has_media
                        && FIRST_PRESENTED.load(Ordering::Acquire)
                    {
                        if !first_taskbar_sync_logged {
                            startup_log("taskbar sync : debut");
                        }
                        taskbar.borrow_mut().sync(
                            window_hwnd(&app), &snapshot);
                        if !first_taskbar_sync_logged {
                            first_taskbar_sync_logged = true;
                            startup_log("taskbar sync : fin");
                        }
                    }
                }
                // Clics des boutons d'aperçu : même
                // décision pure que les touches média
                // (sans média inerte, modales protégées,
                // lecture/pause seule permise en édition).
                while let Ok(button) = taskbar_rx.try_recv() {
                    let Ok(has_media) =
                        state.try_borrow().map(|s| s.has_media)
                    else {
                        return;
                    };
                    let modal_blocking = app.get_text_edit_open()
                        || app.get_delete_open()
                        || app.get_url_open();
                    if let Some(id) = pandia_neuf::media_keys::decision(
                        button.media_key(), has_media, modal_blocking,
                    ) {
                        dispatch_menu(id.to_string());
                    }
                }
                // Boutons de l'overlay système : même
                // décision pure que les touches média
                // (modales protégées, stop = fermer),
                // Play/Pause absolus traduits sans
                // bascule inverse.
                while let Ok(button) = smtc_rx.try_recv() {
                    let Ok((has_media, paused)) = state
                        .try_borrow()
                        .map(|s| (s.has_media, s.paused))
                    else {
                        return;
                    };
                    let modal_blocking = app.get_text_edit_open()
                        || app.get_delete_open()
                        || app.get_url_open();
                    if let Some(id) = pandia_neuf::smtc::button_dispatch(
                        button, paused, has_media, modal_blocking,
                    ) {
                        dispatch_menu(id.to_string());
                    }
                }
                while let Ok(key) = media_key_rx.try_recv() {
                    let Ok(has_media) =
                        state.try_borrow().map(|s| s.has_media)
                    else {
                        return;
                    };
                    let modal_blocking = app.get_text_edit_open()
                        || app.get_delete_open()
                        || app.get_url_open();
                    if let Some(id) = pandia_neuf::media_keys::decision(
                        key, has_media, modal_blocking,
                    ) {
                        dispatch_menu(id.to_string());
                    }
                }
                // Un stop dans la file a pu fermer le média :
                // désinscrire dès ce cycle, sans attendre le
                // suivant, pour rendre les touches aussitôt.
                if let Ok((has_media, paused, audio_only, mode)) =
                    state.try_borrow()
                        .map(|s| (s.has_media, s.paused, s.audio_only, s.mode))
                {
                    // Stop/pause dans la file : veille relâchée
                    // dès ce cycle, sans attendre le suivant.
                    let prevent_sleep = prefs_wake.try_borrow()
                        .map(|pr| pref_bool(&pr, "general.prevent_sleep", true))
                        .unwrap_or(true);
                    wake.borrow_mut().sync(
                        pandia_neuf::power::desired(
                            prevent_sleep, has_media, paused, audio_only,
                            !app.window().is_minimized()
                                && mode != pandia_neuf::state::MainMode::Music),
                        wake_boot.elapsed().as_millis() as u64);
                    if !has_media {
                        // Stop/fermeture dans la file :
                        // overlay éteint dès ce cycle.
                        smtc.borrow_mut().sync(window_hwnd(&app), None);
                        // Boutons d'aperçu grisés et
                        // progression éteinte dès ce cycle.
                        let snapshot = pandia_neuf::taskbar::Snapshot {
                            has_media: false,
                            paused: true,
                            can_previous: false,
                            can_next: false,
                            position_s: 0.0,
                            duration_s: 0.0,
                            lang_en: app.get_lang_en(),
                            glyph_rgb: taskbar_glyph_rgb,
                        };
                        if first_taskbar_sync_logged
                            && FIRST_PRESENTED.load(Ordering::Acquire)
                        {
                            taskbar.borrow_mut().sync(
                                window_hwnd(&app), &snapshot);
                        }
                    }
                    let owner = pandia_neuf::smtc::keys_owner(
                        has_media, smtc.borrow().active());
                    sync_media_keys(
                        &app, &media_keys,
                        owner == pandia_neuf::smtc::KeysOwner::Hotkeys,
                        &mut last_desired,
                        &mut last_attempt, &mut attempt_seq, &mut last_noticed,
                    &mut unavailable_noticed,
                    );
                }
                STARTUP_MEDIA_EXIT.fetch_add(1, Ordering::AcqRel);
            },
        );
        timer
    };

    MAIN_WINDOW.with(|slot| *slot.borrow_mut() = app.as_weak());
    startup_log("avant app.run");
    eprintln!(
        "[pandia-neuf] fenêtre prête en {:?} (données : {})",
        boot.elapsed(),
        settings_path.display()
    );
    let run_result = app.run();
    startup_log("app.run termine");
    // Touches média libérées en premier, même si la
    // boucle a rendu une erreur : aucun vol de touche
    // pendant les sauvegardes de fermeture.
    wake.borrow_mut().shutdown();
    pandia_neuf::taskbar::set_system_away_handler(None);
    taskbar.borrow_mut().shutdown();
    smtc.borrow_mut().shutdown();
    media_keys.borrow_mut().shutdown();
    run_result?;

    // Fermeture propre : callback coupé, réglages sauvés.
    if let Some(m) = player.borrow_mut().as_mut() {
        m.shutdown();
    }
    {
        let path = current_path.borrow().clone();
        let record = pref_bool(&prefs.borrow(),"general.record_history",true);
        if !path.is_empty() && record {
            let (pos_s, dur_s) = {
                let s = state.borrow();
                (s.position_s, s.duration_s)
            };
            let snapshot = {
                let mut h = history.borrow_mut();
                h.update_progress(&path, pos_s, dur_s);
                h.clone()
            };
            let _ = snapshot.save_to(&history_path);
        }
    }
    let mut out = settings.clone();
    let remember_volume = pref_bool(&prefs.borrow(),"general.remember_volume",true);
    if remember_volume { out.volume = state.borrow().volume; }
    out.animations = app.get_animations_enabled();
    let _ = out.save_to(&settings_path);
    save_prefs(&prefs);
    try_with_mut(&metrics, |m| m.sample());
    let perf_line = format!("[pandia-neuf] mesures session : {}", metrics.borrow().summary());
    eprintln!("{perf_line}");
    // Journal support : la ligne de mesures y est ajoutée
    // seulement si le journal existe déjà (activation dans
    // Réglages > Avancé), jamais créé en douce.
    let log_path = Settings::data_dir().join("pandia-neuf.log");
    if log_path.exists() {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(&log_path) {
            let _ = writeln!(f, "{perf_line}");
        }
    }
    // Instance principale : mutex libéré proprement, une
    // invocation suivante peut reprendre la place aussitôt.
    drop(primary_guard);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panneau_rapide_anglais_layout_video_sous_titres() {
        // Aides pures : valeurs textuelles EN/FR du
        // panneau rapide (thème, format, refus), français
        // inchangé quand lang_en est faux.
        assert_eq!(quick_theme_label(0, true), "System");
        assert_eq!(quick_theme_label(1, true), "Light");
        assert_eq!(quick_theme_label(2, true), "Dark");
        assert_eq!(quick_theme_label(99, true), "System");
        assert_eq!(quick_theme_label(0, false), "Système");
        assert_eq!(quick_theme_label(1, false), "Clair");
        assert_eq!(quick_theme_label(2, false), "Sombre");
        assert_eq!(quick_aspect_label("Automatique", true),
                   "Automatic");
        assert_eq!(quick_aspect_label("2,35:1", true), "2.35:1");
        assert_eq!(quick_aspect_label("16:9", true), "16:9");
        assert_eq!(quick_aspect_label("Automatique", false),
                   "Automatique");
        assert_eq!(quick_aspect_label("2,35:1", false), "2,35:1");
        use pandia_neuf::layout::FitContext;
        let ok = FitContext { has_media: true, has_video: true,
                              ..Default::default() };
        assert_eq!(quick_fit_refusal(ok, true), None);
        assert_eq!(quick_fit_refusal(ok, false), None);
        for (ctx, en) in [
            (FitContext { music: true, ..ok },
             "Fit window to video: size locked in music mode"),
            (FitContext { mini: true, ..ok },
             "Fit window to video: size locked in mini player"),
            (FitContext { fullscreen: true, ..ok },
             "Fit window to video: exit full screen first"),
            (FitContext::default(),
             "Fit window to video: only with a video playing"),
            (FitContext { audio_only: true, ..ok },
             "Fit window to video: only with a video playing"),
        ] {
            assert_eq!(quick_fit_refusal(ctx, true), Some(en));
            // Français : exactement la source layout.
            assert_eq!(quick_fit_refusal(ctx, false),
                       pandia_neuf::layout::fit_refusal(ctx));
        }
        // Notices après clic des lignes Layout (2,0) :
        // thème, ajustement fenêtre (succès et refus),
        // position des contrôles, côtés des sidebars.
        // Anglais complet, français inchangé.
        assert_eq!(quick_theme_notice(0, true),
                   "Theme: System");
        assert_eq!(quick_theme_notice(1, true),
                   "Theme: Light");
        assert_eq!(quick_theme_notice(2, true),
                   "Theme: Dark");
        assert_eq!(quick_theme_notice(0, false),
                   "Thème : Système");
        assert_eq!(quick_theme_notice(1, false),
                   "Thème : Clair");
        assert_eq!(quick_theme_notice(2, false),
                   "Thème : Sombre");
        assert_eq!(quick_fit_success_notice(1280, 720, true),
                   "Window fitted to video: 1280×720");
        assert_eq!(quick_fit_success_notice(1280, 720, false),
                   "Fenêtre ajustée à la vidéo : 1280×720");
        for (fr, en) in [
            ("Ajuster la fenêtre à la vidéo : taille verrouillée en mode musique",
             "Fit window to video: size locked in music mode"),
            ("Ajuster la fenêtre à la vidéo : taille verrouillée en mini-lecteur",
             "Fit window to video: size locked in mini player"),
            ("Ajuster la fenêtre à la vidéo : sortir du plein écran d'abord",
             "Fit window to video: exit full screen first"),
            ("Ajuster la fenêtre à la vidéo : seulement avec une vidéo en cours",
             "Fit window to video: only with a video playing"),
            ("Ajuster la fenêtre à la vidéo : dimensions de la vidéo inconnues pour le moment",
             "Fit window to video: video dimensions unknown for now"),
        ] {
            assert_eq!(quick_fit_refusal_notice(fr, true), en);
            assert_eq!(quick_fit_refusal_notice(fr, false), fr);
        }
        // Traduction bornée : un refus inconnu est encadré
        // en anglais, détail conservé ; français inchangé.
        assert_eq!(quick_fit_refusal_notice("Refus futur", true),
                   "Fit window to video could not be completed. Details: Refus futur");
        assert_eq!(quick_fit_refusal_notice("Refus futur", false),
                   "Refus futur");
        assert_eq!(quick_controls_notice(0, true),
                   "Controls position: floating");
        assert_eq!(quick_controls_notice(1, true),
                   "Controls position: docked at the bottom");
        assert_eq!(quick_controls_notice(2, true),
                   "Controls position: docked at the top");
        assert_eq!(quick_controls_notice(0, false),
                   "Position des contrôles : flottante");
        assert_eq!(quick_controls_notice(1, false),
                   "Position des contrôles : dockée en bas");
        assert_eq!(quick_controls_notice(2, false),
                   "Position des contrôles : dockée en haut");
        assert_eq!(quick_sidebar_notice(true, true, true),
                   "Settings sidebar: left");
        assert_eq!(quick_sidebar_notice(true, false, true),
                   "Settings sidebar: right");
        assert_eq!(quick_sidebar_notice(false, true, true),
                   "Playlist/Chapters sidebar: left");
        assert_eq!(quick_sidebar_notice(false, false, true),
                   "Playlist/Chapters sidebar: right");
        assert_eq!(quick_sidebar_notice(true, true, false),
                   "Sidebar Réglages : gauche");
        assert_eq!(quick_sidebar_notice(true, false, false),
                   "Sidebar Réglages : droite");
        assert_eq!(quick_sidebar_notice(false, true, false),
                   "Sidebar Playlist/Chapitres : gauche");
        assert_eq!(quick_sidebar_notice(false, false, false),
                   "Sidebar Playlist/Chapitres : droite");

        // Interrupteur Layout : libellé visible, libellé
        // accessible, description et valeur Narrator.
        let en = panel_toggle("Controls glass", "desc", true, true);
        assert_eq!(en.label.as_str(), "Controls glass");
        assert_eq!(en.accessible_label.as_str(), "Controls glass");
        assert_eq!(en.description.as_str(), "desc");
        assert_eq!(en.value.as_str(), "on");
        let en_off = panel_toggle("Controls glass", "desc",
                                  false, true);
        assert_eq!(en_off.label.as_str(), "Controls glass");
        assert_eq!(en_off.value.as_str(), "off");
        let fr = panel_toggle("Verre des contrôles", "desc",
                              true, false);
        assert_eq!(fr.label.as_str(),
                   "Verre des contrôles");
        assert_eq!(fr.value.as_str(), "activé");
        let fr_off = panel_toggle("Verre des contrôles", "desc",
                                  false, false);
        assert_eq!(fr_off.label.as_str(),
                   "Verre des contrôles");
        assert_eq!(fr_off.value.as_str(), "coupé");

        // Garde source sur la région du panneau 2 :
        // chaque libellé principal des onglets Layout,
        // Video et Subtitles est branché lang_en avec sa
        // forme française conservée, titre et onglets
        // compris ; aucune forme française inconditionnelle
        // d'avant ne doit revenir.
        let main = include_str!("main.rs").replace("\r\n", "\n");
        let debut = main.find(concat!(
            "2 => {\n                    let q = quick",
            ".borrow();")).expect("panneau 2");
        let fin = main[debut..].find(concat!(
            "_ => (\"\", vec![], vec![])"))
            .expect("fin panneau 2") + debut;
        let panneau = &main[debut..fin];
        for paire in [
            "if lang_en { \"Quick Settings\" } else { \"Réglages rapides\" }",
            "vec![\"Layout\".into(), \"Video\".into(),",
            "\"Audio\".into(), \"Subtitles\".into()]",
            "vec![\"Mise en page\".into(), \"Vidéo\".into(),",
            "\"Audio\".into(), \"Sous-titres\".into()]",
            "if lang_en { \"Theme\" } else { \"Thème\" }",
            "if lang_en { \"Compact interface\" } else { \"Interface compacte\" }",
            "if lang_en { \"Edge-to-edge video\" } else { \"Vidéo bord à bord\" }",
            "if lang_en { \"Controls glass\" } else { \"Verre des contrôles\" }",
            "if lang_en { \"Messages glass\" } else { \"Verre des messages\" }",
            "if lang_en { \"Sidebar glass\" } else { \"Verre du panneau latéral\" }",
            "if lang_en { \"Fit window to video\" } else { \"Ajuster la fenêtre à la vidéo\" }",
            "if lang_en { \"Lock window aspect ratio\" } else { \"Verrouiller l'aspect de la fenêtre\" }",
            "if lang_en { \"Controls position\" } else { \"Position des contrôles\" }",
            "if lang_en { \"Settings sidebar\" } else { \"Sidebar Réglages\" }",
            "if lang_en { \"Playlist/Chapters sidebar\" } else { \"Sidebar Playlist/Chapitres\" }",
            "if lang_en { \"Aspect ratio\" } else { \"Format d'image\" }",
            "if lang_en { \"Speed\" } else { \"Vitesse\" }",
            "if lang_en { \"Brightness\" } else { \"Luminosité\" }",
            "if lang_en { \"Contrast\" } else { \"Contraste\" }",
            "if lang_en { \"Hue\" } else { \"Teinte\" }",
            "if lang_en { \"Saturation\" } else { \"Saturation\" }",
            "if lang_en { \"Gamma\" } else { \"Gamma\" }",
            "if lang_en { \"Reset image\" } else { \"Réinitialiser l'image\" }",
            "if lang_en { \"Size\" } else { \"Taille\" }",
            "if lang_en { \"Subtitle size\" } else { \"Taille des sous-titres\" }",
            "if lang_en { \"Subtitle delay\" } else { \"Délai des sous-titres\" }",
            "if lang_en { \"Subtitle vertical position\" } else { \"Position verticale des sous-titres\" }",
            "if lang_en { \"Secondary\" } else { \"Secondaire\" }",
            "if lang_en { \"Secondary subtitle vertical position\" } else { \"Position verticale du sous-titre secondaire\" }",
            "\"docked at the bottom\"",
            "\"docked at the top\"",
            "\"floating\"",
            "pixels — click to switch sides",
            "\"Already at the bottom of the frame\"",
            "\"Already at the top of the frame\"",
        ] {
            assert!(panneau.contains(paire),
                    "libellé panneau rapide absent : {paire}");
        }
        for inconditionnel in [
            concat!("(\"Réglages rapides\", vec![\"Mise",
                    " en page\""),
            concat!("format!(\"Thème : {} (bleu",
                    " Pandia)\""),
            concat!("panel_toggle(\n                                ",
                    "\"Verre des contrôles\""),
            concat!("panel_stepper(\"Taille\"",
                    ".into()"),
            concat!("panel_action(\"Réinitialiser",
                    " l'image\".into()"),
        ] {
            assert!(!panneau.contains(inconditionnel),
                    "français inconditionnel revenu : {inconditionnel}");
        }

        // Garde source du gestionnaire Layout (2,0) :
        // chaque notice après clic passe par son aide
        // bilingue avec app.get_lang_en(), aucune notice
        // française inconditionnelle d'avant ne revient
        // dans cette région (le menu Vidéo, hors région,
        // garde son français).
        let debut = main.find("(2, 0) => { match idx {")
            .expect("gestionnaire Layout (2,0)");
        let fin = main[debut..].find("(2, 1) =>")
            .expect("fin gestionnaire Layout") + debut;
        let gestionnaire = &main[debut..fin];
        for branchement in [
            "quick_theme_notice(\n                                v, app.get_lang_en())",
            "quick_fit_success_notice(",
            "quick_fit_refusal_notice(",
            "quick_controls_notice(\n                                v, app.get_lang_en())",
            "quick_sidebar_notice(\n                                true, v, app.get_lang_en())",
            "quick_sidebar_notice(\n                                false, v, app.get_lang_en())",
        ] {
            assert!(gestionnaire.contains(branchement),
                    "notice Layout non branchée : {branchement}");
        }
        assert_eq!(gestionnaire.matches("app.get_lang_en()")
                       .count(), 6,
                   "six notices Layout attendues en (2,0)");
        for inconditionnel in [
            "format!(\"Thème : {}\"",
            "\"Fenêtre ajustée à la vidéo : {}×{}\"",
            "Err(refusal) => app.set_notice(refusal.into())",
            "format!(\"Position des contrôles : {}\"",
            "format!(\"Sidebar Réglages : {}\"",
            "format!(\"Sidebar Playlist/Chapitres : {}\"",
        ] {
            assert!(!gestionnaire.contains(inconditionnel),
                    "notice française inconditionnelle revenue : {inconditionnel}");
        }
    }

    #[test]
    fn menu_video_anglais() {
        // Notices directes du menu Vidéo et verrou d'aspect
        // partagé : anglais complet, français inchangé,
        // valeurs conservées. Les éditeurs rognage/delogo,
        // absents de Nami, sont purgés (garde d'absence
        // ci-dessous).
        assert_eq!(video_size_locked_notice(true),
                   "Size locked in music/mini mode");
        assert_eq!(video_size_locked_notice(false),
                   "Taille verrouillée en mode musique/mini");
        assert_eq!(video_aspect_lock_notice(0, true),
                   "Aspect lock off: window is free");
        assert_eq!(video_aspect_lock_notice(1, true),
                   "Window aspect locked to the video");
        assert_eq!(video_aspect_lock_notice(2, true),
                   "Aspect lock: only with a video playing");
        assert_eq!(video_aspect_lock_notice(0, false),
                   "Verrouillage de l’aspect coupé : fenêtre libre");
        // Garde source : branchements réels panneau/éditeurs, aucun
        // retour des formes françaises inconditionnelles
        // ciblées.
        let main = include_str!("main.rs").replace("\r\n", "\n");
        assert!(main.contains(
            "quick_fit_success_notice(\n                                        w.round() as i32,"),
            "branchement panneau absent");
    }
    #[test]
    fn message_inconnu_encadre_en_anglais() {
        // Dernier repli des traductions bornées : en
        // anglais, un message futur inconnu n'est plus
        // servi tel quel sans contexte ; cadre honnête,
        // détail d'origine conservé mot pour mot, français
        // strictement inchangé. Connu traduit comme avant.
        assert_eq!(
            unknown_message_en("Context.", "Détail 42 : « x »"),
            "Context. Details: Détail 42 : « x »");
        assert_eq!(
            playlist_reason_lang(
                "Boucle incertaine : vérifie les coches du menu Lecture.",
                true),
            "Loop uncertain: check the marks in the Playback menu.");
        assert_eq!(
            playlist_reason_lang("Raison future 42", true),
            "Player playlist message. Details: Raison future 42");
        assert_eq!(
            playlist_reason_lang("Raison future 42", false),
            "Raison future 42");
        // Garde source : plus aucun repli « tel quel » dans
        // les traductions bornées ciblées.
        let main = include_str!("main.rs").replace("\r\n", "\n");
        let prod = main.split("\nmod tests {").next().unwrap_or("");
        for interdit in ["_ => refusal,", "_ => error.to_string(),",
                         "_ => notice.to_string(),"] {
            assert!(!prod.contains(interdit),
                    "repli inconnu tel quel revenu : {interdit}");
        }
        assert_eq!(prod.matches("unknown_message_en(").count(), 3,
                   "helper + deux replis encadrés attendus");
    }
    #[test]
    fn notices_profondes_et_mise_a_jour_anglais() {
        // Notices profondes et flux mise à jour local/
        // réseau : anglais complet, français inchangé,
        // notes du paquet jamais traduites. Garde source :
        // aucune des formes françaises inconditionnelles
        // ciblées ne doit revenir hors branche française,
        // et les branchements langue réels restent câblés.
        let main = include_str!("main.rs").replace("\r\n", "\n");
        let prod = main.split("\nmod tests {").next().unwrap_or("");
        for fr in [
            "Suppression annulée",
            "Temps invalide : secondes ou mm:ss (ex. 1:30)",
            "Export écrit dans le dossier choisi",
            "Export impossible : {e}",
            "Lecture de cet élément impossible",
            "Récents vidés",
            "Flux distant : rien à afficher dans l’Explorateur",
            "Piste audio externe ajoutée",
            "Piste audio externe refusée",
            "Sous-titres ajoutés",
            "Sortie audio : {label}",
            "Ouverture impossible (code {rc})",
            "Adresse impossible (code {rc})",
            "Aller à {}",
            "Entrée de menu invalide",
            "Entrée de menu inconnue : {id}",
            "Entrée hors de la liste actuelle",
            "La liste a changé : rouvre le menu de la ligne",
            "libmpv indisponible : capture impossible",
            "Plein écran indisponible en mode musique",
            "Mise à jour annulée : rien modifié.",
            "Mise à jour annulée : rien téléchargé ni modifié.",
            "Mise à jour déjà en cours.",
            "Vérification des mises à jour…",
            "Pandia est à jour sur ce canal.",
            "Version actuelle illisible : mise à jour refusée.",
        ] {
            for forme in [
                format!("set_notice(\"{fr}"),
                format!("set_notice(format!(\"{fr}"),
                format!("\"{fr}\".into())"),
            ] {
                assert!(!prod.contains(&forme),
                        "notice française inconditionnelle revenue : {forme}");
            }
        }
        for requis in [
            "window.get_lang_en()",
            "scan_watched_update(update_folder, &current, &local_app_data,",
            "\"Choose the Pandia update package folder\"",
            "\"Pandia update\"",
            "\"Signed notes: {joined}\"",
            "\"Downloading Pandia {}… (Esc to cancel)\"",
            "\"Update check skipped: {reason}.\"",
            "notice.starts_with(\"Update check skipped\")",
            "fn open_in_explorer(path: &std::path::Path, reveal: bool, lang_en: bool)",
            "fn spawn_new_window(arg: &str, lang_en: bool)",
            "\"Deletion cancelled\"",
            "\"Go to {}\"",
            "\"Audio output: {label}\"",
            "\"Recents cleared\"",
        ] {
            assert!(prod.contains(requis),
                    "branchement notice anglais absent : {requis}");
        }
    }
    #[test]
    fn recent_path_relache_emprunt_avant_borrow_mut() {
        // Reproduit le crash du 17 déc. : extraire puis
        // réemprunter l'historique en écriture ne doit pas paniquer.
        let mut h = History::default();
        h.touch("D:/film.mkv", "Film", false);
        let history = Rc::new(RefCell::new(h));
        let path = recent_path(&history.borrow(), Some(0));
        assert_eq!(path.as_deref(), Some("D:/film.mkv"));
        // Équivalent du borrow_mut de open_path.
        history.borrow_mut().touch("D:/film.mkv", "Film", false);
        let first = recent_path(&history.borrow(), None);
        assert_eq!(first.as_deref(), Some("D:/film.mkv"));
        history.borrow_mut().touch("D:/film.mkv", "Film", false);
        assert_eq!(recent_path(&history.borrow(), Some(99)), None);
    }

    #[test]
    fn ajout_dossier_cable_ouverture_unique_seulement() {
        // Garde de câblage : l'ajout du dossier passe par
        // open_with_folder (réglage, réseau et moteur
        // gardés), open_path récents/historique y route,
        // et la sélection multiple garde son ordre donné.
        let main = include_str!("main.rs").replace("\r\n", "\n");
        for needle in [
            "\"general.auto_add_folder\"",
            "scan_same_folder_media(path)",
            "is_network_path(",
            "queue_items_counted(to_items(&folder[..index]), false)",
            "queue_items_counted(to_items(&folder[index + 1..]), false)",
            "if items.len() == 1",
            "open_with_folder(item);",
        ] {
            assert!(main.contains(needle), "câblage absent : {needle}");
        }
    }

    #[test]
    fn sonde_performance_arguments_bornes() {
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(parse_perf_probe(&args(&[])), None);
        assert_eq!(parse_perf_probe(&args(&["film.mkv"])), None);
        assert_eq!(
            parse_perf_probe(&args(&["--perf-probe", "15", "D:/film.mkv"])),
            Some(Ok((15, "D:/film.mkv".to_string())))
        );
        for bad in [
            vec!["--perf-probe"],
            vec!["--perf-probe", "0", "film.mkv"],
            vec!["--perf-probe", "121", "film.mkv"],
            vec!["--perf-probe", "abc", "film.mkv"],
            vec!["--perf-probe", "15", "  "],
            vec!["--perf-probe", "15", "film.mkv", "extra"],
        ] {
            assert!(matches!(parse_perf_probe(&args(&bad)), Some(Err(_))), "{bad:?}");
        }
    }
    #[test]
    fn try_with_mut_reentrant_ne_panique_pas() {
        // Callback réentrant pendant un emprunt d'écriture :
        // la garde rend None, l'emprunt externe reste intact.
        let cell = Rc::new(RefCell::new(41));
        let inner = cell.clone();
        let result = try_with_mut(&cell, |v| {
            *v += 1;
            try_with_mut(&inner, |w| *w += 100)
        });
        assert_eq!(result, Some(None));
        assert_eq!(*cell.borrow(), 42);
    }

    #[test]
    fn try_with_pendant_borrow_mut_ne_panique_pas() {
        let cell = Rc::new(RefCell::new(String::from("pandia")));
        let guard = cell.borrow_mut();
        assert_eq!(try_with(&cell, |v| v.len()), None);
        drop(guard);
        assert_eq!(try_with(&cell, |v| v.len()), Some(6));
    }

    #[test]
    fn lock_tolerant_survit_au_poison() {
        let mutex = std::sync::Arc::new(std::sync::Mutex::new(7));
        let m2 = mutex.clone();
        let _ = std::thread::spawn(move || {
            let _g = match m2.lock() { Ok(g) => g, Err(e) => e.into_inner() };
            panic!("poison volontaire de test");
        }).join();
        assert_eq!(*lock_tolerant(&mutex), 7);
        *lock_tolerant(&mutex) = 8;
        assert_eq!(*lock_tolerant(&mutex), 8);
    }

    #[test]
    fn crash_log_line_avec_et_sans_position() {
        assert_eq!(
            crash_log_line("RefCell already borrowed", Some(("src/main.rs", 533, 37))),
            "[pandia-neuf] CRASH src/main.rs:533:37 : RefCell already borrowed\n");
        assert_eq!(crash_log_line("boum", None), "[pandia-neuf] CRASH : boum\n");
    }

    #[test]
    fn garde_source_aucun_emprunt_traverse_appel_sortant() {
        // Garde anti-régression du crash du 17 déc. : les
        // motifs qui tenaient un emprunt pendant un appel
        // interface/E/S ne doivent pas revenir dans main.rs.
        // Motifs construits par concaténation pour ne pas se
        // détecter eux-mêmes dans ce test.
        let src = include_str!("main.rs");
        let interdits = [
            concat!("apply_preferences(&app,&prefs.", "borrow()"),
            concat!(".borrow().save", "_to("),
            concat!("lock().un", "wrap()"),
            concat!("let mut s = state.", "borrow_mut();\n            for ev"),
            concat!("if let Some(at) = resume_timer.", "borrow_mut().take()"),
            concat!("fmt_time(state.", "borrow().position_s)"),
        ];
        for motif in interdits {
            assert!(!src.contains(motif), "motif anti-crash réapparu : {motif}");
        }
        // Les gardes doivent rester en place.
        for requis in ["try_with_mut(&player", "try_with(&player",
                       "install_crash_log();", "save_prefs(&prefs)", "RENDER_INIT_PENDING"] {
            assert!(src.contains(requis), "garde anti-crash disparue : {requis}");
        }
    }

    #[test]
    fn premier_film_jamais_ouvert_avant_le_contexte_de_rendu() {
        // Régression prouvée chez Redouane le 18 déc. 2026 :
        // Pandia lancé avec un MKV en argument = écran noir,
        // deux fois de suite, alors que le même fichier
        // ouvert ensuite dans l'app marchait. Cause : le
        // loadfile partait avant app.run(), donc avant
        // RenderingSetup et la création du contexte de
        // rendu libmpv, que la documentation exige avant le
        // démarrage de la lecture (sinon l'initialisation
        // vidéo échoue). Le lancement et l'instance unique
        // attendent RENDER_SETTLED ; l'ouverture directe
        // des éléments de lancement ne doit pas revenir.
        let main = include_str!("main.rs");
        assert!(
            !main.contains(concat!("split_first(", "launch_items)")),
            "ouverture directe du lancement revenue (écran noir)"
        );
        for requis in [
            "static RENDER_SETTLED",
            "RENDER_SETTLED.store(true, Ordering::Release)",
            "if !RENDER_SETTLED.load(Ordering::Acquire)",
            "_startup_launch_timer",
        ] {
            assert!(main.contains(requis), "garde rendu disparue : {requis}");
        }
        // Le drapeau est posé dans le notificateur de rendu,
        // avant tout loadfile possible du lancement différé.
        let setup = main.find("RenderingState::RenderingSetup")
            .expect("RenderingSetup");
        let settled = main[setup..]
            .find("RENDER_SETTLED.store(true")
            .expect("drapeau posé au setup") + setup;
        let startup = main.find("_startup_launch_timer")
            .expect("lancement différé");
        assert!(settled < startup, "drapeau posé après le lancement différé");
    }

    #[test]
    fn lancement_sans_console_fenetre_avant_moteur() {
        // Vidéo du 20 déc. 2026 : double-clic sur
        // l'exécutable frais = console noire et aucune
        // fenêtre pendant le chargement de libmpv. Release
        // Windows sans console, état vide d'abord, moteur
        // différé par minuterie, rendu réarmé à son
        // arrivée, sonde perf rattachée au terminal parent.
        let main = include_str!("main.rs");
        for requis in [
            concat!("windows_subsystem = ", "\"windows\""),
            "static ENGINE_LOADING",
            "engine_rx",
            "attach_parent_console();",
            "Some(None) => {",
        ] {
            assert!(main.contains(requis), "garde lancement disparue : {requis}");
        }
        // Mpv::new ne doit plus bloquer avant app.run() ni
        // concurrencer le premier affichage : son seul
        // lancement normal part du timer principal après
        // boucle UI prouvée vivante (fenêtre blanche figée
        // du 20 déc. 2026, journal arrêté après premier
        // tick média), et le watchdog laisse les compteurs.
        for requis in [
            "static FIRST_FRAME",
            "pandia-startup.log",
            "premier BeforeRendering",
        ] {
            assert!(main.contains(requis), "garde premier frame disparue : {requis}");
        }
        for requis in [
            "moteur : lancement apres boucle UI vivante",
            "main_tick >= 3",
            "watchdog gel demarrage",
            "STARTUP_MEDIA_ENTRY",
            "STARTUP_MEDIA_EXIT",
            "if !has_media && !media_was_open",
        ] {
            assert!(main.contains(requis), "garde boucle UI vivante disparue : {requis}");
        }
        let alive = main
            .find("moteur : lancement apres boucle UI vivante")
            .expect("lancement moteur différé");
        let creation = main[alive..]
            .find("Mpv::new()")
            .expect("création différée")
            + alive;
        let run = main.find("let run_result = app.run();").expect("app.run");
        assert!(creation < run, "moteur lancé hors timer principal");
    }

    #[test]
    fn utilitaires_demarrage_differes_apres_premier_frame() {
        // Fenêtre blanche figée du 20 déc. 2026 : journal
        // arrêté après App::new, avant app.run. Le bloc
        // utilitaires (exists() séquentiel sur les récents,
        // purge cache, scan mise à jour) ne doit plus
        // précéder le premier affichage, et un chemin
        // réseau n'est jamais testé ni élagué au démarrage.
        let main = include_str!("main.rs");
        for requis in [
            "_startup_utilities_timer",
            "utilitaires demarrage : debut",
            "fenetres secondaires creees",
            "recents publies",
            "preferences appliquees",
            "touches media : debut",
            "static FIRST_PRESENTED",
            "premier AfterRendering",
            "timer principal : premier tick",
            "timer media : premier tick",
            "taskbar sync : debut",
            "taskbar sync : fin",
        ] {
            assert!(main.contains(requis), "garde démarrage disparue : {requis}");
        }
        let timer = main.find("_startup_utilities_timer")
            .expect("minuterie utilitaires");
        let verify = main.find("verify_library {")
            .expect("vérification bibliothèque");
        assert!(timer < verify, "utilitaires revenus avant le premier frame");
        assert!(
            main.contains(concat!(
                "is_network_path(&r.path, drive_is_remote)",
                "\n                    || std::path::Path::new(&r.path).exists()")),
            "exists() réseau revenu au démarrage");
        // Barre des taches hors chemin critique : aucun
        // sync sans media ni avant frame presente.
        assert!(main.contains(concat!(
            "if has_media\n",
            "                        && FIRST_PRESENTED.load(Ordering::Acquire)")),
            "sync barre des taches revenu au demarrage sans media");
        let media = include_str!("media_keys.rs");
        assert!(media.contains("recv_timeout"),
            "attente touches média redevenue non bornée");
    }

    #[test]
    fn fermeture_demarrage_journalisee_et_theme_amorce() {
        // Fermeture après quelques secondes du 20 déc.
        // 2026 : état vide peint, journal arrêté après la
        // configuration moteur, aucun « app.run termine ».
        // Thème amorcé (pas de publication forcée à ~5 s
        // vers des fenêtres jamais montrées), sorties et
        // panics journalisés, EOF sans média inerte,
        // minuterie de lancement sans stop() en rappel.
        let main = include_str!("main.rs");
        for requis in [
            "fn request_quit(reason: &str)",
            "quit demande : {reason}",
            "fermeture fenetre principale demandee",
            "theme : publication debut",
            "theme : publication fin",
            "if history_window_open_timer.get()",
            "if settings_open_timer.get()",
            "Some(current_theme(pref_choice(",
            "state.borrow().has_media",
            "launch_done.set(true);",
        ] {
            assert!(main.contains(requis), "garde fermeture disparue : {requis}");
        }
        assert_eq!(main.matches(concat!("slint::quit", "_event_loop()")).count(), 1,
            "quit_event_loop hors wrapper journalisé");
        assert!(!main.contains(concat!("timer_stop", ".stop()")),
            "stop() revenu dans le rappel de lancement");
        let mpv = include_str!("mpv.rs");
        assert!(mpv.contains(concat!("(\"idle\", \"yes\")")),
            "idle libmpv redevenu implicite");
    }

    #[test]
    fn listes_ouvrables_et_sauvegardes_atomiques_cablees() {
        // La boucle playlist doit rester fermée : le dialogue
        // Ouvrir propose les listes et les déplie, et
        // l'écriture directe restante (export) passe par
        // l'écriture atomique partagée, jamais un
        // fs::write tronquant. La sauvegarde .m3u est
        // purgée avec son bras menu (absente de Nami).
        let main = include_str!("main.rs");
        for requis in [
            concat!("pandia_neuf::launch::PLAYLIST_", "EXTENSIONS"),
            concat!("pandia_neuf::launch::expand_playlist_", "items"),
            concat!("pandia_neuf::atomic_write::write_", "atomic(\n                    &dir.join(\"pandia-neuf-export.txt\")"),
        ] {
            assert!(main.contains(requis), "câblage liste disparu : {requis}");
        }
        assert!(
            !main.contains(concat!("std::fs::write(&", "dest")),
            "sauvegarde playlist redevenue écriture directe",
        );
        assert!(
            !main.contains(concat!("std::fs::write(dir.", "join")),
            "export redevenu écriture directe",
        );
    }

    #[test]
    fn aucun_rc_refcell_touche_depuis_un_thread_libmpv() {
        // Preuve de l'invariant mono-thread : le callback de
        // rendu libmpv (thread mpv) ne touche ni Rc ni RefCell,
        // il met un redraw en file ; le thread d'événements ne
        // partage que SyncSender + Arc<atomiques>, jamais l'UI.
        let main = include_str!("main.rs");
        let debut = main.find("extern \"C\" fn on_mpv_frame").expect("callback rendu");
        let fin = main[debut..].find("\nfn is_audio").expect("fin callback") + debut;
        let callback = &main[debut..fin];
        assert!(!callback.contains("borrow"), "emprunt dans le callback mpv");
        assert!(!callback.contains("Rc<"), "Rc dans le callback mpv");
        assert!(callback.contains("invoke_from_event_loop"));
        let mpv = include_str!("mpv.rs");
        assert!(!mpv.contains("RefCell"), "RefCell dans la liaison libmpv");
        assert!(!mpv.contains("Rc<"), "Rc dans la liaison libmpv");
        assert!(mpv.contains("SyncSender<PlayerEvent>"));
    }

    #[test]
    fn transitions_media_fiables_cablees() {
        // Quatre défauts réels corrigés ensemble : reprise
        // sans identité (seek sur le média suivant après un
        // loadfile échoué), dépôt sous modale (annulation
        // réécrivant l'ancien film sur le nouveau), F10
        // personnalisé mort en silence, drag
        // volume tué par l'auto-masquage OSC.
        let main = include_str!("main.rs");
        for requis in [
            "PendingResume::arm(&key, at, Instant::now())",
            "pending.mark_loaded(Instant::now())",
            "ResumeDecision::Seek(at)",
            "ResumeDecision::Discard",
            "modal.blocks_drop()",
            "Fermez d'abord la fenêtre ouverte pour déposer un fichier",
        ] {
            assert!(main.contains(requis), "garde transition absente : {requis}");
        }
        let ui = include_str!("../ui/app.slint");
        let vol = ui.find("vol-touch := TouchArea").expect("volume");
        let zone = &ui[vol..vol + 3600.min(ui.len() - vol)];
        assert!(zone.matches("root.pointer-activity();").count() >= 3,
            "drag volume sans pointer-activity");
        let shortcuts = include_str!("shortcuts.rs");
        assert!(shortcuts.contains("binding.key == Key::F(10)"),
            "F10 non réservé");
    }

    #[test]
    fn clavier_resolu_cote_rust_pas_dans_slint() {
        // Régression d'origine : shortcuts.next/previous
        // affichés dans les Réglages mais jamais appliqués,
        // la résolution vivait en dur dans app.slint. Elle
        // doit rester dans shortcuts.rs, alimentée par
        // key-event, sans retour des propriétés shortcut-*.
        let ui = include_str!("../ui/app.slint");
        assert!(ui.contains("root.key-event("), "key-event non alimenté");
        assert!(!ui.contains("shortcut-play"), "ancienne résolution Slint revenue");
        let main = include_str!("main.rs");
        assert!(main.contains("shortcuts::resolve"), "résolution Rust non branchée");
        assert!(main.contains("\"chapter-next\""), "chapitre suivant non dispatché");
    }

    #[test]
    fn menus_cascade_et_clavier_cables() {
        // Morceau menus façon IINA : cascade côte à côte
        // (avant, le sous-menu remplaçait la liste), navigation
        // clavier complète dans menu_nav.rs, survol au
        // mouvement réel, clic extérieur qui ferme sans pause.
        let ui = include_str!("../ui/app.slint");
        for requis in [
            "component MenuPanel",
            "menu-sub-open",
            "root.menu-hover(0, i)",
            "root.menu-hover(1, i)",
            "root.menu-item(1, i)",
            "clicked => { root.menu-close(); }",
            "i == root.selected ? Palette.accent-fill",
            "color: i == root.selected ? Palette.on-accent : item.enabled ? Palette.text : Palette.text-muted;",
            "Key.Return ? \"Return\"",
        ] {
            assert!(ui.contains(requis), "cascade menu absente : {requis}");
        }
        // Le survol ne part pas d'un changement de ligne sous
        // pointeur immobile (défilement clavier).
        assert!(!ui.contains("changed has-hover => { if (self.has-hover) { root.hovered(i); } }"));
        let main = include_str!("main.rs");
        for requis in [
            "menu_nav::MenuNav::open",
            "nav.handle_key(nav_key)",
            "nav.hover_visible",
            "nav.click_visible",
            "cascade_position",
            "\"F10\"",
            "\"ContextMenu\"",
            "keyboard_context_target",
            "KeyboardContextTarget::History(row)",
            "history_selected_row",
            "invoke_row_context_menu",
            "invoke_video_context_menu",
            "menu_keyboard_at",
        ] {
            assert!(main.contains(requis), "navigation menu non câblée : {requis}");
        }
    }

    #[test]
    fn rognage_personnalise_et_delogo_purges() {
        // Règle n°1 Nami stricte : le rognage personnalisé
        // et le delogo, absents de Nami et inouvrables
        // depuis le menu plat, le clic droit, le clavier,
        // les réglages rapides, l'OSC, les menus de ligne,
        // SMTC/barre des tâches et les raccourcis
        // personnalisables, sont purgés en profondeur :
        // modules, modales, sessions, callbacks,
        // propriétés, état modal et notices dédiées.
        // Gardés précisément : format/rotation des
        // Réglages, verrou d'aspect des réglages rapides,
        // miniature seek reflétant la transformation
        // courante.
        let main = include_str!("main.rs").replace("\r\n", "\n");
        let prod = main.split("\nmod tests {").next().unwrap_or("");
        for absent in [
            concat!("custom", "_crop"),
            concat!("delo", "go"),
            concat!("crop", "_open"),
            concat!("crop", "_session"),
            concat!("on_crop", "_preview"),
            concat!("set_video", "_crop"),
            concat!("video_editor", "_error"),
            concat!("source", "_dims"),
        ] {
            assert!(!prod.contains(absent),
                    "moteur éditeur revenu dans main.rs : {absent}");
        }
        let lib = include_str!("lib.rs");
        for absent in [concat!("pub mod custom", "_crop;"),
                       concat!("pub mod delo", "go;")] {
            assert!(!lib.contains(absent),
                    "module éditeur revenu dans lib.rs : {absent}");
        }
        let ui = include_str!("../ui/app.slint");
        for absent in [
            concat!("crop", "-open"), concat!("delo", "go-open"),
            concat!("crop", "-fs :="), concat!("delo", "go-fs :="),
            concat!("callback crop", "-"), concat!("callback delo", "go-"),
            concat!("crop", "-hide-timer"), concat!("delo", "go-hide-timer"),
            "Rognage personnalisé", "Delogo — zone du logo",
        ] {
            assert!(!ui.contains(absent),
                    "modale éditeur revenue dans app.slint : {absent}");
        }
        // Voisins vivants toujours câblés : verrou
        // d'aspect, miniature seek. L'écriture vf des
        // filtres enregistrés est partie avec leur purge.
        for requis in [
            concat!("toggle_aspect", "_lock("),
            "normalize_transform(",
        ] {
            assert!(prod.contains(requis),
                    "voisin vivant perdu : {requis}");
        }
        assert!(!prod.contains("m.command(&[\"set\", \"vf\""),
                "propriété vf encore utilisée");
        // Champs adresse/édition hors fs : Échap sur le
        // champ reste câblé (leçon du 18 déc.).
        for champ in ["url-input2 :=", "edit-input :="] {
            let pos = ui.find(champ).expect("champ saisie");
            let zone = &ui[pos..pos + 900.min(ui.len() - pos)];
            assert!(zone.contains("event.text == Key.Escape"),
                    "Échap absent sur {champ}");
        }
    }

    #[test]
    fn enum_action_morte_purgee_regle1_nami() {
        // Ancienne énumération d'actions purgée (règle
        // n°1, code mort) : aucun appelant hors ses
        // propres tests sur aucune surface (menu plat,
        // clic droit, raccourcis directs et
        // personnalisables, réglages rapides, OSC, menus
        // de ligne, SMTC/barre des tâches/touches média,
        // CLI), libellés/grisés/coches dupliquant le
        // registre d'identifiants vivant, aucune
        // sérialisation ni clé persistée. Voisins vivants
        // gardés : registre classify_menu_id et dispatch
        // égal au registre, état du lecteur et modes,
        // analyse « Aller à » du même module.
        let actions = include_str!("actions.rs");
        let prod = actions.split("\nmod menu_registry_tests {")
            .next().unwrap_or("");
        for absent in [concat!("pub enum ", "Action {"),
                       concat!("label", "_fr"),
                       concat!("Action::", "ALL")] {
            assert!(!prod.contains(absent),
                    "énumération morte orpheline : {absent}");
        }
        for requis in ["classify_menu_id", "MENU_BRANCHEES",
                       "DISPATCH_HORS_MENU", "parse_goto_time"] {
            assert!(prod.contains(requis),
                    "voisin vivant absent : {requis}");
        }
    }

    #[test]
    fn arret_effacement_playlist_purge_regle1_nami() {
        // Arrêter en effaçant la playlist absent de Nami,
        // purgé (règle n°1) : l'effacement total de la
        // playlist n'avait aucun appelant hors son propre
        // test, aucune surface ne le proposait (menu plat,
        // clic droit, raccourcis directs et
        // personnalisables, réglages rapides, OSC, menus
        // de ligne, SMTC/barre des tâches/touches média,
        // CLI), ancien id lecture.arreter rejeté par le
        // registre avant dispatch, aucune clé persistée.
        // Voisins vivants gardés : fermer (Ctrl+W, arrêt
        // sans effacer), touche média Stop vers fermer,
        // vider sauf l'élément en cours au menu de ligne,
        // retrait d'entrées et effacement du courant.
        let panels = include_str!("panels.rs");
        let prod = panels.split("\nmod tests {").next().unwrap_or("");
        let absent = concat!("Vide la liste et annule", " le mélange");
        assert!(!prod.contains(absent),
                "effacement playlist orphelin : {absent}");
        for requis in ["retain_only_current", "clear_current"] {
            assert!(prod.contains(requis),
                    "voisin vivant absent : {requis}");
        }
        let main = include_str!("main.rs");
        let prod_main = main.split("\nmod tests {").next().unwrap_or("");
        assert!(prod_main.contains("m.command(&[\"stop\"])"),
                "arrêt fermer absent");
    }

    #[test]
    fn url_nouvelle_fenetre_purgee_regle1_nami() {
        // URL en nouvelle fenêtre absente de Nami (menu :
        // ouvrir une URL et ouvrir dans une nouvelle
        // fenêtre sont deux entrées séparées), purgée
        // (règle n°1) : le drapeau n'était jamais mis à
        // vrai par aucune surface (menu plat, clic droit,
        // Ctrl+U, raccourcis personnalisables, OSC,
        // réglages rapides, menus de ligne, SMTC/barre des
        // tâches/touches média, CLI, instance unique),
        // sa branche d'ouverture était donc inatteignable
        // et ses gardes toujours vraies. Voisins vivants
        // gardés : dialogue URL dans cette fenêtre,
        // nouvelle fenêtre pour un fichier choisi ou
        // déposé, dépliage d'une liste locale tapée.
        let main = include_str!("main.rs");
        let prod = main.split("\nmod tests {").next().unwrap_or("");
        let absent = concat!("url_new", "_window");
        assert!(!prod.contains(absent),
                "URL nouvelle fenêtre orpheline : {absent}");
        for requis in ["app.set_url_open(true)",
                       "pick_and_spawn_new_window",
                       "address_playlist_items",
                       "spawn_new_window"] {
            assert!(prod.contains(requis),
                    "voisin vivant absent : {requis}");
        }
    }

    #[test]
    fn encodage_sous_titres_purge_regle1_nami() {
        // Encodage sous-titres absent de Nami, purgé
        // (règle n°1) : enum et champ de contexte menu
        // construits à chaque ouverture mais jamais lus,
        // aucun réglage ni raccourci ne le proposait.
        // Pistes, visibilité des sous-titres et décodage
        // Windows-1252 des playlists à l'import gardés.
        for (nom, source) in [
            ("menus", include_str!("menus.rs")),
            ("actions", include_str!("actions.rs")),
            ("main", include_str!("main.rs")),
        ] {
            let prod = source.split("\nmod tests {").next().unwrap_or("");
            for absent in [concat!("Subtitle", "Encoding"),
                           concat!("subtitle", "_encoding"),
                           concat!("sub", "-codepage")] {
                assert!(!prod.contains(absent),
                        "encodage orphelin {nom} : {absent}");
            }
        }
        let launch = include_str!("launch.rs");
        assert!(launch.contains("windows_1252_char"),
                "décodage playlist import absent");
    }

    #[test]
    fn export_playlist_m3u_purge_regle1_nami() {
        // Export playlist .m3u absent de Nami, purgé
        // (règle n°1) : la génération du contenu n'avait
        // aucun appelant hors ses tests, aucune surface
        // ne l'ouvrait. Import .m3u/.m3u8/.pls,
        // assainissement des titres et borne de durée
        // gardés car utilisés à l'import.
        let actions = include_str!("actions.rs");
        let absent = concat!("playlist", "_m3u");
        assert!(!actions.contains(absent),
                "export m3u orphelin : {absent}");
        let launch = include_str!("launch.rs");
        for requis in ["parse_playlist_entries",
                       "sanitize_playlist_title",
                       "MAX_PLAYLIST_DURATION_SECS"] {
            assert!(launch.contains(requis),
                    "voisin import absent : {requis}");
        }
    }

    #[test]
    fn filtres_enregistres_purges_et_modale_edition_inerte() {
        // Filtres enregistrés absents de Nami, purgés en
        // profondeur (règle n°1) : module, magasin,
        // appliquer/supprimer/enregistrer, notices,
        // chargement au démarrage et champs du contexte
        // menu partis ; aucun changement visible, les
        // fonctions étaient déjà inouvrables. Voisins
        // vivants gardés : écriture `af` par commande
        // (égaliseur/normalisation), lecture `vf` pour les
        // miroirs, modale d'édition texte ci-dessous.
        let main = include_str!("main.rs");
        let prod = main.split("\nmod tests {").next().unwrap_or("");
        for absent in [
            "saved_filters",
            "SavedFilter",
            "apply_saved_filter",
            "delete_saved_filter",
            "open_save_saved_filter",
            "filtres_enregistres",
            "set_vf_chain",
            "current_vf_chain",
            "current_af_chain",
            "DynamicMenuKind::Filtre",
            "DynamicMenuKind::Playlist",
            "DynamicMenuKind::Chapitre",
            "DynamicMenuKind::FormatImage",
        ] {
            assert!(!prod.contains(absent),
                    "filtre enregistré orphelin : {absent}");
        }
        for requis in [
            "m.command(&[\"af\", \"clr\", \"\"])",
            "m.command(&[\"af\", \"set\", value])",
            "on_text_edit_cancelled",
        ] {
            assert!(prod.contains(requis), "voisin vivant absent : {requis}");
        }
        assert!(!prod.contains("m.command(&[\"set\", \"af\""),
                "propriété af encore utilisée");
        assert!(!prod.contains("m.command(&[\"vf\""),
                "écriture vf revenue");
        // Modale d'édition texte (Réglages, aller à) :
        // garde clics/Échap du 18 déc. : FocusScope ancêtre
        // capturant Échap/Tab,
        // visible retardé après fondu, enabled gaté, jamais
        // opacity 0 seule ; Annuler/Échap préviennent Rust.
        let ui = include_str!("../ui/app.slint");
        let debut = ui.find("text-edit-fs := FocusScope").expect("capture édition");
        let zone = &ui[debut..debut + 1200.min(ui.len() - debut)];
        for requis in ["capture-key-pressed(event)",
                       "if (!root.text-edit-open) { return reject; }",
                       "visible: root.text-edit-shown;",
                       "enabled: root.text-edit-open;",
                       "event.text == Key.Escape",
                       "root.text-edit-cancelled();",
                       "return reject;"] {
            assert!(zone.contains(requis),
                    "modale édition non inerte/capture incomplète : {requis}");
        }
        let champ = ui.find("edit-input :=").expect("champ édition");
        assert!(champ > debut, "champ édition hors capture");
        for requis in ["text-edit-hide-timer",
                       "if (!root.text-edit-open) { root.text-edit-shown = false; }",
                       "callback text-edit-cancelled();"] {
            assert!(ui.contains(requis), "garde édition absente : {requis}");
        }
    }

    #[test]
    fn survol_seek_libre_passe_par_changed_mouse_x() {
        // Régression vidéo du 17 déc. : bulle invisible au
        // survol libre. `moved` ne part que bouton pressé et
        // `pointer-event` seulement bouton pressé/relâché
        // (doc Slint) : aucun des deux ne voit le survol.
        // `mouse-x`, lui, est mis à jour par la TouchArea dès
        // que le curseur bouge dessus : le survol passe par
        // `changed mouse-x`, le drag reste sur `moved`.
        let ui = include_str!("../ui/app.slint");
        let debut = ui.find("seek-touch :=").expect("zone seek");
        let zone = &ui[debut..debut + 5200.min(ui.len() - debut)];
        assert!(zone.contains("changed mouse-x"), "survol libre seek absent");
        assert!(
            !zone.contains("PointerEventKind.move"),
            "pointer-event move ne voit pas le survol libre"
        );
        assert!(zone.contains("root.seek-hover("), "bulle seek non alimentée");
        assert!(zone.contains("root.seek-fraction("), "drag seek perdu");
        assert!(zone.contains("changed has-hover"), "fermeture bulle perdue");
    }

    #[test]
    fn miniatures_seek_cablees_bornees_sans_bruit_narrator() {
        // Miniatures au survol façon IINA : second moteur
        // muet paresseux, drapeau nouvelle image avant
        // rendu (sans lui image en retard d'un seek, prouvé
        // sur la DLL), réglages Interface > Miniatures,
        // image sans rôle accessible (Narrator silencieux).
        let main = include_str!("main.rs");
        for requis in [
            "update_seek_thumbnail(",
            "poll_seek_thumbnails(&app, &ui, &prefs)",
            "interface.thumbnails_enabled",
            "interface.thumbnails_remote",
            "interface.thumbnail_width",
            "bubble_geometry_osc_width(",
        ] {
            assert!(main.contains(requis), "câblage miniature absent : {requis}");
        }
        let thumbs = include_str!("seek_thumbnails.rs");
        for requis in [
            "render_update_flags() & 1",
            "pub fn spawn() -> Option<(Self, Receiver<ThumbResponse>)>",
            "CACHE_MAX_BYTES",
            "MAX_CONSECUTIVE_FAILURES",
            "(\"ao\", \"null\")",
        ] {
            assert!(thumbs.contains(requis), "garde miniature absente : {requis}");
        }
        let ui = include_str!("../ui/app.slint");
        let debut = ui.find("Bulle d'aperçu").expect("bulle seek");
        let zone = &ui[debut..debut + 5200.min(ui.len() - debut)];
        assert!(zone.contains("source: root.seek-hover-thumb;"),
            "image miniature absente de la bulle");
        assert!(zone.contains("accessible-role: none;"),
            "bulle miniature redevenue bruyante pour Narrator");
        // Rebords fins (test écran 22 déc.) : 4 pt autour
        // de l'image, pas les 20 pt de l'ancienne bulle.
        assert!(zone.contains("root.seek-hover-thumb-h > 0px ? 4px * root.k : 10px * root.k"),
            "rebords miniature redevenus épais");
    }

    #[test]
    fn inspecteur_fichier_reel_fenetre_separee_non_modale() {
        // Fenêtre > Inspecteur / Ctrl+I : vraie fenêtre
        // séparée façon IINA (cahier §10), plus la carte
        // modale centrée. Recherche, copie des lignes
        // visibles, état vide honnête, géométrie gardée,
        // fermeture = masquage sans quitter ni arrêter le
        // film ; la fenêtre principale ne garde qu'un
        // miroir d'ouverture pour la coche du menu.
        let ui = include_str!("../ui/app.slint").replace("\r\n", "\n");
        let debut = ui.find("export component InspectorWindow")
            .expect("fenêtre inspecteur");
        let zone = &ui[debut..];
        for requis in [
            "preferred-width: 560px;",
            "preferred-height: 640px;",
            "callback query-changed(string);",
            "callback copy-visible();",
            "callback close-window();",
            "public function focus-search()",
            "accessible-label: root.lang-en\n                            ? \"Search the inspector\"",
            "accessible-live-region: polite;",
            "color: Palette.accent;",
            "@image-url(\"assets/panda_transparent.png\")",
            "wrap: word-wrap;",
        ] {
            assert!(zone.contains(requis),
                    "fenêtre inspecteur incomplète : {requis}");
        }
        // Plus aucune carte modale inspecteur dans la
        // fenêtre principale.
        for absent in [
            "inspector-fs",
            "inspector-rows",
            "inspector-closed",
            "inspector-shown",
            "inspector-hide-timer",
        ] {
            assert!(!ui.contains(absent),
                    "ancienne modale inspecteur revenue : {absent}");
        }
        // Dispatch réel des deux entrées, collecte libmpv
        // complète, rafraîchissement fenêtre ouverte,
        // géométrie gardée, et plus aucun stub notice.
        let main = include_str!("main.rs").replace("\r\n", "\n");
        for requis in [
            "\"fenetre.inspecteur\" => toggle_inspector_window(),",
            "\"inspector\" => toggle_inspector_window(),",
            "fn collect_inspector(",
            "\"video-codec\"",
            "\"audio-params/channel-count\"",
            "\"track-list/{i}/demux-bitrate\"",
            "\"chapter-list/{i}/title\"",
            "inspector_refresh_ticks >= 10",
            "InspectorWindow::new()",
            "save_inspector_window_geometry",
            "restore_inspector_window_position",
            "inspector_open: app.get_inspector_open(),",
        ] {
            assert!(main.contains(requis),
                    "branchement inspecteur absent : {requis}");
        }
        assert!(!main.contains(
            "\"fenetre.inspecteur\" => app.set_notice"),
            "stub notice inspecteur revenu");
        assert!(!main.contains(
            "\"inspector\" => app.set_notice"),
            "stub notice Ctrl+I revenu");
    }

    #[test]
    fn a_propos_points_forts_purges_regle1_nami() {
        // Règle n°1 stricte : la fenêtre À propos / Points
        // forts, absente de Nami et sans appelant depuis le
        // menu plat, est purgée en profondeur. Seule la
        // version technique reste, source unique Cargo pour
        // les mises à jour ; l'ancien
        // fichier de géométrie utilisateur n'est ni lu ni
        // écrit, et il n'est pas effacé par le logiciel.
        let ui = include_str!("../ui/app.slint")
            .replace("\r\n", "\n");
        for absent in [
            "AboutWindow",
            "about-flick",
            "Points forts de Pandia",
            "What's New in Pandia",
            "about-open",
            "about-tagline",
            "about-notes",
        ] {
            assert!(!ui.contains(absent),
                    "fenêtre à propos revenue : {absent}");
        }
        let main = include_str!("main.rs")
            .replace("\r\n", "\n");
        let avant_test = main
            .split("fn a_propos_points_forts_purges_regle1_nami")
            .next()
            .unwrap_or("");
        for absent in [
            "AboutWindow",
            "about_window",
            "open_about_window",
            "publish_about_window",
            "save_about_window_geometry",
            "restore_about_window_position",
            "pandia_neuf::about",
            "about-window.txt",
        ] {
            assert!(!avant_test.contains(absent),
                    "moteur à propos revenu : {absent}");
        }
        assert!(avant_test.contains(
            "pandia_neuf::version::current()"),
            "version technique perdue");
        let lib = include_str!("lib.rs");
        assert!(lib.contains("pub mod version;"));
        assert!(!lib.contains("pub mod about;"));
        let version_figee = concat!("0.1", ".0");
        assert!(!main.contains(version_figee),
                "version recopiée en dur dans main.rs");
        assert!(!ui.contains(version_figee),
                "version recopiée en dur dans app.slint");
    }

    #[test]
    fn diagnostic_copiable_purge_regle1_nami() {
        // Règle n°1 stricte : le diagnostic copiable,
        // absent de Nami et sans appelant depuis le menu
        // plat, est purgé. Métriques, journal, veille,
        // mode de données et version technique restent
        // car ils ont encore des appelants réels.
        let lib = include_str!("lib.rs");
        assert!(!lib.contains("pub mod diagnostic;"));
        let main = include_str!("main.rs")
            .replace("\r\n", "\n");
        let avant_test = main
            .split("fn diagnostic_copiable_purge_regle1_nami")
            .next()
            .unwrap_or("");
        for absent in [
            "pandia_neuf::diagnostic",
            "diagnostic::report",
            "Copier les informations de diagnostic",
            "Copy diagnostic information",
        ] {
            assert!(!avant_test.contains(absent),
                    "diagnostic copiable revenu : {absent}");
        }
        let ui = include_str!("../ui/app.slint")
            .replace("\r\n", "\n");
        for absent in [
            "Copier les informations de diagnostic",
            "Copy diagnostic information",
        ] {
            assert!(!ui.contains(absent),
                    "entrée diagnostic revenue : {absent}");
        }
        for requis in [
            "pandia_neuf::metrics::Metrics",
            "pandia_neuf::power::WakeGuard::new()",
            "pandia_neuf::version::current()",
        ] {
            assert!(avant_test.contains(requis),
                    "moteur gardé perdu : {requis}");
        }
    }

    #[test]
    fn boucle_playlist_menu_et_pied_retire() {
        // Barre du bas playlist façon IINA : boucle
        // exclusive partagée menus/pied (plus de cycle
        // loop-file/loop-playlist indépendant qui laissait
        // le modèle en retard sur libmpv), tri nom/chemin
        // synchronisé comme le glisser, ajout en file,
        // durée totale composée côté Rust. CRLF Windows
        // normalisé avant recherche de motifs.
        let main = include_str!("main.rs").replace("\r\n", "\n");
        for requis in [
            "fn apply_loop_mode(",
            "fn read_loop_mode(",
            "current.toggled(target)",
            "PlaylistAction::SortByName | PlaylistAction::SortByPath",
            "PlaylistAction::CycleLoop",
            "action.as_str() == \"add\"",
            "set_playlist_loop_mode",
            "set_playlist_total",
        ] {
            assert!(main.contains(requis),
                    "branchement barre playlist absent : {requis}");
        }
        assert!(
            !main.contains(concat!("\"cycle\", \"loop-", "file\"")),
            "ancien cycle boucle fichier indépendant revenu");
        assert!(
            !main.contains(concat!("\"cycle\", \"loop-", "playlist\"")),
            "ancien cycle boucle playlist indépendant revenu");
        let ui = include_str!("../ui/app.slint").replace("\r\n", "\n");
        for requis in [
            "in-out property <int> playlist-loop-mode: 0;",
            "in-out property <string> playlist-total: \"\";",
            "playlist-total-text := Text {",
        ] {
            assert!(ui.contains(requis),
                    "interface playlist absente : {requis}");
        }
        // Pied playlist retiré (règle n°1 stricte) :
        // boucle et ajout vivent au menu, tri/mélange/
        // vider ne reviennent pas dans la sidebar.
        let sidebar = ui.split("component SidebarPanel").nth(1)
            .and_then(|r| r.split("export component App").next())
            .unwrap_or("");
        for absent in ["panel-footer",
                       "root.playlist-action(\"loop\", 0)",
                       "root.playlist-action(\"sort-name\", 0)",
                       "root.playlist-action(\"shuffle\", 0)",
                       "root.playlist-action(\"clear\", 0)"] {
            assert!(!sidebar.contains(absent),
                "pied playlist revenu : {absent}");
        }
    }

    #[test]
    fn mode_musique_cable_carre_metadonnees_et_retour_exact() {
        // Morceau mode musique : le dispatch ne doit plus
        // être la bascule audio_only+notice d'avant, les
        // ouvertures MP3/film passent par le modèle pur, les
        // métadonnées viennent de libmpv et l'ancienne taille
        // mini sans position a disparu.
        let main = include_str!("main.rs");
        for requis in [
            ".toggle_manual(has_media, audio, &ctx)",
            ".on_media(audio, had_media, &ctx)",
            ".toggle_mini_aspect(&ctx, aspect)",
            "fn apply_music_transition(",
            "fn collect_music_info(",
            "metadata/by-key/{name}",
            "track-list/{i}/albumart",
            "GetMonitorInfoW",
            "Plein écran indisponible en mode musique",
            "\"music-return\" => {",
            // Playlist dépliée §8 : réconciliation tous
            // chemins + marge vidéo basse pochette.
            ".sync_playlist(app.get_playlist_open(), &ctx)",
            ".sync_playlist(false, &ctx)",
            "video-margin-ratio-bottom",
            "WindowAction::MusicPlaylist(rect)",
            // Hauteur playlist tirée : geste, persistance,
            // masquage panneau fermé d'abord, marge affichée.
            ".begin_playlist_drag(&ctx)",
            ".drag_playlist_to(delta, &ctx)",
            ".end_playlist_drag(delta, &ctx)",
            ".cancel_playlist_drag(&ctx)",
            "interface.music_playlist_height",
            "close_all_panels(&app);",
            "bottom_margin_ratio(app.get_compact_interface())",
            // Fenêtre musique animée : glissement 240 ms,
            // contraintes différées, poll suspendu pendant.
            "fn start_window_animation(",
            "pandia_neuf::music_mode::animated_rect(from, to, elapsed)",
            // Déplacée à la main pendant le trajet : la
            // trajectoire suit la main, jamais écrasée.
            "pandia_neuf::music_mode::retarget_window_animation(",
            "window_rect_known(&app)",
            "last_applied = rect;",
            "pandia_neuf::music_mode::should_animate_window(",
            "app.get_animations_enabled()",
            "if !window_animation_running() {",
            "cancel_window_animation();",
        ] {
            assert!(main.contains(requis),
                    "branchement musique absent : {requis}");
        }
        assert!(!main.contains(concat!("pre_mini", "_size")),
                "ancienne taille mini sans position revenue");
        let ui = include_str!("../ui/app.slint");
        for requis in [
            "in-out property <bool> music-mode: false;",
            "in-out property <string> music-title:",
            "in-out property <string> music-subtitle:",
            "in-out property <bool> music-cover: false;",
            "root.music-cover && !root.music-cover-hidden ? transparent : Palette.surface",
            // Zone basse 96 : titre/artiste, contrôles et
            // progression permanents (dépasser IINA),
            // pilule volume rayon 18, bascules
            // playlist/pochette/retour.
            "height: root.music-mode ? root.music-bottom-h",
            "property <bool> music-controls-shown: true;",
            "opacity: root.music-mode ? 1 : 0;",
            "title: \"Pandia\";",
            "border-radius: root.music-mode ? 18px * root.k : root.osc-focus == 8 ? 12px * root.k : 0px;",
            "root.tool-clicked(\"music-return\")",
            // Liste dépliée sous le carré à hauteur tirée,
            // en-tête/onglets masqués, prise sidebar inerte.
            "property <bool> music-expanded: root.music-mode",
            "max(0px, root.height - 300px * root.k)",
            "height: root.music-expanded",
            "property <float> music-list-slide: 0;",
            "animate music-list-slide { duration: root.music-list-dur; easing: ease-in; }",
            // Prise bas hauteur playlist : glisser, double-
            // clic, curseur accessible, Échap annule.
            "callback music-list-drag-started();",
            "callback music-list-drag-ended(float);",
            "callback music-list-reset();",
            "callback music-list-set-height(float);",
            "mouse-cursor: ns-resize;",
            "root.music-list-would-hide ? Palette.danger : Palette.accent-fill",
            "enabled: root.music-expanded && root.panel-id == 1;",
            "enabled: root.open && !root.music-expanded;",
        ] {
            assert!(ui.contains(requis),
                    "interface musique absente : {requis}");
        }
    }
    #[test]
    fn osd_progression_barre_dans_pilule() {
        let ui = include_str!("../ui/app.slint").replace("\r\n", "\n");
        // Deux pilules (normale + modale), chacune avec sa
        // barre enfant : jamais barre sœur fenêtre. La
        // pilule normale porte en plus la rangée d'actions
        // capture entre texte et barre.
        assert_eq!(ui.matches("if root.osd-bar-shown: Rectangle {").count(), 2);
        assert_eq!(ui.matches("wrap: word-wrap;\n        }\n        if root.osd-bar-shown").count(), 1,
            "barre OSD modale hors pilule");
        assert!(ui.contains(
            "if root.screenshot-actions-shown: HorizontalLayout {"
        ));
        assert!(ui.contains("root.notice-shown == root.osd-progress-label"));
    }
    #[test]
    fn panneau_layout_iina_cable() {
        // Garde source du morceau Layout (cahier §5) :
        // réglages persistés appliqués, lignes rapides
        // cliquables aux indices affichés, ajustement
        // fenêtre-vidéo partagé panneau/menu, marges
        // latérales au changement sans toucher la marge
        // basse musique.
        let main = include_str!("main.rs").replace("\r\n", "\n");
        for requis in [
            // apply_preferences publie les deux réglages.
            "pref_bool(&pr,\"interface.edge_to_edge\",true)",
            "pref_bool(&pr,\"interface.compact_interface\",false)",
            "app.set_edge_to_edge(edge_to_edge);",
            "app.set_compact_interface(compact_interface);",
            // Lignes rapides Layout + indices de clic.
            "\"Interface compacte\"",
            "\"Vidéo bord à bord\"",
            "\"Ajuster la fenêtre à la vidéo\"",
            "field_mut(\"interface.compact_interface\")",
            "field_mut(\"interface.edge_to_edge\")",
            "\"Sidebar Réglages\"",
            "\"Sidebar Playlist/Chapitres\"",
            // Verre Layout x3 + verrou aspect + position
            // des contrôles : lignes rapides réelles aux
            // indices 3/4/5, 7 et 9, réglages persistés
            // publiés par apply_preferences.
            "pref_bool(&pr,\"interface.glass_osc\",true)",
            "pref_bool(&pr,\"interface.glass_osd\",true)",
            "app.set_glass_osc(glass.osc);",
            "app.set_glass_osd(glass.osd);",
            "app.set_glass_sidebar(glass.sidebar);",
            "\"Verre des contrôles\"",
            "\"Verre des messages\"",
            "\"Verre du panneau latéral\"",
            "field_mut(\"interface.glass_osc\")",
            "field_mut(\"interface.glass_osd\")",
            "field_mut(\"interface.glass_sidebar\")",
            "\"Verrouiller l'aspect de la fenêtre\"",
            "aspect_lock_refresh.get().is_enabled()",
            concat!("fn toggle_aspect", "_lock("),
            "\"Position des contrôles\"",
            "field_mut(\"interface.osc_position\")",
            "sidebar_left_for_panel(",
            "app.set_sidebar_settings_left(sidebar_settings_left);",
            "app.set_sidebar_playlist_left(sidebar_playlist_left);",
            // Chemin d'ajustement du panneau rapide seul
            // (bras menu purgé, absent de Nami).
            "fn fit_window_to_video(",
            "pandia_neuf::layout::fit_window_size(",
            "pandia_neuf::layout::fit_refusal(ctx)",
            "apply_window_size(\n        app,\n        lock,",
            // Maximisé retiré seulement après validation :
            // le refus part avant tout set_maximized.
            "let was_maximized = app.window().is_maximized();",
            // Marges latérales contenues, écriture au
            // changement, marge basse musique intacte.
            "pandia_neuf::layout::edge_to_edge_margins(",
            "m.set_double(\"video-margin-ratio-left\", desired.0);",
            "m.set_double(\"video-margin-ratio-right\", desired.1);",
            "m.set_double(\"video-margin-ratio-bottom\", desired);",
            "edge_margins_applied = desired;",
            "music_timer.borrow().playlist_expanded()",
        ] {
            assert!(main.contains(requis),
                    "branchement Layout absent : {requis}");
        }
        // Ordre du helper : refus, puis taille, puis
        // seulement démaximisation et application.
        let helper = main.find("fn fit_window_to_video(").expect("helper fit");
        let bloc = &main[helper..(helper + 4200).min(main.len())];
        let refus = bloc.find("fit_refusal").expect("refus");
        let taille = bloc.find("fit_window_size").expect("taille");
        let demax = bloc.find("set_maximized(false)").expect("démaximisation");
        let applique = bloc.find("apply_window_size").expect("application");
        assert!(refus < taille && taille < demax && demax < applique,
                "ordre fit refus/taille/démaximisation/application");
        // Un seul appel du chemin (panneau rapide ; bras
        // menu purgé).
        assert_eq!(main.matches(concat!("match fit_window", "_to_video(")).count(), 1,
                   "chemin fit panneau rapide seul");
        // Verrou aspect : un seul chemin, panneau Layout
        // (définition + un appel).
        assert_eq!(main.matches(concat!("toggle_aspect", "_lock(")).count(), 2,
                   "chemin verrou aspect panneau seul");
    }

    #[test]
    fn etat_vide_sans_accueil_ni_iptv() {
        // Suppression accueil Reprendre + IPTV (décision
        // Redouane 24 déc. 2026, absents de Nami) : état
        // vide sobre seul, aucune carte/récent/monogramme/
        // groupe/en-tête HTTP, dans l'UI comme dans
        // main.rs. Historique, reprise, playlist locale
        // et URL restent branchés.
        let main = include_str!("main.rs").replace("\r\n", "\n");
        let ui = include_str!("../ui/app.slint").replace("\r\n", "\n");
        for requis in [
            "visible: root.empty-shown;",
            "Déposez une vidéo ici",
            "Ctrl+O pour ouvrir un fichier",
            "width: 56px; height: 56px;",
            "spacing: 12px;",
        ] {
            assert!(ui.contains(requis), "état vide absent : {requis}");
        }
        for absent in [
            concat!("Home", "Recent"),
            concat!("recent-", "rows"),
            concat!("resume-", "label"),
            concat!("home-", "large"),
            concat!("logo-", "initials"),
            concat!("playlist-", "grouped"),
            concat!("open-", "recent"),
            concat!("remove-", "recent"),
            concat!("resume-", "last"),
        ] {
            assert!(!ui.contains(absent),
                "accueil/IPTV revenu dans l'UI : {absent}");
        }
        for absent in [
            concat!("Home", "Selection"),
            concat!("home_", "thumbnails"),
            concat!("refresh_", "recents"),
            concat!("poll_home_", "thumbnails"),
            concat!("RowKind::", "Home"),
            concat!("should_open_home_", "context"),
            concat!("headers_not_in_", "mpv"),
            concat!("Http", "Headers"),
            concat!("playlist_collapsed_", "groups"),
            concat!("channel_", "monogram"),
            concat!("expand-", "all\" | \"collapse-", "all"),
        ] {
            assert!(!main.contains(absent),
                "accueil/IPTV revenu dans main.rs : {absent}");
        }
        for requis in [
            "remove_history_entry_at(&app, &history, &history_path, index)",
            "app.on_open_url(move |url|",
            "pandia_neuf::panels::playlist_display_rows(",
            "show_path_in_explorer(&app, &path)",
        ] {
            assert!(main.contains(requis),
                "fonction gardée absente : {requis}");
        }
    }

    #[test]
    fn menu_playlist_complet_iina_cable() {
        // Garde source du menu contextuel playlist complet
        // (cahier §6) : jouer ensuite par le gestionnaire
        // playlist synchronisé, nouvelle fenêtre /
        // Explorateur / corbeille partagés avec
        // l'historique, copier l'adresse pour les flux,
        // nature de la ligne calculée à la composition
        // du menu (ouverture ; le refresh audio du menu
        // plat est purgé avec le contexte mort).
        let main = include_str!("main.rs").replace("\r\n", "\n");
        for requis in [
            "RowAction::PlayNext",
            "app.invoke_playlist_action(\"play-next\".into(), playlist_row)",
            "PlaylistAction::PlayNext(i)",
            "after_model.play_next(i)",
            "RowAction::CopyAddress",
            "RowAction::OpenBrowser",
            "after_model.play_next_selected()",
            "pandia_neuf::launch::is_browser_url",
            "pandia_neuf::launch::open_in_browser(&path)",
            "copy_to_clipboard_async(path, move |ok|",
            "(_, RowAction::OpenNewWindow)",
            "(_, RowAction::ShowExplorer)",
            "(_, RowAction::Trash)",
            "pandia_neuf::launch::is_stream_url",
            "pandia_neuf::trash::history_trash_enabled(path)",
            // Sous-titres associés/ajouter/mauvais (§6) :
            // capture unique à l'ouverture, dispatch
            // courant par le flux existant, non-courant en
            // association en attente, retrait sans
            // suppression de fichier.
            concat!("capture_row_", "subtitles(&identity, missing)"),
            "RowAction::AssociatedSubtitle(n)",
            "RowAction::AddSubtitle",
            "RowAction::RemoveSubtitle",
            "associate_row_subtitle(",
            "SavedTrack::pending_external(subtitle)",
            "clear_track_choice(",
            "pandia_neuf::launch::SUBTITLE_EXTENSIONS",
        ] {
            assert!(main.contains(requis),
                    "branchement menu playlist absent : {requis}");
        }
        // Plus aucun refus « depuis l'historique seulement »
        // pour la playlist : les actions sont réelles.
        assert!(!main.contains(concat!("depuis l’historique ", "seulement")),
                "ancien refus playlist encore présent");
        // Une composition du menu de ligne calcule la
        // nature flux/local (ouverture).
        // 1 composition × (déstructuration + passage).
        assert_eq!(main.matches(concat!("is_str", "eam,\n")).count(), 2,
            "nature de ligne à la composition");
        assert_eq!(main.matches(concat!("browser_ena", "bled,\n")).count(), 1,
            "navigateur passé à la composition");
        // État sous-titres capturé passé à la
        // composition, scan une seule fois à l'ouverture.
        assert_eq!(main.matches(concat!("&target.", "subtitles,")).count(), 1,
            "sous-titres capturés à la composition");
        assert_eq!(main.matches(concat!("capture_row_", "subtitles(&identity")).count(), 1,
            "scan des associés à l'ouverture seulement");
    }

    #[test]
    fn verification_mise_a_jour_demarrage_cablee() {
        // Garde source : le réglage démarrage n'est plus
        // mort, le dossier surveillé est lu au démarrage
        // et au menu, bandeau actionnable seulement,
        // jamais d'installation automatique ni de canal
        // réseau.
        let main = include_str!("main.rs").replace("\r\n", "\n");
        for requis in [
            "pref_bool(&pr,\"general.check_updates\",true)",
            "pref_text(&pr,\"general.update_folder\")",
            "scan_watched_update(",
            "should_offer_update(",
            "check_local_update(&app, &update_folder)",
            "set_update_banner_version(",
            "on_update_banner_action(",
            "general.ignored_update_version",
            "is_network_path(folder, drive_is_remote)",
            "MAX_WATCHED_PACKAGES",
            "MAX_VERSION_BYTES",
            "read_package_notes(", "parse_release_notes", "set_update_banner_notes(",
        ] {
            assert!(main.contains(requis),
                    "branchement mise à jour démarrage absent : {requis}");
        }
        assert!(!main.contains(concat!("canal réseau ", "non branché")),
                "ancien réglage mort encore présent");
    }

    #[test]
    fn sidebar_historique_onglet_nami() {
        // Règle n°1 : chez Nami, Playlist/Chapters/History
        // sont trois onglets de la même sidebar liste.
        // L'ancien panneau historique séparé inouvrable
        // (3) est purgé, l'onglet 2 branche le moteur
        // historique existant, la fenêtre Ctrl+H reste.
        let main = include_str!("main.rs").replace("\r\n", "\n");
        let ui = include_str!("../ui/app.slint")
            .replace("\r\n", "\n");
        for present in [
            "fn history_sidebar_open(app: &App) -> bool",
            "app.get_playlist_open() && app.get_playlist_tab() == 2",
            "(1, 2) => { // Ouvrir une ligne désarme un",
            "history-mode: root.playlist-open && root.playlist-tab == 2;",
            "history-remove(i) => { root.history-remove(i); }",
        ] {
            assert!(main.contains(present)
                || ui.contains(present),
                "onglet historique absent : {present}");
        }
        for absent in [
            concat!("settings_panel", " == ", "3"),
            concat!("settings-panel", " == ", "3"),
            concat!("panel-id", " == ", "3"),
            concat!("invoke_panel_item", "(3"),
        ] {
            assert!(!main.contains(absent)
                && !ui.contains(absent),
                "ancien panneau historique revenu : {absent}");
        }
    }

    #[test]
    fn contexte_menu_mort_purge_regle1_nami() {
        // Garde source : le contexte du menu plat ne
        // porte plus que les champs lus par sa
        // construction ; les anciennes coches des menus
        // par familles et le refresh audio du menu sont
        // purgés, les voisins vivants (pistes de
        // sous-titres, périphérique aux réglages
        // rapides, format/rotation des réglages rapides)
        // restent.
        let main = include_str!("main.rs").replace("\r\n", "\n");
        let menus = include_str!("menus.rs").replace("\r\n", "\n");
        for absent in [
            concat!("pub speed", ": f64"),
            concat!("pub audio_", "devices"),
            concat!("pub can_delete_", "current_file"),
            concat!("enum Side", "bar"),
            concat!("enum Aspect", "Ratio"),
            concat!("enum Rota", "tion"),
        ] {
            assert!(!menus.contains(absent),
                    "contexte menu mort revenu : {absent}");
        }
        for absent in [
            concat!("audio_refresh_", "pending"),
            concat!("ctx.audio_", "devices"),
            concat!("chapter_", "labels"),
            concat!("video_", "labels"),
        ] {
            assert!(!main.contains(absent),
                    "lecture menu morte revenue : {absent}");
        }
        for requis in [
            "subtitle_track_labels: sub_labels",
            "playlist_tab_open:",
            "quick_settings_open:",
            "PlayerEvent::AudioDeviceChanged(_)",
        ] {
            assert!(main.contains(requis),
                    "voisin vivant du menu absent : {requis}");
        }
    }

    #[test]
    fn rafraichissement_navigation_menu_purge_regle1_nami() {
        // Garde source : le moteur générique de
        // rafraîchissement de navigation de menu, sans
        // appelant de production (tests seulement), est
        // purgé avec sa restauration de sélection, le
        // parent de niveau et la clé stable des éléments ;
        // les voisins vivants (ouverture menu plat, clic
        // droit, ligne, chemin du titre, clavier) restent.
        let nav = include_str!("menu_nav.rs")
            .replace("\r\n", "\n");
        let menus = include_str!("menus.rs")
            .replace("\r\n", "\n");
        let ctx = include_str!("context_menu.rs")
            .replace("\r\n", "\n");
        for absent in [
            concat!("refresh", "_menus"),
            concat!("restore", "_selection"),
            concat!("parent", "_id"),
            concat!("stable", "_key"),
        ] {
            assert!(!nav.contains(absent)
                && !menus.contains(absent)
                && !ctx.contains(absent),
                "rafraîchissement menu mort revenu : {absent}");
        }
        for requis in [
            "pub fn open(menus: Vec<Menu>, family: usize)",
            "pub fn open_context(",
            "pub fn open_row_context(",
            "pub fn open_title_context(",
            "pub fn handle_key(",
            "pub fn hover_visible(",
            "pub fn click_visible(",
        ] {
            assert!(nav.contains(requis),
                    "voisin vivant navigation menu absent : {requis}");
        }
    }

    #[test]
    fn verification_mise_a_jour_manuelle_menu_nami() {
        // Garde source : l'entrée menu façon Nami
        // dispatch vers le geste manuel, réseau configuré
        // en manuel immédiat (jamais l'intervalle de
        // démarrage), sinon paquet local ; le réglage
        // automatique ne bloque pas le geste explicite.
        let main = include_str!("main.rs").replace("\r\n", "\n");
        for requis in [
            "fn check_updates_manually(",
            "check_network_update(app, network, ignored, true)",
            "check_local_update(app, &folder)",
            "\"pandia.mises_a_jour\" => {",
            "check_updates_manually(&app, &prefs)",
        ] {
            assert!(main.contains(requis),
                    "branchement mise à jour manuelle absent : {requis}");
        }
    }

    #[test]
    fn bouton_verifier_maintenant_reglages_nami() {
        // Garde source : le bouton des Réglages complets
        // (kind 9, section Mises à jour) dispatch vers le
        // même geste manuel que le menu, sans champ
        // stocké ni moteur dupliqué ; l'interface le rend
        // en bouton accessible focusable, statut version
        // secondaire à côté, contrôles 32 rayon 4.
        let main = include_str!("main.rs").replace("\r\n", "\n");
        let ui = include_str!("../ui/app.slint")
            .replace("\r\n", "\n");
        for requis in [
            "CHECK_UPDATES_NOW_ID",
            "check_updates_now_label(en)",
            "9, false, false, false, true",
        ] {
            assert!(main.contains(requis),
                    "bouton Vérifier maintenant absent : {requis}");
        }
        // Deux appels au geste manuel exactement :
        // entrée de menu et bouton des Réglages.
        let prod = main.split("\nmod tests {")
            .next().unwrap_or("");
        assert_eq!(
            prod.matches("check_updates_manually(&app, &prefs)")
                .count(),
            2,
            "menu + Réglages, aucun troisième moteur");
        for requis in [
            "item.kind == 9",
            "action-touch := TouchArea",
        ] {
            assert!(ui.contains(requis),
                    "rendu bouton Vérifier absent : {requis}");
        }
    }

    #[test]
    fn tailles_fenetre_clavier_nami() {
        // Garde source : les six actions clavier façon
        // Nami dispatchent vers le même helper, modèle
        // pur centré/borné, ajustement réglages rapides
        // gardé, aucun menu ajouté pour les tailles.
        let main = include_str!("main.rs").replace("\r\n", "\n");
        let prod = main.split("\nmod tests {")
            .next().unwrap_or("");
        for requis in [
            "fn resize_window_keyboard(",
            "\"window-half\" | \"window-actual\"",
            "window_size_at_aspect(",
            "centered_window_position(",
            "fn fit_window_to_video(",
        ] {
            assert!(prod.contains(requis),
                    "taille fenêtre clavier absente : {requis}");
        }
        assert_eq!(
            prod.matches("resize_window_keyboard(").count(),
            2,
            "définition + dispatch unique");
    }

    #[test]
    fn curseurs_panneau_rapide_cables() {
        // Garde source : les familles de curseurs
        // (vidéo 3..7, délai audio 0, égaliseur vertical
        // bloc ligne 3 et rappels de bande 3..12,
        // taille/délai/positions sous-titres 0/1/2/4)
        // passent par la même pose bornée, le glisser ne
        // sauvegarde ni ne republie qu'au final, Échap
        // restaure le départ, Narrator a pas et SetValue.
        let main = include_str!("main.rs").replace("\r\n", "\n");
        let ui = include_str!("../ui/app.slint").replace("\r\n", "\n");
        for requis in [
            "fn apply_quick_slider(",
            "fn quick_slider_value(",
            "fn equalizer_panel_set(",
            "app.on_panel_set(",
            "app.on_panel_set_text(",
            "parse_slider_input(&text)",
            "if lang_en { \"Brightness\" } else { \"Luminosité\" }",
            "panel_stepper(\"Position\".into()",
            "if lang_en { \"Secondary\" } else { \"Secondaire\" }",
            "if lang_en { \"Size\" } else { \"Taille\" }",
            "if lang_en { \"Subtitle delay\" } else { \"Délai des sous-titres\" }",
            "panel_equalizer(gains)",
            "fn panel_equalizer(",
            "format_delay_secs(q.audio_delay_secs())",
            "format_delay_secs(q.sub_delay_secs())",
        ] {
            assert!(main.contains(requis),
                    "branchement curseur absent : {requis}");
        }
        for requis in [
            "callback panel-set(int, float, bool);",
            "callback panel-set(int, int, float, bool);",
            "callback panel-set-text(int, string);",
            "callback panel-set-text(int, int, string);",
            "commit-slider-edit(i, self.text)",
            "cancel-slider-edit()",
            "cancel-slider-drag()",
            "accessible-action-set-value(value)",
            "root.slider-at(item.step-min,",
            "item.step-precision,",
            "root.slider-text(",
            "Palette.accent-fill",
            "eq-gains: [float],",
            "if item.kind == 8: Rectangle {",
            "for gain[b] in item.eq-gains:",
            "root.panel-set(3 + b,",
            "root.panel-step(3 + b,",
            "root.commit-slider-edit(\n                                                3 + b, self.text)",
            "accessible-value-minimum: -12;",
            "Key.PageUp",
            "eq-block: root.settings-panel == 2",
        ] {
            assert!(ui.contains(requis),
                    "interface curseur absente : {requis}");
        }
        // Plus de rangées monter/descendre position : le
        // curseur les remplace, réinitialisations gardées.
        assert!(!main.contains(concat!("Position : mon", "ter")),
                "ancienne rangée monter encore présente");
        assert!(!main.contains(concat!("Position : descen", "dre")),
                "ancienne rangée descendre encore présente");
        // Plus de lignes horizontales de bandes : le bloc
        // vertical les remplace sans doublon.
        assert!(!main.contains(concat!(
            concat!("EQ_FREQUENCIES_HZ.iter()", ".enumerate()"))),
            "anciennes lignes de bandes encore présentes");
        // Plus de rangées +/− délai/taille : les curseurs
        // les remplacent sans doublon.
        for ancien in [
            concat!("Délai audio +", "0,1 s"),
            concat!("Délai +", "0,1 s"),
            concat!("Taille +", "10 %"),
        ] {
            assert!(!main.contains(ancien),
                    "ancienne rangée encore présente : {ancien}");
        }
    }

    #[test]
    fn garde_ouverture_sans_retrecissement() {
        // Défaut écran 22 déc. : plus aucun 1280×720 imposé
        // à l'ouverture, un seul helper partagé fichier/URL
        // (définition + deux appels), gardes maximisé/plein
        // écran/réduit dans le modèle pur layout.
        let main = include_str!("main.rs").replace("\r\n", "\n");
        let prod = main.split("\nmod tests {").next().unwrap_or("");
        assert!(!prod.contains(
            "WindowSize::new(1280.0, 720.0)"),
            "1280x720 inconditionnel revenu à l'ouverture");
        assert_eq!(prod.matches("grow_window_for_open(").count(), 3,
                   "helper + appels fichier et URL attendus");
        assert!(prod.contains("open_media_window_size("));
        assert!(prod.contains("app.window().is_maximized()"));
        assert!(prod.contains("app.window().is_minimized()"));
    }
}
