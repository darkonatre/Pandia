//! Persistance des choix de pistes par fichier, façon IINA.
//!
//! Le choix explicite de l'utilisateur pour un fichier gagne
//! toujours sur les langues préférées (`alang`/`slang`) : on
//! mémorise, par chemin, la piste audio, la piste de
//! sous-titres principale et la secondaire, y compris le
//! choix explicite « aucune ». À la réouverture, la piste est
//! retrouvée par fichier externe, puis langue+titre, puis
//! titre, puis langue (rang parmi les pistes de même langue),
//! puis identifiant libmpv compatible. Si la piste mémorisée
//! a disparu du fichier, on retombe sur les langues
//! préférées, puis on ne touche à rien (défaut du fichier).
//!
//! Magasin séparé de l'historique (`track-choices.txt`) :
//! désactiver l'historique ne doit pas faire perdre les
//! choix de pistes, et vider les récents les efface aussi
//! (voir l'appelant). Écriture atomique, corruption
//! récupérée sans crash, plafond LRU.

use std::path::{Path, PathBuf};

pub const MAX_TRACK_FILES: usize = 500;
const MAX_FIELD_CHARS: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackKind {
    Audio,
    Subtitle,
    SecondarySubtitle,
}

impl TrackKind {
    /// Type libmpv dans `track-list/N/type`.
    pub fn mpv_type(self) -> &'static str {
        match self {
            TrackKind::Audio => "audio",
            TrackKind::Subtitle | TrackKind::SecondarySubtitle => "sub",
        }
    }
    /// Propriété libmpv de sélection.
    pub fn mpv_property(self) -> &'static str {
        match self {
            TrackKind::Audio => "aid",
            TrackKind::Subtitle => "sid",
            TrackKind::SecondarySubtitle => "secondary-sid",
        }
    }
}

/// Piste disponible dans le fichier ouvert (vue libmpv).
#[derive(Clone, Debug, PartialEq)]
pub struct AvailableTrack {
    pub id: i64,
    pub lang: Option<String>,
    pub title: Option<String>,
    pub external_filename: Option<String>,
    pub is_default: bool,
    pub is_forced: bool,
}

/// Piste mémorisée : assez d'identité pour la retrouver même
/// si les identifiants libmpv changent d'une ouverture à
/// l'autre (fichier remuxé, piste ajoutée…).
#[derive(Clone, Debug, PartialEq)]
pub struct SavedTrack {
    pub id: i64,
    /// Rang (0-based) parmi les pistes du même type au moment
    /// du choix ; départage les pistes de même langue.
    pub ordinal: usize,
    /// Rang parmi les pistes de même langue normalisée.
    pub lang_rank: usize,
    pub lang: Option<String>,
    pub title: Option<String>,
    pub external_filename: Option<String>,
}

impl SavedTrack {
    /// Capture avec rang parmi les pistes de même langue,
    /// pour retrouver la bonne piste homonyme après remux.
    pub fn capture(available: &[AvailableTrack], ordinal: usize) -> Option<SavedTrack> {
        let track = available.get(ordinal)?;
        let mut saved = SavedTrack::from_available(ordinal, track);
        saved.lang_rank = available[..ordinal]
            .iter()
            .filter(|t| lang_matches(track.lang.as_deref(), t.lang.as_deref()))
            .count();
        Some(saved)
    }

    /// Association en attente (menu playlist, film pas en
    /// cours) : seul le fichier externe est connu, ni
    /// langue ni titre — donc [`resolve_saved`] ne peut
    /// jamais la confondre avec une piste interne, même
    /// si le fichier externe a disparu (repli langues
    /// préférées, jamais une mauvaise piste). L'id
    /// factice `i64::MAX` est hors de portée des ids
    /// libmpv réels (petits entiers positifs) et survit
    /// à la sérialisation (`id > 0` exigé à la relecture) ;
    /// à la lecture du film, l'externe mémorisé est
    /// ré-ajouté puis retrouvé par son chemin
    /// (`apply_track_choices` côté main.rs).
    pub fn pending_external(external_filename: &str) -> SavedTrack {
        SavedTrack {
            id: i64::MAX,
            ordinal: 0,
            lang_rank: 0,
            lang: None,
            title: None,
            external_filename: clean_opt(Some(external_filename)),
        }
    }

    /// Cette piste mémorisée est-elle une association en
    /// attente (jamais encore lue dans le film) ?
    pub fn is_pending_external(&self) -> bool {
        self.id == i64::MAX && self.external_filename.is_some()
    }

    pub fn from_available(ordinal: usize, track: &AvailableTrack) -> SavedTrack {
        SavedTrack {
            id: track.id,
            ordinal,
            lang_rank: 0,
            lang: clean_opt(track.lang.as_deref()),
            title: clean_opt(track.title.as_deref()),
            external_filename: clean_opt(track.external_filename.as_deref()),
        }
    }
}

/// Choix mémorisé pour un emplacement : `None` dans
/// [`FileTrackChoices`] = jamais choisi ; `Some(None)` =
/// « aucune piste » choisi explicitement.
pub type TrackSlot = Option<Option<SavedTrack>>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FileTrackChoices {
    pub audio: TrackSlot,
    pub subtitle: TrackSlot,
    pub secondary_subtitle: TrackSlot,
}

impl FileTrackChoices {
    pub fn slot(&self, kind: TrackKind) -> &TrackSlot {
        match kind {
            TrackKind::Audio => &self.audio,
            TrackKind::Subtitle => &self.subtitle,
            TrackKind::SecondarySubtitle => &self.secondary_subtitle,
        }
    }
    fn slot_mut(&mut self, kind: TrackKind) -> &mut TrackSlot {
        match kind {
            TrackKind::Audio => &mut self.audio,
            TrackKind::Subtitle => &mut self.subtitle,
            TrackKind::SecondarySubtitle => &mut self.secondary_subtitle,
        }
    }
    fn is_empty(&self) -> bool {
        self.audio.is_none() && self.subtitle.is_none() && self.secondary_subtitle.is_none()
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrackChoices {
    /// Plus récent en tête (LRU).
    entries: Vec<(String, FileTrackChoices)>,
}

fn clean_opt(value: Option<&str>) -> Option<String> {
    let value = value?.trim();
    if value.is_empty() {
        return None;
    }
    Some(value.chars().take(MAX_FIELD_CHARS).collect())
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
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

fn slot_fields(slot: &TrackSlot, out: &mut Vec<String>) {
    match slot {
        None => out.extend(["".into(), "".into(), "".into(), "".into(), "".into(), "".into(), "".into()]),
        Some(None) => out.extend(["none".into(), "".into(), "".into(), "".into(), "".into(), "".into(), "".into()]),
        Some(Some(t)) => out.extend([
            "track".into(),
            t.id.to_string(),
            t.ordinal.to_string(),
            esc(t.lang.as_deref().unwrap_or("")),
            esc(t.title.as_deref().unwrap_or("")),
            esc(t.external_filename.as_deref().unwrap_or("")),
            t.lang_rank.to_string(),
        ]),
    }
}

/// `None` extérieur = emplacement corrompu (ligne rejetée,
/// jamais converti silencieusement en « jamais choisi »).
fn parse_slot(f: &[&str], schema2: bool) -> Option<TrackSlot> {
    match f.first().copied().unwrap_or("") {
        "" => Some(None),
        "none" => Some(Some(None)),
        "track" => {
            let id: i64 = f.get(1).and_then(|v| v.parse().ok())?;
            if id <= 0 {
                return None;
            }
            Some(Some(Some(SavedTrack {
                id,
                ordinal: f.get(2).and_then(|v| v.parse().ok())?,
                // Schéma 1 : champ absent, rang 0 (migration).
                // Schéma 2 : champ présent mais invalide = corruption.
                lang_rank: if schema2 {
                    f.get(6).and_then(|v| v.parse().ok())?
                } else { 0 },
                lang: clean_opt(Some(&unesc(f.get(3).copied().unwrap_or("")))),
                title: clean_opt(Some(&unesc(f.get(4).copied().unwrap_or("")))),
                external_filename: clean_opt(Some(&unesc(f.get(5).copied().unwrap_or("")))),
            })))
        }
        _ => None,
    }
}

/// Clé de fichier normalisée : chemins Windows insensibles
/// à la casse et au sens des barres ; URL conservées telles
/// quelles (chemin sensible à la casse côté serveur).
fn normalize_key(path: &str) -> String {
    let path = path.trim();
    let is_windows = path.contains('\\')
        || (path.len() > 2 && path.as_bytes()[1] == b':' && path.as_bytes()[2] == b'/');
    if is_windows {
        path.replace('\\', "/").to_lowercase()
    } else {
        path.to_string()
    }
}

impl TrackChoices {
    pub fn file() -> PathBuf {
        crate::settings::Settings::data_dir().join("track-choices.txt")
    }

    pub fn get(&self, path: &str) -> Option<&FileTrackChoices> {
        let key = normalize_key(path);
        self.entries.iter().find(|(p, _)| *p == key).map(|(_, c)| c)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Oublie les choix d'un fichier (mis à la corbeille) :
    /// s'il revient un jour, il repart sur les langues
    /// préférées, pas sur un choix d'une autre vie.
    /// `true` si une entrée a été retirée.
    pub fn remove(&mut self, path: &str) -> bool {
        let key = normalize_key(path);
        let before = self.entries.len();
        self.entries.retain(|(p, _)| *p != key);
        self.entries.len() != before
    }

    /// Enregistre un choix explicite et remonte le fichier
    /// en tête (LRU, plafond [`MAX_TRACK_FILES`]).
    pub fn set(&mut self, path: &str, kind: TrackKind, choice: Option<SavedTrack>) {
        if path.trim().is_empty() {
            return;
        }
        let path = &normalize_key(path);
        let mut choices = self
            .entries
            .iter()
            .find(|(p, _)| p == path)
            .map(|(_, c)| c.clone())
            .unwrap_or_default();
        *choices.slot_mut(kind) = Some(choice);
        self.entries.retain(|(p, _)| p != path);
        self.entries.insert(0, (path.to_string(), choices));
        self.entries.truncate(MAX_TRACK_FILES);
    }

    /// Retire le choix d'un emplacement (retour au
    /// comportement par défaut : langues préférées puis
    /// défaut du fichier), sans le confondre avec
    /// « aucune piste » explicite (`Some(None)`), qui
    /// reste un choix. Entrée devenue vide supprimée.
    /// `true` si un choix existait.
    pub fn clear_slot(&mut self, path: &str, kind: TrackKind) -> bool {
        let key = normalize_key(path);
        let Some(pos) = self.entries.iter().position(|(p, _)| *p == key)
        else {
            return false;
        };
        if self.entries[pos].1.slot(kind).is_none() {
            return false;
        }
        *self.entries[pos].1.slot_mut(kind) = None;
        if self.entries[pos].1.is_empty() {
            self.entries.remove(pos);
        }
        true
    }

    /// Fichier externe mémorisé pour un emplacement
    /// (association playlist, coche du menu, « mauvais
    /// sous-titre »), `None` si le choix est interne,
    /// « aucune » ou jamais fait.
    pub fn saved_external(
        &self,
        path: &str,
        kind: TrackKind,
    ) -> Option<String> {
        self.get(path)?
            .slot(kind)
            .as_ref()?
            .as_ref()?
            .external_filename
            .clone()
    }

    fn serialize(&self) -> String {
        let mut out = String::from("schema=2\n");
        for (path, choices) in &self.entries {
            let mut fields = vec![esc(path)];
            slot_fields(&choices.audio, &mut fields);
            slot_fields(&choices.subtitle, &mut fields);
            slot_fields(&choices.secondary_subtitle, &mut fields);
            out.push_str(&fields.join("\t"));
            out.push('\n');
        }
        out
    }

    fn parse(text: &str) -> TrackChoices {
        let mut store = TrackChoices::default();
        let mut rejected = 0usize;
        let schema2 = text.lines().next().is_some_and(|l| l.trim() == "schema=2");
        let width = if schema2 { 7 } else { 6 };
        for line in text.lines().skip(1) {
            let f: Vec<&str> = line.split('\t').collect();
            // chemin + 3 emplacements × champs (schéma 1 : 6,
            // schéma 2 : 7 avec rang même langue)
            if f.len() < 1 + 3 * width || f[0].is_empty() {
                rejected += 1;
                continue;
            }
            let (Some(audio), Some(subtitle), Some(secondary_subtitle)) = (
                parse_slot(&f[1..1 + width], schema2),
                parse_slot(&f[1 + width..1 + 2 * width], schema2),
                parse_slot(&f[1 + 2 * width..1 + 3 * width], schema2),
            ) else {
                rejected += 1;
                continue;
            };
            let choices = FileTrackChoices { audio, subtitle, secondary_subtitle };
            if choices.is_empty() {
                continue;
            }
            let path = normalize_key(&unesc(f[0]));
            if store.entries.iter().any(|(p, _)| *p == path) {
                continue;
            }
            store.entries.push((path, choices));
            if store.entries.len() >= MAX_TRACK_FILES {
                break;
            }
        }
        if rejected > 0 {
            eprintln!("[pandia-neuf] track-choices : {rejected} ligne(s) corrompue(s) rejetée(s)");
        }
        store
    }

    pub fn load_from(path: &Path) -> TrackChoices {
        std::fs::read_to_string(path).map(|t| Self::parse(&t)).unwrap_or_default()
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        crate::atomic_write::write_atomic(path, self.serialize().as_bytes())
    }
}

/// Normalise un titre pour comparaison : minuscules,
/// blancs réduits, ponctuation de bord retirée.
fn norm_title(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase()
}

/// Étiquette de langue comparable : nom français via la
/// table des menus (`fra`/`fr`/`fre` → « Français »),
/// sinon code de base en minuscules. `und`/`zxx` = absent.
fn norm_lang(value: &str) -> Option<String> {
    let raw = value.trim().to_ascii_lowercase().replace('_', "-");
    if raw.is_empty() || raw == "und" || raw == "zxx" {
        return None;
    }
    if let Some(label) = crate::menus::track_menu_label(Some(&raw), None) {
        // track_menu_label renvoie le code brut si inconnu ;
        // dans ce cas on garde le code de base.
        if label != raw {
            return Some(label.to_lowercase());
        }
    }
    Some(raw.split('-').next().unwrap_or(&raw).to_string())
}

fn lang_matches(saved: Option<&str>, available: Option<&str>) -> bool {
    match (saved.and_then(norm_lang), available.and_then(norm_lang)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

fn title_matches(saved: Option<&str>, available: Option<&str>) -> bool {
    match (saved, available) {
        (Some(a), Some(b)) => {
            let (a, b) = (norm_title(a), norm_title(b));
            !a.is_empty() && a == b
        }
        _ => false,
    }
}

fn external_matches(saved: &str, available: &str) -> bool {
    let norm = |s: &str| s.trim().replace('\\', "/").to_lowercase();
    let (a, b) = (norm(saved), norm(available));
    if a == b {
        return true;
    }
    let base = |s: &str| s.rsplit('/').next().unwrap_or(s).to_string();
    !base(&a).is_empty() && base(&a) == base(&b)
}

/// Retrouve la piste mémorisée parmi les pistes disponibles.
/// `None` = introuvable (repli langues préférées) ;
/// `Some(None)` = « aucune » explicite ; `Some(Some(id))` =
/// identifiant libmpv à sélectionner.
pub fn resolve_saved(saved: &TrackSlot, available: &[AvailableTrack]) -> Option<Option<i64>> {
    let saved = saved.as_ref()?;
    let Some(saved) = saved else {
        return Some(None);
    };
    // 1. Fichier externe (sous-titres/audio ajoutés).
    if let Some(ext) = &saved.external_filename {
        let hits: Vec<&AvailableTrack> = available
            .iter()
            .filter(|t| {
                t.external_filename
                    .as_deref()
                    .is_some_and(|e| external_matches(ext, e))
            })
            .collect();
        // Homonymes de dossiers différents : seul un hit
        // unique ou le chemin complet exact tranche.
        let exact = hits.iter().find(|t| {
            t.external_filename.as_deref().is_some_and(|e| {
                e.replace('\\', "/").eq_ignore_ascii_case(&ext.replace('\\', "/"))
            })
        });
        if let Some(t) = exact.copied().or_else(|| if hits.len() == 1 { hits.first().map(|t| *t) } else { None }) {
            return Some(Some(t.id));
        }
        if hits.len() > 1 {
            // Homonymes ambigus : s'abstenir (aucune piste)
            // plutôt que deviner via langue/titre.
            return Some(None);
        }
    }
    // 2. Langue + titre.
    if saved.lang.is_some() && saved.title.is_some() {
        let hits: Vec<&AvailableTrack> = available
            .iter()
            .filter(|t| {
                lang_matches(saved.lang.as_deref(), t.lang.as_deref())
                    && title_matches(saved.title.as_deref(), t.title.as_deref())
            })
            .collect();
        if let Some(t) = pick_by_ordinal(&hits, available, saved.ordinal) {
            return Some(Some(t.id));
        }
    }
    // 3. Titre seul, seulement si la langue mémorisée est
    //    absente ou inconnue des pistes actuelles : sinon un
    //    titre homonyme d'une autre langue volerait le choix.
    if saved.title.is_some() {
        let lang_known = saved.lang.is_some()
            && available.iter().any(|t| lang_matches(saved.lang.as_deref(), t.lang.as_deref()));
        let hits: Vec<&AvailableTrack> = if lang_known {
            Vec::new()
        } else {
            available
                .iter()
                .filter(|t| title_matches(saved.title.as_deref(), t.title.as_deref()))
                .collect()
        };
        if let Some(t) = pick_by_ordinal(&hits, available, saved.ordinal) {
            return Some(Some(t.id));
        }
    }
    // 4. Langue seule, rang parmi les pistes de même langue
    //    conservé quand c'est possible (deux pistes anglaises :
    //    on reprend la même qu'au choix initial).
    if saved.lang.is_some() {
        let hits: Vec<&AvailableTrack> = available
            .iter()
            .filter(|t| lang_matches(saved.lang.as_deref(), t.lang.as_deref()))
            .collect();
        if !hits.is_empty() {
            if let Some(t) = available.get(saved.ordinal) {
                if hits.iter().any(|h| h.id == t.id)
                    && saved.lang_rank == 0
                {
                    return Some(Some(t.id));
                }
            }
            let rank = saved.lang_rank.min(hits.len() - 1);
            return Some(Some(hits[rank].id));
        }
    }
    // 5. Identifiant, seulement s'il n'est pas contredit par
    //    la langue/le titre mémorisés (fichier remuxé).
    if let Some(t) = available.iter().find(|t| t.id == saved.id) {
        let lang_ok = saved.lang.is_none()
            || t.lang.is_none()
            || lang_matches(saved.lang.as_deref(), t.lang.as_deref());
        let title_ok = saved.title.is_none()
            || t.title.is_none()
            || title_matches(saved.title.as_deref(), t.title.as_deref());
        if lang_ok && title_ok {
            return Some(Some(t.id));
        }
    }
    None
}

fn pick_by_ordinal<'a>(
    hits: &[&'a AvailableTrack],
    available: &[AvailableTrack],
    ordinal: usize,
) -> Option<&'a AvailableTrack> {
    if hits.is_empty() {
        return None;
    }
    if let Some(t) = available.get(ordinal) {
        if let Some(hit) = hits.iter().find(|h| h.id == t.id) {
            return Some(hit);
        }
    }
    Some(hits[0])
}

/// Score d'une langue de piste contre une langue préférée :
/// étiquette exacte (région comprise) > même langue >
/// même code de base. 0 = pas de correspondance.
fn lang_score(preferred: &str, track_lang: &str) -> u8 {
    let pref = preferred.trim().to_ascii_lowercase().replace('_', "-");
    let track = track_lang.trim().to_ascii_lowercase().replace('_', "-");
    if pref.is_empty() || track.is_empty() || track == "und" || track == "zxx" {
        return 0;
    }
    if pref == track {
        return 3;
    }
    if lang_matches(Some(&pref), Some(&track)) {
        return 2;
    }
    let base = |s: &str| s.split('-').next().unwrap_or(s).to_string();
    if base(&pref) == base(&track) {
        return 1;
    }
    0
}

/// Choisit selon les langues préférées, dans l'ordre de la
/// liste (façon `alang`/`slang` IINA/mpv). À score égal :
/// piste par défaut du fichier d'abord, puis première.
/// `None` = aucune langue préférée présente, ne rien toucher.
pub fn resolve_preferred(
    preferred: &[String],
    available: &[AvailableTrack],
) -> Option<i64> {
    for pref in preferred {
        let mut best: Option<(u8, bool, &AvailableTrack)> = None;
        for track in available {
            let Some(lang) = track.lang.as_deref() else { continue };
            let score = lang_score(pref, lang);
            if score == 0 {
                continue;
            }
            let candidate = (score, track.is_default, track);
            let better = match best {
                None => true,
                Some((bs, bd, bt)) => {
                    score > bs
                        || (score == bs && track.is_default && !bd)
                        || (score == bs && track.is_default == bd
                            && track.is_forced && !bt.is_forced)
                }
            };
            if better {
                best = Some(candidate);
            }
        }
        if let Some((_, _, track)) = best {
            return Some(track.id);
        }
    }
    None
}

/// Décision complète à l'ouverture d'un fichier : choix
/// mémorisé d'abord, langues préférées ensuite.
/// `None` = ne rien changer (défaut libmpv/fichier).
pub fn decide(
    saved: &TrackSlot,
    preferred: &[String],
    available: &[AvailableTrack],
) -> Option<Option<i64>> {
    if let Some(choice) = resolve_saved(saved, available) {
        return Some(choice);
    }
    resolve_preferred(preferred, available).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: i64, lang: Option<&str>, title: Option<&str>) -> AvailableTrack {
        AvailableTrack {
            id,
            lang: lang.map(str::to_string),
            title: title.map(str::to_string),
            external_filename: None,
            is_default: false,
            is_forced: false,
        }
    }

    fn saved_from(available: &[AvailableTrack], ordinal: usize) -> TrackSlot {
        Some(SavedTrack::capture(available, ordinal))
    }

    #[test]
    fn retrait_choix_fichier_supprime() {
        let mut store = TrackChoices::default();
        store.set(r"D:\Films\A.mkv", TrackKind::Audio, None);
        store.set(r"D:\Films\B.mkv", TrackKind::Audio, None);
        assert!(store.remove(r"d:/films/a.MKV"));
        assert!(store.get(r"D:\Films\A.mkv").is_none());
        assert!(store.get(r"D:\Films\B.mkv").is_some());
        assert!(!store.remove(r"D:\Films\A.mkv"));
    }

    #[test]
    fn defaut_rouge_anglais_retrouve() {
        // Le cas de Redouane : français par défaut, anglais
        // choisi, fermeture/réouverture → anglais retrouvé.
        let available = vec![
            track(1, Some("fra"), Some("TrueHD 7.1")),
            track(2, Some("eng"), Some("DTS-HD")),
        ];
        let saved = saved_from(&available, 1);
        assert_eq!(
            decide(&saved, &["fr".into(), "en".into()], &available),
            Some(Some(2)),
            "le choix explicite gagne sur la langue préférée"
        );
    }

    #[test]
    fn aucune_explicite_respectee() {
        let available = vec![track(1, Some("fra"), None)];
        assert_eq!(
            decide(&Some(None), &["fr".into()], &available),
            Some(None)
        );
    }

    #[test]
    fn jamais_choisi_langue_preferee() {
        let available = vec![
            track(1, Some("eng"), None),
            track(2, Some("fra"), None),
        ];
        assert_eq!(
            decide(&None, &["fr".into(), "en".into()], &available),
            Some(Some(2))
        );
        assert_eq!(decide(&None, &["de".into()], &available), None);
        assert_eq!(decide(&None, &[], &available), None);
    }

    #[test]
    fn piste_disparue_repli_preferee() {
        let before = vec![track(1, Some("fra"), None), track(2, Some("eng"), None)];
        let saved = saved_from(&before, 1);
        // Fichier remuxé sans la piste anglaise, id 2 devenu
        // allemand : ne pas sélectionner l'allemand par id.
        let after = vec![track(1, Some("fra"), None), track(2, Some("deu"), None)];
        assert_eq!(
            decide(&saved, &["fr".into(), "en".into()], &after),
            Some(Some(1))
        );
    }

    #[test]
    fn codes_iso_equivalents() {
        let before = vec![track(1, Some("fra"), None), track(2, Some("eng"), None)];
        let saved = saved_from(&before, 1);
        let after = vec![track(1, Some("fr"), None), track(2, Some("en"), None)];
        assert_eq!(resolve_saved(&saved, &after), Some(Some(2)));
        assert_eq!(
            resolve_preferred(&["fre".into()], &after),
            Some(1),
            "fre = fra = fr"
        );
    }

    #[test]
    fn meme_langue_rang_conserve() {
        let available = vec![
            track(1, Some("fra"), None),
            track(2, Some("eng"), None),
            track(3, Some("eng"), None),
        ];
        let saved = saved_from(&available, 2);
        assert_eq!(resolve_saved(&saved, &available), Some(Some(3)));
    }

    #[test]
    fn titre_departage_meme_langue() {
        let available = vec![
            track(1, Some("eng"), Some("Commentaire")),
            track(2, Some("eng"), Some("Film")),
        ];
        let saved = saved_from(&available, 0);
        // Ordre inversé à la réouverture : le titre suit.
        let reordered = vec![available[1].clone(), available[0].clone()];
        assert_eq!(resolve_saved(&saved, &reordered), Some(Some(1)));
    }

    #[test]
    fn externe_retrouve_par_nom() {
        let mut ext = track(3, Some("fra"), None);
        ext.external_filename = Some("D:\\subs\\film.fr.srt".into());
        let available = vec![track(1, Some("eng"), None), ext];
        let saved = saved_from(&available, 1);
        let mut ext2 = track(2, None, None);
        ext2.external_filename = Some("film.fr.srt".into());
        let after = vec![track(1, Some("eng"), None), ext2];
        assert_eq!(resolve_saved(&saved, &after), Some(Some(2)));
    }

    #[test]
    fn preferee_region_et_defaut() {
        let mut br = track(1, Some("pt-BR"), None);
        let mut pt = track(2, Some("pt"), None);
        pt.is_default = true;
        assert_eq!(
            resolve_preferred(&["pt-BR".into()], &[br.clone(), pt.clone()]),
            Some(1),
            "région exacte d'abord"
        );
        br.is_default = false;
        assert_eq!(
            resolve_preferred(&["pt".into()], &[br, pt]),
            Some(2),
            "à langue égale, piste par défaut du fichier"
        );
    }

    #[test]
    fn aller_retour_et_corruption() {
        let dir = std::env::temp_dir().join("pandia-neuf-test-tracks");
        let path = dir.join("track-choices.txt");
        let mut store = TrackChoices::default();
        let available = vec![track(2, Some("eng"), Some("DTS\tHD\n5.1"))];
        store.set(
            "D:\\films\\a\tb.mkv",
            TrackKind::Audio,
            SavedTrack::capture(&available, 0),
        );
        store.set("D:\\films\\a\tb.mkv", TrackKind::Subtitle, None);
        store.save_to(&path).unwrap();
        assert_eq!(TrackChoices::load_from(&path), store);
        assert_eq!(
            TrackChoices::load_from(Path::new("/inexistant/t.txt")),
            TrackChoices::default()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn corruption_lignes_invalides_ignorees() {
        let available = vec![track(2, Some("eng"), None)];
        let mut original = TrackChoices::default();
        original.set("D:\\ok.mkv", TrackKind::Audio,
            SavedTrack::capture(&available, 0));
        original.set("D:\\ok.mkv", TrackKind::Subtitle, None);
        let mut text = original.serialize();
        text.push_str("ligne-courte\n");
        // id non numérique : ligne rejetée, pas de panique.
        let bad = original.serialize().replacen("ok.mkv", "bad.mkv", 1)
            .replacen("\ttrack\t2\t", "\ttrack\tX\t", 1);
        text.push_str(bad.lines().nth(1).unwrap());
        text.push('\n');
        let store = TrackChoices::parse(&text);
        assert_eq!(store.len(), 1);
        assert_eq!(
            store.get("d:/OK.mkv").unwrap().audio.as_ref().unwrap().as_ref().unwrap().id,
            2,
            "clé Windows normalisée casse/barres"
        );
        assert_eq!(store.get("D:\\ok.mkv").unwrap().subtitle, Some(None));
    }

    #[test]
    fn association_en_attente_ne_resout_jamais_une_piste_interne() {
        // Film pas en cours : seul le fichier externe est
        // mémorisé. Avant ré-ajout, aucune piste interne
        // ne doit être sélectionnée par repli (langue,
        // titre, id factice), et la décision retombe sur
        // les langues préférées.
        let saved: TrackSlot = Some(Some(
            SavedTrack::pending_external(r"D:\films\film.fr.srt")));
        let internes = vec![
            track(1, Some("fra"), Some("film.fr.srt")),
            track(2, Some("eng"), None),
        ];
        assert_eq!(resolve_saved(&saved, &internes), None);
        assert_eq!(
            decide(&saved, &["en".into()], &internes),
            Some(Some(2)),
            "repli préférée, jamais la piste interne homonyme");
        // Externe ré-ajouté à la lecture : retrouvé par
        // chemin, casse/barres libres.
        let mut ext = track(3, None, None);
        ext.external_filename = Some("d:/films/FILM.FR.SRT".into());
        let avec = vec![internes[0].clone(), ext];
        assert_eq!(resolve_saved(&saved, &avec), Some(Some(3)));
        // Aller-retour disque de l'id factice.
        let mut store = TrackChoices::default();
        store.set(r"D:\films\film.mkv", TrackKind::Subtitle,
            Some(SavedTrack::pending_external(r"D:\films\film.fr.srt")));
        let relu = TrackChoices::parse(&store.serialize());
        assert_eq!(relu, store);
        assert!(relu.get(r"D:\films\film.mkv").unwrap()
            .subtitle.as_ref().unwrap().as_ref().unwrap()
            .is_pending_external());
        assert_eq!(
            relu.saved_external(r"d:/films/FILM.mkv", TrackKind::Subtitle)
                .as_deref(),
            Some(r"D:\films\film.fr.srt"));
    }

    #[test]
    fn retrait_association_retour_au_defaut() {
        let mut store = TrackChoices::default();
        store.set(r"D:\film.mkv", TrackKind::Subtitle,
            Some(SavedTrack::pending_external(r"D:\film.fr.srt")));
        store.set(r"D:\film.mkv", TrackKind::Audio, None);
        // Retrait : emplacement jamais choisi (défaut),
        // pas « aucune » explicite ; l'audio survit.
        assert!(store.clear_slot(r"d:/FILM.mkv", TrackKind::Subtitle));
        let choices = store.get(r"D:\film.mkv").unwrap();
        assert_eq!(choices.subtitle, None);
        assert_eq!(choices.audio, Some(None));
        assert_eq!(
            decide(&choices.subtitle, &["fr".into()],
                &[track(1, Some("fra"), None)]),
            Some(Some(1)),
            "après retrait, la langue préférée reparle");
        // Second retrait / fichier inconnu : rien, dit.
        assert!(!store.clear_slot(r"D:\film.mkv", TrackKind::Subtitle));
        assert!(!store.clear_slot(r"D:\absent.mkv", TrackKind::Subtitle));
        // Dernier emplacement retiré : entrée supprimée.
        assert!(store.clear_slot(r"D:\film.mkv", TrackKind::Audio));
        assert!(store.get(r"D:\film.mkv").is_none());
        assert!(store.is_empty());
    }

    #[test]
    fn lru_et_plafond() {
        let mut store = TrackChoices::default();
        for i in 0..(MAX_TRACK_FILES + 10) {
            store.set(&format!("D:\\f{i}.mkv"), TrackKind::Audio, None);
        }
        assert_eq!(store.len(), MAX_TRACK_FILES);
        assert!(store.get("D:\\f0.mkv").is_none(), "plus ancien évincé");
        store.set("D:\\f10.mkv", TrackKind::Subtitle, None);
        assert_eq!(store.entries[0].0, "d:/f10.mkv", "remonté en tête");
        // Le choix audio précédent du même fichier survit.
        assert_eq!(store.get("D:\\f10.mkv").unwrap().audio, Some(None));
    }
}
