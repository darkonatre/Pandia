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

/// Recherches récentes de la playlist : plafond et
/// longueur bornés, comme un champ de recherche natif.
/// (La sidebar historique façon Nami n'a ni recherche
/// ni fenêtre séparée : liste plate seulement.)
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
        if self.duration_s > 0.0 && self.position_s.is_finite() {
            (self.position_s / self.duration_s).clamp(0.0, 1.0) as f32
        } else {
            0.0
        }
    }
    /// Reprise seulement si on est vraiment au milieu :
    /// ni début, ni générique de fin (règle IINA reprise).
    pub fn resume_at(&self) -> Option<f64> {
        if self.position_s > 10.0
            && self.duration_s > 0.0
            && self.position_s < self.duration_s - 15.0
        {
            Some(self.position_s)
        } else {
            None
        }
    }

    /// Titre affiché de la sidebar historique : titre
    /// affiché, sinon chemin (jamais une ligne vide).
    pub fn media_title(&self) -> &str {
        if self.title.is_empty() { &self.path } else { &self.title }
    }

    /// Progression affichée : pourcentage entier, borné
    /// par `progress` (durée inconnue = 0 % honnête).
    pub fn progress_label(&self) -> String {
        format!("{:.0} %", self.progress() * 100.0)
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

/// Repli du pas de PageHaut/PageBas quand la hauteur
/// visible réelle est inconnue (zone défilante pas encore
/// mesurée, valeur absurde) : l'ancien saut fixe de 5,
/// jamais un saut nul ou géant inventé.
pub const PAGE_STEP_FALLBACK: i32 = 5;

/// Plafond du pas de page : même une fenêtre immense ne
/// saute pas plus de 100 entrées d'un coup, la sélection
/// reste retrouvable à l'œil après le saut.
pub const PAGE_STEP_MAX: i32 = 100;

/// Pas de PageHaut/PageBas = page visible réelle :
/// nombre de lignes entières qui tiennent dans la zone
/// défilante (`hauteur viewport / hauteur de ligne`,
/// arrondi bas), borné entre 1 et [`PAGE_STEP_MAX`].
/// Hauteur inconnue ou absurde (nulle, négative, NaN,
/// infinie, ligne nulle) : repli [`PAGE_STEP_FALLBACK`].
/// Sidebar historique façon Nami : la liste plate passe
/// ses hauteurs réelles (zone défilante Slint et hauteur
/// de ligne de son rendu), jamais un nombre recopié.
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

/// Sélection clavier de la sidebar historique façon
/// Nami (liste plate, 3e onglet), par identité de
/// chemin : réordonnancement qui garde l'entrée garde
/// la sélection sur le même film (casse/séparateurs
/// Windows compris, flux par adresse exacte), jamais
/// sur un indice périmé. Les lignes affichées sont les
/// indices réels dans `recents`, dans l'ordre montré.
/// Si la sélection disparaît (retrait ailleurs, tout
/// effacer), `reconcile` la retire plutôt que de la
/// déplacer en silence sur un autre film ; seul le
/// retrait de la ligne sélectionnée elle-même passe au
/// voisin visible (`reconcile_after_removal`), pour
/// enchaîner les Suppr.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HistorySelection {
    path: Option<String>,
}

impl HistorySelection {
    /// Entrées visibles, dans l'ordre d'affichage :
    /// (ligne affichée, indice réel dans `recents`).
    /// Indice hors liste (carte périmée) : jamais
    /// sélectionnable, jamais un blocage du déplacement
    /// vers les entrées valides.
    fn visible(
        recents: &[Recent],
        rows: &[usize],
    ) -> Vec<(usize, usize)> {
        rows.iter()
            .enumerate()
            .filter_map(|(row, index)| {
                (*index < recents.len()).then_some((row, *index))
            })
            .collect()
    }

    /// Ligne affichée de la sélection, si elle est encore
    /// visible. Doublons du même chemin : la première
    /// occurrence visible porte la sélection (identité
    /// par chemin ; le retrait enlève de toute façon les
    /// doublons ensemble).
    pub fn display_row(
        &self,
        recents: &[Recent],
        rows: &[usize],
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
        rows: &[usize],
    ) -> Option<usize> {
        let row = self.display_row(recents, rows)?;
        rows.get(row).copied()
    }

    fn select_visible(
        &mut self,
        recents: &[Recent],
        rows: &[usize],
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
    /// droit) : ligne hors liste = refus, la sélection
    /// actuelle ne bouge pas.
    pub fn select_display_row(
        &mut self,
        recents: &[Recent],
        rows: &[usize],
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
    /// comme une liste native. Aucune entrée visible :
    /// aucun mouvement, sélection retirée au passage.
    pub fn move_by(
        &mut self,
        recents: &[Recent],
        rows: &[usize],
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
        rows: &[usize],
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
    /// republication des lignes : sélection encore
    /// visible = sa ligne affichée ; disparue (retrait,
    /// effacement) = sélection retirée, jamais déplacée
    /// en silence.
    pub fn reconcile(
        &mut self,
        recents: &[Recent],
        rows: &[usize],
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
    /// bouge pas. `was_selected` faux (retrait d'une
    /// autre ligne au survol) : aucune sélection
    /// inventée. Renvoie la ligne affichée finale.
    pub fn reconcile_after_removal(
        &mut self,
        recents: &[Recent],
        rows: &[usize],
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

/// Recherches récentes persistées de la playlist :
/// plus récente d'abord, dédoublonnées casse/accents
/// ignorés (la dernière frappe gagne), plafond strict.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecentSearches {
    pub items: Vec<String>,
}

impl RecentSearches {
    /// Fichier des recherches récentes playlist.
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
    fn ui_historique_sidebar_nami_sans_fenetre() {
        // Garde source règle n°1 Nami : historique en
        // sidebar plate seulement (3e onglet), compteur
        // et corbeille tout-effacer en en-tête, aucune
        // fenêtre séparée, recherche ni regroupement.
        let ui = include_str!("../ui/app.slint").replace("\r\n", "\n");
        let main = include_str!("main.rs").replace("\r\n", "\n");
        assert!(ui.contains("in-out property <bool> history-mode: false;"));
        assert!(ui.contains("callback history-remove(int);"));
        assert!(ui.contains("callback history-clear();"));
        assert!(ui.contains("clicked => { root.history-clear(); }"));
        assert!(ui.contains("kind: 19;"));
        assert!(ui.contains(
            "in-out property <int> history-selected-row: -1;"));
        assert!(ui.contains("changed history-selected-row => {"));
        for absent in [
            concat!("History", "Window"),
            concat!("history-", "window"),
            concat!("history-", "query"),
            concat!("history-", "grouping"),
            concat!("history-", "recent-searches"),
            concat!("history-", "expand-all"),
        ] {
            assert!(!ui.contains(absent),
                "fenêtre/recherche historique revenue : {absent}");
            assert!(!main.contains(absent),
                "fenêtre/recherche historique revenue : {absent}");
        }
        assert!(main.contains("panels.playlist_open && app.get_playlist_tab() == 2"));
        assert!(main.contains("if !history_sidebar_open(&app)"));
        assert!(main.contains("HistorySelection"));
        assert!(main.contains("app.set_history_selected_row"));
        assert!(main.contains(
            "app.invoke_history_remove(row as i32)"));
        // État vide Reprendre supprimé (absent de Nami) :
        // historique et reprise de position restent.
        for absent in [
            concat!("Home", "Recent"),
            concat!("home_", "thumbnails"),
        ] {
            assert!(!ui.contains(absent));
            assert!(!main.contains(absent));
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
    fn sidebar_historique_selection_plate_bornee_et_page() {
        let recents = vec![
            recent(r"D:\Films\A.mkv", "A", NOW),
            recent(r"D:\Films\B.mkv", "B", NOW),
            recent(r"D:\Films\C.mkv", "C", NOW - DAY),
            recent("https://exemple.test/flux.m3u8", "Flux", 0),
        ];
        let rows: Vec<usize> = (0..recents.len()).collect();
        let mut sel = HistorySelection::default();
        assert!(sel.move_by(&recents, &rows, 1));
        assert_eq!(sel.display_row(&recents, &rows), Some(0));
        assert!(sel.move_by(&recents, &rows, 1));
        assert_eq!(sel.entry_index(&recents, &rows), Some(1));
        assert!(sel.move_by(&recents, &rows, PAGE_STEP_FALLBACK));
        assert_eq!(sel.display_row(&recents, &rows), Some(3));
        assert!(!sel.move_by(&recents, &rows, 1));
        assert!(!sel.move_by(&recents, &rows, 0));
        assert!(sel.select_edge(&recents, &rows, false));
        assert_eq!(sel.display_row(&recents, &rows), Some(0));
        assert!(!sel.move_by(&recents, &rows, -1));
        assert!(sel.select_edge(&recents, &rows, true));
        assert!(sel.move_by(&recents, &rows, -PAGE_STEP_FALLBACK));
        assert_eq!(sel.display_row(&recents, &rows), Some(0));
        // Sans sélection : Haut = dernière visible.
        let mut sel = HistorySelection::default();
        assert!(sel.move_by(&recents, &rows, -1));
        assert_eq!(sel.display_row(&recents, &rows), Some(3));
        // Hors liste : refus, sélection inchangée.
        assert!(!sel.select_display_row(&recents, &rows, 99));
        assert_eq!(sel.display_row(&recents, &rows), Some(3));
        assert!(sel.select_display_row(&recents, &rows, 1));
        assert_eq!(sel.entry_index(&recents, &rows), Some(1));
    }

    #[test]
    fn pas_page_visible_reelle_borne_et_repli() {
        assert_eq!(page_step(720.0, 36.0), 20);
        assert_eq!(page_step(720.0, 29.0), 24);
        assert_eq!(page_step(20.0, 38.0), 1);
        assert_eq!(page_step(1.0, 32.0), 1);
        for (viewport, row) in [
            (0.0, 38.0), (-100.0, 38.0), (f32::NAN, 38.0),
            (f32::INFINITY, 38.0), (600.0, 0.0),
            (600.0, -38.0), (600.0, f32::NAN),
            (600.0, f32::INFINITY),
        ] {
            assert_eq!(
                page_step(viewport, row), PAGE_STEP_FALLBACK,
                "repli pour {viewport}/{row}");
        }
        assert_eq!(page_step(100_000.0, 10.0), PAGE_STEP_MAX);
        assert_eq!(page_step(1.0e38, 1.0e-38), PAGE_STEP_MAX);
        let recents: Vec<Recent> = (0..30)
            .map(|i| recent(
                &format!(r"D:\Films\F{i:02}.mkv"), "F", NOW))
            .collect();
        let rows: Vec<usize> = (0..30).collect();
        let mut sel = HistorySelection::default();
        assert!(sel.select_display_row(&recents, &rows, 0));
        let step = page_step(360.0, 36.0);
        assert_eq!(step, 10);
        assert!(sel.move_by(&recents, &rows, step));
        assert_eq!(sel.entry_index(&recents, &rows), Some(10));
        assert!(sel.move_by(&recents, &rows, -step));
        assert_eq!(sel.entry_index(&recents, &rows), Some(0));
    }

    #[test]
    fn sidebar_historique_selection_disparue_retiree() {
        let recents = vec![
            recent(r"D:\Films\A.mkv", "A", NOW),
            recent(r"D:\Films\B.mkv", "B", NOW),
            recent(r"D:\Films\Café.mkv", "Café", NOW - DAY),
        ];
        let rows: Vec<usize> = (0..3).collect();
        let mut sel = HistorySelection::default();
        assert!(sel.select_display_row(&recents, &rows, 1));
        // Réordonnancement, casse/séparateurs Windows :
        // même film suivi.
        let reordered = vec![
            recent(r"d:/films/b.mkv", "B", NOW),
            recent(r"D:\Films\Café.mkv", "Café", NOW - DAY),
            recent(r"D:\Films\A.mkv", "A", NOW),
        ];
        assert_eq!(sel.reconcile(&reordered, &rows), Some(0));
        // Disparue : sélection retirée, jamais déplacée.
        let without_b = vec![recents[0].clone(), recents[2].clone()];
        let rows2: Vec<usize> = (0..2).collect();
        assert_eq!(sel.reconcile(&without_b, &rows2), None);
        assert_eq!(sel.display_row(&recents, &rows), None);
        assert!(!sel.move_by(&[], &[], 1));
        assert!(!sel.select_edge(&[], &[], true));
    }

    #[test]
    fn sidebar_historique_retrait_voisin_visible() {
        let recents = vec![
            recent(r"D:\Films\A.mkv", "A", NOW),
            recent(r"D:\Films\B.mkv", "B", NOW),
            recent(r"D:\Films\C.mkv", "C", NOW - DAY),
        ];
        let rows: Vec<usize> = (0..3).collect();
        let mut sel = HistorySelection::default();
        assert!(sel.select_display_row(&recents, &rows, 1));
        let after = vec![recents[0].clone(), recents[2].clone()];
        let after_rows: Vec<usize> = (0..2).collect();
        let row = sel.reconcile_after_removal(
            &after, &after_rows, 1, true)
            .expect("voisin visible");
        assert_eq!(after_rows[row], 1);
        assert_eq!(after[1].title, "C");
        // Dernière sélectionnée retirée : précédente.
        let mut sel = HistorySelection::default();
        assert!(sel.select_edge(&recents, &rows, true));
        let after = vec![recents[0].clone(), recents[1].clone()];
        let row = sel.reconcile_after_removal(
            &after, &after_rows, 2, true)
            .expect("précédente visible");
        assert_eq!(after_rows[row], 1);
        // Autre ligne retirée : sélection intacte ;
        // sans sélection, aucune inventée.
        let mut sel = HistorySelection::default();
        assert!(sel.select_display_row(&recents, &rows, 0));
        let after = vec![recents[0].clone(), recents[2].clone()];
        assert_eq!(
            sel.reconcile_after_removal(
                &after, &after_rows, 1, false),
            Some(0));
        let mut sel = HistorySelection::default();
        assert_eq!(
            sel.reconcile_after_removal(
                &after, &after_rows, 1, false),
            None);
        // Seule entrée retirée : plus de sélection.
        let single = vec![recents[0].clone()];
        assert!(sel.select_display_row(&single, &[0], 0));
        assert_eq!(
            sel.reconcile_after_removal(&[], &[], 0, true),
            None);
        // Carte périmée ignorée.
        let stale = vec![99usize, 0];
        assert!(sel.move_by(&recents, &stale, 1));
        assert_eq!(sel.display_row(&recents, &stale), Some(1));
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
        let path = dir.join("playlist-searches.txt");
        let mut searches = RecentSearches::default();
        searches.add("a\tb\nc");
        searches.add("Film");
        searches.save_to(&path).unwrap();
        assert_eq!(RecentSearches::load_from(&path), searches);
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

}
