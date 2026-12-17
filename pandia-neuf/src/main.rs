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
    let playlist = Rc::new(RefCell::new(Playlist::new()));
    let quick = Rc::new(RefCell::new(QuickSettings::new()));
    let prefs = Rc::new(RefCell::new(Preferences::new()));
    let menu_ids: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let menu_enabled: Rc<RefCell<Vec<bool>>> = Rc::new(RefCell::new(Vec::new()));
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
    app.set_animations_enabled(settings.animations);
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
        let mut last_save = Instant::now();
        let mut interpolation_applied = false;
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
                    PlayerEvent::EndFile => {
                        s.paused = true;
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
                if !path.is_empty() {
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
        move |path: std::path::PathBuf| {
            let title = path.file_name().map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let key = path.to_string_lossy().into_owned();
            *pending_resume.borrow_mut() =
                history.borrow().find(&key).and_then(|r| r.resume_at());
            *current_path.borrow_mut() = key.clone();
            {
                let mut h = history.borrow_mut();
                h.touch(&key, &title, is_audio(&path));
                let _ = h.save_to(&history_path);
            }
            {
                let mut pl = playlist_open.borrow_mut();
                pl.add(PlaylistItem::new(path.clone(), title.clone(), None));
                if let Some(i) = pl.items().iter().position(|it| it.path == path) { pl.set_current(i); }
            }
            state.borrow_mut().open_media(title, is_audio(&path));
            let mut rc = 0;
            if let Some(m) = player.borrow().as_ref() {
                rc = m.command(&["loadfile", &path.to_string_lossy()]);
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
        app.on_open_url(move |url| {
            let url = url.trim().to_string();
            if url.is_empty() { return; }
            state.borrow_mut().open_media(url.clone(), false);
            let mut rc = 0;
            if let Some(m) = player.borrow().as_ref() {
                rc = m.command(&["loadfile", &url]);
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
        app.on_pointer_activity(move || {
            *osc_deadline.borrow_mut() =
                Instant::now() + std::time::Duration::from_millis(2500);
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
                    if mini { app.window().set_size(slint::LogicalSize::new(300.0, 200.0)); app.set_notice("Mini / PiP 300 — premier plan à prouver sous Windows".into()); }
                    else { app.window().set_size(slint::LogicalSize::new(1280.0, 720.0)); }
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
        let open_path = open_path.clone();
        app.on_panel_item(move |i| {
            let Some(app) = weak.upgrade() else { return };
            let (panel, tab, idx) = (app.get_panel(), app.get_panel_tab(), i.max(0) as usize);
            match (panel, tab) {
                (1, 0) => { let path = { let mut pl=playlist.borrow_mut(); pl.set_current(idx); pl.items().get(idx).map(|it| it.path.clone()) };
                            if let Some(p)=path { open_path(p); } }
                (1, _) => { if let Some(c)=chapters.borrow().chapters().get(idx).cloned() {
                                if let Some(m)=player.borrow().as_ref() { m.command(&["seek", &format!("{}", c.start_secs), "absolute"]); } } }
                (2, 0) => { if idx==1 { let v=!app.get_animations_enabled(); app.set_animations_enabled(v); } }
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
                                    if let Some(b)=f.as_bool() { f.set_bool(!b); }
                                    else if let pandia_neuf::panels::SettingKind::Choice(opts)=f.kind {
                                        let cur=if let pandia_neuf::panels::SettingValue::Choice(c)=f.value {c} else {0};
                                        f.set_choice((cur+1)%opts.len().max(1)); }
                                    else if let Some(v)=f.as_number() { f.set_number(v+1.0); }
                                    done=true; } n+=1; } } }
                _ => {}
            }
            refresh();
        });
    }
    // Menus : famille -> liste plate (sous-menu = nouvelle liste)
    {
        let weak = app.as_weak(); let state = state.clone(); let history = history.clone();
        let playlist = playlist.clone(); let menu_ids = menu_ids.clone(); let menu_enabled = menu_enabled.clone();
        let player = player.clone();
        app.on_menu_family(move |fam| {
            let Some(app) = weak.upgrade() else { return };
            let s = state.borrow();
            let ctx = pandia_neuf::menus::MenuContext {
                has_media: s.has_media, paused: s.paused, fullscreen: app.window().is_fullscreen(),
                speed: s.speed, volume: s.volume, mini: app.get_mini_mode(),
                music_mode: app.get_audio_only(),
                sidebar: match app.get_panel() { 1=>pandia_neuf::menus::Sidebar::Playlist, 2=>pandia_neuf::menus::Sidebar::Video, _=>pandia_neuf::menus::Sidebar::None },
                recent_count: history.borrow().recents.len(),
                playlist_count: playlist.borrow().len(),
                chapter_count: player.borrow().as_ref().and_then(|m| m.get_i64("chapter-list/count")).unwrap_or(0).max(0) as usize,
                ..Default::default()
            };
            drop(s);
            let menus = pandia_neuf::menus::build_menus(&ctx);
            if let Some(menu) = menus.iter().find(|m| m.label == fam.as_str()) {
                let mut ids=Vec::new(); let mut en=Vec::new(); let mut labels=Vec::new();
                for it in &menu.items {
                    ids.push(it.id.clone()); en.push(it.enabled && !it.separator);
                    labels.push(if it.separator { "────────".to_string() } else {
                        format!("{}{}{}{}", if it.checked==Some(true){"✓ "}else{"   "}, it.label,
                            if it.submenu.is_empty(){""}else{"  ▸"},
                            it.shortcut.as_ref().map(|sc| format!("   {sc}")).unwrap_or_default())
                    });
                }
                *menu_ids.borrow_mut()=ids; *menu_enabled.borrow_mut()=en;
                app.set_menu_title(menu.label.clone().into());
                app.set_menu_items(slint::ModelRc::new(slint::VecModel::from(labels.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())));
                app.set_menu_open(true);
            }
        });
    }
    {
        let weak = app.as_weak(); let menu_ids = menu_ids.clone(); let menu_enabled = menu_enabled.clone();
        let player = player.clone(); let refresh = refresh_panel.clone(); let history = history.clone();
        app.on_menu_item(move |i| {
            let Some(app) = weak.upgrade() else { return };
            let idx=i.max(0) as usize;
            let id = menu_ids.borrow().get(idx).cloned().unwrap_or_default();
            if !menu_enabled.borrow().get(idx).copied().unwrap_or(false) {
                app.set_notice("Entrée indisponible dans cet état".into()); return;
            }
            app.set_menu_open(false);
            let cmd = |args: &[&str]| { if let Some(m)=player.borrow().as_ref() { m.command(args); } };
            match id.as_str() {
                "fichier.ouvrir" | "fichier.ouvrir_nouvelle_fenetre" => app.invoke_open_file(),
                "fichier.ouvrir_url" | "fichier.ouvrir_url_nouvelle_fenetre" => app.set_url_open(true),
                "fichier.historique" => { app.set_panel(3); refresh(); }
                "fichier.recent.vider" => { history.borrow_mut().recents.clear(); app.set_notice("Récents vidés".into()); }
                "fichier.fermer" => { app.set_has_media(false); app.set_panel(0); }
                "lecture.pause" => cmd(&["cycle","pause"]),
                "lecture.avancer_5s" => cmd(&["seek","5","relative"]),
                "lecture.reculer_5s" => cmd(&["seek","-5","relative"]),
                "lecture.image_suivante" => cmd(&["frame-step"]),
                "lecture.image_precedente" => cmd(&["frame-back-step"]),
                "lecture.debut" => cmd(&["seek","0","absolute"]),
                "lecture.vitesse_x2" => cmd(&["multiply","speed","2"]),
                "lecture.vitesse_x1_1" => cmd(&["multiply","speed","1.1"]),
                "lecture.vitesse_0_5" => cmd(&["multiply","speed","0.5"]),
                "lecture.vitesse_x0_9" => cmd(&["multiply","speed","0.9"]),
                "lecture.vitesse_reinitialiser" => { if let Some(m)=player.borrow().as_ref(){ m.set_double("speed",1.0);} }
                "lecture.capture" => { cmd(&["screenshot"]); app.set_notice("Capture enregistrée".into()); }
                "lecture.boucle_ab" => cmd(&["ab-loop"]),
                "lecture.boucle_fichier" => cmd(&["cycle","loop-file"]),
                "lecture.boucle_playlist" => cmd(&["cycle","loop-playlist"]),
                "lecture.panneau_playlist" => { app.set_panel(1); app.set_panel_tab(0); refresh(); }
                "lecture.panneau_chapitres" => { app.set_panel(1); app.set_panel_tab(1); refresh(); }
                "lecture.fichier_suivant" => cmd(&["playlist-next"]),
                "lecture.fichier_precedent" => cmd(&["playlist-prev"]),
                "lecture.chapitre_suivant" => cmd(&["add","chapter","1"]),
                "lecture.chapitre_precedent" => cmd(&["add","chapter","-1"]),
                "video.panneau" => { app.set_panel(2); app.set_panel_tab(1); refresh(); }
                "video.plein_ecran" => app.invoke_toggle_fullscreen(),
                "video.pip" | "fenetre.mini" => app.invoke_tool_clicked("pip".into()),
                "audio.panneau" => { app.set_panel(2); app.set_panel_tab(2); refresh(); }
                "audio.muet" => cmd(&["cycle","mute"]),
                "audio.volume_plus_5" => cmd(&["add","volume","5"]),
                "audio.volume_moins_5" => cmd(&["add","volume","-5"]),
                "audio.volume_plus_1" => cmd(&["add","volume","1"]),
                "audio.volume_moins_1" => cmd(&["add","volume","-1"]),
                "audio.boucler_pistes" => cmd(&["cycle","audio"]),
                "video.boucler_pistes" => cmd(&["cycle","video"]),
                "sous_titres.panneau" => { app.set_panel(2); app.set_panel_tab(3); refresh(); }
                "sous_titres.boucler" => cmd(&["cycle","sub"]),
                "pandia.preferences" => { app.set_panel(4); app.set_panel_tab(0); refresh(); }
                "pandia.a_propos" => app.set_notice("Pandia neuf 0.1.0 — façon IINA 1.5.2, bleu Pandia + panda".into()),
                "pandia.mises_a_jour" => app.set_notice("Mises à jour : canal séparé, à brancher avant distribution".into()),
                "pandia.quitter" => { let _ = slint::quit_event_loop(); }
                "fenetre.inspecteur" => app.set_notice(app.get_metrics_line()),
                _ => app.set_notice(format!("{id} : branché au morceau suivant").into()),
            }
        });
    }

    {
        let player = player.clone();
        let weak = app.as_weak();
        app.on_key_action(move |name| {
            let Some(app) = weak.upgrade() else { return };
            if !app.get_has_media() && name.as_str() != "fullscreen" && name.as_str() != "open" {
                return;
            }
            match name.as_str() {
                "open" => app.invoke_open_file(),
                "pause" => if let Some(m) = player.borrow().as_ref() {
                    m.command(&["cycle", "pause"]);
                },
                "back" => if let Some(m) = player.borrow().as_ref() {
                    m.command(&["seek", "-10", "relative"]);
                },
                "forward" => if let Some(m) = player.borrow().as_ref() {
                    m.command(&["seek", "10", "relative"]);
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
                "history" => { app.set_panel(3); }
                "settings" => { app.set_panel(4); app.set_panel_tab(0); }
                "playlist" => { app.set_panel(1); app.set_panel_tab(0); }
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
        if !path.is_empty() {
            let s = state.borrow();
            let mut h = history.borrow_mut();
            h.update_progress(&path, s.position_s, s.duration_s);
            let _ = h.save_to(&history_path);
        }
    }
    let mut out = settings.clone();
    out.volume = state.borrow().volume;
    let _ = out.save_to(&settings_path);
    eprintln!("[pandia-neuf] {}", metrics.borrow().summary());
    Ok(())
}
