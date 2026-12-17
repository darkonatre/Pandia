//! Pandia — lecteur multimédia Windows, Rust + Slint + libmpv.
//!
//! Design épuré inspiré d'Apple/macOS, petit panda, pilule de verre
//! flottante par-dessus la vidéo (Render API OpenGL de libmpv),
//! bibliothèque à affiches automatiques sans compte ni clé.
//! Pandia reste juste un lecteur média, léger et fluide.
//!
//! Usage : `cargo run --release -- [chemin\vers\video.mkv]`

// Release = application graphique Windows, jamais de fenêtre
// console noire : sans cet attribut, l'exe est en subsystem
// console et Windows lui alloue une console visible quand il est
// lancé sans terminal parent (tâche planifiée de l'assistant de
// mise à jour, relance automatique, double-clic). L'assistant de
// mise à jour étant une copie de ce même exe, il hérite du
// correctif. Debug garde la console pour les diagnostics.
// Contrepartie assumée en release : println/panics invisibles,
// le journal %TEMP%\pandia-update.log fait foi.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use pandia_prototype::{library, logic, mpv, posters, process, update};

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use slint::{
    ComponentHandle, GraphicsAPI, Model, ModelRc, RenderingState, SharedString, Timer, TimerMode,
    VecModel,
};

slint::include_modules!();

/// Appelé par mpv quand une nouvelle image est prête : on demande à
/// Slint de redessiner (le rendu se fait en BeforeRendering).
static REDRAW_PENDING: AtomicBool = AtomicBool::new(false);

/// Fermeture décidée (croix, handshake de mise à jour) : le
/// callback mpv ne doit plus réveiller l'interface, et le
/// watchdog de sortie est armé. Évite les redraws en vol qui
/// ressuscitent une fenêtre en train de mourir.
static SHUTTING_DOWN: AtomicBool = AtomicBool::new(false);

extern "C" fn on_mpv_frame(userdata: *mut std::ffi::c_void) {
    if SHUTTING_DOWN.load(Ordering::Acquire) {
        return;
    }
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
    /// Message éphémère (format refusé) : effacé par le tick,
    /// jamais traînant sur l’accueil après coup.
    notice_until: Option<Instant>,
    current_path: Option<String>,
    current_detail: Option<String>,
    pending_resume: Option<f64>,
    last_resume_save: Instant,
    audio_ids: Vec<i64>,
    subtitle_ids: Vec<Option<i64>>, // index 0 = désactivés
    // Libellés affichés, gardés à côté des ids pour l'OSD de
    // confirmation sans relire mpv ni le modèle Slint.
    audio_labels: Vec<String>,
    subtitle_labels: Vec<String>,
    chapters: Vec<logic::Chapter>,
    sub_delay: f64,
    audio_delay: f64,
    /// Nombre de ticks passés à attendre les chapitres : mpv peut
    /// connaître la durée avant `chapter-list`, donc on réessaie
    /// quelques secondes au lieu de figer un film sans chapitres.
    metadata_attempts: u8,
    info_loaded: bool,
    next_episode: Option<String>,
    thumb_hover: Option<(f64, Instant)>,
    thumb_bucket: Option<u64>,
    /// Génération du film courant : les résultats lents (affiche,
    /// épisode suivant, sous-titres externes) d'un film précédent
    /// ne doivent jamais s'appliquer au film suivant.
    open_generation: u64,
    /// Sous-titre déposé en même temps qu'une vidéo : ajouté et
    /// choisi dès que la durée du nouveau film est connue.
    pending_dropped_subtitle: Option<String>,
    /// Géométrie avant mini-lecteur (taille, position, premier
    /// plan) en px logiques, restaurée à la sortie du mini.
    mini_restore: Option<(f32, f32, f32, f32, bool)>,
    /// Mode Musique 0.6.0 : le média courant est un fichier
    /// audio. Pilote panneau compact, métadonnées et les
    /// fonctions vidéo écartées (miniatures, capture, épisode).
    music_mode: bool,
    music_metadata_loaded: bool,
    /// Lecture en cours mise en pause par l'ouverture d'un
    /// panneau : relancée au retour lecteur (Échap ou Film),
    /// sauf reprise en main manuelle entre-temps (0.7.8).
    resume_on_panel_return: bool,
}

/// Commandes du thread miniatures. `Release` détruit vraiment le
/// second mpv (RAM rendue, fichier du film déverrouillé sous
/// Windows) quand l'option est coupée ou qu'un autre film s'ouvre.
enum ThumbCommand {
    Capture {
        path: String,
        bucket: u64,
        position: f64,
        generation: u64,
    },
    Release,
}

/// Résultats disque calculés hors thread d'interface à l'ouverture
/// d'un film : épisode suivant, affiche, sous-titres externes.
/// `None` extérieur = pas encore prêt ; le tick applique chaque
/// résultat une seule fois, seulement pour la bonne génération.
#[derive(Default)]
struct PendingOpen {
    generation: u64,
    next_episode: Option<Option<String>>,
    poster: Option<Option<String>>,
    subtitles: Option<Vec<std::path::PathBuf>>,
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
            notice_until: None,
            current_path: None,
            current_detail: None,
            pending_resume: None,
            last_resume_save: Instant::now(),
            audio_ids: Vec::new(),
            subtitle_ids: vec![None],
            audio_labels: Vec::new(),
            subtitle_labels: vec!["Désactivés".to_string()],
            chapters: Vec::new(),
            sub_delay: 0.0,
            audio_delay: 0.0,
            metadata_attempts: 0,
            info_loaded: false,
            next_episode: None,
            thumb_hover: None,
            thumb_bucket: None,
            open_generation: 0,
            pending_dropped_subtitle: None,
            mini_restore: None,
            music_mode: false,
            music_metadata_loaded: false,
            resume_on_panel_return: false,
        }
    }

    /// Garde temporaire après un seek : le tick ne doit pas
    /// réafficher l'ancienne position mpv le temps que le seek
    /// aboutisse (retour arrière bref de la poignée).
    fn hold_seek(&mut self, target: f64) {
        self.seek_hold = Some((target, Instant::now() + Duration::from_secs(1)));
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

/// Synchro de la coche vitesse dans le menu. Le retour visible
/// passe par l'OSD, pas par un bouton permanent dans la barre.
fn set_speed_ui(app: &AppWindow, index: i32) {
    app.set_speed_selected(index);
}

/// Libellés délais sous-titres/audio, toujours ensemble.
/// Valeurs copiées par l'appelant avant tout emprunt (leçon 0.3.1).
fn set_delay_labels(app: &AppWindow, sub_delay: f64, audio_delay: f64) {
    app.set_sub_delay_label(logic::delay_value_label(sub_delay).into());
    app.set_audio_delay_label(logic::delay_value_label(audio_delay).into());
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

/// Modèle Slint des lignes de bibliothèque. `current` marque
/// le média en cours (indicateur playlist, écran 5) ;
/// `with_posters` faux pour la playlist, dont les lignes fines
/// façon IINA n'affichent pas d'affiche : aucun décodage
/// d'image inutile à l'ouverture du panneau.
fn library_model(
    entries: &[library::LibraryEntry],
    current: Option<&str>,
    with_posters: bool,
) -> ModelRc<LibraryItem> {
    // Élagage : le cache ne garde que les affiches de la grille
    // courante, il ne grossit pas au fil des sections visitées.
    let displayed: HashSet<String> = if with_posters {
        entries
            .iter()
            .filter_map(|entry| entry.poster_path.as_deref())
            .map(library::path_key)
            .collect()
    } else {
        HashSet::new()
    };
    // Même grille vide : aucune affiche décodée ne doit survivre
    // à la section qui l'affichait.
    POSTER_CACHE.with(|cache| {
        cache.borrow_mut().retain(|key, _| displayed.contains(key));
    });
    ModelRc::new(VecModel::from(
        entries
            .iter()
            .map(|entry| {
                let poster = if with_posters {
                    entry.poster_path.as_deref().and_then(poster_image)
                } else {
                    None
                };
                LibraryItem {
                    title: entry.title.clone().into(),
                    title_detail: entry.title_detail.clone().unwrap_or_default().into(),
                    detail: entry.detail.clone().into(),
                    resume_label: entry
                        .resume
                        .map(|pos| format!("Reprendre à {}", logic::format_clock(pos)))
                        .unwrap_or_default()
                        .into(),
                    favorite: entry.favorite,
                    current: current
                        .is_some_and(|path| library::same_path(&entry.path, path)),
                    progress: entry.progress,
                    has_poster: poster.is_some(),
                    poster: poster.unwrap_or_default(),
                }
            })
            .collect::<Vec<_>>(),
    ))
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
    app.set_osd_visible(true);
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

/// OSD discret style Apple : un libellé éphémère au-dessus de la
/// pilule (volume, vitesse, délai, chapitre…), un seul chemin.
fn show_osd(app: &AppWindow, state: &mut UiState, label: String) {
    app.set_volume_label(label.into());
    app.set_osd_visible(true);
    state.volume_label_until = Some(Instant::now() + Duration::from_millis(1400));
    state.wake(app);
}

/// Libellé OSD du chapitre visé par un seek clavier : même
/// règle que le choix dans le menu, un seul format.
fn chapter_label_at(chapters: &[logic::Chapter], target: f64) -> Option<String> {
    chapters
        .iter()
        .enumerate()
        .find(|(_, chapter)| (chapter.start - target).abs() < 0.001)
        .map(|(index, chapter)| {
            logic::chapter_osd_label(&chapter.title, index as i32)
        })
}

/// Étiquettes et graduations des chapitres pour l'interface.
fn refresh_chapters(app: &AppWindow, state: &UiState) {
    let duration = app.get_duration() as f64;
    let labels: Vec<String> = state
        .chapters
        .iter()
        .enumerate()
        .map(|(i, chapter)| {
            let title = if chapter.title.trim().is_empty() {
                format!("Chapitre {}", i + 1)
            } else {
                chapter.title.clone()
            };
            format!("{}  ·  {}", logic::format_clock(chapter.start), title)
        })
        .collect();
    app.set_chapter_labels(labels_model(labels));
    let ticks: Vec<f32> = if duration > 0.0 {
        state
            .chapters
            .iter()
            .map(|c| (c.start / duration).clamp(0.0, 1.0) as f32)
            .collect()
    } else {
        Vec::new()
    };
    app.set_chapter_ticks(ModelRc::new(VecModel::from(ticks)));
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
    // Doublons de libellés départagés avant affichage et OSD :
    // même liste pour le menu et la confirmation, zéro écart.
    let audio_labels = logic::dedupe_labels(audio_labels);
    let subtitle_labels = logic::dedupe_labels(subtitle_labels);
    state.audio_labels.clone_from(&audio_labels);
    state.subtitle_labels.clone_from(&subtitle_labels);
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
        let label = match kind {
            logic::TrackKind::Audio => {
                app.set_audio_selected(index);
                state.audio_labels.get(index as usize)
            }
            logic::TrackKind::Subtitle => {
                app.set_subtitle_selected(index);
                state.subtitle_labels.get(index as usize)
            }
            logic::TrackKind::Other => None,
        };
        if let Some(label) = label {
            let label = logic::track_osd_label(kind, label);
            show_osd(app, state, label);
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

/// État partagé de l'écran de chargement (overlay parent dès le
/// clic, puis fenêtre de l'assistant) : le thread de travail y
/// pose cible et phase, le timer 16 ms de l'interface lisse
/// l'affichage via `update::ProgressTracker`. Aucune console,
/// aucun recul, gel en rollback (voir update.rs).
#[derive(Clone)]
struct LoadingState {
    target: f32,
    phase: String,
    frozen: bool,
    build_since: Option<Instant>,
    done: bool,
}

impl LoadingState {
    fn new(target: f32, phase: &str) -> Self {
        Self {
            target,
            phase: phase.to_string(),
            frozen: false,
            build_since: None,
            done: false,
        }
    }

    fn apply(&mut self, progress: update::UpdateProgress) {
        if progress.frozen {
            self.frozen = true;
        } else if !self.frozen {
            self.target = self.target.max(progress.target);
            if progress.building && self.build_since.is_none() {
                self.build_since = Some(Instant::now());
            }
        }
        self.phase = progress.phase;
    }

    /// Cible effective : pendant la compilation, l'asymptote du
    /// temps écoulé prend le relais, sans jamais redescendre ni
    /// dépasser le plafond, et le gel l'arrête net.
    fn effective_target(&self) -> f32 {
        match self.build_since {
            Some(since) if !self.frozen => self
                .target
                .max(update::build_progress(since.elapsed().as_secs_f64())),
            _ => self.target,
        }
    }
}

fn loading_callback(state: Arc<Mutex<LoadingState>>) -> update::ProgressCallback {
    Arc::new(move |progress| {
        if let Ok(mut state) = state.lock() {
            state.apply(progress);
        }
    })
}

/// Mode assistant de mise à jour avec écran de chargement : la
/// fenêtre Slint est créée et montrée AVANT le handshake (le
/// parent, overlay affiché, ne se ferme que sur le handshake),
/// le protocole tourne dans un thread de travail, la boucle
/// Slint principale lisse la barre toutes les 16 ms. Fermeture
/// de la fenêtre interdite pendant le travail. Si Slint échoue
/// (création, affichage, boucle), la mise à jour continue sans
/// fenêtre : l'écran est un confort, jamais un garde-fou.
fn run_update_assistant(
    pid: u32,
    repo: &std::path::Path,
    target: Option<&std::path::Path>,
    parent_identity: Option<&process::ProcessIdentity>,
) {
    let state = Arc::new(Mutex::new(LoadingState::new(
        update::PROGRESS_ASSISTANT,
        "Fermeture de Pandia…",
    )));
    let callback = loading_callback(state.clone());
    let window = match UpdateWindow::new() {
        Ok(window) => window,
        Err(e) => {
            update::log_line(&format!(
                "INFO Écran de chargement impossible à créer ({e}) : mise à jour sans fenêtre."
            ));
            update::run_self_update_with_progress(pid, repo, target, parent_identity, &callback);
            return;
        }
    };
    window.set_progress(update::PROGRESS_ASSISTANT / 100.0);
    window.set_percent(update::PROGRESS_ASSISTANT as i32);
    window.set_phase("Fermeture de Pandia…".into());
    {
        let state = state.clone();
        let logged = AtomicBool::new(false);
        window.window().on_close_requested(move || {
            let done = state.lock().map(|s| s.done).unwrap_or(true);
            if done {
                slint::CloseRequestResponse::HideWindow
            } else {
                if !logged.swap(true, Ordering::AcqRel) {
                    update::log_line(
                        "INFO Fermeture de l'écran de chargement refusée : mise à jour en cours.",
                    );
                }
                slint::CloseRequestResponse::KeepWindowShown
            }
        });
    }
    if let Err(e) = window.show() {
        update::log_line(&format!(
            "INFO Écran de chargement impossible à afficher ({e}) : mise à jour sans fenêtre."
        ));
        update::run_self_update_with_progress(pid, repo, target, parent_identity, &callback);
        return;
    }
    update::log_line("INFO Écran de chargement de la mise à jour affiché, avant handshake.");
    // Le protocole ne démarre qu'au premier tick du timer, donc
    // après le premier rendu de la fenêtre : le handshake (qui
    // fait fermer le lecteur et son overlay) ne peut pas partir
    // avant que l'écran de chargement soit réellement dessiné,
    // pas de trou visuel entre les deux écrans.
    let worker: Rc<RefCell<Option<std::thread::JoinHandle<()>>>> =
        Rc::new(RefCell::new(None));
    let spawn_slot: Rc<RefCell<Option<Box<dyn FnOnce() -> std::thread::JoinHandle<()>>>>> = {
        let state = state.clone();
        let repo = repo.to_path_buf();
        let target = target.map(std::path::Path::to_path_buf);
        let parent_identity = parent_identity.cloned();
        let callback = callback.clone();
        Rc::new(RefCell::new(Some(Box::new(move || {
            std::thread::spawn(move || {
                update::run_self_update_with_progress(
                    pid,
                    &repo,
                    target.as_deref(),
                    parent_identity.as_ref(),
                    &callback,
                );
                if let Ok(mut state) = state.lock() {
                    state.done = true;
                }
            })
        }))))
    };
    let timer = Timer::default();
    {
        let weak = window.as_weak();
        let state = state.clone();
        let tracker = Rc::new(RefCell::new(update::ProgressTracker::new(
            update::PROGRESS_ASSISTANT,
        )));
        let last_tick = Rc::new(RefCell::new(Instant::now()));
        let done_since: Rc<RefCell<Option<Instant>>> = Rc::new(RefCell::new(None));
        let full_since: Rc<RefCell<Option<Instant>>> = Rc::new(RefCell::new(None));
        let last_phase = Rc::new(RefCell::new("Fermeture de Pandia…".to_string()));
        let last_state = Rc::new(RefCell::new("working"));
        let quit_sent = Rc::new(RefCell::new(false));
        let worker = worker.clone();
        timer.start(TimerMode::Repeated, Duration::from_millis(16), move || {
            let Some(window) = weak.upgrade() else { return };
            if let Some(spawn) = spawn_slot.borrow_mut().take() {
                *worker.borrow_mut() = Some(spawn());
            }
            let now = Instant::now();
            let dt = now.duration_since(*last_tick.borrow()).as_secs_f32();
            *last_tick.borrow_mut() = now;
            let snapshot = match state.lock() {
                Ok(state) => state.clone(),
                Err(_) => return,
            };
            let mut tracker = tracker.borrow_mut();
            if snapshot.frozen {
                tracker.freeze();
            } else {
                tracker.set_target(snapshot.effective_target());
            }
            tracker.advance(dt);
            window.set_progress(tracker.displayed() / 100.0);
            window.set_percent(tracker.percent());
            if *last_phase.borrow() != snapshot.phase {
                *last_phase.borrow_mut() = snapshot.phase.clone();
                window.set_phase(snapshot.phase.clone().into());
            }
            // État système de la carte : erreur gelée, succès
            // seulement à 100 % prouvé, sinon travail en cours.
            // Posé seulement quand il change (timer 16 ms).
            let card_state = if snapshot.frozen || (snapshot.done && tracker.displayed() < update::PROGRESS_DONE) {
                "error"
            } else if snapshot.done {
                "done"
            } else {
                "working"
            };
            if *last_state.borrow() != card_state {
                *last_state.borrow_mut() = card_state;
                window.set_state(card_state.into());
            }
            if !snapshot.done {
                return;
            }
            // Travail fini : laisser lire le résultat. Succès :
            // 100 % affiché puis 600 ms. Échec/annulation :
            // pourcentage gelé et texte de restauration 1,5 s.
            if tracker.displayed() >= update::PROGRESS_DONE {
                let since = *full_since.borrow_mut().get_or_insert(now);
                if now.duration_since(since) >= Duration::from_millis(600)
                    && !*quit_sent.borrow()
                {
                    *quit_sent.borrow_mut() = true;
                    let _ = window.hide();
                    let _ = slint::quit_event_loop();
                }
            } else if tracker.target() < update::PROGRESS_DONE || snapshot.frozen {
                let since = *done_since.borrow_mut().get_or_insert(now);
                if now.duration_since(since) >= Duration::from_millis(1500)
                    && !*quit_sent.borrow()
                {
                    *quit_sent.borrow_mut() = true;
                    let _ = window.hide();
                    let _ = slint::quit_event_loop();
                }
            }
        });
    }
    if let Err(e) = slint::run_event_loop() {
        update::log_line(&format!(
            "INFO Boucle de l'écran de chargement interrompue ({e}) : la mise à jour continue sans fenêtre."
        ));
    }
    timer.stop();
    let worker = worker.borrow_mut().take();
    match worker {
        Some(worker) => {
            let _ = worker.join();
        }
        None => {
            // Boucle jamais démarrée (premier tick jamais venu) :
            // le protocole n'a pas commencé, on le lance sans
            // fenêtre plutôt que de perdre la mise à jour.
            update::log_line(
                "INFO Écran de chargement jamais rendu : mise à jour sans fenêtre.",
            );
            update::run_self_update_with_progress(pid, repo, target, parent_identity, &callback);
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Mode assistant de mise à jour : copie temporaire de Pandia,
    // écran de chargement (panda, barre, pourcentage), elle tire,
    // compile et relance (voir update.rs et run_update_assistant).
    let args: Vec<String> = std::env::args().collect();
    if let Some((pid, repo, target)) = update::parse_self_update(&args) {
        // Assistant : jamais d'instance unique, il doit pouvoir
        // tourner pendant que le lecteur se ferme. L'identité du
        // parent transmise (0.4.7) est relue ici ; absente
        // (parent ancien), l'assistant la relira sur le handle
        // ouvert avant le handshake.
        let parent_identity = process::identity_from_args(&args, pid);
        run_update_assistant(pid, &repo, target.as_deref(), parent_identity.as_ref());
        return Ok(());
    }

    // Instance unique du lecteur (0.4.7) : mutex Local de
    // session, tenu jusqu'à la fin de main. Un second lancement
    // transmet le film demandé au lecteur déjà ouvert et sort
    // proprement, sans fenêtre doublon ni store concurrent.
    let _single_instance_guard = match process::acquire_single_instance() {
        process::SingleInstance::Acquired(guard) => Some(guard),
        process::SingleInstance::AlreadyRunning => {
            if let Some(path) = logic::video_arg(&args) {
                process::write_open_request(&path);
                update::log_line(&format!(
                    "INFO Second lancement : film transmis au lecteur déjà ouvert ({path}), sortie propre."
                ));
            } else {
                update::log_line(
                    "INFO Second lancement sans film : lecteur déjà ouvert, sortie propre.",
                );
            }
            return Ok(());
        }
        process::SingleInstance::Unverifiable(reason) => {
            update::log_line(&format!(
                "INFO Instance unique invérifiable ({reason}) : démarrage quand même."
            ));
            None
        }
    };

    let app = AppWindow::new()?;
    app.set_speed_labels(labels_model(
        logic::SPEEDS.iter().map(|v| logic::speed_label(*v)).collect(),
    ));
    set_speed_ui(&app, logic::NORMAL_SPEED_INDEX);
    app.set_volume_ratio(1.0);
    app.set_app_version(
        format!("{} ({})", env!("CARGO_PKG_VERSION"), env!("PANDIA_GIT_HASH")).into(),
    );
    // Échec de mise à jour récent : le dire tout de suite, le
    // bouton sait reproposer la recompilation (voir update.rs).
    if let Some(notice) = update::last_failure_notice() {
        app.set_update_status(notice.into());
        app.set_update_state("error".into());
    } else if let Some(repo) = update::repo_root() {
        // Sans réseau : exe, code local et dernier origin/main
        // connu alignés => « À jour » dès l'ouverture.
        app.set_update_state(
            update::initial_update_state(&repo, env!("PANDIA_GIT_HASH")).into(),
        );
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
    app.set_thumbnails_enabled(store.borrow().thumbnails);
    app.set_poster_search_enabled(store.borrow().poster_search);
    app.set_playlist_loop(store.borrow().playlist_loop);
    app.set_playlist_shuffled(store.borrow().playlist_shuffled());
    {
        let s = store.borrow();
        app.set_subtitle_scale_label(logic::subtitle_scale_label(s.subtitle_scale).into());
        app.set_wheel_action(s.wheel_action.clone().into());
        app.set_double_click_action(s.double_click_action.clone().into());
        app.set_always_on_top_enabled(s.always_on_top);
        app.set_animations_enabled(s.animations);
        app.set_aspect_ratio(s.aspect_ratio.clone().into());
        app.set_secondary_subtitles(s.secondary_subtitles);
        app.set_image_brightness(s.image.brightness as i32);
        app.set_image_contrast(s.image.contrast as i32);
        app.set_image_saturation(s.image.saturation as i32);
        app.set_image_gamma(s.image.gamma as i32);
        app.set_image_sharpness(s.image.sharpness as i32);
        app.set_tone_mapping(s.image.tone_mapping.clone().into());
    }
    // Arc<Mutex> : le résultat du scan revient par
    // invoke_from_event_loop, qui exige des captures Send.
    let library_entries: std::sync::Arc<std::sync::Mutex<Vec<library::LibraryEntry>>> =
        std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let scan_generation: std::sync::Arc<std::sync::Mutex<u64>> =
        std::sync::Arc::new(std::sync::Mutex::new(0));
    // Entrées complètes de la section, avant filtre recherche :
    // taper dans la recherche ne rescane jamais le disque.
    let section_entries: std::sync::Arc<std::sync::Mutex<Vec<library::LibraryEntry>>> =
        std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));

    // libmpv est optionnel au démarrage : sans DLL, le lecteur s'affiche
    // quand même et le statut explique quoi faire (voir README).
    let player: Rc<RefCell<Option<mpv::Mpv>>> = Rc::new(RefCell::new(None));
    let mpv_ok = match mpv::Mpv::new() {
        Ok(m) => {
            *player.borrow_mut() = Some(m);
            true
        }
        Err(e) => {
            app.set_notice(e.into());
            false
        }
    };
    if let Some(m) = player.borrow().as_ref() {
        let s = store.borrow();
        m.set_sub_scale(s.subtitle_scale);
        m.set_aspect_ratio(&s.aspect_ratio);
        m.set_image(&s.image);
    }
    // Preuve prête demandée par l'assistant de mise à jour :
    // fenêtre créée + libmpv tentée, nonce de la tentative.
    if let Some((ready_file, nonce)) = update::parse_update_ready(&args) {
        update::write_ready_proof(&ready_file, &nonce, env!("CARGO_PKG_VERSION"), mpv_ok);
        update::log_line(&format!(
            "INFO Preuve prête écrite : version {}, libmpv {}.",
            env!("CARGO_PKG_VERSION"),
            if mpv_ok { "ok" } else { "ko" }
        ));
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
                    // Contexte GL encore courant : c'est ici, et
                    // seulement ici, que le contexte de rendu mpv
                    // se libère (callback coupé d'abord, 0.4.7).
                    // Une demande de redraw en vol à la fermeture
                    // ne sera jamais exécutée : ne pas laisser le
                    // drapeau bloqué à true.
                    if let Some(m) = player.borrow_mut().as_mut() {
                        m.teardown_render_gl();
                    }
                    REDRAW_PENDING.store(false, Ordering::Release);
                }
                _ => {}
            }
        })?;
    }

    // Clic vidéo différé, créé avant open_path/open_dialog/toggle_pause
    // pour que tous annulent un clic simple en attente (220 ms).
    let click_timer = Rc::new(Timer::default());

    // Miniatures au survol : second mpv invisible dans un thread,
    // créé paresseusement, cache disque borné (200 images), jamais
    // de seek sur l'instance principale. Désactivable (menu) : la
    // désactivation et l'ouverture d'un autre film détruisent le
    // second mpv, donc RAM rendue et fichier déverrouillé.
    // `thumb_generation` invalide toute miniature périmée : survol
    // parti, autre palier, autre film ou option coupée entre-temps.
    let thumb_generation = Arc::new(AtomicU64::new(0));
    let thumb_tx: std::sync::mpsc::Sender<ThumbCommand> = {
        let (tx, rx) = std::sync::mpsc::channel::<ThumbCommand>();
        let weak = app.as_weak();
        let thumb_generation = thumb_generation.clone();
        std::thread::spawn(move || {
            let mut thumb_player: Option<mpv::Mpv> = None;
            let mut loaded: Option<String> = None;
            // Élagage amorti : pas de read_dir à chaque miniature.
            let mut captures_since_prune = 25usize;
            while let Ok(first) = rx.recv() {
                // Ne garder que la dernière demande en file, en
                // respectant l'ordre capture/libération.
                let mut pending = None;
                for command in
                    std::iter::once(first).chain(std::iter::from_fn(|| rx.try_recv().ok()))
                {
                    match command {
                        ThumbCommand::Capture { path, bucket, position, generation } => {
                            pending = Some((path, bucket, position, generation));
                        }
                        ThumbCommand::Release => {
                            pending = None;
                            thumb_player = None;
                            loaded = None;
                        }
                    }
                }
                let Some((path, bucket, position, generation)) = pending else {
                    continue;
                };
                if generation != thumb_generation.load(Ordering::Acquire) {
                    continue;
                }
                let Some(cache) = library::poster_cache_dir().map(|dir| dir.join("thumbs"))
                else {
                    continue;
                };
                if std::fs::create_dir_all(&cache).is_err() {
                    continue;
                }
                captures_since_prune += 1;
                if captures_since_prune >= 25 {
                    captures_since_prune = 0;
                    // Cache borné : au-delà de 200 miniatures, les
                    // plus anciennes partent (date de modification).
                    if let Ok(read) = std::fs::read_dir(&cache) {
                        let mut files: Vec<_> = read
                            .flatten()
                            .filter(|f| {
                                f.path()
                                    .extension()
                                    .is_some_and(|ext| ext.eq_ignore_ascii_case("jpg"))
                            })
                            .collect();
                        if files.len() > 200 {
                            files.sort_by_key(|f| {
                                f.metadata()
                                    .and_then(|m| m.modified())
                                    .unwrap_or(std::time::SystemTime::UNIX_EPOCH)
                            });
                            for old in files.iter().take(files.len() - 200) {
                                let _ = std::fs::remove_file(old.path());
                            }
                        }
                    }
                }
                let mut hasher = std::collections::hash_map::DefaultHasher::new();
                use std::hash::{Hash, Hasher};
                library::path_key(&path).hash(&mut hasher);
                let stem = format!("{:016x}-{bucket}", hasher.finish());
                let file = cache.join(format!("{stem}.jpg"));
                if !file.is_file() {
                    if thumb_player.is_none() {
                        thumb_player = mpv::Mpv::new_thumbnail().ok();
                        loaded = None;
                    }
                    let Some(player) = thumb_player.as_ref() else {
                        continue;
                    };
                    if loaded.as_deref() != Some(path.as_str()) {
                        player.load(&path);
                        player.set_paused(true);
                        loaded = Some(path.clone());
                        std::thread::sleep(Duration::from_millis(250));
                    }
                    // Capture dans un temporaire validé (JPEG complet
                    // et taille stable), puis renommage : un jpg
                    // tronqué ne peut plus empoisonner le cache.
                    let temp = cache.join(format!("{stem}.tmp.jpg"));
                    if !player.screenshot_at(position, &temp.to_string_lossy()) {
                        let _ = std::fs::remove_file(&temp);
                        continue;
                    }
                    if std::fs::rename(&temp, &file).is_err() {
                        let _ = std::fs::remove_file(&temp);
                        if !file.is_file() {
                            continue;
                        }
                    }
                }
                if generation != thumb_generation.load(Ordering::Acquire) {
                    continue;
                }
                let weak = weak.clone();
                let thumb_generation = thumb_generation.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if generation != thumb_generation.load(Ordering::Acquire) {
                        return;
                    }
                    if let Some(app) = weak.upgrade() {
                        if !app.get_thumbnails_enabled() || !app.get_thumb_visible() {
                            return;
                        }
                        if let Ok(image) = slint::Image::load_from_path(&file) {
                            app.set_thumb_image(image);
                            app.set_has_thumb_image(true);
                        }
                    }
                });
            }
        });
        tx
    };

    // Résultats disque d'ouverture calculés en arrière-plan.
    let pending_open: Arc<Mutex<PendingOpen>> = Arc::new(Mutex::new(PendingOpen::default()));

    // Ouvrir un fichier (dialogue natif ou argument en ligne de commande).
    let open_path = {
        let player = player.clone();
        let ui = ui.clone();
        let store = store.clone();
        let store_path = store_path.clone();
        let weak = app.as_weak();
        let click_timer = click_timer.clone();
        let thumb_tx = thumb_tx.clone();
        let thumb_generation = thumb_generation.clone();
        let pending_open = pending_open.clone();
        move |path: String| {
            click_timer.stop();
            let Some(app) = weak.upgrade() else { return };
            let music = logic::is_supported_audio(std::path::Path::new(&path));
            if !logic::is_supported_media(std::path::Path::new(&path)) {
                app.set_notice("Format non pris en charge.".into());
                let mut ui = ui.borrow_mut();
                ui.notice_until = Some(Instant::now() + Duration::from_secs(4));
                ui.wake(&app);
                return;
            }
            if let Some(m) = player.borrow().as_ref() {
                // L'ancien film ne doit plus produire ni miniature
                // ni résultat disque applicable au nouveau.
                thumb_generation.fetch_add(1, Ordering::AcqRel);
                let _ = thumb_tx.send(ThumbCommand::Release);
                let generation;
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
                    {
                        let mut store = store.borrow_mut();
                        store.note_history(&path);
                        let (sub, audio) = store.delays_for(&path);
                        ui.sub_delay = sub;
                        ui.audio_delay = audio;
                        save_store(&store, &store_path);
                    }
                    ui.chapters.clear();
                    ui.metadata_attempts = 0;
                    ui.info_loaded = false;
                    ui.thumb_bucket = None;
                    ui.thumb_hover = None;
                    ui.next_episode = None;
                    ui.open_generation = ui.open_generation.wrapping_add(1);
                    generation = ui.open_generation;
                    ui.pending_dropped_subtitle = None;
                    ui.music_mode = music;
                    ui.music_metadata_loaded = false;
                    ui.current_path = Some(path.clone());
                    ui.current_detail = if music {
                        None
                    } else {
                        logic::clean_title_parts(&path).detail
                    };
                    ui.last_resume_save = Instant::now();
                }
                // Épisode suivant, affiche (parse MKV/MP4 possible)
                // et sous-titres externes : disque hors interface,
                // surtout sur HDD. Le tick appliquera les résultats
                // seulement s'ils concernent encore ce film.
                if let Ok(mut pending) = pending_open.lock() {
                    *pending = PendingOpen { generation, ..PendingOpen::default() };
                }
                {
                    let pending_open = pending_open.clone();
                    let path = path.clone();
                    let poster_search = store.borrow().poster_search;
                    std::thread::spawn(move || {
                        let video = std::path::Path::new(&path);
                        // Musique : pochette locale seulement
                        // (cover/folder/même nom, intégrée si le
                        // conteneur la porte), aucun réseau, aucun
                        // épisode suivant, aucun sous-titre externe.
                        // Vidéo : cascade affiches 0.4.1 inchangée.
                        let (next_episode, poster, subtitles) = if music {
                            (None, library::poster_for_video(&path), Vec::new())
                        } else {
                            (
                                library::next_episode_path(video)
                                    .map(|p| p.to_string_lossy().into_owned()),
                                posters::poster_cascade(&path, poster_search),
                                library::find_external_subtitles(video),
                            )
                        };
                        if let Ok(mut pending) = pending_open.lock() {
                            if pending.generation == generation {
                                pending.next_episode = Some(next_episode);
                                pending.poster = Some(poster);
                                pending.subtitles = Some(subtitles);
                            }
                        }
                    });
                }
                app.set_section("now".into());
                // Vitesse normale avant et après loadfile, puis
                // réaffirmée par le tick jusqu'à durée connue :
                // le chargement asynchrone ne doit pas la désynchroniser.
                m.set_speed(1.0);
                m.load(&path);
                m.set_speed(1.0);
                // Valeurs copiées avant les setters Slint : aucun
                // emprunt RefCell tenu pendant un appel UI (leçon 0.3.1).
                let (sub_delay, audio_delay, next_episode_visible) = {
                    let ui = ui.borrow();
                    (ui.sub_delay, ui.audio_delay, ui.next_episode.is_some())
                };
                m.set_sub_delay(sub_delay);
                m.set_audio_delay(audio_delay);
                if !music {
                    let s = store.borrow();
                    m.set_sub_scale(s.subtitle_scale);
                    m.set_aspect_ratio(&s.aspect_ratio);
                    if !s.secondary_subtitles { m.set_secondary_subtitle(None); }
                }
                set_delay_labels(&app, sub_delay, audio_delay);
                app.set_next_episode_visible(next_episode_visible);
                app.set_skip_intro_visible(false);
                app.set_thumb_visible(false);
                app.set_chapter_selected(-1);
                refresh_chapters(&app, &ui.borrow());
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
                set_speed_ui(&app, logic::NORMAL_SPEED_INDEX);
                app.set_music_mode(music);
                if music {
                    // Nom de fichier d'abord, métadonnées libmpv
                    // dès la durée connue (tick, une lecture).
                    let (title, subtitle) =
                        logic::music_labels(&path, None, None, None);
                    app.set_file_title(title.into());
                    app.set_file_subtitle(subtitle.into());
                } else {
                    let parts = logic::clean_title_parts(&path);
                    app.set_file_title(parts.title.into());
                    app.set_file_subtitle(
                        logic::header_subtitle(parts.detail.as_deref(), 0.0).into(),
                    );
                }
                // Affiche appliquée par le tick quand le thread
                // disque l'a trouvée (voir PendingOpen).
                app.set_has_current_poster(false);
                app.set_has_thumb_image(false);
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
                .add_filter("Musique", logic::AUDIO_EXTENSIONS)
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

    // Croix de la fenêtre (0.4.7) : reprise sauvegardée,
    // callback mpv coupé, watchdog de sortie armé, fenêtre
    // masquée. Si la sortie normale se coince (détachement DLL
    // libmpv/GPU, teardown), le watchdog termine le processus
    // lui-même après 4 s : plus de fenêtre cachée zombie.
    // Pendant l'écran de chargement de mise à jour, fermeture
    // refusée comme dans la fenêtre assistant : le protocole
    // fermera le lecteur lui-même sur le handshake.
    {
        let weak = app.as_weak();
        let ui = ui.clone();
        let store = store.clone();
        let store_path = store_path.clone();
        let player = player.clone();
        app.window().on_close_requested(move || {
            let Some(app) = weak.upgrade() else {
                return slint::CloseRequestResponse::HideWindow;
            };
            if app.get_update_overlay_visible() {
                update::log_line(
                    "INFO Fermeture refusée : mise à jour en cours, Pandia se fermera sur le handshake.",
                );
                return slint::CloseRequestResponse::KeepWindowShown;
            }
            SHUTTING_DOWN.store(true, Ordering::Release);
            save_resume_now(&app, &ui.borrow(), &mut store.borrow_mut(), &store_path);
            if let Some(m) = player.borrow().as_ref() {
                m.detach_callback();
            }
            process::arm_exit_watchdog(Duration::from_secs(4), || {
                update::log_line(
                    "INFO Watchdog fermeture : sortie toujours coincée 4 s après la croix, terminaison du processus par lui-même.",
                );
            });
            // Sortie de boucle demandée tout de suite : le
            // watchdog n'est que le filet si teardown ou sortie
            // normale se coincent, pas le chemin normal.
            let _ = slint::quit_event_loop();
            slint::CloseRequestResponse::HideWindow
        });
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
                ui.resume_on_panel_return = false;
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
                ui.hold_seek(target);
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
        let seek_relative = seek_relative.clone();
        let store = store.clone();
        let weak = app.as_weak();
        app.global::<PillBridge>().on_volume_wheel(move |delta_y_px| {
            if let Some(app) = weak.upgrade() {
                match logic::valid_wheel_action(&store.borrow().wheel_action) {
                    "seek" => seek_relative((delta_y_px as f64 / 20.0).clamp(-10.0, 10.0)),
                    "none" => {}
                    _ => apply_volume(
                        logic::volume_from_wheel(app.get_volume() as f64, delta_y_px as f64),
                        false,
                    ),
                }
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
        let toggle_pause = toggle_pause.clone();
        let store = store.clone();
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
            if logic::valid_double_click_action(&store.borrow().double_click_action) == "pause" {
                toggle_pause();
            } else {
                toggle_fullscreen();
            }
        });
    }

    // Menu unique à deux niveaux : engrenage, clic droit et
    // Ctrl+virgule ouvrent le même index. Pistes relues à chaque
    // ouverture, donc toujours à jour sans polling.
    let request_menu = {
        let player = player.clone();
        let ui = ui.clone();
        let weak = app.as_weak();
        move |kind: &str| {
            if let Some(app) = weak.upgrade() {
                let mut ui = ui.borrow_mut();
                if app.get_menu_open() && app.get_menu_kind() == kind {
                    app.set_menu_open(false);
                    ui.menu_closed_by_click_at = Some(Instant::now());
                } else {
                    app.set_shell_volume_open(false);
                    refresh_tracks(&app, &player.borrow(), &mut ui);
                    if let Some(m) = player.borrow().as_ref() {
                        if ui.chapters.is_empty() {
                            ui.chapters = m.chapters();
                        }
                        app.set_info_labels(labels_model(m.media_info()));
                    }
                    refresh_chapters(&app, &ui);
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
                set_speed_ui(&app, index);
                app.set_menu_open(false);
                let mut ui = ui.borrow_mut();
                // Durée pas encore connue : le tick réaffirmera CE
                // choix, pas le reset 1.0 de l'ouverture.
                ui.pending_speed = if app.get_duration() > 0.0 {
                    None
                } else {
                    Some(logic::speed_at(index))
                };
                show_osd(
                    &app,
                    &mut ui,
                    logic::speed_osd_label(logic::speed_at(index)),
                );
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
        let section_entries = section_entries.clone();
        let scan_generation = scan_generation.clone();
        let weak = app.as_weak();
        move |name: String| {
            let Some(app) = weak.upgrade() else { return };
            let was_section = app.get_section().to_string();
            app.set_section(name.clone().into());
            app.set_notice("".into());
            ui.borrow_mut().notice_until = None;
            app.set_search_query("".into());
            app.set_menu_open(false);
            ui.borrow_mut().wake(&app);
            // Frame complète forcée : en pause, mpv ne produit
            // plus d'image et le panneau nouvellement créé
            // pouvait rester décalé/fantôme jusqu'au prochain
            // mouvement de souris (vu en 0.7.3 sur Réglages).
            app.window().request_redraw();
            if name == "settings" {
                *scan_generation.lock().unwrap() += 1;
                if app.get_playing() && !app.get_paused() {
                    if let Some(m) = player.borrow().as_ref() { m.set_paused(true); }
                    app.set_paused(true);
                    if was_section == "now" {
                        ui.borrow_mut().resume_on_panel_return = true;
                    }
                }
                return;
            }
            if name == "now" {
                // Retour lecteur : relancer si le panneau avait
                // mis en pause une lecture en cours (0.7.8).
                let resume = {
                    let mut ui = ui.borrow_mut();
                    let resume = logic::should_resume_on_panel_return(
                        ui.resume_on_panel_return,
                        app.get_paused(),
                        ui.ended,
                    );
                    ui.resume_on_panel_return = false;
                    resume
                };
                if resume {
                    if let Some(m) = player.borrow().as_ref() { m.set_paused(false); }
                    app.set_paused(false);
                }
                // Un scan en vol ne doit pas repeupler le panneau
                // derrière le lecteur.
                *scan_generation.lock().unwrap() += 1;
                // Accueil façon IINA : la liste récente vient de
                // l'historique existant, même modèle et même
                // ouverture au clic que la section Historique.
                // Lecture bornée (historique plafonné), aucun
                // scan de dossiers, aucun polling.
                if !app.get_playing() {
                    let entries = library::list_section(
                        library::Section::History,
                        &store.borrow(),
                    );
                    app.set_library_items(library_model(&entries, None, true));
                    *section_entries.lock().unwrap() = entries.clone();
                    *library_entries.lock().unwrap() = entries;
                }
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
                if was_section == "now" {
                    ui.borrow_mut().resume_on_panel_return = true;
                }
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
            app.set_library_items(library_model(&[], None, false));
            *library_entries.lock().unwrap() = Vec::new();
            *section_entries.lock().unwrap() = Vec::new();
            let generation = {
                let mut current = scan_generation.lock().unwrap();
                *current += 1;
                *current
            };
            let store_snapshot = store.borrow().clone();
            let current_path = ui.borrow().current_path.clone();
            let with_posters = section != library::Section::Playlist;
            let weak = weak.clone();
            let library_entries = library_entries.clone();
            let section_entries = section_entries.clone();
            let scan_generation = scan_generation.clone();
            std::thread::spawn(move || {
                let entries = library::list_section(section, &store_snapshot);
                let _ = slint::invoke_from_event_loop(move || {
                    if *scan_generation.lock().unwrap() != generation {
                        return; // section changée entre-temps
                    }
                    if let Some(app) = weak.upgrade() {
                        app.set_library_status(logic::library_status(entries.len()).into());
                        app.set_library_items(library_model(
                            &entries,
                            current_path.as_deref(),
                            with_posters,
                        ));
                        *section_entries.lock().unwrap() = entries.clone();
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
    // Premier écran : accueil façon IINA peuplé de l'historique
    // dès l'ouverture, sauf si un média en argument joue déjà.
    if !app.get_playing() {
        select_section("now".to_string());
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
                            app.set_library_status(logic::library_status(entries.len()).into());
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
                    app.set_library_status(logic::library_status(refreshed.len()).into());
                    app.set_library_items(library_model(&refreshed, None, true));
                    *entries = refreshed;
                } else {
                    if let Some(entry) = entries.get_mut(index) {
                        entry.favorite = favorite;
                    }
                    app.set_library_items(library_model(&entries[..], None, true));
                }
            }
        });
    }

    // Recherche playlist/historique : filtre en mémoire sur les
    // entrées déjà listées, aucun rescan, accents ignorés.
    {
        let library_entries = library_entries.clone();
        let section_entries = section_entries.clone();
        let ui = ui.clone();
        let weak = app.as_weak();
        app.on_search_changed(move |query| {
            let Some(app) = weak.upgrade() else { return };
            let filtered: Vec<library::LibraryEntry> = section_entries
                .lock()
                .unwrap()
                .iter()
                .filter(|entry| library::entry_matches(entry, query.as_str()))
                .cloned()
                .collect();
            app.set_library_status(logic::library_status(filtered.len()).into());
            let in_playlist = app.get_section().as_str() == "playlist";
            let current_path = ui.borrow().current_path.clone();
            app.set_library_items(library_model(
                &filtered,
                current_path.as_deref(),
                !in_playlist,
            ));
            *library_entries.lock().unwrap() = filtered;
        });
    }
    // Playlist éditable : ajout du film en cours, réordonner,
    // retirer, boucle, mélange/démélange. État persisté dans le
    // store, liste relue depuis le store après chaque édition.
    {
        let store = store.clone();
        let store_path = store_path.clone();
        let ui = ui.clone();
        let library_entries = library_entries.clone();
        let section_entries = section_entries.clone();
        let scan_generation = scan_generation.clone();
        let open_path = open_path.clone();
        let weak = app.as_weak();
        app.on_playlist_action(move |action, index| {
            let Some(app) = weak.upgrade() else { return };
            // Précédent/suivant de la coque musique/mini : même
            // playlist, même ouverture, aucun chemin dupliqué.
            if action == "previous" || action == "next" {
                let delta = if action == "previous" { -1 } else { 1 };
                let target = ui.borrow().current_path.as_deref().and_then(|current| {
                    store.borrow().adjacent_in_playlist(current, delta)
                }).filter(|path| std::path::Path::new(path).is_file());
                match target {
                    Some(path) => open_path(path),
                    None => show_osd(
                        &app,
                        &mut ui.borrow_mut(),
                        "Aucun autre média dans la playlist".to_string(),
                    ),
                }
                return;
            }
            *scan_generation.lock().unwrap() += 1;
            let path = library_entries
                .lock()
                .unwrap()
                .get(index.max(0) as usize)
                .map(|entry| entry.path.clone());
            let current = ui.borrow().current_path.clone();
            let notice = {
                let mut store = store.borrow_mut();
                match action.as_str() {
                    "add-current" => match current {
                        Some(path) if store.add_to_playlist(&path) => {
                            "Ajouté à la playlist".to_string()
                        }
                        Some(_) => "Déjà dans la playlist".to_string(),
                        None => "Ouvrez d'abord un film".to_string(),
                    },
                    "up" => {
                        if let Some(path) = &path {
                            store.move_in_playlist(path, -1);
                        }
                        String::new()
                    }
                    "down" => {
                        if let Some(path) = &path {
                            store.move_in_playlist(path, 1);
                        }
                        String::new()
                    }
                    "remove" => {
                        if let Some(path) = &path {
                            store.remove_from_playlist(path);
                        }
                        String::new()
                    }
                    "loop" => {
                        store.playlist_loop = !store.playlist_loop;
                        if store.playlist_loop {
                            "Boucle playlist activée".to_string()
                        } else {
                            "Boucle playlist désactivée".to_string()
                        }
                    }
                    "shuffle" => {
                        let seed = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_nanos() as u64)
                            .unwrap_or(1);
                        if store.toggle_playlist_shuffle(seed) {
                            "Playlist mélangée".to_string()
                        } else {
                            "Playlist démélangée".to_string()
                        }
                    }
                    _ => String::new(),
                }
            };
            save_store(&store.borrow(), &store_path);
            app.set_playlist_loop(store.borrow().playlist_loop);
            app.set_playlist_shuffled(store.borrow().playlist_shuffled());
            if app.get_section().as_str() == "playlist" {
                let entries = library::list_section(
                    library::Section::Playlist,
                    &store.borrow(),
                );
                let query = app.get_search_query().to_string();
                let filtered: Vec<library::LibraryEntry> = entries
                    .iter()
                    .filter(|entry| library::entry_matches(entry, &query))
                    .cloned()
                    .collect();
                app.set_library_status(logic::library_status(filtered.len()).into());
                let current_path = ui.borrow().current_path.clone();
                app.set_library_items(library_model(
                    &filtered,
                    current_path.as_deref(),
                    false,
                ));
                *section_entries.lock().unwrap() = entries;
                *library_entries.lock().unwrap() = filtered;
            }
            if !notice.is_empty() {
                show_osd(&app, &mut ui.borrow_mut(), notice);
            }
        });
    }

    // Survol de la progression : libellé immédiat, miniature
    // demandée par le tick après 250 ms de survol stable.
    {
        let ui = ui.clone();
        let weak = app.as_weak();
        let thumb_generation = thumb_generation.clone();
        app.on_seek_hover(move |ratio, on| {
            let Some(app) = weak.upgrade() else { return };
            let mut ui = ui.borrow_mut();
            if !on || app.get_duration() <= 0.0 {
                ui.thumb_hover = None;
                ui.thumb_bucket = None;
                thumb_generation.fetch_add(1, Ordering::AcqRel);
                app.set_thumb_visible(false);
                app.set_has_thumb_image(false);
                return;
            }
            let position = ratio as f64 * app.get_duration() as f64;
            if ui.thumb_bucket != Some(logic::thumbnail_bucket(position)) {
                // Nouveau palier : l'ancienne image ne doit pas
                // rester sous le nouveau libellé.
                thumb_generation.fetch_add(1, Ordering::AcqRel);
                app.set_has_thumb_image(false);
            }
            app.set_thumb_ratio(ratio);
            let chapter = logic::current_chapter(&ui.chapters, position)
                .and_then(|i| ui.chapters.get(i))
                .map(|c| c.title.clone())
                .filter(|title| !title.trim().is_empty());
            app.set_thumb_label(
                match chapter {
                    Some(title) => format!("{} · {}", logic::format_clock(position), title),
                    None => logic::format_clock(position),
                }
                .into(),
            );
            app.set_thumb_visible(true);
            // Nom du chapitre + temps toujours affichés au survol
            // (IINA 1.5) ; la miniature, elle, reste optionnelle.
            ui.thumb_hover = if app.get_thumbnails_enabled() && !ui.music_mode {
                Some((position, Instant::now()))
            } else {
                None
            };
        });
    }

    // Chapitres, délais, passer l'intro, épisode suivant, miniatures.
    {
        let player = player.clone();
        let ui = ui.clone();
        let weak = app.as_weak();
        app.on_select_chapter(move |index| {
            let Some(app) = weak.upgrade() else { return };
            let target = ui
                .borrow()
                .chapters
                .get(index.max(0) as usize)
                .map(|c| (c.start, c.title.clone()));
            if let (Some((start, title)), Some(m)) = (target, player.borrow().as_ref()) {
                m.command_owned(&logic::seek_absolute_command(
                    start,
                    app.get_duration() as f64,
                ));
                app.set_position(start as f32);
                app.set_menu_open(false);
                let mut ui = ui.borrow_mut();
                ui.ended = false;
                ui.hold_seek(start);
                show_osd(
                    &app,
                    &mut ui,
                    logic::chapter_osd_label(&title, index),
                );
            }
        });
    }
    let apply_delay = {
        let player = player.clone();
        let ui = ui.clone();
        let store = store.clone();
        let store_path = store_path.clone();
        let weak = app.as_weak();
        move |kind: &str, delta: f64| {
            let Some(app) = weak.upgrade() else { return };
            // Emprunt court : aucun set_* Slint pendant le borrow_mut
            // (un callback réentrant ne doit pas paniquer, leçon 0.3.1).
            let (label, sub, audio, path) = {
                let mut ui = ui.borrow_mut();
                let (label, sub, audio) = if kind == "sub" {
                    ui.sub_delay = logic::delay_step(ui.sub_delay, delta);
                    (logic::delay_label("Sous-titres", ui.sub_delay), ui.sub_delay, ui.audio_delay)
                } else {
                    ui.audio_delay = logic::delay_step(ui.audio_delay, delta);
                    (logic::delay_label("Audio", ui.audio_delay), ui.sub_delay, ui.audio_delay)
                };
                (label, sub, audio, ui.current_path.clone())
            };
            if let Some(m) = player.borrow().as_ref() {
                m.set_sub_delay(sub);
                m.set_audio_delay(audio);
            }
            set_delay_labels(&app, sub, audio);
            if let Some(path) = path {
                store.borrow_mut().set_delays(&path, sub, audio);
                save_store(&store.borrow(), &store_path);
            }
            show_osd(&app, &mut ui.borrow_mut(), label);
        }
    };
    {
        let apply_delay = apply_delay.clone();
        app.on_delay_step(move |kind, delta| apply_delay(kind.as_str(), delta as f64));
    }
    let skip_intro = {
        let player = player.clone();
        let ui = ui.clone();
        let weak = app.as_weak();
        move || {
            let Some(app) = weak.upgrade() else { return };
            let target = logic::skip_intro_target(
                &ui.borrow().chapters,
                app.get_position() as f64,
            );
            if let (Some(target), Some(m)) = (target, player.borrow().as_ref()) {
                m.command_owned(&logic::seek_absolute_command(
                    target,
                    app.get_duration() as f64,
                ));
                app.set_position(target as f32);
                app.set_skip_intro_visible(false);
                let mut ui = ui.borrow_mut();
                ui.hold_seek(target);
                show_osd(&app, &mut ui, "Intro passée".to_string());
            }
        }
    };
    {
        let skip_intro = skip_intro.clone();
        app.on_skip_intro(move || skip_intro());
    }
    let next_episode = {
        let open_path = open_path.clone();
        let ui = ui.clone();
        let weak = app.as_weak();
        move || {
            let next = ui.borrow().next_episode.clone();
            match next {
                Some(path) => open_path(path),
                None => {
                    if let Some(app) = weak.upgrade() {
                        show_osd(
                            &app,
                            &mut ui.borrow_mut(),
                            "Pas d'épisode suivant dans ce dossier".to_string(),
                        );
                    }
                }
            }
        }
    };
    {
        let next_episode = next_episode.clone();
        app.on_next_episode(move || next_episode());
    }
    {
        let store = store.clone();
        let store_path = store_path.clone();
        let ui = ui.clone();
        let weak = app.as_weak();
        let thumb_tx = thumb_tx.clone();
        let thumb_generation = thumb_generation.clone();
        app.on_toggle_thumbnails(move || {
            if let Some(app) = weak.upgrade() {
                let enabled = !app.get_thumbnails_enabled();
                app.set_thumbnails_enabled(enabled);
                app.set_thumb_visible(false);
                app.set_has_thumb_image(false);
                thumb_generation.fetch_add(1, Ordering::AcqRel);
                {
                    let mut ui = ui.borrow_mut();
                    ui.thumb_hover = None;
                    ui.thumb_bucket = None;
                }
                if !enabled {
                    // Détruire le second mpv : RAM rendue et fichier
                    // du film déverrouillé sous Windows.
                    let _ = thumb_tx.send(ThumbCommand::Release);
                }
                store.borrow_mut().thumbnails = enabled;
                save_store(&store.borrow(), &store_path);
            }
        });
    }

    {
        let store = store.clone();
        let store_path = store_path.clone();
        let weak = app.as_weak();
        app.on_toggle_poster_search(move || {
            if let Some(app) = weak.upgrade() {
                let enabled = !app.get_poster_search_enabled();
                app.set_poster_search_enabled(enabled);
                store.borrow_mut().poster_search = enabled;
                save_store(&store.borrow(), &store_path);
            }
        });
    }

    // Réglages 0.5.8 : un seul callback, état persisté dans le
    // store existant, effet immédiat mpv/fenêtre, aucun polling.
    {
        let store = store.clone();
        let store_path = store_path.clone();
        let player = player.clone();
        let ui = ui.clone();
        let weak = app.as_weak();
        app.on_setting_action(move |action| {
            let Some(app) = weak.upgrade() else { return };
            let action = action.as_str();
            if action == "screenshot" {
                app.set_menu_open(false);
                if !app.get_playing() || ui.borrow().music_mode {
                    show_osd(&app, &mut ui.borrow_mut(), "Ouvrez un film pour capturer une image".to_string());
                    return;
                }
                let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"));
                let Some(home) = home else { return };
                let dir = std::path::PathBuf::from(home).join("Pictures").join("Pandia");
                if std::fs::create_dir_all(&dir).is_err() {
                    show_osd(&app, &mut ui.borrow_mut(), "Capture impossible : dossier Images inaccessible".to_string());
                    return;
                }
                let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                let path = dir.join(format!("capture-{secs}-{}.jpg", app.get_position() as i64));
                if let Some(m) = player.borrow().as_ref() {
                    m.screenshot_current(&path.to_string_lossy());
                }
                show_osd(&app, &mut ui.borrow_mut(), "Capture enregistrée dans Images\\Pandia".to_string());
                return;
            }
            {
                let mut s = store.borrow_mut();
                match action {
                    "sub-scale-up" => s.subtitle_scale = logic::subtitle_scale_step(s.subtitle_scale, 0.1),
                    "sub-scale-down" => s.subtitle_scale = logic::subtitle_scale_step(s.subtitle_scale, -0.1),
                    "wheel-volume" => s.wheel_action = "volume".into(),
                    "wheel-seek" => s.wheel_action = "seek".into(),
                    "wheel-none" => s.wheel_action = "none".into(),
                    "double-fullscreen" => s.double_click_action = "fullscreen".into(),
                    "double-pause" => s.double_click_action = "pause".into(),
                    "always-on-top" => s.always_on_top = !s.always_on_top,
                    "animations" => s.animations = !s.animations,
                    "secondary" => s.secondary_subtitles = !s.secondary_subtitles,
                    "image-brightness-up" => s.image.brightness = logic::image_value_step(s.image.brightness, 5),
                    "image-brightness-down" => s.image.brightness = logic::image_value_step(s.image.brightness, -5),
                    "image-contrast-up" => s.image.contrast = logic::image_value_step(s.image.contrast, 5),
                    "image-contrast-down" => s.image.contrast = logic::image_value_step(s.image.contrast, -5),
                    "image-saturation-up" => s.image.saturation = logic::image_value_step(s.image.saturation, 5),
                    "image-saturation-down" => s.image.saturation = logic::image_value_step(s.image.saturation, -5),
                    "image-gamma-up" => s.image.gamma = logic::image_value_step(s.image.gamma, 5),
                    "image-gamma-down" => s.image.gamma = logic::image_value_step(s.image.gamma, -5),
                    "image-sharpness-up" => s.image.sharpness = logic::sharpness_step(s.image.sharpness, 1),
                    "image-sharpness-down" => s.image.sharpness = logic::sharpness_step(s.image.sharpness, -1),
                    "image-reset" => s.image = logic::ImageSettings::default(),
                    _ if action.starts_with("tone-") => {
                        s.image.tone_mapping = logic::valid_tone_mapping(&action[5..]).into()
                    }
                    _ if action.starts_with("aspect-") => {
                        s.aspect_ratio = logic::valid_aspect_ratio(&action[7..]).into()
                    }
                    _ => return,
                }
            }
            save_store(&store.borrow(), &store_path);
            let (scale, wheel, double, top, aspect, secondary, image, animations) = {
                let s = store.borrow();
                (s.subtitle_scale, s.wheel_action.clone(), s.double_click_action.clone(), s.always_on_top, s.aspect_ratio.clone(), s.secondary_subtitles, s.image.clone(), s.animations)
            };
            app.set_subtitle_scale_label(logic::subtitle_scale_label(scale).into());
            app.set_wheel_action(wheel.into());
            app.set_double_click_action(double.into());
            app.set_always_on_top_enabled(top);
            app.set_animations_enabled(animations);
            app.set_aspect_ratio(aspect.clone().into());
            app.set_secondary_subtitles(secondary);
            app.set_image_brightness(image.brightness as i32);
            app.set_image_contrast(image.contrast as i32);
            app.set_image_saturation(image.saturation as i32);
            app.set_image_gamma(image.gamma as i32);
            app.set_image_sharpness(image.sharpness as i32);
            app.set_tone_mapping(image.tone_mapping.clone().into());
            if let Some(m) = player.borrow().as_ref() {
                m.set_sub_scale(scale);
                m.set_aspect_ratio(&aspect);
                m.set_image(&image);
                if action == "secondary" {
                    if secondary {
                        refresh_tracks(&app, &player.borrow(), &mut ui.borrow_mut());
                        let primary = m.selected_track_id(logic::TrackKind::Subtitle);
                        let id = logic::secondary_subtitle_id(&ui.borrow().subtitle_ids, primary);
                        m.set_secondary_subtitle(id);
                        if id.is_none() {
                            show_osd(&app, &mut ui.borrow_mut(), "Aucune autre piste de sous-titres".to_string());
                        }
                    } else {
                        m.set_secondary_subtitle(None);
                    }
                }
            }
            ui.borrow_mut().wake(&app);
        });
    }

    // Mini-lecteur 0.5.9 façon IINA, réécrit pour Windows :
    // même fenêtre, même rendu libmpv (aucun second moteur,
    // aucune RAM en plus), fenêtre compacte toujours visible,
    // sidebar/en-tête masqués, géométrie restaurée à la sortie.
    let toggle_mini = {
        let ui = ui.clone();
        let player = player.clone();
        let weak = app.as_weak();
        move || {
            let Some(app) = weak.upgrade() else { return };
            if !app.get_playing() && !app.get_mini_mode() {
                show_osd(&app, &mut ui.borrow_mut(), "Ouvrez un film pour le mini-lecteur".to_string());
                return;
            }
            app.set_menu_open(false);
            let scale = app.window().scale_factor().max(0.5);
            if app.get_mini_mode() {
                app.set_mini_mode(false);
                if let Some((w, h, x, y, top)) = ui.borrow_mut().mini_restore.take() {
                    app.window().set_size(slint::LogicalSize::new(w, h));
                    app.window().set_position(slint::LogicalPosition::new(x, y));
                    app.set_always_on_top_enabled(top);
                }
                show_osd(&app, &mut ui.borrow_mut(), "Mini-lecteur fermé".to_string());
            } else {
                let size = app.window().size();
                let pos = app.window().position();
                ui.borrow_mut().mini_restore = Some((
                    size.width as f32 / scale,
                    size.height as f32 / scale,
                    pos.x as f32 / scale,
                    pos.y as f32 / scale,
                    app.get_always_on_top_enabled(),
                ));
                app.set_is_fullscreen(false);
                app.set_section("now".into());
                app.set_mini_mode(true);
                app.set_always_on_top_enabled(true);
                // Coque IINA 300 de large : pochette carrée ou
                // vidéo au ratio réel, plus zone basse 72.
                let height = if app.get_music_mode() {
                    if app.get_music_artwork_visible() { 372.0 } else { 72.0 }
                } else {
                    player.borrow().as_ref()
                        .and_then(|m| m.video_size())
                        .map(|(w, h)| (72.0 + 300.0 * h as f32 / w as f32).clamp(180.0, 500.0))
                        .unwrap_or(241.0)
                };
                app.window().set_size(slint::LogicalSize::new(300.0, height));
                show_osd(&app, &mut ui.borrow_mut(), "Mini-lecteur : toujours visible (P pour quitter)".to_string());
            }
            ui.borrow_mut().wake(&app);
        }
    };
    {
        let toggle_mini = toggle_mini.clone();
        app.on_toggle_mini(move || toggle_mini());
    }
    // Bascule pochette musique : composition 300x372 <-> 300x72,
    // fenêtre mini redimensionnée d'autant, état de session.
    {
        let weak = app.as_weak();
        app.on_toggle_music_artwork(move || {
            let Some(app) = weak.upgrade() else { return };
            let visible = !app.get_music_artwork_visible();
            app.set_music_artwork_visible(visible);
            if app.get_mini_mode() && app.get_music_mode() {
                app.window().set_size(slint::LogicalSize::new(
                    300.0,
                    if visible { 372.0 } else { 72.0 },
                ));
            }
            app.window().request_redraw();
        });
    }

    // Glisser-déposer depuis l'Explorateur (winit brut, Slint ne
    // traduit pas encore les fichiers externes). Un événement par
    // fichier sous Windows : collecte + débounce 120 ms.
    {
        use slint::winit_030::{winit, EventResult, WinitWindowAccessor};
        let dropped: Rc<RefCell<Vec<std::path::PathBuf>>> =
            Rc::new(RefCell::new(Vec::new()));
        let drop_timer = Rc::new(Timer::default());
        let open_path = open_path.clone();
        let player = player.clone();
        let ui = ui.clone();
        let store = store.clone();
        let store_path = store_path.clone();
        let select_section = select_section.clone();
        let weak = app.as_weak();
        app.window().on_winit_window_event(move |_window, event| {
            match event {
                winit::event::WindowEvent::HoveredFile(_) => {
                    if let Some(app) = weak.upgrade() {
                        app.set_drop_hover(true);
                    }
                }
                winit::event::WindowEvent::HoveredFileCancelled => {
                    if let Some(app) = weak.upgrade() {
                        app.set_drop_hover(false);
                    }
                }
                winit::event::WindowEvent::DroppedFile(path) => {
                    if let Some(app) = weak.upgrade() {
                        app.set_drop_hover(false);
                    }
                    dropped.borrow_mut().push(path.clone());
                    let dropped = dropped.clone();
                    let open_path = open_path.clone();
                    let player = player.clone();
                    let ui = ui.clone();
                    let store = store.clone();
                    let store_path = store_path.clone();
                    let select_section = select_section.clone();
                    let weak = weak.clone();
                    drop_timer.start(
                        TimerMode::SingleShot,
                        Duration::from_millis(120),
                        move || {
                            let mut paths: Vec<_> =
                                dropped.borrow_mut().drain(..).collect();
                            // Ordre stable si plusieurs vidéos déposées.
                            paths.sort_by_key(|p| {
                                p.file_name()
                                    .map(|n| n.to_string_lossy().to_lowercase())
                                    .unwrap_or_default()
                            });
                            let subtitle = paths
                                .iter()
                                .find(|p| logic::is_subtitle_file(p))
                                .cloned();
                            // Média d'abord : un dépôt vidéo + sous-titre
                            // est une paire, le sous-titre suivra dès
                            // que le nouveau film est chargé (tick).
                            // Musique déposée : mode Musique direct.
                            if let Some(media) =
                                paths.iter().find(|p| logic::is_supported_media(p))
                            {
                                let is_video = logic::is_supported_video(media);
                                open_path(media.to_string_lossy().into_owned());
                                if is_video {
                                    if let Some(subtitle) = subtitle {
                                        ui.borrow_mut().pending_dropped_subtitle =
                                            Some(subtitle.to_string_lossy().into_owned());
                                    }
                                }
                                return;
                            }
                            // Sous-titre seul : seulement si un film est
                            // chargé, sinon il n'a rien à accompagner.
                            if let Some(subtitle) = subtitle {
                                let has_film = ui.borrow().current_path.is_some()
                                    && weak
                                        .upgrade()
                                        .map(|app| app.get_playing())
                                        .unwrap_or(false);
                                if has_film {
                                    if let Some(m) = player.borrow().as_ref() {
                                        let title = subtitle
                                            .file_stem()
                                            .map(|s| s.to_string_lossy().into_owned())
                                            .unwrap_or_default();
                                        m.add_subtitle_select(
                                            &subtitle.to_string_lossy(),
                                            &title,
                                        );
                                        if let Some(app) = weak.upgrade() {
                                            show_osd(
                                                &app,
                                                &mut ui.borrow_mut(),
                                                "Sous-titre ajouté".to_string(),
                                            );
                                        }
                                    }
                                } else if let Some(app) = weak.upgrade() {
                                    app.set_notice(
                                        "Ouvrez d'abord un film, puis déposez le sous-titre."
                                            .into(),
                                    );
                                    ui.borrow_mut().wake(&app);
                                }
                                return;
                            }
                            // Dossier seul : il devient la Bibliothèque.
                            for path in &paths {
                                if path.is_dir() {
                                    store.borrow_mut().library_dir =
                                        Some(path.to_string_lossy().into_owned());
                                    save_store(&store.borrow(), &store_path);
                                    select_section("library".to_string());
                                    return;
                                }
                            }
                        },
                    );
                }
                _ => {}
            }
            EventResult::Propagate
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
        let apply_delay = apply_delay.clone();
        let skip_intro = skip_intro.clone();
        let next_episode = next_episode.clone();
        let toggle_mini = toggle_mini.clone();
        let player_keys = player.clone();
        let select_section = select_section.clone();
        app.on_key_pressed(move |key| {
            let Some(app) = weak.upgrade() else { return };
            // Écran de chargement mise à jour : clavier muet, le
            // lecteur est en train de se fermer ou de vérifier.
            if app.get_update_overlay_visible() {
                return;
            }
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
                Some(logic::KeyAction::OpenSettings) => select_section("settings".to_string()),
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
                Some(logic::KeyAction::SeekBack10) => seek_relative(-10.0),
                Some(logic::KeyAction::SeekForward10) => seek_relative(10.0),
                Some(logic::KeyAction::ToggleHelp) => request_menu("help"),
                Some(logic::KeyAction::MediaInfo) => request_menu("info"),
                Some(logic::KeyAction::NextEpisode) => next_episode(),
                Some(logic::KeyAction::SkipIntro) => skip_intro(),
                Some(logic::KeyAction::ToggleMiniPlayer) => toggle_mini(),
                Some(logic::KeyAction::SubtitleDelayDown) => apply_delay("sub", -0.1),
                Some(logic::KeyAction::SubtitleDelayUp) => apply_delay("sub", 0.1),
                Some(logic::KeyAction::AudioDelayDown) => apply_delay("audio", -0.1),
                Some(logic::KeyAction::AudioDelayUp) => apply_delay("audio", 0.1),
                Some(logic::KeyAction::ChapterNext)
                | Some(logic::KeyAction::ChapterPrevious)
                | Some(logic::KeyAction::FrameStep)
                | Some(logic::KeyAction::FrameBackStep)
                | Some(logic::KeyAction::SeekPercent(_)) => {
                    let action = logic::key_action(&key, app.get_playing());
                    if let Some(m) = player_keys.borrow().as_ref() {
                        let position = app.get_position() as f64;
                        let duration = app.get_duration() as f64;
                        let mut ui = ui.borrow_mut();
                        match action {
                            Some(logic::KeyAction::ChapterNext) => {
                                if let Some(target) =
                                    logic::next_chapter_target(&ui.chapters, position)
                                {
                                    m.command_owned(&logic::seek_absolute_command(target, duration));
                                    app.set_position(target as f32);
                                    ui.hold_seek(target);
                                    if let Some(label) =
                                        chapter_label_at(&ui.chapters, target)
                                    {
                                        show_osd(&app, &mut ui, label);
                                    }
                                }
                            }
                            Some(logic::KeyAction::ChapterPrevious) => {
                                let target =
                                    logic::previous_chapter_target(&ui.chapters, position);
                                m.command_owned(&logic::seek_absolute_command(target, duration));
                                app.set_position(target as f32);
                                ui.hold_seek(target);
                                if let Some(label) =
                                    chapter_label_at(&ui.chapters, target)
                                {
                                    show_osd(&app, &mut ui, label);
                                }
                            }
                            Some(logic::KeyAction::FrameStep) => {
                                m.command(&["frame-step"]);
                                app.set_paused(true);
                            }
                            Some(logic::KeyAction::FrameBackStep) => {
                                m.command(&["frame-back-step"]);
                                app.set_paused(true);
                            }
                            Some(logic::KeyAction::SeekPercent(percent)) => {
                                let target = duration * percent as f64 / 100.0;
                                m.command_owned(&logic::seek_absolute_command(target, duration));
                                app.set_position(target as f32);
                                ui.ended = false;
                                ui.hold_seek(target);
                            }
                            _ => {}
                        }
                        ui.wake(&app);
                    }
                }
                Some(logic::KeyAction::EscapeBack) => {
                    // Échap = Retour (0.7.8) : un niveau à la
                    // fois, lecture jamais interrompue ni app
                    // fermée. Hiérarchie unique dans logic.rs.
                    match logic::escape_action(
                        app.get_menu_open(),
                        app.get_menu_kind() != "full",
                        app.get_section() != "now",
                        app.get_shell_volume_open(),
                        app.get_is_fullscreen(),
                        app.get_mini_mode(),
                    ) {
                        logic::EscapeAction::MenuBack => request_menu("full"),
                        logic::EscapeAction::CloseMenu => app.set_menu_open(false),
                        logic::EscapeAction::ClosePanel => {
                            select_section("now".to_string())
                        }
                        logic::EscapeAction::CloseShellVolume => {
                            app.set_shell_volume_open(false)
                        }
                        logic::EscapeAction::ExitFullscreen => {
                            app.set_is_fullscreen(false)
                        }
                        logic::EscapeAction::ExitMini => toggle_mini(),
                        logic::EscapeAction::Nothing => {}
                    }
                    ui.borrow_mut().wake(&app);
                }
                None => {}
            }
        });
    }

    // Bouton « Mettre à jour » : overlay de chargement instantané
    // au clic (panda, barre, pourcentage), vérification en thread
    // de fond, statuts en français, fermeture propre quand
    // l'assistant temporaire prend le relais avec la même carte
    // dans sa fenêtre (il relance Pandia tout seul).
    let overlay_state = Arc::new(Mutex::new((
        LoadingState::new(0.0, ""),
        None::<Instant>,
        0u64,
    )));
    let overlay_timer = Rc::new(Timer::default());
    {
        let weak = app.as_weak();
        let overlay_state = overlay_state.clone();
        let timer = overlay_timer.clone();
        let tracker = Rc::new(RefCell::new(update::ProgressTracker::new(0.0)));
        let last_tick = Rc::new(RefCell::new(Instant::now()));
        let seen_generation = Rc::new(RefCell::new(0u64));
        let last_phase = Rc::new(RefCell::new(String::new()));
        overlay_timer.start(TimerMode::Repeated, Duration::from_millis(16), move || {
            let Some(app) = weak.upgrade() else { return };
            if !app.get_update_overlay_visible() {
                return;
            }
            let now = Instant::now();
            let (snapshot, hide_at, generation) = match overlay_state.lock() {
                Ok(state) => state.clone(),
                Err(_) => return,
            };
            if generation != *seen_generation.borrow() {
                *seen_generation.borrow_mut() = generation;
                *tracker.borrow_mut() = update::ProgressTracker::new(0.0);
                *last_tick.borrow_mut() = now;
            }
            let dt = now.duration_since(*last_tick.borrow()).as_secs_f32();
            *last_tick.borrow_mut() = now;
            let mut tracker = tracker.borrow_mut();
            if snapshot.frozen {
                tracker.freeze();
            } else {
                tracker.set_target(snapshot.effective_target());
            }
            tracker.advance(dt);
            app.set_update_progress(tracker.displayed() / 100.0);
            app.set_update_percent(tracker.percent());
            if *last_phase.borrow() != snapshot.phase {
                *last_phase.borrow_mut() = snapshot.phase.clone();
                app.set_update_phase(snapshot.phase.clone().into());
            }
            if hide_at.is_some_and(|at| now >= at) {
                app.set_update_overlay_visible(false);
                // busy relâché seulement ici, overlay retiré :
                // tant qu'il est visible, aucune relance possible.
                app.set_update_busy(false);
                timer.stop();
            }
        });
        overlay_timer.stop();
    }
    {
        let weak = app.as_weak();
        let ui = ui.clone();
        let store = store.clone();
        let store_path = store_path.clone();
        let overlay_state = overlay_state.clone();
        let overlay_timer = overlay_timer.clone();
        app.on_check_update(move || {
            // Garde immédiate : busy posé dès le clic, avant le thread.
            if let Some(app) = weak.upgrade() {
                if app.get_update_busy() {
                    return;
                }
                app.set_update_busy(true);
                app.set_update_state("checking".into());
                app.set_update_status("".into());
                // Overlay instantané, avant même le thread : la
                // carte de chargement remplace le lecteur dès le
                // clic, à 5 %, phase vérification.
                if let Ok(mut state) = overlay_state.lock() {
                    state.2 += 1;
                    state.0 = LoadingState::new(
                        update::PROGRESS_CLICK,
                        "Vérification de la mise à jour…",
                    );
                    state.1 = None;
                }
                app.set_update_progress(0.0);
                app.set_update_percent(0);
                app.set_update_phase("Vérification de la mise à jour…".into());
                app.set_update_overlay_visible(true);
                // restart() réactive le timer avec le callback
                // posé à sa création (start() le remplacerait).
                overlay_timer.restart();
                // Reprise sauvegardée explicitement avant toute
                // mise à jour : la fermeture forcée qui suit le
                // lancement de l'assistant ne doit ni la perdre ni
                // tuer la sauvegarde de fin de app.run() (le tick
                // continue de sauvegarder toutes les 5 s pendant
                // la vérification).
                save_resume_now(&app, &ui.borrow(), &mut store.borrow_mut(), &store_path);
            }
            let weak = weak.clone();
            let overlay_state = overlay_state.clone();
            std::thread::spawn(move || {
                // Progression overlay : cible/phase posées dans
                // l'état partagé, le timer 16 ms lisse l'affichage.
                let overlay = |progress: update::UpdateProgress, hide_after: Option<Duration>| {
                    if let Ok(mut state) = overlay_state.lock() {
                        state.0.apply(progress);
                        if let Some(delay) = hide_after {
                            state.1 = Some(Instant::now() + delay);
                        }
                    }
                };
                let set = |busy: bool, msg: String, state: &'static str| {
                    let weak = weak.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(app) = weak.upgrade() {
                            app.set_update_busy(busy);
                            app.set_update_status(msg.into());
                            app.set_update_state(state.into());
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
                        // Rien à faire : barre complétée en douceur,
                        // overlay retiré après lecture du verdict.
                        overlay(
                            update::UpdateProgress::new(update::PROGRESS_DONE, "Déjà à jour"),
                            Some(Duration::from_millis(1500)),
                        );
                        set(true, "".into(), "uptodate")
                    }
                    Ok((repo, decision)) => {
                        overlay(
                            update::UpdateProgress::new(
                                update::PROGRESS_DECISION,
                                if decision == update::UpdateDecision::RebuildOnly {
                                    "Version téléchargée à recompiler…"
                                } else {
                                    "Mise à jour trouvée…"
                                },
                            ),
                            None,
                        );
                        set(true, "".into(), "working");
                        overlay(
                            update::UpdateProgress::new(
                                update::PROGRESS_ASSISTANT,
                                "Préparation de la mise à jour…",
                            ),
                            None,
                        );
                        match update::spawn_updater(&repo) {
                            Ok(assistant_pid) => {
                                // La fenêtre de l'assistant est déjà
                                // affichée (avant handshake) avec la
                                // même carte à 15 % : continuité.
                                overlay(
                                    update::UpdateProgress::new(
                                        update::PROGRESS_ASSISTANT,
                                        "Fermeture de Pandia…",
                                    ),
                                    None,
                                );
                                // Assistant vérifié lancé, handle du
                                // parent tenu de son côté : fermer
                                // proprement, watchdog armé. Reprise
                                // déjà sauvegardée au clic ; callback
                                // mpv coupé ; si la boucle ou la
                                // sortie se coince, le watchdog
                                // termine le processus lui-même après
                                // 3 s, sans passer par la sortie
                                // normale coincée dans le détachement
                                // des DLL (0.4.7). L'assistant, grâce
                                // courte écoulée, terminera le handle
                                // tenu si même le watchdog échoue.
                                update::log_line(&format!(
                                    "INFO Assistant pid {assistant_pid} handshake reçu : fermeture de Pandia demandée (reprise déjà sauvegardée)."
                                ));
                                SHUTTING_DOWN.store(true, Ordering::Release);
                                // Callback mpv neutralisé par
                                // SHUTTING_DOWN dès maintenant, coupé
                                // pour de bon au teardown GL déclenché
                                // par hide() ci-dessous (thread
                                // interface, contexte GL courant).
                                let weak = weak.clone();
                                let invoked = slint::invoke_from_event_loop(move || {
                                    if let Some(app) = weak.upgrade() {
                                        let _ = app.hide();
                                    }
                                    let _ = slint::quit_event_loop();
                                });
                                process::arm_exit_watchdog(
                                    Duration::from_secs(3),
                                    || {
                                        update::log_line(
                                            "INFO Watchdog fermeture mise à jour : sortie toujours coincée 3 s après le handshake, terminaison du processus par lui-même.",
                                        );
                                    },
                                );
                                if invoked.is_err() {
                                    update::log_line(
                                        "INFO Boucle interface injoignable : terminaison directe du processus (reprise déjà sauvegardée).",
                                    );
                                    process::terminate_self();
                                }
                            }
                            Err(e) => {
                                overlay(
                                    update::UpdateProgress::frozen("Mise à jour impossible"),
                                    Some(Duration::from_millis(1800)),
                                );
                                set(true, e, "error")
                            }
                        }
                    }
                    Err(e) => {
                        overlay(
                            update::UpdateProgress::frozen("Mise à jour impossible"),
                            Some(Duration::from_millis(1800)),
                        );
                        set(true, e, "error")
                    }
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
        let thumb_tx = thumb_tx.clone();
        let thumb_generation = thumb_generation.clone();
        let pending_open = pending_open.clone();
        let open_path = open_path.clone();
        let weak = app.as_weak();
        timer.start(TimerMode::Repeated, Duration::from_millis(250), move || {
            let Some(app) = weak.upgrade() else { return };
            // Film transmis par un second lancement (instance
            // unique) : relevé ici, jamais pendant l'écran de
            // chargement de mise à jour.
            if !app.get_update_overlay_visible() {
                if let Some(path) = process::take_open_request() {
                    if std::path::Path::new(&path).is_file() {
                        update::log_line(&format!(
                            "INFO Film transmis par un second lancement : {path}"
                        ));
                        open_path(path);
                    }
                }
            }
            {
                let mut ui = ui.borrow_mut();
                if ui.volume_label_until.is_some_and(|t| Instant::now() >= t) {
                    if app.get_osd_visible() {
                        // IINA hideOSD : fondu de sortie 500 ms,
                        // libellé effacé seulement après.
                        app.set_osd_visible(false);
                        ui.volume_label_until = Some(
                            Instant::now()
                                + Duration::from_millis(
                                    if app.get_animations_enabled() { 500 } else { 0 },
                                ),
                        );
                    } else {
                        ui.volume_label_until = None;
                        app.set_volume_label("".into());
                    }
                }
                if ui.notice_until.is_some_and(|t| Instant::now() >= t) {
                    ui.notice_until = None;
                    app.set_notice("".into());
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
                        if dur > 0.0 && !ui.borrow().music_mode {
                            app.set_file_subtitle(
                                logic::header_subtitle(
                                    ui.borrow().current_detail.as_deref(),
                                    dur,
                                )
                                .into(),
                            );
                        }
                    }
                }
                // Résultats disque d'ouverture (thread) : appliqués
                // une seule fois, seulement pour le film courant.
                // Les sous-titres attendent la durée, signe que mpv
                // a bien chargé ce fichier-ci.
                {
                    let generation = ui.borrow().open_generation;
                    let (next, poster, subtitles) =
                        match pending_open.lock() {
                            Ok(mut pending) if pending.generation == generation => (
                                pending.next_episode.take(),
                                pending.poster.take(),
                                if app.get_duration() > 0.0 {
                                    pending.subtitles.take()
                                } else {
                                    None
                                },
                            ),
                            _ => (None, None, None),
                        };
                    if let Some(next) = next {
                        app.set_next_episode_visible(next.is_some());
                        ui.borrow_mut().next_episode = next;
                    }
                    if let Some(poster) = poster {
                        match poster.and_then(|poster| poster_image(&poster)) {
                            Some(poster) => {
                                app.set_current_poster(poster);
                                app.set_has_current_poster(true);
                            }
                            None => app.set_has_current_poster(false),
                        }
                    }
                    if let Some(subtitles) = subtitles {
                        for subtitle in subtitles {
                            let stem = subtitle
                                .file_stem()
                                .map(|s| s.to_string_lossy().into_owned())
                                .unwrap_or_default();
                            let title = logic::subtitle_language_label(&stem)
                                .map(|lang| format!("{lang} (externe)"))
                                .unwrap_or_else(|| format!("{stem} (externe)"));
                            m.add_subtitle(&subtitle.to_string_lossy(), &title);
                        }
                    }
                }
                // Métadonnées musique : lues dès la durée connue,
                // quelques essais bornés si libmpv les publie après,
                // puis plus jamais relues (aucun polling).
                if app.get_duration() > 0.0 {
                    let (music, loaded, attempts, path) = {
                        let ui = ui.borrow();
                        (
                            ui.music_mode,
                            ui.music_metadata_loaded,
                            ui.metadata_attempts,
                            ui.current_path.clone(),
                        )
                    };
                    if music && !loaded {
                        let (title, artist, album) = m.music_metadata();
                        let found = title.is_some() || artist.is_some() || album.is_some();
                        if found || attempts >= 4 {
                            if let Some(path) = path {
                                let (title, subtitle) = logic::music_labels(
                                    &path,
                                    title.as_deref(),
                                    artist.as_deref(),
                                    album.as_deref(),
                                );
                                app.set_file_title(title.into());
                                app.set_file_subtitle(subtitle.into());
                            }
                            ui.borrow_mut().music_metadata_loaded = true;
                        }
                    }
                }
                // Chapitres et infos : réessayés quelques secondes,
                // mpv peut connaître la durée avant `chapter-list`.
                // Un film sans chapitres arrête après 20 ticks (5 s).
                if app.get_duration() > 0.0 {
                    let (try_chapters, try_info) = {
                        let ui = ui.borrow();
                        (
                            ui.chapters.is_empty() && ui.metadata_attempts < 20,
                            !ui.info_loaded && ui.metadata_attempts < 20,
                        )
                    };
                    if try_chapters || try_info {
                        let chapters = if try_chapters { m.chapters() } else { Vec::new() };
                        let info = if try_info { m.media_info() } else { Vec::new() };
                        let found_chapters = !chapters.is_empty();
                        let found_info = !info.is_empty();
                        {
                            let mut ui = ui.borrow_mut();
                            ui.metadata_attempts = ui.metadata_attempts.saturating_add(1);
                            if found_chapters {
                                ui.chapters = chapters;
                            }
                            if found_info || ui.metadata_attempts >= 20 {
                                ui.info_loaded = true;
                            }
                        }
                        if found_chapters {
                            refresh_chapters(&app, &ui.borrow());
                        }
                        if found_info {
                            app.set_info_labels(labels_model(info));
                        }
                    }
                    if ui.borrow().metadata_attempts == 4
                        && !ui.borrow().music_mode
                        && store.borrow().secondary_subtitles
                    {
                        refresh_tracks(&app, &player.borrow(), &mut ui.borrow_mut());
                        let primary = m.selected_track_id(logic::TrackKind::Subtitle);
                        let id = logic::secondary_subtitle_id(&ui.borrow().subtitle_ids, primary);
                        m.set_secondary_subtitle(id);
                    }
                    // Sous-titre déposé avec la vidéo : maintenant
                    // que le film est chargé, ajouté et choisi.
                    let dropped = ui.borrow_mut().pending_dropped_subtitle.take();
                    if let Some(subtitle) = dropped {
                        let title = std::path::Path::new(&subtitle)
                            .file_stem()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        m.add_subtitle_select(&subtitle, &title);
                        show_osd(
                            &app,
                            &mut ui.borrow_mut(),
                            "Sous-titre ajouté".to_string(),
                        );
                    }
                }
                // Chapitre courant + bouton Passer l'intro.
                {
                    let position = app.get_position() as f64;
                    let ui_ref = ui.borrow();
                    let current = logic::current_chapter(&ui_ref.chapters, position);
                    app.set_chapter_selected(
                        current.map(|i| i as i32).unwrap_or(-1),
                    );
                    app.set_skip_intro_visible(
                        logic::skip_intro_target(&ui_ref.chapters, position).is_some(),
                    );
                }
                // Miniature : demande après 250 ms de survol stable,
                // un seul palier de 10 s à la fois.
                {
                    let mut ui = ui.borrow_mut();
                    if let Some((position, since)) = ui.thumb_hover {
                        let bucket = logic::thumbnail_bucket(position);
                        if since.elapsed() >= Duration::from_millis(250)
                            && ui.thumb_bucket != Some(bucket)
                            && app.get_thumbnails_enabled()
                        {
                            ui.thumb_bucket = Some(bucket);
                            if let Some(path) = ui.current_path.clone() {
                                let duration = app.get_duration() as f64;
                                let capture_at = (bucket as f64 + 5.0)
                                    .min((duration - 0.1).max(0.0));
                                let generation =
                                    thumb_generation.fetch_add(1, Ordering::AcqRel) + 1;
                                let _ = thumb_tx.send(ThumbCommand::Capture {
                                    path,
                                    bucket,
                                    position: capture_at,
                                    generation,
                                });
                            }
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
                            ui.borrow_mut().hold_seek(target);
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
                    // Playlist d'abord (ordre choisi, boucle
                    // éventuelle), sinon épisode suivant du dossier.
                    let playlist_next = ui
                        .borrow()
                        .current_path
                        .as_deref()
                        .and_then(|current| {
                            store.borrow().next_in_playlist(current)
                        })
                        .filter(|next| std::path::Path::new(next).is_file());
                    let from_playlist = playlist_next.is_some();
                    let next = playlist_next
                        .or_else(|| ui.borrow().next_episode.clone());
                    if let Some(next) = next {
                        if let Some(path) = ui.borrow().current_path.clone() {
                            store.borrow_mut().clear_resume(&path);
                            save_store(&store.borrow(), &store_path);
                        }
                        open_path(next);
                        if let Some(app) = weak.upgrade() {
                            show_osd(
                                &app,
                                &mut ui.borrow_mut(),
                                if from_playlist {
                                    "Playlist : suivant".to_string()
                                } else {
                                    "Épisode suivant".to_string()
                                },
                            );
                        }
                        return;
                    }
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
    SHUTTING_DOWN.store(true, Ordering::Release);
    // Watchdog de sortie finale (0.4.7) : sauvegarde et
    // destruction mpv ont 5 s ; si le détachement des DLL
    // coince la sortie normale ensuite, le processus se termine
    // lui-même au lieu de rester en zombie sans fenêtre. Déjà
    // armé par la croix ou le handshake, ce second appel est
    // sans effet et le premier délai fait foi.
    process::arm_exit_watchdog(Duration::from_secs(5), || {
        update::log_line(
            "INFO Watchdog sortie finale : processus toujours présent 5 s après la boucle, terminaison par lui-même.",
        );
    });
    run_result?;
    // Fermeture : dernière position sauvegardée pour la reprise.
    // (Mise à jour : déjà sauvegardée au clic, celle-ci ne fait
    // que la rafraîchir si la fermeture a été propre.)
    save_resume_now(&app, &ui.borrow(), &mut store.borrow_mut(), &store_path);
    // Destruction mpv explicite, callback coupé ; contexte de
    // rendu déjà libéré au teardown GL, sinon fui
    // volontairement (voir mpv::Drop) plutôt que libéré hors
    // contexte GL courant.
    if let Some(m) = player.borrow_mut().take() {
        m.detach_callback();
        drop(m);
    }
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
