//! Pandia — prototype technique Rust + Slint + libmpv, itération 2.
//!
//! l’utilisateur a décidé de continuer en Rust pour le design et la
//! fluidité (RAM mesurée chez lui en lecture MKV 1080p : Rust
//! 246 Mo, Python 228 Mo ; caches mpv réduits dans `logic` pour
//! viser sous les 228 Mo). La version Python reste intacte.
//!
//! Itération 2 : poignées rondes glissables (film + volume, valeurs
//! exactes pendant le glissement), icônes dessinées, auto-masquage
//! de la pilule, plein écran, menu engrenage / clic droit (pistes
//! audio et sous-titres par langue, vitesse), raccourcis clavier.
//! Pandia reste juste un lecteur média.
//!
//! Usage : `cargo run --release -- [chemin\vers\video.mkv]`

use pandia_prototype::{logic, mpv, update};

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::{ComponentHandle, GraphicsAPI, ModelRc, RenderingState, SharedString, Timer, TimerMode, VecModel};

slint::include_modules!();

/// Appelé par mpv quand une nouvelle image est prête : on demande à
/// Slint de redessiner (le rendu se fait en BeforeRendering).
extern "C" fn on_mpv_frame(userdata: *mut std::ffi::c_void) {
    let weak = unsafe { &*(userdata as *const slint::Weak<AppWindow>) };
    let weak = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(app) = weak.upgrade() {
            app.window().request_redraw();
        }
    });
}

/// État d'interface qui ne vit pas dans Slint.
struct UiState {
    last_activity: Instant,
    dragging: bool,
    pill_hover_count: i32,
    previous_volume: f64,
    audio_ids: Vec<i64>,
    subtitle_ids: Vec<Option<i64>>, // index 0 = désactivés
}

impl UiState {
    fn new() -> Self {
        UiState {
            last_activity: Instant::now(),
            dragging: false,
            pill_hover_count: 0,
            previous_volume: 100.0,
            audio_ids: Vec::new(),
            subtitle_ids: vec![None],
        }
    }

    fn wake(&mut self, app: &AppWindow) {
        self.last_activity = Instant::now();
        if !app.get_pill_visible() {
            app.set_pill_visible(true);
        }
    }
}

fn labels_model(labels: Vec<String>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(
        labels.into_iter().map(SharedString::from).collect::<Vec<_>>(),
    ))
}

/// Relit les pistes du film et remplit le menu (libellés par langue).
fn refresh_tracks(app: &AppWindow, player: &Option<mpv::Mpv>, state: &mut UiState) {
    let tracks = player.as_ref().map(|m| m.tracks()).unwrap_or_default();
    let mut audio_labels = Vec::new();
    let mut subtitle_labels = vec!["Désactivés".to_string()];
    state.audio_ids.clear();
    state.subtitle_ids = vec![None];
    let mut audio_selected = -1;
    let mut subtitle_selected = 0;
    for track in &tracks {
        match track.kind {
            logic::TrackKind::Audio => {
                if track.selected {
                    audio_selected = audio_labels.len() as i32;
                }
                state.audio_ids.push(track.id);
                audio_labels.push(logic::track_label(track));
            }
            logic::TrackKind::Subtitle => {
                if track.selected {
                    subtitle_selected = subtitle_labels.len() as i32;
                }
                state.subtitle_ids.push(Some(track.id));
                subtitle_labels.push(logic::track_label(track));
            }
            logic::TrackKind::Other => {}
        }
    }
    app.set_audio_labels(labels_model(audio_labels));
    app.set_subtitle_labels(labels_model(subtitle_labels));
    app.set_audio_selected(audio_selected);
    app.set_subtitle_selected(subtitle_selected);
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Mode assistant de mise à jour : copie temporaire de Pandia,
    // aucune fenêtre, elle tire, compile et relance (voir update.rs).
    let args: Vec<String> = std::env::args().collect();
    if let Some((pid, repo)) = update::parse_self_update(&args) {
        update::run_self_update(pid, &repo);
        return Ok(());
    }

    let app = AppWindow::new()?;
    app.set_app_version(
        format!("{} ({})", env!("CARGO_PKG_VERSION"), env!("PANDIA_GIT_HASH")).into(),
    );
    let ui: Rc<RefCell<UiState>> = Rc::new(RefCell::new(UiState::new()));

    // libmpv est optionnel au démarrage : sans DLL, l'accueil s'affiche
    // quand même et le statut explique quoi faire (voir README).
    let player: Rc<RefCell<Option<mpv::Mpv>>> = Rc::new(RefCell::new(None));
    match mpv::Mpv::new() {
        Ok(m) => *player.borrow_mut() = Some(m),
        Err(e) => app.set_status(e.into()),
    }

    // Rendu vidéo sous l'interface Slint.
    {
        let player = player.clone();
        let weak_box = Box::new(app.as_weak());
        let weak_ptr = Box::into_raw(weak_box) as *mut std::ffi::c_void;
        let weak = app.as_weak();
        app.window().set_rendering_notifier(move |state, api| {
            let Some(app) = weak.upgrade() else { return };
            match state {
                RenderingState::RenderingSetup => {
                    if let GraphicsAPI::NativeOpenGL { .. } = api {
                        if let Some(m) = player.borrow_mut().as_mut() {
                            if let Err(e) = m.init_render(on_mpv_frame, weak_ptr) {
                                app.set_status(e.into());
                            }
                        }
                    } else {
                        app.set_status(
                            "Backend graphique non OpenGL : relancer avec SLINT_BACKEND=winit-femtovg"
                                .into(),
                        );
                    }
                }
                RenderingState::BeforeRendering => {
                    if app.get_playing() {
                        if let Some(m) = player.borrow().as_ref() {
                            let size = app.window().size();
                            m.render(size.width as i32, size.height as i32);
                        }
                    }
                }
                _ => {}
            }
        })?;
    }

    // Ouvrir un fichier (dialogue natif ou argument en ligne de commande).
    let open_path = {
        let player = player.clone();
        let ui = ui.clone();
        let weak = app.as_weak();
        move |path: String| {
            let Some(app) = weak.upgrade() else { return };
            if let Some(m) = player.borrow().as_ref() {
                m.load(&path);
                m.set_paused(false);
                app.set_playing(true);
                app.set_paused(false);
                app.set_menu_open(false);
                app.set_position(0.0);
                app.set_duration(0.0);
                app.set_seek_ratio(0.0);
                app.set_speed_selected(2);
                app.set_status(path.into());
                ui.borrow_mut().wake(&app);
                app.window().request_redraw();
            }
        }
    };
    {
        let open_path = open_path.clone();
        app.on_open_file(move || {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("Vidéos", logic::VIDEO_EXTENSIONS)
                .pick_file()
            {
                open_path(path.to_string_lossy().into_owned());
            }
        });
    }
    if let Some(path) = logic::video_arg(&args) {
        open_path(path);
    }

    // Lecture / pause (bouton et touche Espace partagent ce chemin).
    let toggle_pause = {
        let player = player.clone();
        let ui = ui.clone();
        let weak = app.as_weak();
        move || {
            if let (Some(app), Some(m)) = (weak.upgrade(), player.borrow().as_ref()) {
                let state = if app.get_paused() {
                    logic::PlaybackState::Paused
                } else {
                    logic::PlaybackState::Playing
                };
                let paused = state.toggle_pause().is_paused();
                m.set_paused(paused);
                app.set_paused(paused);
                ui.borrow_mut().wake(&app); // pilule visible en pause
            }
        }
    };
    {
        let toggle_pause = toggle_pause.clone();
        app.on_play_pause(move || toggle_pause());
    }
    {
        let player = player.clone();
        app.on_seek_relative(move |delta| {
            if let Some(m) = player.borrow().as_ref() {
                m.command_owned(&logic::seek_relative_command(delta as f64));
            }
        });
    }

    // Poignée du film : temps exact affiché pendant le glissement
    // (côté Slint), saut seulement au relâchement. Le clic simple
    // suit le même chemin (appui + relâchement au même endroit).
    {
        let ui = ui.clone();
        let weak = app.as_weak();
        app.on_seek_dragging(move |_ratio| {
            if let Some(app) = weak.upgrade() {
                let mut ui = ui.borrow_mut();
                ui.dragging = true;
                ui.wake(&app);
            }
        });
    }
    {
        let player = player.clone();
        let ui = ui.clone();
        let weak = app.as_weak();
        app.on_seek_released(move |ratio| {
            if let (Some(app), Some(m)) = (weak.upgrade(), player.borrow().as_ref()) {
                let target = logic::seek_from_ratio(ratio as f64, app.get_duration() as f64);
                m.command_owned(&logic::seek_absolute_command(
                    target,
                    app.get_duration() as f64,
                ));
                app.set_position(target as f32);
                let mut ui = ui.borrow_mut();
                ui.dragging = false;
                ui.wake(&app);
            }
        });
    }

    // Poignée du volume : réglage en direct, pourcentage affiché.
    {
        let player = player.clone();
        let ui = ui.clone();
        let weak = app.as_weak();
        app.on_volume_dragged(move |ratio| {
            if let (Some(app), Some(m)) = (weak.upgrade(), player.borrow().as_ref()) {
                let volume = logic::volume_from_ratio(ratio as f64);
                m.set_volume(volume);
                app.set_volume(volume as f32);
                let mut ui = ui.borrow_mut();
                if volume > 0.0 {
                    ui.previous_volume = volume;
                }
                ui.wake(&app);
            }
        });
    }
    let toggle_mute = {
        let player = player.clone();
        let ui = ui.clone();
        let weak = app.as_weak();
        move || {
            if let (Some(app), Some(m)) = (weak.upgrade(), player.borrow().as_ref()) {
                let mut ui = ui.borrow_mut();
                let volume = if app.get_volume() > 0.0 {
                    ui.previous_volume = app.get_volume() as f64;
                    0.0
                } else {
                    ui.previous_volume
                };
                m.set_volume(volume);
                app.set_volume(volume as f32);
                app.set_volume_ratio((volume / 100.0) as f32);
                ui.wake(&app);
            }
        }
    };
    {
        let toggle_mute = toggle_mute.clone();
        app.on_toggle_mute(move || toggle_mute());
    }

    // Plein écran (bouton, touche F, double-clic sur le film).
    let toggle_fullscreen = {
        let ui = ui.clone();
        let weak = app.as_weak();
        move || {
            if let Some(app) = weak.upgrade() {
                app.set_is_fullscreen(!app.get_is_fullscreen());
                ui.borrow_mut().wake(&app);
            }
        }
    };
    {
        let toggle_fullscreen = toggle_fullscreen.clone();
        app.on_toggle_fullscreen(move || toggle_fullscreen());
    }

    // Menu engrenage / clic droit : pistes relues à chaque ouverture,
    // donc toujours à jour (film chargé, piste changée…).
    {
        let player = player.clone();
        let ui = ui.clone();
        let weak = app.as_weak();
        app.on_request_menu(move || {
            if let Some(app) = weak.upgrade() {
                let mut ui = ui.borrow_mut();
                if app.get_menu_open() {
                    app.set_menu_open(false);
                } else {
                    refresh_tracks(&app, &player.borrow(), &mut ui);
                    app.set_menu_open(true);
                }
                ui.wake(&app);
            }
        });
    }
    {
        let weak = app.as_weak();
        app.on_close_menu(move || {
            if let Some(app) = weak.upgrade() {
                app.set_menu_open(false);
            }
        });
    }
    {
        let player = player.clone();
        let ui = ui.clone();
        let weak = app.as_weak();
        app.on_select_audio(move |index| {
            if let (Some(app), Some(m)) = (weak.upgrade(), player.borrow().as_ref()) {
                let mut ui = ui.borrow_mut();
                if let Some(id) = ui.audio_ids.get(index as usize) {
                    m.command_owned(&logic::track_command(
                        logic::TrackKind::Audio,
                        Some(*id),
                    ));
                    app.set_audio_selected(index);
                }
                app.set_menu_open(false);
                ui.wake(&app);
            }
        });
    }
    {
        let player = player.clone();
        let ui = ui.clone();
        let weak = app.as_weak();
        app.on_select_subtitle(move |index| {
            if let (Some(app), Some(m)) = (weak.upgrade(), player.borrow().as_ref()) {
                let mut ui = ui.borrow_mut();
                if let Some(id) = ui.subtitle_ids.get(index as usize) {
                    m.command_owned(&logic::track_command(
                        logic::TrackKind::Subtitle,
                        *id,
                    ));
                    app.set_subtitle_selected(index);
                }
                app.set_menu_open(false);
                ui.wake(&app);
            }
        });
    }
    {
        let player = player.clone();
        let ui = ui.clone();
        let weak = app.as_weak();
        app.on_select_speed(move |index| {
            if let (Some(app), Some(m)) = (weak.upgrade(), player.borrow().as_ref()) {
                m.command_owned(&logic::speed_command(logic::speed_at(index)));
                app.set_speed_selected(index);
                app.set_menu_open(false);
                ui.borrow_mut().wake(&app);
            }
        });
    }

    {
        let player = player.clone();
        let ui = ui.clone();
        let weak = app.as_weak();
        app.on_back_home(move || {
            if let (Some(app), Some(m)) = (weak.upgrade(), player.borrow().as_ref()) {
                m.command_owned(&logic::stop_command());
                app.set_playing(false);
                app.set_paused(true);
                app.set_menu_open(false);
                app.set_is_fullscreen(false);
                ui.borrow_mut().wake(&app);
            }
        });
    }

    // Auto-masquage : activité souris et survol de la pilule.
    {
        let ui = ui.clone();
        let weak = app.as_weak();
        app.on_activity(move || {
            if let Some(app) = weak.upgrade() {
                ui.borrow_mut().wake(&app);
            }
        });
    }
    {
        let ui = ui.clone();
        let weak = app.as_weak();
        app.on_pill_hover_changed(move |hovered| {
            if let Some(app) = weak.upgrade() {
                let mut ui = ui.borrow_mut();
                ui.pill_hover_count = (ui.pill_hover_count + if hovered { 1 } else { -1 }).max(0);
                if hovered {
                    ui.wake(&app);
                }
            }
        });
    }

    // Raccourcis : Espace, flèches ±5 s, M muet, F plein écran,
    // Échap ferme le menu puis sort du plein écran.
    {
        let player = player.clone();
        let ui = ui.clone();
        let weak = app.as_weak();
        let toggle_pause = toggle_pause.clone();
        let toggle_mute = toggle_mute.clone();
        let toggle_fullscreen = toggle_fullscreen.clone();
        app.on_key_pressed(move |key| {
            let Some(app) = weak.upgrade() else { return };
            match logic::key_action(&key, app.get_playing()) {
                Some(logic::KeyAction::TogglePause) => toggle_pause(),
                Some(logic::KeyAction::SeekBack5) => {
                    if let Some(m) = player.borrow().as_ref() {
                        m.command_owned(&logic::seek_relative_command(-5.0));
                    }
                    ui.borrow_mut().wake(&app);
                }
                Some(logic::KeyAction::SeekForward5) => {
                    if let Some(m) = player.borrow().as_ref() {
                        m.command_owned(&logic::seek_relative_command(5.0));
                    }
                    ui.borrow_mut().wake(&app);
                }
                Some(logic::KeyAction::ToggleMute) => toggle_mute(),
                Some(logic::KeyAction::ToggleFullscreen) => toggle_fullscreen(),
                Some(logic::KeyAction::ExitFullscreenOrMenu) => {
                    if app.get_menu_open() {
                        app.set_menu_open(false);
                    } else if app.get_is_fullscreen() {
                        app.set_is_fullscreen(false);
                    }
                    ui.borrow_mut().wake(&app);
                }
                None => {}
            }
        });
    }

    // Bouton « Mettre à jour » : vérification en thread de fond,
    // statuts en français, fermeture propre quand l'assistant
    // temporaire prend le relais (il relance Pandia tout seul).
    {
        let weak = app.as_weak();
        app.on_check_update(move || {
            let weak = weak.clone();
            std::thread::spawn(move || {
                let set = |busy: bool, msg: String| {
                    let weak = weak.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(app) = weak.upgrade() {
                            app.set_update_busy(busy);
                            app.set_update_status(msg.into());
                        }
                    });
                };
                set(true, "Vérification…".into());
                let checked = update::repo_root()
                    .ok_or_else(|| {
                        "Dépôt Pandia introuvable : mise à jour impossible depuis cet emplacement."
                            .to_string()
                    })
                    .and_then(|repo| update::update_available(&repo).map(|a| (repo, a)));
                match checked {
                    Ok((_, false)) => set(false, "Déjà à jour.".into()),
                    Ok((repo, true)) => {
                        set(true, "Mise à jour en cours, Pandia va redémarrer…".into());
                        match update::spawn_updater(&repo) {
                            Ok(()) => {
                                let _ = slint::invoke_from_event_loop(|| { let _ = slint::quit_event_loop(); });
                            }
                            Err(e) => set(false, e),
                        }
                    }
                    Err(e) => set(false, e),
                }
            });
        });
    }

    // Position / durée + auto-masquage : interrogation légère,
    // 4 fois par seconde, uniquement pendant la lecture.
    let timer = Timer::default();
    {
        let player = player.clone();
        let ui = ui.clone();
        let weak = app.as_weak();
        timer.start(TimerMode::Repeated, Duration::from_millis(250), move || {
            let Some(app) = weak.upgrade() else { return };
            if !app.get_playing() {
                return;
            }
            if let Some(m) = player.borrow().as_ref() {
                if let Some(pos) = m.property_f64("time-pos") {
                    app.set_position(logic::sanitize_seconds(pos) as f32);
                }
                if let Some(dur) = m.property_f64("duration") {
                    app.set_duration(logic::sanitize_seconds(dur) as f32);
                }
            }
            let ui = ui.borrow();
            if !ui.dragging && app.get_duration() > 0.0 {
                app.set_seek_ratio(
                    logic::progress_ratio(
                        app.get_position() as f64,
                        app.get_duration() as f64,
                    ) as f32,
                );
            }
            if app.get_paused() && !app.get_pill_visible() {
                app.set_pill_visible(true); // jamais masquée en pause
            } else if logic::should_hide_pill(
                ui.last_activity.elapsed().as_millis() as u64,
                true,
                app.get_paused(),
                app.get_menu_open(),
                ui.pill_hover_count > 0,
                ui.dragging,
            ) {
                app.set_pill_visible(false);
            }
        });
    }

    app.run()?;
    Ok(())
}
