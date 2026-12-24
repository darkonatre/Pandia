//! Fenêtre Journal séparée façon IINA (cahier
//! fenetres-ecrans.md §10 : journal ⌘L redessiné en
//! 1.5, aucune capture officielle) : modèle pur de
//! lecture bornée du fichier journal, classification
//! par niveau, filtres texte/niveau et géométrie
//! gardée. La fenêtre Slint ne fait qu'afficher les
//! lignes calculées ici et renvoyer les gestes.
//!
//! Bornes honnêtes : au plus les derniers
//! [`MAX_LOG_BYTES`] octets et les dernières
//! [`MAX_LOG_LINES`] lignes sont lus, une ligne trop
//! longue est tronquée proprement, et tout tronquage
//! est dit dans le pied de fenêtre, jamais masqué.
//! Aucun chemin personnel n'est inventé ni affiché :
//! l'appelant passe le chemin réel du journal.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::panels::fold_text;

/// Fenêtre Journal : assez large pour des lignes
/// monospace, minimum gardant recherche, filtres et
/// boutons lisibles (aucune dimension IINA connue,
/// cahier §10 sans capture).
pub const LOG_WINDOW_W: f32 = 760.0;
pub const LOG_WINDOW_H: f32 = 520.0;
pub const LOG_WINDOW_MIN_W: f32 = 480.0;
pub const LOG_WINDOW_MIN_H: f32 = 320.0;

/// Lecture bornée : derniers octets relus au plus.
pub const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024;
/// Dernières lignes gardées au plus.
pub const MAX_LOG_LINES: usize = 2000;
/// Lignes correspondantes affichées au plus (les plus
/// récentes) : la frappe de recherche ne reconstruit
/// jamais 2000 délégués Slint d'un coup. Le plafond
/// est dit dans le pied avec les compteurs
/// affichées/correspondantes/lues, et « Copier tout »
/// copie toutes les lignes correspondantes, pas
/// seulement les affichées. Une recherche ou un filtre
/// plus précis retrouve les lignes plus anciennes.
pub const MAX_DISPLAYED_LOG_LINES: usize = 500;
/// Une ligne plus longue est tronquée à ce nombre de
/// caractères, suffixe « … » compris dans l'affichage.
pub const MAX_LOG_LINE_CHARS: usize = 1000;

/// Niveau d'une ligne de journal, déduit des préfixes
/// usuels mpv/Pandia, jamais deviné au-delà.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogLevel {
    Error,
    Warn,
    Info,
    Debug,
    Other,
}

impl LogLevel {
    /// Code stable pour l'interface Slint (couleur).
    pub fn code(self) -> i32 {
        match self {
            LogLevel::Error => 0,
            LogLevel::Warn => 1,
            LogLevel::Info => 2,
            LogLevel::Debug => 3,
            LogLevel::Other => 4,
        }
    }

    pub fn label(self, lang_en: bool) -> &'static str {
        match (self, lang_en) {
            (LogLevel::Error, false) => "Erreur",
            (LogLevel::Error, true) => "Error",
            (LogLevel::Warn, false) => "Avertissement",
            (LogLevel::Warn, true) => "Warning",
            (LogLevel::Info, false) => "Info",
            (LogLevel::Info, true) => "Info",
            (LogLevel::Debug, false) => "Débogage",
            (LogLevel::Debug, true) => "Debug",
            (LogLevel::Other, false) => "Autre",
            (LogLevel::Other, true) => "Other",
        }
    }
}

/// Filtre niveau de la fenêtre : Tous, Erreurs,
/// Avertissements, Infos, Débogage (chaque pilule
/// stricte ; les lignes « Autre » non classées ne
/// sont visibles que sous Tous).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LevelFilter {
    #[default]
    All,
    Errors,
    Warnings,
    Infos,
    Debug,
}

impl LevelFilter {
    pub fn from_index(index: i32) -> Self {
        match index {
            1 => LevelFilter::Errors,
            2 => LevelFilter::Warnings,
            3 => LevelFilter::Infos,
            4 => LevelFilter::Debug,
            _ => LevelFilter::All,
        }
    }

    pub fn index(self) -> i32 {
        match self {
            LevelFilter::All => 0,
            LevelFilter::Errors => 1,
            LevelFilter::Warnings => 2,
            LevelFilter::Infos => 3,
            LevelFilter::Debug => 4,
        }
    }

    fn accepts(self, level: LogLevel) -> bool {
        match self {
            LevelFilter::All => true,
            LevelFilter::Errors => level == LogLevel::Error,
            LevelFilter::Warnings => level == LogLevel::Warn,
            LevelFilter::Infos => level == LogLevel::Info,
            LevelFilter::Debug => level == LogLevel::Debug,
        }
    }
}

/// Une ligne affichée : texte (éventuellement
/// tronqué), niveau classé, forme pliée pour la
/// recherche accents/casse ignorés.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogLine {
    pub text: String,
    pub level: LogLevel,
    folded: String,
}

/// État honnête du fichier journal : absent, vide et
/// illisible sont trois états distincts, jamais un
/// journal inventé.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LogFileState {
    /// Aucun fichier : journaux non activés ou pas
    /// encore écrits (activation Réglages > Avancé).
    Missing,
    /// Fichier présent mais aucune ligne lisible.
    Empty,
    /// Présent mais lecture impossible ; détail
    /// système sans chemin personnel.
    Unreadable(String),
    Ready,
}

/// Instantané borné du journal, prêt à filtrer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogSnapshot {
    pub state: LogFileState,
    /// Dernières lignes gardées, ordre du fichier.
    pub lines: Vec<LogLine>,
    /// Lignes non vides parsées dans la portion lue,
    /// avant le plafond de lignes.
    pub total_read: usize,
    /// Le début du fichier n'a pas été lu (plafond
    /// octets ou lignes) : dit dans le pied.
    pub head_truncated: bool,
    /// Lignes trop longues tronquées à l'affichage.
    pub long_lines_truncated: usize,
}

impl Default for LogSnapshot {
    fn default() -> Self {
        Self {
            state: LogFileState::Missing,
            lines: Vec::new(),
            total_read: 0,
            head_truncated: false,
            long_lines_truncated: 0,
        }
    }
}

fn level_from_word(word: &str) -> Option<LogLevel> {
    Some(match word {
        "f" | "fatal" | "e" | "error" | "erreur" | "crash" => {
            LogLevel::Error
        }
        "w" | "warn" | "warning" | "avertissement" => LogLevel::Warn,
        "i" | "info" => LogLevel::Info,
        "v" | "verbose" | "d" | "debug" | "t" | "trace" => {
            LogLevel::Debug
        }
        _ => return None,
    })
}

/// Classe une ligne depuis ses préfixes usuels :
/// format fichier mpv `[temps][niveau][module] texte`
/// (niveau `f/e/w/i/v/d/t`), forme terminal
/// `[module] error: texte`, ou mot de niveau en tête
/// de ligne. Un « error » loin dans le texte ne
/// reclasse pas une ligne d'info.
pub fn classify_line(line: &str) -> LogLevel {
    let mut rest = line.trim_start();
    // Groupes [..] de tête : temps, niveau, module.
    for _ in 0..3 {
        let Some(after_open) = rest.strip_prefix('[') else {
            break;
        };
        let Some(close) = after_open.find(']') else {
            break;
        };
        let group = after_open[..close].trim().to_ascii_lowercase();
        // Un groupe niveau est un mot seul ; un module
        // comme « vo/gpu » ou un temps ne classe rien.
        if !group.contains(['/', ' ', '.']) {
            if let Some(level) = level_from_word(&group) {
                return level;
            }
        }
        rest = after_open[close + 1..].trim_start();
    }
    // Mots de tête seulement (préfixe « error: » ou
    // mot isolé), accents/casse pliés comme la
    // recherche.
    let folded = fold_text(rest);
    for token in folded
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .take(4)
    {
        if let Some(level) = level_from_word(token) {
            // « i »/« e »/« w » isolés en texte libre ne
            // sont pas des niveaux, seuls les mots pleins.
            if token.len() > 1 {
                return level;
            }
        }
    }
    LogLevel::Other
}

/// Tronque proprement une ligne trop longue, sur une
/// frontière de caractère, suffixe « … » visible.
fn truncate_line(line: &str) -> (String, bool) {
    if line.chars().count() <= MAX_LOG_LINE_CHARS {
        return (line.to_string(), false);
    }
    let kept: String =
        line.chars().take(MAX_LOG_LINE_CHARS).collect();
    (format!("{kept} …"), true)
}

/// Instantané depuis le texte déjà lu (portion bornée
/// par l'appelant) : lignes vides ignorées, dernières
/// lignes gardées, compteurs honnêtes.
pub fn snapshot_from_text(
    text: &str,
    head_truncated: bool,
) -> LogSnapshot {
    let raw: Vec<&str> = text
        .lines()
        .map(|l| l.trim_end_matches('\r'))
        .filter(|l| !l.trim().is_empty())
        .collect();
    let total_read = raw.len();
    if total_read == 0 {
        return LogSnapshot {
            state: LogFileState::Empty,
            head_truncated,
            ..LogSnapshot::default()
        };
    }
    let skip = total_read.saturating_sub(MAX_LOG_LINES);
    let mut long_lines_truncated = 0usize;
    let lines = raw[skip..]
        .iter()
        .map(|raw_line| {
            let (text, truncated) = truncate_line(raw_line);
            if truncated {
                long_lines_truncated += 1;
            }
            LogLine {
                level: classify_line(&text),
                folded: fold_text(&text),
                text,
            }
        })
        .collect();
    LogSnapshot {
        state: LogFileState::Ready,
        lines,
        total_read,
        head_truncated: head_truncated || skip > 0,
        long_lines_truncated,
    }
}

/// Lit le journal de façon bornée : derniers
/// [`MAX_LOG_BYTES`] octets au plus (première ligne
/// partielle écartée), UTF-8 lossy, états absent /
/// vide / illisible distincts. Ne crée jamais le
/// fichier.
pub fn read_log_snapshot(path: &Path) -> LogSnapshot {
    let mut file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return LogSnapshot::default();
        }
        Err(e) => {
            return LogSnapshot {
                state: LogFileState::Unreadable(e.to_string()),
                ..LogSnapshot::default()
            };
        }
    };
    let len = match file.metadata() {
        Ok(meta) if meta.is_file() => meta.len(),
        Ok(_) => {
            return LogSnapshot {
                state: LogFileState::Unreadable(
                    "ce n'est pas un fichier".into(),
                ),
                ..LogSnapshot::default()
            };
        }
        Err(e) => {
            return LogSnapshot {
                state: LogFileState::Unreadable(e.to_string()),
                ..LogSnapshot::default()
            };
        }
    };
    if len == 0 {
        return LogSnapshot {
            state: LogFileState::Empty,
            ..LogSnapshot::default()
        };
    }
    let start = len.saturating_sub(MAX_LOG_BYTES);
    if start > 0 && file.seek(SeekFrom::Start(start)).is_err() {
        return LogSnapshot {
            state: LogFileState::Unreadable(
                "lecture de la fin du journal impossible".into(),
            ),
            ..LogSnapshot::default()
        };
    }
    let mut bytes = Vec::with_capacity(
        (len - start).min(MAX_LOG_BYTES) as usize,
    );
    // Plafond dur même si le fichier grandit pendant la
    // lecture : jamais plus que la borne en mémoire.
    if let Err(e) = file
        .take(MAX_LOG_BYTES)
        .read_to_end(&mut bytes)
    {
        return LogSnapshot {
            state: LogFileState::Unreadable(e.to_string()),
            ..LogSnapshot::default()
        };
    }
    let mut text = String::from_utf8_lossy(&bytes).into_owned();
    if start > 0 {
        // Première ligne partielle (coupée par la borne
        // octets) écartée, jamais affichée fausse.
        match text.find('\n') {
            Some(pos) => {
                text.drain(..=pos);
            }
            None => text.clear(),
        }
    }
    snapshot_from_text(&text, start > 0)
}

/// Indices des lignes correspondantes sous filtre
/// texte (tous les mots, accents/casse pliés par la
/// table partagée) et filtre niveau, ordre du
/// fichier conservé. La forme pliée de chaque ligne
/// est calculée une fois à la lecture, donc une
/// frappe ne replie que la requête et compare des
/// sous-chaînes sur au plus [`MAX_LOG_LINES`] lignes.
/// Mesuré localement (machine de développement,
/// build debug, test `filtrage_2000_lignes_mesure`) :
/// environ 1,2 ms par frappe pour 2000 lignes toutes
/// correspondantes à une requête de deux mots ; le
/// coût dominant évité est la reconstruction des
/// délégués Slint, plafonnée à
/// [`MAX_DISPLAYED_LOG_LINES`] et sautée quand
/// l'ensemble affiché est inchangé.
pub fn visible_indices(
    snapshot: &LogSnapshot,
    query: &str,
    filter: LevelFilter,
) -> Vec<usize> {
    let words: Vec<String> = fold_text(query)
        .split_whitespace()
        .map(str::to_string)
        .collect();
    snapshot
        .lines
        .iter()
        .enumerate()
        .filter(|(_, line)| filter.accepts(line.level))
        .filter(|(_, line)| {
            words.iter().all(|word| line.folded.contains(word))
        })
        .map(|(index, _)| index)
        .collect()
}

/// Lignes correspondantes sous filtres texte/niveau,
/// ordre du fichier conservé (copie « tout » : pas
/// de plafond d'affichage ici).
pub fn visible_lines<'a>(
    snapshot: &'a LogSnapshot,
    query: &str,
    filter: LevelFilter,
) -> Vec<&'a LogLine> {
    visible_indices(snapshot, query, filter)
        .into_iter()
        .map(|index| &snapshot.lines[index])
        .collect()
}

/// Part affichée des lignes correspondantes : les
/// [`MAX_DISPLAYED_LOG_LINES`] plus récentes, plafond
/// dit dans le pied (voir [`status_text`]).
pub fn displayed_indices(indices: &[usize]) -> &[usize] {
    let skip = indices
        .len()
        .saturating_sub(MAX_DISPLAYED_LOG_LINES);
    &indices[skip..]
}

/// Empreinte des lignes déjà publiées dans la
/// fenêtre : si une frappe, un filtre ou une
/// republication langue/animations retombe sur le
/// même ensemble affiché du même instantané dans la
/// même langue, l'appelant ne republie pas le modèle
/// Slint (aucun délégué reconstruit) et ne met à jour
/// que les propriétés scalaires (compteurs, état).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogRowsFingerprint {
    pub snapshot_generation: u64,
    pub lang_en: bool,
    pub displayed: Vec<usize>,
}

impl LogRowsFingerprint {
    pub fn new(
        snapshot_generation: u64,
        lang_en: bool,
        displayed: &[usize],
    ) -> Self {
        Self {
            snapshot_generation,
            lang_en,
            displayed: displayed.to_vec(),
        }
    }
}

/// Un résultat de lecture en arrière-plan n'est
/// appliqué que s'il porte encore la génération
/// courante (aucune réouverture/actualisation plus
/// récente ne l'a dépassé) et si la fenêtre est
/// toujours ouverte : fermée entre-temps, le résultat
/// est jeté, jamais de résurrection ni de publication
/// dans une fenêtre masquée.
pub fn accepts_result(
    current_generation: u64,
    result_generation: u64,
    window_open: bool,
) -> bool {
    window_open && current_generation == result_generation
}

/// État honnête pendant la lecture en arrière-plan :
/// les anciennes lignes éventuelles restent visibles
/// sous ce pied, jamais présentées comme fraîches.
pub fn loading_text(lang_en: bool) -> &'static str {
    if lang_en {
        "Reading the log…"
    } else {
        "Lecture du journal…"
    }
}

/// Repli dit quand le thread de lecture n'a pas pu
/// démarrer : le journal a été lu directement sur le
/// thread interface (blocage bref possible), jamais
/// un échec silencieux ni un faux « arrière-plan ».
pub fn spawn_fallback_text(lang_en: bool, detail: &str) -> String {
    if lang_en {
        format!(
            "Background read unavailable: log read directly ({detail})"
        )
    } else {
        format!(
            "Lecture en arrière-plan impossible : journal lu directement ({detail})"
        )
    }
}

/// Texte copiable des lignes visibles filtrées,
/// exactement ce que la fenêtre montre.
pub fn visible_text(lines: &[&LogLine]) -> String {
    lines
        .iter()
        .map(|line| line.text.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Pied de fenêtre honnête : état du fichier ou
/// compteurs affichées/correspondantes/lues,
/// plafond d'affichage et tronquages dits.
pub fn status_text(
    snapshot: &LogSnapshot,
    shown: usize,
    matching: usize,
    lang_en: bool,
) -> String {
    match &snapshot.state {
        LogFileState::Missing => {
            if lang_en {
                "No log yet (enable it in Settings > Advanced)"
                    .into()
            } else {
                "Aucun journal pour le moment (activation dans Réglages > Avancé)"
                    .into()
            }
        }
        LogFileState::Empty => {
            if lang_en {
                "The log file exists but is empty.".into()
            } else {
                "Le fichier journal existe mais il est vide.".into()
            }
        }
        LogFileState::Unreadable(detail) => {
            if lang_en {
                format!("Log unreadable: {detail}")
            } else {
                format!("Journal illisible : {detail}")
            }
        }
        LogFileState::Ready => {
            let mut text = if shown < matching {
                // Plafond d'affichage atteint : les plus
                // récentes seulement, compteurs complets.
                if lang_en {
                    format!(
                        "last {shown} of {matching} matching lines shown ({} read)",
                        snapshot.total_read
                    )
                } else {
                    format!(
                        "{shown} dernières lignes affichées sur {matching} correspondantes ({} lues)",
                        snapshot.total_read
                    )
                }
            } else if lang_en {
                format!(
                    "{shown} of {} lines shown",
                    snapshot.total_read
                )
            } else {
                format!(
                    "{shown} ligne{} affichée{} sur {} lue{}",
                    if shown > 1 { "s" } else { "" },
                    if shown > 1 { "s" } else { "" },
                    snapshot.total_read,
                    if snapshot.total_read > 1 { "s" } else { "" },
                )
            };
            if snapshot.head_truncated {
                text.push_str(if lang_en {
                    " · start truncated, last lines only"
                } else {
                    " · début tronqué, dernières lignes seulement"
                });
            }
            if snapshot.long_lines_truncated > 0 {
                text.push_str(&if lang_en {
                    format!(
                        " · {} long line(s) truncated",
                        snapshot.long_lines_truncated
                    )
                } else {
                    format!(
                        " · {} ligne(s) trop longue(s) tronquée(s)",
                        snapshot.long_lines_truncated
                    )
                });
            }
            text
        }
    }
}

/// Texte central quand aucune ligne n'est visible :
/// état du fichier d'abord, sinon filtre sans
/// résultat, jamais un vide muet.
pub fn empty_text(
    snapshot: &LogSnapshot,
    filtering: bool,
    lang_en: bool,
) -> String {
    match &snapshot.state {
        LogFileState::Ready if filtering => {
            if lang_en {
                "No line matches this search or filter.".into()
            } else {
                "Aucune ligne ne correspond à cette recherche ou à ce filtre."
                    .into()
            }
        }
        _ => status_text(snapshot, 0, 0, lang_en),
    }
}

/// Géométrie gardée de la fenêtre Journal, même
/// contrat que Réglages/Historique : taille bornée,
/// position seulement si les deux coordonnées sont
/// plausibles, réouverture entièrement visible sur
/// l'écran le plus proche choisi par l'appelant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LogWindowGeometry {
    pub w: f32,
    pub h: f32,
    pub x: Option<f32>,
    pub y: Option<f32>,
}

impl Default for LogWindowGeometry {
    fn default() -> Self {
        Self {
            w: LOG_WINDOW_W,
            h: LOG_WINDOW_H,
            x: None,
            y: None,
        }
    }
}

impl LogWindowGeometry {
    pub fn clamped(
        w: f32,
        h: f32,
        x: Option<f32>,
        y: Option<f32>,
    ) -> Self {
        let bound = |v: f32, min: f32, max: f32, fallback: f32| {
            if v.is_finite() {
                v.clamp(min, max)
            } else {
                fallback
            }
        };
        let sane = |v: Option<f32>| {
            v.filter(|v| v.is_finite() && v.abs() <= 32_768.0)
        };
        let (x, y) = match (sane(x), sane(y)) {
            (Some(x), Some(y)) => (Some(x), Some(y)),
            _ => (None, None),
        };
        Self {
            w: bound(w, LOG_WINDOW_MIN_W, 1920.0, LOG_WINDOW_W),
            h: bound(h, LOG_WINDOW_MIN_H, 1400.0, LOG_WINDOW_H),
            x,
            y,
        }
    }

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
            .join("log-window.txt")
    }

    fn serialize(&self) -> String {
        match (self.x, self.y) {
            (Some(x), Some(y)) => {
                format!("schema=1\n{}\t{}\t{}\t{}\n", self.w, self.h, x, y)
            }
            _ => format!("schema=1\n{}\t{}\n", self.w, self.h),
        }
    }

    fn parse(text: &str) -> Self {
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
            let pos = |i: usize| {
                fields
                    .get(i)
                    .and_then(|v| v.trim().parse::<f32>().ok())
            };
            return Self::clamped(w, h, pos(2), pos(3));
        }
        Self::default()
    }

    pub fn load_from(path: &Path) -> Self {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classification_prefixes_mpv_et_pandia() {
        // Format fichier mpv : [temps][niveau][module].
        assert_eq!(
            classify_line("[     0.123][e][ffmpeg] decode failed"),
            LogLevel::Error
        );
        assert_eq!(
            classify_line("[     1.000][w][cplayer] slow"),
            LogLevel::Warn
        );
        assert_eq!(
            classify_line("[     1.000][i][cplayer] mpv 0.39"),
            LogLevel::Info
        );
        assert_eq!(
            classify_line("[     1.000][v][vo/gpu] texture"),
            LogLevel::Debug
        );
        assert_eq!(
            classify_line("[     1.000][f][cplayer] fatal"),
            LogLevel::Error
        );
        // Forme terminal mpv et lignes Pandia.
        assert_eq!(
            classify_line("[vo/gpu] error: shader failed"),
            LogLevel::Error
        );
        assert_eq!(
            classify_line("[ao] warn: underrun"),
            LogLevel::Warn
        );
        assert_eq!(
            classify_line("[pandia-neuf] CRASH src/main.rs:1:1 : boom"),
            LogLevel::Error
        );
        assert_eq!(
            classify_line("[pandia-neuf] mesures session : ok"),
            LogLevel::Other
        );
        assert_eq!(
            classify_line("warning: low memory"),
            LogLevel::Warn
        );
        // « error » loin dans le texte ne reclasse pas.
        assert_eq!(
            classify_line(
                "[     2.000][i][cplayer] playback finished, no error reported at all"
            ),
            LogLevel::Info
        );
        assert_eq!(
            classify_line("lecture terminee sans aucune erreur signalee"),
            LogLevel::Other
        );
    }

    #[test]
    fn bornes_lignes_longues_et_compteurs() {
        let many: String = (0..MAX_LOG_LINES + 5)
            .map(|i| format!("[i][cplayer] ligne {i}\n"))
            .collect();
        let snap = snapshot_from_text(&many, false);
        assert_eq!(snap.state, LogFileState::Ready);
        assert_eq!(snap.total_read, MAX_LOG_LINES + 5);
        assert_eq!(snap.lines.len(), MAX_LOG_LINES);
        assert!(snap.head_truncated);
        assert!(snap.lines[0].text.ends_with("ligne 5"));
        assert!(
            status_text(&snap, 3, 3, false)
                .contains("début tronqué"),
            "tronquage dit, jamais masqué"
        );

        let long = format!("[e][x] {}\n", "é".repeat(1500));
        let snap = snapshot_from_text(&long, false);
        assert_eq!(snap.long_lines_truncated, 1);
        assert!(snap.lines[0].text.ends_with(" …"));
        assert_eq!(
            snap.lines[0].text.chars().count(),
            MAX_LOG_LINE_CHARS + 2
        );
        assert_eq!(snap.lines[0].level, LogLevel::Error);
    }

    #[test]
    fn filtre_texte_accents_et_niveau() {
        let snap = snapshot_from_text(
            "[e][ffmpeg] Décodage échoué\n\
             [w][ao] tampon presque vide\n\
             [i][cplayer] Lecture démarrée\n\
             [v][vo] texture créée\n\
             [pandia-neuf] mesures session : ok\n",
            false,
        );
        let found = visible_lines(&snap, "DECODAGE echoue", LevelFilter::All);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].level, LogLevel::Error);
        assert_eq!(
            visible_lines(&snap, "", LevelFilter::Errors).len(),
            1
        );
        assert_eq!(
            visible_lines(&snap, "", LevelFilter::Warnings).len(),
            1
        );
        assert_eq!(
            visible_lines(&snap, "", LevelFilter::Infos).len(),
            1,
            "Infos strictes, ni débogage ni autre"
        );
        let debug =
            visible_lines(&snap, "", LevelFilter::Debug);
        assert_eq!(debug.len(), 1, "pilule Débogage dédiée");
        assert_eq!(debug[0].level, LogLevel::Debug);
        assert_eq!(
            visible_lines(&snap, "", LevelFilter::All).len(),
            5,
            "Autre visible sous Tous seulement"
        );
        for filter in [
            LevelFilter::Errors,
            LevelFilter::Warnings,
            LevelFilter::Infos,
            LevelFilter::Debug,
        ] {
            assert!(
                visible_lines(&snap, "", filter)
                    .iter()
                    .all(|line| line.level != LogLevel::Other),
                "Autre sous une pilule stricte : {filter:?}"
            );
        }
        // Recherche + niveau combinés, copie = visible.
        let visible =
            visible_lines(&snap, "lecture", LevelFilter::Errors);
        assert!(visible.is_empty());
        let visible =
            visible_lines(&snap, "lecture", LevelFilter::All);
        assert_eq!(
            visible_text(&visible),
            "[i][cplayer] Lecture démarrée"
        );
        assert_eq!(LevelFilter::from_index(99), LevelFilter::All);
        assert_eq!(LevelFilter::from_index(-1), LevelFilter::All);
        assert_eq!(LevelFilter::Infos.index(), 3);
        assert_eq!(LevelFilter::from_index(4), LevelFilter::Debug);
        assert_eq!(LevelFilter::Debug.index(), 4);
    }

    #[test]
    fn plafond_affichage_et_empreinte_republication() {
        // 2000 correspondantes : seules les 500 plus
        // récentes sont affichées, compteurs dits, et
        // la copie garde toutes les correspondantes.
        let many: String = (0..MAX_LOG_LINES)
            .map(|i| format!("[i][cplayer] ligne {i}\n"))
            .collect();
        let snap = snapshot_from_text(&many, false);
        let indices =
            visible_indices(&snap, "ligne", LevelFilter::All);
        assert_eq!(indices.len(), MAX_LOG_LINES);
        let shown = displayed_indices(&indices);
        assert_eq!(shown.len(), MAX_DISPLAYED_LOG_LINES);
        assert_eq!(
            shown[0],
            MAX_LOG_LINES - MAX_DISPLAYED_LOG_LINES
        );
        assert_eq!(*shown.last().unwrap(), MAX_LOG_LINES - 1);
        let status = status_text(
            &snap,
            shown.len(),
            indices.len(),
            false,
        );
        assert!(
            status.contains("500 dernières lignes affichées")
                && status.contains("2000 correspondantes")
                && status.contains("2000 lues"),
            "plafond dit avec compteurs : {status}"
        );
        assert!(
            status_text(&snap, 3, 3, true)
                .contains("3 of 2000 lines shown"),
            "sans plafond, compteurs inchangés"
        );
        // Sous le plafond, rien n'est retiré.
        assert_eq!(displayed_indices(&[1, 4, 9]), &[1, 4, 9]);
        // Empreinte : même instantané, même langue,
        // même ensemble affiché = pas de republication ;
        // tout changement republie.
        let before =
            LogRowsFingerprint::new(7, false, shown);
        assert_eq!(
            before,
            LogRowsFingerprint::new(7, false, shown)
        );
        assert_ne!(
            before,
            LogRowsFingerprint::new(8, false, shown),
            "nouvel instantané relu"
        );
        assert_ne!(
            before,
            LogRowsFingerprint::new(7, true, shown),
            "libellés accessibles retraduits"
        );
        assert_ne!(
            before,
            LogRowsFingerprint::new(7, false, &shown[1..]),
            "ensemble visible changé"
        );
    }

    #[test]
    fn filtrage_2000_lignes_mesure() {
        // Mesure locale du coût par frappe côté modèle
        // (formes pliées précalculées à la lecture) :
        // affichée avec --nocapture, borne large anti-
        // régression seulement, jamais un seuil serré.
        let many: String = (0..MAX_LOG_LINES)
            .map(|i| {
                format!(
                    "[i][cplayer] décodage ligne {i} tampon ok\n"
                )
            })
            .collect();
        let snap = snapshot_from_text(&many, false);
        let start = std::time::Instant::now();
        let mut total = 0usize;
        for _ in 0..50 {
            total += visible_indices(
                &snap,
                "decodage tampon",
                LevelFilter::All,
            )
            .len();
        }
        let elapsed = start.elapsed();
        assert_eq!(total, 50 * MAX_LOG_LINES);
        eprintln!(
            "filtrage journal 2000 lignes : {:?} par frappe (50 frappes)",
            elapsed / 50
        );
        assert!(
            elapsed < std::time::Duration::from_secs(5),
            "filtrage 2000 lignes anormalement lent : {elapsed:?}"
        );
    }

    #[test]
    fn resultat_arriere_plan_generation_et_fermeture() {
        assert!(accepts_result(3, 3, true));
        assert!(
            !accepts_result(4, 3, true),
            "réouverture/actualisation concurrente : périmé jeté"
        );
        assert!(
            !accepts_result(3, 3, false),
            "fenêtre fermée entre-temps : pas de résurrection"
        );
        assert!(!accepts_result(3, 4, true));
        assert_eq!(loading_text(false), "Lecture du journal…");
        assert_eq!(loading_text(true), "Reading the log…");
        let fallback =
            spawn_fallback_text(false, "ressources épuisées");
        assert!(
            fallback.contains("arrière-plan impossible")
                && fallback.contains("lu directement")
                && fallback.contains("ressources épuisées"),
            "repli spawn dit : {fallback}"
        );
        assert!(spawn_fallback_text(true, "boom")
            .contains("read directly"));
    }

    #[test]
    fn etats_absent_vide_illisible_distincts() {
        let dir = std::env::temp_dir().join(format!(
            "pandia-log-window-test-{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let missing = read_log_snapshot(&dir.join("absent.log"));
        assert_eq!(missing.state, LogFileState::Missing);
        assert!(
            status_text(&missing, 0, 0, false)
                .contains("Réglages > Avancé")
        );
        assert!(
            !dir.join("absent.log").exists(),
            "la lecture ne crée jamais le journal"
        );

        let empty_path = dir.join("vide.log");
        std::fs::write(&empty_path, "\n  \n").unwrap();
        let empty = read_log_snapshot(&empty_path);
        assert_eq!(empty.state, LogFileState::Empty);
        assert!(status_text(&empty, 0, 0, false).contains("vide"));

        let unreadable = read_log_snapshot(&dir);
        assert!(matches!(
            unreadable.state,
            LogFileState::Unreadable(_)
        ));
        assert!(
            status_text(&unreadable, 0, 0, false).contains("illisible")
        );

        // UTF-8 invalide : lossy, ligne quand même lue.
        let bad_path = dir.join("invalide.log");
        std::fs::write(&bad_path, b"[i][x] caf\xff\n").unwrap();
        let bad = read_log_snapshot(&bad_path);
        assert_eq!(bad.state, LogFileState::Ready);
        assert_eq!(bad.lines.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn lecture_bornee_gros_fichier() {
        let dir = std::env::temp_dir().join(format!(
            "pandia-log-window-big-{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("gros.log");
        // Plus que la borne octets, dernière ligne
        // marquée : seule la fin est lue, la première
        // ligne partielle n'apparaît jamais.
        let filler = "[i][x] remplissage\n".repeat(200_000);
        std::fs::write(
            &path,
            format!("{filler}[e][x] DERNIERE LIGNE\n"),
        )
        .unwrap();
        let snap = read_log_snapshot(&path);
        assert_eq!(snap.state, LogFileState::Ready);
        assert!(snap.head_truncated);
        assert!(snap.lines.len() <= MAX_LOG_LINES);
        assert!(
            snap.lines.last().unwrap().text.contains("DERNIERE")
        );
        assert!(snap
            .lines
            .iter()
            .all(|l| l.text.starts_with('[')));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn geometrie_bornee_parsee_et_restauree() {
        let kept =
            LogWindowGeometry::clamped(10.0, 9999.0, Some(50.0), Some(60.0));
        assert_eq!(kept.w, LOG_WINDOW_MIN_W);
        assert_eq!(kept.h, 1400.0);
        let parsed =
            LogWindowGeometry::parse("schema=1\n900\t600\t-100\t900\n");
        assert_eq!((parsed.w, parsed.h), (900.0, 600.0));
        assert_eq!(
            parsed.restore_position(0.0, 0.0, 1920.0, 1040.0),
            Some((0.0, 440.0)),
            "fenêtre ramenée entièrement visible"
        );
        assert_eq!(
            LogWindowGeometry::parse("n'importe quoi"),
            LogWindowGeometry::default()
        );
        assert_eq!(
            LogWindowGeometry::clamped(
                f32::NAN,
                f32::INFINITY,
                Some(f32::NAN),
                Some(10.0),
            ),
            LogWindowGeometry::default()
        );
    }

    #[test]
    fn fenetre_journal_separee_source() {
        let ui = include_str!("../ui/app.slint");
        for requis in [
            "export component LogWindow inherits Window",
            "export struct LogWindowRow",
            "callback query-changed(string);",
            "callback level-filter-changed(int);",
            "callback refresh();",
            "callback copy-visible();",
            "callback open-folder();",
            "callback close-window();",
            "public function scroll-to-end()",
            "accessible-label: root.lang-en ? \"Search the log\"",
            "accessible-live-region: polite;",
            "panda_transparent.png",
            // Pilule Débogage dédiée (indice 4) et état
            // Lecture… pendant la lecture arrière-plan.
            "root.level-filter-changed(4);",
            "in-out property <bool> loading: false;",
            "enabled: !root.loading;",
        ] {
            assert!(
                ui.contains(requis),
                "fenêtre Journal incomplète : {requis}"
            );
        }
        let main = include_str!("main.rs");
        assert!(
            !main.contains("fn open_log("),
            "ancien open_log Explorateur revenu en doublon"
        );
        // Bras menu journaux purgé (absent de Nami) :
        // Ctrl+L ci-dessous reste le chemin vivant.
        assert!(
            !main.contains(concat!("\"fenetre.", "journaux\"")),
            "bras menu journaux revenu"
        );
        assert!(
            main.contains("\"logs\" => open_log_window()"),
            "Ctrl+L doit ouvrir la fenêtre Journal"
        );
        // Lecture hors thread interface : thread dédié,
        // retour par invoke_from_event_loop, génération
        // et fermeture vérifiées avant publication,
        // repli spawn dit, republication évitée si
        // l'ensemble affiché est inchangé.
        for requis in [
            "\"pandia-log-read\"",
            "log_window::accepts_result(",
            "log_window::loading_text(",
            "log_window::spawn_fallback_text(",
            "log_window::displayed_indices(",
            "LogRowsFingerprint::new(",
        ] {
            assert!(
                main.contains(requis),
                "lecture journal arrière-plan incomplète : {requis}"
            );
        }
    }
}
