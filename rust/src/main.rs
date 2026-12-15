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

use pandia_prototype::{library, logic, mpv, update};

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::{
    ComponentHandle, GraphicsAPI, Model, ModelRc, RenderingState, SharedString, Timer, TimerMode,
    VecModel,
};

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

/// État d'interface qui ne vit pas dans Slint.
struct UiState {
    last_activity: Instant,
    dragging: bool,
    pill_hover_sources: Vec<String>,
    menu_closed_by_click_at: Option<Instant>,
    /// Vitesse à réaffirmer au tick tant que la durée du nouveau
    /// film est inconnue : 1.0 à l'ouverture, ou le choix de
    /// l'utilisateur s'il change avant que la durée arrive (le
    /// reset ne doit jamais écraser son choix).
    pending_speed: Option<f64>,
    seek_hold: Option<(f64, Instant)>,
    previous_volume: f64,
    muted: bool,
    ended: bool,
    volume_label_until: Option<Instant>,
    current_path: Option<String>,
    current_detail: Option<String>,
    pending_resume: Option<f64>,
    last_resume_save: Instant,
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
            pending_speed: None,
            seek_hold: None,
            previous_volume: 100.0,
            muted: false,
            ended: false,
            volume_label_until: None,
            current_path: None,
            current_detail: None,
            pending_resume: None,
            last_resume_save: Instant::now(),
            audio_ids: Vec::new(),
            subtitle_ids: vec![None],
        }
    }

    fn wake(&mut self, app: &AppWindow) {
        self.last_activity = Instant::now();
        if !app.get_bars_visible() {
            app.set_bars_visible(true);
        }
    }
}

/// Tick vitesse en attente : réaffirme la vitesse choisie tant que
/// la durée du film est inconnue, puis l'oublie dès qu'elle arrive.
///
/// La valeur est copiée AVANT tout `borrow_mut` : écrire
/// `if let Some(speed) = ui.borrow().pending_speed` garderait
/// l'emprunt temporaire vivant pendant tout le corps du `if let`
/// (extension des temporaires du scrutinee), et le `borrow_mut`
/// qui efface `pending_speed` paniquerait « RefCell already
/// borrowed » à la première durée connue — crash réel 0.3.1 à
/// l'ouverture d'un film.
fn pending_speed_tick(
    ui: &RefCell<UiState>,
    duration: f64,
    apply: impl FnOnce(f64),
) {
    let pending_speed = ui.borrow().pending_speed;
    if let Some(speed) = pending_speed {
        apply(speed);
        if duration > 0.0 {
            ui.borrow_mut().pending_speed = None;
        }
    }
}

fn labels_model(labels: Vec<String>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(
        labels.into_iter().map(SharedString::from).collect::<Vec<_>>(),
    ))
}

thread_local! {
    /// Affiches déjà décodées, par chemin normalisé. Sans ce cache,
    /// chaque refresh (favori basculé, section rouverte) relisait et
    /// redécodait toutes les images de la grille. `None` mémorise
    /// aussi un échec de chargement : pas de retry à chaque refresh,
    /// et l'affiche panda de repli s'affiche alors vraiment.
    /// Borné par élagage dans `library_model` aux affiches affichées.
    static POSTER_CACHE: RefCell<HashMap<String, Option<slint::Image>>> =
        RefCell::new(HashMap::new());
}

fn poster_image(path: &str) -> Option<slint::Image> {
    let key = library::path_key(path);
    POSTER_CACHE.with(|cache| {
        cache
            .borrow_mut()
            .entry(key)
            .or_insert_with(|| {
                slint::Image::load_from_path(std::path::Path::new(path)).ok()
            })
            .clone()
    })
}

/// Modèle Slint des lignes de bibliothèque.
fn library_model(entries: &[library::LibraryEntry]) -> ModelRc<LibraryItem> {
    // Élagage : le cache ne garde que les affiches de la grille
    // courante, il ne grossit pas au fil des sections visitées.
    let displayed: HashSet<String> = entries
        .iter()
        .filter_map(|entry| entry.poster_path.as_deref())
        .map(library::path_key)
        .collect();
    // Même grille vide : aucune affiche décodée ne doit survivre
    // à la section qui l'affichait.
    POSTER_CACHE.with(|cache| {
        cache.borrow_mut().retain(|key, _| displayed.contains(key));
    });
    ModelRc::new(VecModel::from(
        entries
            .iter()
            .map(|entry| {
                let poster = entry.poster_path.as_deref().and_then(poster_image);
                LibraryItem {
                    title: entry.title.clone().into(),
                    title_detail: entry.title_detail.clone().unwrap_or_default().into(),
                    detail: entry.detail.clone().into(),
                    resume_label: entry
                        .resume
                        .map(|pos| format!("Reprendre à {}", format_clock(pos)))
                        .unwrap_or_default()
                        .into(),
                    favorite: entry.favorite,
                    has_poster: poster.is_some(),
                    poster: poster.unwrap_or_default(),
                }
            })
            .collect::<Vec<_>>(),
    ))
}

fn format_clock(seconds: f64) -> String {
    let total = seconds.max(0.0) as u64;
    let (h, m, sec) = (total / 3600, (total / 60) % 60, total % 60);
    if h > 0 {
        format!("{h}:{m:02}:{sec:02}")
    } else {
        format!("{m}:{sec:02}")
    }
}

/// Sous-titre d'en-tête : « 2026 · 1 h 48 », année seule tant que
/// la durée n'est pas connue, durée seule sans année.
fn header_subtitle(detail: Option<&str>, duration: f64) -> String {
    let duration = logic::format_duration_label(duration);
    match (detail, duration.is_empty()) {
        (Some(detail), false) => format!("{detail} · {duration}"),
        (Some(detail), true) => detail.to_string(),
        (None, false) => duration,
        (None, true) => String::new(),
    }
}

fn library_status(count: usize) -> String {
    match count {
        0 => "Aucune vidéo ici pour le moment.".to_string(),
        1 => "1 vidéo".to_string(),
        n => format!("{n} vidéos"),
    }
}

fn save_store(store: &library::Store, path: &Option<std::path::PathBuf>) {
    if let Some(path) = path {
        let _ = store.save(path);
    }
}

/// Sauvegarde explicite de la reprise du film courant, écriture
/// atomique du store. Appelée toutes les 5 s, avant de remplacer
/// le film, à la fermeture, et avant de lancer l'assistant de
/// mise à jour : le filet de fermeture forcée (exit après 700 ms)
/// ne doit jamais tuer une sauvegarde en cours ni perdre la
/// position si la boucle Slint est bloquée.
fn save_resume_now(
    app: &AppWindow,
    state: &UiState,
    store: &mut library::Store,
    store_path: &Option<std::path::PathBuf>,
) {
    if app.get_playing() && !state.ended && app.get_duration() > 0.0 {
        if let Some(path) = &state.current_path {
            // En pause, le tick repasse ici toutes les 5 s avec la
            // même position : ne pas réécrire le fichier pour rien.
            if store.set_resume(
                path,
                app.get_position() as f64,
                app.get_duration() as f64,
            ) {
                save_store(store, store_path);
            }
        }
    }
}

/// Applique un état volume décidé par `logic` (slider, molette,
/// flèches, menu, bouton muet partagent ce seul chemin) : mpv,
/// interface, slider et libellé éphémère toujours d'accord.
fn apply_volume_state(
    app: &AppWindow,
    player: &mpv::Mpv,
    state: &mut UiState,
    volume: logic::VolumeState,
) {
    state.muted = volume.muted;
    state.previous_volume = volume.previous;
    player.set_muted(volume.muted);
    player.set_volume(volume.volume);
    app.set_muted(volume.muted);
    app.set_volume(volume.volume as f32);
    app.set_volume_ratio((volume.volume / 100.0) as f32);
    app.set_volume_label(logic::volume_label(volume).into());
    state.volume_label_until = Some(Instant::now() + Duration::from_millis(1200));
    state.wake(app);
}

fn volume_state(app: &AppWindow, state: &UiState) -> logic::VolumeState {
    logic::VolumeState {
        volume: app.get_volume() as f64,
        muted: state.muted,
        previous: state.previous_volume,
    }
}

/// Relit les pistes du film et remplit le menu (libellés par langue).
fn refresh_tracks(app: &AppWindow, player: &Option<mpv::Mpv>, state: &mut UiState) {
    let tracks = player.as_ref().map(|m| m.tracks()).unwrap_or_default();
    let mut audio_labels = Vec::new();
    let mut subtitle_labels = vec!["Désactivés".to_string()];
    state.audio_ids.clear();
    state.subtitle_ids = vec![None];
    let mut audio_selected = -1;
    // -1 tant qu'aucune piste sous-titres ne porte le drapeau :
    // le repli sid décidera (0 = Désactivés si sid absent).
    let mut subtitle_selected = -1;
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
    // Drapeau `selected` périmé (juste après un choix ou un
    // chargement) : repli sur l'id courant aid/sid de mpv.
    let audio_ids: Vec<Option<i64>> = state.audio_ids.iter().map(|id| Some(*id)).collect();
    let audio_selected = logic::selected_track_index(
        &audio_ids,
        audio_selected,
        player.as_ref().and_then(|m| m.selected_track_id(logic::TrackKind::Audio)),
    );
    let subtitle_selected = logic::selected_track_index(
        &state.subtitle_ids,
        subtitle_selected,
        player
            .as_ref()
            .and_then(|m| m.selected_track_id(logic::TrackKind::Subtitle)),
    )
    .max(0);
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
fn mark_ended(
    app: &AppWindow,
    player: Option<&mpv::Mpv>,
    state: &mut UiState,
    store: &mut library::Store,
    store_path: &Option<std::path::PathBuf>,
) {
    state.ended = true;
    state.pending_resume = None;
    // Film fini : plus de reprise à proposer.
    if let Some(path) = state.current_path.clone() {
        store.clear_resume(&path);
        save_store(store, store_path);
    }
    state.pending_speed = None;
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
    if let Some((pid, repo, target)) = update::parse_self_update(&args) {
        update::run_self_update(pid, &repo, target.as_deref());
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
    // Bibliothèque : favoris et reprises persistants, lignes
    // affichées et génération de scan (un scan lent ne doit pas
    // écraser une section choisie entre-temps).
    let store_path = library::store_path();
    let store: Rc<RefCell<library::Store>> = Rc::new(RefCell::new(
        store_path
            .as_deref()
            .map(library::Store::load)
            .unwrap_or_default(),
    ));
    // Arc<Mutex> : le résultat du scan revient par
    // invoke_from_event_loop, qui exige des captures Send.
    let library_entries: std::sync::Arc<std::sync::Mutex<Vec<library::LibraryEntry>>> =
        std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let scan_generation: std::sync::Arc<std::sync::Mutex<u64>> =
        std::sync::Arc::new(std::sync::Mutex::new(0));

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
                RenderingState::RenderingTeardown => {
                    // Une demande de redraw en vol à la fermeture ne
                    // sera jamais exécutée : ne pas laisser le drapeau
                    // bloqué à true.
                    REDRAW_PENDING.store(false, Ordering::Release);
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
        let store = store.clone();
        let store_path = store_path.clone();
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
                // Sauvegarder la reprise du film précédent avant de
                // le remplacer, puis préparer celle du nouveau.
                {
                    let mut ui = ui.borrow_mut();
                    if ui
                        .current_path
                        .as_deref()
                        .is_some_and(|previous| !library::same_path(previous, &path))
                    {
                        save_resume_now(&app, &ui, &mut store.borrow_mut(), &store_path);
                    }
                    ui.pending_resume = store.borrow().resume_position(&path);
                    ui.current_path = Some(path.clone());
                    ui.current_detail = logic::clean_title_parts(&path).detail;
                    ui.last_resume_save = Instant::now();
                }
                app.set_section("now".into());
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
                    ui.pending_speed = Some(1.0);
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
                let parts = logic::clean_title_parts(&path);
                app.set_file_title(parts.title.into());
                app.set_file_subtitle(
                    header_subtitle(parts.detail.as_deref(), 0.0).into(),
                );
                match library::poster_for_video(&path)
                    .and_then(|poster| poster_image(&poster))
                {
                    Some(poster) => {
                        app.set_current_poster(poster);
                        app.set_has_current_poster(true);
                    }
                    None => app.set_has_current_poster(false),
                }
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
    // `explicit` = slider glissé à une position choisie (fait foi,
    // 0 compris) ; molette, flèches et menu sont relatifs.
    let apply_volume = {
        let player = player.clone();
        let ui = ui.clone();
        let weak = app.as_weak();
        move |target: f64, explicit: bool| {
            if let (Some(app), Some(m)) = (weak.upgrade(), player.borrow().as_ref()) {
                let mut ui = ui.borrow_mut();
                let next = logic::volume_apply(volume_state(&app, &ui), target, explicit);
                apply_volume_state(&app, m, &mut ui, next);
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
                    false,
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
                    false,
                );
            }
        });
    }
    {
        let apply_volume = apply_volume.clone();
        app.on_volume_set(move |volume| apply_volume(volume as f64, true));
    }
    let toggle_mute = {
        let player = player.clone();
        let ui = ui.clone();
        let weak = app.as_weak();
        move || {
            if let (Some(app), Some(m)) = (weak.upgrade(), player.borrow().as_ref()) {
                let mut ui = ui.borrow_mut();
                let next = logic::volume_toggle_mute(volume_state(&app, &ui));
                apply_volume_state(&app, m, &mut ui, next);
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
            // Toujours consommé : un horodatage périmé ne doit pas
            // traîner et avaler un double-clic ultérieur.
            if ui
                .menu_closed_by_click_at
                .take()
                .is_some_and(|t| t.elapsed() < Duration::from_millis(600))
            {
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
                // Durée pas encore connue : le tick réaffirmera CE
                // choix, pas le reset 1.0 de l'ouverture.
                ui.pending_speed = if app.get_duration() > 0.0 {
                    None
                } else {
                    Some(logic::speed_at(index))
                };
                ui.wake(&app);
            }
        }
    };
    {
        let apply_speed = apply_speed.clone();
        app.on_select_speed(move |index| apply_speed(index));
    }


    // Bibliothèque : sections réelles. Le scan (métadonnées
    // seulement, dossiers Vidéos et Téléchargements) tourne hors du
    // thread d'interface ; « En cours » revient au lecteur.
    let select_section = {
        let player = player.clone();
        let ui = ui.clone();
        let store = store.clone();
        let library_entries = library_entries.clone();
        let scan_generation = scan_generation.clone();
        let weak = app.as_weak();
        move |name: String| {
            let Some(app) = weak.upgrade() else { return };
            app.set_section(name.clone().into());
            app.set_menu_open(false);
            ui.borrow_mut().wake(&app);
            if name == "now" {
                // Un scan en vol ne doit pas repeupler le panneau
                // derrière le lecteur.
                *scan_generation.lock().unwrap() += 1;
                return;
            }
            let Some(section) = library::Section::from_name(&name) else {
                return;
            };
            // Parcourir la liste met le film en pause, pas de son
            // qui continue derrière le panneau.
            if app.get_playing() && !app.get_paused() {
                if let Some(m) = player.borrow().as_ref() {
                    m.set_paused(true);
                }
                app.set_paused(true);
            }
            app.set_library_title(section.title().into());
            app.set_library_folder(
                if section == library::Section::Library {
                    store
                        .borrow()
                        .library_dir
                        .clone()
                        .unwrap_or_else(|| "Vidéos + Téléchargements".to_string())
                } else {
                    String::new()
                }
                .into(),
            );
            app.set_library_status("Analyse des dossiers…".into());
            app.set_library_items(library_model(&[]));
            *library_entries.lock().unwrap() = Vec::new();
            let generation = {
                let mut current = scan_generation.lock().unwrap();
                *current += 1;
                *current
            };
            let store_snapshot = store.borrow().clone();
            let weak = weak.clone();
            let library_entries = library_entries.clone();
            let scan_generation = scan_generation.clone();
            std::thread::spawn(move || {
                let entries = library::list_section(section, &store_snapshot);
                let _ = slint::invoke_from_event_loop(move || {
                    if *scan_generation.lock().unwrap() != generation {
                        return; // section changée entre-temps
                    }
                    if let Some(app) = weak.upgrade() {
                        app.set_library_status(library_status(entries.len()).into());
                        app.set_library_items(library_model(&entries));
                        *library_entries.lock().unwrap() = entries;
                    }
                });
            });
        }
    };
    {
        let select_section = select_section.clone();
        app.on_select_section(move |name| select_section(name.to_string()));
    }
    {
        let select_section = select_section.clone();
        let store = store.clone();
        let store_path = store_path.clone();
        let player = player.clone();
        let weak = app.as_weak();
        app.on_choose_library_folder(move || {
            // Pause pendant le dialogue, comme pour ouvrir un film.
            let resume = weak
                .upgrade()
                .map(|app| app.get_playing() && !app.get_paused())
                .unwrap_or(false);
            if resume {
                if let Some(m) = player.borrow().as_ref() {
                    m.set_paused(true);
                }
                if let Some(app) = weak.upgrade() {
                    app.set_paused(true);
                }
            }
            if let Some(folder) = rfd::FileDialog::new()
                .set_title("Choisir le dossier de films")
                .pick_folder()
            {
                store.borrow_mut().library_dir =
                    Some(folder.to_string_lossy().into_owned());
                save_store(&store.borrow(), &store_path);
                select_section("library".to_string());
            } else if resume {
                if let Some(m) = player.borrow().as_ref() {
                    m.set_paused(false);
                }
                if let Some(app) = weak.upgrade() {
                    app.set_paused(false);
                }
            }
        });
    }
    {
        let open_path = open_path.clone();
        let library_entries = library_entries.clone();
        let ui = ui.clone();
        let weak = app.as_weak();
        app.on_open_library_item(move |index| {
            let path = library_entries
                .lock()
                .unwrap()
                .get(index.max(0) as usize)
                .map(|entry| entry.path.clone());
            if let Some(path) = path {
                if std::path::Path::new(&path).exists() {
                    open_path(path);
                } else if let Some(app) = weak.upgrade() {
                    app.set_notice("Fichier introuvable, il a peut-être été déplacé.".into());
                    ui.borrow_mut().wake(&app);
                }
            }
        });
    }
    {
        let store = store.clone();
        let store_path = store_path.clone();
        let library_entries = library_entries.clone();
        let scan_generation = scan_generation.clone();
        let weak = app.as_weak();
        app.on_toggle_favorite(move |index| {
            let path = library_entries
                .lock()
                .unwrap()
                .get(index.max(0) as usize)
                .map(|entry| entry.path.clone());
            let Some(path) = path else { return };
            // Invalider tout scan en vol : son instantané du store
            // date d'avant cette bascule et l'écraserait à l'arrivée.
            *scan_generation.lock().unwrap() += 1;
            let favorite = store.borrow_mut().toggle_favorite(&path);
            save_store(&store.borrow(), &store_path);
            if let Some(app) = weak.upgrade() {
                let index = index.max(0) as usize;
                let model = app.get_library_items();
                let mut entries = library_entries.lock().unwrap();
                // Mise à jour d'une seule ligne quand le modèle
                // affiché correspond toujours aux entrées connues :
                // ni rescan, ni reconstruction de toute la grille.
                if entries.len() == model.row_count() && index < entries.len() {
                    entries[index].favorite = favorite;
                    if app.get_section().as_str() == "favorites" && !favorite {
                        entries.remove(index);
                        if model.remove_row(index).is_ok() {
                            app.set_library_status(library_status(entries.len()).into());
                            return;
                        }
                    } else if let Some(mut item) = model.row_data(index) {
                        item.favorite = favorite;
                        model.set_row_data(index, item);
                        return;
                    }
                }
                // Modèle désynchronisé (scan arrivé entre-temps) :
                // reconstruction complète, chemin sûr historique.
                if app.get_section().as_str() == "favorites" {
                    let refreshed = library::list_section(
                        library::Section::Favorites,
                        &store.borrow(),
                    );
                    app.set_library_status(library_status(refreshed.len()).into());
                    app.set_library_items(library_model(&refreshed));
                    *entries = refreshed;
                } else {
                    if let Some(entry) = entries.get_mut(index) {
                        entry.favorite = favorite;
                    }
                    app.set_library_items(library_model(&entries[..]));
                }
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
                    apply_volume(logic::volume_step(app.get_volume() as f64, 5.0), false)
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
        let ui = ui.clone();
        let store = store.clone();
        let store_path = store_path.clone();
        app.on_check_update(move || {
            // Garde immédiate : busy posé dès le clic, avant le thread.
            if let Some(app) = weak.upgrade() {
                if app.get_update_busy() {
                    return;
                }
                app.set_update_busy(true);
                app.set_update_status("Vérification…".into());
                // Reprise sauvegardée explicitement avant toute
                // mise à jour : la fermeture forcée qui suit le
                // lancement de l'assistant ne doit ni la perdre ni
                // tuer la sauvegarde de fin de app.run() (le tick
                // continue de sauvegarder toutes les 5 s pendant
                // la vérification).
                save_resume_now(&app, &ui.borrow(), &mut store.borrow_mut(), &store_path);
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
                            Ok(assistant_pid) => {
                                // Assistant vérifié lancé : fermer
                                // proprement, puis filet de sécurité.
                                // Le journal réel a montré quit seul
                                // insuffisant (pid encore vivant après
                                // 60 s) : si la boucle Slint reste
                                // bloquée, sortir du processus après
                                // un court délai pour libérer l'exe.
                                update::log_line(&format!(
                                    "INFO Assistant pid {assistant_pid} handshake reçu : fermeture de Pandia demandée (reprise déjà sauvegardée)."
                                ));
                                // Le filet ne doit tuer que si la
                                // boucle est vraiment bloquée : si
                                // quit a été exécuté, laisser app.run
                                // revenir et la sauvegarde finale se
                                // faire, avec un dernier délai long
                                // seulement si la sortie reste coincée.
                                let quit_done =
                                    std::sync::Arc::new(AtomicBool::new(false));
                                let quit_flag = quit_done.clone();
                                let weak = weak.clone();
                                let invoked = slint::invoke_from_event_loop(move || {
                                    if let Some(app) = weak.upgrade() {
                                        let _ = app.hide();
                                    }
                                    let _ = slint::quit_event_loop();
                                    quit_flag.store(true, Ordering::Release);
                                });
                                if invoked.is_err() {
                                    update::log_line(
                                        "INFO Boucle interface injoignable : sortie directe (reprise déjà sauvegardée).",
                                    );
                                    std::process::exit(0);
                                }
                                std::thread::spawn(move || {
                                    std::thread::sleep(Duration::from_millis(700));
                                    if quit_done.load(Ordering::Acquire) {
                                        // Fermeture propre en cours :
                                        // ne pas tuer la sauvegarde
                                        // finale, attendre la sortie
                                        // normale du processus.
                                        std::thread::sleep(Duration::from_millis(2300));
                                        update::log_line(
                                            "INFO Filet fermeture : sortie toujours coincée après quit, sortie du processus.",
                                        );
                                    } else {
                                        update::log_line(
                                            "INFO Filet fermeture : boucle bloquée, sortie du processus pour libérer l'exe.",
                                        );
                                    }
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
        let store = store.clone();
        let store_path = store_path.clone();
        let weak = app.as_weak();
        timer.start(TimerMode::Repeated, Duration::from_millis(250), move || {
            let Some(app) = weak.upgrade() else { return };
            {
                let mut ui = ui.borrow_mut();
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
                        let dur = logic::sanitize_seconds(dur);
                        app.set_duration(dur as f32);
                        if dur > 0.0 {
                            app.set_file_subtitle(
                                header_subtitle(
                                    ui.borrow().current_detail.as_deref(),
                                    dur,
                                )
                                .into(),
                            );
                        }
                    }
                }
                // Reprise : dès que la durée est connue, sauter à la
                // position sauvegardée (déjà filtrée : > 10 s, pas
                // quasi fini, voir library::useful_resume).
                let pending_resume = ui.borrow().pending_resume;
                if let Some(target) = pending_resume {
                    if app.get_duration() > 0.0 {
                        ui.borrow_mut().pending_resume = None;
                        if library::useful_resume(target, app.get_duration() as f64)
                            .is_some()
                        {
                            m.command_owned(&logic::seek_absolute_command(
                                target,
                                app.get_duration() as f64,
                            ));
                            app.set_position(target as f32);
                            app.set_seek_ratio(
                                logic::progress_ratio(target, app.get_duration() as f64)
                                    as f32,
                            );
                            ui.borrow_mut().seek_hold =
                                Some((target, Instant::now() + Duration::from_secs(1)));
                        }
                    }
                }
                pending_speed_tick(&ui, app.get_duration() as f64, |speed| {
                    m.set_speed(speed);
                });
                // EOF pendant un seek_hold (reprise ou poignée) :
                // le drapeau peut être périmé, le seek n'a pas encore
                // atterri. Marquer « terminé » ici effacerait la
                // reprise et afficherait une fausse fin. On attend
                // la fin du hold ; un vrai EOF le survivra.
                let seek_hold_target = {
                    let mut ui = ui.borrow_mut();
                    match ui.seek_hold {
                        Some((target, until)) if Instant::now() < until => Some(target),
                        Some(_) => {
                            ui.seek_hold = None;
                            None
                        }
                        None => None,
                    }
                };
                if logic::should_mark_ended(
                    m.property_flag("eof-reached"),
                    seek_hold_target,
                    app.get_duration() as f64,
                ) {
                    mark_ended(&app, Some(m), &mut ui.borrow_mut(), &mut store.borrow_mut(), &store_path);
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
            // Reprise sauvegardée toutes les 5 s pendant la lecture
            // (et à la fermeture, voir après app.run).
            {
                let mut ui = ui.borrow_mut();
                if ui.last_resume_save.elapsed() >= Duration::from_secs(5) {
                    ui.last_resume_save = Instant::now();
                    save_resume_now(&app, &ui, &mut store.borrow_mut(), &store_path);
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

    let run_result = app.run();
    // Même filet si la boucle s'est arrêtée avant le teardown ou
    // avec une demande de redraw encore en file.
    REDRAW_PENDING.store(false, Ordering::Release);
    run_result?;
    // Fermeture : dernière position sauvegardée pour la reprise.
    // (Mise à jour : déjà sauvegardée au clic, celle-ci ne fait
    // que la rafraîchir si la fermeture a été propre.)
    save_resume_now(&app, &ui.borrow(), &mut store.borrow_mut(), &store_path);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ui_with_pending_speed(speed: Option<f64>) -> RefCell<UiState> {
        let mut state = UiState::new();
        state.pending_speed = speed;
        RefCell::new(state)
    }

    /// Régression crash 0.3.1 : ouverture d'un film, durée qui
    /// arrive au tick, `pending_speed` effacé sans panique
    /// « RefCell already borrowed ».
    #[test]
    fn pending_speed_effacee_quand_duree_connue_sans_panique() {
        let ui = ui_with_pending_speed(Some(1.0));
        let mut applied = None;
        pending_speed_tick(&ui, 6509.0, |speed| applied = Some(speed));
        assert_eq!(applied, Some(1.0));
        assert_eq!(ui.borrow().pending_speed, None);
    }

    #[test]
    fn pending_speed_reaffirmee_tant_que_duree_inconnue() {
        let ui = ui_with_pending_speed(Some(1.5));
        let mut applied = None;
        pending_speed_tick(&ui, 0.0, |speed| applied = Some(speed));
        assert_eq!(applied, Some(1.5));
        assert_eq!(ui.borrow().pending_speed, Some(1.5));
    }

    #[test]
    fn pending_speed_absente_ne_fait_rien() {
        let ui = ui_with_pending_speed(None);
        let mut applied = None;
        pending_speed_tick(&ui, 6509.0, |speed| applied = Some(speed));
        assert_eq!(applied, None);
        assert_eq!(ui.borrow().pending_speed, None);
    }
}
