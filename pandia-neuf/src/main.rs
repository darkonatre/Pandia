//! Prototype 0B : composition vidéo libmpv (render API
//! OpenGL) sous l'interface Slint, barre OSC proportion IINA,
//! mesures intégrées. Local seulement, rien distribué.

use pandia_neuf::events::{EventQueue, PlayerEvent};
use pandia_neuf::history::History;
use pandia_neuf::metrics::Metrics;
use pandia_neuf::mpv::Mpv;
use pandia_neuf::settings::Settings;
use pandia_neuf::panels::{Chapter, Chapters, Playlist, PlaylistItem, Preferences, QuickSettings};
use pandia_neuf::state::PlayerState;
use slint::{ComponentHandle, GraphicsAPI, RenderingState};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

slint::include_modules!();

static REDRAW_PENDING: AtomicBool = AtomicBool::new(false);
static PRE_MINI_SIZE: std::sync::Mutex<(f32,f32)> = std::sync::Mutex::new((1280.0,720.0));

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
    matches!(
        path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref(),
        Some("mp3" | "flac" | "ogg" | "m4a" | "wav" | "opus" | "aac")
    )
}

fn refresh_recents(app: &App, history: &History) {
    let titles: Vec<slint::SharedString> = history
        .recents
        .iter()
        .map(|r| {
            if r.title.is_empty() { r.path.clone().into() } else { r.title.clone().into() }
        })
        .collect();
    app.set_recent_titles(slint::ModelRc::new(slint::VecModel::from(titles)));
    match history.recents.first().and_then(|r| r.resume_at().map(|at| (r, at))) {
        Some((r, at)) => app.set_resume_label(
            format!("Reprendre {} à {}", r.title, pandia_neuf::fmt_time(at)).into(),
        ),
        None => app.set_resume_label("".into()),
    }
}

fn menu_labels(items: &[pandia_neuf::menus::MenuItem]) -> (Vec<String>, Vec<bool>, Vec<String>) {
    let mut ids=Vec::new(); let mut en=Vec::new(); let mut labels=Vec::new();
    for it in items {
        ids.push(it.id.clone()); en.push(it.enabled && !it.separator);
        labels.push(if it.separator { "────────".into() } else {
            format!("{}{}{}{}", if it.checked==Some(true){"✓ "}else{"   "}, it.label,
                if it.submenu.is_empty(){""}else{"  ▸"},
                it.shortcut.as_ref().map(|sc| format!("   {sc}")).unwrap_or_default()) });
    }
    (ids, en, labels)
}
fn show_menu(app: &App, title: &str, items: &[pandia_neuf::menus::MenuItem],
             ids: &Rc<RefCell<Vec<String>>>, en: &Rc<RefCell<Vec<bool>>>) {
    let (i,e,labels)=menu_labels(items);
    *ids.borrow_mut()=i; *en.borrow_mut()=e;
    app.set_menu_title(title.into());
    app.set_menu_items(slint::ModelRc::new(slint::VecModel::from(labels.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())));
    app.set_menu_open(true);
}
/// Ouvre un dossier (ou révèle un fichier) dans l'Explorateur /
/// Finder / gestionnaire de fichiers du système.
fn open_in_explorer(path: &std::path::Path, reveal: bool) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut c = std::process::Command::new("explorer");
        if reveal {
            c.arg(format!("/select,{}", path.display()));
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
        .map_err(|e| format!("Ouverture impossible : {e}"))
}

/// Copie du texte dans le presse-papiers système (clip / pbcopy /
/// wl-copy / xclip). `false` si aucun outil n'a accepté.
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
        if let Some(stdin) = child.stdin.as_mut() {
            let _ = stdin.write_all(text.as_bytes());
        }
        if child.wait().map(|s| s.success()).unwrap_or(false) {
            return true;
        }
    }
    false
}

/// Ouvre une nouvelle fenêtre Pandia (nouveau processus) sur un
/// fichier ou une adresse.
fn spawn_new_window(arg: &str) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("Nouvelle fenêtre impossible : {e}"))?;
    std::process::Command::new(exe)
        .arg(arg)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Nouvelle fenêtre impossible : {e}"))
}

/// Choisit un fichier et l'ouvre dans une nouvelle fenêtre.
fn pick_and_spawn_new_window(app: &App) {
    if let Some(path) = rfd::FileDialog::new()
        .add_filter("Médias", &["mkv", "mp4", "avi", "mov", "webm", "mp3", "flac", "ogg", "m4a", "wav"])
        .pick_file()
    {
        if let Err(e) = spawn_new_window(&path.to_string_lossy()) {
            app.set_notice(e.into());
        }
    }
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

/// Ramène la fenêtre au premier plan et lui donne le focus.
fn focus_window(app: &App) {
    use slint::winit_030::WinitWindowAccessor;
    app.window().set_minimized(false);
    app.window().with_winit_window(|w| w.focus_window());
}

/// Ouvre le journal s'il existe, sinon dit honnêtement pourquoi
/// il n'y en a pas.
fn open_log(app: &App) {
    let log = Settings::data_dir().join("pandia-neuf.log");
    if log.exists() {
        if let Err(e) = open_in_explorer(&log, true) {
            app.set_notice(e.into());
        }
    } else {
        app.set_notice("Aucun journal pour le moment (activation dans Réglages > Avancé)".into());
    }
}

fn pref_bool(pr:&Preferences,id:&str,d:bool)->bool{pr.field(id).and_then(|f|f.as_bool()).unwrap_or(d)}
fn pref_num(pr:&Preferences,id:&str,d:f64)->f64{pr.field(id).and_then(|f|f.as_number()).unwrap_or(d)}
fn pref_text(pr:&Preferences,id:&str)->String{pr.field(id).and_then(|f|f.as_text()).unwrap_or("").to_string()}
fn pref_choice(pr:&Preferences,id:&str)->usize{match pr.field(id).map(|f|&f.value){Some(pandia_neuf::panels::SettingValue::Choice(c))=>*c,_=>0}}
fn apply_preferences(app:&App, pr:&Preferences, player:&Rc<RefCell<Option<Mpv>>>, osc_delay_ms:&Rc<std::cell::Cell<u64>>) {
    app.set_animations_enabled(pref_bool(pr,"interface.animations",true));
    app.set_light_theme(pref_choice(pr,"interface.theme")==1);
    app.set_show_title(pref_bool(pr,"interface.show_title_bar",true));
    app.set_osc_position(pref_choice(pr,"interface.osc_position") as i32);
    app.set_hide_cursor(pref_bool(pr,"interface.hide_cursor",true));
    app.set_lang_en(pref_choice(pr,"general.language")==2);
    app.set_sidebar_w(pref_num(pr,"interface.sidebar_width",360.0) as f32);
    osc_delay_ms.set((pref_num(pr,"interface.osc_hide_delay",3.0)*1000.0) as u64);
    app.set_shortcut_play(pref_text(pr,"shortcuts.play_pause").into());
    app.set_shortcut_fullscreen(pref_text(pr,"shortcuts.fullscreen").into());
    app.set_shortcut_mute(pref_text(pr,"shortcuts.mute").into());
    app.set_shortcut_screenshot(pref_text(pr,"shortcuts.screenshot").into());
    if let Some(m)=player.borrow().as_ref() {
        for (k,v) in pr.mpv_properties() { m.set_string(&k,&v); }
        let log = if pref_bool(pr,"advanced.logging",false) {
            Settings::data_dir().join("pandia-neuf.log").to_string_lossy().into_owned()
        } else { String::new() };
        m.set_string("log-file",&log);
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let boot = Instant::now();
    let settings_path = Settings::data_dir().join("settings.txt");
    let settings = Settings::load_from(&settings_path);

    let history_path = History::file();
    let history = Rc::new(RefCell::new(History::load_from(&history_path)));
    let current_path: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));
    let pending_resume: Rc<RefCell<Option<f64>>> = Rc::new(RefCell::new(None));

    let app = App::new()?;
    // Accueil IINA : petite fenêtre 560x440, pas un plein écran.
    app.window().set_size(slint::LogicalSize::new(
        pandia_neuf::layout::WELCOME_W,
        pandia_neuf::layout::WELCOME_H,
    ));
    refresh_recents(&app, &history.borrow());
    let state = Rc::new(RefCell::new(PlayerState::new()));
    let metrics = Rc::new(RefCell::new(Metrics::new()));
    let osc_deadline = Rc::new(RefCell::new(Instant::now()));
    let osc_delay_ms = Rc::new(std::cell::Cell::new(2500u64));
    let playlist = Rc::new(RefCell::new(Playlist::new()));
    let quick = Rc::new(RefCell::new(QuickSettings::new()));
    let prefs = Rc::new(RefCell::new({
        let mut pr = Preferences::new();
        if let Ok(t) = std::fs::read_to_string(Settings::data_dir().join("preferences.txt")) { pr.deserialize(&t); }
        pr
    }));
    let menu_ids: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let menu_enabled: Rc<RefCell<Vec<bool>>> = Rc::new(RefCell::new(Vec::new()));
    let menu_current: Rc<RefCell<Vec<pandia_neuf::menus::MenuItem>>> = Rc::new(RefCell::new(Vec::new()));
    let editing_field: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));
    // Dernier contexte de menu construit (bornes des ids dynamiques),
    // premier-plan permanent, et cible de la saisie d'adresse.
    let menu_context: Rc<RefCell<pandia_neuf::menus::MenuContext>> =
        Rc::new(RefCell::new(Default::default()));
    let always_on_top = Rc::new(std::cell::Cell::new(false));
    let url_new_window = Rc::new(std::cell::Cell::new(false));
    let chapters: Rc<RefCell<Chapters>> = Rc::new(RefCell::new(Chapters::new([])));

    let player: Rc<RefCell<Option<Mpv>>> = Rc::new(RefCell::new(None));
    match Mpv::new() {
        Ok(m) => {
            if !m.refused_options.is_empty() {
                eprintln!("[pandia-neuf] options refusées par libmpv : {:?}", m.refused_options);
            }
            *player.borrow_mut() = Some(m);
        }
        Err(e) => {
            eprintln!("[pandia-neuf] {e}");
            app.set_notice(format!("libmpv indisponible : {e}").into());
        }
    }

    // Événements libmpv -> file coalescente -> interface.
    let (tx, rx) = std::sync::mpsc::sync_channel::<PlayerEvent>(256);
    if let Some(m) = player.borrow_mut().as_mut() {
        m.spawn_event_thread(tx);
        m.set_double("volume", settings.volume);
    }
    app.set_volume(settings.volume as f32);
    apply_preferences(&app,&prefs.borrow(),&player,&osc_delay_ms);
    { // Utilitaires au démarrage + vérification bibliothèque
        let pr=prefs.borrow();
        if pref_bool(&pr,"utilities.clear_cache_on_start",false) {
            let _=std::fs::remove_dir_all(Settings::data_dir().join("cache"));
        }
        let days=pref_num(&pr,"utilities.keep_logs_days",7.0);
        let log=Settings::data_dir().join("pandia-neuf.log");
        if let Ok(meta)=std::fs::metadata(&log) {
            if let Ok(modified)=meta.modified() {
                if modified.elapsed().map(|e|e.as_secs() as f64>days*86400.0).unwrap_or(false) { let _=std::fs::remove_file(&log); }
            }
        }
        if pref_bool(&pr,"utilities.verify_library_on_start",true) {
            let mut h=history.borrow_mut();
            let before=h.recents.len();
            h.recents.retain(|r| r.path.contains("://") || std::path::Path::new(&r.path).exists());
            if h.recents.len()!=before { let _=h.save_to(&history_path); }
            drop(h); refresh_recents(&app,&history.borrow());
        }
        if pref_bool(&pr,"general.check_updates",true) {
            eprintln!("[pandia-neuf] vérification mises à jour : canal séparé non branché");
        }
    }
    let _timer = {
        let weak = app.as_weak();
        let state = state.clone();
        let metrics = metrics.clone();
        let osc_deadline = osc_deadline.clone();
        let player_timer = player.clone();
        let history_timer = history.clone();
        let current_timer = current_path.clone();
        let resume_timer = pending_resume.clone();
        let history_path_timer = history_path.clone();
        let playlist_timer = playlist.clone();
        let prefs_timer = prefs.clone();
        let mut last_save = Instant::now();
        let mut interpolation_applied = false;
        let mut notice_seen = String::new(); let mut notice_since = Instant::now();
        // Minuterie d'interface 100 ms : elle ne lit que le
        // canal d'événements (aucun polling libmpv) et met à
        // jour la ligne de mesures du prototype.
        let timer = slint::Timer::default();
        timer.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(100), move || {
            let Some(app) = weak.upgrade() else { return };
            let mut queue = EventQueue::new(256);
            while let Ok(ev) = rx.try_recv() {
                queue.push(ev);
            }
            let mut s = state.borrow_mut();
            for ev in queue.drain() {
                match ev {
                    PlayerEvent::Position(p) => s.position_s = p,
                    PlayerEvent::Duration(d) => s.duration_s = d,
                    PlayerEvent::Paused(p) => s.paused = p,
                    PlayerEvent::Volume(v) => s.volume = v,
                    PlayerEvent::Speed(v) => s.speed = v,
                    PlayerEvent::Title(t) => {
                        if !t.is_empty() { s.title = t; }
                    }
                    PlayerEvent::FileLoaded => {
                        app.set_has_media(true);
                        app.set_notice("".into());
                        if let Some(at) = resume_timer.borrow_mut().take() {
                            if let Some(m) = player_timer.borrow().as_ref() {
                                m.command(&["seek", &format!("{at}"), "absolute"]);
                            }
                            app.set_notice(
                                format!("Reprise à {}", pandia_neuf::fmt_time(at)).into());
                        }
                    }
                    PlayerEvent::PlaylistPos(pos) => {
                        if pos >= 0 {
                            let mut pl=playlist_timer.borrow_mut();
                            pl.set_current(pos as usize);
                            if let Some(it)=pl.items().get(pos as usize).cloned() {
                                *current_timer.borrow_mut()=it.path.to_string_lossy().into_owned();
                                s.open_media(it.title.clone(), is_audio(&it.path));
                                app.set_has_media(true);
                            }
                        }
                    }
                    PlayerEvent::Path(path) => {
                        if !path.is_empty() {
                            *current_timer.borrow_mut()=path.clone();
                            let mut pl=playlist_timer.borrow_mut();
                            if let Some(i)=pl.items().iter().position(|it| it.path.to_string_lossy()==path) { pl.set_current(i); }
                        }
                    }
                    PlayerEvent::EndFile(reason) => {
                        use pandia_neuf::events::EndFileReason;
                        match reason {
                            EndFileReason::Eof => {
                                let (cur,len)={let pl=playlist_timer.borrow();(pl.current_index(),pl.len())};
                                if let Some(i)=cur.filter(|i| i+1<len) {
                                    let _=i;
                                    if let Some(m)=player_timer.borrow().as_ref() { m.command(&["playlist-next"]); m.set_flag("pause",false); }
                                } else if pref_bool(&prefs_timer.borrow(),"general.quit_after_playback",false) {
                                    let _=slint::quit_event_loop();
                                } else { s.paused=true; }
                            }
                            EndFileReason::Redirect => {}
                            _ => { s.paused=true; }
                        }
                    }
                    PlayerEvent::Error(e) => {
                        s.close_media();
                        app.set_has_media(false);
                        app.set_audio_only(false);
                        app.set_notice(e.into());
                        app.window().set_size(slint::LogicalSize::new(
                            pandia_neuf::layout::WELCOME_W,
                            pandia_neuf::layout::WELCOME_H,
                        ));
                    }
                    PlayerEvent::FrameDrops(d) => {
                        // Filet stabilité : qualité totale par
                        // défaut, mais si les images tombent en
                        // masse on coupe l'interpolation à chaud
                        // plutôt que saccader (journalisé).
                        if d > 120 && !s.interpolation_cut {
                            s.interpolation_cut = true;
                            app.set_notice(
                                "Images perdues : interpolation coupée pour garder la fluidité".into());
                            eprintln!("[pandia-neuf] frame-drop-count={d} : interpolation coupée");
                        }
                    }
                }
            }
            if s.interpolation_cut && !interpolation_applied {
                interpolation_applied = true;
                if let Some(m) = player_timer.borrow().as_ref() {
                    m.set_string("interpolation", "no");
                }
            }
            if !s.interpolation_cut && interpolation_applied {
                interpolation_applied = false;
                if let Some(m) = player_timer.borrow().as_ref() {
                    m.set_string("interpolation", "yes");
                }
            }
            s.sanitize();
            // Sauvegarde reprise toutes les 5 s de lecture.
            if s.has_media && last_save.elapsed().as_secs() >= 5 {
                last_save = Instant::now();
                let path = current_timer.borrow().clone();
                if !path.is_empty() && pref_bool(&prefs_timer.borrow(),"general.record_history",true) {
                    let mut h = history_timer.borrow_mut();
                    h.update_progress(&path, s.position_s, s.duration_s);
                    let _ = h.save_to(&history_path_timer);
                }
            }
            app.set_paused(s.paused);
            app.set_speed(s.speed as f32);
            app.set_audio_only(s.mode == pandia_neuf::state::MainMode::Music);
            app.set_media_title(s.title.clone().into());
            app.set_progress(s.progress());
            app.set_pos_label(pandia_neuf::fmt_time(s.position_s).into());
            app.set_dur_label(pandia_neuf::fmt_time(s.duration_s).into());
            app.set_volume(s.volume as f32);
            let w = app.window().size().width as f32
                / app.window().scale_factor().max(0.1);
            app.set_k(pandia_neuf::layout::proportion_k(w));
            app.set_metrics_line(metrics.borrow().summary().into());
            // OSD : sortie après 3 s (fondu côté UI à venir)
            let notice = app.get_notice().to_string();
            if notice != notice_seen { notice_seen = notice.clone(); notice_since = Instant::now(); }
            else if !notice.is_empty() && notice_since.elapsed().as_secs() >= 3 { app.set_notice("".into()); }
            // Auto-masquage OSC façon IINA : visible en pause,
            // fondu 250 ms après 2,5 s sans pointeur en lecture.
            if s.has_media && !s.paused && Instant::now() > *osc_deadline.borrow() {
                app.set_osc_visible(false);
            } else if s.has_media {
                app.set_osc_visible(true);
            }
        });
        timer
    };

    // Composition : rendu libmpv en BeforeRendering, sous l'UI.
    {
        let weak_box = Box::new(app.as_weak());
        let weak_ptr = Box::into_raw(weak_box) as *mut std::ffi::c_void;
        let weak = app.as_weak();
        let player = player.clone();
        let metrics = metrics.clone();
        app.window().set_rendering_notifier(move |st, api| {
            let Some(app) = weak.upgrade() else { return };
            match st {
                RenderingState::RenderingSetup => {
                    if let GraphicsAPI::NativeOpenGL { .. } = api {
                        if let Some(m) = player.borrow_mut().as_mut() {
                            if let Err(e) = m.init_render(on_mpv_frame, weak_ptr) {
                                app.set_notice(e.into());
                            }
                        }
                    } else {
                        app.set_notice(
                            "Backend non OpenGL : relancer avec SLINT_BACKEND=winit-femtovg".into(),
                        );
                    }
                }
                RenderingState::BeforeRendering => {
                    if app.get_has_media() {
                        if let Some(m) = player.borrow().as_ref() {
                            let size = app.window().size();
                            let t = Instant::now();
                            m.render(size.width as i32, size.height as i32);
                            metrics.borrow_mut()
                                .record_render((size.width, size.height), t.elapsed());
                        }
                    }
                }
                RenderingState::RenderingTeardown => {
                    if let Some(m) = player.borrow_mut().as_mut() {
                        m.teardown_render_gl();
                    }
                    REDRAW_PENDING.store(false, Ordering::Release);
                }
                _ => {}
            }
        })?;
    }

    let open_path = {
        let player = player.clone();
        let state = state.clone();
        let weak = app.as_weak();
        let history = history.clone();
        let history_path = history_path.clone();
        let current_path = current_path.clone();
        let pending_resume = pending_resume.clone();
        let playlist_open = playlist.clone();
        let prefs_open = prefs.clone();
        move |path: std::path::PathBuf| {
            let title = path.file_name().map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let key = path.to_string_lossy().into_owned();
            *pending_resume.borrow_mut() = if pref_bool(&prefs_open.borrow(),"general.resume_playback",true) {
                history.borrow().find(&key).and_then(|r| r.resume_at()) } else { None };
            *current_path.borrow_mut() = key.clone();
            if pref_bool(&prefs_open.borrow(),"general.record_history",true) {
                let mut h = history.borrow_mut();
                h.touch(&key, &title, is_audio(&path));
                let _ = h.save_to(&history_path);
            }
            let (idx, is_new, total) = {
                let mut pl = playlist_open.borrow_mut();
                let existed = pl.items().iter().position(|it| it.path == path);
                pl.add(PlaylistItem::new(path.clone(), title.clone(), None));
                let i = pl.items().iter().position(|it| it.path == path).unwrap_or(0);
                pl.set_current(i);
                (i, existed.is_none(), pl.len())
            };
            state.borrow_mut().open_media(title, is_audio(&path));
            let mut rc = 0;
            if let Some(m) = player.borrow().as_ref() {
                // Playlist mpv synchronisée : append si nouveau,
                // puis playlist-play-index (chaînage natif mpv).
                let mpv_len = m.get_i64("playlist-count").unwrap_or(0);
                if total==1 || mpv_len==0 {
                    rc = m.command(&["loadfile", &path.to_string_lossy(), "replace"]);
                } else {
                    if is_new { rc = m.command(&["loadfile", &path.to_string_lossy(), "append"]); }
                    if rc>=0 { rc = m.command(&["playlist-play-index", &format!("{idx}")]); }
                }
                m.set_flag("pause", false);
            }
            if let Some(app) = weak.upgrade() {
                if rc < 0 {
                    app.set_notice(format!("Ouverture impossible (code {rc})").into());
                } else {
                    app.set_has_media(true);
                    // Fenêtre de lecture séparée façon IINA :
                    // on quitte le 560x440 de l'accueil.
                    if !app.window().is_fullscreen() {
                        app.window().set_size(slint::LogicalSize::new(1280.0, 720.0));
                    }
                }
                refresh_recents(&app, &history.borrow());
                app.set_osc_visible(true);
                app.window().request_redraw();
            }
        }
    };

    {
        let open_path = open_path.clone();
        app.on_open_file(move || {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("Médias", &["mkv", "mp4", "avi", "mov", "webm", "mp3", "flac", "ogg", "m4a", "wav"])
                .pick_file()
            {
                open_path(path);
            }
        });
    }
    {
        let open_path = open_path.clone();
        let history = history.clone();
        app.on_open_recent(move |i| {
            if let Some(r) = history.borrow().recents.get(i as usize) {
                open_path(std::path::PathBuf::from(r.path.clone()));
            }
        });
    }
    {
        let open_path = open_path.clone();
        let history = history.clone();
        app.on_resume_last(move || {
            if let Some(r) = history.borrow().recents.first() {
                open_path(std::path::PathBuf::from(r.path.clone()));
            }
        });
    }
    {
        let player = player.clone();
        let state = state.clone();
        let weak = app.as_weak();
        let playlist_url = playlist.clone();
        let url_new_window = url_new_window.clone();
        let weak_url = app.as_weak();
        app.on_open_url(move |url| {
            let url = url.trim().to_string();
            if url.is_empty() { return; }
            if url_new_window.replace(false) {
                if let Err(e) = spawn_new_window(&url) {
                    if let Some(app) = weak_url.upgrade() { app.set_notice(e.into()); }
                }
                return;
            }
            state.borrow_mut().open_media(url.clone(), false);
            let (idx,total)={let mut pl=playlist_url.borrow_mut();
                pl.add(PlaylistItem::new(std::path::PathBuf::from(url.clone()), url.clone(), None));
                let i=pl.items().iter().position(|it| it.path.to_string_lossy()==url).unwrap_or(0);
                pl.set_current(i); (i,pl.len())};
            let mut rc = 0;
            if let Some(m) = player.borrow().as_ref() {
                if total==1 { rc=m.command(&["loadfile",&url,"replace"]); }
                else { rc=m.command(&["loadfile",&url,"append"]); if rc>=0 { rc=m.command(&["playlist-play-index",&format!("{idx}")]); } }
                m.set_flag("pause", false);
            }
            if let Some(app) = weak.upgrade() {
                if rc < 0 {
                    app.set_notice(format!("Adresse impossible (code {rc})").into());
                } else {
                    app.set_has_media(true);
                    app.window().set_size(slint::LogicalSize::new(1280.0, 720.0));
                }
            }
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
        let player = player.clone();
        app.on_seek_rel(move |s| {
            if let Some(m) = player.borrow().as_ref() {
                m.command(&["seek", &format!("{s}"), "relative"]);
            }
        });
    }
    {
        let player = player.clone();
        app.on_set_volume(move |v| {
            if let Some(m) = player.borrow().as_ref() {
                m.set_double("volume", (v as f64).clamp(0.0, 130.0));
            }
        });
    }
    {
        let weak = app.as_weak();
        app.on_toggle_fullscreen(move || {
            if let Some(app) = weak.upgrade() {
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
        let prefs = prefs.clone(); let history = history.clone();
        let chapters = chapters.clone(); let player = player.clone();
        Rc::new(move || {
            let Some(app) = weak.upgrade() else { return };
            let panel = app.get_panel(); let tab = app.get_panel_tab();
            let (title, tabs, items): (&str, Vec<String>, Vec<String>) = match panel {
                1 => {
                    if tab == 1 {
                        // Chapitres réels libmpv
                        if let Some(m) = player.borrow().as_ref() {
                            let n = m.get_i64("chapter-list/count").unwrap_or(0).max(0) as usize;
                            let mut list = Vec::new();
                            for i in 0..n {
                                let t = m.get_string(&format!("chapter-list/{i}/title")).unwrap_or_else(|| format!("Chapitre {}", i+1));
                                let at: f64 = m.get_string(&format!("chapter-list/{i}/time")).and_then(|v| v.parse().ok()).unwrap_or(0.0);
                                list.push(Chapter { title: t, start_secs: at });
                            }
                            *chapters.borrow_mut() = Chapters::new(list);
                        }
                        ("Playlist et chapitres", vec!["Playlist".into(), "Chapitres".into()],
                         chapters.borrow().chapters().iter().enumerate().map(|(i,c)| format!("{}  {}  {}", i+1, pandia_neuf::fmt_time(c.start_secs), c.title)).collect())
                    } else {
                        let pl = playlist.borrow();
                        ("Playlist et chapitres", vec!["Playlist".into(), "Chapitres".into()],
                         pl.items().iter().enumerate().map(|(i,it)| format!("{}{}. {}", if pl.current_index()==Some(i){"▶ "}else{"  "}, i+1, it.title)).collect())
                    }
                }
                2 => {
                    let q = quick.borrow();
                    let items = match tab {
                        0 => vec!["Thème : Sombre (bleu Pandia)".into(), format!("Animations : {}", if app.get_animations_enabled(){"activées"}else{"coupées"}), "Barre : flottante".into(), "Sidebar : droite 360".into()],
                        1 => vec![format!("Format d'image : {}", q.aspect_ratio.label()), format!("Rotation : {}°", q.rotation.degrees()), format!("Vitesse : {}×", q.speed()), format!("Luminosité : {}", q.brightness()), format!("Contraste : {}", q.contrast()), format!("Saturation : {}", q.saturation()), format!("Gamma : {}", q.gamma()), format!("Teinte : {}", q.hue()), "Réinitialiser l'image".into()],
                        2 => vec![format!("Délai audio : {} s", q.audio_delay_secs()), "Délai audio +0,1 s".into(), "Délai audio −0,1 s".into(), format!("Volume : {} %", app.get_volume() as i32)],
                        _ => vec![format!("Taille sous-titres : {} %", (q.sub_scale()*100.0) as i32), "Taille +10 %".into(), "Taille −10 %".into(), format!("Délai sous-titres : {} s", q.sub_delay_secs()), "Délai +0,1 s".into(), "Délai −0,1 s".into()],
                    };
                    ("Réglages rapides", vec!["Mise en page".into(),"Vidéo".into(),"Audio".into(),"Sous-titres".into()], items)
                }
                3 => ("Historique", vec![],
                      history.borrow().recents.iter().map(|r| format!("{}  ({:.0} %)", r.title, r.progress()*100.0)).collect()),
                4 => {
                    let pr = prefs.borrow();
                    let tabs: Vec<String> = pr.pages.iter().map(|pg| pg.title.to_string()).collect();
                    let page = &pr.pages[(tab.max(0) as usize).min(pr.pages.len()-1)];
                    let mut items = Vec::new();
                    for sec in &page.sections {
                        items.push(format!("— {} —", sec.title));
                        for f in &sec.fields {
                            let v = if let Some(b)=f.as_bool() { if b{"activé".into()}else{"coupé".into()} }
                                else if let Some(c)=f.selected_choice_label() { c.to_string() }
                                else if let Some(n)=f.as_number() { format!("{n}") }
                                else if let Some(t)=f.as_text() { t.to_string() } else { String::new() };
                            items.push(format!("{} : {}", f.label, v));
                        }
                    }
                    ("Réglages", tabs, items)
                }
                _ => ("", vec![], vec![]),
            };
            app.set_panel_title(title.into());
            app.set_panel_tabs(slint::ModelRc::new(slint::VecModel::from(tabs.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())));
            app.set_panel_items(slint::ModelRc::new(slint::VecModel::from(items.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())));
        })
    };
    {
        let weak = app.as_weak(); let refresh = refresh_panel.clone();
        app.on_tool_clicked(move |name| {
            let Some(app) = weak.upgrade() else { return };
            match name.as_str() {
                "playlist" => { app.set_panel(if app.get_panel()==1 {0} else {1}); app.set_panel_tab(0); }
                "quick" => { app.set_panel(if app.get_panel()==2 {0} else {2}); app.set_panel_tab(1); }
                "pip" => {
                    let mini = !app.get_mini_mode(); app.set_mini_mode(mini);
                    {
                        use slint::winit_030::{winit, WinitWindowAccessor};
                        app.window().with_winit_window(|w| {
                            w.set_window_level(if mini { winit::window::WindowLevel::AlwaysOnTop } else { winit::window::WindowLevel::Normal });
                        });
                    }
                    if mini { let sz=app.window().size(); let sf=app.window().scale_factor().max(0.1);
                        *PRE_MINI_SIZE.lock().unwrap()=(sz.width as f32/sf, sz.height as f32/sf);
                        app.window().set_size(slint::LogicalSize::new(300.0, 200.0)); app.set_notice("Mini / PiP 300 — premier plan".into()); }
                    else { let (w,h)=*PRE_MINI_SIZE.lock().unwrap(); app.window().set_size(slint::LogicalSize::new(w,h)); }
                }
                _ => {}
            }
            refresh();
        });
    }
    {
        let weak = app.as_weak(); let refresh = refresh_panel.clone();
        app.on_close_panel(move || { if let Some(app)=weak.upgrade() { app.set_panel(0); } refresh(); });
    }
    {
        let weak = app.as_weak(); let refresh = refresh_panel.clone();
        app.on_panel_tab_clicked(move |i| { if let Some(app)=weak.upgrade() { app.set_panel_tab(i); } refresh(); });
    }
    {
        let weak = app.as_weak(); let refresh = refresh_panel.clone();
        let playlist = playlist.clone(); let quick = quick.clone(); let prefs = prefs.clone();
        let history = history.clone(); let player = player.clone(); let chapters = chapters.clone();
        let open_path = open_path.clone(); let osc_delay_ms = osc_delay_ms.clone();
        let editing_field = editing_field.clone(); let player_apply = player.clone();
        app.on_panel_item(move |i| {
            let Some(app) = weak.upgrade() else { return };
            let (panel, tab, idx) = (app.get_panel(), app.get_panel_tab(), i.max(0) as usize);
            match (panel, tab) {
                (1, 0) => { let path = { let mut pl=playlist.borrow_mut(); pl.set_current(idx); pl.items().get(idx).map(|it| it.path.clone()) };
                            if let Some(p)=path { open_path(p); } }
                (1, _) => { if let Some(c)=chapters.borrow().chapters().get(idx).cloned() {
                                if let Some(m)=player.borrow().as_ref() { m.command(&["seek", &format!("{}", c.start_secs), "absolute"]); } } }
                (2, 0) => { if idx==1 { let v=!app.get_animations_enabled(); app.set_animations_enabled(v);
                            if let Some(f)=prefs.borrow_mut().field_mut("interface.animations") { f.set_bool(v); }
                            let _ = prefs.borrow().save_to(&Settings::data_dir().join("preferences.txt")); } }
                (2, 1) => { let mut q=quick.borrow_mut();
                            match idx { 0=>{ let all=pandia_neuf::panels::AspectRatio::ALL; let i=all.iter().position(|a| *a==q.aspect_ratio).unwrap_or(0); q.aspect_ratio=all[(i+1)%all.len()]; } 1=>{ q.rotation=q.rotation.cycle(); }
                                2=>{ let cur=q.speed(); { let v=if cur>=2.0 {0.5} else {cur*1.25}; q.set_speed(v); } }
                                3=>{ { let v=q.brightness()+10; q.set_brightness(v); }; } 4=>{ { let v=q.contrast()+10; q.set_contrast(v); }; }
                                5=>{ { let v=q.saturation()+10; q.set_saturation(v); }; } 6=>{ { let v=q.gamma()+10; q.set_gamma(v); }; }
                                7=>{ { let v=q.hue()+10; q.set_hue(v); }; } _=>{ q.reset_adjustments(); } }
                            if let Some(m)=player.borrow().as_ref() { for (k,v) in q.to_mpv_properties() { m.set_string(k,&v); } } }
                (2, 2) => { let mut q=quick.borrow_mut();
                            match idx { 1=>{ { let v=q.audio_delay_secs()+0.1; q.set_audio_delay_secs(v); }; } 2=>{ { let v=q.audio_delay_secs()-0.1; q.set_audio_delay_secs(v); }; } _=>{} }
                            if let Some(m)=player.borrow().as_ref() { for (k,v) in q.to_mpv_properties() { m.set_string(k,&v); } } }
                (2, _) => { let mut q=quick.borrow_mut();
                            match idx { 1=>{ { let v=q.sub_scale()+0.1; q.set_sub_scale(v); }; } 2=>{ { let v=q.sub_scale()-0.1; q.set_sub_scale(v); }; }
                                4=>{ { let v=q.sub_delay_secs()+0.1; q.set_sub_delay_secs(v); }; } 5=>{ { let v=q.sub_delay_secs()-0.1; q.set_sub_delay_secs(v); }; } _=>{} }
                            if let Some(m)=player.borrow().as_ref() { for (k,v) in q.to_mpv_properties() { m.set_string(k,&v); } } }
                (3, _) => { if let Some(r)=history.borrow().recents.get(idx).cloned() { open_path(std::path::PathBuf::from(r.path)); } }
                (4, _) => { // bascule/cycle le champ cliqué (lignes sections ignorées)
                            let mut pr=prefs.borrow_mut();
                            let page_i=(tab.max(0) as usize).min(pr.pages.len()-1);
                            let mut n=0usize; let mut done=false;
                            for sec in &mut pr.pages[page_i].sections { n+=1;
                                for f in &mut sec.fields { if n==idx && !done {
                                    if f.scope.is_out_of_scope() {
                                        app.set_notice(format!("{} : hors périmètre du lecteur", f.label).into());
                                    } else if let Some(b)=f.as_bool() { f.set_bool(!b);
                                        if f.id=="interface.animations" { app.set_animations_enabled(!b); } }
                                    else if let pandia_neuf::panels::SettingKind::Choice(opts)=f.kind {
                                        let cur=if let pandia_neuf::panels::SettingValue::Choice(c)=f.value {c} else {0};
                                        f.set_choice((cur+1)%opts.len().max(1)); }
                                    else if let pandia_neuf::panels::SettingKind::Number{step,..}=f.kind {
                                        if let Some(v)=f.as_number() {
                                            // Au max, on repart au min (cycle visible)
                                            let nv = if v + step > match f.kind { pandia_neuf::panels::SettingKind::Number{max,..}=>max, _=>v } {
                                                match f.kind { pandia_neuf::panels::SettingKind::Number{min,..}=>min, _=>v }
                                            } else { v + step };
                                            f.set_number(nv); } }
                                    else { *editing_field.borrow_mut()=f.id.to_string();
                                        app.set_text_edit_label(f.label.into());
                                        app.set_text_edit_value(f.as_text().unwrap_or("").into());
                                        app.set_text_edit_open(true); }
                                    done=true; } n+=1; } }
                            drop(pr);
                            let _ = prefs.borrow().save_to(&Settings::data_dir().join("preferences.txt"));
                            { let prof=pref_choice(&prefs.borrow(),"shortcuts.profile");
                              let vals: &[(&str,&str)] = match prof { 1=>&[("shortcuts.play_pause","Espace"),("shortcuts.fullscreen","F"),("shortcuts.next",">"),("shortcuts.previous","<"),("shortcuts.mute","M"),("shortcuts.screenshot","S")],
                                0=>&[("shortcuts.play_pause","Espace"),("shortcuts.fullscreen","F"),("shortcuts.next","Maj+Droite"),("shortcuts.previous","Maj+Gauche"),("shortcuts.mute","M"),("shortcuts.screenshot","S")], _=>&[] };
                              let mut pr=prefs.borrow_mut();
                              for (id,v) in vals { if let Some(f)=pr.field_mut(id) { f.set_text(*v); } }
                              drop(pr); let _=prefs.borrow().save_to(&Settings::data_dir().join("preferences.txt")); }
                            apply_preferences(&app,&prefs.borrow(),&player_apply,&osc_delay_ms); }
                _ => {}
            }
            refresh();
        });
    }
    {
        let weak=app.as_weak(); let prefs=prefs.clone(); let editing_field=editing_field.clone();
        let player=player.clone(); let osc_delay_ms=osc_delay_ms.clone(); let refresh=refresh_panel.clone();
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
                        if let Some(app)=weak.upgrade() {
                            app.set_notice(format!("Aller à {}", pandia_neuf::fmt_time(at)).into());
                        }
                    }
                    None => if let Some(app)=weak.upgrade() {
                        app.set_notice("Temps invalide : secondes ou mm:ss (ex. 1:30)".into());
                    },
                }
                return;
            }
            { let mut pr=prefs.borrow_mut(); if let Some(f)=pr.field_mut(&id) { f.set_text(text.to_string()); } }
            let _=prefs.borrow().save_to(&Settings::data_dir().join("preferences.txt"));
            if id=="utilities.export_folder" && !text.trim().is_empty() {
                let dir=std::path::PathBuf::from(text.trim());
                let _=std::fs::create_dir_all(&dir);
                let content=format!("# Export Pandia neuf\n{}\n# Historique\n{}", prefs.borrow().serialize(),
                    std::fs::read_to_string(pandia_neuf::history::History::file()).unwrap_or_default());
                match std::fs::write(dir.join("pandia-neuf-export.txt"),content) {
                    Ok(())=> if let Some(app)=weak.upgrade(){ app.set_notice("Export écrit dans le dossier choisi".into()); },
                    Err(e)=> if let Some(app)=weak.upgrade(){ app.set_notice(format!("Export impossible : {e}").into()); },
                }
            }
            if id=="general.screenshot_folder" && !text.trim().is_empty() { let _=std::fs::create_dir_all(text.trim()); }
            if let Some(app)=weak.upgrade() { apply_preferences(&app,&prefs.borrow(),&player,&osc_delay_ms); }
            refresh();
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
        let player=player.clone(); let prefs=prefs.clone();
        app.on_video_scroll(move |delta| {
            let pr=prefs.borrow();
            if !pref_bool(&pr,"controls.gestures",true) { return; }
            let sens=pref_num(&pr,"controls.scroll_sensitivity",1.0);
            match pref_choice(&pr,"controls.scroll_action") {
                0=> if let Some(m)=player.borrow().as_ref(){ m.command(&["add","volume",&format!("{}",delta as f64/20.0*sens)]); },
                1=> if let Some(m)=player.borrow().as_ref(){ m.command(&["seek",&format!("{}",delta as f64/20.0*sens),"relative"]); },
                _=>{}
            }
        });
    }
    // Menus : famille -> liste plate (sous-menu = nouvelle liste)
    {
        let weak = app.as_weak(); let state = state.clone(); let history = history.clone();
        let playlist = playlist.clone(); let menu_ids = menu_ids.clone(); let menu_enabled = menu_enabled.clone(); let menu_current = menu_current.clone();
        let player = player.clone(); let menu_context = menu_context.clone();
        let always_on_top = always_on_top.clone();
        app.on_menu_family(move |fam| {
            let Some(app) = weak.upgrade() else { return };
            let s = state.borrow();
            // Contexte réel depuis libmpv : pistes, coches, délais,
            // et libellés réels (langue + titre des pistes, titres
            // des chapitres) ; repli générique seulement si absent.
            let (mut vt, mut at, mut st) = (0usize, 0usize, 0usize);
            let (mut cv, mut ca, mut cs) = (None, None, None);
            let (mut video_labels, mut audio_labels, mut sub_labels) =
                (Vec::new(), Vec::new(), Vec::new());
            let mut chapter_labels: Vec<Option<String>> = Vec::new();
            let (mut muted, mut loop_file, mut loop_playlist, mut deinterlace, mut hide_subs) =
                (false, false, false, false, false);
            let (mut audio_delay, mut sub_delay, mut chapter_idx) = (0.0f64, 0.0f64, None);
            let mut aspect = pandia_neuf::menus::AspectRatio::Default;
            let mut crop = pandia_neuf::menus::Crop::None;
            let mut rotation = pandia_neuf::menus::Rotation::Deg0;
            let (mut flip_h, mut flip_v, mut loop_ab, mut hide_secondary) =
                (false, false, false, false);
            let mut secondary_idx = None;
            let mut encoding = pandia_neuf::menus::SubtitleEncoding::Auto;
            if let Some(m) = player.borrow().as_ref() {
                // Bornes de bon sens : un compteur aberrant de
                // libmpv ne doit pas figer l'ouverture du menu.
                let n = m.get_i64("track-list/count").unwrap_or(0).clamp(0, 512);
                for i in 0..n {
                    let ty = m.get_string(&format!("track-list/{i}/type")).unwrap_or_default();
                    if !matches!(ty.as_str(), "video" | "audio" | "sub") { continue; }
                    let sel = m.get_string(&format!("track-list/{i}/selected")).as_deref() == Some("yes");
                    let lang = m.get_string(&format!("track-list/{i}/lang"));
                    // Titre de piste, sinon nom propre du fichier
                    // externe (sous-titres/audio ajoutés).
                    let title = m.get_string(&format!("track-list/{i}/title"))
                        .filter(|t| !t.trim().is_empty())
                        .or_else(|| m.get_string(&format!("track-list/{i}/external-filename"))
                            .and_then(|f| pandia_neuf::menus::file_menu_label(&f)));
                    let label = pandia_neuf::menus::track_menu_label(
                        lang.as_deref(), title.as_deref());
                    match ty.as_str() {
                        "video" => { if sel { cv = Some(vt); } vt += 1; video_labels.push(label); }
                        "audio" => { if sel { ca = Some(at); } at += 1; audio_labels.push(label); }
                        _ => { if sel { cs = Some(st); } st += 1; sub_labels.push(label); }
                    }
                }
                let chapters = m.get_i64("chapter-list/count").unwrap_or(0).clamp(0, 1000);
                chapter_labels = (0..chapters).map(|i| {
                    m.get_string(&format!("chapter-list/{i}/title"))
                        .and_then(|t| pandia_neuf::menus::clean_menu_label(&t))
                }).collect();
                let yes = |name: &str| m.get_string(name).as_deref() == Some("yes");
                muted = yes("mute");
                loop_file = m.get_string("loop-file").as_deref() == Some("inf");
                loop_playlist = m.get_string("loop-playlist").as_deref() == Some("inf");
                deinterlace = yes("deinterlace");
                hide_subs = !yes("sub-visibility");
                audio_delay = m.get_string("audio-delay").and_then(|v| v.parse().ok()).unwrap_or(0.0);
                sub_delay = m.get_string("sub-delay").and_then(|v| v.parse().ok()).unwrap_or(0.0);
                chapter_idx = m.get_i64("chapter").and_then(|c| usize::try_from(c).ok());
                // Coches réelles : format, rognage, rotation,
                // miroirs, boucle A-B, secondaire, encodage.
                use pandia_neuf::menus::{AspectRatio, Crop, Rotation, SubtitleEncoding};
                if let Some(ratio) = m.get_string("video-aspect-override")
                    .and_then(|v| v.parse::<f64>().ok()).filter(|v| *v > 0.0) {
                    aspect = [
                        (4.0/3.0, AspectRatio::R4_3), (5.0/4.0, AspectRatio::R5_4),
                        (16.0/9.0, AspectRatio::R16_9), (16.0/10.0, AspectRatio::R16_10),
                        (1.0, AspectRatio::R1_1), (3.0/2.0, AspectRatio::R3_2),
                        (2.21, AspectRatio::R2_21_1), (2.35, AspectRatio::R2_35_1),
                        (2.39, AspectRatio::R2_39_1),
                    ].into_iter()
                        .min_by(|a, b| (a.0 - ratio).abs().total_cmp(&(b.0 - ratio).abs()))
                        .filter(|(value, _)| (value - ratio).abs() < 0.01)
                        .map(|(_, a)| a)
                        .unwrap_or(AspectRatio::Default);
                }
                crop = match m.get_string("video-crop").as_deref() {
                    Some("4:3") => Crop::R4_3,
                    Some("5:4") => Crop::R5_4,
                    Some("16:9") => Crop::R16_9,
                    Some("16:10") => Crop::R16_10,
                    Some("1:1") => Crop::R1_1,
                    Some("3:2") => Crop::R3_2,
                    Some("2.21:1") => Crop::R2_21_1,
                    Some("2.35:1") => Crop::R2_35_1,
                    Some("2.39:1") => Crop::R2_39_1,
                    _ => Crop::None,
                };
                rotation = match m.get_i64("video-rotate") {
                    Some(90) => Rotation::Deg90,
                    Some(180) => Rotation::Deg180,
                    Some(270) => Rotation::Deg270,
                    _ => Rotation::Deg0,
                };
                if let Some(vf) = m.get_string("vf") {
                    flip_h = vf.contains("hflip");
                    flip_v = vf.contains("vflip");
                }
                loop_ab = m.get_string("ab-loop-a")
                    .is_some_and(|v| v != "no" && !v.is_empty());
                hide_secondary = m.get_string("secondary-sub-visibility")
                    .is_some_and(|v| v != "yes");
                secondary_idx = m.get_string("secondary-sid")
                    .and_then(|v| v.parse::<usize>().ok())
                    .filter(|n| *n >= 1)
                    .map(|n| n - 1);
                encoding = match m.get_string("sub-codepage").as_deref() {
                    Some(v) if v.contains("1252") => SubtitleEncoding::Windows1252,
                    Some(v) if v.to_ascii_lowercase().contains("utf") => {
                        SubtitleEncoding::Utf8
                    }
                    _ => SubtitleEncoding::Auto,
                };
            }
            // Récents : titre réel ou nom de fichier propre ;
            // playlist : nom de l'élément. Compteurs dérivés des
            // libellés pour rester alignés par index.
            let recent_labels: Vec<Option<String>> = history.borrow().recents.iter()
                .map(|r| pandia_neuf::menus::media_menu_label(&r.path, Some(&r.title)))
                .collect();
            let (playlist_labels, playlist_count, current_playlist_index) = {
                let pl = playlist.borrow();
                let labels: Vec<Option<String>> = pl.items().iter()
                    .map(|it| pandia_neuf::menus::media_menu_label(
                        &it.path.to_string_lossy(), Some(&it.title)))
                    .collect();
                (labels, pl.len(), pl.current_index())
            };
            let ctx = pandia_neuf::menus::MenuContext {
                has_media: s.has_media, paused: s.paused, fullscreen: app.window().is_fullscreen(),
                speed: s.speed, volume: s.volume, mini: app.get_mini_mode(),
                music_mode: app.get_audio_only(), muted, loop_file, loop_playlist,
                deinterlace, hide_subtitles: hide_subs,
                audio_delay_s: audio_delay, subtitle_delay_s: sub_delay,
                sidebar: match (app.get_panel(), app.get_panel_tab()) {
                    (1, 1) => pandia_neuf::menus::Sidebar::Chapters,
                    (1, _) => pandia_neuf::menus::Sidebar::Playlist,
                    (2, 2) => pandia_neuf::menus::Sidebar::Audio,
                    (2, 3) => pandia_neuf::menus::Sidebar::Subtitles,
                    (2, _) => pandia_neuf::menus::Sidebar::Video,
                    _ => pandia_neuf::menus::Sidebar::None,
                },
                always_on_top: always_on_top.get(),
                loop_ab, aspect, crop, rotation,
                flip_horizontal: flip_h, flip_vertical: flip_v,
                hide_secondary_subtitles: hide_secondary,
                current_secondary_subtitle_track: secondary_idx,
                subtitle_encoding: encoding,
                recent_count: recent_labels.len(),
                playlist_count,
                chapter_count: chapter_labels.len(),
                video_track_count: vt, audio_track_count: at, subtitle_track_count: st,
                recent_labels, playlist_labels, chapter_labels,
                video_track_labels: video_labels,
                audio_track_labels: audio_labels,
                subtitle_track_labels: sub_labels,
                current_video_track: cv, current_audio_track: ca, current_subtitle_track: cs,
                current_chapter_index: chapter_idx,
                current_playlist_index,
                ..Default::default()
            };
            drop(s);
            // Bornes des ids dynamiques au moment du dispatch.
            *menu_context.borrow_mut() = ctx.clone();
            let menus = pandia_neuf::menus::build_menus(&ctx);
if let Some(menu) = menus.iter().find(|m| m.label == fam.as_str()) {
                *menu_current.borrow_mut() = menu.items.clone();
                show_menu(&app, &menu.label, &menu.items, &menu_ids, &menu_enabled);
            }
        });
    }
    {
        // Dispatch des menus par le registre pur (actions.rs) :
        // zéro action morte. Une feuille activable est branchée
        // ci-dessous ou dynamique validée ; une entrée grisée
        // affiche sa raison ; un id inconnu est une erreur dite,
        // jamais un fallback mort.
        let weak = app.as_weak(); let menu_ids = menu_ids.clone();
        let menu_enabled = menu_enabled.clone(); let menu_current = menu_current.clone();
        let player = player.clone(); let refresh = refresh_panel.clone();
        let history = history.clone(); let open_path = open_path.clone();
        let playlist = playlist.clone(); let current_path = current_path.clone();
        let prefs = prefs.clone(); let state = state.clone();
        let editing_field = editing_field.clone(); let menu_context = menu_context.clone();
        let always_on_top = always_on_top.clone(); let url_new_window = url_new_window.clone();
        app.on_menu_item(move |i| {
            let Some(app) = weak.upgrade() else { return };
            let idx = i.max(0) as usize;
            let id = menu_ids.borrow().get(idx).cloned().unwrap_or_default();
            if !menu_enabled.borrow().get(idx).copied().unwrap_or(false) {
                // Entrée grisée : raison du registre si elle y est,
                // sinon indisponible dans cet état (sans média…).
                match pandia_neuf::actions::classify_menu_id(&id) {
                    Some(pandia_neuf::actions::MenuActionClass::Grisee(raison)) => {
                        app.set_notice(raison.into());
                    }
                    _ => app.set_notice("Entrée indisponible dans cet état".into()),
                }
                return;
            }
            // Sous-menu : on remplace la liste par son contenu
            // (cascade), au lieu de fermer sans rien faire.
            if let Some(it) = menu_current.borrow().get(idx).cloned() {
                if !it.submenu.is_empty() {
                    *menu_current.borrow_mut() = it.submenu.clone();
                    show_menu(&app, &it.label, &it.submenu, &menu_ids, &menu_enabled);
                    return;
                }
            }
            app.set_menu_open(false);
            use pandia_neuf::actions::{
                classify_menu_id, dynamic_mpv_value, validate_dynamic, DynamicMenuKind,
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
                    app.set_notice(format!("Entrée de menu inconnue : {id}").into());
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
                                let path = history.borrow().recents.get(n - 1)
                                    .map(|r| r.path.clone());
                                match path {
                                    Some(path) => open_path(std::path::PathBuf::from(path)),
                                    None => app.set_notice(
                                        "Entrée hors de la liste actuelle".into()),
                                }
                            }
                            (DynamicMenuKind::Playlist, DynamicParam::Index(n)) => {
                                playlist.borrow_mut().set_current(n - 1);
                                let rc = cmd(&["playlist-play-index",
                                               &format!("{}", n - 1)]);
                                if rc < 0 {
                                    app.set_notice("Lecture de cet élément impossible".into());
                                } else if let Some(m) = player.borrow().as_ref() {
                                    m.set_flag("pause", false);
                                }
                            }
                            (DynamicMenuKind::Chapitre, DynamicParam::Index(n)) => {
                                cmd(&["set", "chapter", &format!("{}", n - 1)]);
                            }
                            (DynamicMenuKind::PisteVideo, DynamicParam::Index(n)) => {
                                cmd(&["set", "vid", &format!("{n}")]);
                            }
                            (DynamicMenuKind::PisteAudio, DynamicParam::Index(n)) => {
                                cmd(&["set", "aid", &format!("{n}")]);
                            }
                            (DynamicMenuKind::PisteSousTitres, DynamicParam::Index(n)) => {
                                cmd(&["set", "sid", &format!("{n}")]);
                            }
                            (DynamicMenuKind::PisteSecondaire, DynamicParam::Index(n)) => {
                                cmd(&["set", "secondary-sid", &format!("{n}")]);
                            }
                            (DynamicMenuKind::FormatImage, DynamicParam::Slug(slug)) => {
                                if let Some(v) = dynamic_mpv_value(kind, slug) {
                                    cmd(&["set", "video-aspect-override", v]);
                                }
                            }
                            (DynamicMenuKind::Rognage, DynamicParam::Slug(slug)) => {
                                if let Some(v) = dynamic_mpv_value(kind, slug) {
                                    cmd(&["set", "video-crop", v]);
                                }
                            }
                            (DynamicMenuKind::Rotation, DynamicParam::Slug(slug)) => {
                                if let Some(v) = dynamic_mpv_value(kind, slug) {
                                    cmd(&["set", "video-rotate", v]);
                                }
                            }
                            _ => app.set_notice("Entrée de menu invalide".into()),
                        },
                    }
                }
                Some(MenuActionClass::Branchee) => match id.as_str() {
                    // Pandia
                    "pandia.a_propos" => app.set_notice(
                        "Pandia neuf 0.1.0 — façon IINA 1.5.2, bleu Pandia + panda".into()),
                    "pandia.preferences" => {
                        app.set_panel(4); app.set_panel_tab(0); refresh();
                    }
                    "pandia.masquer" => app.window().set_minimized(true),
                    "pandia.quitter" => { let _ = slint::quit_event_loop(); }
                    // Fichier
                    "fichier.ouvrir" => app.invoke_open_file(),
                    "fichier.ouvrir_nouvelle_fenetre" => pick_and_spawn_new_window(&app),
                    "fichier.ouvrir_url" => {
                        url_new_window.set(false); app.set_url_open(true);
                    }
                    "fichier.ouvrir_url_nouvelle_fenetre" => {
                        url_new_window.set(true); app.set_url_open(true);
                    }
                    "fichier.historique" => { app.set_panel(3); refresh(); }
                    "fichier.recent.vider" => {
                        let mut h = history.borrow_mut();
                        h.recents.clear();
                        let _ = h.save_to(&pandia_neuf::history::History::file());
                        drop(h);
                        refresh_recents(&app, &history.borrow());
                        app.set_notice("Récents vidés".into());
                    }
                    "fichier.afficher_explorateur" => {
                        let path = current_path.borrow().clone();
                        if path.contains("://") {
                            app.set_notice("Flux distant : rien à afficher dans l'Explorateur".into());
                        } else if path.is_empty() {
                            app.set_notice("Aucun fichier en cours".into());
                        } else if let Err(e) =
                            open_in_explorer(std::path::Path::new(&path), true)
                        {
                            app.set_notice(e.into());
                        }
                    }
                    "fichier.sauvegarder_playlist" => {
                        let paths: Vec<String> = playlist.borrow().items().iter()
                            .map(|it| it.path.to_string_lossy().into_owned()).collect();
                        if let Some(dest) = rfd::FileDialog::new()
                            .add_filter("Liste de lecture", &["m3u"])
                            .set_file_name("playlist.m3u")
                            .save_file()
                        {
                            let content = pandia_neuf::actions::playlist_m3u(
                                paths.iter().map(String::as_str));
                            match std::fs::write(&dest, content) {
                                Ok(()) => app.set_notice(format!(
                                    "Liste sauvegardée : {}", dest.display()).into()),
                                Err(e) => app.set_notice(
                                    format!("Sauvegarde impossible : {e}").into()),
                            }
                        }
                    }
                    "fichier.fermer" => {
                        cmd(&["stop"]);
                        state.borrow_mut().close_media();
                        current_path.borrow_mut().clear();
                        app.set_has_media(false);
                        app.set_audio_only(false);
                        app.set_panel(0);
                        app.window().set_size(slint::LogicalSize::new(
                            pandia_neuf::layout::WELCOME_W,
                            pandia_neuf::layout::WELCOME_H));
                    }
                    // Lecture
                    "lecture.pause" => { cmd(&["cycle", "pause"]); }
                    "lecture.arreter" => {
                        cmd(&["stop"]);
                        cmd(&["playlist-clear"]);
                        playlist.borrow_mut().clear();
                        state.borrow_mut().close_media();
                        current_path.borrow_mut().clear();
                        app.set_has_media(false);
                        app.set_audio_only(false);
                        app.set_panel(0);
                        app.window().set_size(slint::LogicalSize::new(
                            pandia_neuf::layout::WELCOME_W,
                            pandia_neuf::layout::WELCOME_H));
                        app.set_notice("Lecture arrêtée, liste effacée".into());
                    }
                    "lecture.avancer_5s" => { cmd(&["seek", "5", "relative"]); }
                    "lecture.reculer_5s" => { cmd(&["seek", "-5", "relative"]); }
                    "lecture.image_suivante" => { cmd(&["frame-step"]); }
                    "lecture.image_precedente" => { cmd(&["frame-back-step"]); }
                    "lecture.debut" => { cmd(&["seek", "0", "absolute"]); }
                    "lecture.aller_a" => {
                        *editing_field.borrow_mut() = "lecture.aller_a".to_string();
                        app.set_text_edit_label("Aller à (secondes ou mm:ss)".into());
                        app.set_text_edit_value(
                            pandia_neuf::fmt_time(state.borrow().position_s).into());
                        app.set_text_edit_open(true);
                    }
                    "lecture.vitesse_x2" => { cmd(&["multiply", "speed", "2"]); }
                    "lecture.vitesse_x1_1" => { cmd(&["multiply", "speed", "1.1"]); }
                    "lecture.vitesse_0_5" => { cmd(&["multiply", "speed", "0.5"]); }
                    "lecture.vitesse_x0_9" => { cmd(&["multiply", "speed", "0.9"]); }
                    "lecture.vitesse_reinitialiser" => {
                        if let Some(m) = player.borrow().as_ref() {
                            m.set_double("speed", 1.0);
                        }
                    }
                    "lecture.capture" => {
                        if player.borrow().is_none() {
                            app.set_notice("libmpv indisponible : capture impossible".into());
                        } else if cmd(&["screenshot"]) < 0 {
                            app.set_notice("Capture impossible".into());
                        } else {
                            app.set_notice("Capture enregistrée".into());
                        }
                    }
                    "lecture.dossier_captures" => {
                        let folder = pref_text(&prefs.borrow(), "general.screenshot_folder");
                        let dir = if folder.trim().is_empty() {
                            std::env::current_dir()
                                .unwrap_or_else(|_| Settings::data_dir())
                        } else {
                            let dir = std::path::PathBuf::from(folder.trim());
                            let _ = std::fs::create_dir_all(&dir);
                            dir
                        };
                        if let Err(e) = open_in_explorer(&dir, false) {
                            app.set_notice(e.into());
                        }
                    }
                    "lecture.boucle_ab" => { cmd(&["ab-loop"]); }
                    "lecture.boucle_fichier" => { cmd(&["cycle", "loop-file"]); }
                    "lecture.boucle_playlist" => { cmd(&["cycle", "loop-playlist"]); }
                    "lecture.panneau_playlist" => {
                        app.set_panel(1); app.set_panel_tab(0); refresh();
                    }
                    "lecture.panneau_chapitres" => {
                        app.set_panel(1); app.set_panel_tab(1); refresh();
                    }
                    "lecture.fichier_suivant" => { cmd(&["playlist-next"]); }
                    "lecture.fichier_precedent" => { cmd(&["playlist-prev"]); }
                    "lecture.chapitre_suivant" => { cmd(&["add", "chapter", "1"]); }
                    "lecture.chapitre_precedent" => { cmd(&["add", "chapter", "-1"]); }
                    // Vidéo
                    "video.panneau" => {
                        app.set_panel(2); app.set_panel_tab(1); refresh();
                    }
                    "video.boucler_pistes" => { cmd(&["cycle", "video"]); }
                    "video.taille_moitie" => {
                        app.window().set_maximized(false);
                        app.window().set_size(slint::LogicalSize::new(640.0, 360.0));
                    }
                    "video.taille_normale" => {
                        app.window().set_maximized(false);
                        app.window().set_size(slint::LogicalSize::new(1280.0, 720.0));
                    }
                    "video.taille_double" => {
                        app.window().set_maximized(false);
                        app.window().set_size(slint::LogicalSize::new(1920.0, 1080.0));
                    }
                    "video.ajuster_ecran" => app.window().set_maximized(true),
                    "video.taille_augmenter" | "video.taille_diminuer" => {
                        let factor = if id == "video.taille_augmenter" { 1.1 } else { 1.0 / 1.1 };
                        let size = app.window().size();
                        let sf = app.window().scale_factor().max(0.1);
                        app.window().set_maximized(false);
                        app.window().set_size(slint::LogicalSize::new(
                            (size.width as f32 / sf * factor).clamp(320.0, 3840.0),
                            (size.height as f32 / sf * factor).clamp(200.0, 2160.0),
                        ));
                    }
                    "video.pip" => app.invoke_tool_clicked("pip".into()),
                    "video.plein_ecran" => app.invoke_toggle_fullscreen(),
                    "video.flotter" => {
                        let on = !always_on_top.get();
                        always_on_top.set(on);
                        set_always_on_top(&app, on);
                        app.set_notice(if on {
                            "Fenêtre au premier plan".into()
                        } else {
                            "Premier plan permanent coupé".into()
                        });
                    }
                    "video.mode_musique" => {
                        use pandia_neuf::state::MainMode;
                        let mut s = state.borrow_mut();
                        s.mode = if s.mode == MainMode::Music {
                            MainMode::Video
                        } else {
                            MainMode::Music
                        };
                        let music = s.mode == MainMode::Music;
                        drop(s);
                        app.set_audio_only(music);
                        app.set_notice(if music {
                            "Mode musique".into()
                        } else {
                            "Mode vidéo".into()
                        });
                    }
                    "video.pivoter.horizontal" => { cmd(&["vf", "toggle", "hflip"]); }
                    "video.pivoter.vertical" => { cmd(&["vf", "toggle", "vflip"]); }
                    "video.desentrelacer" => { cmd(&["cycle", "deinterlace"]); }
                    "video.filtres" => {
                        app.set_panel(2); app.set_panel_tab(1); refresh();
                    }
                    // Audio
                    "audio.panneau" => {
                        app.set_panel(2); app.set_panel_tab(2); refresh();
                    }
                    "audio.boucler_pistes" => { cmd(&["cycle", "audio"]); }
                    "audio.piste_externe" => {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("Audio", &["mp3", "flac", "ogg", "m4a", "wav", "opus", "aac"])
                            .pick_file()
                        {
                            if player.borrow().is_none() {
                                app.set_notice("libmpv indisponible".into());
                            } else if cmd(&["audio-add",
                                            &path.to_string_lossy(), "select"]) < 0 {
                                app.set_notice("Piste audio externe refusée".into());
                            } else {
                                app.set_notice("Piste audio externe ajoutée".into());
                            }
                        }
                    }
                    "audio.volume_plus_5" => { cmd(&["add", "volume", "5"]); }
                    "audio.volume_plus_1" => { cmd(&["add", "volume", "1"]); }
                    "audio.volume_moins_5" => { cmd(&["add", "volume", "-5"]); }
                    "audio.volume_moins_1" => { cmd(&["add", "volume", "-1"]); }
                    "audio.muet" => { cmd(&["cycle", "mute"]); }
                    "audio.delai_plus_0_5" => { cmd(&["add", "audio-delay", "0.5"]); }
                    "audio.delai_plus_0_1" => { cmd(&["add", "audio-delay", "0.1"]); }
                    "audio.delai_moins_0_5" => { cmd(&["add", "audio-delay", "-0.5"]); }
                    "audio.delai_moins_0_1" => { cmd(&["add", "audio-delay", "-0.1"]); }
                    "audio.delai_reinitialiser" => {
                        if let Some(m) = player.borrow().as_ref() {
                            m.set_double("audio-delay", 0.0);
                        }
                    }
                    "audio.filtres" => {
                        app.set_panel(2); app.set_panel_tab(2); refresh();
                    }
                    // Sous-titres
                    "sous_titres.panneau" => {
                        app.set_panel(2); app.set_panel_tab(3); refresh();
                    }
                    "sous_titres.boucler" => { cmd(&["cycle", "sub"]); }
                    "sous_titres.piste.aucune" => { cmd(&["set", "sid", "no"]); }
                    "sous_titres.masquer" => { cmd(&["cycle", "sub-visibility"]); }
                    "sous_titres.secondaire.aucune" => {
                        cmd(&["set", "secondary-sid", "no"]);
                    }
                    "sous_titres.masquer_secondaire" => {
                        cmd(&["cycle", "secondary-sub-visibility"]);
                    }
                    "sous_titres.ajouter_fichier" => {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("Sous-titres", &["srt", "ass", "ssa", "vtt", "sub"])
                            .pick_file()
                        {
                            if player.borrow().is_none() {
                                app.set_notice("libmpv indisponible".into());
                            } else if cmd(&["sub-add",
                                            &path.to_string_lossy(), "select"]) < 0 {
                                app.set_notice("Fichier de sous-titres refusé".into());
                            } else {
                                app.set_notice("Sous-titres ajoutés".into());
                            }
                        }
                    }
                    "sous_titres.encodage.auto" => {
                        cmd(&["set", "sub-codepage", "auto"]);
                    }
                    "sous_titres.encodage.utf8" => {
                        cmd(&["set", "sub-codepage", "+utf-8"]);
                    }
                    "sous_titres.encodage.windows1252" => {
                        cmd(&["set", "sub-codepage", "+cp1252"]);
                    }
                    "sous_titres.taille_augmenter" => {
                        cmd(&["multiply", "sub-scale", "1.1"]);
                    }
                    "sous_titres.taille_diminuer" => {
                        cmd(&["multiply", "sub-scale", "0.9"]);
                    }
                    "sous_titres.taille_reinitialiser" => {
                        if let Some(m) = player.borrow().as_ref() {
                            m.set_double("sub-scale", 1.0);
                        }
                    }
                    "sous_titres.delai_plus_0_5" => { cmd(&["add", "sub-delay", "0.5"]); }
                    "sous_titres.delai_plus_0_1" => { cmd(&["add", "sub-delay", "0.1"]); }
                    "sous_titres.delai_moins_0_5" => { cmd(&["add", "sub-delay", "-0.5"]); }
                    "sous_titres.delai_moins_0_1" => { cmd(&["add", "sub-delay", "-0.1"]); }
                    "sous_titres.delai_reinitialiser" => {
                        if let Some(m) = player.borrow().as_ref() {
                            m.set_double("sub-delay", 0.0);
                        }
                    }
                    "sous_titres.police" => {
                        // Page Sous-titres des Réglages (police, taille…).
                        app.set_panel(4); app.set_panel_tab(4); refresh();
                    }
                    // Fenêtre
                    "fenetre.reduire" => app.window().set_minimized(true),
                    "fenetre.agrandir" => {
                        let maximized = app.window().is_maximized();
                        app.window().set_maximized(!maximized);
                    }
                    "fenetre.mini" => app.invoke_tool_clicked("pip".into()),
                    "fenetre.inspecteur" => app.set_notice(app.get_metrics_line()),
                    "fenetre.journaux" => open_log(&app),
                    "fenetre.premier_plan" => focus_window(&app),
                    // Aide
                    "aide.aide" => app.set_notice(
                        "Espace lecture/pause · F plein écran · Ctrl+O ouvrir · Ctrl+, réglages · Échap retour".into()),
                    "aide.diagnostic" => {
                        let diagnostic = format!(
                            "Pandia neuf 0.1.0 ({})\n{}",
                            std::env::consts::OS,
                            app.get_metrics_line());
                        if copy_to_clipboard(&diagnostic) {
                            app.set_notice("Diagnostic copié".into());
                        } else {
                            app.set_notice(app.get_metrics_line());
                        }
                    }
                    "aide.points_forts" => app.set_notice(
                        "Lecture MKV/MP4/MP3 façon IINA, menus complets, playlist et chapitres, réglages rapides".into()),
                    // Registre et dispatch ont divergé : dit, pas simulé.
                    _ => app.set_notice(
                        format!("Action branchée sans dispatch : {id}").into()),
                },
            }
        });
    }

    {
        let player = player.clone(); let refresh = refresh_panel.clone();
        let weak = app.as_weak(); let prefs_key = prefs.clone();
        let editing_field = editing_field.clone(); let state = state.clone();
        let current_path = current_path.clone();
        app.on_key_action(move |name| {
            let Some(app) = weak.upgrade() else { return };
            if !app.get_has_media() && !matches!(name.as_str(), "fullscreen"|"open"|"open-new-window"|"settings"|"history"|"playlist"|"escape"|"quit"|"close"|"help"|"logs"|"minimize"|"video-filters"|"audio-filters") {
                return;
            }
            match name.as_str() {
                "open" => app.invoke_open_file(),
                // Raccourcis affichés dans les menus (Ctrl+…).
                "open-new-window" => pick_and_spawn_new_window(&app),
                "quit" => { let _ = slint::quit_event_loop(); }
                "close" => {
                    if let Some(m) = player.borrow().as_ref() { m.command(&["stop"]); }
                    state.borrow_mut().close_media();
                    current_path.borrow_mut().clear();
                    app.set_has_media(false);
                    app.set_audio_only(false);
                    app.set_panel(0);
                    app.window().set_size(slint::LogicalSize::new(
                        pandia_neuf::layout::WELCOME_W, pandia_neuf::layout::WELCOME_H));
                }
                "goto" => {
                    *editing_field.borrow_mut() = "lecture.aller_a".to_string();
                    app.set_text_edit_label("Aller à (secondes ou mm:ss)".into());
                    app.set_text_edit_value(
                        pandia_neuf::fmt_time(state.borrow().position_s).into());
                    app.set_text_edit_open(true);
                }
                "video-filters" => { app.set_panel(2); app.set_panel_tab(1); refresh(); }
                "audio-filters" => { app.set_panel(2); app.set_panel_tab(2); refresh(); }
                "minimize" => app.window().set_minimized(true),
                "inspector" => app.set_notice(app.get_metrics_line()),
                "logs" => open_log(&app),
                "help" => app.set_notice(
                    "Espace lecture/pause · F plein écran · Ctrl+O ouvrir · Ctrl+, réglages · Échap retour".into()),
                "pause" => if let Some(m) = player.borrow().as_ref() {
                    m.command(&["cycle", "pause"]);
                },
                "back" => if let Some(m) = player.borrow().as_ref() {
                    m.command(&["seek", &format!("-{}", pref_num(&prefs_key.borrow(),"controls.seek_backward",10.0)), "relative"]);
                },
                "forward" => if let Some(m) = player.borrow().as_ref() {
                    m.command(&["seek", &format!("{}", pref_num(&prefs_key.borrow(),"controls.seek_forward",10.0)), "relative"]);
                },
                "vol-up" => if let Some(m) = player.borrow().as_ref() {
                    m.command(&["add", "volume", "5"]);
                },
                "vol-down" => if let Some(m) = player.borrow().as_ref() {
                    m.command(&["add", "volume", "-5"]);
                },
                "fullscreen" => {
                    let fs = !app.window().is_fullscreen();
                    app.window().set_fullscreen(fs);
                }
                "mini" => app.invoke_tool_clicked("pip".into()),
                "history" => { app.set_panel(3); refresh(); }
                "settings" => { app.set_panel(4); app.set_panel_tab(0); refresh(); }
                "playlist" => { app.set_panel(1); app.set_panel_tab(0); refresh(); }
                "screenshot" => if let Some(m) = player.borrow().as_ref() { m.command(&["screenshot"]); },
                "escape" => {
                    if app.get_menu_open() { app.set_menu_open(false); }
                    else if app.get_panel() != 0 { app.set_panel(0); }
                    else if app.window().is_fullscreen() {
                        app.window().set_fullscreen(false);
                    }
                }
                "mute" => if let Some(m) = player.borrow().as_ref() {
                    m.command(&["cycle", "mute"]);
                },
                "prev" => if let Some(m) = player.borrow().as_ref() {
                    m.command(&["playlist-prev"]);
                },
                "next" => if let Some(m) = player.borrow().as_ref() {
                    m.command(&["playlist-next"]);
                },
                "speed-up" | "speed-down" | "speed-reset" => {
                    if let Some(m) = player.borrow().as_ref() {
                        let cur = m.speed();
                        let next = match name.as_str() {
                            "speed-up" => (cur * 1.1).clamp(0.25, 16.0),
                            "speed-down" => (cur / 1.1).clamp(0.25, 16.0),
                            _ => 1.0,
                        };
                        m.set_double("speed", next);
                    }
                }
                _ => {}
            }
        });
    }

    {
        use slint::winit_030::{winit, EventResult, WinitWindowAccessor};
        let open_path = open_path.clone();
        let weak = app.as_weak();
        app.window().on_winit_window_event(move |_window, event| {
            match event {
                winit::event::WindowEvent::HoveredFile(_) => {
                    if let Some(app) = weak.upgrade() { app.set_drop_hover(true); }
                }
                winit::event::WindowEvent::HoveredFileCancelled => {
                    if let Some(app) = weak.upgrade() { app.set_drop_hover(false); }
                }
                winit::event::WindowEvent::DroppedFile(path) => {
                    if let Some(app) = weak.upgrade() { app.set_drop_hover(false); }
                    open_path(path.clone());
                }
                _ => {}
            }
            EventResult::Propagate
        });
    }

    if let Some(arg) = std::env::args().nth(1) {
        open_path(std::path::PathBuf::from(arg));
    }

    eprintln!(
        "[pandia-neuf] fenêtre prête en {:?} (données : {})",
        boot.elapsed(),
        settings_path.display()
    );
    app.run()?;

    // Fermeture propre : callback coupé, réglages sauvés.
    if let Some(m) = player.borrow_mut().as_mut() {
        m.shutdown();
    }
    {
        let path = current_path.borrow().clone();
        if !path.is_empty() && pref_bool(&prefs.borrow(),"general.record_history",true) {
            let s = state.borrow();
            let mut h = history.borrow_mut();
            h.update_progress(&path, s.position_s, s.duration_s);
            let _ = h.save_to(&history_path);
        }
    }
    let mut out = settings.clone();
    if pref_bool(&prefs.borrow(),"general.remember_volume",true) { out.volume = state.borrow().volume; }
    out.animations = app.get_animations_enabled();
    let _ = out.save_to(&settings_path);
    let _ = prefs.borrow().save_to(&Settings::data_dir().join("preferences.txt"));
    eprintln!("[pandia-neuf] {}", metrics.borrow().summary());
    Ok(())
}
