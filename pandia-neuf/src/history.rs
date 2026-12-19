//! Historique / récents / reprise façon IINA (morceau 1),
//! rendu gérable (date de lecture, retrait d'une entrée,
//! effacement total confirmé). Persistance atomique séparée
//! de l'ancien Pandia, format texte échappé, corruption
//! récupérée sans crash. Le schéma 2 ajoute la date de
//! lecture ; le schéma 1 reste lu (date inconnue = 0, jamais
//! de fausse date affichée).
//!
//! Dates : secondes Unix, jours calculés en UTC. C'est une
//! approximation assumée (pas de dépendance fuseau horaire) :
//! près de minuit, « aujourd'hui »/« hier » peuvent différer
//! d'un jour de l'heure locale, sans autre conséquence.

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

/// Libellé de date de lecture, pur et testable (`now`
/// injecté) : « aujourd'hui », « hier », « il y a N jours »
/// jusqu'à 29 jours, puis « JJ/MM/AAAA » (UTC, voir en-tête).
/// `None` si la date est inconnue (0), négative, ou dans un
/// jour futur (horloge fausse / fichier corrompu : on
/// n'affiche pas de fausse date plutôt que d'inventer).
pub fn played_label(played_at: i64, now: i64) -> Option<String> {
    played_label_lang(played_at, now, false)
}

/// Même libellé, langue de l'interface (colonne « Lu le »
/// de la fenêtre historique).
pub fn played_label_lang(played_at: i64, now: i64, en: bool) -> Option<String> {
    if played_at <= 0 || now <= 0 {
        return None;
    }
    let day = |t: i64| (t as i128).div_euclid(86_400);
    let diff = day(now) - day(played_at);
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
            let (y, m, d) = civil_from_days(day(played_at));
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

/// Groupe de date du panneau Historique façon IINA
/// (cahier §4 : groupes par date, recherche nom/chemin,
/// tout développer/replier). Jours UTC comme
/// `played_label` : près de minuit, le groupe peut différer
/// d'un jour de l'heure locale, sans autre conséquence.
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
        let day = |t: i64| (t as i128).div_euclid(86_400);
        match day(now) - day(played_at) {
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

    /// Retient une recherche validée (Entrée, ouverture
    /// d'un résultat, clic sur une récente). Vide ou
    /// espaces seuls : rien. Trop longue : tronquée à
    /// une frontière de caractère, jamais rejetée en
    /// silence après coup. Renvoie vrai si la liste a
    /// changé (à sauvegarder).
    pub fn add(&mut self, query: &str) -> bool {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return false;
        }
        let kept: String =
            trimmed.chars().take(MAX_SEARCH_CHARS).collect();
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

/// Taille de la fenêtre historique gardée entre les
/// lancements (position non gardée : l'écran peut
/// changer, la fenêtre rouvre là où le système la
/// pose). Bornée au minimum cahier et à un plafond
/// large, valeurs aberrantes ramenées dans les bornes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HistoryWindowSize {
    pub w: f32,
    pub h: f32,
}

impl Default for HistoryWindowSize {
    fn default() -> Self {
        Self { w: HISTORY_WINDOW_W, h: HISTORY_WINDOW_H }
    }
}

impl HistoryWindowSize {
    pub fn clamped(w: f32, h: f32) -> Self {
        let bound = |v: f32, min: f32, max: f32, fallback: f32| {
            if v.is_finite() { v.clamp(min, max) } else { fallback }
        };
        Self {
            w: bound(w, HISTORY_WINDOW_MIN_W, 3840.0,
                     HISTORY_WINDOW_W),
            h: bound(h, HISTORY_WINDOW_MIN_H, 2160.0,
                     HISTORY_WINDOW_H),
        }
    }

    pub fn file() -> PathBuf {
        crate::settings::Settings::data_dir()
            .join("history-window.txt")
    }

    fn serialize(&self) -> String {
        format!("schema=1\n{}\t{}\n", self.w, self.h)
    }

    fn parse(text: &str) -> HistoryWindowSize {
        for line in text.lines() {
            if line.starts_with("schema=") {
                continue;
            }
            let mut fields = line.split('\t');
            if let (Some(w), Some(h)) =
                (fields.next(), fields.next())
            {
                if let (Ok(w), Ok(h)) =
                    (w.trim().parse(), h.trim().parse())
                {
                    return Self::clamped(w, h);
                }
            }
        }
        Self::default()
    }

    pub fn load_from(path: &Path) -> HistoryWindowSize {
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
        // À 30 jours, la date exacte prend le relais.
        assert_eq!(played_label(NOW - 30 * DAY, NOW).as_deref(), Some("18/11/2026"));
        // Jour bissextile, conversion civile exacte.
        assert_eq!(played_label(1_709_208_000, NOW).as_deref(), Some("29/02/2024"));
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
            "enabled: root.panel == 3 && root.history-mode && (pi-touch.has-hover || hist-rm-touch.has-hover);"
        ));
        assert!(ui.contains("clicked => { root.history-remove(i); }"));
        assert!(ui.contains("height: root.history-mode ? root.panel-footer2-h : 0px;"));
        assert!(ui.contains(
            "enabled: root.panel == 3 && root.history-mode\n                            && root.history-count > 0;"
        ));
        // Recherche historique : champ gaté panneau 3,
        // callback dédié, aucun champ invisible actif.
        assert!(ui.contains("callback history-query-changed(string);"));
        assert!(ui.contains(
            "enabled: root.panel == 3 && root.history-mode;\n                    x: 14px;"
        ));
        assert!(ui.contains("clicked => { root.history-clear(); }"));
        assert!(ui.contains("root.history-clear-armed ? \"Confirmer l’effacement ?\" : \"Tout effacer\""));
        // Côté Rust : mode posé depuis le panneau réel,
        // callbacks refusés hors panneau 3, désarmement à
        // la fermeture/changement de panneau.
        assert!(main.contains("app.set_history_mode(panel == 3);"));
        assert!(main.contains("if app.get_panel() != 3"));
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
        assert_eq!(played_label_lang(NOW - 30 * DAY, NOW, true)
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
        assert_eq!(HistoryWindowSize::default(),
            HistoryWindowSize { w: 800.0, h: 600.0 });
        assert_eq!(HistoryWindowSize::clamped(100.0, 99999.0),
            HistoryWindowSize { w: 400.0, h: 2160.0 });
        assert_eq!(HistoryWindowSize::clamped(f32::NAN, f32::INFINITY),
            HistoryWindowSize::default());
        assert_eq!(
            HistoryWindowSize::parse("schema=1\n1024\t768\n"),
            HistoryWindowSize { w: 1024.0, h: 768.0 });
        assert_eq!(HistoryWindowSize::parse("nimporte"),
            HistoryWindowSize::default());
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
            "display_row(",
            "arm_delete_confirmation(",
            "history_trash_enabled(",
            "RowAction::Trash",
        ] {
            assert!(main.contains(requis),
                    "branchement fenêtre historique absent : {requis}");
        }
    }
}
