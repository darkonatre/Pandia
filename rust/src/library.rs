//! Bibliothèque Pandia : grille d'affiches locales, dossier de
//! films choisi par l'utilisateur, favoris et reprise persistants.
//!
//! Aucune dépendance nouvelle et aucun accès Internet ici : le scan
//! ne lit que les métadonnées, les affiches locales (même nom,
//! poster/cover/folder) et intégrées (MKV/MP4) sont copiées dans un
//! cache `%APPDATA%\Pandia\posters`. Seule lecture du cache en ligne
//! déjà rempli par `posters` (cascade sans clé), jamais de réseau.
//! Stockage JSON maison dans `%APPDATA%\Pandia\library.json`.

use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use crate::logic;

mod embedded;

pub use embedded::embedded_poster;

/// Section affichée dans la barre latérale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Library,
    Favorites,
    Playlist,
    History,
}

impl Section {
    pub fn from_name(name: &str) -> Option<Section> {
        match name {
            "library" => Some(Section::Library),
            "favorites" => Some(Section::Favorites),
            "playlist" => Some(Section::Playlist),
            "history" => Some(Section::History),
            _ => None,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Section::Library => "Bibliothèque",
            Section::Favorites => "Favoris",
            Section::Playlist => "Playlist",
            Section::History => "Historique",
        }
    }
}

/// Une vidéo listée : chemin réel, titre propre, détail lisible.
#[derive(Debug, Clone, PartialEq)]
pub struct LibraryEntry {
    pub path: String,
    pub title: String,
    /// Année ou saison/épisode, séparée du titre.
    pub title_detail: Option<String>,
    pub detail: String,
    /// Affiche locale (cache Pandia si copie possible), sinon None
    /// et l'interface affiche le panda.
    pub poster_path: Option<String>,
    pub favorite: bool,
    /// Position de reprise en secondes, si une reprise utile existe.
    pub resume: Option<f64>,
    /// Progression 0..1 pour la barre sur l'affiche (0 sans reprise).
    pub progress: f32,
}

/// Dossiers utilisateur à scanner. Sous Windows : `Videos` et
/// `Downloads` dans le profil (`%USERPROFILE%`), les dossiers
/// connus par défaut. Si l'utilisateur les a déplacés (autre
/// disque), cette première étape ne les suit pas encore : limite
/// honnête, à traiter avec l'API dossiers connus si besoin.
pub fn user_video_dirs() -> (Option<PathBuf>, Option<PathBuf>) {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from);
    match home {
        Some(home) => (Some(home.join("Videos")), Some(home.join("Downloads"))),
        None => (None, None),
    }
}

/// Fichier de stockage : `%APPDATA%\Pandia\library.json` sous
/// Windows, sinon `~/.config/pandia/library.json`.
pub fn store_path() -> Option<PathBuf> {
    if let Some(appdata) = std::env::var_os("APPDATA") {
        return Some(PathBuf::from(appdata).join("Pandia").join("library.json"));
    }
    std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join(".config").join("pandia").join("library.json"))
}

const MAX_ENTRIES: usize = 2000;
const MAX_DEPTH: usize = 5;
/// Bornes du scan même sans aucune vidéo : un arbre énorme de
/// dossiers vides (ou plein de fichiers non vidéo) ne doit pas
/// faire tourner le scan indéfiniment.
const MAX_DIRS: usize = 2000;
const MAX_ITEMS: usize = 20000;

/// Clé de comparaison d'un chemin : séparateurs unifiés (`\` et
/// `/`), casse ignorée (Windows), accents retirés. Le même film
/// retrouvé via un autre séparateur ou un accent différent
/// (`Nuit à Paris` / `nuit a paris`) garde favori et reprise.
pub fn path_key(path: &str) -> String {
    let mut key = String::with_capacity(path.len());
    for c in path.chars() {
        let c = if c == '\\' { '/' } else { c };
        for lower in c.to_lowercase() {
            match lower {
                'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => key.push('a'),
                'æ' => key.push_str("ae"),
                'ç' => key.push('c'),
                'è' | 'é' | 'ê' | 'ë' => key.push('e'),
                'ì' | 'í' | 'î' | 'ï' => key.push('i'),
                'ñ' => key.push('n'),
                'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' => key.push('o'),
                'œ' => key.push_str("oe"),
                'ù' | 'ú' | 'û' | 'ü' => key.push('u'),
                'ý' | 'ÿ' => key.push('y'),
                'ß' => key.push_str("ss"),
                // Accents combinants (forme décomposée) : ignorés.
                '\u{0300}'..='\u{036f}' => {}
                other => key.push(other),
            }
        }
    }
    // Slash final ignoré, sauf racine (« d:/ »).
    while key.len() > 3 && key.ends_with('/') {
        key.pop();
    }
    key
}

/// Deux chemins désignent-ils le même fichier, aux séparateurs,
/// à la casse et aux accents près ?
pub fn same_path(a: &str, b: &str) -> bool {
    path_key(a) == path_key(b)
}

/// Taille lisible : « 1,4 Go », « 850 Mo », « 12 Ko ».
pub fn format_size(bytes: u64) -> String {
    const UNITS: &[&str] = &["o", "Ko", "Mo", "Go", "To"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} o")
    } else if value >= 100.0 {
        format!("{:.0} {}", value, UNITS[unit])
    } else {
        format!("{:.1} {}", value, UNITS[unit]).replace('.', ",")
    }
}

const POSTER_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp"];

/// Dossier cache des affiches, à côté de library.json.
pub fn poster_cache_dir() -> Option<PathBuf> {
    store_path()?.parent().map(|parent| parent.join("posters"))
}

/// Date de modification en nanosecondes pour les clés de cache :
/// un fichier remplacé dans la même seconde et à la même taille
/// ne doit pas réutiliser l'ancienne affiche.
fn modified_nanos(metadata: &std::fs::Metadata) -> u128 {
    metadata
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

fn temporary_sibling(path: &Path) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "poster".to_string());
    path.with_file_name(format!("{name}.tmp-{}-{nanos}", std::process::id()))
}

fn rename_into_place(temp: &Path, destination: &Path) -> bool {
    if std::fs::rename(temp, destination).is_ok() {
        return true;
    }
    // Windows refuse souvent d'écraser : si un autre thread a déjà
    // mis la même affiche en place, elle suffit.
    let _ = std::fs::remove_file(temp);
    destination.is_file()
}

/// Écriture cache atomique : temporaire puis renommage, jamais un
/// fichier tronqué visible comme affiche valide.
fn write_atomically(destination: &Path, bytes: &[u8]) -> bool {
    let temp = temporary_sibling(destination);
    std::fs::write(&temp, bytes).is_ok() && rename_into_place(&temp, destination)
}

fn copy_atomically(source: &Path, destination: &Path) -> bool {
    let temp = temporary_sibling(destination);
    std::fs::copy(source, &temp).is_ok() && rename_into_place(&temp, destination)
}

/// Cherche une affiche locale à côté du film, sans Internet :
/// image du même nom (`Clayface.2026.jpg`), `<nom>-poster.jpg`,
/// `<nom>.poster.jpg`, puis `poster`, `cover`, `folder` du dossier.
/// Extensions jpg/jpeg/png/webp, casse indifférente sur Windows.
pub fn find_local_poster(video: &Path) -> Option<PathBuf> {
    let parent = video.parent()?;
    let stem = video.file_stem()?.to_string_lossy();
    let stems = [
        stem.clone(),
        format!("{stem}-poster").into(),
        format!("{stem}.poster").into(),
        "poster".into(),
        "cover".into(),
        "folder".into(),
    ];
    for candidate_stem in &stems {
        for ext in POSTER_EXTENSIONS {
            let candidate = parent.join(format!("{candidate_stem}.{ext}"));
            if candidate.is_file() {
                return Some(candidate);
            }
            // Variante extension en majuscules seulement hors
            // Windows : son système de fichiers est insensible à
            // la casse, chaque stat supplémentaire est du disque
            // lu pour rien (24 candidats par film sans affiche).
            if !cfg!(windows) {
                let upper =
                    parent.join(format!("{candidate_stem}.{}", ext.to_ascii_uppercase()));
                if upper.is_file() {
                    return Some(upper);
                }
            }
        }
    }
    None
}

/// Copie l'affiche locale dans le cache Pandia (nom dérivé du
/// chemin, de la taille et de la date du film : une affiche
/// remplacée invalide l'ancienne copie). Échec de copie = affiche
/// originale utilisée telle quelle, jamais d'erreur bloquante.
pub fn cached_poster(video: &Path, cache_dir: Option<&Path>) -> Option<PathBuf> {
    let source = find_local_poster(video)?;
    let Some(cache_dir) = cache_dir else {
        return Some(source);
    };
    let metadata = std::fs::metadata(&source).ok()?;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    path_key(&video.to_string_lossy()).hash(&mut hasher);
    metadata.len().hash(&mut hasher);
    modified_nanos(&metadata).hash(&mut hasher);
    let ext = source
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("jpg")
        .to_ascii_lowercase();
    let cached = cache_dir.join(format!("{:016x}.{ext}", hasher.finish()));
    if cached.is_file() {
        if std::fs::metadata(&cached).map(|m| m.len()).unwrap_or(0) == metadata.len() {
            return Some(cached);
        }
        // Copie tronquée d'une ancienne version : la retirer pour
        // que le renommage atomique puisse la remplacer sous Windows.
        let _ = std::fs::remove_file(&cached);
    }
    if std::fs::create_dir_all(cache_dir).is_ok() && copy_atomically(&source, &cached) {
        Some(cached)
    } else {
        Some(source)
    }
}

/// Affiche du film courant pour l'en-tête, cache compris.
pub fn poster_for_video(path: &str) -> Option<String> {
    let cache = poster_cache_dir();
    cached_poster(Path::new(path), cache.as_deref())
        .or_else(|| embedded_poster(Path::new(path), cache.as_deref()))
        .map(|p| p.to_string_lossy().into_owned())
}

fn entry_for(
    path: &Path,
    source: &str,
    favorite: bool,
    resume: Option<f64>,
    duration: f64,
    poster_cache: Option<&Path>,
) -> LibraryEntry {
    let path_string = path.to_string_lossy().into_owned();
    let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let detail = if size > 0 {
        format!("{source} · {}", format_size(size))
    } else {
        source.to_string()
    };
    let parts = logic::clean_title_parts(&path_string);
    LibraryEntry {
        title: parts.title,
        title_detail: parts.detail,
        poster_path: cached_poster(path, poster_cache)
            .or_else(|| embedded_poster(path, poster_cache))
            .map(|p| p.to_string_lossy().into_owned())
            .or_else(|| crate::posters::cached_for_video(&path_string)),
        favorite,
        resume,
        progress: resume.map(|pos| logic::resume_progress(pos, duration)).unwrap_or(0.0),
        path: path_string,
        detail,
    }
}

/// Budget de scan partagé entre Vidéos et Téléchargements :
/// vidéos trouvées, dossiers visités et entrées examinées sont
/// bornés, même si l'arbre ne contient aucune vidéo.
struct ScanBudget {
    dirs: usize,
    items: usize,
    max_dirs: usize,
    max_items: usize,
}

impl ScanBudget {
    fn new() -> ScanBudget {
        ScanBudget { dirs: 0, items: 0, max_dirs: MAX_DIRS, max_items: MAX_ITEMS }
    }

    fn exhausted(&self, found: usize) -> bool {
        found >= MAX_ENTRIES || self.dirs >= self.max_dirs || self.items >= self.max_items
    }
}

/// Scan récursif borné d'un dossier : métadonnées seulement,
/// extensions vidéo connues, dossiers cachés ignorés.
fn scan_dir(
    dir: &Path,
    source: &std::rc::Rc<str>,
    depth: usize,
    budget: &mut ScanBudget,
    out: &mut Vec<(PathBuf, std::rc::Rc<str>)>,
) {
    if depth > MAX_DEPTH || budget.exhausted(out.len()) {
        return;
    }
    budget.dirs += 1;
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    let mut dirs = Vec::new();
    for item in read.flatten() {
        if budget.exhausted(out.len()) {
            return;
        }
        budget.items += 1;
        let path = item.path();
        let file_name = item.file_name();
        let name = file_name.to_string_lossy();
        if name.starts_with('.') || name.starts_with('$') {
            continue;
        }
        match item.file_type() {
            Ok(kind) if kind.is_dir() => dirs.push(path),
            Ok(kind) if kind.is_file() && logic::is_supported_video(&path) => {
                // Source partagée par tout le dossier scanné,
                // pas une copie de chaîne par film trouvé.
                out.push((path, source.clone()));
            }
            _ => {}
        }
    }
    for sub in dirs {
        scan_dir(&sub, source, depth + 1, budget, out);
    }
}

/// Liste une section. À appeler hors du thread d'interface :
/// le scan touche le disque (métadonnées seulement, borné).
pub fn list_section(section: Section, store: &Store) -> Vec<LibraryEntry> {
    let (videos, downloads) = user_video_dirs();
    list_section_inner(
        section,
        store,
        videos.as_deref(),
        downloads.as_deref(),
        poster_cache_dir().as_deref(),
    )
}

/// Même chose avec dossiers explicites, pour les tests.
pub fn list_section_in(
    section: Section,
    store: &Store,
    videos: Option<&Path>,
    downloads: Option<&Path>,
) -> Vec<LibraryEntry> {
    // Tests et appels explicites : affiche originale, pas de copie
    // dans le cache utilisateur.
    list_section_inner(section, store, videos, downloads, None)
}

fn list_section_inner(
    section: Section,
    store: &Store,
    videos: Option<&Path>,
    downloads: Option<&Path>,
    poster_cache: Option<&Path>,
) -> Vec<LibraryEntry> {
    let mut found: Vec<(PathBuf, std::rc::Rc<str>)> = Vec::new();
    let mut budget = ScanBudget::new();
    match section {
        Section::Library => {
            // Dossier choisi par l'utilisateur s'il existe encore,
            // sinon repli Vidéos + Téléchargements par défaut.
            let chosen = store
                .library_dir
                .as_deref()
                .map(Path::new)
                .filter(|dir| dir.is_dir());
            if let Some(dir) = chosen {
                let source = dir
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "Bibliothèque".to_string());
                scan_dir(dir, &source.into(), 0, &mut budget, &mut found);
            } else {
                if let Some(dir) = videos {
                    scan_dir(dir, &"Vidéos".into(), 0, &mut budget, &mut found);
                }
                if let Some(dir) = downloads {
                    scan_dir(dir, &"Téléchargements".into(), 0, &mut budget, &mut found);
                }
            }
        }
        Section::Favorites => {
            for path in &store.favorites {
                let path = PathBuf::from(path);
                // Fichier disparu ou disque débranché : ligne
                // filtrée plutôt qu'un favori mort cliquable. Le
                // favori reste dans le stockage, il réapparaîtra
                // si le fichier revient.
                if !path.is_file() {
                    continue;
                }
                let source = path
                    .parent()
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "Favoris".to_string());
                found.push((path, source.into()));
            }
        }
        // Playlist et historique : ordre stocké respecté tel quel
        // (ordre choisi / plus récent d'abord), jamais retrié.
        Section::Playlist | Section::History => {
            let paths = if section == Section::Playlist {
                &store.playlist
            } else {
                &store.history
            };
            for path in paths {
                let path = PathBuf::from(path);
                if !path.is_file() {
                    continue;
                }
                let source = path
                    .parent()
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| section.title().to_string());
                found.push((path, source.into()));
            }
        }
    }
    // Favoris et reprises indexés une fois par clé normalisée :
    // sans cela, chaque film rescannait les deux listes en
    // renormalisant chaque chemin à chaque comparaison.
    let favorite_keys: HashSet<String> =
        store.favorites.iter().map(|f| path_key(f)).collect();
    let mut resume_by_key: HashMap<String, (Option<f64>, f64)> = HashMap::new();
    for (path, position, duration) in &store.resume {
        // Première reprise du chemin, comme Store::resume_position.
        resume_by_key
            .entry(path_key(path))
            .or_insert_with(|| (useful_resume(*position, *duration), *duration));
    }
    // Dédoublonnage aux séparateurs, casse et accents près.
    let mut seen = HashSet::new();
    let mut entries: Vec<LibraryEntry> = Vec::new();
    for (path, source) in found {
        let key = path_key(&path.to_string_lossy());
        if !seen.insert(key.clone()) {
            continue;
        }
        let (resume, duration) =
            resume_by_key.get(&key).copied().unwrap_or((None, 0.0));
        entries.push(entry_for(
            &path,
            &source,
            favorite_keys.contains(&key),
            resume,
            duration,
            poster_cache,
        ));
    }
    // Tri insensible à la casse sans allouer deux chaînes
    // minuscules à chaque comparaison.
    // Historique d'abord (récents en tête), puis titre : la
    // Bibliothèque montre ce qu'on regarde sans nouvel écran.
    let history_rank: HashMap<String, usize> = store
        .history
        .iter()
        .enumerate()
        .map(|(i, path)| (path_key(path), i))
        .collect();
    if matches!(section, Section::Playlist | Section::History) {
        return entries;
    }
    entries.sort_by(|a, b| {
        let rank = |e: &LibraryEntry| {
            history_rank.get(&path_key(&e.path)).copied().unwrap_or(usize::MAX)
        };
        rank(a).cmp(&rank(b)).then_with(|| {
            a.title
            .chars()
            .flat_map(char::to_lowercase)
            .cmp(b.title.chars().flat_map(char::to_lowercase))
                .then_with(|| a.path.cmp(&b.path))
        })
    });
    entries
}

/// Recherche historique/playlist : tous les mots de la requête
/// doivent apparaître dans le titre ou le chemin, casse et
/// accents ignorés (même normalisation que les chemins).
pub fn entry_matches(entry: &LibraryEntry, query: &str) -> bool {
    let query = path_key(query.trim());
    if query.is_empty() {
        return true;
    }
    let haystack = path_key(&format!(
        "{} {} {}",
        entry.title,
        entry.title_detail.as_deref().unwrap_or(""),
        entry.path
    ));
    query.split_whitespace().all(|word| haystack.contains(word))
}

/// Reprise utile : plus de 10 s regardées et pas quasi fini
/// (il reste plus de 30 s, ou moins de 95 % vus).
pub fn useful_resume(position: f64, duration: f64) -> Option<f64> {
    if !position.is_finite() || !duration.is_finite() || duration <= 0.0 {
        return None;
    }
    if position > 10.0 && position < duration - 30.0 && position < duration * 0.95 {
        Some(position)
    } else {
        None
    }
}

/// Favoris + reprises, persistés en JSON simple.
#[derive(Debug, Clone, PartialEq)]
pub struct Store {
    /// Dossier de films choisi pour la Bibliothèque, persistant.
    /// None = dossiers Vidéos + Téléchargements par défaut.
    pub library_dir: Option<String>,
    pub favorites: Vec<String>,
    /// (chemin, position, durée)
    pub resume: Vec<(String, f64, f64)>,
    /// Historique : chemins ouverts, plus récent en premier (borné).
    pub history: Vec<String>,
    /// Playlist éditable : ordre choisi par l'utilisateur (bornée).
    pub playlist: Vec<String>,
    /// Ordre d'avant mélange, pour démélanger si rien n'a changé
    /// depuis (comportement IINA 1.5). Vide = pas mélangée.
    pub playlist_original: Vec<String>,
    /// Boucle playlist : repartir au début après le dernier.
    pub playlist_loop: bool,
    /// Délais mémorisés par fichier : (chemin, sous-titres, audio).
    pub delays: Vec<(String, f64, f64)>,
    /// Miniatures au survol activées (désactivable, machine modeste).
    pub thumbnails: bool,
    /// Micro-moteur d'images DuckDuckGo pour les affiches (désactivable).
    pub poster_search: bool,
    /// Réglages 0.5.8 persistés, listes fermées validées par logic.
    pub subtitle_scale: f64,
    pub wheel_action: String,
    pub double_click_action: String,
    pub always_on_top: bool,
    /// Animations interface (IINA : désactivables, durées à 0).
    pub animations: bool,
    pub aspect_ratio: String,
    pub secondary_subtitles: bool,
    /// Image avancée 0.6.1 persistée, validée par logic.
    pub image: logic::ImageSettings,
}

impl Default for Store {
    fn default() -> Store {
        Store {
            library_dir: None,
            favorites: Vec::new(),
            resume: Vec::new(),
            history: Vec::new(),
            playlist: Vec::new(),
            playlist_original: Vec::new(),
            playlist_loop: false,
            delays: Vec::new(),
            thumbnails: true,
            poster_search: true,
            subtitle_scale: 1.0,
            wheel_action: "volume".to_string(),
            double_click_action: "fullscreen".to_string(),
            always_on_top: false,
            animations: true,
            aspect_ratio: "auto".to_string(),
            secondary_subtitles: false,
            image: logic::ImageSettings::default(),
        }
    }
}

impl Store {
    /// Note un fichier ouvert en tête d'historique (borné à 100).
    pub fn note_history(&mut self, path: &str) {
        self.history.retain(|p| !same_path(p, path));
        self.history.insert(0, path.to_string());
        self.history.truncate(100);
    }

    /// Ajoute à la playlist (sans doublon, bornée). Toute
    /// édition annule le démélange : l'ordre d'origine ne
    /// correspond plus à la liste actuelle.
    pub fn add_to_playlist(&mut self, path: &str) -> bool {
        if self.playlist.iter().any(|p| same_path(p, path)) {
            return false;
        }
        self.playlist.push(path.to_string());
        self.playlist.truncate(500);
        self.playlist_original.clear();
        true
    }

    pub fn remove_from_playlist(&mut self, path: &str) -> bool {
        let before = self.playlist.len();
        self.playlist.retain(|p| !same_path(p, path));
        if self.playlist.len() != before {
            self.playlist_original.clear();
            true
        } else {
            false
        }
    }

    /// Déplace un élément d'un cran (-1/+1), borné aux extrémités.
    pub fn move_in_playlist(&mut self, path: &str, delta: i32) -> bool {
        let Some(index) = self.playlist.iter().position(|p| same_path(p, path))
        else {
            return false;
        };
        let target = index as i32 + delta;
        if target < 0 || target as usize >= self.playlist.len() {
            return false;
        }
        self.playlist.swap(index, target as usize);
        self.playlist_original.clear();
        true
    }

    pub fn playlist_shuffled(&self) -> bool {
        !self.playlist_original.is_empty()
    }

    /// Mélange (Fisher-Yates, générateur xorshift local : aucune
    /// dépendance, graine fournie par l'appelant) ou démélange
    /// en restaurant l'ordre d'avant mélange. Renvoie le nouvel
    /// état mélangé.
    pub fn toggle_playlist_shuffle(&mut self, seed: u64) -> bool {
        if self.playlist_shuffled() {
            self.playlist = std::mem::take(&mut self.playlist_original);
            return false;
        }
        if self.playlist.len() < 2 {
            return false;
        }
        self.playlist_original = self.playlist.clone();
        let mut state = seed | 1;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for i in (1..self.playlist.len()).rev() {
            let j = (next() % (i as u64 + 1)) as usize;
            self.playlist.swap(i, j);
        }
        true
    }

    /// Élément adjacent de la playlist (delta -1/+1, boutons
    /// précédent/suivant musique/mini et enchaînement) ; boucle
    /// vers l'autre extrémité si activée. None si absent ou
    /// extrémité sans boucle.
    pub fn adjacent_in_playlist(&self, current: &str, delta: i32) -> Option<String> {
        let index = self.playlist.iter().position(|p| same_path(p, current))? as i32;
        let target = index + delta.signum();
        if target >= 0 && (target as usize) < self.playlist.len() {
            return self.playlist.get(target as usize).cloned();
        }
        if self.playlist_loop && self.playlist.len() > 1 {
            return if delta < 0 {
                self.playlist.last().cloned()
            } else {
                self.playlist.first().cloned()
            };
        }
        None
    }

    pub fn next_in_playlist(&self, current: &str) -> Option<String> {
        self.adjacent_in_playlist(current, 1)
    }

    pub fn delays_for(&self, path: &str) -> (f64, f64) {
        self.delays
            .iter()
            .find(|(p, _, _)| same_path(p, path))
            .map(|(_, sub, audio)| (*sub, *audio))
            .unwrap_or((0.0, 0.0))
    }

    pub fn set_delays(&mut self, path: &str, sub: f64, audio: f64) {
        self.delays.retain(|(p, _, _)| !same_path(p, path));
        if sub != 0.0 || audio != 0.0 {
            self.delays.push((path.to_string(), sub, audio));
            // Borné comme l'historique : pas d'accumulation infinie.
            if self.delays.len() > 200 {
                self.delays.remove(0);
            }
        }
    }

    pub fn is_favorite(&self, path: &str) -> bool {
        self.favorites.iter().any(|f| same_path(f, path))
    }

    /// Bascule un favori, renvoie le nouvel état.
    pub fn toggle_favorite(&mut self, path: &str) -> bool {
        if let Some(index) = self
            .favorites
            .iter()
            .position(|f| same_path(f, path))
        {
            self.favorites.remove(index);
            false
        } else {
            self.favorites.push(path.to_string());
            true
        }
    }

    pub fn resume_position(&self, path: &str) -> Option<f64> {
        self.resume
            .iter()
            .find(|(p, _, _)| same_path(p, path))
            .and_then(|(_, position, duration)| useful_resume(*position, *duration))
    }

    /// Enregistre (ou efface si inutile / fini) la reprise d'un
    /// film. Renvoie vrai seulement si le stockage a changé :
    /// en pause, la même position revient toutes les 5 s et ne
    /// doit pas réécrire library.json à chaque passage.
    pub fn set_resume(&mut self, path: &str, position: f64, duration: f64) -> bool {
        let existing = self
            .resume
            .iter()
            .find(|(p, _, _)| same_path(p, path));
        match (existing, useful_resume(position, duration)) {
            (Some((_, old_position, old_duration)), Some(_))
                if *old_position == position
                    && *old_duration == duration
                    && self.resume.iter().filter(|(p, _, _)| same_path(p, path)).count()
                        == 1 =>
            {
                return false;
            }
            (None, None) => return false,
            _ => {}
        }
        self.resume
            .retain(|(p, _, _)| !same_path(p, path));
        if useful_resume(position, duration).is_some() {
            self.resume.push((path.to_string(), position, duration));
        }
        true
    }

    pub fn clear_resume(&mut self, path: &str) {
        self.resume
            .retain(|(p, _, _)| !same_path(p, path));
    }

    pub fn load(path: &Path) -> Store {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| Store::from_json(&text))
            .unwrap_or_default()
    }

    /// Écriture atomique : fichier temporaire puis renommage,
    /// jamais un JSON à moitié écrit si Pandia se ferme au milieu.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, self.to_json())?;
        std::fs::rename(&tmp, path)
    }

    pub fn to_json(&self) -> String {
        let favorites: Vec<String> = self
            .favorites
            .iter()
            .map(|f| json_string(f))
            .collect();
        let resume: Vec<String> = self
            .resume
            .iter()
            .map(|(path, position, duration)| {
                format!(
                    "{{\"path\":{},\"position\":{},\"duration\":{}}}",
                    json_string(path),
                    position,
                    duration
                )
            })
            .collect();
        let library_dir = match &self.library_dir {
            Some(dir) => json_string(dir),
            None => "null".to_string(),
        };
        let history: Vec<String> =
            self.history.iter().map(|p| json_string(p)).collect();
        let playlist: Vec<String> =
            self.playlist.iter().map(|p| json_string(p)).collect();
        let playlist_original: Vec<String> = self
            .playlist_original
            .iter()
            .map(|p| json_string(p))
            .collect();
        let delays: Vec<String> = self
            .delays
            .iter()
            .map(|(path, sub, audio)| {
                format!(
                    "{{\"path\":{},\"sub\":{},\"audio\":{}}}",
                    json_string(path),
                    sub,
                    audio
                )
            })
            .collect();
        format!(
            "{{\"library_dir\":{},\"favorites\":[{}],\"resume\":[{}],\"history\":[{}],\"playlist\":[{}],\"playlist_original\":[{}],\"playlist_loop\":{},\"delays\":[{}],\"thumbnails\":{},\"poster_search\":{},\"subtitle_scale\":{},\"wheel_action\":{},\"double_click_action\":{},\"always_on_top\":{},\"animations\":{},\"aspect_ratio\":{},\"secondary_subtitles\":{},\"image\":{{\"brightness\":{},\"contrast\":{},\"saturation\":{},\"gamma\":{},\"sharpness\":{},\"tone_mapping\":{}}}}}\n",
            library_dir,
            favorites.join(","),
            resume.join(","),
            history.join(","),
            playlist.join(","),
            playlist_original.join(","),
            self.playlist_loop,
            delays.join(","),
            self.thumbnails,
            self.poster_search,
            logic::subtitle_scale_step(self.subtitle_scale, 0.0),
            json_string(logic::valid_wheel_action(&self.wheel_action)),
            json_string(logic::valid_double_click_action(&self.double_click_action)),
            self.always_on_top,
            self.animations,
            json_string(logic::valid_aspect_ratio(&self.aspect_ratio)),
            self.secondary_subtitles,
            self.image.sanitized().brightness,
            self.image.sanitized().contrast,
            self.image.sanitized().saturation,
            self.image.sanitized().gamma,
            self.image.sanitized().sharpness,
            json_string(logic::valid_tone_mapping(&self.image.tone_mapping))
        )
    }

    pub fn from_json(text: &str) -> Option<Store> {
        let value = parse_json(text)?;
        let mut store = Store::default();
        if let Some(Json::String(dir)) = value.get("library_dir") {
            if !dir.trim().is_empty() {
                store.library_dir = Some(dir.clone());
            }
        }
        if let Some(Json::Array(items)) = value.get("favorites") {
            for item in items {
                if let Json::String(path) = item {
                    store.favorites.push(path.clone());
                }
            }
        }
        if let Some(Json::Array(items)) = value.get("resume") {
            for item in items {
                let path = match item.get("path") {
                    Some(Json::String(path)) => path.clone(),
                    _ => continue,
                };
                let number = |key: &str| match item.get(key) {
                    Some(Json::Number(n)) => *n,
                    _ => 0.0,
                };
                store
                    .resume
                    .push((path, number("position"), number("duration")));
            }
        }
        if let Some(Json::Array(items)) = value.get("history") {
            for item in items {
                if let Json::String(path) = item {
                    store.history.push(path.clone());
                }
            }
            store.history.truncate(100);
        }
        for (key, target, bound) in [
            ("playlist", &mut store.playlist, 500usize),
            ("playlist_original", &mut store.playlist_original, 500),
        ] {
            if let Some(Json::Array(items)) = value.get(key) {
                for item in items {
                    if let Json::String(path) = item {
                        target.push(path.clone());
                    }
                }
                target.truncate(bound);
            }
        }
        // Démélange seulement si l'ordre d'origine correspond
        // encore exactement à la playlist (même ensemble).
        if store.playlist_original.len() != store.playlist.len()
            || !store
                .playlist_original
                .iter()
                .all(|p| store.playlist.iter().any(|q| same_path(p, q)))
        {
            store.playlist_original.clear();
        }
        if let Some(Json::Bool(enabled)) = value.get("playlist_loop") {
            store.playlist_loop = *enabled;
        }
        if let Some(Json::Array(items)) = value.get("delays") {
            for item in items {
                if let Some(Json::String(path)) = item.get("path") {
                    let number = |key: &str| match item.get(key) {
                        Some(Json::Number(n)) => *n,
                        _ => 0.0,
                    };
                    store
                        .delays
                        .push((path.clone(), number("sub"), number("audio")));
                }
            }
        }
        if let Some(Json::Bool(enabled)) = value.get("thumbnails") {
            store.thumbnails = *enabled;
        }
        if let Some(Json::Bool(enabled)) = value.get("poster_search") {
            store.poster_search = *enabled;
        }
        if let Some(Json::Number(n)) = value.get("subtitle_scale") {
            store.subtitle_scale = logic::subtitle_scale_step(*n, 0.0);
        }
        if let Some(Json::String(v)) = value.get("wheel_action") {
            store.wheel_action = logic::valid_wheel_action(v).to_string();
        }
        if let Some(Json::String(v)) = value.get("double_click_action") {
            store.double_click_action = logic::valid_double_click_action(v).to_string();
        }
        if let Some(Json::Bool(v)) = value.get("always_on_top") { store.always_on_top = *v; }
        if let Some(Json::Bool(v)) = value.get("animations") { store.animations = *v; }
        if let Some(Json::String(v)) = value.get("aspect_ratio") {
            store.aspect_ratio = logic::valid_aspect_ratio(v).to_string();
        }
        if let Some(Json::Bool(v)) = value.get("secondary_subtitles") { store.secondary_subtitles = *v; }
        if let Some(image) = value.get("image") {
            let number = |key: &str| match image.get(key) {
                Some(Json::Number(n)) => *n,
                _ => 0.0,
            };
            store.image = logic::ImageSettings {
                brightness: logic::valid_image_value(number("brightness")),
                contrast: logic::valid_image_value(number("contrast")),
                saturation: logic::valid_image_value(number("saturation")),
                gamma: logic::valid_image_value(number("gamma")),
                sharpness: logic::valid_sharpness(number("sharpness")),
                tone_mapping: match image.get("tone_mapping") {
                    Some(Json::String(v)) => logic::valid_tone_mapping(v).into(),
                    _ => "auto".into(),
                },
            };
        }
        Some(store)
    }
}

fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Mini parseur JSON, juste assez pour notre fichier de stockage
/// (objets, tableaux, chaînes, nombres). Booléens et null sont
/// acceptés mais ignorés : notre format ne les utilise pas, et
/// les tolérer évite de perdre favoris et reprises si un champ
/// futur en contient. Évite une dépendance pour deux listes.
#[derive(Debug, Clone, PartialEq)]
enum Json {
    Ignored,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Object(pairs) => pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
}

/// Profondeur maximale acceptée : notre format fait 3 niveaux,
/// 64 laisse une large marge tout en bornant la récursion (un
/// fichier corrompu ou hostile ne doit pas faire déborder la pile).
const MAX_JSON_DEPTH: usize = 64;

fn parse_json(text: &str) -> Option<Json> {
    let chars: Vec<char> = text.chars().collect();
    let mut pos = 0;
    let value = parse_value(&chars, &mut pos, 0)?;
    skip_ws(&chars, &mut pos);
    if pos == chars.len() {
        Some(value)
    } else {
        None
    }
}

fn skip_ws(chars: &[char], pos: &mut usize) {
    while *pos < chars.len() && chars[*pos].is_whitespace() {
        *pos += 1;
    }
}

fn parse_value(chars: &[char], pos: &mut usize, depth: usize) -> Option<Json> {
    if depth > MAX_JSON_DEPTH {
        return None;
    }
    skip_ws(chars, pos);
    match *chars.get(*pos)? {
        '{' => {
            *pos += 1;
            let mut pairs = Vec::new();
            skip_ws(chars, pos);
            if chars.get(*pos) == Some(&'}') {
                *pos += 1;
                return Some(Json::Object(pairs));
            }
            loop {
                let key = match parse_value(chars, pos, depth + 1)? {
                    Json::String(key) => key,
                    _ => return None,
                };
                skip_ws(chars, pos);
                if chars.get(*pos) != Some(&':') {
                    return None;
                }
                *pos += 1;
                let value = parse_value(chars, pos, depth + 1)?;
                pairs.push((key, value));
                skip_ws(chars, pos);
                match chars.get(*pos) {
                    Some(',') => *pos += 1,
                    Some('}') => {
                        *pos += 1;
                        return Some(Json::Object(pairs));
                    }
                    _ => return None,
                }
            }
        }
        '[' => {
            *pos += 1;
            let mut items = Vec::new();
            skip_ws(chars, pos);
            if chars.get(*pos) == Some(&']') {
                *pos += 1;
                return Some(Json::Array(items));
            }
            loop {
                items.push(parse_value(chars, pos, depth + 1)?);
                skip_ws(chars, pos);
                match chars.get(*pos) {
                    Some(',') => *pos += 1,
                    Some(']') => {
                        *pos += 1;
                        return Some(Json::Array(items));
                    }
                    _ => return None,
                }
            }
        }
        '"' => parse_string(chars, pos).map(Json::String),
        't' => parse_literal(chars, pos, "true", Json::Bool(true)),
        'f' => parse_literal(chars, pos, "false", Json::Bool(false)),
        'n' => parse_literal(chars, pos, "null", Json::Ignored),
        _ => parse_number(chars, pos),
    }
}

fn parse_literal(chars: &[char], pos: &mut usize, literal: &str, value: Json) -> Option<Json> {
    let end = *pos + literal.len();
    // Comparaison caractère par caractère, sans allouer ni la
    // tranche lue ni une copie du littéral attendu.
    if chars
        .get(*pos..end)
        .is_some_and(|s| s.iter().copied().eq(literal.chars()))
    {
        *pos = end;
        Some(value)
    } else {
        None
    }
}

fn parse_number(chars: &[char], pos: &mut usize) -> Option<Json> {
    let start = *pos;
    while *pos < chars.len()
        && matches!(chars[*pos], '-' | '+' | '.' | 'e' | 'E' | '0'..='9')
    {
        *pos += 1;
    }
    if start == *pos {
        return None;
    }
    chars[start..*pos]
        .iter()
        .collect::<String>()
        .parse::<f64>()
        .ok()
        .map(Json::Number)
}

fn parse_string(chars: &[char], pos: &mut usize) -> Option<String> {
    if chars.get(*pos) != Some(&'"') {
        return None;
    }
    *pos += 1;
    let mut out = String::new();
    loop {
        let c = *chars.get(*pos)?;
        *pos += 1;
        match c {
            '"' => return Some(out),
            '\\' => {
                let escaped = *chars.get(*pos)?;
                *pos += 1;
                match escaped {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '/' => out.push('/'),
                    'b' => out.push('\u{0008}'),
                    'f' => out.push('\u{000c}'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    'u' => {
                        let hex: String = chars.get(*pos..*pos + 4)?.iter().collect();
                        *pos += 4;
                        let code = u32::from_str_radix(&hex, 16).ok()?;
                        // Paire de substitution (emoji) : combinée si
                        // elle suit, sinon caractère de remplacement.
                        if (0xD800..0xDC00).contains(&code)
                            && chars.get(*pos) == Some(&'\\')
                            && chars.get(*pos + 1) == Some(&'u')
                        {
                            let hex2: String =
                                chars.get(*pos + 2..*pos + 6)?.iter().collect();
                            if let Ok(low) = u32::from_str_radix(&hex2, 16) {
                                if (0xDC00..0xE000).contains(&low) {
                                    *pos += 6;
                                    let combined =
                                        0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                                    out.push(char::from_u32(combined).unwrap_or('\u{fffd}'));
                                    continue;
                                }
                            }
                        }
                        out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                    }
                    _ => return None,
                }
            }
            c => out.push(c),
        }
    }
}


/// ---- 0.4.0 : affiche intégrée, sous-titres externes, épisode suivant ----

/// Sous-titres externes appariés localement : même dossier et
/// sous-dossiers `Subs`/`Subtitles`/`Sous-titres`, triés par score
/// d'appariement, bornés à 5. Aucun accès Internet.
pub fn find_external_subtitles(video: &Path) -> Vec<PathBuf> {
    let Some(parent) = video.parent() else {
        return Vec::new();
    };
    let Some(stem) = video.file_stem().map(|s| s.to_string_lossy().into_owned()) else {
        return Vec::new();
    };
    let mut scored: Vec<(u32, PathBuf)> = Vec::new();
    let mut dirs = vec![parent.to_path_buf()];
    for name in ["Subs", "Subtitles", "Sous-titres", "subs"] {
        let sub = parent.join(name);
        if sub.is_dir() {
            dirs.push(sub);
        }
    }
    for dir in dirs {
        let Ok(read) = std::fs::read_dir(&dir) else {
            continue;
        };
        for item in read.flatten().take(2000) {
            let path = item.path();
            if !path.is_file() || !logic::is_subtitle_file(&path) {
                continue;
            }
            let Some(sub_stem) = path.file_stem().map(|s| s.to_string_lossy().into_owned())
            else {
                continue;
            };
            let score = logic::subtitle_match_score(&stem, &sub_stem);
            if score >= 80 {
                scored.push((score, path));
            }
        }
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    // Déduplication complète (casse, séparateurs, accents), pas
    // seulement les voisins après tri par score.
    let mut seen = HashSet::new();
    scored.retain(|(_, path)| seen.insert(path_key(&path.to_string_lossy())));
    scored.into_iter().take(5).map(|(_, path)| path).collect()
}

/// Épisode suivant dans le même dossier, s'il existe.
pub fn next_episode_path(current: &Path) -> Option<PathBuf> {
    let parent = current.parent()?;
    let current_name = current.file_name()?.to_string_lossy().into_owned();
    let mut names: Vec<String> = Vec::new();
    for item in std::fs::read_dir(parent).ok()?.flatten().take(2000) {
        let path = item.path();
        if path.is_file() && logic::is_supported_video(&path) {
            if let Some(name) = path.file_name() {
                names.push(name.to_string_lossy().into_owned());
            }
        }
    }
    let refs: Vec<&str> = names.iter().map(|n| n.as_str()).collect();
    logic::next_episode_name(&current_name, &refs).map(|name| parent.join(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tailles_lisibles() {
        assert_eq!(format_size(512), "512 o");
        assert_eq!(format_size(2048), "2,0 Ko");
        assert_eq!(format_size(850 * 1024 * 1024), "850 Mo");
        assert_eq!(format_size(1_500_000_000), "1,4 Go");
    }

    #[test]
    fn reprise_utile_seulement() {
        assert_eq!(useful_resume(5.0, 6509.0), None); // trop tôt
        assert_eq!(useful_resume(1200.0, 6509.0), Some(1200.0));
        assert_eq!(useful_resume(6490.0, 6509.0), None); // quasi fini
        assert_eq!(useful_resume(6200.0, 6509.0), None); // > 95 %
        assert_eq!(useful_resume(f64::NAN, 6509.0), None);
        assert_eq!(useful_resume(1200.0, 0.0), None);
    }

    #[test]
    fn favoris_et_reprises_bascule() {
        let mut store = Store::default();
        assert!(store.toggle_favorite("D:\\Films\\Clayface.mkv"));
        assert!(store.is_favorite("d:\\films\\clayface.mkv")); // casse Windows
        // Séparateurs et accents différents : même film.
        assert!(same_path(
            "D:\\Films\\Nuit à Paris.mkv",
            "d:/films/nuit a paris.mkv"
        ));
        assert!(same_path("D:\\Films\\Œuvre.mkv", "d:/films/oeuvre.mkv"));
        assert!(!same_path("D:\\Films\\A.mkv", "D:\\Films\\B.mkv"));
        assert!(!store.toggle_favorite("D:\\Films\\Clayface.mkv"));
        assert!(store.set_resume("D:\\Films\\Clayface.mkv", 1200.0, 6509.0));
        // Même position en pause : aucun changement, pas de
        // réécriture du fichier toutes les 5 s.
        assert!(!store.set_resume("D:\\Films\\Clayface.mkv", 1200.0, 6509.0));
        assert_eq!(store.resume_position("D:\\Films\\Clayface.mkv"), Some(1200.0));
        // Quasi fini : la reprise est effacée.
        assert!(store.set_resume("D:\\Films\\Clayface.mkv", 6490.0, 6509.0));
        assert!(!store.set_resume("D:\\Films\\Clayface.mkv", 6490.0, 6509.0));
        assert_eq!(store.resume_position("D:\\Films\\Clayface.mkv"), None);
    }

    #[test]
    fn json_aller_retour_chemins_windows() {
        let mut store = Store::default();
        store.library_dir = Some("D:\\Mes Films".to_string());
        store.toggle_favorite("D:\\Films\\Nuit à Paris \"final\".mkv");
        store.set_resume("D:\\Films\\Clayface.2026.mkv", 1234.5, 6509.0);
        let json = store.to_json();
        let back = Store::from_json(&json).expect("JSON relu");
        assert_eq!(back, store);
        assert_eq!(Store::from_json("pas du json"), None);
        assert_eq!(Store::from_json("{}"), Some(Store::default()));
        // Booléens et null tolérés (champ futur), jamais bloquants.
        let tolerant = Store::from_json(
            "{\"favorites\":[\"D:\\\\Films\\\\A.mkv\"],\"resume\":[],\"futur\":true,\"autre\":null}",
        )
        .expect("JSON avec bool/null relu");
        assert_eq!(tolerant.favorites, ["D:\\Films\\A.mkv"]);
        // Imbrication absurde : refusée proprement, pas de débordement
        // de pile par récursion.
        let deep = format!("{}{}", "[".repeat(500), "]".repeat(500));
        assert_eq!(Store::from_json(&deep), None);
        let deep_object = format!("{{\"a\":{}}}", "[".repeat(500));
        assert_eq!(Store::from_json(&deep_object), None);
    }

    #[test]
    fn scan_dossiers_borne_et_trie() {
        let base = std::env::temp_dir().join(format!("pandia-lib-{}", std::process::id()));
        let videos = base.join("Videos");
        let downloads = base.join("Downloads");
        std::fs::create_dir_all(videos.join("sous-dossier")).unwrap();
        std::fs::create_dir_all(&downloads).unwrap();
        for path in [
            videos.join("Clayface.2026.MULTi.VFF.1080p.mkv"),
            videos.join("sous-dossier").join("Autre.Film.2023.mp4"),
            videos.join("notes.txt"),
            downloads.join("Serie.S01E02.VOSTFR.mkv"),
        ] {
            std::fs::write(&path, b"x").unwrap();
        }
        let store = Store::default();
        let library = list_section_in(
            Section::Library,
            &store,
            Some(&videos),
            Some(&downloads),
        );
        let titles: Vec<&str> = library.iter().map(|e| e.title.as_str()).collect();
        assert_eq!(titles, ["Autre Film", "Clayface", "Serie"]);
        assert_eq!(library[1].title_detail.as_deref(), Some("2026"));
        assert_eq!(library[2].title_detail.as_deref(), Some("S01 E02"));
        assert!(library[1].detail.starts_with("Vidéos"));
        assert!(library[2].detail.starts_with("Téléchargements"));
        // Dossier choisi : il remplace les dossiers par défaut.
        let chosen = base.join("MesFilms");
        std::fs::create_dir_all(&chosen).unwrap();
        std::fs::write(chosen.join("Choisi.2025.mkv"), b"x").unwrap();
        std::fs::write(chosen.join("Choisi.2025.jpg"), b"poster").unwrap();
        let mut chosen_store = Store::default();
        chosen_store.library_dir = Some(chosen.to_string_lossy().into_owned());
        let chosen_entries = list_section_in(
            Section::Library,
            &chosen_store,
            Some(&videos),
            Some(&downloads),
        );
        assert_eq!(chosen_entries.len(), 1);
        assert_eq!(chosen_entries[0].title, "Choisi");
        assert!(chosen_entries[0].poster_path.is_some());
        assert!(chosen_entries[0].detail.starts_with("MesFilms"));
        let favorites =
            list_section_in(Section::Favorites, &store, Some(&videos), Some(&downloads));
        assert!(favorites.is_empty());
        // Favori disparu : filtré de la liste, gardé dans le store.
        let mut store = Store::default();
        store.toggle_favorite(&videos.join("Clayface.2026.MULTi.VFF.1080p.mkv").to_string_lossy());
        store.toggle_favorite(&videos.join("Disparu.mkv").to_string_lossy());
        let favorites =
            list_section_in(Section::Favorites, &store, Some(&videos), Some(&downloads));
        assert_eq!(favorites.len(), 1);
        assert_eq!(favorites[0].title, "Clayface");
        assert_eq!(store.favorites.len(), 2);
        // Budget dossiers : arbre sans vidéo borné, pas de scan infini.
        let empty = base.join("Vide");
        for i in 0..20 {
            std::fs::create_dir_all(empty.join(format!("d{i}")).join("sous")).unwrap();
        }
        let mut budget = ScanBudget { dirs: 0, items: 0, max_dirs: 5, max_items: 1000 };
        let mut found = Vec::new();
        scan_dir(&empty, &"Vidéos".into(), 0, &mut budget, &mut found);
        assert!(found.is_empty());
        assert!(budget.dirs <= 6, "dossiers visités bornés : {}", budget.dirs);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn store_historique_delais_miniatures_roundtrip() {
        let mut store = Store::default();
        assert!(store.thumbnails);
        store.note_history("D:\\Films\\A.mkv");
        store.note_history("D:\\Films\\B.mkv");
        store.note_history("d:/films/a.mkv");
        assert_eq!(store.history.len(), 2);
        assert!(same_path(&store.history[0], "D:\\Films\\A.mkv"));
        store.set_delays("D:\\Films\\A.mkv", 0.3, -0.1);
        store.thumbnails = false;
        let loaded = Store::from_json(&store.to_json()).unwrap();
        assert_eq!(loaded.delays_for("d:/films/a.mkv"), (0.3, -0.1));
        assert!(!loaded.thumbnails);
        assert_eq!(loaded.history.len(), 2);
        // Playlist : ajout sans doublon, déplacement, boucle,
        // mélange/démélange, persistance.
        let mut store = Store::default();
        assert!(store.add_to_playlist("D:\\Films\\A.mkv"));
        assert!(store.add_to_playlist("D:\\Films\\B.mkv"));
        assert!(store.add_to_playlist("D:\\Films\\C.mkv"));
        assert!(!store.add_to_playlist("d:/films/a.mkv"));
        assert!(store.move_in_playlist("D:\\Films\\C.mkv", -1));
        assert!(same_path(&store.playlist[1], "D:\\Films\\C.mkv"));
        assert!(!store.move_in_playlist("D:\\Films\\A.mkv", -1));
        assert_eq!(
            store.next_in_playlist("D:\\Films\\A.mkv").as_deref(),
            Some("D:\\Films\\C.mkv")
        );
        assert_eq!(store.next_in_playlist("D:\\Films\\B.mkv"), None);
        assert_eq!(
            store.adjacent_in_playlist("D:\\Films\\C.mkv", -1).as_deref(),
            Some("D:\\Films\\A.mkv")
        );
        assert_eq!(store.adjacent_in_playlist("D:\\Films\\A.mkv", -1), None);
        store.playlist_loop = true;
        store.subtitle_scale = 1.3;
        store.wheel_action = "seek".into();
        store.double_click_action = "pause".into();
        store.always_on_top = true;
        store.aspect_ratio = "21:9".into();
        store.secondary_subtitles = true;
        store.image.brightness = 10;
        store.image.sharpness = 3;
        store.image.tone_mapping = "mobius".into();
        assert_eq!(
            store.next_in_playlist("D:\\Films\\B.mkv").as_deref(),
            Some("D:\\Films\\A.mkv")
        );
        let original = store.playlist.clone();
        assert!(store.toggle_playlist_shuffle(42));
        assert!(store.playlist_shuffled());
        let mut sorted = store.playlist.clone();
        sorted.sort();
        let mut expected = original.clone();
        expected.sort();
        assert_eq!(sorted, expected, "mélange = même ensemble");
        assert!(!store.toggle_playlist_shuffle(7));
        assert_eq!(store.playlist, original, "démélange restaure l'ordre");
        assert!(store.toggle_playlist_shuffle(42));
        assert!(store.remove_from_playlist("D:\\Films\\B.mkv"));
        assert!(!store.playlist_shuffled(), "édition annule le démélange");
        let loaded = Store::from_json(&store.to_json()).unwrap();
        assert_eq!(loaded.playlist, store.playlist);
        assert!(loaded.playlist_loop);
        assert_eq!(loaded.subtitle_scale, 1.3);
        assert_eq!(loaded.wheel_action, "seek");
        assert_eq!(loaded.double_click_action, "pause");
        assert!(loaded.always_on_top);
        assert_eq!(loaded.aspect_ratio, "21:9");
        assert!(loaded.secondary_subtitles);
        assert_eq!(loaded.image.brightness, 10);
        assert_eq!(loaded.image.sharpness, 3);
        assert_eq!(loaded.image.tone_mapping, "mobius");
        // Ancien JSON sans réglages : défauts sûrs.
        let old = Store::from_json("{\"favorites\":[]}").unwrap();
        assert_eq!(old.subtitle_scale, 1.0);
        assert_eq!(old.wheel_action, "volume");
        assert_eq!(old.image, logic::ImageSettings::default());
        // Recherche : accents et casse ignorés, tous les mots.
        let entry = LibraryEntry {
            path: "D:\\Films\\Nuit à Paris.mkv".into(),
            title: "Nuit à Paris".into(),
            title_detail: Some("2024".into()),
            detail: String::new(),
            poster_path: None,
            favorite: false,
            resume: None,
            progress: 0.0,
        };
        assert!(entry_matches(&entry, "nuit paris"));
        assert!(entry_matches(&entry, "PARIS 2024"));
        assert!(!entry_matches(&entry, "nuit lyon"));
        assert!(entry_matches(&entry, "  "));
        // Ancien JSON sans les nouveaux champs : valeurs par défaut.
        let old = Store::from_json("{\"favorites\":[],\"resume\":[]}").unwrap();
        assert!(old.thumbnails && old.history.is_empty());
    }

    #[test]
    fn sous_titres_externes_et_episode_suivant() {
        let base = std::env::temp_dir().join("pandia-test-040-subs");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("Subs")).unwrap();
        for name in [
            "Ma.Serie.S01E01.mkv",
            "Ma.Serie.S01E02.mkv",
            "Ma.Serie.S01E01.fr.srt",
            "Autre.srt",
        ] {
            std::fs::write(base.join(name), b"x").unwrap();
        }
        std::fs::write(base.join("Subs/Ma.Serie.S01E01.en.srt"), b"x").unwrap();
        // Même chemin à la casse près via `subs/` : pas de doublon.
        std::fs::create_dir_all(base.join("subs")).unwrap();
        std::fs::write(base.join("subs/ma.serie.s01e01.en.srt"), b"x").unwrap();
        let subs = find_external_subtitles(&base.join("Ma.Serie.S01E01.mkv"));
        assert_eq!(subs.len(), 2, "{subs:?}");
        let next = next_episode_path(&base.join("Ma.Serie.S01E01.mkv")).unwrap();
        assert!(next.ends_with("Ma.Serie.S01E02.mkv"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn ecriture_cache_atomique_sans_temporaire_restant() {
        let base = std::env::temp_dir().join("pandia-test-040-atomic");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let destination = base.join("affiche.jpg");
        assert!(write_atomically(&destination, b"image-complete"));
        assert_eq!(std::fs::read(&destination).unwrap(), b"image-complete");
        let names: Vec<String> = std::fs::read_dir(&base)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["affiche.jpg"]);
        let _ = std::fs::remove_dir_all(&base);
    }

    fn ebml_element(id: &[u8], data: &[u8]) -> Vec<u8> {
        // Taille VINT 1 octet (< 127) pour les tests.
        assert!(data.len() < 127);
        let mut out = id.to_vec();
        out.push(0x80 | data.len() as u8);
        out.extend_from_slice(data);
        out
    }

    #[test]
    fn affiche_integree_mkv_et_mp4() {
        let base = std::env::temp_dir().join("pandia-test-040-poster");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let jpeg = [0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3, 4];
        // MKV : EBML vide + Segment(Attachments(AttachedFile(cover.jpg)))
        let mut attached = Vec::new();
        attached.extend(ebml_element(&[0x46, 0x6E], b"cover.jpg"));
        attached.extend(ebml_element(&[0x46, 0x60], b"image/jpeg"));
        attached.extend(ebml_element(&[0x46, 0x5C], &jpeg));
        let attachments = ebml_element(&[0x19, 0x41, 0xA4, 0x69],
            &ebml_element(&[0x61, 0xA7], &attached));
        let mut mkv = ebml_element(&[0x1A, 0x45, 0xDF, 0xA3], &[]);
        mkv.extend(ebml_element(&[0x18, 0x53, 0x80, 0x67], &attachments));
        let mkv_path = base.join("Film.mkv");
        std::fs::write(&mkv_path, &mkv).unwrap();
        let cache = base.join("cache");
        let poster = embedded_poster(&mkv_path, Some(&cache)).unwrap();
        assert_eq!(std::fs::read(&poster).unwrap(), jpeg);
        // MP4 : moov/udta/meta/ilst/covr/data
        fn mp4_box(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
            let mut out = ((data.len() + 8) as u32).to_be_bytes().to_vec();
            out.extend_from_slice(kind);
            out.extend_from_slice(data);
            out
        }
        let mut data_payload = vec![0u8; 8];
        data_payload.extend_from_slice(&jpeg);
        let covr = mp4_box(b"covr", &mp4_box(b"data", &data_payload));
        let ilst = mp4_box(b"ilst", &covr);
        let mut meta_payload = vec![0u8; 4];
        meta_payload.extend_from_slice(&ilst);
        let mp4 = mp4_box(b"moov", &mp4_box(b"udta", &mp4_box(b"meta", &meta_payload)));
        let mp4_path = base.join("Film.mp4");
        std::fs::write(&mp4_path, &mp4).unwrap();
        let poster = embedded_poster(&mp4_path, Some(&cache)).unwrap();
        assert_eq!(std::fs::read(&poster).unwrap(), jpeg);
        // M4A : même covr, extension musique.
        let m4a_path = base.join("Chanson.m4a");
        std::fs::write(&m4a_path, &mp4).unwrap();
        let poster = embedded_poster(&m4a_path, Some(&cache)).unwrap();
        assert_eq!(std::fs::read(&poster).unwrap(), jpeg);
        // MP3 : ID3v2.3, cadre APIC (encodage 0, MIME, type 3).
        let mut apic = vec![0u8];
        apic.extend_from_slice(b"image/jpeg\0");
        apic.push(3);
        apic.push(0); // description vide terminée
        apic.extend_from_slice(&jpeg);
        let mut frame = b"APIC".to_vec();
        frame.extend_from_slice(&(apic.len() as u32).to_be_bytes());
        frame.extend_from_slice(&[0, 0]);
        frame.extend_from_slice(&apic);
        let mut mp3 = b"ID3".to_vec();
        mp3.extend_from_slice(&[3, 0, 0]);
        let size = frame.len();
        mp3.extend_from_slice(&[
            ((size >> 21) & 0x7F) as u8,
            ((size >> 14) & 0x7F) as u8,
            ((size >> 7) & 0x7F) as u8,
            (size & 0x7F) as u8,
        ]);
        mp3.extend_from_slice(&frame);
        let mp3_path = base.join("Chanson.mp3");
        std::fs::write(&mp3_path, &mp3).unwrap();
        let poster = embedded_poster(&mp3_path, Some(&cache)).unwrap();
        assert_eq!(std::fs::read(&poster).unwrap(), jpeg);
        // FLAC : bloc PICTURE (type 6, dernier bloc).
        let mut picture = 3u32.to_be_bytes().to_vec();
        picture.extend_from_slice(&10u32.to_be_bytes());
        picture.extend_from_slice(b"image/jpeg");
        picture.extend_from_slice(&0u32.to_be_bytes()); // description
        picture.extend_from_slice(&[0u8; 16]); // géométrie
        picture.extend_from_slice(&(jpeg.len() as u32).to_be_bytes());
        picture.extend_from_slice(&jpeg);
        let mut flac = b"fLaC".to_vec();
        flac.push(0x86);
        flac.extend_from_slice(&[
            ((picture.len() >> 16) & 0xFF) as u8,
            ((picture.len() >> 8) & 0xFF) as u8,
            (picture.len() & 0xFF) as u8,
        ]);
        flac.extend_from_slice(&picture);
        let flac_path = base.join("Chanson.flac");
        std::fs::write(&flac_path, &flac).unwrap();
        let poster = embedded_poster(&flac_path, Some(&cache)).unwrap();
        assert_eq!(std::fs::read(&poster).unwrap(), jpeg);
        let _ = std::fs::remove_dir_all(&base);
    }
}
