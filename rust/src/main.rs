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
use std::sync::atomic::{AtomicBool, Ordering};
use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::{ComponentHandle, GraphicsAPI, ModelRc, RenderingState, SharedString, Timer, TimerMode, VecModel};

slint::include_modules!();

/// Appelé par mpv quand une nouvelle image est prête : on demande à
/// Slint de redessiner (le rendu se fait en BeforeRendering).
static REDRAW_PENDING: AtomicBool = AtomicBool::new(false);

extern "C" fn on_mpv_frame(userdata: *mut std::ffi::c_void) {
    // Coalescence : une seule demande en vol, pas un aller-retour
    // event-loop par image mpv.
    if REDRAW_PENDING.swap(true, Ordering::AcqRel) {
        return;
    }
    let weak = unsafe { &*(userdata as *const slint::Weak<AppWindow>) };
    let weak = weak.clone();
    if slint::invoke_from_event_loop(move || {
        REDRAW_PENDING.store(false, Ordering::Release);
        if let Some(app) = weak.upgrade() {
            app.window().request_redraw();
        }
    })
    .is_err()
    {
        REDRAW_PENDING.store(false, Ordering::Release);
    }
}

const SOON_NOTICE: &str = "Bientôt";

/// État d'interface qui ne vit pas dans Slint.
struct UiState {
    last_activity: Instant,
    dragging: bool,
    pill_hover_sources: Vec<String>,
    menu_closed_by_click_at: Option<Instant>,
    pending_speed_reset: bool,
    seek_hold: Option<(f64, Instant)>,
    previous_volume: f64,
    muted: bool,
    ended: bool,
    notice_until: Option<Instant>,
    volume_label_until: Option<Instant>,
    audio_ids: Vec<i64>,
    subtitle_ids: Vec<Option<i64>>, // index 0 = désactivés
}

impl UiState {
    fn new() -> Self {
        UiState {
            last_activity: Instant::now(),
            dragging: false,
            pill_hover_sources: Vec::new(),
            menu_closed_by_click_at: None,
            pending_speed_reset: false,
            seek_hold: None,
            previous_volume: 100.0,
            muted: false,
            ended: false,
            notice_until: None,
            volume_label_until: None,
            audio_ids: Vec::new(),
            subtitle_ids: vec![None],
        }
    }

    fn wake(&mut self, app: &AppWindow) {
        // Toute action efface la notice éphémère « Bientôt ».
        if app.get_notice() == SOON_NOTICE {
            app.set_notice("".into());
            self.notice_until = None;
        }
        self.last_activity = Instant::now();
        if !app.get_bars_visible() {
            app.set_bars_visible(true);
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

/// Sélectionne une piste audio ou sous-titres et ferme le menu.
fn select_track(
    app: &AppWindow,
    player: &Option<mpv::Mpv>,
    state: &mut UiState,
    kind: logic::TrackKind,
    index: i32,
) {
    // Index négatif (aucune piste sélectionnée côté Slint) : ne
    // jamais le convertir en usize géant, ne rien envoyer à mpv.
    // L'index 0 des sous-titres vaut None = « Désactivés », et doit
    // bien envoyer sid no + sub-visibility no (voir track_commands).
    let id = if index < 0 {
        None
    } else {
        match kind {
            logic::TrackKind::Audio => state
                .audio_ids
                .get(index as usize)
                .copied()
                .map(Some),
            logic::TrackKind::Subtitle => {
                state.subtitle_ids.get(index as usize).copied()
            }
            logic::TrackKind::Other => None,
        }
    };
    if let (Some(id), Some(m)) = (id, player.as_ref()) {
        for command in logic::track_commands(kind, id) {
            m.command_owned(&command);
        }
        match kind {
            logic::TrackKind::Audio => app.set_audio_selected(index),
            logic::TrackKind::Subtitle => app.set_subtitle_selected(index),
            logic::TrackKind::Other => {}
        }
    }
    app.set_menu_open(false);
    state.wake(app);
}

/// Fin de fichier, un seul endroit pour les branches pause et
/// lecture du tick : mpv ET interface en pause, barres visibles,
/// position/seek à la fin, notice claire.
fn mark_ended(app: &AppWindow, player: Option<&mpv::Mpv>, state: &mut UiState) {
    state.ended = true;
    state.pending_speed_reset = false;
    state.seek_hold = None;
    if let Some(m) = player {
        m.set_paused(true);
    }
    app.set_paused(true);
    app.set_bars_visible(true);
    app.set_position(app.get_duration());
    // EOF pendant un glissement de poignée : ne pas écraser le ratio
    // sous le doigt, le relâchement décidera (seek_released).
    if !state.dragging {
        app.set_seek_ratio(1.0);
    }
    app.set_notice(
        "Lecture terminée — Espace pour relire, Ctrl+O pour ouvrir un autre fichier.".into(),
    );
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
    app.set_speed_labels(labels_model(
        logic::SPEEDS.iter().map(|v| logic::speed_label(*v)).collect(),
    ));
    app.set_speed_selected(logic::NORMAL_SPEED_INDEX);
    app.set_speed_short_label(logic::speed_short_label(1.0).into());
    app.set_volume_ratio(1.0);
    app.set_app_version(
        format!("{} ({})", env!("CARGO_PKG_VERSION"), env!("PANDIA_GIT_HASH")).into(),
    );
    // Échec de mise à jour récent : le dire tout de suite, le
    // bouton sait reproposer la recompilation (voir update.rs).
    if let Some(notice) = update::last_failure_notice() {
        app.set_update_status(notice.into());
    }
    let ui: Rc<RefCell<UiState>> = Rc::new(RefCell::new(UiState::new()));

    // libmpv est optionnel au démarrage : sans DLL, le lecteur s'affiche
    // quand même et le statut explique quoi faire (voir README).
    let player: Rc<RefCell<Option<mpv::Mpv>>> = Rc::new(RefCell::new(None));
    match mpv::Mpv::new() {
        Ok(m) => *player.borrow_mut() = Some(m),
        Err(e) => app.set_notice(e.into()),
    }

    // Rendu vidéo sous l'interface Slint.
    {
        let player = player.clone();
        // Fuite volontaire : le callback mpv peut être appelé depuis
        // un autre thread pendant toute la durée de vie du lecteur.
        // Cette unique allocation n'est jamais libérée, ce qui évite
        // tout use-after-free si mpv survit à la fenêtre.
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
                                app.set_notice(e.into());
                            }
                        }
                    } else {
                        app.set_notice(
                            "Backend graphique non OpenGL : relancer avec SLINT_BACKEND=winit-femtovg"
                                .into(),
                        );
                    }
                }
                RenderingState::BeforeRendering => {
                    // Même en pause, on redessine la vidéo à chaque
                    // frame Slint : l'interface efface/redessine la
                    // scène (barres qui glissent par-dessus), sauter
                    // le rendu mpv sans nouvelle image effacerait le
                    // film sous l'UI. Pas d'optimisation risquée ici.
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

    // Clic vidéo différé, créé avant open_path/open_dialog/toggle_pause
    // pour que tous annulent un clic simple en attente (220 ms).
    let click_timer = Rc::new(Timer::default());

    // Ouvrir un fichier (dialogue natif ou argument en ligne de commande).
    let open_path = {
        let player = player.clone();
        let ui = ui.clone();
        let weak = app.as_weak();
        let click_timer = click_timer.clone();
        move |path: String| {
            click_timer.stop();
            let Some(app) = weak.upgrade() else { return };
            if !logic::is_supported_video(std::path::Path::new(&path)) {
                app.set_notice("Format vidéo non pris en charge.".into());
                ui.borrow_mut().wake(&app);
                return;
            }
            if let Some(m) = player.borrow().as_ref() {
                // Vitesse normale avant et après loadfile, puis
                // réaffirmée par le tick jusqu'à durée connue :
                // le chargement asynchrone ne doit pas la désynchroniser.
                m.set_speed(1.0);
                m.load(&path);
                m.set_speed(1.0);
                m.set_paused(false);
                {
                    let mut ui = ui.borrow_mut();
                    ui.ended = false;
                    ui.seek_hold = None;
                    ui.pending_speed_reset = true;
                    ui.pill_hover_sources.clear();
                }
                app.set_playing(true);
                app.set_paused(false);
                app.set_menu_open(false);
                app.set_position(0.0);
                app.set_duration(0.0);
                app.set_seek_ratio(0.0);
                app.set_speed_selected(logic::NORMAL_SPEED_INDEX);
                app.set_speed_short_label(logic::speed_short_label(1.0).into());
                app.set_file_title(logic::file_title(&path).into());
                app.set_notice("".into());
                ui.borrow_mut().wake(&app);
                app.window().request_redraw();
            }
        }
    };
    let open_dialog = {
        let open_path = open_path.clone();
        let player = player.clone();
        let ui = ui.clone();
        let weak = app.as_weak();
        let click_timer = click_timer.clone();
        move || {
            click_timer.stop();
            // Fermer le menu ici, sans wake : open_path réveillera
            // une seule fois (avant, close-menu + open_path = double
            // wake pour le même clic dans le menu).
            if let Some(app) = weak.upgrade() {
                app.set_menu_open(false);
            }
            // Pause pendant le dialogue : la lecture ne défile pas
            // derrière, reprise si annulation.
            let resume = weak
                .upgrade()
                .map(|app| app.get_playing() && !app.get_paused())
                .unwrap_or(false);
            if resume {
                if let Some(m) = player.borrow().as_ref() {
                    m.set_paused(true);
                }
            }
            match rfd::FileDialog::new()
                .add_filter("Vidéos", logic::VIDEO_EXTENSIONS)
                .pick_file()
            {
                Some(path) => open_path(path.to_string_lossy().into_owned()),
                None => {
                    if resume {
                        if let Some(m) = player.borrow().as_ref() {
                            m.set_paused(false);
                        }
                    }
                    if let Some(app) = weak.upgrade() {
                        ui.borrow_mut().wake(&app);
                    }
                }
            }
        }
    };
    {
        let open_dialog = open_dialog.clone();
        app.on_open_file(move || open_dialog());
    }
    if let Some(path) = logic::video_arg(&args) {
        open_path(path);
    }

    // Lecture / pause (bouton et touche Espace partagent ce chemin).
    let toggle_pause = {
        let player = player.clone();
        let ui = ui.clone();
        let weak = app.as_weak();
        let click_timer = click_timer.clone();
        move || {
            click_timer.stop();
            if let (Some(app), Some(m)) = (weak.upgrade(), player.borrow().as_ref()) {
                if !app.get_playing() {
                    return;
                }
                let mut ui = ui.borrow_mut();
                if ui.ended {
                    // Fin de fichier : relire depuis le début.
                    ui.ended = false;
                    m.command_owned(&logic::seek_absolute_command(0.0, app.get_duration() as f64));
                    m.set_paused(false);
                    app.set_paused(false);
                    app.set_notice("".into());
                } else {
                    let paused = !app.get_paused();
                    m.set_paused(paused);
                    app.set_paused(paused);
                }
                ui.wake(&app); // pilule visible en pause
            }
        }
    };
    {
        let toggle_pause = toggle_pause.clone();
        app.on_play_pause(move || toggle_pause());
    }
    let seek_relative = {
        let player = player.clone();
        let ui = ui.clone();
        let weak = app.as_weak();
        move |delta: f64| {
            if let (Some(app), Some(m)) = (weak.upgrade(), player.borrow().as_ref()) {
                let duration = app.get_duration() as f64;
                let target =
                    logic::seek_relative_target(app.get_position() as f64, delta, duration);
                m.command_owned(&logic::seek_absolute_command(target, duration));
                app.set_position(target as f32);
                ui.borrow_mut().ended = false;
                ui.borrow_mut().wake(&app);
            }
        }
    };
    {
        let seek_relative = seek_relative.clone();
        app.on_seek_relative(move |delta| seek_relative(delta as f64));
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
        let ui = ui.clone();
        let weak = app.as_weak();
        app.on_seek_cancelled(move || {
            if let Some(app) = weak.upgrade() {
                let mut ui = ui.borrow_mut();
                ui.dragging = false;
                // Le glissement a déplacé le ratio sans seek : le
                // remettre sur la position réelle. En EOF le tick ne
                // le recalculera pas, donc 1.0 explicite via ended.
                app.set_seek_ratio(if ui.ended {
                    1.0
                } else {
                    logic::progress_ratio(
                        app.get_position() as f64,
                        app.get_duration() as f64,
                    ) as f32
                });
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
                app.set_seek_ratio(ratio.clamp(0.0, 1.0));
                let mut ui = ui.borrow_mut();
                ui.dragging = false;
                // Seek en arrière depuis la fin : ce n'est plus EOF,
                // sinon Espace relirait depuis le début au lieu de
                // reprendre là où la poignée a été relâchée.
                if target < app.get_duration() as f64 {
                    ui.ended = false;
                }
                // Garde temporaire : le tick ne doit pas réafficher
                // l'ancienne position mpv le temps que le seek
                // aboutisse (retour arrière bref de la poignée).
                ui.seek_hold = Some((target, Instant::now() + Duration::from_secs(1)));
                ui.wake(&app);
            }
        });
    }

    // Volume visible dans la pilule : icône muet + slider, plus
    // molette sur la vidéo et la pilule, flèches haut/bas, menu
    // clic droit. Retour éphémère « Volume : 65 % » au-dessus.
    let apply_volume = {
        let player = player.clone();
        let ui = ui.clone();
        let weak = app.as_weak();
        move |volume: f64, raise: bool| {
            if let (Some(app), Some(m)) = (weak.upgrade(), player.borrow().as_ref()) {
                let volume = logic::clamp_volume(volume);
                let mut ui = ui.borrow_mut();
                // Monter le volume démute ; le baisser (molette bas,
                // flèche bas, menu) garde le son coupé.
                if raise && ui.muted {
                    m.set_muted(false);
                    ui.muted = false;
                    app.set_muted(false);
                }
                m.set_volume(volume);
                app.set_volume(volume as f32);
                app.set_volume_ratio((volume / 100.0) as f32);
                // Pendant le mute, baisser le volume ne doit pas
                // écraser le volume à restaurer au démute.
                if volume > 0.0 && !ui.muted {
                    ui.previous_volume = volume;
                }
                app.set_volume_label(
                    if ui.muted || volume == 0.0 {
                        "Son coupé".to_string()
                    } else {
                        format!("Volume : {} %", volume.round() as i64)
                    }
                    .into(),
                );
                ui.volume_label_until = Some(Instant::now() + Duration::from_millis(1200));
                ui.wake(&app);
            }
        }
    };
    {
        let apply_volume = apply_volume.clone();
        let weak = app.as_weak();
        app.global::<PillBridge>().on_volume_wheel(move |delta_y_px| {
            if let Some(app) = weak.upgrade() {
                apply_volume(
                    logic::volume_from_wheel(app.get_volume() as f64, delta_y_px as f64),
                    delta_y_px > 0.0,
                );
            }
        });
    }
    {
        let apply_volume = apply_volume.clone();
        let weak = app.as_weak();
        app.on_volume_step(move |delta| {
            if let Some(app) = weak.upgrade() {
                apply_volume(
                    logic::volume_step(app.get_volume() as f64, delta as f64),
                    delta > 0.0,
                );
            }
        });
    }
    {
        let apply_volume = apply_volume.clone();
        let weak = app.as_weak();
        app.on_volume_set(move |volume| {
            if let Some(app) = weak.upgrade() {
                let volume = volume as f64;
                apply_volume(volume, volume > app.get_volume() as f64);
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
                if ui.muted {
                    // Démuter restaure le volume d'avant le mute,
                    // même si la molette l'a baissé entre-temps
                    // (previous_volume n'est pas écrasé pendant mute).
                    let volume = logic::clamp_volume(ui.previous_volume);
                    ui.muted = false;
                    m.set_muted(false);
                    app.set_muted(false);
                    m.set_volume(volume);
                    app.set_volume(volume as f32);
                    app.set_volume_ratio((volume / 100.0) as f32);
                } else if app.get_volume() > 0.0 {
                    ui.previous_volume = app.get_volume() as f64;
                    ui.muted = true;
                    m.set_muted(true);
                    app.set_muted(true);
                } else {
                    // Volume à 0 sans mute : restaurer le précédent.
                    let volume = ui.previous_volume;
                    m.set_volume(volume);
                    app.set_volume(volume as f32);
                    app.set_volume_ratio((volume / 100.0) as f32);
                }
                app.set_volume_label(
                    if ui.muted {
                        "Son coupé".to_string()
                    } else {
                        format!("Volume : {} %", app.get_volume().round() as i64)
                    }
                    .into(),
                );
                ui.volume_label_until = Some(Instant::now() + Duration::from_millis(1200));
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

    // Clic gauche sur le film : play/pause différé de 220 ms pour
    // laisser le double-clic plein écran annuler l'action simple.
    {
        let click_timer = click_timer.clone();
        let toggle_pause = toggle_pause.clone();
        let ui = ui.clone();
        let weak = app.as_weak();
        app.on_video_clicked(move || {
            if let Some(app) = weak.upgrade() {
                ui.borrow_mut().wake(&app);
            }
            let toggle_pause = toggle_pause.clone();
            click_timer.start(TimerMode::SingleShot, Duration::from_millis(220), move || {
                toggle_pause();
            });
        });
    }
    {
        let click_timer = click_timer.clone();
        let toggle_fullscreen = toggle_fullscreen.clone();
        let ui = ui.clone();
        app.on_video_double_clicked(move || {
            click_timer.stop();
            // Premier clic ayant fermé le menu : pas de plein écran.
            let mut ui = ui.borrow_mut();
            if ui
                .menu_closed_by_click_at
                .is_some_and(|t| t.elapsed() < Duration::from_millis(600))
            {
                ui.menu_closed_by_click_at = None;
                return;
            }
            drop(ui);
            toggle_fullscreen();
        });
    }

    // Menus séparés : sous-titres, audio, vitesse ; clic droit et
    // Ctrl+virgule ouvrent le menu complet. Pistes relues à chaque
    // ouverture, donc toujours à jour.
    let request_menu = {
        let player = player.clone();
        let ui = ui.clone();
        let weak = app.as_weak();
        move |kind: &str| {
            if let Some(app) = weak.upgrade() {
                let mut ui = ui.borrow_mut();
                if app.get_menu_open() && app.get_menu_kind() == kind {
                    app.set_menu_open(false);
                } else {
                    refresh_tracks(&app, &player.borrow(), &mut ui);
                    app.set_menu_kind(kind.into());
                    app.set_menu_open(true);
                }
                ui.wake(&app);
            }
        }
    };
    {
        let request_menu = request_menu.clone();
        app.on_request_menu(move |kind| request_menu(kind.as_str()));
    }
    {
        let ui = ui.clone();
        let weak = app.as_weak();
        app.on_close_menu(move || {
            if let Some(app) = weak.upgrade() {
                app.set_menu_open(false);
                let mut ui = ui.borrow_mut();
                ui.menu_closed_by_click_at = Some(Instant::now());
                ui.wake(&app);
            }
        });
    }
    {
        let player = player.clone();
        let ui = ui.clone();
        let weak = app.as_weak();
        app.on_select_audio(move |index| {
            if let Some(app) = weak.upgrade() {
                select_track(
                    &app,
                    &player.borrow(),
                    &mut ui.borrow_mut(),
                    logic::TrackKind::Audio,
                    index,
                );
            }
        });
    }
    {
        let player = player.clone();
        let ui = ui.clone();
        let weak = app.as_weak();
        app.on_select_subtitle(move |index| {
            if let Some(app) = weak.upgrade() {
                select_track(
                    &app,
                    &player.borrow(),
                    &mut ui.borrow_mut(),
                    logic::TrackKind::Subtitle,
                    index,
                );
            }
        });
    }
    let apply_speed = {
        let player = player.clone();
        let ui = ui.clone();
        let weak = app.as_weak();
        move |index: i32| {
            if let (Some(app), Some(m)) = (weak.upgrade(), player.borrow().as_ref()) {
                let index = logic::speed_index_step(index, 0);
                m.set_speed(logic::speed_at(index));
                app.set_speed_selected(index);
                app.set_speed_short_label(
                    logic::speed_short_label(logic::speed_at(index)).into(),
                );
                app.set_menu_open(false);
                let mut ui = ui.borrow_mut();
                ui.pending_speed_reset = false;
                ui.wake(&app);
            }
        }
    };
    {
        let apply_speed = apply_speed.clone();
        app.on_select_speed(move |index| apply_speed(index));
    }


    // Sections et icônes sans fonction réelle pour l'instant :
    // statut honnête, aucune fausse action.
    {
        let ui = ui.clone();
        let weak = app.as_weak();
        app.on_soon(move || {
            if let Some(app) = weak.upgrade() {
                let mut ui = ui.borrow_mut();
                ui.wake(&app);
                app.set_notice(SOON_NOTICE.into());
                ui.notice_until = Some(Instant::now() + Duration::from_secs(3));
            }
        });
    }

    // Auto-masquage : activité souris et survol de la pilule.
    {
        let ui = ui.clone();
        let weak = app.as_weak();
        app.global::<PillBridge>().on_activity(move || {
            if let Some(app) = weak.upgrade() {
                ui.borrow_mut().wake(&app);
            }
        });
    }
    {
        let ui = ui.clone();
        let weak = app.as_weak();
        app.global::<PillBridge>().on_hover_changed(move |source, hovered| {
            if let Some(app) = weak.upgrade() {
                let mut ui = ui.borrow_mut();
                // Sources dédupliquées : un true répété ou un false
                // perdu ne fait plus dériver un compteur.
                if hovered {
                    if !ui.pill_hover_sources.iter().any(|s| s == source.as_str()) {
                        ui.pill_hover_sources.push(source.to_string());
                    }
                    ui.wake(&app);
                } else {
                    ui.pill_hover_sources.retain(|s| s != source.as_str());
                    // Sortie du survol = activité : le délai de
                    // masquage repart de là, pas de l'entrée.
                    ui.wake(&app);
                }
            }
        });
    }

    // Raccourcis : Espace, flèches ±5 s, haut/bas volume, M muet,
    // F plein écran, Ctrl+O ouvrir, Ctrl+virgule réglages,
    // Échap ferme le menu puis sort du plein écran.
    {
        let ui = ui.clone();
        let weak = app.as_weak();
        let toggle_pause = toggle_pause.clone();
        let toggle_mute = toggle_mute.clone();
        let toggle_fullscreen = toggle_fullscreen.clone();
        let seek_relative = seek_relative.clone();
        let open_dialog = open_dialog.clone();
        let apply_volume = apply_volume.clone();
        let request_menu = request_menu.clone();
        let apply_speed = apply_speed.clone();
        app.on_key_pressed(move |key| {
            let Some(app) = weak.upgrade() else { return };
            match logic::key_action(&key, app.get_playing()) {
                Some(logic::KeyAction::OpenFile) => open_dialog(),
                Some(logic::KeyAction::TogglePause) => toggle_pause(),
                Some(logic::KeyAction::SeekBack5) => seek_relative(-5.0),
                Some(logic::KeyAction::SeekForward5) => seek_relative(5.0),
                Some(logic::KeyAction::VolumeUp) => {
                    apply_volume(logic::volume_step(app.get_volume() as f64, 5.0), true)
                }
                Some(logic::KeyAction::VolumeDown) => {
                    apply_volume(logic::volume_step(app.get_volume() as f64, -5.0), false)
                }
                Some(logic::KeyAction::OpenSettings) => request_menu("full"),
                Some(logic::KeyAction::ToggleMute) => toggle_mute(),
                Some(logic::KeyAction::SpeedDown) => {
                    apply_speed(logic::speed_index_step(app.get_speed_selected(), -1))
                }
                Some(logic::KeyAction::SpeedUp) => {
                    apply_speed(logic::speed_index_step(app.get_speed_selected(), 1))
                }
                Some(logic::KeyAction::SpeedNormal) => {
                    apply_speed(logic::NORMAL_SPEED_INDEX)
                }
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
            // Garde immédiate : busy posé dès le clic, avant le thread.
            if let Some(app) = weak.upgrade() {
                if app.get_update_busy() {
                    return;
                }
                app.set_update_busy(true);
                app.set_update_status("Vérification…".into());
            }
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
                let checked = update::repo_root()
                    .ok_or_else(|| {
                        "Dépôt Pandia introuvable : mise à jour impossible depuis cet emplacement."
                            .to_string()
                    })
                    .and_then(|repo| {
                        update::update_decision(&repo, env!("PANDIA_GIT_HASH"))
                            .map(|d| (repo, d))
                    });
                match checked {
                    Ok((_, update::UpdateDecision::UpToDate)) => {
                        set(false, "Déjà à jour.".into())
                    }
                    Ok((repo, decision)) => {
                        set(
                            true,
                            if decision == update::UpdateDecision::RebuildOnly {
                                "Recompilation de la version téléchargée, Pandia va redémarrer…"
                                    .into()
                            } else {
                                "Mise à jour en cours, Pandia va redémarrer…".into()
                            },
                        );
                        match update::spawn_updater(&repo) {
                            Ok(()) => {
                                // Assistant vérifié lancé : fermer
                                // proprement, puis filet de sécurité.
                                // Le journal réel a montré quit seul
                                // insuffisant (pid encore vivant après
                                // 60 s) : si la boucle Slint reste
                                // bloquée, sortir du processus après
                                // un court délai pour libérer l'exe.
                                update::log_line(
                                    "INFO Assistant lancé : fermeture de Pandia demandée.",
                                );
                                let weak = weak.clone();
                                let invoked = slint::invoke_from_event_loop(move || {
                                    if let Some(app) = weak.upgrade() {
                                        let _ = app.hide();
                                    }
                                    let _ = slint::quit_event_loop();
                                });
                                if invoked.is_err() {
                                    update::log_line(
                                        "INFO Boucle interface injoignable : sortie directe.",
                                    );
                                    std::process::exit(0);
                                }
                                std::thread::spawn(|| {
                                    std::thread::sleep(Duration::from_millis(700));
                                    update::log_line(
                                        "INFO Filet fermeture : sortie du processus pour libérer l'exe.",
                                    );
                                    std::process::exit(0);
                                });
                            }
                            Err(e) => set(false, e),
                        }
                    }
                    Err(e) => set(false, e),
                }
            });
        });
    }

    // Position / durée + auto-masquage : interrogation légère.
    // Durée lue seulement tant qu'elle est inconnue (plus de relecture
    // chaque seconde), position seulement en lecture active, EOF et
    // reset vitesse partagés pause/lecture via mark_ended.
    let timer = Timer::default();
    {
        let player = player.clone();
        let ui = ui.clone();
        let weak = app.as_weak();
        timer.start(TimerMode::Repeated, Duration::from_millis(250), move || {
            let Some(app) = weak.upgrade() else { return };
            {
                let mut ui = ui.borrow_mut();
                if ui.notice_until.is_some_and(|t| Instant::now() >= t) {
                    ui.notice_until = None;
                    if app.get_notice() == SOON_NOTICE {
                        app.set_notice("".into());
                    }
                }
                if ui.volume_label_until.is_some_and(|t| Instant::now() >= t) {
                    ui.volume_label_until = None;
                    app.set_volume_label("".into());
                }
                // Anti-blocage survol : souris immobile sur la pilule
                // depuis 10 s, on oublie les sources de survol.
                if !ui.pill_hover_sources.is_empty()
                    && ui.last_activity.elapsed() >= Duration::from_secs(10)
                {
                    ui.pill_hover_sources.clear();
                }
            }
            if !app.get_playing() {
                return;
            }
            if ui.borrow().ended {
                // Fin de fichier : position et seek restent à la fin,
                // le tick ne les fait jamais repartir en arrière.
                if !app.get_bars_visible() {
                    app.set_bars_visible(true);
                }
                return;
            }
            if let Some(m) = player.borrow().as_ref() {
                if app.get_duration() == 0.0 {
                    if let Some(dur) = m.property_f64("duration") {
                        app.set_duration(logic::sanitize_seconds(dur) as f32);
                    }
                }
                if ui.borrow().pending_speed_reset {
                    m.set_speed(1.0);
                    if app.get_duration() > 0.0 {
                        ui.borrow_mut().pending_speed_reset = false;
                    }
                }
                if m.property_flag("eof-reached") {
                    mark_ended(&app, Some(m), &mut ui.borrow_mut());
                    return;
                }
                if !app.get_paused() {
                    if let Some(pos) = m.property_f64("time-pos") {
                        let pos = logic::sanitize_seconds(pos);
                        // Seek tout juste relâché : garder la cible
                        // affichée jusqu'à ce que mpv la rejoigne
                        // (1 s max), sinon poignée en retour arrière.
                        let hold = ui.borrow().seek_hold;
                        match hold {
                            Some((target, until))
                                if Instant::now() < until && (pos - target).abs() > 1.0 =>
                            {
                                app.set_position(target as f32);
                            }
                            _ => {
                                if hold.is_some() {
                                    ui.borrow_mut().seek_hold = None;
                                }
                                app.set_position(pos as f32);
                            }
                        }
                    }
                }
            }
            if app.get_paused() {
                if !app.get_bars_visible() {
                    app.set_bars_visible(true); // jamais masquée en pause
                }
                return;
            }
            let (dragging, idle_ms, hovered) = {
                let ui = ui.borrow();
                (
                    ui.dragging || app.get_volume_thumb_dragging(),
                    ui.last_activity.elapsed().as_millis() as u64,
                    !ui.pill_hover_sources.is_empty(),
                )
            };
            if !dragging && app.get_duration() > 0.0 {
                app.set_seek_ratio(
                    logic::progress_ratio(
                        app.get_position() as f64,
                        app.get_duration() as f64,
                    ) as f32,
                );
            }
            if logic::should_hide_pill(
                idle_ms,
                true,
                false,
                app.get_menu_open(),
                hovered,
                dragging,
            ) {
                app.set_bars_visible(false);
                // Les zones masquées ne signaleront pas toujours
                // leur false : repartir d'un survol propre.
                ui.borrow_mut().pill_hover_sources.clear();
            }
        });
    }

    app.run()?;
    Ok(())
}
