//! Bibliothèque Pandia : scan léger des dossiers Vidéos et
//! Téléchargements, favoris et reprise de lecture persistants.
//!
//! Aucune dépendance nouvelle : le scan ne lit que les métadonnées
//! (nom, taille), jamais le contenu des fichiers, et le stockage
//! est un petit JSON écrit/lu à la main dans le dossier de
//! configuration de l'utilisateur (`%APPDATA%\Pandia\library.json`
//! sous Windows). Pas de miniatures, pas de scan de tout le disque.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::logic;

/// Section affichée dans la barre latérale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Library,
    Videos,
    Downloads,
    Favorites,
}

impl Section {
    pub fn from_name(name: &str) -> Option<Section> {
        match name {
            "library" => Some(Section::Library),
            "videos" => Some(Section::Videos),
            "downloads" => Some(Section::Downloads),
            "favorites" => Some(Section::Favorites),
            _ => None,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Section::Library => "Bibliothèque",
            Section::Videos => "Vidéos",
            Section::Downloads => "Téléchargements",
            Section::Favorites => "Favoris",
        }
    }
}

/// Une vidéo listée : chemin réel, titre propre, détail lisible.
#[derive(Debug, Clone, PartialEq)]
pub struct LibraryEntry {
    pub path: String,
    pub title: String,
    pub detail: String,
    pub favorite: bool,
    /// Position de reprise en secondes, si une reprise utile existe.
    pub resume: Option<f64>,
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

fn entry_for(path: &Path, source: &str, store: &Store) -> LibraryEntry {
    let path_string = path.to_string_lossy().into_owned();
    let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let detail = if size > 0 {
        format!("{source} · {}", format_size(size))
    } else {
        source.to_string()
    };
    LibraryEntry {
        title: logic::clean_title(&path_string),
        favorite: store.is_favorite(&path_string),
        resume: store.resume_position(&path_string),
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
    source: &str,
    depth: usize,
    budget: &mut ScanBudget,
    out: &mut Vec<(PathBuf, String)>,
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
        let name = item.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || name.starts_with('$') {
            continue;
        }
        match item.file_type() {
            Ok(kind) if kind.is_dir() => dirs.push(path),
            Ok(kind) if kind.is_file() && logic::is_supported_video(&path) => {
                out.push((path, source.to_string()));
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
    list_section_in(section, store, videos.as_deref(), downloads.as_deref())
}

/// Même chose avec dossiers explicites, pour les tests.
pub fn list_section_in(
    section: Section,
    store: &Store,
    videos: Option<&Path>,
    downloads: Option<&Path>,
) -> Vec<LibraryEntry> {
    let mut found: Vec<(PathBuf, String)> = Vec::new();
    let mut budget = ScanBudget::new();
    match section {
        Section::Library => {
            if let Some(dir) = videos {
                scan_dir(dir, "Vidéos", 0, &mut budget, &mut found);
            }
            if let Some(dir) = downloads {
                scan_dir(dir, "Téléchargements", 0, &mut budget, &mut found);
            }
        }
        Section::Videos => {
            if let Some(dir) = videos {
                scan_dir(dir, "Vidéos", 0, &mut budget, &mut found);
            }
        }
        Section::Downloads => {
            if let Some(dir) = downloads {
                scan_dir(dir, "Téléchargements", 0, &mut budget, &mut found);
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
                found.push((path, source));
            }
        }
    }
    // Dédoublonnage aux séparateurs, casse et accents près.
    let mut seen = HashSet::new();
    let mut entries: Vec<LibraryEntry> = found
        .into_iter()
        .filter(|(path, _)| seen.insert(path_key(&path.to_string_lossy())))
        .map(|(path, source)| entry_for(&path, &source, store))
        .collect();
    entries.sort_by(|a, b| {
        a.title
            .to_lowercase()
            .cmp(&b.title.to_lowercase())
            .then_with(|| a.path.cmp(&b.path))
    });
    entries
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
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Store {
    pub favorites: Vec<String>,
    /// (chemin, position, durée)
    pub resume: Vec<(String, f64, f64)>,
}

impl Store {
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

    /// Enregistre (ou efface si inutile / fini) la reprise d'un film.
    pub fn set_resume(&mut self, path: &str, position: f64, duration: f64) {
        self.resume
            .retain(|(p, _, _)| !same_path(p, path));
        if useful_resume(position, duration).is_some() {
            self.resume.push((path.to_string(), position, duration));
        }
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
        format!(
            "{{\"favorites\":[{}],\"resume\":[{}]}}\n",
            favorites.join(","),
            resume.join(",")
        )
    }

    pub fn from_json(text: &str) -> Option<Store> {
        let value = parse_json(text)?;
        let mut store = Store::default();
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

fn parse_json(text: &str) -> Option<Json> {
    let chars: Vec<char> = text.chars().collect();
    let mut pos = 0;
    let value = parse_value(&chars, &mut pos)?;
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

fn parse_value(chars: &[char], pos: &mut usize) -> Option<Json> {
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
                let key = match parse_value(chars, pos)? {
                    Json::String(key) => key,
                    _ => return None,
                };
                skip_ws(chars, pos);
                if chars.get(*pos) != Some(&':') {
                    return None;
                }
                *pos += 1;
                let value = parse_value(chars, pos)?;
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
                items.push(parse_value(chars, pos)?);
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
        't' => parse_literal(chars, pos, "true", Json::Ignored),
        'f' => parse_literal(chars, pos, "false", Json::Ignored),
        'n' => parse_literal(chars, pos, "null", Json::Ignored),
        _ => parse_number(chars, pos),
    }
}

fn parse_literal(chars: &[char], pos: &mut usize, literal: &str, value: Json) -> Option<Json> {
    let end = *pos + literal.len();
    if chars.get(*pos..end).map(|s| s.iter().collect::<String>()) == Some(literal.to_string()) {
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
        store.set_resume("D:\\Films\\Clayface.mkv", 1200.0, 6509.0);
        assert_eq!(store.resume_position("D:\\Films\\Clayface.mkv"), Some(1200.0));
        // Quasi fini : la reprise est effacée.
        store.set_resume("D:\\Films\\Clayface.mkv", 6490.0, 6509.0);
        assert_eq!(store.resume_position("D:\\Films\\Clayface.mkv"), None);
    }

    #[test]
    fn json_aller_retour_chemins_windows() {
        let mut store = Store::default();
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
        assert_eq!(titles, ["Autre Film 2023", "Clayface 2026", "Serie S01 E02"]);
        assert!(library[1].detail.starts_with("Vidéos"));
        assert!(library[2].detail.starts_with("Téléchargements"));
        let only_videos =
            list_section_in(Section::Videos, &store, Some(&videos), Some(&downloads));
        assert_eq!(only_videos.len(), 2);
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
        assert_eq!(favorites[0].title, "Clayface 2026");
        assert_eq!(store.favorites.len(), 2);
        // Budget dossiers : arbre sans vidéo borné, pas de scan infini.
        let empty = base.join("Vide");
        for i in 0..20 {
            std::fs::create_dir_all(empty.join(format!("d{i}")).join("sous")).unwrap();
        }
        let mut budget = ScanBudget { dirs: 0, items: 0, max_dirs: 5, max_items: 1000 };
        let mut found = Vec::new();
        scan_dir(&empty, "Vidéos", 0, &mut budget, &mut found);
        assert!(found.is_empty());
        assert!(budget.dirs <= 6, "dossiers visités bornés : {}", budget.dirs);
        let _ = std::fs::remove_dir_all(&base);
    }
}
