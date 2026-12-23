//! Historique / récents / reprise façon IINA (morceau 1),
//! rendu gérable (date de lecture, retrait d'une entrée,
//! effacement total confirmé). Persistance atomique séparée
//! de l'ancien Pandia, format texte échappé, corruption
//! récupérée sans crash. Le schéma 2 ajoute la date de
//! lecture ; le schéma 1 reste lu (date inconnue = 0, jamais
//! de fausse date affichée).
//!
//! Dates : secondes Unix, jours calculés en heure locale
//! du système (règles d'heure d'été de la date concernée,
//! via l'API système, sans dépendance fuseau) : un film lu
//! à 00 h 30 heure locale est « aujourd'hui », pas la
//! veille en UTC. Si l'heure locale est illisible pour un
//! horodatage, repli jour UTC pour celui-ci seulement
//! (ancien comportement, jamais de fausse date inventée).

use std::path::{Path, PathBuf};

pub const MAX_RECENTS: usize = 50;

/// Fenêtre historique séparée façon IINA (cahier §4) :
/// 800×600 à l'ouverture, jamais sous 400×200.
pub const HISTORY_WINDOW_W: f32 = 800.0;
pub const HISTORY_WINDOW_H: f32 = 600.0;
pub const HISTORY_WINDOW_MIN_W: f32 = 400.0;
pub const HISTORY_WINDOW_MIN_H: f32 = 200.0;

/// Recherches récentes de la fenêtre historique (cahier
/// §4) : plafond et longueur bornés, comme un champ de
/// recherche natif.
pub const MAX_RECENT_SEARCHES: usize = 10;
pub const MAX_SEARCH_CHARS: usize = 200;

/// Délai de confirmation de « Tout effacer » : passé ce
/// délai, le bouton se désarme tout seul.
pub const CLEAR_CONFIRM_SECS: i64 = 5;

#[derive(Clone, Debug, PartialEq)]
pub struct Recent {
    pub path: String,
    pub title: String,
    pub position_s: f64,
    pub duration_s: f64,
    pub audio_only: bool,
    /// Dernière lecture, secondes Unix ; 0 = inconnue
    /// (entrée héritée du schéma 1).
    pub played_at: i64,
}

/// Maintenant en secondes Unix (0 si l'horloge système est
/// avant 1970 : date inconnue plutôt qu'aberrante).
pub fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Jour civil (année, mois, jour) d'un numéro de jour depuis
/// 1970-01-01, algorithme de Hinnant en arithmétique large :
/// aucune valeur d'entrée ne peut paniquer.
fn civil_from_days(days: i128) -> (i128, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097; // [0, 146096]
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153; // [0, 11], mars = 0
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Inverse de `civil_from_days` (Hinnant) : numéro de jour
/// depuis 1970-01-01 d'une date civile. Entrées hors
/// bornes ramenées par l'arithmétique large, aucun panic.
fn days_from_civil(year: i128, month: u32, day: u32) -> i128 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400; // [0, 399]
    let mp = if month > 2 { month - 3 } else { month + 9 } as i128;
    let doy = (153 * mp + 2) / 5 + day as i128 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Jour local d'un horodatage sous un décalage fixe donné
/// (secondes à l'est de UTC) : modèle pur des tests, le
/// vrai décalage vient de l'API système date par date
/// (heure d'été comprise).
pub fn local_day_with_offset(unix: i64, offset_secs: i64) -> i128 {
    (unix as i128 + offset_secs as i128).div_euclid(86_400)
}

fn utc_day(unix: i64) -> i128 {
    (unix as i128).div_euclid(86_400)
}

/// Jour civil local d'un horodatage Unix, règles du fuseau
/// système à cette date (heure d'été comprise) :
/// `SystemTimeToTzSpecificLocalTime` sous Windows,
/// `localtime_r` sous Unix. `None` si illisible ou hors
/// des bornes de l'API (l'appelant retombe alors sur le
/// jour UTC, ancien comportement).
pub fn local_day_number(unix: i64) -> Option<i128> {
    #[cfg(windows)]
    {
        #[repr(C)]
        #[derive(Clone, Copy, Default)]
        struct SystemTime {
            year: u16,
            month: u16,
            day_of_week: u16,
            day: u16,
            hour: u16,
            minute: u16,
            second: u16,
            milliseconds: u16,
        }
        #[repr(C)]
        #[derive(Clone, Copy, Default)]
        struct FileTime {
            low: u32,
            high: u32,
        }
        extern "system" {
            fn FileTimeToSystemTime(
                file_time: *const FileTime,
                system_time: *mut SystemTime,
            ) -> i32;
            fn SystemTimeToTzSpecificLocalTime(
                zone: *const std::ffi::c_void,
                universal: *const SystemTime,
                local: *mut SystemTime,
            ) -> i32;
        }
        // FILETIME : tranches de 100 ns depuis 1601-01-01.
        let ticks = (unix as i128 + 11_644_473_600) * 10_000_000;
        if !(0..=i64::MAX as i128).contains(&ticks) {
            return None;
        }
        let ticks = ticks as u64;
        let file_time = FileTime {
            low: ticks as u32,
            high: (ticks >> 32) as u32,
        };
        let mut universal = SystemTime::default();
        // Sûr : structures locales de la bonne taille, les
        // API ne font que les remplir ; zone nulle = fuseau
        // système courant, règles de la date convertie.
        if unsafe {
            FileTimeToSystemTime(&file_time, &mut universal)
        } == 0
        {
            return None;
        }
        let mut local = SystemTime::default();
        if unsafe {
            SystemTimeToTzSpecificLocalTime(
                std::ptr::null(),
                &universal,
                &mut local,
            )
        } == 0
        {
            return None;
        }
        if local.year == 0
            || !(1..=12).contains(&local.month)
            || !(1..=31).contains(&local.day)
        {
            return None;
        }
        Some(days_from_civil(
            i128::from(local.year),
            u32::from(local.month),
            u32::from(local.day),
        ))
    }
    #[cfg(unix)]
    {
        // Sûr : pointeurs vers des variables locales
        // vivantes, `localtime_r` est la variante
        // réentrante, types du crate libc (forme exacte
        // de la plateforme).
        unsafe {
            let time = unix as libc::time_t;
            if time as i64 != unix {
                return None;
            }
            let mut tm: libc::tm = std::mem::zeroed();
            if libc::localtime_r(&time, &mut tm).is_null() {
                return None;
            }
            let month = u32::try_from(tm.tm_mon + 1).ok()?;
            let day = u32::try_from(tm.tm_mday).ok()?;
            if !(1..=12).contains(&month)
                || !(1..=31).contains(&day)
            {
                return None;
            }
            Some(days_from_civil(
                i128::from(tm.tm_year) + 1900,
                month,
                day,
            ))
        }
    }
    #[cfg(not(any(windows, unix)))]
    {
        let _ = unix;
        None
    }
}

/// Jour affiché d'un horodatage : local si lisible, sinon
/// UTC (repli honnête, jamais de date inventée).
fn display_day(unix: i64) -> i128 {
    local_day_number(unix).unwrap_or_else(|| utc_day(unix))
}

/// Libellé de date de lecture, pur et testable (`now`
/// injecté) : « aujourd'hui », « hier », « il y a N jours »
/// jusqu'à 29 jours, puis « JJ/MM/AAAA », en jours locaux
/// du système. `None` si la date est inconnue (0),
/// négative, ou dans un jour futur local (horloge fausse /
/// fichier corrompu : on n'affiche pas de fausse date
/// plutôt que d'inventer).
pub fn played_label(played_at: i64, now: i64) -> Option<String> {
    played_label_lang(played_at, now, false)
}

/// Même libellé, langue de l'interface (colonne « Lu le »
/// de la fenêtre historique).
pub fn played_label_lang(played_at: i64, now: i64, en: bool) -> Option<String> {
    if played_at <= 0 || now <= 0 {
        return None;
    }
    played_label_days(display_day(played_at), display_day(now), en)
}

/// Même libellé sous décalages fixes injectés (tests,
/// modèle pur) : le décalage de la lecture et celui de
/// maintenant peuvent différer (changement d'heure entre
/// les deux), chacun est appliqué à sa propre date.
pub fn played_label_with_offsets(
    played_at: i64,
    now: i64,
    en: bool,
    played_offset_secs: i64,
    now_offset_secs: i64,
) -> Option<String> {
    if played_at <= 0 || now <= 0 {
        return None;
    }
    played_label_days(
        local_day_with_offset(played_at, played_offset_secs),
        local_day_with_offset(now, now_offset_secs),
        en,
    )
}

/// Cœur pur du libellé, en numéros de jour déjà locaux :
/// la date exacte (> 29 jours) est la date civile du jour
/// local de lecture, pas celle du jour UTC.
fn played_label_days(played_day: i128, now_day: i128, en: bool) -> Option<String> {
    let diff = now_day - played_day;
    match diff {
        d if d < 0 => None,
        0 => Some(if en { "today" } else { "aujourd'hui" }.into()),
        1 => Some(if en { "yesterday" } else { "hier" }.into()),
        2..=29 => Some(if en {
            format!("{diff} days ago")
        } else {
            format!("il y a {diff} jours")
        }),
        _ => {
            let (y, m, d) = civil_from_days(played_day);
            Some(if en {
                format!("{y:04}-{m:02}-{d:02}")
            } else {
                format!("{d:02}/{m:02}/{y:04}")
            })
        }
    }
}

/// Confirmation en deux temps de « Tout effacer » : premier
/// appui arme, second appui dans le délai efface, sinon le
/// bouton se désarme (délai écoulé, panneau fermé/changé via
/// `disarm`). État pur, `now` injecté.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClearConfirm {
    armed_at: Option<i64>,
}

/// Résultat d'un appui sur « Tout effacer ».
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClearPress {
    /// Historique vide : rien à armer ni effacer.
    Nothing,
    /// Premier appui : bouton armé, rien effacé.
    Armed,
    /// Second appui dans le délai : effacer tout.
    Confirmed,
}

impl ClearConfirm {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_armed(&self, now: i64) -> bool {
        self.armed_at
            .is_some_and(|at| now >= at && now - at <= CLEAR_CONFIRM_SECS)
    }

    /// Vrai si l'armement vient d'expirer (à désarmer et
    /// réafficher côté interface).
    pub fn expired(&self, now: i64) -> bool {
        self.armed_at.is_some() && !self.is_armed(now)
    }

    pub fn disarm(&mut self) {
        self.armed_at = None;
    }

    pub fn press(&mut self, now: i64, has_entries: bool) -> ClearPress {
        if !has_entries {
            self.disarm();
            return ClearPress::Nothing;
        }
        if self.is_armed(now) {
            self.disarm();
            ClearPress::Confirmed
        } else {
            self.armed_at = Some(now);
            ClearPress::Armed
        }
    }
}

impl Recent {
    pub fn progress(&self) -> f32 {
        if self.duration_s.is_finite()
            && self.duration_s > 0.0
            && self.position_s.is_finite()
        {
            (self.position_s / self.duration_s).clamp(0.0, 1.0) as f32
        } else {
            0.0
        }
    }
    /// Reprise seulement si on est vraiment au milieu :
    /// ni début, ni générique de fin (règle IINA reprise).
    pub fn resume_at(&self) -> Option<f64> {
        if self.position_s.is_finite()
            && self.position_s > 10.0
            && self.duration_s.is_finite()
            && self.duration_s > 0.0
            && self.position_s < self.duration_s - 15.0
        {
            Some(self.position_s)
        } else {
            None
        }
    }

    /// Colonne Média de la fenêtre historique : titre
    /// affiché, sinon chemin (jamais une ligne vide).
    pub fn media_title(&self) -> &str {
        if self.title.is_empty() { &self.path } else { &self.title }
    }

    /// Colonne Progression : pourcentage entier, borné
    /// par `progress` (durée inconnue = 0 % honnête).
    pub fn progress_label(&self) -> String {
        format!("{:.0} %", self.progress() * 100.0)
    }

    /// Colonne Lu le : libellé de date, ou tiret si la
    /// date est inconnue/future (jamais une fausse date).
    pub fn played_column(&self, now: i64, en: bool) -> String {
        played_label_lang(self.played_at, now, en)
            .unwrap_or_else(|| "\u{2014}".into())
    }

    /// Ligne du panneau Historique : « Titre · 42 % ·
    /// aujourd'hui ». Sans date connue, pas de segment date
    /// (et pas de séparateur orphelin).
    pub fn panel_label(&self, now: i64) -> String {
        let title = if self.title.is_empty() { &self.path } else { &self.title };
        let base = format!("{} · {:.0} %", title, self.progress() * 100.0);
        match played_label(self.played_at, now) {
            Some(date) => format!("{base} · {date}"),
            None => base,
        }
    }
}

/// Nature d'un récent de l'accueil (cahier §3 : icône
/// 20 par ligne) : le flux prime sur l'audio, un MP3 en
/// ligne reste un flux, pas un fichier local.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HomeRecentKind {
    Video,
    Audio,
    Stream,
}

impl HomeRecentKind {
    pub fn of(recent: &Recent) -> HomeRecentKind {
        if crate::launch::is_stream_url(&recent.path) {
            HomeRecentKind::Stream
        } else if recent.audio_only {
            HomeRecentKind::Audio
        } else {
            HomeRecentKind::Video
        }
    }

    /// Code stable pour l'interface (0 vidéo, 1 audio,
    /// 2 flux) : l'icône se choisit côté Slint.
    pub fn code(self) -> i32 {
        match self {
            HomeRecentKind::Video => 0,
            HomeRecentKind::Audio => 1,
            HomeRecentKind::Stream => 2,
        }
    }
}

/// Filtre nature de l'accueil maquette (23 déc. 2026) :
/// Tous / Vidéos / Audio. Un flux compte comme vidéo
/// (c'est un média à regarder), jamais comme audio.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HomeFilter {
    All,
    Video,
    Audio,
}

impl HomeFilter {
    pub fn from_code(code: i32) -> HomeFilter {
        match code {
            1 => HomeFilter::Video,
            2 => HomeFilter::Audio,
            _ => HomeFilter::All,
        }
    }
    pub fn code(self) -> i32 {
        match self {
            HomeFilter::All => 0,
            HomeFilter::Video => 1,
            HomeFilter::Audio => 2,
        }
    }
    fn accepts(self, recent: &Recent) -> bool {
        // Un flux purement audio (webradio) est de
        // l'audio, pas une vidéo : l'icône reste flux,
        // le filtre suit la nature réelle.
        let audio = recent.audio_only;
        match self {
            HomeFilter::All => true,
            HomeFilter::Video => !audio,
            HomeFilter::Audio => audio,
        }
    }
}

/// Indices réels des récents visibles à l'accueil :
/// recherche (chaque mot requis, casse et accents
/// pliés, titre propre seulement — jamais le chemin)
/// cumulée au filtre nature. Requête vide et Tous =
/// tous les indices, ordre d'origine inchangé.
pub fn home_visible_indices(
    recents: &[Recent],
    titles: &[String],
    query: &str,
    filter: HomeFilter,
) -> Vec<usize> {
    let tokens: Vec<String> = crate::panels::fold_text(query)
        .split_whitespace()
        .map(str::to_string)
        .collect();
    recents
        .iter()
        .enumerate()
        .filter(|(i, recent)| {
            if !filter.accepts(recent) {
                return false;
            }
            if tokens.is_empty() {
                return true;
            }
            let haystack = crate::panels::fold_text(
                titles.get(*i).map(String::as_str).unwrap_or_default());
            tokens.iter().all(|token| haystack.contains(token))
        })
        .map(|(i, _)| i)
        .collect()
}

/// Compteur accueil « résultats/total » et sa version
/// Narrator : seulement quand un filtre ou une
/// recherche est actif, borné au total en défense.
pub fn home_results_labels(
    visible: usize,
    total: usize,
    active: bool,
    en: bool,
) -> Option<(String, String)> {
    if !active {
        return None;
    }
    let visible = visible.min(total);
    let compact = format!("{visible}/{total}");
    let full = if en {
        if visible == 1 {
            format!("1 result out of {total}")
        } else {
            format!("{visible} results out of {total}")
        }
    } else if visible <= 1 {
        format!("{visible} résultat sur {total}")
    } else {
        format!("{visible} résultats sur {total}")
    };
    Some((compact, full))
}

/// Navigation d'accueil maquette : Bibliothèque (1)
/// ouvre l'historique groupé par dossier/site, Récents
/// et « Voir tout » (2) l'ouvrent groupé par date.
/// Tout autre code est refusé, jamais deviné.
pub fn home_nav_grouping(code: i32) -> Option<bool> {
    match code {
        1 => Some(true),
        2 => Some(false),
        _ => None,
    }
}

/// Détail honnête d'une ligne d'accueil, à droite du
/// titre : progression seulement si une reprise existe
/// (jamais un « 0 % » inventé), sinon date de lecture
/// si elle est connue, sinon rien.
pub fn home_recent_detail(recent: &Recent, now: i64, en: bool) -> String {
    if recent.resume_at().is_some() {
        return recent.progress_label();
    }
    played_label_lang(recent.played_at, now, en).unwrap_or_default()
}

/// Détails de toutes les lignes d'accueil, doublons de
/// titre propre distingués (deux Clayface 2026, capture
/// Redouane 22 déc. : 81 % contre 18 % ne disait pas
/// lequel ouvrir). Titre unique : détail inchangé.
/// Titre en double : on ajoute seulement ce qu'il faut
/// pour distinguer, dans l'ordre variante du fichier
/// (« VFF 1080p WEBRip »), durée, dossier parent, et on
/// s'arrête dès que les lignes du groupe diffèrent.
/// Rien d'inventé : chaque segment vient du chemin ou
/// de la durée connue, jamais d'une supposition.
pub fn home_recent_details(
    recents: &[Recent],
    titles: &[String],
    now: i64,
    en: bool,
) -> Vec<String> {
    let base: Vec<String> = recents
        .iter()
        .map(|r| home_recent_detail(r, now, en))
        .collect();
    let mut out = base.clone();
    for i in 0..recents.len() {
        let key = titles.get(i).map(|t| t.trim().to_lowercase());
        let Some(key) = key.filter(|k| !k.is_empty()) else {
            continue;
        };
        let group: Vec<usize> = (0..recents.len())
            .filter(|&j| {
                titles
                    .get(j)
                    .map(|t| t.trim().to_lowercase() == key)
                    .unwrap_or(false)
            })
            .collect();
        if group.len() < 2 || group.first() != Some(&i) {
            continue;
        }
        // Niveaux de distinction croissants, le premier
        // qui rend toutes les lignes du groupe différentes
        // gagne ; sinon le plus complet reste affiché.
        let compose = |level: usize, j: usize| -> String {
            let r = &recents[j];
            let mut segments: Vec<String> = Vec::new();
            if level >= 1 {
                if let Some(variant) = crate::menus::media_variant_label(&r.path) {
                    segments.push(variant);
                }
            }
            if level >= 2 && r.duration_s > 0.0 && r.duration_s.is_finite() {
                segments.push(crate::fmt_time(r.duration_s));
            }
            if level >= 3 {
                if let Some(folder) = parent_folder_label(&r.path) {
                    segments.push(folder);
                }
            }
            if !base[j].is_empty() {
                segments.push(base[j].clone());
            }
            segments.join(" \u{b7} ")
        };
        // Niveau 1 minimum : un pourcentage seul ne dit
        // pas quel fichier ouvrir, même s'il diffère.
        let mut chosen = 3;
        for level in 1..=3 {
            let labels: Vec<String> = group.iter().map(|&j| compose(level, j)).collect();
            let distinct = labels
                .iter()
                .all(|l| labels.iter().filter(|o| *o == l).count() == 1);
            if distinct {
                chosen = level;
                break;
            }
        }
        for &j in &group {
            out[j] = compose(chosen, j);
        }
        // Collision totale (même variante, durée et
        // dossier) : suffixe d'occurrence, comme les
        // sous-menus numérotés, jamais deux lignes
        // strictement identiques à l'écran.
        let labels: Vec<String> = group.iter().map(|&j| out[j].clone()).collect();
        for (pos, &j) in group.iter().enumerate() {
            let total = labels.iter().filter(|l| *l == &labels[pos]).count();
            if total > 1 {
                let occurrence =
                    labels[..=pos].iter().filter(|l| *l == &labels[pos]).count();
                out[j] = if out[j].is_empty() {
                    format!("({occurrence})")
                } else {
                    format!("{} ({occurrence})", out[j])
                };
            }
        }
    }
    out
}

/// Nom du dossier parent d'un chemin local, borné et
/// nettoyé (« Films », « multimedia ») ; `None` pour un
/// flux, une racine de disque ou un nom vide. Dernier
/// recours pour distinguer deux fichiers homonymes,
/// jamais le chemin entier à l'écran.
fn parent_folder_label(path: &str) -> Option<String> {
    if crate::launch::is_stream_url(path) {
        return None;
    }
    let trimmed = path.trim_end_matches(['/', '\\']);
    let mut parts = trimmed.rsplit(['/', '\\']);
    let _file = parts.next()?;
    let folder = parts.next()?.trim();
    // Racine de disque (« D: ») ou composant vide : rien.
    if folder.is_empty() || (folder.len() == 2 && folder.ends_with(':')) {
        return None;
    }
    let cleaned = crate::menus::clean_menu_label(folder)?;
    Some(cleaned.chars().take(24).collect())
}

/// Sélection clavier des récents de l'accueil (cahier
/// §3 : navigation clavier), par identité de chemin
/// façon Windows : un réordonnancement de l'historique
/// (lecture, retrait d'un doublon) garde la sélection
/// sur le même film, jamais sur un indice périmé.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HomeSelection {
    path: Option<String>,
}

impl HomeSelection {
    pub const fn new_const() -> HomeSelection {
        HomeSelection { path: None }
    }

    pub fn index(&self, recents: &[Recent]) -> Option<usize> {
        let path = self.path.as_ref()?;
        let key = crate::launch::dedup_key(path);
        recents
            .iter()
            .position(|r| crate::launch::dedup_key(&r.path) == key)
    }

    pub fn select(&mut self, recents: &[Recent], index: usize) -> bool {
        let Some(recent) = recents.get(index) else {
            return false;
        };
        if self.index(recents) == Some(index) {
            return false;
        }
        self.path = Some(recent.path.clone());
        true
    }

    /// Haut/Bas/Page : borné aux extrémités, jamais de
    /// bouclage surprise. Sans sélection, Bas part du
    /// premier et Haut du dernier, comme une liste native.
    pub fn move_by(&mut self, recents: &[Recent], delta: i32) -> bool {
        if recents.is_empty() || delta == 0 {
            return false;
        }
        let last = recents.len() - 1;
        let target = match self.index(recents) {
            Some(current) => {
                (current as i64 + delta as i64).clamp(0, last as i64) as usize
            }
            None if delta > 0 => 0,
            None => last,
        };
        self.select(recents, target)
    }

    /// Après un retrait : si le film sélectionné a
    /// disparu, la sélection passe au voisin qui a pris
    /// sa place (ou au nouveau dernier), pour enchaîner
    /// les Suppr sans repartir de zéro. Liste vide :
    /// plus de sélection. Renvoie l'indice final.
    pub fn reconcile_after_removal(
        &mut self,
        recents: &[Recent],
        removed_index: usize,
    ) -> Option<usize> {
        if let Some(index) = self.index(recents) {
            return Some(index);
        }
        if recents.is_empty() {
            self.path = None;
            return None;
        }
        let target = removed_index.min(recents.len() - 1);
        self.path = Some(recents[target].path.clone());
        Some(target)
    }

    pub fn clear(&mut self) {
        self.path = None;
    }
}

/// Repli du pas de PageHaut/PageBas quand la hauteur
/// visible réelle est inconnue (zone défilante pas encore
/// mesurée, valeur absurde) : l'ancien saut fixe de 5,
/// jamais un saut nul ou géant inventé.
pub const PAGE_STEP_FALLBACK: i32 = 5;

/// Plafond du pas de page : même une fenêtre immense ne
/// saute pas plus de 100 entrées d'un coup, la sélection
/// reste retrouvable à l'œil après le saut.
pub const PAGE_STEP_MAX: i32 = 100;

/// Hauteur d'une ligne des récents de l'accueil
/// (ui/app.slint) : source unique côté Rust pour le pas
/// de page, l'UI garde la même valeur dans son rendu,
/// verrouillée par le test garde source.
pub const HOME_RECENT_CARD_PITCH: f32 = 246.0;

/// Pas de PageHaut/PageBas = page visible réelle :
/// nombre de lignes entières qui tiennent dans la zone
/// défilante (`hauteur viewport / hauteur de ligne`,
/// arrondi bas), borné entre 1 et [`PAGE_STEP_MAX`].
/// Hauteur inconnue ou absurde (nulle, négative, NaN,
/// infinie, ligne nulle) : repli [`PAGE_STEP_FALLBACK`].
/// Modèle unique partagé par la fenêtre historique
/// séparée, la sidebar historique et les récents de
/// l'accueil ; chaque liste passe ses hauteurs réelles
/// (zone défilante Slint et hauteur de ligne de son
/// rendu), jamais un nombre recopié. Les en-têtes de
/// groupe comptent dans la hauteur visible mais sont
/// sautés par la sélection : avec beaucoup d'en-têtes,
/// le saut en entrées peut dépasser légèrement les
/// entrées strictement visibles, comme un tableau natif
/// qui pagine sur la hauteur et non sur les groupes.
pub fn page_step(viewport_h: f32, row_h: f32) -> i32 {
    if !viewport_h.is_finite()
        || !row_h.is_finite()
        || viewport_h <= 0.0
        || row_h <= 0.0
    {
        return PAGE_STEP_FALLBACK;
    }
    ((viewport_h / row_h).floor() as i32)
        .clamp(1, PAGE_STEP_MAX)
}

/// Sélection clavier de l'historique façon IINA, modèle
/// unique partagé par la sidebar (panneau 3) et la
/// fenêtre séparée, par identité de chemin comme
/// [`HomeSelection`] : réordonnancement, regroupement ou
/// recherche qui garde l'entrée visible garde la sélection
/// sur le même film (casse/séparateurs Windows compris,
/// flux par adresse exacte), jamais sur un indice périmé.
/// Seules les entrées affichées comptent : les en-têtes de
/// groupe sont sautés et une entrée repliée ou filtrée
/// n'est jamais sélectionnée. Si la sélection disparaît de
/// l'affichage (recherche, repli, regroupement, retrait
/// ailleurs, tout effacer), `reconcile` la retire plutôt
/// que de la déplacer en silence sur un autre film ; seul
/// le retrait de la ligne sélectionnée elle-même passe au
/// voisin visible (`reconcile_after_removal`), pour
/// enchaîner les Suppr comme à l'accueil. La fenêtre
/// séparée garde volontairement une sélection cachée par
/// la recherche (elle réapparaît quand le filtre part,
/// comme un tableau natif) : elle n'appelle donc pas
/// `reconcile`, mais ses flèches repartent de la première
/// ou dernière entrée visible tant qu'elle est cachée.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HistorySelection {
    path: Option<String>,
}

impl HistorySelection {
    /// Entrées visibles, dans l'ordre d'affichage :
    /// (ligne affichée, indice réel dans `recents`).
    /// En-têtes sautés, entrées repliées absentes par
    /// construction de `history_rows`.
    fn visible(
        recents: &[Recent],
        rows: &[HistoryRow],
    ) -> Vec<(usize, usize)> {
        rows.iter()
            .enumerate()
            .filter_map(|(row, item)| match item {
                // Indice hors liste (carte périmée) : jamais
                // sélectionnable, jamais un blocage du
                // déplacement vers les entrées valides.
                HistoryRow::Entry { index }
                    if *index < recents.len() =>
                {
                    Some((row, *index))
                }
                _ => None,
            })
            .collect()
    }

    /// Ligne affichée de la sélection, si elle est encore
    /// visible. Doublons du même chemin : la première
    /// occurrence visible porte la sélection (identité par
    /// chemin, comme l'accueil ; le retrait enlève de
    /// toute façon les doublons ensemble).
    pub fn display_row(
        &self,
        recents: &[Recent],
        rows: &[HistoryRow],
    ) -> Option<usize> {
        let path = self.path.as_ref()?;
        let key = crate::launch::dedup_key(path);
        Self::visible(recents, rows).into_iter().find_map(|(row, index)| {
            recents
                .get(index)
                .filter(|r| crate::launch::dedup_key(&r.path) == key)
                .map(|_| row)
        })
    }

    /// Indice réel de l'entrée sélectionnée visible.
    pub fn entry_index(
        &self,
        recents: &[Recent],
        rows: &[HistoryRow],
    ) -> Option<usize> {
        let row = self.display_row(recents, rows)?;
        match rows.get(row) {
            Some(HistoryRow::Entry { index }) => Some(*index),
            _ => None,
        }
    }

    fn select_visible(
        &mut self,
        recents: &[Recent],
        rows: &[HistoryRow],
        visible_pos: usize,
    ) -> bool {
        let visible = Self::visible(recents, rows);
        let Some(&(_, index)) = visible.get(visible_pos) else {
            return false;
        };
        let Some(recent) = recents.get(index) else {
            return false;
        };
        if self.display_row(recents, rows)
            == Some(visible[visible_pos].0)
        {
            return false;
        }
        self.path = Some(recent.path.clone());
        true
    }

    /// Sélectionne la ligne affichée visée (clic, clic
    /// droit) : en-tête ou ligne hors liste = refus, la
    /// sélection actuelle ne bouge pas.
    pub fn select_display_row(
        &mut self,
        recents: &[Recent],
        rows: &[HistoryRow],
        row: usize,
    ) -> bool {
        let Some(pos) = Self::visible(recents, rows)
            .iter()
            .position(|(visible_row, _)| *visible_row == row)
        else {
            return false;
        };
        self.select_visible(recents, rows, pos)
    }

    /// Haut/Bas/Page : borné aux extrémités des entrées
    /// visibles, jamais de bouclage surprise. Sans
    /// sélection visible, Bas/PageBas partent de la
    /// première entrée et Haut/PageHaut de la dernière,
    /// comme une liste native. Aucune entrée visible
    /// (vide, recherche sans résultat, tout replié) :
    /// aucun mouvement, sélection retirée au passage si
    /// elle visait une entrée devenue invisible.
    pub fn move_by(
        &mut self,
        recents: &[Recent],
        rows: &[HistoryRow],
        delta: i32,
    ) -> bool {
        if delta == 0 {
            return false;
        }
        let visible = Self::visible(recents, rows);
        if visible.is_empty() {
            self.path = None;
            return false;
        }
        let last = visible.len() - 1;
        let current = self.display_row(recents, rows).and_then(|row| {
            visible.iter().position(|(r, _)| *r == row)
        });
        let target = match current {
            Some(pos) => {
                (pos as i64 + delta as i64).clamp(0, last as i64)
                    as usize
            }
            None if delta > 0 => 0,
            None => last,
        };
        self.select_visible(recents, rows, target)
    }

    /// Début/Fin : première ou dernière entrée visible.
    pub fn select_edge(
        &mut self,
        recents: &[Recent],
        rows: &[HistoryRow],
        last: bool,
    ) -> bool {
        let visible = Self::visible(recents, rows);
        if visible.is_empty() {
            self.path = None;
            return false;
        }
        self.select_visible(
            recents,
            rows,
            if last { visible.len() - 1 } else { 0 },
        )
    }

    /// Réconcilie avec l'affichage courant, à chaque
    /// republication des lignes : sélection encore visible
    /// = sa ligne affichée ; disparue (recherche, repli,
    /// regroupement, retrait, effacement) = sélection
    /// retirée, jamais déplacée en silence.
    pub fn reconcile(
        &mut self,
        recents: &[Recent],
        rows: &[HistoryRow],
    ) -> Option<usize> {
        let row = self.display_row(recents, rows);
        if row.is_none() {
            self.path = None;
        }
        row
    }

    /// Après le retrait de la ligne sélectionnée affichée
    /// à `removed_row` : la sélection passe à la première
    /// entrée visible à partir de cette ligne (le voisin
    /// qui a pris sa place), sinon à la dernière visible
    /// avant, sinon plus de sélection. Si la sélection
    /// visait une autre entrée encore visible, elle ne
    /// bouge pas. `was_selected` faux (retrait d'une autre
    /// ligne au survol) : aucune sélection inventée.
    /// Renvoie la ligne affichée finale.
    pub fn reconcile_after_removal(
        &mut self,
        recents: &[Recent],
        rows: &[HistoryRow],
        removed_row: usize,
        was_selected: bool,
    ) -> Option<usize> {
        if !was_selected {
            return self.reconcile(recents, rows);
        }
        if let Some(row) = self.display_row(recents, rows) {
            return Some(row);
        }
        let visible = Self::visible(recents, rows);
        let Some(target) = visible
            .iter()
            .position(|(row, _)| *row >= removed_row)
            .or_else(|| visible.len().checked_sub(1))
        else {
            // Plus aucune entrée visible : sélection
            // retirée pour de bon, pas un chemin fantôme.
            self.path = None;
            return None;
        };
        self.select_visible(recents, rows, target);
        self.display_row(recents, rows)
    }

    pub fn clear(&mut self) {
        self.path = None;
    }
}

/// Hauteurs de lignes de la fenêtre historique séparée
/// (ui/app.slint) : en-tête de groupe 32, entrée 38.
/// Source unique côté Rust pour le défilement minimal de
/// la sélection clavier ; l'UI garde les mêmes valeurs
/// dans son rendu, verrouillées par le test garde source.
pub const HISTORY_WINDOW_HEADER_H: f32 = 32.0;
pub const HISTORY_WINDOW_ENTRY_H: f32 = 38.0;

/// Ordonnée du haut de la ligne affichée `row` dans la
/// fenêtre historique (somme des hauteurs au-dessus).
/// Ligne hors liste bornée à la fin, jamais de panique
/// sur une carte périmée.
pub fn history_window_row_top(
    rows: &[HistoryRow],
    row: usize,
) -> f32 {
    rows.iter().take(row.min(rows.len())).map(|item| {
        match item {
            HistoryRow::Header { .. } => HISTORY_WINDOW_HEADER_H,
            HistoryRow::Entry { .. } => HISTORY_WINDOW_ENTRY_H,
        }
    }).sum()
}

/// Groupe de date du panneau Historique façon IINA
/// (cahier §4 : groupes par date, recherche nom/chemin,
/// tout développer/replier). Jours locaux comme
/// `played_label` : le groupe et le libellé « Lu le »
/// disent toujours le même jour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryGroup {
    Today,
    Yesterday,
    Last7Days,
    Earlier,
    /// Date inconnue (schéma 1), négative ou future
    /// (horloge fausse) : jamais une fausse date affichée.
    Undated,
}

impl HistoryGroup {
    pub const ALL: [HistoryGroup; 5] = [
        HistoryGroup::Today,
        HistoryGroup::Yesterday,
        HistoryGroup::Last7Days,
        HistoryGroup::Earlier,
        HistoryGroup::Undated,
    ];

    pub fn label(self, en: bool) -> &'static str {
        match (self, en) {
            (HistoryGroup::Today, false) => "Aujourd'hui",
            (HistoryGroup::Today, true) => "Today",
            (HistoryGroup::Yesterday, false) => "Hier",
            (HistoryGroup::Yesterday, true) => "Yesterday",
            (HistoryGroup::Last7Days, false) => "7 derniers jours",
            (HistoryGroup::Last7Days, true) => "Last 7 days",
            (HistoryGroup::Earlier, false) => "Plus tôt",
            (HistoryGroup::Earlier, true) => "Earlier",
            (HistoryGroup::Undated, false) => "Sans date",
            (HistoryGroup::Undated, true) => "Undated",
        }
    }

    fn of(played_at: i64, now: i64) -> HistoryGroup {
        if played_at <= 0 || now <= 0 {
            return HistoryGroup::Undated;
        }
        Self::of_days(display_day(played_at), display_day(now))
    }

    /// Cœur pur, en numéros de jour déjà locaux (tests).
    fn of_days(played_day: i128, now_day: i128) -> HistoryGroup {
        match now_day - played_day {
            d if d < 0 => HistoryGroup::Undated,
            0 => HistoryGroup::Today,
            1 => HistoryGroup::Yesterday,
            2..=7 => HistoryGroup::Last7Days,
            _ => HistoryGroup::Earlier,
        }
    }
}

/// Mode de regroupement du panneau Historique façon
/// IINA (cahier §4 : groupes par date ou par
/// dossier/site).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryGrouping {
    Date,
    FolderSite,
}

/// Dossier parent ou site d'une entrée, pour le
/// regroupement : URL = hôte seul (jamais identifiants
/// ni chemin complet), chemin local/UNC = dossier
/// parent complet (deux dossiers de même nom à des
/// endroits différents ne fusionnent pas), sans parent
/// = libellé honnête. Pur, aucun accès disque.
pub fn folder_site_label(path: &str, en: bool) -> String {
    let path = path.trim();
    if let Some((scheme, rest)) = path.split_once("://") {
        let authority = rest.split(['/', '\\', '?', '#']).next().unwrap_or("");
        let host = authority.rsplit('@').next().unwrap_or("");
        if !host.is_empty() && !scheme.is_empty() {
            // Schéma gardé : http et https du même hôte
            // restent deux sites distincts, identifiants
            // d'URL jamais affichés.
            return format!("{}://{host}", scheme.to_lowercase());
        }
    }
    let trimmed = path.trim_end_matches(['/', '\\']);
    match trimmed.rfind(['/', '\\']) {
        Some(pos) => {
            let parent = &trimmed[..pos];
            if parent.is_empty() {
                trimmed[..=pos].to_string()
            } else if parent.len() == 2 && parent.as_bytes()[1] == b':' {
                format!("{parent}\\")
            } else {
                parent.to_string()
            }
        }
        None => if en { "No folder" } else { "Sans dossier" }.to_string(),
    }
}

/// Ligne affichée du panneau Historique : en-tête de groupe
/// repliable ou entrée, par indice d'origine dans
/// `recents` (le clic, le retrait et le clic droit visent
/// toujours la vraie entrée, même filtrée/repliée).
/// `key` identifie le groupe dans les deux modes
/// (`date:today`, `folder:<dossier plié>`) pour que le
/// repli d'un mode ne replie jamais l'autre.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HistoryRow {
    Header {
        key: String,
        label: String,
        count: usize,
        collapsed: bool,
    },
    Entry {
        index: usize,
    },
}

/// Lignes du panneau Historique : recherche (tous les mots
/// doivent se retrouver, casse et accents ignorés, dans le
/// titre ou le chemin, comme IINA) puis groupes par date
/// (Aujourd'hui → Sans date) ou par dossier/site (ordre
/// de première apparition = plus récent d'abord), ordre
/// d'origine gardé dans chaque groupe. Un groupe replié
/// ne montre que son en-tête ; une recherche en cours
/// déplie tout (les résultats ne doivent jamais être
/// cachés par un repli oublié). Groupe sans résultat :
/// pas d'en-tête.
pub fn history_rows(
    recents: &[Recent],
    query: &str,
    now: i64,
    collapsed: &[String],
    grouping: HistoryGrouping,
    en: bool,
) -> Vec<HistoryRow> {
    let tokens: Vec<String> = query
        .split_whitespace()
        .map(crate::panels::fold_text)
        .filter(|t| !t.is_empty())
        .collect();
    let matches = |r: &Recent| {
        if tokens.is_empty() {
            return true;
        }
        let haystack = crate::panels::fold_text(
            &format!("{} {}", r.title, r.path),
        );
        tokens.iter().all(|t| haystack.contains(t.as_str()))
    };
    let searching = !tokens.is_empty();
    // (clé, libellé, indices) dans l'ordre d'affichage.
    let mut groups: Vec<(String, String, Vec<usize>)> = Vec::new();
    let push = |groups: &mut Vec<(String, String, Vec<usize>)>,
                    key: String, label: String, index: usize| {
        if let Some(g) = groups.iter_mut().find(|g| g.0 == key) {
            g.2.push(index);
        } else {
            groups.push((key, label, vec![index]));
        }
    };
    match grouping {
        HistoryGrouping::Date => {
            for group in HistoryGroup::ALL {
                let key = format!("date:{}", match group {
                    HistoryGroup::Today => "today",
                    HistoryGroup::Yesterday => "yesterday",
                    HistoryGroup::Last7Days => "last7",
                    HistoryGroup::Earlier => "earlier",
                    HistoryGroup::Undated => "undated",
                });
                for (i, r) in recents.iter().enumerate() {
                    if HistoryGroup::of(r.played_at, now) == group
                        && matches(r)
                    {
                        push(&mut groups, key.clone(),
                             group.label(en).to_string(), i);
                    }
                }
            }
        }
        HistoryGrouping::FolderSite => {
            for (i, r) in recents.iter().enumerate() {
                if !matches(r) {
                    continue;
                }
                let label = folder_site_label(&r.path, en);
                // Clé casse/séparateurs seulement : même
                // dossier Windows fusionné, mais Café et
                // Cafe restent distincts (accents gardés).
                let key = format!("folder:{}",
                    label.replace('\\', "/").to_lowercase());
                push(&mut groups, key, label, i);
            }
        }
    }
    let mut rows = Vec::new();
    for (key, label, indices) in groups {
        let is_collapsed =
            !searching && collapsed.contains(&key);
        rows.push(HistoryRow::Header {
            key,
            label,
            count: indices.len(),
            collapsed: is_collapsed,
        });
        if !is_collapsed {
            rows.extend(
                indices
                    .into_iter()
                    .map(|index| HistoryRow::Entry { index }),
            );
        }
    }
    rows
}

/// Ligne affichée d'une entrée réelle, inverse de la
/// carte lignes → entrées : le menu contextuel capture
/// l'indice réel, mais les callbacks du panneau/fenêtre
/// attendent la ligne affichée (en-têtes de groupe et
/// recherche décalent les indices). `None` si l'entrée
/// n'est plus affichée (filtrée ou groupe replié) :
/// l'appelant refuse plutôt que d'agir sur une autre
/// ligne.
pub fn display_row(rows: &[HistoryRow], entry_index: usize) -> Option<usize> {
    rows.iter().position(|row| {
        matches!(row, HistoryRow::Entry { index } if *index == entry_index)
    })
}

/// Recherches récentes persistées de la fenêtre
/// historique façon IINA : plus récente d'abord,
/// dédoublonnées casse/accents ignorés (la dernière
/// frappe gagne), plafond strict, fichier séparé de
/// l'historique (effacer l'un ne touche pas l'autre ;
/// « Vider les récents » efface les deux, côté main.rs).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecentSearches {
    pub items: Vec<String>,
}

impl RecentSearches {
    pub fn file() -> PathBuf {
        crate::settings::Settings::data_dir()
            .join("history-searches.txt")
    }

    /// Fichier séparé des recherches récentes playlist :
    /// effacer l'historique ou ses recherches ne touche
    /// jamais celles de la playlist, et inversement.
    pub fn playlist_file() -> PathBuf {
        crate::settings::Settings::data_dir()
            .join("playlist-searches.txt")
    }

    /// Retient une recherche validée (Entrée, ouverture
    /// d'un résultat, clic sur une récente). Vide ou
    /// espaces seuls : rien. Trop longue : tronquée à
    /// une frontière de caractère, jamais rejetée en
    /// silence après coup. Renvoie vrai si la liste a
    /// changé (à sauvegarder).
    pub fn add(&mut self, query: &str) -> bool {
        // Espaces multiples/Unicode normalisés : la même
        // recherche tapée autrement ne crée pas de
        // doublon visuel dans les pastilles.
        let normalized = query
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if normalized.is_empty() {
            return false;
        }
        let kept: String =
            normalized.chars().take(MAX_SEARCH_CHARS).collect();
        let key = crate::panels::fold_text(&kept);
        let before = self.items.clone();
        self.items
            .retain(|item| crate::panels::fold_text(item) != key);
        self.items.insert(0, kept);
        self.items.truncate(MAX_RECENT_SEARCHES);
        self.items != before
    }

    pub fn clear(&mut self) -> usize {
        let n = self.items.len();
        self.items.clear();
        n
    }

    fn serialize(&self) -> String {
        let mut out = String::from("schema=1\n");
        for item in &self.items {
            out.push_str(&esc(item));
            out.push('\n');
        }
        out
    }

    fn parse(text: &str) -> RecentSearches {
        let mut searches = RecentSearches::default();
        for line in text.lines() {
            if line.starts_with("schema=") {
                continue;
            }
            // Ordre du fichier = plus récente d'abord,
            // gardé tel quel ; doublons pliés et lignes
            // vides/trop longues assainis à la relecture.
            let item = unesc(line);
            let trimmed = item.trim();
            if trimmed.is_empty()
                || searches.items.len() >= MAX_RECENT_SEARCHES
            {
                continue;
            }
            let kept: String =
                trimmed.chars().take(MAX_SEARCH_CHARS).collect();
            let key = crate::panels::fold_text(&kept);
            if searches
                .items
                .iter()
                .any(|i| crate::panels::fold_text(i) == key)
            {
                continue;
            }
            searches.items.push(kept);
        }
        searches
    }

    pub fn load_from(path: &Path) -> RecentSearches {
        std::fs::read_to_string(path)
            .map(|t| Self::parse(&t))
            .unwrap_or_default()
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        crate::atomic_write::write_atomic(
            path,
            self.serialize().as_bytes(),
        )
    }
}

/// Taille et position de la fenêtre historique gardées
/// entre les lancements (cahier §4 : la fenêtre rouvre où
/// on l'a laissée). Taille bornée au minimum cahier et à
/// un plafond large ; position logique bornée à un bureau
/// virtuel très large (±32 768, multi-écrans compris),
/// valeurs aberrantes = position oubliée (le système pose
/// la fenêtre) sans perdre la taille. À la réouverture,
/// `restore_position` ramène la fenêtre entièrement dans
/// la zone de travail de l'écran le plus proche : un écran
/// débranché ne laisse jamais la fenêtre hors de portée.
/// Schéma 1 (taille seule, anciens fichiers) relu sans
/// perte ; schéma 2 ajoute la position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HistoryWindowGeometry {
    pub w: f32,
    pub h: f32,
    pub x: Option<f32>,
    pub y: Option<f32>,
}

/// Ancien nom (taille seule) gardé pour les appels
/// existants : même type, position en plus.
pub type HistoryWindowSize = HistoryWindowGeometry;

impl Default for HistoryWindowGeometry {
    fn default() -> Self {
        Self {
            w: HISTORY_WINDOW_W,
            h: HISTORY_WINDOW_H,
            x: None,
            y: None,
        }
    }
}

impl HistoryWindowGeometry {
    /// Géométrie assainie : taille bornée, position gardée
    /// seulement si les deux coordonnées sont finies et
    /// dans le bureau virtuel plausible.
    pub fn clamped(w: f32, h: f32, x: Option<f32>, y: Option<f32>) -> Self {
        let bound = |v: f32, min: f32, max: f32, fallback: f32| {
            if v.is_finite() { v.clamp(min, max) } else { fallback }
        };
        let sane = |v: Option<f32>| {
            v.filter(|v| v.is_finite() && v.abs() <= 32_768.0)
        };
        let (x, y) = match (sane(x), sane(y)) {
            (Some(x), Some(y)) => (Some(x), Some(y)),
            _ => (None, None),
        };
        Self {
            w: bound(w, HISTORY_WINDOW_MIN_W, 3840.0,
                     HISTORY_WINDOW_W),
            h: bound(h, HISTORY_WINDOW_MIN_H, 2160.0,
                     HISTORY_WINDOW_H),
            x,
            y,
        }
    }

    /// Position de réouverture bornée à une zone de travail
    /// (écran le plus proche de la position gardée, choisi
    /// par l'appelant) : fenêtre entièrement visible, ou
    /// coin de la zone si elle est plus grande qu'elle.
    /// `None` sans position gardée. Réutilise le bornage
    /// fenêtre existant, aucun doublon de règle.
    pub fn restore_position(
        &self,
        work_x: f32,
        work_y: f32,
        work_w: f32,
        work_h: f32,
    ) -> Option<(f32, f32)> {
        let (x, y) = (self.x?, self.y?);
        if ![work_x, work_y, work_w, work_h]
            .iter()
            .all(|v| v.is_finite())
            || work_w <= 0.0
            || work_h <= 0.0
        {
            return None;
        }
        Some(crate::layout::clamp_window_position(
            x, y, self.w, self.h, work_x, work_y, work_w, work_h,
        ))
    }

    pub fn file() -> PathBuf {
        crate::settings::Settings::data_dir()
            .join("history-window.txt")
    }

    fn serialize(&self) -> String {
        match (self.x, self.y) {
            (Some(x), Some(y)) => {
                format!("schema=2\n{}\t{}\t{}\t{}\n", self.w, self.h, x, y)
            }
            // Sans position, l'ancien schéma suffit et reste
            // relu par les anciennes versions.
            _ => format!("schema=1\n{}\t{}\n", self.w, self.h),
        }
    }

    fn parse(text: &str) -> HistoryWindowGeometry {
        for line in text.lines() {
            if line.starts_with("schema=") {
                continue;
            }
            let fields: Vec<&str> = line.split('\t').collect();
            if fields.len() < 2 {
                continue;
            }
            let (Ok(w), Ok(h)) = (
                fields[0].trim().parse::<f32>(),
                fields[1].trim().parse::<f32>(),
            ) else {
                continue;
            };
            // Position schéma 2 : illisible ou absente =
            // taille gardée, position oubliée, jamais un
            // rejet de toute la géométrie.
            let pos = |i: usize| {
                fields.get(i).and_then(|v| v.trim().parse::<f32>().ok())
            };
            return Self::clamped(w, h, pos(2), pos(3));
        }
        Self::default()
    }

    pub fn load_from(path: &Path) -> HistoryWindowGeometry {
        std::fs::read_to_string(path)
            .map(|t| Self::parse(&t))
            .unwrap_or_default()
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        crate::atomic_write::write_atomic(
            path,
            self.serialize().as_bytes(),
        )
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct History {
    pub recents: Vec<Recent>,
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n").replace('\r', "\\r")
}
fn unesc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some(other) => out.push(other),
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

impl History {
    pub fn file() -> PathBuf {
        crate::settings::Settings::data_dir().join("history.txt")
    }

    /// Ajoute/remonte un média en tête, dédoublonné par
    /// chemin, date de lecture = maintenant.
    pub fn touch(&mut self, path: &str, title: &str, audio_only: bool) {
        self.touch_at(path, title, audio_only, now_unix());
    }

    /// `touch` à date injectée (tests). Une date négative
    /// vaut inconnue (0), jamais stockée telle quelle.
    pub fn touch_at(&mut self, path: &str, title: &str, audio_only: bool, played_at: i64) {
        let old = self.recents.iter().find(|r| r.path == path).cloned();
        self.recents.retain(|r| r.path != path);
        self.recents.insert(
            0,
            Recent {
                path: path.to_string(),
                title: if title.is_empty() {
                    old.as_ref().map(|r| r.title.clone()).unwrap_or_default()
                } else {
                    title.to_string()
                },
                position_s: old.as_ref().map(|r| r.position_s).unwrap_or(0.0),
                duration_s: old.as_ref().map(|r| r.duration_s).unwrap_or(0.0),
                audio_only,
                played_at: played_at.max(0),
            },
        );
        self.recents.truncate(MAX_RECENTS);
    }

    pub fn update_progress(&mut self, path: &str, position_s: f64, duration_s: f64) {
        if let Some(r) = self.recents.iter_mut().find(|r| r.path == path) {
            if position_s.is_finite() && position_s >= 0.0 {
                r.position_s = position_s;
            }
            if duration_s.is_finite() && duration_s > 0.0 {
                r.duration_s = duration_s;
            }
        }
    }

    pub fn find(&self, path: &str) -> Option<&Recent> {
        self.recents.iter().find(|r| r.path == path)
    }

    /// Retire un chemin des récents (fichier mis à la
    /// corbeille) : comparaison façon Windows (casse et
    /// séparateurs ignorés), doublons compris. Renvoie le
    /// nombre d'entrées retirées.
    pub fn remove_path(&mut self, path: &str) -> usize {
        let key = crate::launch::dedup_key(path);
        let before = self.recents.len();
        self.recents.retain(|r| crate::launch::dedup_key(&r.path) != key);
        before - self.recents.len()
    }

    /// Retire l'entrée affichée à `index` du panneau
    /// Historique, doublons du même chemin compris
    /// (comparaison façon Windows, comme `remove_path`) :
    /// seule l'entrée d'historique part, jamais le fichier
    /// sur le disque. Renvoie l'entrée retirée (pour la
    /// notice) et le nombre d'entrées enlevées ; `None` si
    /// l'indice est hors liste, rien n'est alors touché.
    pub fn remove_entry(&mut self, index: usize) -> Option<(Recent, usize)> {
        let entry = self.recents.get(index)?.clone();
        let removed = self.remove_path(&entry.path);
        Some((entry, removed))
    }

    /// Efface tout l'historique (entrées seulement : ni
    /// fichiers, ni playlist en cours, ni choix de pistes).
    /// Renvoie le nombre d'entrées effacées.
    pub fn clear(&mut self) -> usize {
        let n = self.recents.len();
        self.recents.clear();
        n
    }

    fn serialize(&self) -> String {
        let mut out = String::from("schema=2\n");
        for r in &self.recents {
            out.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\t{}\n",
                esc(&r.path),
                esc(&r.title),
                r.position_s,
                r.duration_s,
                r.audio_only as u8,
                r.played_at.max(0)
            ));
        }
        out
    }

    fn parse(text: &str) -> History {
        let mut h = History::default();
        for line in text.lines() {
            // En-tête de schéma (1 ou 2, inconnu toléré) :
            // les lignes de données des deux schémas se
            // distinguent au nombre de champs, pas à
            // l'en-tête, donc une migration 1 -> 2 ne perd
            // rien et un en-tête absent/corrompu non plus.
            if line.starts_with("schema=") {
                continue;
            }
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() < 5 || f[0].is_empty() {
                continue;
            }
            let position_s: f64 = f[2].parse().unwrap_or(0.0);
            let duration_s: f64 = f[3].parse().unwrap_or(0.0);
            // Schéma 1 : pas de 6e champ, date inconnue (0).
            // Valeur aberrante (texte, négatif) : inconnue
            // aussi ; un futur lointain est gardé tel quel
            // et assaini à l'affichage (`played_label`).
            let played_at: i64 = f
                .get(5)
                .and_then(|v| v.trim().parse().ok())
                .unwrap_or(0);
            h.recents.push(Recent {
                path: unesc(f[0]),
                title: unesc(f[1]),
                position_s: if position_s.is_finite() { position_s.max(0.0) } else { 0.0 },
                duration_s: if duration_s.is_finite() { duration_s.max(0.0) } else { 0.0 },
                audio_only: f[4].trim() == "1",
                played_at: played_at.max(0),
            });
            if h.recents.len() >= MAX_RECENTS {
                break;
            }
        }
        h
    }

    pub fn load_from(path: &Path) -> History {
        std::fs::read_to_string(path).map(|t| Self::parse(&t)).unwrap_or_default()
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        crate::atomic_write::write_atomic(path, self.serialize().as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dedup_et_plafond() {
        let mut h = History::default();
        for i in 0..80 {
            h.touch(&format!("C:\\films\\f{i}.mkv"), "T", false);
        }
        assert_eq!(h.recents.len(), MAX_RECENTS);
        h.touch("C:\\films\\f79.mkv", "Nouveau", false);
        assert_eq!(h.recents[0].title, "Nouveau");
        assert_eq!(h.recents.iter().filter(|r| r.path.ends_with("f79.mkv")).count(), 1);
    }
    #[test]
    fn retrait_chemin_casse_et_separateurs() {
        let mut h = History::default();
        h.touch(r"D:\Films\A.mkv", "A", false);
        h.touch(r"D:\Films\B.mkv", "B", false);
        assert_eq!(h.remove_path(r"d:/films/a.MKV"), 1);
        assert_eq!(h.recents.len(), 1);
        assert_eq!(h.recents[0].title, "B");
        assert_eq!(h.remove_path(r"D:\Films\absent.mkv"), 0);
    }
    #[test]
    fn reprise_milieu_seulement() {
        let mut r = Recent { path: "x".into(), title: "x".into(), position_s: 5.0, duration_s: 3600.0, audio_only: false, played_at: 0 };
        assert_eq!(r.resume_at(), None);
        r.position_s = 1800.0;
        assert_eq!(r.resume_at(), Some(1800.0));
        r.position_s = 3595.0;
        assert_eq!(r.resume_at(), None);
    }
    #[test]
    fn aller_retour_echappe() {
        let dir = std::env::temp_dir().join("pandia-neuf-test-history");
        let path = dir.join("history.txt");
        let mut h = History::default();
        h.touch("C:\\a\tb\nc.mkv", "Titre \\ test", true);
        h.update_progress("C:\\a\tb\nc.mkv", 42.0, 100.0);
        h.save_to(&path).unwrap();
        assert_eq!(History::load_from(&path), h);
        assert_eq!(History::load_from(Path::new("/inexistant/h.txt")), History::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 18 déc. 2026, 12 h 00 UTC.
    const NOW: i64 = 1_797_595_200;
    const DAY: i64 = 86_400;

    #[test]
    fn migration_schema1_sans_date_puis_schema2() {
        // Fichier écrit par l'ancien schéma : 5 champs, pas
        // de date. Lu sans perte, date inconnue, réécrit en
        // schéma 2 à la sauvegarde suivante.
        let old = "schema=1\nD:\\\\Films\\\\A.mkv\tFilm A\t42\t100\t0\n\
                   D:\\\\Films\\\\B.mp3\tTitre B\t0\t0\t1\n";
        let h = History::parse(old);
        assert_eq!(h.recents.len(), 2);
        assert_eq!(h.recents[0].title, "Film A");
        assert_eq!(h.recents[0].position_s, 42.0);
        assert_eq!(h.recents[0].played_at, 0);
        assert!(h.recents[1].audio_only);
        let written = h.serialize();
        assert!(written.starts_with("schema=2\n"), "{written}");
        assert_eq!(History::parse(&written), h);
        // Pas de fausse date pour une entrée migrée.
        assert_eq!(h.recents[0].panel_label(NOW), "Film A · 42 %");
    }

    #[test]
    fn aller_retour_date_et_valeurs_aberrantes() {
        let mut h = History::default();
        h.touch_at(r"D:\Films\A.mkv", "A", false, NOW - DAY);
        assert_eq!(h.recents[0].played_at, NOW - DAY);
        assert_eq!(History::parse(&h.serialize()), h);
        // Relecture (re-touch) : la date avance, la reprise
        // déjà connue est gardée.
        h.update_progress(r"D:\Films\A.mkv", 30.0, 60.0);
        h.touch_at(r"D:\Films\A.mkv", "A", false, NOW);
        assert_eq!(h.recents[0].played_at, NOW);
        assert_eq!(h.recents[0].position_s, 30.0);
        // Dates aberrantes relues : négatif/texte = inconnue,
        // futur lointain gardé mais jamais affiché, aucun
        // panic même aux extrêmes i64.
        let weird = format!(
            "schema=2\na.mkv\tA\t0\t0\t0\t-50\nb.mkv\tB\t0\t0\t0\tpas-un-nombre\n\
             c.mkv\tC\t0\t0\t0\t{}\nd.mkv\tD\t0\t0\t0\t{}\n",
            NOW + 365 * DAY,
            i64::MAX
        );
        let h = History::parse(&weird);
        assert_eq!(h.recents[0].played_at, 0);
        assert_eq!(h.recents[1].played_at, 0);
        assert_eq!(played_label(h.recents[2].played_at, NOW), None);
        assert_eq!(played_label(h.recents[3].played_at, NOW), None);
        assert_eq!(played_label(i64::MIN, NOW), None);
        assert_eq!(played_label(NOW, 0), None);
    }

    #[test]
    fn libelles_relatifs_aux_bornes() {
        assert_eq!(played_label(NOW, NOW).as_deref(), Some("aujourd'hui"));
        // Même jour UTC, plus tôt ou (horloge) plus tard.
        assert_eq!(played_label(NOW - 3_600, NOW).as_deref(), Some("aujourd'hui"));
        assert_eq!(played_label(NOW + 3_600, NOW).as_deref(), Some("aujourd'hui"));
        assert_eq!(played_label(NOW - DAY, NOW).as_deref(), Some("hier"));
        assert_eq!(played_label(NOW - 2 * DAY, NOW).as_deref(), Some("il y a 2 jours"));
        assert_eq!(played_label(NOW - 29 * DAY, NOW).as_deref(), Some("il y a 29 jours"));
        // À 30 jours, la date exacte prend le relais
        // (décalage nul injecté : déterministe quel que soit
        // le fuseau de la machine de test).
        assert_eq!(played_label_with_offsets(NOW - 30 * DAY, NOW, false, 0, 0).as_deref(), Some("18/11/2026"));
        // Jour bissextile, conversion civile exacte.
        assert_eq!(played_label_with_offsets(1_709_208_000, NOW, false, 0, 0).as_deref(), Some("29/02/2024"));
        // Futur (jour suivant et au-delà) et inconnue : rien.
        assert_eq!(played_label(NOW + DAY, NOW), None);
        assert_eq!(played_label(0, NOW), None);
        assert_eq!(played_label(-1, NOW), None);
        // Ligne complète du panneau.
        let mut h = History::default();
        h.touch_at(r"D:\Films\A.mkv", "Film A", false, NOW);
        h.update_progress(r"D:\Films\A.mkv", 42.0, 100.0);
        assert_eq!(h.recents[0].panel_label(NOW), "Film A · 42 % · aujourd'hui");
    }

    #[test]
    fn dates_en_heure_locale_pas_utc() {
        // NOW = 18 déc. 2026, 12 h UTC. Cas qui tranche à
        // Paris (+1) : lu le 18 déc. 23 h 30 UTC = 19 déc.
        // 00 h 30 locale, vu le 19 déc. 00 h 30 UTC =
        // 01 h 30 locale : même jour local « aujourd'hui »,
        // veille en UTC (ancien calcul).
        let paris = 3_600;
        let played = NOW + 11 * 3_600 + 1_800; // 18 déc. 23 h 30 UTC
        let now = NOW + 12 * 3_600 + 1_800; // 19 déc. 00 h 30 UTC
        assert_eq!(
            played_label_with_offsets(played, now, false, paris, paris)
                .as_deref(),
            Some("aujourd'hui"));
        assert_eq!(
            played_label_with_offsets(played, now, false, 0, 0)
                .as_deref(),
            Some("hier"));
        // Groupe et libellé disent le même jour local.
        assert_eq!(
            HistoryGroup::of_days(
                local_day_with_offset(played, paris),
                local_day_with_offset(now, paris)),
            HistoryGroup::Today);
        // À l'ouest (UTC-5), lecture 01 h UTC = veille
        // 20 h locale : « hier » local, « aujourd'hui » UTC.
        let played = NOW - 11 * 3_600; // 18 déc. 01 h UTC
        assert_eq!(
            played_label_with_offsets(played, NOW, false, -5 * 3_600, -5 * 3_600)
                .as_deref(),
            Some("hier"));
        // Changement d'heure entre lecture et maintenant :
        // décalage d'été (+2) à la lecture, d'hiver (+1)
        // ensuite, chacun appliqué à sa date.
        let played = NOW - 40 * DAY + 22 * 3_600 + 1_800;
        // Date exacte locale vérifiée par le jour civil du
        // modèle pur (décalage de la lecture, pas celui
        // de maintenant).
        let label = played_label_with_offsets(
            played, NOW, false, 2 * 3_600, paris);
        let (y, m, d) = civil_from_days(
            local_day_with_offset(played, 2 * 3_600));
        assert_eq!(label, Some(format!("{d:02}/{m:02}/{y:04}")));
        // Conversion civile aller-retour exacte, bissextile
        // et avant 1970 compris.
        for (y, m, d) in [(2026, 12, 19), (2024, 2, 29), (1970, 1, 1), (1960, 7, 4)] {
            assert_eq!(civil_from_days(days_from_civil(y, m, d)), (y, m, d));
        }
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        // Jour local système lisible pour un horodatage
        // réel, à au plus un jour du jour UTC (tout fuseau
        // terrestre), jamais un panic aux extrêmes.
        let local = local_day_number(NOW).expect("jour local lisible");
        assert!((local - utc_day(NOW)).abs() <= 1);
        let _ = local_day_number(i64::MAX);
        let _ = local_day_number(i64::MIN);
        assert_eq!(played_label(i64::MAX, NOW), None);
    }

    #[test]
    fn retrait_entree_doublons_casse_windows() {
        let mut h = History::default();
        h.touch_at(r"D:\Films\B.mkv", "B", false, NOW);
        h.touch_at(r"d:/films/a.MKV", "A doublon", false, NOW - DAY);
        h.touch_at(r"D:\Films\A.mkv", "A", false, NOW);
        // Retirer la ligne affichée enlève aussi son doublon
        // de casse/séparateurs, rien d'autre.
        let (entry, removed) = h.remove_entry(0).expect("entrée présente");
        assert_eq!(entry.title, "A");
        assert_eq!(removed, 2);
        assert_eq!(h.recents.len(), 1);
        assert_eq!(h.recents[0].title, "B");
        // Indice hors liste : aucun effet.
        assert_eq!(h.remove_entry(9), None);
        assert_eq!(h.recents.len(), 1);
    }

    #[test]
    fn effacement_total_et_confirmation_deux_temps() {
        let mut h = History::default();
        h.touch_at(r"D:\Films\A.mkv", "A", false, NOW);
        h.touch_at(r"D:\Films\B.mkv", "B", false, NOW);
        assert_eq!(h.clear(), 2);
        assert!(h.recents.is_empty());
        assert_eq!(h.clear(), 0);
        assert_eq!(History::parse(&h.serialize()), h);

        let mut confirm = ClearConfirm::new();
        // Vide : jamais armé.
        assert_eq!(confirm.press(NOW, false), ClearPress::Nothing);
        assert!(!confirm.is_armed(NOW));
        // Premier appui arme, second dans le délai confirme.
        assert_eq!(confirm.press(NOW, true), ClearPress::Armed);
        assert!(confirm.is_armed(NOW + CLEAR_CONFIRM_SECS));
        assert_eq!(confirm.press(NOW + 2, true), ClearPress::Confirmed);
        assert!(!confirm.is_armed(NOW + 2));
        // Délai écoulé : expiré, l'appui suivant ré-arme au
        // lieu d'effacer.
        assert_eq!(confirm.press(NOW, true), ClearPress::Armed);
        assert!(confirm.expired(NOW + CLEAR_CONFIRM_SECS + 1));
        assert_eq!(
            confirm.press(NOW + CLEAR_CONFIRM_SECS + 1, true),
            ClearPress::Armed
        );
        // Fermeture/changement de panneau : désarmé.
        confirm.disarm();
        assert!(!confirm.is_armed(NOW));
        assert_eq!(confirm.press(NOW, true), ClearPress::Armed);
    }

    #[test]
    fn ui_historique_gate_sans_overlay_invisible() {
        // Garde source : le mode historique est gaté sur le
        // panneau 3 côté Rust, et chaque zone cliquable
        // historique exige panneau 3 + mode dans l'UI :
        // fermé ou autre panneau, rien d'invisible n'avale
        // les clics (leçon overlay invisible du delogo).
        let ui = include_str!("../ui/app.slint").replace("\r\n", "\n");
        let main = include_str!("main.rs").replace("\r\n", "\n");
        assert!(ui.contains("in-out property <bool> history-mode: false;"));
        assert!(ui.contains("in-out property <bool> history-clear-armed: false;"));
        assert!(ui.contains("callback history-remove(int);"));
        assert!(ui.contains("callback history-clear();"));
        assert!(ui.contains("if root.history-mode && !item.header: Rectangle {"));
        assert!(ui.contains(
            "enabled: root.open && root.panel-id == 3 && root.history-mode && (pi-touch.has-hover || hist-rm-touch.has-hover);"
        ));
        assert!(ui.contains("clicked => { root.history-remove(i); }"));
        assert!(ui.contains("height: root.history-mode ? root.panel-footer2-h : 0px;"));
        assert!(ui.contains(
            "enabled: root.open && root.panel-id == 3 && root.history-mode\n                        && root.history-count > 0;"
        ));
        // Recherche historique : champ gaté panneau 3,
        // callback dédié, aucun champ invisible actif.
        assert!(ui.contains("callback history-query-changed(string);"));
        assert!(ui.contains(
            "enabled: root.open && root.panel-id == 3 && root.history-mode;"
        ));
        assert!(ui.contains("clicked => { root.history-clear(); }"));
        assert!(ui.contains("root.history-clear-armed ? \"Confirmer l’effacement ?\" : \"Tout effacer\""));
        // Côté Rust : mode posé depuis le panneau réel,
        // callbacks refusés hors panneau 3, désarmement à
        // la fermeture/changement de panneau.
        assert!(main.contains("app.set_history_mode(panels.settings_panel == 3);"));
        assert!(main.contains("if app.get_settings_panel() != 3"));
        assert!(main.contains("!history_window_open.get()"));
        assert!(main.contains("history_clear_confirm.get().disarm()")
            || main.contains("confirm.disarm()"));
        // Groupes dossier/site : basculeur gaté, callback
        // dédié, réglage unique persisté des deux côtés.
        assert!(ui.contains("callback history-grouping(bool);"));
        assert!(ui.contains("clicked => { root.history-grouping(true); }"));
        assert!(ui.contains("accessible-item-selected: root.history-group-folder;"));
        assert!(main.contains("app.on_history_grouping"));
        assert!(main.contains("interface.history_grouping"));
        // Sélection clavier sidebar : ligne monochrome,
        // Narrator sélectionnée (en-têtes jamais), ligne
        // publiée par Rust et défilement instantané ;
        // clavier gaté panneau 3 + mode, Entrée/Suppr par
        // les callbacks du clic, menu Lecture pour ouvrir
        // le panneau (sinon inatteignable).
        assert!(ui.contains(
            "in-out property <int> history-selected-row: -1;"));
        assert!(ui.contains(
            "root.history-mode && item.selected ? Palette.accent-soft-35"));
        assert!(ui.contains(
            "accessible-item-selectable:\n                            (root.playlist-mode && !item.header)\n                            || (root.history-mode && !item.header);"));
        assert!(ui.contains("changed history-selected-row => {"));
        assert!(ui.contains(
            "accessible-expandable: (root.history-mode"));
        assert!(main.contains("item.expanded = !collapsed;"));
        assert!(main.contains("HistorySelection"));
        assert!(main.contains("app.set_history_selected_row"));
        assert!(main.contains(
            "app.get_panel_focus() == 3"));
        assert!(main.contains("app.invoke_panel_item(3, row as i32)"));
        assert!(main.contains(
            "app.invoke_history_remove(row as i32)"));
        assert!(main.contains("\"lecture.panneau_historique\""));
        assert!(main.contains("toggle_panel(&app, 3, 0);"));
        // Recherche focalisée préservée : Entrée/Échap du
        // champ rendent le focus, aucune interception des
        // flèches d'édition dans le champ.
        assert!(ui.contains(
            "history-search := TextInput {"));
    }

    fn header(key: &str, label: &str, count: usize, collapsed: bool) -> HistoryRow {
        HistoryRow::Header {
            key: key.into(), label: label.into(), count, collapsed,
        }
    }

    fn recent(path: &str, title: &str, played_at: i64) -> Recent {
        Recent {
            path: path.into(),
            title: title.into(),
            position_s: 0.0,
            duration_s: 0.0,
            audio_only: false,
            played_at,
        }
    }

    #[test]
    fn progression_duree_inconnue_jamais_division_par_zero() {
        let mut r = recent(r"D:\Films\A.mkv", "A", NOW);
        r.position_s = 42.0;
        for duration in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            r.duration_s = duration;
            assert_eq!(r.progress(), 0.0, "durée {duration}");
            assert_eq!(r.progress_label(), "0 %");
            assert!(r.resume_at().is_none());
        }
        r.duration_s = 100.0;
        r.position_s = f64::NAN;
        assert_eq!(r.progress(), 0.0);
        r.position_s = 250.0;
        assert_eq!(r.progress(), 1.0);
    }

    #[test]
    fn accueil_selection_clavier_bornee_et_par_identite() {
        let recents = vec![
            recent(r"D:\Films\A.mkv", "A", NOW),
            recent(r"D:\Films\B.mkv", "B", NOW),
            recent(r"D:\Films\C.mkv", "C", NOW),
        ];
        let mut sel = HomeSelection::default();
        // Sans sélection : Bas = premier, Haut = dernier.
        assert!(sel.move_by(&recents, 1));
        assert_eq!(sel.index(&recents), Some(0));
        assert!(sel.move_by(&recents, 1));
        assert_eq!(sel.index(&recents), Some(1));
        // Borné en bas, pas de bouclage, pas de faux vrai.
        assert!(sel.move_by(&recents, 5));
        assert_eq!(sel.index(&recents), Some(2));
        assert!(!sel.move_by(&recents, 1));
        assert!(!sel.move_by(&recents, 0));
        // Réordonnancement : même film, nouvel indice,
        // casse/séparateurs façon Windows compris.
        let reordered = vec![
            recent(r"d:/films/b.mkv", "B", NOW),
            recent(r"D:\Films\C.mkv", "C", NOW),
            recent(r"D:\Films\A.mkv", "A", NOW),
        ];
        assert_eq!(sel.index(&reordered), Some(1));
        // Retrait du sélectionné : le voisin prend la place.
        let after = vec![reordered[0].clone(), reordered[2].clone()];
        assert_eq!(sel.reconcile_after_removal(&after, 1), Some(1));
        assert_eq!(after[1].title, "A");
        // Liste vide : sélection effacée, aucun panic.
        assert_eq!(sel.reconcile_after_removal(&[], 0), None);
        assert!(!sel.move_by(&[], 1));
        let mut sel = HomeSelection::default();
        assert!(sel.move_by(&recents, -1));
        assert_eq!(sel.index(&recents), Some(2));
        assert!(!sel.select(&recents, 9));
    }

    #[test]
    fn sidebar_historique_selection_visible_bornee_et_page() {
        // Groupes Aujourd'hui (A, B), Hier (C), Sans date
        // (flux) : les en-têtes sont sautés, l'ordre est
        // celui de l'affichage, pas celui des indices.
        let recents = vec![
            recent(r"D:\Films\A.mkv", "A", NOW),
            recent(r"D:\Films\B.mkv", "B", NOW),
            recent(r"D:\Films\C.mkv", "C", NOW - DAY),
            recent("https://exemple.test/flux.m3u8", "Flux", 0),
        ];
        let rows = history_rows(
            &recents, "", NOW, &[], HistoryGrouping::Date, false);
        // Lignes : en-tête, A, B, en-tête, C, en-tête, flux.
        assert_eq!(rows.len(), 7);
        let mut sel = HistorySelection::default();
        // Sans sélection : Bas = première visible, puis
        // en-tête sauté entre B et C.
        assert!(sel.move_by(&recents, &rows, 1));
        assert_eq!(sel.display_row(&recents, &rows), Some(1));
        assert!(sel.move_by(&recents, &rows, 1));
        assert_eq!(sel.display_row(&recents, &rows), Some(2));
        assert!(sel.move_by(&recents, &rows, 1));
        assert_eq!(sel.display_row(&recents, &rows), Some(4));
        assert_eq!(sel.entry_index(&recents, &rows), Some(2));
        // Page bornée sur le flux, pas de bouclage, pas de
        // faux vrai à la borne ni sur delta nul.
        assert!(sel.move_by(
            &recents, &rows, PAGE_STEP_FALLBACK));
        assert_eq!(sel.display_row(&recents, &rows), Some(6));
        assert!(!sel.move_by(&recents, &rows, 1));
        assert!(!sel.move_by(&recents, &rows, 0));
        // Début/Fin et PageHaut borné en haut.
        assert!(sel.select_edge(&recents, &rows, false));
        assert_eq!(sel.display_row(&recents, &rows), Some(1));
        assert!(!sel.move_by(&recents, &rows, -1));
        assert!(sel.select_edge(&recents, &rows, true));
        assert_eq!(sel.display_row(&recents, &rows), Some(6));
        assert!(sel.move_by(
            &recents, &rows, -PAGE_STEP_FALLBACK));
        assert_eq!(sel.display_row(&recents, &rows), Some(1));
        // Sans sélection : Haut = dernière visible.
        let mut sel = HistorySelection::default();
        assert!(sel.move_by(&recents, &rows, -1));
        assert_eq!(sel.display_row(&recents, &rows), Some(6));
        // Clic sur un en-tête ou hors liste : refus, la
        // sélection ne bouge pas. Clic sur une entrée :
        // sélectionnée.
        assert!(!sel.select_display_row(&recents, &rows, 0));
        assert!(!sel.select_display_row(&recents, &rows, 99));
        assert_eq!(sel.display_row(&recents, &rows), Some(6));
        assert!(sel.select_display_row(&recents, &rows, 2));
        assert_eq!(sel.entry_index(&recents, &rows), Some(1));
    }

    #[test]
    fn pas_page_visible_reelle_borne_et_repli() {
        // Page visible réelle : lignes entières qui
        // tiennent dans la zone défilante, arrondi bas.
        // Fenêtre historique séparée (entrée 38) : 600 px
        // visibles = 15 entrées, pas l'ancien fixe 5.
        assert_eq!(page_step(600.0, HISTORY_WINDOW_ENTRY_H), 15);
        assert_eq!(page_step(570.0, HISTORY_WINDOW_ENTRY_H), 15);
        assert_eq!(page_step(569.0, HISTORY_WINDOW_ENTRY_H), 14);
        // Sidebar historique : pas de ligne 36, compact 29.
        assert_eq!(page_step(720.0, 36.0), 20);
        assert_eq!(page_step(720.0, 29.0), 24);
        // Récents accueil : ligne 32.
        assert_eq!(page_step(1180.0, HOME_RECENT_CARD_PITCH), 4);
        // Zone plus petite qu'une ligne : au moins 1,
        // jamais un Page sans effet.
        assert_eq!(page_step(20.0, HISTORY_WINDOW_ENTRY_H), 1);
        assert_eq!(page_step(1.0, 32.0), 1);
        // Hauteur inconnue ou absurde : repli 5, jamais
        // nul, négatif ou géant.
        for (viewport, row) in [
            (0.0, 38.0),
            (-100.0, 38.0),
            (f32::NAN, 38.0),
            (f32::INFINITY, 38.0),
            (600.0, 0.0),
            (600.0, -38.0),
            (600.0, f32::NAN),
            (600.0, f32::INFINITY),
        ] {
            assert_eq!(
                page_step(viewport, row), PAGE_STEP_FALLBACK,
                "repli pour {viewport}/{row}");
        }
        // Plafond raisonnable même fenêtre immense ou
        // rapport absurde qui déborde.
        assert_eq!(page_step(100_000.0, 10.0), PAGE_STEP_MAX);
        assert_eq!(page_step(1.0e38, 1.0e-38), PAGE_STEP_MAX);
        // Le pas calculé déplace vraiment la sélection
        // d'une page d'entrées visibles, identité gardée,
        // et PageHaut revient exactement au départ.
        let recents: Vec<Recent> = (0..30)
            .map(|i| recent(
                &format!(r"D:\Films\F{i:02}.mkv"), "F", NOW))
            .collect();
        let rows: Vec<HistoryRow> = (0..30)
            .map(|index| HistoryRow::Entry { index })
            .collect();
        let mut sel = HistorySelection::default();
        assert!(sel.select_display_row(&recents, &rows, 0));
        let step = page_step(380.0, HISTORY_WINDOW_ENTRY_H);
        assert_eq!(step, 10);
        assert!(sel.move_by(&recents, &rows, step));
        assert_eq!(sel.entry_index(&recents, &rows), Some(10));
        assert!(sel.move_by(&recents, &rows, -step));
        assert_eq!(sel.entry_index(&recents, &rows), Some(0));
        // Même pas côté accueil : sélection par identité
        // déplacée d'une page de récents visibles.
        let mut home = HomeSelection::default();
        assert!(home.select(&recents, 0));
        assert!(home.move_by(
            &recents, page_step(2460.0, HOME_RECENT_CARD_PITCH)));
        assert_eq!(home.index(&recents), Some(10));
    }

    #[test]
    fn sidebar_historique_selection_disparue_retiree() {
        let recents = vec![
            recent(r"D:\Films\A.mkv", "A", NOW),
            recent(r"D:\Films\B.mkv", "B", NOW),
            recent(r"D:\Films\Café.mkv", "Café", NOW - DAY),
        ];
        let rows = history_rows(
            &recents, "", NOW, &[], HistoryGrouping::Date, false);
        let mut sel = HistorySelection::default();
        assert!(sel.select_display_row(&recents, &rows, 2));
        // Recherche qui garde B visible (accents/casse
        // pliés) : même film, nouvelle ligne.
        let found = history_rows(
            &recents, "b.mkv", NOW, &[],
            HistoryGrouping::Date, false);
        assert_eq!(sel.reconcile(&recents, &found), Some(1));
        // Recherche qui exclut B : sélection retirée,
        // jamais déplacée sur Café.
        let other = history_rows(
            &recents, "cafe", NOW, &[],
            HistoryGrouping::Date, false);
        assert_eq!(sel.reconcile(&recents, &other), None);
        assert_eq!(sel.display_row(&recents, &rows), None);
        // Repli du groupe de la sélection : retirée aussi,
        // et Bas repart de la première encore visible.
        assert!(sel.select_display_row(&recents, &rows, 2));
        let collapsed = history_rows(
            &recents, "", NOW, &["date:today".to_string()],
            HistoryGrouping::Date, false);
        assert_eq!(sel.reconcile(&recents, &collapsed), None);
        assert!(sel.move_by(&recents, &collapsed, 1));
        // Seule Café reste visible, sous son en-tête.
        assert_eq!(sel.entry_index(&recents, &collapsed), Some(2));
        // Tout replié : aucun mouvement, sélection retirée.
        let all_collapsed = history_rows(
            &recents, "", NOW,
            &["date:today".to_string(),
              "date:yesterday".to_string()],
            HistoryGrouping::Date, false);
        assert!(!sel.move_by(&recents, &all_collapsed, 1));
        assert_eq!(sel.reconcile(&recents, &all_collapsed), None);
        assert!(!sel.select_edge(&recents, &all_collapsed, true));
        // Vide et recherche sans résultat : rien, aucun
        // panic.
        assert!(!sel.move_by(&[], &[], 1));
        let none = history_rows(
            &recents, "introuvable", NOW, &[],
            HistoryGrouping::Date, false);
        assert!(none.is_empty());
        assert!(!sel.move_by(&recents, &none, -1));
        // Regroupement par dossier qui garde l'entrée
        // visible : identité suivie, casse/séparateurs
        // Windows compris après réordonnancement.
        assert!(sel.select_display_row(&recents, &rows, 1));
        let reordered = vec![
            recent(r"d:/films/b.mkv", "B", NOW),
            recent(r"D:\Films\Café.mkv", "Café", NOW - DAY),
            recent(r"D:\Films\A.mkv", "A", NOW),
        ];
        let by_folder = history_rows(
            &reordered, "", NOW, &[],
            HistoryGrouping::FolderSite, false);
        let row = sel.reconcile(&reordered, &by_folder)
            .expect("A encore visible par dossier");
        assert_eq!(
            sel.entry_index(&reordered, &by_folder), Some(2));
        assert!(matches!(
            by_folder[row], HistoryRow::Entry { index: 2 }));
    }

    #[test]
    fn sidebar_historique_retrait_voisin_visible() {
        let recents = vec![
            recent(r"D:\Films\A.mkv", "A", NOW),
            recent(r"D:\Films\B.mkv", "B", NOW),
            recent(r"D:\Films\C.mkv", "C", NOW - DAY),
        ];
        let rows = history_rows(
            &recents, "", NOW, &[], HistoryGrouping::Date, false);
        // Retrait de B sélectionnée (ligne 2) : C, la
        // suivante visible, prend la sélection malgré
        // l'en-tête Hier entre les deux.
        let mut sel = HistorySelection::default();
        assert!(sel.select_display_row(&recents, &rows, 2));
        let after = vec![recents[0].clone(), recents[2].clone()];
        let after_rows = history_rows(
            &after, "", NOW, &[], HistoryGrouping::Date, false);
        assert_eq!(sel.reconcile(&after, &after_rows), None);
        let row = sel.reconcile_after_removal(
            &after, &after_rows, 2, true)
            .expect("voisin visible");
        assert_eq!(after_rows[row], HistoryRow::Entry { index: 1 });
        assert_eq!(after[1].title, "C");
        // Retrait de la dernière visible sélectionnée :
        // repli sur la précédente visible.
        let mut sel = HistorySelection::default();
        assert!(sel.select_edge(&recents, &rows, true));
        let after = vec![recents[0].clone(), recents[1].clone()];
        let after_rows = history_rows(
            &after, "", NOW, &[], HistoryGrouping::Date, false);
        let row = sel.reconcile_after_removal(
            &after, &after_rows, 4, true)
            .expect("précédente visible");
        assert_eq!(after_rows[row], HistoryRow::Entry { index: 1 });
        // Retrait d'une autre ligne : sélection intacte,
        // et sans sélection aucune n'est inventée.
        let mut sel = HistorySelection::default();
        assert!(sel.select_display_row(&recents, &rows, 1));
        let after = vec![recents[0].clone(), recents[2].clone()];
        let after_rows = history_rows(
            &after, "", NOW, &[], HistoryGrouping::Date, false);
        assert_eq!(
            sel.reconcile_after_removal(
                &after, &after_rows, 2, false),
            Some(1));
        let mut sel = HistorySelection::default();
        assert_eq!(
            sel.reconcile_after_removal(
                &after, &after_rows, 2, false),
            None);
        // Retrait de la seule entrée : plus de sélection.
        let single = vec![recents[0].clone()];
        let single_rows = history_rows(
            &single, "", NOW, &[], HistoryGrouping::Date, false);
        assert!(sel.select_display_row(&single, &single_rows, 1));
        assert_eq!(
            sel.reconcile_after_removal(&[], &[], 1, true),
            None);
        // Carte périmée (indice hors liste) : ignorée,
        // le déplacement atteint les entrées valides.
        let stale = vec![
            HistoryRow::Entry { index: 99 },
            HistoryRow::Entry { index: 0 },
        ];
        assert!(sel.move_by(&recents, &stale, 1));
        assert_eq!(sel.display_row(&recents, &stale), Some(1));
    }

    #[test]
    fn accueil_recent_nature_et_detail_honnetes() {
        let mut audio = recent(r"D:\Musique\Zelda.mp3", "Zelda", NOW);
        audio.audio_only = true;
        assert_eq!(HomeRecentKind::of(&audio), HomeRecentKind::Audio);
        let mut stream = recent("https://exemple.test/film.mp3", "Flux", NOW);
        stream.audio_only = true;
        assert_eq!(HomeRecentKind::of(&stream), HomeRecentKind::Stream);
        let film = recent(r"D:\Films\A.mkv", "A", 0);
        assert_eq!(HomeRecentKind::of(&film), HomeRecentKind::Video);
        // Ni reprise ni date : détail vide, rien d'inventé.
        assert_eq!(home_recent_detail(&film, NOW, false), "");
        // Date connue sans reprise : la date.
        let dated = recent(r"D:\Films\A.mkv", "A", NOW);
        assert_eq!(home_recent_detail(&dated, NOW, false), "aujourd'hui");
        // Reprise réelle : la progression prime.
        let mut mid = dated.clone();
        mid.position_s = 420.0;
        mid.duration_s = 1000.0;
        assert_eq!(home_recent_detail(&mid, NOW, false), "42 %");
    }

    #[test]
    fn accueil_recherche_et_filtres_nature() {
        let mut audio = recent(r"D:\Musique\Zelda.mp3", "Zelda", NOW);
        audio.audio_only = true;
        let film = recent(r"D:\Films\Clayface.mkv", "Clayface", NOW);
        let stream = recent("https://exemple.test/chaine.m3u8", "Chaîne", NOW);
        let recents = vec![film, audio, stream];
        let titles = vec!["Clayface 2026".into(),
                          "Gerudo Valley Zelda".into(),
                          "Chaîne ciné".into()];
        // Tous sans requête : ordre et indices inchangés.
        assert_eq!(home_visible_indices(&recents, &titles, "  ", HomeFilter::All),
                   vec![0, 1, 2]);
        // Vidéos : film + flux, jamais l'audio.
        assert_eq!(home_visible_indices(&recents, &titles, "", HomeFilter::Video),
                   vec![0, 2]);
        assert_eq!(home_visible_indices(&recents, &titles, "", HomeFilter::Audio),
                   vec![1]);
        // Recherche accents/casse pliés, chaque mot requis,
        // cumulée au filtre.
        assert_eq!(home_visible_indices(&recents, &titles, "chaine CINE", HomeFilter::All),
                   vec![2]);
        assert_eq!(home_visible_indices(&recents, &titles, "zelda", HomeFilter::Video),
                   Vec::<usize>::new());
        // Flux purement audio : filtre Audio, pas Vidéos.
        let mut radio = recent("https://exemple.test/radio.mp3", "Radio", NOW);
        radio.audio_only = true;
        let recents2 = vec![radio];
        let titles2 = vec!["Radio".into()];
        assert_eq!(home_visible_indices(&recents2, &titles2, "", HomeFilter::Audio),
                   vec![0]);
        assert_eq!(home_visible_indices(&recents2, &titles2, "", HomeFilter::Video),
                   Vec::<usize>::new());
        assert_eq!(HomeFilter::from_code(9), HomeFilter::All);
        // Compteur seulement si filtre actif, borné.
        assert_eq!(home_results_labels(2, 3, false, false), None);
        assert_eq!(home_results_labels(9, 3, true, false),
                   Some(("3/3".into(), "3 résultats sur 3".into())));
        assert_eq!(home_results_labels(1, 3, true, true),
                   Some(("1/3".into(), "1 result out of 3".into())));
        // Navigation maquette : Bibliothèque = dossier,
        // Récents/Voir tout = date, reste refusé.
        assert_eq!(home_nav_grouping(1), Some(true));
        assert_eq!(home_nav_grouping(2), Some(false));
        assert_eq!(home_nav_grouping(0), None);
        assert_eq!(home_nav_grouping(9), None);
    }

    #[test]
    fn accueil_doublons_de_titre_distinguables() {
        // Deux Clayface 2026 (capture Redouane 22 déc.) :
        // la variante du fichier distingue, le titre
        // unique voisin garde son détail inchangé.
        let mut a = recent(
            r"D:\dev\multimedia\Clayface.2026.MULTi.VFF.1080p.WEBRip.AV1.mkv",
            "Clayface", NOW);
        a.position_s = 810.0; a.duration_s = 1000.0;
        let mut b = recent(
            r"D:\Films\Clayface.2026.VOSTFR.720p.BluRay.x264.mkv",
            "Clayface", NOW);
        b.position_s = 180.0; b.duration_s = 1000.0;
        let mut c = recent(r"D:\Films\Spider-Man.2026.1080p.WEBRip.mkv", "Spider", NOW);
        c.position_s = 80.0; c.duration_s = 1000.0;
        let titles = vec!["Clayface 2026".into(), "Clayface 2026".into(),
                          "Spider-Man 2026".into()];
        let details = home_recent_details(&[a, b, c], &titles, NOW, false);
        assert_eq!(details[0], "MULTi 1080p WEBRip \u{b7} 81 %");
        assert_eq!(details[1], "VOSTFR 720p BluRay \u{b7} 18 %");
        assert_eq!(details[2], "8 %");
        // Même variante : la durée tranche.
        let mut d = recent(r"D:\A\Film.2024.1080p.WEBRip.mkv", "Film", NOW);
        d.duration_s = 3600.0;
        let mut e = recent(r"D:\B\Film.2024.1080p.WEBRip.mkv", "Film", NOW);
        e.duration_s = 5400.0;
        let titles = vec!["Film 2024".into(), "Film 2024".into()];
        let details = home_recent_details(&[d, e], &titles, NOW, false);
        assert_eq!(details[0], "1080p WEBRip \u{b7} 1:00:00 \u{b7} aujourd'hui");
        assert_eq!(details[1], "1080p WEBRip \u{b7} 1:30:00 \u{b7} aujourd'hui");
        // Même variante et même durée : le dossier tranche,
        // jamais le chemin entier.
        let mut f = recent(r"D:\Films\Film.2024.1080p.WEBRip.mkv", "Film", NOW);
        f.duration_s = 3600.0;
        let mut g = recent(r"D:\Séries\Film.2024.1080p.WEBRip.mkv", "Film", NOW);
        g.duration_s = 3600.0;
        let details = home_recent_details(&[f, g], &titles, NOW, false);
        assert!(details[0].contains("Films"), "{}", details[0]);
        assert!(details[1].contains("Séries"), "{}", details[1]);
        assert_ne!(details[0], details[1]);
        // Collision totale : suffixe d'occurrence.
        let mut h = recent(r"D:\Films\Film.2024.1080p.WEBRip.mkv", "Film", NOW);
        h.duration_s = 3600.0;
        let mut i2 = recent(r"E:\Films\Film.2024.1080p.WEBRip.mkv", "Film", NOW);
        i2.duration_s = 3600.0;
        let details = home_recent_details(&[h, i2], &titles, NOW, false);
        assert!(details[0].ends_with("(1)"), "{}", details[0]);
        assert!(details[1].ends_with("(2)"), "{}", details[1]);
    }

    #[test]
    fn historique_groupes_par_date_et_sans_date() {
        let recents = vec![
            recent(r"D:\Films\A.mkv", "A", NOW),
            recent(r"D:\Films\B.mkv", "B", NOW - DAY),
            recent(r"D:\Films\C.mkv", "C", NOW - 7 * DAY),
            recent(r"D:\Films\D.mkv", "D", NOW - 8 * DAY),
            recent(r"D:\Films\E.mkv", "E", 0),
            recent(r"D:\Films\F.mkv", "F", NOW + DAY),
        ];
        let rows = history_rows(&recents, "", NOW, &[], HistoryGrouping::Date, false);
        assert_eq!(
            rows,
            vec![
                header("date:today", "Aujourd'hui", 1, false),
                HistoryRow::Entry { index: 0 },
                header("date:yesterday", "Hier", 1, false),
                HistoryRow::Entry { index: 1 },
                header("date:last7", "7 derniers jours", 1, false),
                HistoryRow::Entry { index: 2 },
                header("date:earlier", "Plus tôt", 1, false),
                HistoryRow::Entry { index: 3 },
                header("date:undated", "Sans date", 2, false),
                HistoryRow::Entry { index: 4 },
                HistoryRow::Entry { index: 5 },
            ]
        );
        assert_eq!(HistoryGroup::Today.label(false), "Aujourd'hui");
        assert_eq!(HistoryGroup::Last7Days.label(true), "Last 7 days");
    }

    #[test]
    fn historique_recherche_accents_casse_chemin_et_mots() {
        let recents = vec![
            recent(r"D:\Films\Été à Paris.mkv", "Été à Paris", NOW),
            recent(r"D:\Séries\Hiver.mkv", "Hiver", NOW - DAY),
        ];
        // Accents et casse ignorés, titre ou chemin.
        let rows = history_rows(&recents, "ETE paris", NOW, &[], HistoryGrouping::Date, false);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1], HistoryRow::Entry { index: 0 });
        let rows = history_rows(&recents, "series hiver", NOW, &[], HistoryGrouping::Date, false);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1], HistoryRow::Entry { index: 1 });
        // Tous les mots exigés ; aucun résultat = aucune ligne.
        assert!(history_rows(&recents, "été hiver", NOW, &[], HistoryGrouping::Date, false).is_empty());
        assert!(history_rows(&recents, "introuvable", NOW, &[], HistoryGrouping::Date, false).is_empty());
        // Espaces seuls = pas de recherche.
        assert_eq!(history_rows(&recents, "   ", NOW, &[], HistoryGrouping::Date, false).len(), 4);
    }

    #[test]
    fn historique_groupe_replie_et_recherche_deplie() {
        let recents = vec![
            recent(r"D:\A.mkv", "A", NOW),
            recent(r"D:\B.mkv", "B", NOW - DAY),
        ];
        let rows = history_rows(
            &recents, "", NOW, &["date:yesterday".to_string()], HistoryGrouping::Date, false);
        assert_eq!(
            rows,
            vec![
                header("date:today", "Aujourd'hui", 1, false),
                HistoryRow::Entry { index: 0 },
                header("date:yesterday", "Hier", 1, true),
            ]
        );
        // Recherche : le repli ne cache jamais un résultat.
        let rows = history_rows(
            &recents, "b", NOW, &["date:yesterday".to_string()], HistoryGrouping::Date, false);
        assert_eq!(
            rows,
            vec![
                header("date:yesterday", "Hier", 1, false),
                HistoryRow::Entry { index: 1 },
            ]
        );
    }
    #[test]
    fn historique_groupes_par_dossier_et_site() {
        let recents = vec![
            recent(r"D:\Films\A.mkv", "A", NOW),
            recent("https://user:secret@videos.example:8443/x/B.mp4", "B", NOW),
            recent("d:/films/C.mkv", "C", NOW - DAY),
            recent(r"\\NAS\Partage\Séries\D.mkv", "D", NOW),
            recent(r"E:\Séries\E.mkv", "E", NOW),
            recent("F.mkv", "F", NOW),
            recent(r"C:\G.mkv", "G", NOW),
        ];
        let rows = history_rows(&recents, "", NOW, &[],
            HistoryGrouping::FolderSite, false);
        // Ordre de première apparition ; casse/séparateurs
        // Windows fusionnés ; site = hôte seul, aucun
        // identifiant ; Séries NAS et E: distincts.
        assert_eq!(rows[0], header("folder:d:/films", r"D:\Films", 2, false));
        assert_eq!(rows[1], HistoryRow::Entry { index: 0 });
        assert_eq!(rows[2], HistoryRow::Entry { index: 2 });
        assert_eq!(rows[3], header("folder:https://videos.example:8443", "https://videos.example:8443", 1, false));
        assert!(matches!(&rows[5], HistoryRow::Header { label, count: 1, .. }
            if label == r"\\NAS\Partage\Séries"));
        assert!(matches!(&rows[7], HistoryRow::Header { label, .. }
            if label == r"E:\Séries"));
        assert!(matches!(&rows[9], HistoryRow::Header { label, .. }
            if label == "Sans dossier"));
        assert!(matches!(&rows[11], HistoryRow::Header { label, .. }
            if label == r"C:\"));
        // Repli dossier : clé propre, recherche déplie,
        // repli date sans effet sur ce mode.
        let rows = history_rows(&recents, "", NOW,
            &["folder:d:/films".to_string(), "date:today".to_string()],
            HistoryGrouping::FolderSite, false);
        assert_eq!(rows[0], header("folder:d:/films", r"D:\Films", 2, true));
        assert_eq!(rows[1], header("folder:https://videos.example:8443", "https://videos.example:8443", 1, false));
        let rows = history_rows(&recents, "films c.mkv", NOW,
            &["folder:d:/films".to_string()],
            HistoryGrouping::FolderSite, false);
        assert_eq!(rows[0], header("folder:d:/films", "d:/films", 1, false));
        assert_eq!(folder_site_label("https://example.com", true), "https://example.com");
        assert_ne!(folder_site_label("http://example.com/a", true),
            folder_site_label("https://example.com/a", true));
        assert_eq!(folder_site_label("", true), "No folder");
        // Accents distincts = dossiers distincts.
        let recents = vec![
            recent(r"D:\Café\A.mkv", "A", NOW),
            recent(r"D:\Cafe\B.mkv", "B", NOW),
        ];
        let rows = history_rows(&recents, "", NOW, &[],
            HistoryGrouping::FolderSite, false);
        assert_eq!(rows.len(), 4);
    }
    #[test]
    fn recherches_recentes_plafond_dedup_et_persistance() {
        let mut searches = RecentSearches::default();
        assert!(!searches.add("   "));
        assert!(searches.add("  Été à Paris  "));
        assert!(searches.add("hiver"));
        // Même recherche, casse/accents différents : remonte
        // en tête avec la dernière frappe, pas de doublon.
        assert!(searches.add("ete a paris"));
        assert_eq!(searches.items, vec!["ete a paris", "hiver"]);
        // Déjà en tête à l'identique : aucun changement.
        assert!(!searches.add("ete a paris"));
        assert!(!searches.add("  ete   a\u{00a0}paris  "));
        for i in 0..20 {
            searches.add(&format!("recherche {i}"));
        }
        assert_eq!(searches.items.len(), MAX_RECENT_SEARCHES);
        assert_eq!(searches.items[0], "recherche 19");
        // Longueur bornée à une frontière de caractère.
        let long = "é".repeat(MAX_SEARCH_CHARS + 50);
        searches.add(&long);
        assert_eq!(searches.items[0].chars().count(), MAX_SEARCH_CHARS);
        // Aller-retour fichier échappé (tabulation, retour).
        let dir = std::env::temp_dir()
            .join("pandia-neuf-test-history-searches");
        let path = dir.join("history-searches.txt");
        let mut searches = RecentSearches::default();
        searches.add("a\tb\nc");
        searches.add("Film");
        searches.save_to(&path).unwrap();
        assert_eq!(RecentSearches::load_from(&path), searches);
        assert_ne!(
            RecentSearches::file(),
            RecentSearches::playlist_file()
        );
        assert!(RecentSearches::playlist_file()
            .ends_with("playlist-searches.txt"));
        assert_eq!(
            RecentSearches::load_from(Path::new("/inexistant/s.txt")),
            RecentSearches::default()
        );
        let _ = std::fs::remove_dir_all(&dir);
        // Relecture corrompue : ordre gardé, doublons pliés
        // et vides écartés, plafond tenu.
        let parsed = RecentSearches::parse(
            "schema=1\nÉté\n\nete\nHiver\n",
        );
        assert_eq!(parsed.items, vec!["Été", "Hiver"]);
        assert_eq!(parsed.clone().clear(), 2);
    }

    #[test]
    fn colonnes_fenetre_et_ligne_affichee() {
        let mut r = recent(r"D:\\Films\\A.mkv", "", NOW - DAY);
        r.position_s = 42.0;
        r.duration_s = 100.0;
        assert_eq!(r.media_title(), r"D:\\Films\\A.mkv");
        assert_eq!(r.progress_label(), "42 %");
        assert_eq!(r.played_column(NOW, false), "hier");
        assert_eq!(r.played_column(NOW, true), "yesterday");
        r.played_at = 0;
        assert_eq!(r.played_column(NOW, false), "\u{2014}");
        assert_eq!(played_label_with_offsets(NOW - 30 * DAY, NOW, true, 0, 0)
            .as_deref(), Some("2026-11-18"));
        // Entrée réelle → ligne affichée, en-têtes compris ;
        // entrée filtrée/repliée absente = None.
        let recents = vec![
            recent(r"D:\\A.mkv", "A", NOW),
            recent(r"D:\\B.mkv", "B", NOW - DAY),
        ];
        let rows = history_rows(&recents, "", NOW, &[],
            HistoryGrouping::Date, false);
        assert_eq!(display_row(&rows, 0), Some(1));
        assert_eq!(display_row(&rows, 1), Some(3));
        let rows = history_rows(&recents, "a", NOW, &[],
            HistoryGrouping::Date, false);
        assert_eq!(display_row(&rows, 1), None);
        // Taille fenêtre gardée, bornée, aberrante assainie.
        assert_eq!(HistoryWindowGeometry::default(),
            HistoryWindowGeometry { w: 800.0, h: 600.0, x: None, y: None });
        assert_eq!(HistoryWindowGeometry::clamped(100.0, 99999.0, None, None),
            HistoryWindowGeometry { w: 400.0, h: 2160.0, x: None, y: None });
        assert_eq!(HistoryWindowGeometry::clamped(f32::NAN, f32::INFINITY, Some(f32::NAN), Some(10.0)),
            HistoryWindowGeometry::default());
        // Schéma 1 relu sans perte, position absente.
        assert_eq!(
            HistoryWindowGeometry::parse("schema=1\n1024\t768\n"),
            HistoryWindowGeometry { w: 1024.0, h: 768.0, x: None, y: None });
        assert_eq!(HistoryWindowGeometry::parse("nimporte"),
            HistoryWindowGeometry::default());
        // Schéma 2 : position gardée, aller-retour exact,
        // coordonnées négatives (écran à gauche) comprises.
        let kept = HistoryWindowGeometry::clamped(
            1024.0, 768.0, Some(-1500.0), Some(120.0));
        assert_eq!(HistoryWindowGeometry::parse(&kept.serialize()), kept);
        assert!(kept.serialize().starts_with("schema=2\n"));
        // Position illisible ou hors bureau virtuel : taille
        // gardée, position oubliée, jamais tout rejeté.
        assert_eq!(
            HistoryWindowGeometry::parse("schema=2\n1024\t768\nimporte\t10\n"),
            HistoryWindowGeometry { w: 1024.0, h: 768.0, x: None, y: None });
        assert_eq!(
            HistoryWindowGeometry::clamped(800.0, 600.0, Some(99999.0), Some(0.0)).x,
            None);
        // Réouverture bornée : dans la zone = inchangée,
        // écran débranché (zone du plus proche) = ramenée
        // entièrement visible, plus grande que la zone =
        // coin de la zone, sans position = None.
        let on_second = HistoryWindowGeometry::clamped(
            800.0, 600.0, Some(2100.0), Some(100.0));
        assert_eq!(on_second.restore_position(1920.0, 0.0, 1920.0, 1040.0),
            Some((2100.0, 100.0)));
        assert_eq!(on_second.restore_position(0.0, 0.0, 1920.0, 1040.0),
            Some((1120.0, 100.0)));
        assert_eq!(on_second.restore_position(0.0, 0.0, 640.0, 480.0),
            Some((0.0, 0.0)));
        assert_eq!(HistoryWindowGeometry::default()
            .restore_position(0.0, 0.0, 1920.0, 1040.0), None);
        assert_eq!(on_second.restore_position(0.0, 0.0, f32::NAN, 1040.0), None);
        // Géométrie cahier §4.
        assert_eq!(
            (HISTORY_WINDOW_W, HISTORY_WINDOW_H,
             HISTORY_WINDOW_MIN_W, HISTORY_WINDOW_MIN_H),
            (800.0, 600.0, 400.0, 200.0)
        );
    }

    #[test]
    fn ui_fenetre_historique_gate() {
        // Garde source : fenêtre séparée 800×600 min
        // 400×200, colonnes Média/Progression/Lu le,
        // recherches récentes, panda détouré + bleu
        // Pandia, fermeture qui masque sans quitter.
        let ui = include_str!("../ui/app.slint")
            .replace("\r\n", "\n");
        let main = include_str!("main.rs").replace("\r\n", "\n");
        for requis in [
            "export component HistoryWindow inherits Window {",
            "preferred-width: 800px;",
            "preferred-height: 600px;",
            "min-width: 400px;",
            "min-height: 200px;",
            "\"Média\"",
            "\"Progression\"",
            "\"Lu le\"",
            "callback recent-search(string);",
            "callback record-search(string);",
            "history-recent-searches",
            "callback history-record-search(string);",
            "callback history-clear-recent-searches();",
            "Rechercher à nouveau dans l’historique : ",
            "panda_transparent.png",
            // Corbeille du fichier façon IINA §4, grisée
            // si impossible.
            "Déplacer dans la corbeille…",
            "context-trash-enabled",
        ] {
            assert!(ui.contains(requis),
                    "fenêtre historique absente : {requis}");
        }
        for requis in [
            "HistoryWindow::new()",
            "open_history_window",
            "CloseRequestResponse::HideWindow",
            "RecentSearches::load_from",
            "on_history_record_search",
            "on_history_clear_recent_searches",
            "set_history_recent_searches",
            "set_search_results(",
            "set_search_results_accessible(",
            "display_row(",
            "arm_delete_confirmation(",
            "history_trash_enabled(",
            "RowAction::Trash",
            // Position gardée bornée multi-écran, dates
            // locales : branchements réels, pas seulement
            // le modèle pur.
            "save_history_window_geometry(",
            "restore_history_window_position(",
            "work_rect_near(",
        ] {
            assert!(main.contains(requis),
                    "branchement fenêtre historique absent : {requis}");
        }
    }

    #[test]
    fn fenetre_historique_ordonnee_selection() {
        // Défilement minimal de la sélection clavier :
        // en-tête 32, entrée 38, somme au-dessus de la
        // ligne, hors liste borné sans panique.
        let rows = vec![
            header("date:0", "Aujourd'hui", 2, false),
            HistoryRow::Entry { index: 0 },
            HistoryRow::Entry { index: 1 },
            header("date:1", "Hier", 1, false),
            HistoryRow::Entry { index: 2 },
        ];
        assert_eq!(history_window_row_top(&rows, 0), 0.0);
        assert_eq!(history_window_row_top(&rows, 1), 32.0);
        assert_eq!(history_window_row_top(&rows, 3), 108.0);
        assert_eq!(history_window_row_top(&rows, 4), 140.0);
        assert_eq!(history_window_row_top(&rows, 99), 178.0);
        assert_eq!(history_window_row_top(&[], 3), 0.0);
    }

    #[test]
    fn ui_fenetre_historique_clavier_complet() {
        // Garde source : la fenêtre séparée a le même
        // clavier que la sidebar (flèches/Page/Début/Fin,
        // Maj+F10/touche Menu, menu contextuel navigable),
        // modèle de sélection unique partagé, défilement
        // minimal, recherche qui rend la main à la liste
        // sur Bas/Haut/Page, aucun geste derrière la
        // confirmation corbeille ni le menu ouvert.
        let ui = include_str!("../ui/app.slint")
            .replace("\r\n", "\n");
        let main = include_str!("main.rs").replace("\r\n", "\n");
        for requis in [
            "callback move-selection(int);",
            "callback select-edge(bool);",
            "callback context-menu-selected(length);",
            "in-out property <length> selected-top: 0px;",
            "in-out property <int> context-selected: 0;",
            "root.move-selection(1);",
            "root.move-selection(-1);",
            "root.select-edge(false);",
            "root.select-edge(true);",
            "root.context-menu-selected(root.context-anchor-y());",
            "history-flickable.content-y",
            "height: item.header ? 32px : 38px;",
            "fs.focus();",
        ] {
            assert!(ui.contains(requis),
                    "clavier fenêtre historique absent : {requis}");
        }
        for requis in [
            "history_window.on_move_selection",
            "history_window.on_select_edge",
            "history_window.on_context_menu_selected",
            "history_window_row_top(",
            "window.set_selected_top(",
            "HistorySelection",
        ] {
            assert!(main.contains(requis),
                    "branchement clavier fenêtre absent : {requis}");
        }
        // Plus aucun modèle séparé pour la fenêtre : le
        // chemin sélectionné vit dans HistorySelection.
        assert!(!main.contains("HistorySidebarSelection"));
        // Page = page visible réelle, plus jamais le pas
        // fixe 5 : hauteurs des zones défilantes publiées
        // par Slint (fenêtre, sidebar, récents accueil),
        // pas calculé par le modèle pur unique page_step
        // avec la hauteur de ligne de chaque liste, sens
        // seul côté fenêtre séparée (aucun nombre recopié
        // dans l'UI), ligne accueil 32 en accord.
        for requis in [
            "callback move-selection-page(bool);",
            "root.move-selection-page(true);",
            "root.move-selection-page(false);",
            "out property <length> list-viewport-h:\n        history-flickable.height;",
            "out property <length> panel-viewport-h:\n        settings-sidebar.viewport-h;",
            "root.width < 760px ? recent-flick.height",
            "content-width: root.has-media ? 0px",
            "width: 232px;",
        ] {
            assert!(ui.contains(requis),
                    "page visible réelle absente : {requis}");
        }
        for requis in [
            "history_window.on_move_selection_page",
            "w.get_list_viewport_h(),",
            "pandia_neuf::history::HISTORY_WINDOW_ENTRY_H",
            "app.get_panel_viewport_h()",
            "pandia_neuf::layout::panel_density(app.get_compact_interface())",
            "app.get_recent_viewport_h()",
            "pandia_neuf::layout::home_compact_layout(",
        ] {
            assert!(main.contains(requis),
                    "branchement page visible absent : {requis}");
        }
        assert!(!ui.contains("move-selection(5)"));
        assert!(!ui.contains("move-selection(-5)"));
        assert!(!main.contains("HISTORY_PAGE_STEP"));
    }
}
