//! Filtres vidéo/audio enregistrés, façon IINA.
//!
//! L'utilisateur enregistre la chaîne `vf` (vidéo) ou `af`
//! (audio) courante de libmpv sous un nom, puis la réapplique
//! ou la supprime depuis Vidéo/Audio > Filtres enregistrés.
//! Appliquer remplace la chaîne entière, comme chez IINA :
//! miroirs côté vidéo, égaliseur/normalisation gérés
//! (`@pandia-eq`/`@pandia-normalize`, panels.rs) côté audio
//! sont remplacés aussi — l'appelant le dit dans sa notice,
//! jamais en silence.
//!
//! Magasin séparé (`saved-filters.txt` dans le dossier de
//! données) : écriture atomique temp + rename comme
//! `tracks.rs`, relecture au lancement, lignes corrompues
//! rejetées sans crash. Le fichier est une donnée non
//! fiable (éditable à la main, importable) : chaque chaîne
//! est revalidée à la relecture, à l'enregistrement et à
//! l'application. Les filtres sources qui chargent un
//! fichier ou un flux arbitraire (`movie=`, `amovie=`,
//! `lavfi` entier — son graphe peut embarquer `movie=` —,
//! `subtitles=`, `textfile=`, `fontfile=`, paramètres
//! `file=`/`filename=`…, URL `://` et protocoles sans
//! `://` : `file:`, `pipe:`, `concat:`, `data:`, `fd:`,
//! `crypto:`) sont refusés partout : une chaîne
//! enregistrée ne doit jamais devenir un vecteur de
//! lecture de fichier. C'est une liste de refus, pas un
//! bac à sable (même prudence que la validation des
//! options mpv libres dans panels.rs) : libmpv reste juge
//! du reste, et un refus à l'application déclenche le
//! retour arrière vérifié ci-dessous. Un paramètre
//! légitime contenant par hasard un de ces motifs (un
//! texte `drawtext` avec « file: »…) est refusé aussi :
//! faux positif assumé, le refus sûr prime.
//!
//! Doublon de nom (insensible à la casse, par type) :
//! refus clair, jamais de remplacement silencieux —
//! l'utilisateur supprime l'ancien ou choisit un autre nom.
//! C'est le choix le plus sûr : enregistrer ne détruit
//! jamais un filtre existant par surprise.

use std::path::{Path, PathBuf};

/// Plafond par type (vidéo et audio séparés) : un menu
/// reste navigable, un fichier hostile reste borné.
pub const MAX_SAVED_FILTERS_PER_KIND: usize = 64;
/// Longueur maximale d'un nom, en caractères.
pub const MAX_FILTER_NAME_CHARS: usize = 64;
/// Longueur maximale d'une chaîne, en caractères (alignée
/// sur la borne des valeurs d'options mpv, panels.rs).
pub const MAX_FILTER_CHAIN_CHARS: usize = 2048;
/// Taille maximale du fichier relu : au-delà, magasin vide
/// plutôt qu'une lecture mémoire non bornée.
const MAX_FILE_BYTES: u64 = 1_048_576;

/// Type de filtre enregistré.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FilterKind {
    Video,
    Audio,
}

impl FilterKind {
    /// Propriété/commande libmpv de la chaîne (`vf`/`af`).
    pub fn mpv_chain(self) -> &'static str {
        match self {
            FilterKind::Video => "vf",
            FilterKind::Audio => "af",
        }
    }
    /// Mot français pour les notices (« vidéo »/« audio »).
    pub fn label_fr(self) -> &'static str {
        match self {
            FilterKind::Video => "vidéo",
            FilterKind::Audio => "audio",
        }
    }
    /// Jeton du fichier de persistance.
    fn file_token(self) -> &'static str {
        match self {
            FilterKind::Video => "video",
            FilterKind::Audio => "audio",
        }
    }
    fn from_file_token(token: &str) -> Option<Self> {
        match token {
            "video" => Some(FilterKind::Video),
            "audio" => Some(FilterKind::Audio),
            _ => None,
        }
    }
}

/// Un filtre enregistré : nom affiché + chaîne libmpv exacte
/// capturée au moment de l'enregistrement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedFilter {
    pub name: String,
    pub chain: String,
}

/// Magasin complet, listes vidéo et audio séparées, ordre
/// d'enregistrement conservé (nouveaux en fin de liste,
/// comme un menu IINA qui grandit vers le bas).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SavedFilters {
    video: Vec<SavedFilter>,
    audio: Vec<SavedFilter>,
}

/// Valide et normalise un nom saisi : blancs de bord retirés,
/// blancs internes réduits à une espace. Refuse vide, trop
/// long, caractères de contrôle et marques de direction
/// Unicode (qui inverseraient visuellement le libellé).
/// `Err` = message français affichable tel quel.
pub fn validate_name(raw: &str) -> Result<String, &'static str> {
    if raw.chars().any(|c| {
        c.is_control()
            || matches!(
                c,
                '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}'
                    | '\u{2066}'..='\u{2069}' | '\u{feff}'
            )
    }) {
        return Err("Nom de filtre invalide : caractères interdits");
    }
    let name = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return Err("Nom de filtre vide : donne un nom au filtre");
    }
    if name.chars().count() > MAX_FILTER_NAME_CHARS {
        return Err("Nom de filtre trop long (64 caractères maximum)");
    }
    Ok(name)
}

/// Nom de filtre d'un segment de chaîne (`@libellé:nom=…`,
/// `!nom`, `nom` seul), en minuscules. `None` si le segment
/// ne ressemble pas à un filtre nommé.
fn segment_filter_name(segment: &str) -> Option<String> {
    let mut rest = segment.trim();
    if let Some(after) = rest.strip_prefix('!') {
        rest = after.trim_start();
    }
    if let Some(after_at) = rest.strip_prefix('@') {
        let (_, after) = after_at.split_once(':')?;
        rest = after.trim_start();
        if let Some(after) = rest.strip_prefix('!') {
            rest = after.trim_start();
        }
    }
    let name = rest
        .split(['=', ':', '['])
        .next()?
        .trim()
        .to_ascii_lowercase();
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return None;
    }
    Some(name)
}

/// Découpe une chaîne de filtres (`vf`/`af`) en segments, en
/// respectant les crochets (`lavfi=[…]`), les guillemets,
/// les échappements et le quoting `%longueur%…` de mpv :
/// une virgule dans un paramètre ne coupe pas un filtre.
/// Les segments sont rendus élagués, les vides écartés.
fn split_vf_filters(vf: &str) -> Vec<String> {
    // Parcours en octets : le quoting %n% de mpv compte des
    // octets, pas des caractères. Les séparateurs cherchés
    // sont ASCII, les coupes tombent donc toujours sur des
    // frontières de caractères valides.
    let bytes = vf.as_bytes();
    let mut segments = Vec::new();
    let mut start = 0usize;
    let mut depth = 0i32;
    let mut quote: Option<u8> = None;
    let mut i = 0usize;
    while i < bytes.len() {
        let c = bytes[i];
        if let Some(q) = quote {
            if c == b'\\' {
                i += 2;
                continue;
            }
            if c == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match c {
            b'\\' => i += 2,
            b'\'' | b'"' => {
                quote = Some(c);
                i += 1;
            }
            b'[' => {
                depth += 1;
                i += 1;
            }
            b']' => {
                depth = (depth - 1).max(0);
                i += 1;
            }
            b'%' if depth == 0 => {
                // Quoting mpv %n%<n octets> : sauté tel quel,
                // virgules comprises.
                let mut j = i + 1;
                while j < bytes.len() && bytes[j].is_ascii_digit() {
                    j += 1;
                }
                if j > i + 1 && j < bytes.len() && bytes[j] == b'%' {
                    if let Ok(len) = vf[i + 1..j].parse::<usize>() {
                        i = (j + 1 + len).min(bytes.len());
                        continue;
                    }
                }
                i += 1;
            }
            b',' if depth == 0 => {
                let segment = vf[start..i].trim();
                if !segment.is_empty() {
                    segments.push(segment.to_string());
                }
                i += 1;
                start = i;
            }
            _ => i += 1,
        }
    }
    let segment = vf[start..].trim();
    if !segment.is_empty() {
        segments.push(segment.to_string());
    }
    segments
}

/// Vrai si la chaîne contient un filtre source dangereux :
/// chargement de fichier/flux arbitraire, directement
/// (`movie=…`), dans un graphe `lavfi=[…]` (le segment
/// `lavfi` lui-même est refusé, même sans `movie` visible :
/// son graphe est un langage entier, on ne le parse pas),
/// ou via un paramètre fichier d'un autre filtre
/// (`drawtext` `textfile=`, `lut3d` `file=`…). Le balayage
/// normalise casse, blancs et échappements pour que
/// `movie =`, `MOVIE=` ou `movie\=` ne passent pas entre
/// les mailles ; un texte légitime contenant par hasard
/// « movie= » ou « file: » est refusé aussi, c'est le prix
/// assumé du refus sûr. Homoglyphes Unicode et `%XX` ne
/// sont pas couverts et n'ont pas à l'être : libmpv ne les
/// décode pas en noms de filtres ni en protocoles, un
/// `movіe=` ou `movie%3d` n'est pas le filtre `movie`.
fn chain_is_dangerous(chain: &str) -> bool {
    // Segments nommés dangereux, même sans paramètre
    // visible (`movie` seul, `lavfi` seul, `zmq` réseau,
    // `sendcmd`…).
    const DANGEROUS_FILTERS: &[&str] = &[
        "movie", "amovie", "lavfi", "subtitles", "ass", "zmq",
        "sendcmd",
        // Modèle/analyse sur fichier : aucun usage lecture.
        "arnndn", "libvmaf",
    ];
    for segment in split_vf_filters(chain) {
        if let Some(name) = segment_filter_name(&segment) {
            if DANGEROUS_FILTERS.contains(&name.as_str()) {
                return true;
            }
        }
    }
    let normalized: String = chain
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '\\')
        .collect::<String>()
        .to_ascii_lowercase();
    if normalized.contains("://") {
        return true;
    }
    // Protocoles mpv/ffmpeg sans `://` : ils désignent un
    // fichier, un tube, un descripteur ou des données
    // embarquées (`file:/chemin`, `pipe:`, `concat:`,
    // `data:`, `fd:`, `crypto:`). Cherchés dans la forme
    // normalisée (casse/blancs/échappements retirés), donc
    // `FILE : /chemin` est attrapé aussi. Faux positif
    // assumé : un paramètre légitime contenant un de ces
    // motifs (texte affiché, nom…) est refusé par prudence.
    const DANGEROUS_PROTOCOLS: &[&str] = &[
        "file:", "pipe:", "concat:", "data:", "fd:", "crypto:",
    ];
    if DANGEROUS_PROTOCOLS
        .iter()
        .any(|needle| normalized.contains(needle))
    {
        return true;
    }
    const DANGEROUS_PARAMS: &[&str] = &[
        "movie=",
        "amovie=",
        // `lavfi` imbriqué dans un paramètre d'un autre
        // filtre : le segment seul est déjà refusé plus haut.
        "lavfi=",
        "lavfi[",
        "subtitles=",
        "textfile=",
        "fontfile=",
        "file=",
        "filename=",
        "psfile=",
        "lutfile=",
        "sendcmd=",
        "model_path=",
        "log_path=",
        "stats_file=",
        "weights=",
    ];
    DANGEROUS_PARAMS
        .iter()
        .any(|needle| normalized.contains(needle))
}

/// Valide une chaîne `vf`/`af` destinée à être enregistrée
/// ou appliquée, et la rend élaguée. Refuse vide, trop
/// longue, caractères de contrôle (une chaîne libmpv tient
/// sur une ligne) et filtres sources dangereux (voir
/// l'en-tête du module). `Err` = message français affichable.
pub fn validate_chain(raw: &str) -> Result<String, &'static str> {
    let chain = raw.trim();
    if chain.is_empty() {
        return Err("Aucun filtre actuel à enregistrer");
    }
    if chain.chars().count() > MAX_FILTER_CHAIN_CHARS {
        return Err("Chaîne de filtres trop longue pour être enregistrée");
    }
    if chain.chars().any(|c| c.is_control()) {
        return Err("Chaîne de filtres invalide : caractères interdits");
    }
    if chain_is_dangerous(chain) {
        return Err(
            "Filtre refusé : il charge un fichier ou un flux externe, \
             Pandia ne l'enregistre ni ne l'applique",
        );
    }
    Ok(chain.to_string())
}

/// Coche du menu : la chaîne courante libmpv est exactement
/// la chaîne enregistrée (élaguées toutes les deux). Une
/// chaîne courante illisible (`None`) ou vide ne coche rien.
pub fn is_current(saved_chain: &str, current: Option<&str>) -> bool {
    match current.map(str::trim) {
        Some(current) if !current.is_empty() => current == saved_chain.trim(),
        _ => false,
    }
}

/// La chaîne contient-elle un filtre géré par les Réglages
/// (égaliseur/normalisation, panels.rs) ? Sert à dire dans
/// la notice qu'appliquer un filtre audio enregistré les
/// remplace, au lieu de les écraser en silence.
pub fn contains_managed_audio(chain: &str) -> bool {
    chain.contains("@pandia-eq") || chain.contains("@pandia-normalize")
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

impl SavedFilters {
    pub fn file() -> PathBuf {
        crate::settings::Settings::data_dir().join("saved-filters.txt")
    }

    pub fn list(&self, kind: FilterKind) -> &[SavedFilter] {
        match kind {
            FilterKind::Video => &self.video,
            FilterKind::Audio => &self.audio,
        }
    }

    fn list_mut(&mut self, kind: FilterKind) -> &mut Vec<SavedFilter> {
        match kind {
            FilterKind::Video => &mut self.video,
            FilterKind::Audio => &mut self.audio,
        }
    }

    pub fn is_full(&self, kind: FilterKind) -> bool {
        self.list(kind).len() >= MAX_SAVED_FILTERS_PER_KIND
    }

    /// Enregistre `chain` sous `name` pour `kind`, après
    /// validation complète (nom, chaîne, doublon, plafond).
    /// Rend le filtre tel qu'enregistré (nom/chaîne
    /// normalisés). `Err` = message français affichable,
    /// rien n'est ajouté.
    pub fn add(
        &mut self,
        kind: FilterKind,
        name: &str,
        chain: &str,
    ) -> Result<SavedFilter, &'static str> {
        let name = validate_name(name)?;
        let chain = validate_chain(chain)?;
        if self
            .list(kind)
            .iter()
            .any(|f| f.name.eq_ignore_ascii_case(&name))
        {
            return Err(
                "Un filtre porte déjà ce nom : supprime l'ancien \
                 ou choisis un autre nom",
            );
        }
        if self.is_full(kind) {
            return Err("Trop de filtres enregistrés : supprimes-en un d'abord");
        }
        let filter = SavedFilter { name, chain };
        self.list_mut(kind).push(filter.clone());
        Ok(filter)
    }

    /// Retire le filtre d'indice `index` (base 0) et le rend.
    /// Ne touche à aucune chaîne en cours : l'appelant ne
    /// fait que persister et prévenir.
    pub fn remove(&mut self, kind: FilterKind, index: usize) -> Option<SavedFilter> {
        let list = self.list_mut(kind);
        if index < list.len() {
            Some(list.remove(index))
        } else {
            None
        }
    }

    /// Retire le filtre exactement égal à `expected` (nom et
    /// chaîne) : protège contre une liste qui aurait changé
    /// entre l'ouverture du menu et le clic — on ne supprime
    /// jamais un autre filtre que celui affiché.
    pub fn remove_exact(
        &mut self,
        kind: FilterKind,
        expected: &SavedFilter,
    ) -> Option<SavedFilter> {
        let index = self.list(kind).iter().position(|f| f == expected)?;
        self.remove(kind, index)
    }

    /// Le filtre exact est-il toujours dans le magasin ?
    /// Même protection que [`Self::remove_exact`], côté
    /// application.
    pub fn contains_exact(&self, kind: FilterKind, expected: &SavedFilter) -> bool {
        self.list(kind).iter().any(|f| f == expected)
    }

    fn serialize(&self) -> String {
        let mut out = String::from("schema=1\n");
        for kind in [FilterKind::Video, FilterKind::Audio] {
            for filter in self.list(kind) {
                out.push_str(kind.file_token());
                out.push('\t');
                out.push_str(&esc(&filter.name));
                out.push('\t');
                out.push_str(&esc(&filter.chain));
                out.push('\n');
            }
        }
        out
    }

    /// Relecture tolérante : en-tête `schema=1` exigé (un
    /// fichier d'un autre format n'est pas interprété au
    /// hasard), chaque ligne revalidée comme une saisie
    /// (nom, chaîne, danger, doublon, plafond) ; les lignes
    /// corrompues ou dangereuses sont rejetées une à une,
    /// les valides sont gardées, jamais de crash. Rend aussi
    /// le nombre de lignes rejetées et si l'en-tête était
    /// inconnu : l'appelant les remonte à l'utilisateur
    /// (notice au lancement), jamais de rejet silencieux.
    fn parse_report(text: &str) -> (SavedFilters, usize, bool) {
        let mut store = SavedFilters::default();
        let mut lines = text.lines();
        if lines.next().map(str::trim) != Some("schema=1") {
            // Fichier vide = premier lancement, pas une
            // anomalie ; non vide sans en-tête = inconnu.
            return (store, 0, !text.trim().is_empty());
        }
        let mut rejected = 0usize;
        for line in lines {
            if line.trim().is_empty() {
                continue;
            }
            let fields: Vec<&str> = line.split('\t').collect();
            let parsed = (|| {
                if fields.len() != 3 {
                    return None;
                }
                let kind = FilterKind::from_file_token(fields[0].trim())?;
                let name = unesc(fields[1]);
                let chain = unesc(fields[2]);
                // Même validation qu'une saisie : un fichier
                // édité à la main ne contourne rien.
                store.add(kind, &name, &chain).ok()
            })();
            if parsed.is_none() {
                rejected += 1;
            }
        }
        (store, rejected, false)
    }

    #[cfg(test)]
    fn parse(text: &str) -> SavedFilters {
        Self::parse_report(text).0
    }

    /// Relecture complète : magasin + notice utilisateur si
    /// quelque chose a été rejeté ou ignoré (lignes
    /// corrompues/doublons/dangereuses comptées, en-tête
    /// inconnu, fichier trop gros ou illisible). Fichier
    /// absent ou vide = magasin vide sans notice (premier
    /// lancement normal). Le démarrage n'est jamais bloqué.
    pub fn load_from_report(path: &Path) -> LoadOutcome {
        let too_big = std::fs::metadata(path)
            .map(|m| m.len() > MAX_FILE_BYTES)
            .unwrap_or(false);
        if too_big {
            eprintln!("[pandia-neuf] saved-filters : fichier trop gros, ignoré");
            return LoadOutcome {
                store: SavedFilters::default(),
                notice: Some(
                    "Filtres enregistrés : fichier trop gros, ignoré — \
                     aucun filtre chargé."
                        .to_string(),
                ),
            };
        }
        match std::fs::read_to_string(path) {
            Ok(text) => {
                let (store, rejected, unknown_header) = Self::parse_report(&text);
                let notice = if unknown_header {
                    eprintln!(
                        "[pandia-neuf] saved-filters : en-tête inconnu, \
                         fichier ignoré"
                    );
                    Some(
                        "Filtres enregistrés : fichier au format inconnu, \
                         ignoré — aucun filtre chargé."
                            .to_string(),
                    )
                } else if rejected > 0 {
                    eprintln!(
                        "[pandia-neuf] saved-filters : {rejected} ligne(s) \
                         rejetée(s) (corrompue, doublon, plafond ou filtre \
                         dangereux)"
                    );
                    Some(format!(
                        "Filtres enregistrés : {rejected} ligne(s) \
                         rejetée(s) à la relecture (corrompue, doublon ou \
                         filtre dangereux) — les filtres valides sont gardés."
                    ))
                } else {
                    None
                };
                LoadOutcome { store, notice }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => LoadOutcome {
                store: SavedFilters::default(),
                notice: None,
            },
            Err(e) => {
                eprintln!("[pandia-neuf] saved-filters : fichier illisible : {e}");
                LoadOutcome {
                    store: SavedFilters::default(),
                    notice: Some(
                        "Filtres enregistrés : fichier illisible, ignoré — \
                         aucun filtre chargé."
                            .to_string(),
                    ),
                }
            }
        }
    }

    pub fn load_from(path: &Path) -> SavedFilters {
        Self::load_from_report(path).store
    }

    /// Écriture atomique (temporaire unique, fsync, rename),
    /// comme `tracks.rs` : deux fenêtres/processus ne
    /// s'écrasent pas le fichier intermédiaire, un crash ne
    /// laisse pas un magasin tronqué.
    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        crate::atomic_write::write_atomic(path, self.serialize().as_bytes())
    }
}

/// Résultat d'une relecture du magasin : les filtres
/// valides, et une notice à montrer une fois au lancement
/// si des lignes ont été rejetées ou le fichier ignoré
/// (`None` = rien à signaler).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LoadOutcome {
    pub store: SavedFilters,
    pub notice: Option<String>,
}

/// Résultat d'une application de chaîne enregistrée.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChainApplyOutcome {
    /// Chaîne déjà exactement en place : rien tenté.
    AlreadyActive,
    /// Appliquée et relue comme attendu : non vide pour une
    /// cible non vide, vide pour une cible vide (effacement
    /// réussi). La relecture peut différer de la cible si
    /// libmpv normalise la chaîne (paramètres par défaut
    /// explicités…) : la commande `vf`/`af set` acceptée
    /// fait foi, la relecture prouve qu'une chaîne est bien
    /// en place.
    Applied { current: String },
    /// Refusée par libmpv, chaîne précédente réappliquée
    /// (commande acceptée) et relue à l'identique : état
    /// d'avant prouvé.
    RefusedRolledBack,
    /// Refusée et retour arrière non vérifié : commande de
    /// retour refusée, ou relecture différente de la
    /// précédente. État possiblement incohérent, notice
    /// claire obligatoire.
    RefusedRollbackFailed { current: Option<String> },
}

/// Applique `target` à la place de `previous` (chaîne
/// courante relue avant, vide = aucun filtre) via les
/// fermetures libmpv fournies : `set` écrit la chaîne
/// entière (commande `vf`/`af set`, ou `clr ""` si vide,
/// `true` = acceptée), `get` relit la propriété. Logique
/// pure : tous les chemins sont testables sans libmpv.
///
/// - Cible déjà en place : rien tenté.
/// - Acceptée + relecture non vide : appliquée. Cible vide
///   acceptée + relecture vide : effacement appliqué, pas
///   un refus.
/// - Refusée, ou acceptée mais relecture incohérente
///   (vide pour une cible non vide, non vide pour une
///   cible vide, illisible) : retour arrière systématique
///   vers `previous`. Il n'est prouvé que si la commande
///   de retour est elle-même acceptée ET la relecture
///   redonne exactement `previous` (qui vient de libmpv,
///   sa forme relue est donc stable) ; une relecture
///   conforme après un retour refusé ne prouve rien (la
///   chaîne n'a peut-être jamais bougé, ou l'appelant a
///   refusé de réenvoyer une précédente dangereuse).
pub fn apply_chain(
    previous: &str,
    target: &str,
    mut set: impl FnMut(&str) -> bool,
    mut get: impl FnMut() -> Option<String>,
) -> ChainApplyOutcome {
    let previous = previous.trim();
    let target = target.trim();
    if target == previous {
        return ChainApplyOutcome::AlreadyActive;
    }
    if set(target) {
        if let Some(current) = get() {
            let current = current.trim();
            if current.is_empty() == target.is_empty() {
                return ChainApplyOutcome::Applied {
                    current: current.to_string(),
                };
            }
        }
    }
    // Refus ou état incohérent : retour arrière, prouvé
    // seulement par commande acceptée + relecture exacte.
    let rollback_accepted = set(previous);
    let current = get().map(|c| c.trim().to_string());
    if rollback_accepted && current.as_deref() == Some(previous) {
        ChainApplyOutcome::RefusedRolledBack
    } else {
        ChainApplyOutcome::RefusedRollbackFailed { current }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn noms_valides_et_refuses() {
        assert_eq!(validate_name("  Mon  filtre ").unwrap(), "Mon filtre");
        assert_eq!(validate_name("Cinéma").unwrap(), "Cinéma");
        for invalide in ["", "   ", "a\tb", "a\nb", "a\u{202e}b"] {
            assert!(validate_name(invalide).is_err(), "{invalide:?}");
        }
        assert!(validate_name(&"x".repeat(MAX_FILTER_NAME_CHARS)).is_ok());
        assert!(validate_name(&"x".repeat(MAX_FILTER_NAME_CHARS + 1)).is_err());
    }

    #[test]
    fn chaines_valides_et_bornees() {
        assert_eq!(validate_chain(" hflip ").unwrap(), "hflip");
        assert_eq!(
            validate_chain("@pandia-eq:equalizer=f=32:t=h:width=26.128:g=3,@pandia-normalize:dynaudnorm")
                .unwrap(),
            "@pandia-eq:equalizer=f=32:t=h:width=26.128:g=3,@pandia-normalize:dynaudnorm"
        );
        assert!(validate_chain("scale=1280:720").is_ok());
        // `lavfi` entier refusé, même graphe innocent : son
        // langage peut embarquer un filtre source.
        assert!(validate_chain("lavfi=[scale=1280:720]").is_err());
        assert!(validate_chain("").is_err());
        assert!(validate_chain("   ").is_err());
        assert!(validate_chain("hflip\nvflip").is_err());
        assert!(validate_chain(&"h".repeat(MAX_FILTER_CHAIN_CHARS)).is_ok());
        assert!(validate_chain(&"h".repeat(MAX_FILTER_CHAIN_CHARS + 1)).is_err());
    }

    #[test]
    fn chaines_dangereuses_refusees() {
        for dangereuse in [
            "movie=/films/secret.mkv",
            "amovie=/films/secret.mkv",
            "MOVIE=/films/secret.mkv",
            "movie = /films/secret.mkv",
            "lavfi=[movie=/films/secret.mkv]",
            "lavfi=[amovie=/films/secret.mkv,aresample=48000]",
            // Segment `lavfi` lui-même, sans movie visible.
            "lavfi=[scale=1280:720]",
            "lavfi",
            "@x:lavfi=[scale=1280:720]",
            "!lavfi=[scale=1280:720]",
            "hflip,lavfi=[scale=1280:720]",
            "scale=lavfi=[movie=/films/secret.mkv]",
            "@x:movie=/films/secret.mkv",
            "!movie=/films/secret.mkv",
            "hflip,movie=/films/secret.mkv",
            "subtitles=/films/sous-titres.srt",
            "drawtext=textfile=/tmp/texte.txt",
            "drawtext=fontfile=/tmp/police.ttf:text=Bonjour",
            "lut3d=file=/tmp/table.cube",
            "movie=https://exemple.test/film.mkv",
            "zmq=bind_address=tcp://127.0.0.1:5555",
            "arnndn=m=/tmp/modele.rnnn",
            "nnedi=weights=/tmp/poids.bin",
            // Protocoles sans `://`, seuls ou en paramètre.
            "file:/films/secret.mkv",
            "drawtext=text=file:/tmp/texte.txt",
            "FILE : /films/secret.mkv",
            "pipe:/tmp/tube",
            "concat:/films/a.mkv|/films/b.mkv",
            "data:text/plain;base64,AAAA",
            "fd:3",
            "crypto:/films/secret.mkv",
        ] {
            assert!(
                validate_chain(dangereuse).is_err(),
                "dangereuse acceptée : {dangereuse}"
            );
        }
    }

    #[test]
    fn decoupe_chaine_respecte_crochets_et_quoting() {
        // La découpe alimente le scan de sécurité : une
        // virgule dans un graphe lavfi, un paramètre cité
        // ou un quoting mpv %n% ne coupe pas un segment,
        // sinon un filtre dangereux passerait entre les
        // mailles ou un filtre légitime serait tronqué.
        assert_eq!(split_vf_filters("hflip,vflip"), ["hflip", "vflip"]);
        assert_eq!(
            split_vf_filters("lavfi=[scale=640:480,setsar=1],hflip"),
            ["lavfi=[scale=640:480,setsar=1]", "hflip"]
        );
        assert_eq!(
            split_vf_filters("lavfi=%13%scale=640:480,hflip"),
            ["lavfi=%13%scale=640:480", "hflip"]
        );
        assert_eq!(
            split_vf_filters("drawtext=text='a,b',hflip"),
            ["drawtext=text='a,b'", "hflip"]
        );
        assert_eq!(split_vf_filters("  hflip , , vflip "), ["hflip", "vflip"]);
        assert!(split_vf_filters("").is_empty());
    }

    #[test]
    fn ajout_doublon_plafond_et_types_separes() {
        let mut store = SavedFilters::default();
        let f = store.add(FilterKind::Video, " Miroir ", "hflip").unwrap();
        assert_eq!(f.name, "Miroir");
        // Doublon insensible à la casse : refus, rien ajouté.
        assert!(store.add(FilterKind::Video, "miroir", "vflip").is_err());
        assert_eq!(store.list(FilterKind::Video).len(), 1);
        assert_eq!(store.list(FilterKind::Video)[0].chain, "hflip");
        // Même nom côté audio : listes séparées, accepté.
        assert!(store.add(FilterKind::Audio, "Miroir", "dynaudnorm").is_ok());
        // Plafond par type.
        let mut plein = SavedFilters::default();
        for i in 0..MAX_SAVED_FILTERS_PER_KIND {
            plein
                .add(FilterKind::Video, &format!("Filtre {i}"), "hflip")
                .unwrap();
        }
        assert!(plein.is_full(FilterKind::Video));
        assert!(plein.add(FilterKind::Video, "Un de trop", "hflip").is_err());
        assert!(plein.add(FilterKind::Audio, "Audio ok", "dynaudnorm").is_ok());
    }

    #[test]
    fn suppression_exacte_et_hors_bornes() {
        let mut store = SavedFilters::default();
        store.add(FilterKind::Video, "A", "hflip").unwrap();
        store.add(FilterKind::Video, "B", "vflip").unwrap();
        // Exact différent (chaîne) : rien supprimé.
        let autre = SavedFilter { name: "A".into(), chain: "vflip".into() };
        assert_eq!(store.remove_exact(FilterKind::Video, &autre), None);
        assert_eq!(store.list(FilterKind::Video).len(), 2);
        let a = store.list(FilterKind::Video)[0].clone();
        assert!(store.contains_exact(FilterKind::Video, &a));
        assert_eq!(store.remove_exact(FilterKind::Video, &a), Some(a));
        assert_eq!(store.list(FilterKind::Video).len(), 1);
        assert_eq!(store.remove(FilterKind::Video, 99), None);
        assert_eq!(store.remove(FilterKind::Audio, 0), None);
    }

    #[test]
    fn aller_retour_fichier_et_corruption() {
        let dir = std::env::temp_dir().join(format!(
            "pandia-neuf-test-saved-filters-{}",
            std::process::id()
        ));
        let path = dir.join("saved-filters.txt");
        let mut store = SavedFilters::default();
        // Nom et chaîne avec caractères à échapper.
        store
            .add(FilterKind::Video, "Logo \\ haut", "delogo=x=1:y=2:w=3:h=4")
            .unwrap();
        store.add(FilterKind::Audio, "Nuit", "dynaudnorm").unwrap();
        store.save_to(&path).unwrap();
        // Deuxième sauvegarde immédiate (même processus) :
        // le temporaire unique ne collisionne pas.
        store.save_to(&path).unwrap();
        assert_eq!(SavedFilters::load_from(&path), store);
        // Aucun temporaire laissé derrière.
        let restes: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp-"))
            .collect();
        assert!(restes.is_empty(), "temporaires restants : {restes:?}");
        // Absent = vide, jamais de crash.
        assert_eq!(
            SavedFilters::load_from(Path::new("/inexistant/saved-filters.txt")),
            SavedFilters::default()
        );
        // Corruption ligne à ligne : valides gardées,
        // dangereuses/doublons/inconnues rejetées.
        let texte = "schema=1\n\
            video\tBon\thflip\n\
            video\tDangereux\tmovie=/secret.mkv\n\
            video\tbon\tvflip\n\
            inconnu\tX\thflip\n\
            video\tSansChaine\n\
            audio\tSon\tdynaudnorm\n\
            nimporte quoi\n";
        let relu = SavedFilters::parse(texte);
        assert_eq!(relu.list(FilterKind::Video).len(), 1);
        assert_eq!(relu.list(FilterKind::Video)[0].name, "Bon");
        assert_eq!(relu.list(FilterKind::Audio).len(), 1);
        // Rejets comptés, pas silencieux : dangereux,
        // doublon, type inconnu, champs manquants, ligne
        // libre = 5 rejetées, 2 valides gardées.
        let (relu, rejected, unknown) = SavedFilters::parse_report(texte);
        assert_eq!(rejected, 5);
        assert!(!unknown);
        assert_eq!(relu.list(FilterKind::Video).len(), 1);
        // En-tête inconnu : rien interprété au hasard, et
        // signalé ; fichier vide = premier lancement, rien
        // à signaler.
        assert_eq!(
            SavedFilters::parse("video\tBon\thflip\n"),
            SavedFilters::default()
        );
        let (_, rejected, unknown) =
            SavedFilters::parse_report("video\tBon\thflip\n");
        assert_eq!((rejected, unknown), (0, true));
        assert_eq!(SavedFilters::parse(""), SavedFilters::default());
        let (_, rejected, unknown) = SavedFilters::parse_report("");
        assert_eq!((rejected, unknown), (0, false));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn relecture_signalee_par_notice() {
        let dir = std::env::temp_dir().join(format!(
            "pandia-neuf-test-saved-filters-notice-{}",
            std::process::id()
        ));
        let path = dir.join("saved-filters.txt");
        std::fs::create_dir_all(&dir).unwrap();
        // Absent : premier lancement, aucune notice.
        let absent = SavedFilters::load_from_report(&path);
        assert_eq!(absent.store, SavedFilters::default());
        assert_eq!(absent.notice, None);
        // Lignes rejetées : notice avec le compte, valides
        // gardées, démarrage jamais bloqué.
        std::fs::write(
            &path,
            "schema=1\nvideo\tBon\thflip\nvideo\tDangereux\tmovie=/secret.mkv\n\
             video\tbon\tvflip\n",
        )
        .unwrap();
        let relu = SavedFilters::load_from_report(&path);
        assert_eq!(relu.store.list(FilterKind::Video).len(), 1);
        let notice = relu.notice.expect("notice de rejets");
        assert!(notice.contains("2 ligne(s) rejetée(s)"), "{notice}");
        // En-tête inconnu : notice, rien chargé.
        std::fs::write(&path, "video\tBon\thflip\n").unwrap();
        let relu = SavedFilters::load_from_report(&path);
        assert_eq!(relu.store, SavedFilters::default());
        assert!(
            relu.notice.as_deref().is_some_and(|n| n.contains("format inconnu")),
            "{:?}",
            relu.notice
        );
        // Illisible (UTF-8 invalide) : notice, rien chargé.
        std::fs::write(&path, [0xff, 0xfe, 0x00]).unwrap();
        let relu = SavedFilters::load_from_report(&path);
        assert_eq!(relu.store, SavedFilters::default());
        assert!(
            relu.notice.as_deref().is_some_and(|n| n.contains("illisible")),
            "{:?}",
            relu.notice
        );
        // Trop gros : notice, rien chargé.
        std::fs::write(&path, vec![b'x'; (MAX_FILE_BYTES + 1) as usize]).unwrap();
        let relu = SavedFilters::load_from_report(&path);
        assert_eq!(relu.store, SavedFilters::default());
        assert!(
            relu.notice.as_deref().is_some_and(|n| n.contains("trop gros")),
            "{:?}",
            relu.notice
        );
        // Fichier propre : aucune notice.
        std::fs::write(&path, "schema=1\nvideo\tBon\thflip\n").unwrap();
        let relu = SavedFilters::load_from_report(&path);
        assert_eq!(relu.store.list(FilterKind::Video).len(), 1);
        assert_eq!(relu.notice, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn coche_exacte_seulement() {
        assert!(is_current("hflip", Some("hflip")));
        assert!(is_current("hflip", Some(" hflip ")));
        assert!(!is_current("hflip", Some("hflip,vflip")));
        assert!(!is_current("hflip", Some("")));
        assert!(!is_current("hflip", None));
        assert!(contains_managed_audio("@pandia-normalize:dynaudnorm"));
        assert!(!contains_managed_audio("dynaudnorm"));
        // Chaîne égaliseur 10 bandes + normalisation :
        // reconnue gérée (notice de remplacement) et
        // enregistrable telle quelle, sans `lavfi` refusé.
        let chain = crate::equalizer::managed_audio_chain(
            true,
            crate::equalizer::EQ_PRESETS[19].gains,
        );
        assert!(contains_managed_audio(&chain), "{chain}");
        assert_eq!(validate_chain(&chain).unwrap(), chain);
    }

    #[test]
    fn application_verifiee_et_retour_arriere() {
        // Déjà actif : set jamais appelé.
        let appels = RefCell::new(0);
        let outcome = apply_chain(
            "hflip",
            "hflip",
            |_| {
                *appels.borrow_mut() += 1;
                true
            },
            || Some("hflip".into()),
        );
        assert_eq!(outcome, ChainApplyOutcome::AlreadyActive);
        assert_eq!(*appels.borrow(), 0);

        // Appliquée, relecture normalisée par libmpv acceptée.
        let etat = RefCell::new("hflip".to_string());
        let outcome = apply_chain(
            "hflip",
            "delogo=x=1:y=2:w=3:h=4",
            |v| {
                *etat.borrow_mut() = format!("{v}:band=4");
                true
            },
            || Some(etat.borrow().clone()),
        );
        assert!(matches!(outcome, ChainApplyOutcome::Applied { .. }));

        // Refusée : précédente restaurée et relue à l'identique.
        let etat = RefCell::new("hflip".to_string());
        let outcome = apply_chain(
            "hflip",
            "filtre_absent_du_build",
            |v| {
                if v == "filtre_absent_du_build" {
                    false
                } else {
                    *etat.borrow_mut() = v.to_string();
                    true
                }
            },
            || Some(etat.borrow().clone()),
        );
        assert_eq!(outcome, ChainApplyOutcome::RefusedRolledBack);
        assert_eq!(*etat.borrow(), "hflip");

        // Refusée depuis chaîne vide : retour à vide vérifié.
        let etat = RefCell::new(String::new());
        let outcome = apply_chain(
            "",
            "filtre_absent_du_build",
            |v| {
                if v.is_empty() {
                    *etat.borrow_mut() = String::new();
                    true
                } else {
                    false
                }
            },
            || Some(etat.borrow().clone()),
        );
        assert_eq!(outcome, ChainApplyOutcome::RefusedRolledBack);

        // Acceptée mais relecture vide : incohérent, retour
        // arrière vers la précédente.
        let etat = RefCell::new("hflip".to_string());
        let outcome = apply_chain(
            "hflip",
            "vflip",
            |v| {
                *etat.borrow_mut() = if v == "vflip" {
                    String::new()
                } else {
                    v.to_string()
                };
                true
            },
            || Some(etat.borrow().clone()),
        );
        assert_eq!(outcome, ChainApplyOutcome::RefusedRolledBack);
        assert_eq!(*etat.borrow(), "hflip");

        // Retour arrière impossible : échec dit, état relu rendu.
        let outcome = apply_chain(
            "hflip",
            "vflip",
            |_| false,
            || Some("autre_chose".into()),
        );
        assert_eq!(
            outcome,
            ChainApplyOutcome::RefusedRollbackFailed {
                current: Some("autre_chose".into())
            }
        );

        // Retour refusé mais relecture conforme : pas un
        // retour prouvé (la chaîne n'a peut-être jamais
        // bougé, ou la précédente n'a pas été renvoyée).
        let outcome = apply_chain(
            "hflip",
            "vflip",
            |_| false,
            || Some("hflip".into()),
        );
        assert_eq!(
            outcome,
            ChainApplyOutcome::RefusedRollbackFailed {
                current: Some("hflip".into())
            }
        );

        // Cible vide acceptée + relecture vide : effacement
        // appliqué, aucun retour arrière tenté.
        let etat = RefCell::new("hflip".to_string());
        let appels = RefCell::new(0);
        let outcome = apply_chain(
            "hflip",
            "",
            |v| {
                *appels.borrow_mut() += 1;
                *etat.borrow_mut() = v.to_string();
                true
            },
            || Some(etat.borrow().clone()),
        );
        assert_eq!(
            outcome,
            ChainApplyOutcome::Applied { current: String::new() }
        );
        assert_eq!(*appels.borrow(), 1);
        assert_eq!(*etat.borrow(), "");

        // Cible vide acceptée mais relecture non vide :
        // incohérent, retour arrière vérifié.
        let etat = RefCell::new("hflip".to_string());
        let outcome = apply_chain(
            "hflip",
            "",
            |v| {
                if !v.is_empty() {
                    *etat.borrow_mut() = v.to_string();
                }
                true
            },
            || Some(etat.borrow().clone()),
        );
        assert_eq!(outcome, ChainApplyOutcome::RefusedRolledBack);
        assert_eq!(*etat.borrow(), "hflip");
    }
}
