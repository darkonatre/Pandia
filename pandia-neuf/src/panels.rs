//! Modèles purs des panneaux du lecteur neuf Pandia façon IINA.
//!
//! Ce module ne contient que de la logique testable, sans effet de bord :
//! ni interface, ni accès disque, ni appel à libmpv. L'appelant branche
//! ensuite ces modèles sur l'UI Slint et sur mpv (voir notamment
//! [`QuickSettings::to_mpv_properties`]).
//!
//! Contenu :
//! 1. [`Playlist`] — éléments, index courant, boucle, mélange déterministe.
//! 2. [`Chapters`] — chapitre courant / suivant / précédent à une position.
//! 3. [`QuickSettings`] — réglages rapides (Mise en page, Vidéo, Audio,
//!    Sous-titres) convertibles en propriétés mpv.
//! 4. [`Preferences`] — les 11 pages de réglages façon IINA, champs typés,
//!    avec un périmètre honnête : réseau et modules (plugins) sont marqués
//!    hors périmètre du lecteur. [`Preferences::mpv_properties`] convertit
//!    tous les champs dans le périmètre qui ont un équivalent mpv réel ;
//!    les autres (interface, contrôles, raccourcis, entretien…) restent
//!    gérés par l'application et ne produisent aucune propriété.

use std::path::PathBuf;

// ---------------------------------------------------------------------------
// 1. Playlist
// ---------------------------------------------------------------------------

/// Un élément de playlist : chemin, titre affiché et durée si elle est connue.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaylistItem {
    pub path: PathBuf,
    pub title: String,
    /// Durée en secondes, `None` si inconnue (pas encore sondée).
    pub duration_secs: Option<f64>,
    /// Groupe IPTV de la source propre à l'utilisateur.
    pub group: Option<String>,
    /// Source nommée de l'utilisateur (nom de sa liste
    /// importée), affichée dans l'en-tête de tronçon.
    pub source: Option<String>,
    /// Logo IPTV annoncé par la liste utilisateur,
    /// assaini, jamais téléchargé (pastille initiale).
    pub logo: Option<String>,
    /// En-têtes HTTP propres à cette chaîne (liste de
    /// l'utilisateur), posés par fichier dans libmpv.
    /// Jamais affichés ni journalisés (voir
    /// `launch::HttpHeaders`, `Debug` redacté).
    pub headers: crate::launch::HttpHeaders,
    /// Les en-têtes du modèle ne sont pas encore dans
    /// l'entrée libmpv miroir (complétés après coup par
    /// un réimport) : la prochaine lecture de cet
    /// élément doit reconstruire la playlist libmpv au
    /// lieu d'un simple `playlist-play-index`, sinon la
    /// chaîne partirait sans ses en-têtes.
    pub headers_not_in_mpv: bool,
    /// Fichier local absent (import de liste, disparition
    /// depuis l'ajout) : entrée gardée visible grisée
    /// façon IINA, non lisible, retirable. Une adresse
    /// réseau n'est jamais marquée absente.
    pub missing: bool,
}

impl PlaylistItem {
    /// Crée un élément. Un titre vide est remplacé par le nom de fichier
    /// (sans extension si possible) ; une durée non finie ou négative
    /// devient `None`.
    pub fn new(path: impl Into<PathBuf>, title: impl Into<String>, duration_secs: Option<f64>) -> Self {
        let path = path.into();
        let title = title.into();
        let title = if title.trim().is_empty() {
            path.file_stem()
                .or_else(|| path.file_name())
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default()
        } else {
            title
        };
        let duration_secs = duration_secs.filter(|d| d.is_finite() && *d >= 0.0);
        Self { path, title, duration_secs, group: None, source: None, logo: None, headers: crate::launch::HttpHeaders::default(), headers_not_in_mpv: false, missing: false }
    }
}

/// Mode de boucle, façon IINA : désactivée, fichier courant, liste entière.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoopMode {
    #[default]
    Off,
    File,
    Playlist,
}

impl LoopMode {
    pub const ALL: [LoopMode; 3] = [LoopMode::Off, LoopMode::File, LoopMode::Playlist];

    pub fn label(self) -> &'static str {
        match self {
            LoopMode::Off => "Boucle désactivée",
            LoopMode::File => "Boucler le fichier",
            LoopMode::Playlist => "Boucler la liste",
        }
    }

    /// Fait tourner le mode : désactivée → fichier → liste → désactivée.
    pub fn cycle(self) -> LoopMode {
        match self {
            LoopMode::Off => LoopMode::File,
            LoopMode::File => LoopMode::Playlist,
            LoopMode::Playlist => LoopMode::Off,
        }
    }

    /// Mode déduit des propriétés mpv relues (`inf` ou non).
    /// Les deux à `inf` ne devraient plus arriver (boucle
    /// exclusive façon IINA, menus et pied de playlist
    /// partagent ce mode unique) : le fichier gagne, c'est
    /// lui qui décide de l'enchaînement réel de libmpv.
    pub fn from_mpv(loop_file_inf: bool, loop_playlist_inf: bool) -> LoopMode {
        if loop_file_inf {
            LoopMode::File
        } else if loop_playlist_inf {
            LoopMode::Playlist
        } else {
            LoopMode::Off
        }
    }

    /// Bascule d'un menu Boucle : cliquer le mode déjà actif
    /// l'éteint, cliquer l'autre le remplace (jamais les
    /// deux boucles en même temps).
    pub fn toggled(self, target: LoopMode) -> LoopMode {
        if self == target {
            LoopMode::Off
        } else {
            target
        }
    }

    /// Valeurs des propriétés mpv `loop-file` / `loop-playlist`.
    pub fn mpv_properties(self) -> [(&'static str, &'static str); 2] {
        match self {
            LoopMode::Off => [("loop-file", "no"), ("loop-playlist", "no")],
            LoopMode::File => [("loop-file", "inf"), ("loop-playlist", "no")],
            LoopMode::Playlist => [("loop-file", "no"), ("loop-playlist", "inf")],
        }
    }
}

/// Générateur pseudo-aléatoire déterministe (SplitMix64) pour le mélange :
/// même graine + même liste = même ordre, sur toutes les plateformes.
/// Ce n'est pas un générateur cryptographique, juste un mélange reproductible.
struct SplitMix64(u64);

impl SplitMix64 {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        debug_assert!(n > 0);
        (self.next_u64() % n as u64) as usize
    }
}

/// Tri actif de la playlist (indicateur du pied façon
/// IINA) : `None` dès que l'ordre change autrement que
/// par ce tri (ajout, déplacement, mélange, resync), pour
/// ne jamais afficher « trié par nom » sur une liste qui
/// ne l'est plus. Un retrait seul garde le tri : l'ordre
/// restant est toujours trié.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortMode {
    ByName,
    ByPath,
}

/// Clé de tri naturel : casse et accents latins ignorés,
/// suites de chiffres comparées en nombre (2 avant 10,
/// zéros de tête sans effet). Encodage en chaîne pour un
/// tri lexicographique simple : un nombre devient
/// `\u{1}` + longueur (10 chiffres) + chiffres sans zéros,
/// donc plus court = plus petit à longueur égale près.
/// Minuscules + accents latins pliés (é→e, œ→oe), partagé
/// tri naturel playlist et recherche historique : une seule
/// table, aucun doublon qui diverge.
pub(crate) fn fold_text(text: &str) -> String {
    fn fold(c: char) -> Option<&'static str> {
        Some(match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => "a",
            'ç' => "c",
            'è' | 'é' | 'ê' | 'ë' => "e",
            'ì' | 'í' | 'î' | 'ï' => "i",
            'ñ' => "n",
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' => "o",
            'ù' | 'ú' | 'û' | 'ü' => "u",
            'ý' | 'ÿ' => "y",
            'æ' => "ae",
            'œ' => "oe",
            'ß' => "ss",
            _ => return None,
        })
    }
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        for lower in c.to_lowercase() {
            match fold(lower) {
                Some(folded) => out.push_str(folded),
                None => out.push(lower),
            }
        }
    }
    out
}

fn natural_sort_key(text: &str) -> String {
    let mut key = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_ascii_digit() {
            let mut digits = String::new();
            digits.push(c);
            while chars.peek().is_some_and(|n| n.is_ascii_digit()) {
                digits.push(chars.next().expect("peeked"));
            }
            let trimmed = digits.trim_start_matches('0');
            let trimmed = if trimmed.is_empty() { "0" } else { trimmed };
            key.push('\u{1}');
            key.push_str(&format!("{:010}{trimmed}", trimmed.len()));
        } else {
            key.push_str(&fold_text(&c.to_string()));
        }
    }
    key
}

/// Playlist du lecteur.
///
/// Invariants :
/// - aucun doublon de chemin exact (l'ajout d'un chemin déjà présent est
///   refusé) ; deux chemins différents vers le même fichier restent deux
///   entrées, le modèle ne touche pas au disque pour les résoudre ;
/// - `current` désigne toujours un élément existant, ou `None` ;
/// - pendant un mélange, l'ordre d'origine est mémorisé et
///   [`Playlist::unshuffle`] le restaure exactement (les ajouts faits
///   pendant le mélange sont conservés, en fin d'ordre restauré ; les
///   retraits sont retirés des deux ordres ; un déplacement manuel pendant
///   le mélange ne modifie que l'ordre mélangé).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Playlist {
    items: Vec<PlaylistItem>,
    current: Option<usize>,
    loop_mode: LoopMode,
    /// Ordre d'origine (chemins) avant mélange, `Some` si mélangée.
    original_order: Option<Vec<PathBuf>>,
    /// Tri actif affiché au pied, voir [`SortMode`].
    sort_mode: Option<SortMode>,
    /// Sélection multiple façon IINA, par identité stable :
    /// clés de dédoublonnage (`launch::dedup_key`, casse et
    /// séparateurs Windows insensibles), jamais des indices.
    /// Tri, mélange, glisser et resync la laissent donc
    /// pointer les mêmes films ; tout retrait la purge des
    /// éléments partis. Invariant : chaque clé désigne un
    /// élément présent (purgée à chaque mutation qui retire).
    selected: std::collections::BTreeSet<String>,
    /// Ancre du Maj+clic (même clé stable), posée par le
    /// clic simple et le Ctrl+clic, inchangée par la plage.
    /// Purgée si son élément disparaît.
    selection_anchor: Option<String>,
}

impl Playlist {
    pub fn new() -> Self {
        Self::default()
    }

    /// Construit depuis des éléments, en écartant les doublons de chemin
    /// (la première occurrence gagne). Aucun élément n'est courant.
    pub fn from_items(items: impl IntoIterator<Item = PlaylistItem>) -> Self {
        let mut playlist = Self::new();
        for item in items {
            playlist.add(item);
        }
        playlist
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn items(&self) -> &[PlaylistItem] {
        &self.items
    }

    pub fn current_index(&self) -> Option<usize> {
        self.current
    }

    pub fn current_item(&self) -> Option<&PlaylistItem> {
        self.current.and_then(|i| self.items.get(i))
    }

    /// Drapeaux d'absence dans l'ordre, pour la logique
    /// pure de navigation (`playlist_ops::step_order`).
    pub fn missing_flags(&self) -> Vec<bool> {
        self.items.iter().map(|i| i.missing).collect()
    }

    /// Nombre d'entrées absentes grisées.
    pub fn missing_count(&self) -> usize {
        self.items.iter().filter(|i| i.missing).count()
    }

    /// Met à jour l'état d'absence d'une entrée
    /// (revérification d'existence). `false` hors limites.
    pub fn set_missing(&mut self, index: usize, missing: bool) -> bool {
        match self.items.get_mut(index) {
            Some(item) => {
                item.missing = missing;
                true
            }
            None => false,
        }
    }

    /// Les en-têtes de cet élément attendent-ils une
    /// resynchronisation libmpv ? (voir le champ)
    pub fn headers_not_in_mpv(&self, index: usize) -> bool {
        self.items.get(index)
            .is_some_and(|item| item.headers_not_in_mpv)
    }

    /// Marque les en-têtes d'un élément comme présents
    /// dans libmpv (réinsertion réussie).
    pub fn mark_headers_in_mpv(&mut self, index: usize) {
        if let Some(item) = self.items.get_mut(index) {
            item.logo = item.logo.as_deref()
            .and_then(crate::launch::sanitize_logo_url);
        item.headers_not_in_mpv = false;
        }
    }

    /// Marque tous les en-têtes comme présents dans
    /// libmpv (playlist reconstruite avec options par
    /// fichier pour chaque élément).
    pub fn mark_all_headers_in_mpv(&mut self) {
        for item in &mut self.items {
            item.headers_not_in_mpv = false;
        }
    }

    /// Désigne l'élément courant. `false` si l'index est hors limites.
    pub fn set_current(&mut self, index: usize) -> bool {
        if index < self.items.len() {
            self.current = Some(index);
            true
        } else {
            false
        }
    }

    pub fn loop_mode(&self) -> LoopMode {
        self.loop_mode
    }

    pub fn set_loop_mode(&mut self, mode: LoopMode) {
        self.loop_mode = mode;
    }

    /// Fait tourner le mode de boucle et renvoie le nouveau mode.
    pub fn cycle_loop_mode(&mut self) -> LoopMode {
        self.loop_mode = self.loop_mode.cycle();
        self.loop_mode
    }

    pub fn is_shuffled(&self) -> bool {
        self.original_order.is_some()
    }

    pub fn sort_mode(&self) -> Option<SortMode> {
        self.sort_mode
    }

    // -- Sélection multiple façon IINA -------------------------------
    //
    // Identité stable par clé de dédoublonnage : la
    // sélection suit les films à travers tri, mélange,
    // glisser et resync, et ne peut jamais désigner un
    // autre film par indice périmé.

    fn selection_key(item: &PlaylistItem) -> String {
        crate::launch::dedup_key(&item.path.to_string_lossy())
    }

    /// Purge sélection et ancre des éléments qui ne sont
    /// plus dans la liste. À appeler après toute mutation
    /// qui retire des éléments.
    fn purge_selection(&mut self) {
        if self.selected.is_empty() && self.selection_anchor.is_none() {
            return;
        }
        let present: std::collections::HashSet<String> =
            self.items.iter().map(Self::selection_key).collect();
        self.selected.retain(|key| present.contains(key));
        if self
            .selection_anchor
            .as_ref()
            .is_some_and(|anchor| !present.contains(anchor))
        {
            self.selection_anchor = None;
        }
    }

    pub fn is_selected(&self, index: usize) -> bool {
        self.items
            .get(index)
            .is_some_and(|item| self.selected.contains(&Self::selection_key(item)))
    }

    pub fn selected_count(&self) -> usize {
        // Compte réel affiché : jamais une clé orpheline
        // (l'invariant les purge, ceinture et bretelles).
        self.items
            .iter()
            .filter(|item| self.selected.contains(&Self::selection_key(item)))
            .count()
    }

    /// Indices sélectionnés, croissants, dans l'ordre affiché.
    pub fn selected_indices(&self) -> Vec<usize> {
        self.items
            .iter()
            .enumerate()
            .filter(|(_, item)| self.selected.contains(&Self::selection_key(item)))
            .map(|(index, _)| index)
            .collect()
    }

    pub fn has_selection(&self) -> bool {
        self.selected_count() > 0
    }

    /// Efface la sélection (Échap). `true` si quelque
    /// chose était sélectionné : l'appelant sait alors
    /// qu'Échap est consommé par la sélection, sans
    /// fermer le panneau ni toucher à la lecture.
    pub fn clear_selection(&mut self) -> bool {
        let had = self.has_selection();
        self.selected.clear();
        self.selection_anchor = None;
        had
    }

    /// Clic de sélection façon IINA/NSTableView, sans
    /// lecture : l'appelant décide de lire (clic simple
    /// seulement). Renvoie `false` hors limites.
    ///
    /// - simple : sélection = cette ligne seule, ancre posée ;
    /// - Ctrl : bascule cette ligne, le reste intact, ancre posée ;
    /// - Maj : plage ancre..ligne remplace la sélection,
    ///   ancre inchangée (sans ancre valide : ligne seule,
    ///   ancre posée) ;
    /// - Ctrl+Maj : plage ancre..ligne ajoutée à la sélection.
    ///
    /// Les absentes grisées se sélectionnent comme les
    /// autres : elles doivent pouvoir partir en lot.
    pub fn select_click(&mut self, index: usize, ctrl: bool, shift: bool) -> bool {
        let Some(item) = self.items.get(index) else {
            return false;
        };
        let key = Self::selection_key(item);
        if shift {
            let anchor_index = self.selection_anchor.as_ref().and_then(|anchor| {
                self.items
                    .iter()
                    .position(|it| &Self::selection_key(it) == anchor)
            });
            match anchor_index {
                Some(anchor) => {
                    let (lo, hi) = if anchor <= index {
                        (anchor, index)
                    } else {
                        (index, anchor)
                    };
                    let range: std::collections::BTreeSet<String> = self.items[lo..=hi]
                        .iter()
                        .map(Self::selection_key)
                        .collect();
                    if ctrl {
                        self.selected.extend(range);
                    } else {
                        self.selected = range;
                    }
                }
                None => {
                    if !ctrl {
                        self.selected.clear();
                    }
                    self.selected.insert(key.clone());
                    self.selection_anchor = Some(key);
                }
            }
        } else if ctrl {
            if !self.selected.remove(&key) {
                self.selected.insert(key.clone());
            }
            self.selection_anchor = Some(key);
        } else {
            self.selected.clear();
            self.selected.insert(key.clone());
            self.selection_anchor = Some(key);
        }
        true
    }

    /// Tout sélectionner (Ctrl+A, menu contextuel) :
    /// absentes grisées comprises, ancre inchangée si
    /// elle désigne encore un élément, sinon courant
    /// ou premier. Renvoie le nombre sélectionné.
    pub fn select_all(&mut self) -> usize {
        self.selected = self.items.iter().map(Self::selection_key).collect();
        let anchor_ok = self.selection_anchor.as_ref().is_some_and(|a|
            self.items.iter().any(|i| &Self::selection_key(i)==a));
        if !anchor_ok {
            self.selection_anchor = self.current_index()
                .and_then(|i| self.items.get(i))
                .or_else(|| self.items.first())
                .map(Self::selection_key);
        }
        self.selected_count()
    }

    /// Étiquette de sélection pour le pied, même honnêteté
    /// que le total : nombre sélectionné et durée, plancher
    /// « ≥ » si des durées sont inconnues, aucune durée
    /// inventée si toutes inconnues. `None` sans sélection
    /// (le pied affiche alors le total de la liste).
    pub fn selection_label(&self, en: bool) -> Option<String> {
        let chosen: Vec<&PlaylistItem> = self
            .items
            .iter()
            .filter(|item| self.selected.contains(&Self::selection_key(item)))
            .collect();
        let n = chosen.len();
        if n == 0 {
            return None;
        }
        // Pied/en-tête étroit : forme courte visible,
        // la version complète Narrator dit les mots.
        let head = if en {
            format!("{n} sel.")
        } else {
            format!("{n} sél.")
        };
        let unknown = chosen.iter().filter(|i| i.duration_secs.is_none()).count();
        if unknown == n {
            return Some(format!("{head} · ?"));
        }
        let total: f64 = chosen.iter().filter_map(|i| i.duration_secs).sum();
        let total = crate::fmt_time(total);
        if unknown == 0 {
            Some(format!("{head} · {total}"))
        } else {
            Some(format!("{n} · ≥ {total}"))
        }
    }

    /// Version complète pour Narrator : inconnues comptées
    /// en toutes lettres, comme le total.
    pub fn selection_label_full(&self, en: bool) -> Option<String> {
        let _short = self.selection_label(en)?;
        let chosen_count = self
            .items
            .iter()
            .filter(|item| self.selected.contains(&Self::selection_key(item)))
            .count();
        let head = if en {
            format!("{chosen_count} selected")
        } else if chosen_count == 1 {
            "1 sélectionné".to_string()
        } else {
            format!("{chosen_count} sélectionnés")
        };
        let short = {
            let chosen: Vec<&PlaylistItem> = self
                .items
                .iter()
                .filter(|item| self.selected.contains(&Self::selection_key(item)))
                .collect();
            let unknown = chosen.iter().filter(|i| i.duration_secs.is_none()).count();
            if unknown == chosen.len() {
                if en {
                    format!("{head} · duration unknown")
                } else {
                    format!("{head} · durée inconnue")
                }
            } else {
                let total = crate::fmt_time(
                    chosen.iter().filter_map(|i| i.duration_secs).sum());
                if unknown == 0 {
                    format!("{head} · {total}")
                } else {
                    format!("{chosen_count} · ≥ {total}")
                }
            }
        };
        let chosen: Vec<&PlaylistItem> = self
            .items
            .iter()
            .filter(|item| self.selected.contains(&Self::selection_key(item)))
            .collect();
        let unknown = chosen.iter().filter(|i| i.duration_secs.is_none()).count();
        if unknown == 0 || unknown == chosen.len() {
            return Some(short);
        }
        Some(if en {
            format!("{short}, {unknown} unknown duration(s)")
        } else {
            format!("{short}, {unknown} durée(s) inconnue(s)")
        })
    }

    /// Retire les éléments sélectionnés de la liste (jamais
    /// les fichiers) et les renvoie dans l'ordre affiché.
    /// Courant, ordre d'origine du mélange et sélection
    /// suivent les règles de [`Playlist::remove_matching`] ;
    /// l'appelant impose ensuite son plan de lecture
    /// (suivant lisible ou accueil) si le courant partait.
    pub fn remove_selected(&mut self) -> Vec<PlaylistItem> {
        if !self.has_selection() {
            return Vec::new();
        }
        let keys = self.selected.clone();
        let removed: Vec<PlaylistItem> = self
            .items
            .iter()
            .filter(|item| keys.contains(&Self::selection_key(item)))
            .cloned()
            .collect();
        self.remove_matching(|item| keys.contains(&Self::selection_key(item)));
        removed
    }

    /// Ajoute un élément en fin de liste. Renvoie `false` (sans rien
    /// changer) si le chemin est déjà présent.
    pub fn add(&mut self, mut item: PlaylistItem) -> bool {
        if self.items.iter().any(|i| i.path == item.path) {
            return false;
        }
        // Même assainissement qu'à l'import, en défense
        // en profondeur : en-têtes seulement pour un flux
        // http/https. L'appelant a déjà posé l'entrée
        // libmpv avec ses en-têtes (append) : rien en
        // attente de synchronisation.
        item.headers = if crate::launch::is_http_url(
            &item.path.to_string_lossy())
        {
            item.headers.sanitized()
        } else {
            crate::launch::HttpHeaders::default()
        };
        item.headers_not_in_mpv = false;
        if let Some(original) = &mut self.original_order {
            original.push(item.path.clone());
        }
        self.items.push(item);
        self.sort_mode = None;
        true
    }

    /// Ajoute un élément, ou enrichit celui déjà présent
    /// pour le même fichier (comparaison lancement :
    /// casse et séparateurs Windows ignorés, adresse
    /// exacte). Enrichir ne remplace jamais un vrai titre
    /// déjà là — la première occurrence gagne — mais un
    /// titre de liste remplace le repli nom de fichier
    /// posé par une ouverture directe, et
    /// une durée inconnue se complète. Renvoie
    /// (index, vrai si nouvellement ajouté) : l'index est
    /// celui de la playlist mpv miroir.
    pub fn add_or_enrich(
        &mut self,
        mut item: PlaylistItem,
    ) -> (usize, bool) {
        // Défense en profondeur : même si un futur appelant
        // oublie l'assainissement de lecture de liste, aucun
        // titre stocké ne porte de contrôle ni d'identifiant
        // d'adresse (l'export réassainit aussi).
        if let Some(title) =
            crate::launch::sanitize_playlist_title(&item.title)
        {
            item.title = title;
        }
        item.group = item.group.as_deref()
            .and_then(crate::launch::sanitize_playlist_title);
        item.source = item.source.as_deref()
            .and_then(crate::launch::sanitize_playlist_title);
        item.logo = item.logo.as_deref()
            .and_then(crate::launch::sanitize_logo_url);
        item.headers = if crate::launch::is_http_url(
            &item.path.to_string_lossy())
        {
            item.headers.sanitized()
        } else {
            crate::launch::HttpHeaders::default()
        };
        let key = crate::launch::dedup_key(&item.path.to_string_lossy());
        if let Some(index) = self.items.iter().position(|existing| {
            crate::launch::dedup_key(&existing.path.to_string_lossy()) == key
        }) {
            let existing = &mut self.items[index];
            // Repli reconnu sur l'élément présent (son
            // propre nom de fichier ou son adresse sans
            // identifiants), pas sur le chemin entrant dont
            // la casse peut différer.
            let fallback =
                crate::launch::queue_title(&existing.path.to_string_lossy());
            if existing.title == fallback
                && item.title != fallback
                && !item.title.trim().is_empty()
            {
                existing.title = item.title;
                // Un titre qui change peut casser un tri
                // par nom : l'indicateur ne ment pas.
                if self.sort_mode == Some(SortMode::ByName) {
                    self.sort_mode = None;
                }
            }
            if existing.duration_secs.is_none() {
                existing.duration_secs = item.duration_secs;
            }
            if existing.group.is_none() {
                existing.group = item.group;
            }
            if existing.source.is_none() {
                existing.source = item.source;
            }
            if existing.logo.is_none() {
                existing.logo = item.logo;
            }
            // En-têtes complétés champ par champ, première
            // valeur gagnante. L'entrée libmpv miroir, elle,
            // a été posée sans eux : marquée à resynchroniser
            // avant sa prochaine lecture (voir le champ).
            if existing.headers.fill_missing_from(&item.headers) {
                existing.headers_not_in_mpv = true;
            }
            // L'état d'absence le plus frais gagne :
            // réimport après restauration dégrise,
            // réimport après disparition grise.
            existing.missing = item.missing;
            return (index, false);
        }
        let index = self.items.len();
        self.add(item);
        (index, true)
    }

    /// Ajoute plusieurs éléments, renvoie le nombre réellement ajouté.
    pub fn add_many(&mut self, items: impl IntoIterator<Item = PlaylistItem>) -> usize {
        items.into_iter().filter(|item| self.add(item.clone())).count()
    }

    /// Retire l'élément à `index` et le renvoie.
    ///
    /// Si l'élément retiré était courant, le courant devient l'élément qui
    /// prend sa place (le suivant), ou le dernier si c'était le dernier,
    /// ou `None` si la liste devient vide.
    pub fn remove(&mut self, index: usize) -> Option<PlaylistItem> {
        if index >= self.items.len() {
            return None;
        }
        let removed = self.items.remove(index);
        if let Some(original) = &mut self.original_order {
            original.retain(|p| p != &removed.path);
        }
        self.current = match self.current {
            None => None,
            Some(_) if self.items.is_empty() => None,
            Some(cur) if index < cur => Some(cur - 1),
            Some(cur) if index == cur => Some(cur.min(self.items.len() - 1)),
            Some(cur) => Some(cur),
        };
        self.purge_selection();
        Some(removed)
    }

    /// Retire tous les éléments acceptés par `pred` (fichier
    /// mis à la corbeille, doublons compris) et renvoie leur
    /// nombre. L'ordre d'origine du mélange est nettoyé de
    /// même. Si le courant disparaît, le courant devient
    /// l'élément qui prend sa place (ou le dernier), comme
    /// [`Playlist::remove`] ; l'appelant peut ensuite
    /// imposer son plan (suivant ou accueil via
    /// [`Playlist::clear_current`]).
    pub fn remove_matching(&mut self, mut pred: impl FnMut(&PlaylistItem) -> bool) -> usize {
        let current_path = self.current_item().map(|i| i.path.clone());
        let old_current = self.current;
        // Prédicat évalué une seule fois par élément.
        let flags: Vec<bool> = self.items.iter().map(|i| pred(i)).collect();
        let current_removed = old_current.is_some_and(|cur| flags[cur]);
        let before = self.items.len();
        let mut flags = flags.into_iter();
        self.items.retain(|_| !flags.next().unwrap_or(false));
        let removed = before - self.items.len();
        if removed == 0 {
            return 0;
        }
        if let Some(original) = &mut self.original_order {
            let kept: Vec<PathBuf> = self.items.iter().map(|i| i.path.clone()).collect();
            original.retain(|p| kept.contains(p));
        }
        self.current = if self.items.is_empty() {
            None
        } else if current_removed {
            old_current.map(|cur| cur.min(self.items.len() - 1))
        } else {
            current_path.and_then(|p| self.items.iter().position(|i| i.path == p))
        };
        self.purge_selection();
        removed
    }

    /// Plus aucun élément courant (accueil après suppression
    /// du dernier élément joué) : la liste reste, la lecture
    /// ne désigne plus rien.
    pub fn clear_current(&mut self) {
        self.current = None;
    }

    /// Déplace un élément de `from` vers `to` (indices dans la liste
    /// actuelle). L'élément courant reste le même élément, où qu'il aille :
    /// son indice est recalculé par position, jamais retrouvé par chemin,
    /// donc deux occurrences du même fichier (casse différente) ne sont
    /// pas confondues. `false` si un index est hors limites.
    pub fn move_item(&mut self, from: usize, to: usize) -> bool {
        if from >= self.items.len() || to >= self.items.len() {
            return false;
        }
        if from == to {
            return true;
        }
        let item = self.items.remove(from);
        self.items.insert(to, item);
        self.sort_mode = None;
        self.current = self.current.map(|cur| {
            if cur == from {
                to
            } else if from < cur && cur <= to {
                cur - 1
            } else if to <= cur && cur < from {
                cur + 1
            } else {
                cur
            }
        });
        true
    }

    /// « Jouer ensuite » façon IINA (menu contextuel
    /// playlist, cahier §6) : l'élément visé passe juste
    /// après l'élément en cours, sans interrompre la
    /// lecture ; le courant reste le même élément, suivi
    /// par `move_item` (position, jamais chemin).
    /// `false` sans effet : hors limites, rien en cours,
    /// élément déjà en cours ou déjà le suivant, entrée
    /// absente grisée (jamais mise en file pour échouer
    /// ensuite). Tri actif éteint par `move_item` comme
    /// tout déplacement manuel.
    pub fn play_next(&mut self, index: usize) -> bool {
        if !self.can_play_next(index) {
            return false;
        }
        let current = self.current.expect("courant vérifié");
        // Avant le courant : après retrait, le courant
        // recule d'un rang, viser son ancien indice pose
        // l'élément juste après lui. Après : current + 1.
        let target = if index < current { current } else { current + 1 };
        self.move_item(index, target)
    }

    /// « Jouer ensuite » changerait-il l'ordre ? Même
    /// sémantique que [`Playlist::play_next`] : le menu
    /// grise exactement quand l'action serait sans effet.
    pub fn can_play_next(&self, index: usize) -> bool {
        let Some(current) = self.current else { return false };
        let Some(item) = self.items.get(index) else { return false };
        !item.missing && index != current && index != current + 1
    }

    /// Candidats « jouer ensuite » de la sélection :
    /// sélectionnés lisibles autres que le courant, dans
    /// l'ordre affiché. Absentes grisées exclues (jamais
    /// mises en file pour échouer ensuite), courant exclu
    /// (il joue déjà). `None` sans courant.
    fn play_next_selected_candidates(&self) -> Option<Vec<usize>> {
        let current = self.current?;
        Some(self.selected_indices().into_iter()
            .filter(|&i| i != current && !self.items[i].missing)
            .collect())
    }

    /// « Jouer ensuite » de la sélection changerait-il
    /// l'ordre, et pour combien d'éléments ? Le menu
    /// grise exactement quand l'action serait sans
    /// effet : aucun candidat, ou candidats déjà groupés
    /// juste après le courant dans le bon ordre.
    pub fn play_next_selected_state(&self) -> Option<(usize, bool)> {
        let candidates = self.play_next_selected_candidates()?;
        if candidates.is_empty() {
            return Some((0, false));
        }
        let current = self.current.expect("courant vérifié");
        let already = candidates.iter().enumerate()
            .all(|(k, &i)| i == current + 1 + k);
        Some((candidates.len(), !already))
    }

    /// « Jouer ensuite » sélection multiple : les
    /// candidats passent en bloc juste après le courant,
    /// ordre relatif conservé, lecture jamais
    /// interrompue ; courant et sélection suivent leurs
    /// éléments (position/clé, jamais chemin seul).
    /// `None` sans effet (rien en cours, aucun candidat,
    /// déjà en place) : liste et tri intacts.
    pub fn play_next_selected(&mut self) -> Option<usize> {
        let (count, can) = self.play_next_selected_state()?;
        if !can {
            return None;
        }
        let current = self.current.expect("courant vérifié");
        let chosen: std::collections::HashSet<usize> =
            self.play_next_selected_candidates()?
                .into_iter().collect();
        let mut block: Vec<(usize, PlaylistItem)> = Vec::new();
        let mut rest: Vec<(usize, PlaylistItem)> = Vec::new();
        for (index, item) in self.items.drain(..).enumerate() {
            if chosen.contains(&index) {
                block.push((index, item));
            } else {
                rest.push((index, item));
            }
        }
        let insert = rest.iter()
            .position(|(old, _)| *old == current)
            .expect("courant hors candidats") + 1;
        let mut reordered = rest;
        for (k, entry) in block.into_iter().enumerate() {
            reordered.insert(insert + k, entry);
        }
        self.current = reordered.iter()
            .position(|(old, _)| *old == current);
        self.items = reordered.into_iter().map(|(_, i)| i).collect();
        self.sort_mode = None;
        Some(count)
    }

    /// Glisser multi-lignes façon IINA : toute la sélection
    /// part en bloc, ordre relatif conservé (absentes
    /// grisées comprises), quand on saisit une ligne
    /// sélectionnée. `to` est l'indice final visé pour la
    /// ligne saisie ; le bloc est inséré au plus près
    /// (borné aux extrémités, la ligne saisie ne peut pas
    /// dépasser le bord que le bloc atteint). Le courant
    /// suit son élément par position d'origine, jamais par
    /// chemin (doublons de casse distincts). Sélection et
    /// ancre inchangées, ordre d'origine du mélange
    /// inchangé comme `move_item`. `true` seulement si
    /// l'ordre a réellement changé : hors limites, ligne
    /// saisie non sélectionnée, sélection d'un seul ou
    /// dépôt qui reproduit le même ordre = `false`, liste
    /// intacte, tri actif conservé. Attention, `to == from`
    /// n'est pas une identité pour une sélection éparse :
    /// la ligne saisie gardant son indice, le bloc se
    /// regroupe autour d'elle (l'UI et `main.rs` filtrent
    /// ce dépôt, la fonction pure, elle, regroupe).
    pub fn move_selected_to(&mut self, from: usize, to: usize) -> bool {
        if from >= self.items.len() || to >= self.items.len()
            || !self.is_selected(from)
        {
            return false;
        }
        let selected = self.selected_indices();
        if selected.len() <= 1 {
            return false;
        }
        let offset = selected.iter().position(|&i| i == from)
            .expect("ligne saisie sélectionnée vérifiée");
        let insert = to.saturating_sub(offset)
            .min(self.items.len() - selected.len());
        let chosen: std::collections::HashSet<usize> =
            selected.iter().copied().collect();
        let mut block: Vec<(usize, PlaylistItem)> = Vec::new();
        let mut rest: Vec<(usize, PlaylistItem)> = Vec::new();
        for (index, item) in self.items.drain(..).enumerate() {
            if chosen.contains(&index) {
                block.push((index, item));
            } else {
                rest.push((index, item));
            }
        }
        let mut reordered = rest;
        for (k, entry) in block.into_iter().enumerate() {
            reordered.insert(insert + k, entry);
        }
        if reordered.iter().enumerate()
            .all(|(new, (old, _))| new == *old)
        {
            self.items = reordered.into_iter().map(|(_, i)| i).collect();
            return false;
        }
        self.current = self.current.and_then(|cur| {
            reordered.iter().position(|(old, _)| *old == cur)
        });
        self.items = reordered.into_iter().map(|(_, i)| i).collect();
        self.sort_mode = None;
        true
    }

    /// Déplace la sélection d'un pas (Alt+flèches, menu
    /// de ligne) : équivalent clavier/Narrator du glisser
    /// multi-lignes, mais en vrai pas — chaque élément
    /// sélectionné avance d'un rang si la place visée
    /// n'est pas elle-même sélectionnée, les trous d'une
    /// sélection éparse sont préservés (pas de regroupement
    /// surprise comme le dépôt du glisser). Absentes
    /// grisées comprises, courant suivi par `move_item`,
    /// sélection et ancre inchangées. `false` sans
    /// sélection ou si aucun élément ne peut avancer
    /// (tous collés au bord visé ou à un sélectionné) :
    /// liste intacte, tri actif conservé.
    pub fn move_selection(&mut self, up: bool) -> bool {
        let mut selected: std::collections::HashSet<usize> =
            self.selected_indices().into_iter().collect();
        if selected.is_empty() {
            return false;
        }
        let mut order: Vec<usize> = selected.iter().copied().collect();
        order.sort_unstable();
        if !up {
            order.reverse();
        }
        let mut moved = false;
        for i in order {
            let target = if up {
                i.checked_sub(1)
            } else if i + 1 < self.items.len() {
                Some(i + 1)
            } else {
                None
            };
            let Some(target) = target else { continue };
            if selected.contains(&target) {
                continue;
            }
            if self.move_item(i, target) {
                selected.remove(&i);
                selected.insert(target);
                moved = true;
            }
        }
        moved
    }

    /// Le pas clavier/menu changerait-il l'ordre ?
    /// Jugé sur copie, même sémantique que
    /// [`Playlist::move_selection`] : le menu grise
    /// Monter/Descendre la sélection exactement quand
    /// l'action serait sans effet, jamais avant.
    pub fn can_move_selection(&self, up: bool) -> bool {
        self.clone().move_selection(up)
    }

    /// Retire tout sauf l'élément courant, qui devient le
    /// seul élément à l'indice 0. L'ordre d'origine du
    /// mélange est filtré de même : dé-mélanger ensuite ne
    /// ressuscite aucun élément retiré. `false` sans
    /// élément courant ou si la liste n'a qu'un élément.
    pub fn retain_only_current(&mut self) -> bool {
        let Some(current) = self.current_item().cloned() else {
            return false;
        };
        if self.items.len() <= 1 {
            return false;
        }
        if let Some(original) = &mut self.original_order {
            original.retain(|p| p == &current.path);
        }
        self.items = vec![current];
        self.current = Some(0);
        self.sort_mode = None;
        self.purge_selection();
        true
    }

    /// Resynchronise sur un ordre réel extérieur (libmpv
    /// après divergence) : éléments et courant imposés,
    /// boucle conservée, ordre d'origine du mélange filtré
    /// sur les éléments restants au lieu d'être perdu —
    /// « Ordre d'origine » garde son sens après récupération.
    pub fn resync_to(&mut self, items: Vec<PlaylistItem>, current: Option<usize>) {
        if let Some(original) = &mut self.original_order {
            let kept: Vec<PathBuf> = items.iter().map(|i| i.path.clone()).collect();
            original.retain(|path| kept.contains(path));
            if original.is_empty() {
                self.original_order = None;
            }
        }
        self.items = items;
        self.current = current.filter(|i| *i < self.items.len());
        self.sort_mode = None;
        // Sélection par identité : elle survit à la resync
        // pour les films toujours là, purgée des partis.
        self.purge_selection();
    }

    /// Vide la liste et annule le mélange. Le mode de boucle, qui est une
    /// préférence de lecture, est conservé.
    pub fn clear(&mut self) {
        self.items.clear();
        self.current = None;
        self.original_order = None;
        self.sort_mode = None;
        self.selected.clear();
        self.selection_anchor = None;
    }

    /// Complète les durées inconnues depuis des durées déjà
    /// connues ailleurs (historique de lecture, média en
    /// cours), façon IINA : la playlist affiche la durée de
    /// chaque élément dès qu'elle a été vue, au lieu de
    /// « durée inconnue » pour des films déjà lus. Une durée
    /// déjà annoncée par la liste d'origine n'est jamais
    /// écrasée, une durée invalide ou nulle n'apprend rien,
    /// et la correspondance suit la même clé que le
    /// dédoublonnage (casse et séparateurs Windows ignorés,
    /// adresse exacte). Renvoie le nombre d'éléments appris.
    pub fn learn_durations<'a>(
        &mut self,
        known: impl IntoIterator<Item = (&'a str, f64)>,
    ) -> usize {
        let known: Vec<(String, f64)> = known
            .into_iter()
            .filter(|(_, d)| d.is_finite() && *d > 0.0)
            .map(|(path, d)| (crate::launch::dedup_key(path), d))
            .collect();
        if known.is_empty() {
            return 0;
        }
        let mut learned = 0;
        for item in &mut self.items {
            if item.duration_secs.is_some() {
                continue;
            }
            let key = crate::launch::dedup_key(
                &item.path.to_string_lossy());
            if let Some((_, duration)) =
                known.iter().find(|(k, _)| *k == key)
            {
                item.duration_secs = Some(*duration);
                learned += 1;
            }
        }
        learned
    }

    /// Durée totale des éléments dont la durée est connue, en secondes.
    pub fn known_total_duration_secs(&self) -> f64 {
        self.items.iter().filter_map(|i| i.duration_secs).sum()
    }

    pub fn all_durations_known(&self) -> bool {
        self.items.iter().all(|i| i.duration_secs.is_some())
    }

    /// Étiquette du pied de playlist façon IINA : nombre
    /// d'éléments et durée totale. Une durée inconnue n'est
    /// jamais inventée : le total devient un plancher dit
    /// comme tel (« ≥ » + nombre d'inconnues), et sans
    /// aucune durée connue il n'y a pas de total du tout.
    pub fn total_duration_label(&self, _en: bool) -> String {
        let n = self.items.len();
        // Forme courte visible dans l'en-tête playlist
        // (360 px, boutons du pied intacts) : le nombre
        // seul, les mots vivent dans la version complète.
        let items = format!("{n}");
        let unknown = self.items.iter().filter(|i| i.duration_secs.is_none()).count();
        if n == 0 {
            return items;
        }
        if unknown == n {
            return format!("{items} · ?");
        }
        let total = crate::fmt_time(self.known_total_duration_secs());
        if unknown == 0 {
            format!("{items} · {total}")
        } else {
            // Pied étroit (sidebar 300) : le « ≥ » dit le
            // plancher, le détail des inconnues part dans
            // l'étiquette accessible complète.
            format!("{n} · ≥ {total}")
        }
    }

    /// Version complète de l'étiquette pour Narrator :
    /// même honnêteté, inconnues comptées en toutes lettres.
    pub fn total_duration_label_full(&self, en: bool) -> String {
        let unknown = self.items.iter().filter(|i| i.duration_secs.is_none()).count();
        let n = self.items.len();
        let items = if en {
            if n == 1 { "1 item".to_string() } else { format!("{n} items") }
        } else if n <= 1 {
            format!("{n} élément")
        } else {
            format!("{n} éléments")
        };
        let short = if n == 0 {
            items
        } else if unknown == n {
            if en {
                format!("{items} · duration unknown")
            } else {
                format!("{items} · durée inconnue")
            }
        } else if unknown == 0 {
            format!("{items} · {}", crate::fmt_time(self.known_total_duration_secs()))
        } else {
            self.total_duration_label(en)
        };
        if unknown == 0 || unknown == self.items.len() {
            return short;
        }
        if en {
            format!("{short}, {unknown} unknown duration(s)")
        } else {
            format!("{short}, {unknown} durée(s) inconnue(s)")
        }
    }

    /// Trie par titre affiché, ordre naturel (épisode 2
    /// avant épisode 10, casse et accents ignorés), départage
    /// par chemin. Renvoie `true` si l'ordre a changé.
    pub fn sort_by_name(&mut self) -> bool {
        self.sort_by_key(SortMode::ByName, |item| {
            (natural_sort_key(&item.title), natural_sort_key(&item.path.to_string_lossy()))
        })
    }

    /// Trie par chemin complet, même ordre naturel.
    /// Renvoie `true` si l'ordre a changé.
    pub fn sort_by_path(&mut self) -> bool {
        self.sort_by_key(SortMode::ByPath, |item| {
            (natural_sort_key(&item.path.to_string_lossy()), natural_sort_key(&item.title))
        })
    }

    /// Tri stable par position : le courant suit son élément
    /// (jamais un chemin, les doublons de titre restent
    /// distincts), les absentes grisées sont triées comme
    /// les autres. Un tri qui change l'ordre devient le
    /// nouvel ordre de référence : l'instantané d'avant
    /// mélange est abandonné, « Ordre d'origine » ne doit
    /// pas ressusciter un ordre que l'utilisateur vient de
    /// remplacer. Sans changement, rien n'est touché.
    fn sort_by_key<K: Ord>(&mut self, mode: SortMode, key: impl Fn(&PlaylistItem) -> K) -> bool {
        // Clés calculées une fois par élément, jamais
        // recalculées à chaque comparaison du tri.
        let keys: Vec<K> = self.items.iter().map(&key).collect();
        let mut order: Vec<usize> = (0..self.items.len()).collect();
        order.sort_by(|&a, &b| keys[a].cmp(&keys[b]).then(a.cmp(&b)));
        if order.iter().enumerate().all(|(pos, &old)| pos == old) {
            // Déjà dans cet ordre : l'indicateur dit vrai.
            self.sort_mode = Some(mode);
            return false;
        }
        let old = std::mem::take(&mut self.items);
        self.current = self
            .current
            .and_then(|cur| order.iter().position(|&old_idx| old_idx == cur));
        let mut slots: Vec<Option<PlaylistItem>> = old.into_iter().map(Some).collect();
        self.items = order
            .into_iter()
            .map(|old_idx| slots[old_idx].take().expect("permutation"))
            .collect();
        self.original_order = None;
        self.sort_mode = Some(mode);
        true
    }

    /// Mélange la liste de façon déterministe à partir de `seed`.
    ///
    /// L'élément courant reste à sa position (la lecture en cours n'est pas
    /// perturbée, seul l'ordre des autres éléments change). Mélanger une
    /// liste déjà mélangée remélange l'ordre affiché sans écraser l'ordre
    /// d'origine mémorisé.
    pub fn shuffle(&mut self, seed: u64) {
        self.sort_mode = None;
        if self.original_order.is_none() {
            self.original_order = Some(self.items.iter().map(|i| i.path.clone()).collect());
        }
        let pinned = self.current;
        let mut positions: Vec<usize> = (0..self.items.len())
            .filter(|&i| Some(i) != pinned)
            .collect();
        let mut rng = SplitMix64(seed);
        // Fisher-Yates sur les positions non épinglées.
        for k in (1..positions.len()).rev() {
            let j = rng.below(k + 1);
            positions.swap(k, j);
        }
        let old = std::mem::take(&mut self.items);
        let mut slots: Vec<Option<PlaylistItem>> = old.into_iter().map(Some).collect();
        let mut shuffled: Vec<Option<PlaylistItem>> = (0..slots.len()).map(|_| None).collect();
        if let Some(cur) = pinned {
            shuffled[cur] = slots[cur].take();
        }
        // Les positions mélangées reçoivent, dans l'ordre, les éléments
        // restants pris dans leur ordre d'avant mélange.
        let mut remaining = slots.into_iter().flatten();
        for pos in positions {
            shuffled[pos] = remaining.next();
        }
        self.items = shuffled.into_iter().flatten().collect();
        debug_assert_eq!(self.current, pinned);
    }

    /// Annule le mélange et restaure l'ordre d'origine exact.
    /// `false` si la liste n'était pas mélangée.
    pub fn unshuffle(&mut self) -> bool {
        let Some(original) = self.original_order.take() else {
            return false;
        };
        let current_path = self.current_item().map(|i| i.path.clone());
        let mut pool: Vec<Option<PlaylistItem>> =
            std::mem::take(&mut self.items).into_iter().map(Some).collect();
        let mut restored: Vec<PlaylistItem> = Vec::with_capacity(pool.len());
        for path in &original {
            if let Some(slot) = pool.iter_mut().find(|s| s.as_ref().is_some_and(|i| &i.path == path)) {
                restored.push(slot.take().expect("slot vérifié non vide"));
            }
        }
        // Filet de sécurité : tout élément absent de l'ordre mémorisé
        // (ne devrait pas arriver, les ajouts y sont inscrits) est conservé.
        restored.extend(pool.into_iter().flatten());
        self.items = restored;
        self.current = current_path.and_then(|p| self.items.iter().position(|i| i.path == p));
        self.sort_mode = None;
        true
    }

    /// Active ou désactive le mélange. Renvoie l'état après bascule.
    pub fn toggle_shuffle(&mut self, seed: u64) -> bool {
        if self.is_shuffled() {
            self.unshuffle();
            false
        } else {
            self.shuffle(seed);
            true
        }
    }

    /// Passe manuellement à l'élément suivant et renvoie son index.
    ///
    /// En fin de liste : reboucle au début seulement en boucle liste
    /// (en boucle fichier, « suivant » manuel avance quand même, il ne
    /// rejoue pas le fichier). Sans élément courant, sélectionne le premier.
    /// `None` s'il n'y a nulle part où aller (le courant ne bouge pas).
    pub fn next(&mut self) -> Option<usize> {
        if self.items.is_empty() {
            return None;
        }
        let next = match self.current {
            None => 0,
            Some(cur) if cur + 1 < self.items.len() => cur + 1,
            Some(_) if self.loop_mode == LoopMode::Playlist => 0,
            Some(_) => return None,
        };
        self.current = Some(next);
        Some(next)
    }

    /// Passe manuellement à l'élément précédent et renvoie son index.
    /// En début de liste, reboucle à la fin seulement en boucle liste.
    /// Sans élément courant, sélectionne le dernier.
    pub fn previous(&mut self) -> Option<usize> {
        if self.items.is_empty() {
            return None;
        }
        let prev = match self.current {
            None => self.items.len() - 1,
            Some(cur) if cur > 0 => cur - 1,
            Some(_) if self.loop_mode == LoopMode::Playlist => self.items.len() - 1,
            Some(_) => return None,
        };
        self.current = Some(prev);
        Some(prev)
    }

    /// À appeler quand l'élément courant se termine tout seul : renvoie
    /// l'index à lire ensuite, ou `None` si la lecture doit s'arrêter.
    ///
    /// Boucle fichier : rejoue le courant. Boucle liste : avance en
    /// rebouclant. Sans boucle : avance, puis `None` en fin de liste
    /// (le courant reste le dernier élément).
    pub fn advance_on_end(&mut self) -> Option<usize> {
        let cur = self.current?;
        match self.loop_mode {
            LoopMode::File => Some(cur),
            LoopMode::Playlist => self.next(),
            LoopMode::Off => {
                if cur + 1 < self.items.len() {
                    self.current = Some(cur + 1);
                    Some(cur + 1)
                } else {
                    None
                }
            }
        }
    }
}

/// Ligne affichée de la sidebar playlist : en-tête de
/// groupe IPTV repliable ou entrée réelle. La carte
/// lignes affichées → indices réels est la seule source
/// du remappage (clic, sélection, glisser, menu de
/// ligne), comme `history::HistoryRow` pour
/// l'historique : un en-tête ou un repli ne peut donc
/// jamais faire agir une action sur le voisin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlaylistDisplayRow {
    Header {
        /// Clé stable du groupe (voir
        /// [`playlist_group_key`]), portée par l'état
        /// replié persisté.
        key: String,
        /// Nom du groupe annoncé par la source de
        /// l'utilisateur, `None` pour le tronçon sans
        /// groupe (libellé composé par l'appelant,
        /// langue comprise).
        label: Option<String>,
        /// Nombre d'entrées du tronçon, replié compris.
        count: usize,
        /// Déplié à l'écran : faux seulement si le groupe
        /// est replié et ne contient pas le courant.
        expanded: bool,
        /// Indice réel de la première entrée du tronçon
        /// (cible d'un dépôt sur l'en-tête).
        first_index: usize,
        /// Le tronçon contient l'élément en cours :
        /// toujours déplié, jamais repliable tant qu'il
        /// joue, pour le garder visible.
        contains_current: bool,
    },
    Entry {
        index: usize,
    },
}

/// Clé d'état replié d'un groupe playlist : préfixée
/// pour que le tronçon sans groupe (`group:`) ne puisse
/// jamais entrer en collision avec un vrai groupe du
/// même nom affiché. Nom rogné, casse gardée : « Sport »
/// et « sport » restent deux groupes annoncés distincts.
pub fn playlist_group_key(group: Option<&str>) -> String {
    playlist_section_key(None, group)
}

/// Clé d'état replié d'un tronçon source + groupe :
/// deux listes de l'utilisateur portant le même groupe
/// restent deux tronçons distincts, repliables
/// séparément. Sans source, la clé historique
/// `group:…` est gardée telle quelle.
pub fn playlist_section_key(
    source: Option<&str>,
    group: Option<&str>,
) -> String {
    let group = group.map(str::trim).filter(|g| !g.is_empty());
    match source.map(str::trim).filter(|s| !s.is_empty()) {
        // Longueur préfixée : un groupe contenant
        // « |group: » ne peut pas forger la clé d'un
        // autre tronçon.
        Some(source) => format!(
            "source:{}:{source}|group:{}",
            source.chars().count(),
            group.unwrap_or_default()),
        None => match group {
            Some(name) => format!("group:{name}"),
            None => "group:".to_string(),
        },
    }
}

/// Groupe normalisé d'un élément : nom rogné non vide,
/// sinon sans groupe.
fn playlist_group_of(item: &PlaylistItem) -> Option<String> {
    item.group
        .as_deref()
        .map(str::trim)
        .filter(|g| !g.is_empty())
        .map(str::to_string)
}

/// Source nommée normalisée d'un élément.
fn playlist_source_of(item: &PlaylistItem) -> Option<String> {
    item.source
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Identité d'un tronçon affiché : source nommée et
/// groupe. Deux sources au même groupe ne fusionnent
/// jamais ; l'ordre réel n'est jamais réécrit.
fn playlist_section_of(
    item: &PlaylistItem,
) -> (Option<String>, Option<String>) {
    (playlist_source_of(item), playlist_group_of(item))
}

/// Libellé d'en-tête d'un tronçon : « Source · Groupe »,
/// source seule, groupe seul, ou `None` sans les deux
/// (libellé « Sans groupe » composé par l'appelant).
fn playlist_section_label(
    section: &(Option<String>, Option<String>),
) -> Option<String> {
    match section {
        (Some(source), Some(group)) => {
            Some(format!("{source} · {group}"))
        }
        (Some(source), None) => Some(source.clone()),
        (None, Some(group)) => Some(group.clone()),
        (None, None) => None,
    }
}

/// Un tronçon mérite un en-tête dès qu'une source ou
/// un groupe est annoncé ; sinon affichage historique.
fn playlist_has_sections(items: &[PlaylistItem]) -> bool {
    items.iter().any(|item| {
        playlist_source_of(item).is_some()
            || playlist_group_of(item).is_some()
    })
}

/// Plafond de favoris playlist persistés : assez pour
/// les chaînes et films préférés d'une grande liste,
/// borné pour que le fichier de préférences reste léger.
pub const PLAYLIST_FAVORITES_MAX: usize = 512;

/// Clé de favori d'une entrée : empreinte double
/// (FNV-1a + SplitMix des octets) de la clé de
/// dédoublonnage du chemin. L'adresse elle-même n'est
/// jamais persistée : une liste IPTV propre à
/// l'utilisateur peut porter un jeton dans son adresse,
/// il ne doit pas finir en clair dans les préférences.
/// Même entrée rechargée = même empreinte ; deux
/// adresses différentes = empreintes différentes en
/// pratique (128 bits affichés).
pub fn playlist_favorite_key(path: &std::path::Path) -> String {
    let identity = crate::launch::dedup_key(
        &path.to_string_lossy());
    let mut fnv: u64 = 0xcbf2_9ce4_8422_2325;
    let mut mix: u64 = 0x9e37_79b9_7f4a_7c15;
    for byte in identity.bytes() {
        fnv ^= u64::from(byte);
        fnv = fnv.wrapping_mul(0x0000_0100_0000_01b3);
        mix = mix.wrapping_add(u64::from(byte));
        mix = (mix ^ (mix >> 30))
            .wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mix = (mix ^ (mix >> 27))
            .wrapping_mul(0x94d0_49bb_1331_11eb);
        mix ^= mix >> 31;
    }
    format!("fav:{fnv:016x}{mix:016x}")
}

/// Cette entrée est-elle favorite ?
pub fn playlist_is_favorite(
    favorites: &[String], item: &PlaylistItem,
) -> bool {
    path_is_favorite(favorites, &item.path)
}

/// Même verdict pour un chemin seul (média en cours hors
/// playlist affichée) : même empreinte, même liste.
pub fn path_is_favorite(
    favorites: &[String], path: &std::path::Path,
) -> bool {
    let key = playlist_favorite_key(path);
    favorites.iter().any(|fav| *fav == key)
}

/// Nombre de favoris réellement présents dans la
/// playlist affichée : les favoris orphelins (liste
/// retirée, fichier déplacé) ne gonflent pas le
/// compteur, et une même entrée en double ne compte
/// qu'une fois. C'est ce nombre que le bouton filtre
/// annonce, jamais le plafond persisté.
pub fn playlist_favorites_present_count(
    items: &[PlaylistItem], favorites: &[String],
) -> usize {
    let favs: std::collections::HashSet<&str> =
        favorites.iter().map(String::as_str).collect();
    let mut seen = std::collections::HashSet::new();
    items.iter().filter(|item| {
        let key = playlist_favorite_key(&item.path);
        favs.contains(key.as_str()) && seen.insert(key)
    }).count()
}

/// Libellé Narrator du bouton filtre favoris, compte
/// des favoris présents compris, singulier et pluriel
/// FR/EN, zéro dit honnêtement.
pub fn playlist_favorites_filter_label(
    present: usize, only: bool, en: bool,
) -> String {
    let count = if en {
        format!("{present} favorite{} in this playlist",
            if present == 1 { "" } else { "s" })
    } else {
        format!("{present} favori{} dans cette playlist",
            if present == 1 { "" } else { "s" })
    };
    match (only, en) {
        (true, true) => format!(
            "Favorites only: on, {count}. Activate to show the whole playlist"),
        (true, false) => format!(
            "Favoris seulement : actif, {count}. Activer pour montrer toute la playlist"),
        (false, true) => format!(
            "Show favorites only, {count}"),
        (false, false) => format!(
            "Montrer les favoris seulement, {count}"),
    }
}

/// Bascule un favori : `Some(true)` ajouté,
/// `Some(false)` retiré, `None` refusé au plafond
/// (jamais d'éviction silencieuse d'un ancien favori).
pub fn toggle_playlist_favorite(
    favorites: &mut Vec<String>, item: &PlaylistItem,
) -> Option<bool> {
    toggle_path_favorite(favorites, &item.path)
}

/// Bascule par chemin seul (média en cours) : mêmes
/// règles que l'étoile playlist, plafond dit sans
/// éviction, adresse jamais persistée.
pub fn toggle_path_favorite(
    favorites: &mut Vec<String>, path: &std::path::Path,
) -> Option<bool> {
    let key = playlist_favorite_key(path);
    if let Some(pos) =
        favorites.iter().position(|fav| *fav == key)
    {
        favorites.remove(pos);
        return Some(false);
    }
    if favorites.len() >= PLAYLIST_FAVORITES_MAX {
        return None;
    }
    favorites.push(key);
    Some(true)
}

/// Lignes affichées de la playlist, groupes IPTV en
/// en-têtes repliables façon source-list IINA.
///
/// Règles, toutes testées ci-dessous :
/// - aucun élément groupé = entrées seules, exactement
///   l'affichage historique (films locaux inchangés) ;
/// - sinon un en-tête par tronçon consécutif de même
///   groupe, tronçon sans groupe compris : l'ordre réel
///   n'est jamais réécrit pour regrouper, donc tri,
///   mélange et glisser gardent leur sens, et un même
///   nom revenu plus loin rouvre un en-tête (même clé :
///   replier l'un replie l'autre, un seul état par nom) ;
/// - groupe replié = en-tête seul, entrées cachées mais
///   comptées ; le groupe du courant est toujours
///   déplié à l'écran même si son état persisté est
///   replié (dépliage automatique temporaire : quand le
///   courant part ailleurs, le repli choisi revient) ;
/// - `current` hors limites = aucun courant, aucun
///   dépliage forcé deviné.
pub fn playlist_display_rows(
    items: &[PlaylistItem],
    collapsed: &[String],
    current: Option<usize>,
) -> Vec<PlaylistDisplayRow> {
    if !playlist_has_sections(items) {
        return (0..items.len())
            .map(|index| PlaylistDisplayRow::Entry { index })
            .collect();
    }
    let current = current.filter(|cur| *cur < items.len());
    let mut rows = Vec::with_capacity(items.len() + 1);
    let mut start = 0;
    while start < items.len() {
        let section = playlist_section_of(&items[start]);
        let label = playlist_section_label(&section);
        let mut end = start + 1;
        while end < items.len()
            && playlist_section_of(&items[end]) == section
        {
            end += 1;
        }
        let key = playlist_section_key(
            section.0.as_deref(), section.1.as_deref());
        let contains_current = current
            .is_some_and(|cur| (start..end).contains(&cur));
        let expanded =
            contains_current || !collapsed.iter().any(|k| *k == key);
        rows.push(PlaylistDisplayRow::Header {
            key,
            label,
            count: end - start,
            expanded,
            first_index: start,
            contains_current,
        });
        if expanded {
            rows.extend(
                (start..end)
                    .map(|index| PlaylistDisplayRow::Entry { index }),
            );
        }
        start = end;
    }
    rows
}

/// Recherche playlist façon IINA, dépassée pour les
/// grandes listes IPTV propres à l'utilisateur :
/// requête pliée (casse et accents ignorés, même
/// `fold_text` que l'historique), chaque mot doit se
/// retrouver dans le titre ou le groupe. Requête vide
/// ou blanche = [`playlist_display_rows`] exacte,
/// repli compris. Pendant la recherche, les groupes
/// sont toujours dépliés à l'écran (l'état replié
/// persisté n'est jamais touché et revient quand la
/// recherche s'efface), seuls les tronçons avec au
/// moins un résultat gardent leur en-tête, et le
/// compte de l'en-tête dit les résultats du tronçon,
/// pas son total caché. Les indices restent les
/// indices réels : clic, sélection, menu et boutons
/// monter/descendre visent toujours la bonne entrée.
pub fn playlist_display_rows_filtered(
    items: &[PlaylistItem],
    collapsed: &[String],
    current: Option<usize>,
    query: &str,
) -> Vec<PlaylistDisplayRow> {
    playlist_display_rows_filtered_favorites(
        items, collapsed, current, query, false, &[])
}

/// Même filtrage, plus le filtre favoris seulement :
/// requête et favoris se cumulent (les deux doivent
/// passer), groupes dépliés à l'écran dès qu'un filtre
/// est actif, état replié persisté jamais touché,
/// indices réels gardés. Favoris seuls sans requête =
/// seulement les entrées étoilées, en-têtes des
/// tronçons avec au moins un favori.
pub fn playlist_display_rows_filtered_favorites(
    items: &[PlaylistItem],
    collapsed: &[String],
    current: Option<usize>,
    query: &str,
    favorites_only: bool,
    favorites: &[String],
) -> Vec<PlaylistDisplayRow> {
    let tokens: Vec<String> = fold_text(query)
        .split_whitespace()
        .map(str::to_string)
        .collect();
    if tokens.is_empty() && !favorites_only {
        return playlist_display_rows(items, collapsed, current);
    }
    let matches = |item: &PlaylistItem| {
        if favorites_only
            && !playlist_is_favorite(favorites, item)
        {
            return false;
        }
        let haystack = fold_text(&format!(
            "{} {} {}",
            item.title,
            item.group.as_deref().unwrap_or_default(),
            item.source.as_deref().unwrap_or_default()
        ));
        tokens.iter().all(|token| haystack.contains(token))
    };
    if !playlist_has_sections(items) {
        return items
            .iter()
            .enumerate()
            .filter(|(_, item)| matches(item))
            .map(|(index, _)| PlaylistDisplayRow::Entry { index })
            .collect();
    }
    let current = current.filter(|cur| *cur < items.len());
    let mut rows = Vec::new();
    let mut start = 0;
    while start < items.len() {
        let section = playlist_section_of(&items[start]);
        let label = playlist_section_label(&section);
        let mut end = start + 1;
        while end < items.len()
            && playlist_section_of(&items[end]) == section
        {
            end += 1;
        }
        let hits: Vec<usize> = (start..end)
            .filter(|index| matches(&items[*index]))
            .collect();
        if !hits.is_empty() {
            rows.push(PlaylistDisplayRow::Header {
                key: playlist_section_key(
                    section.0.as_deref(),
                    section.1.as_deref()),
                label,
                count: hits.len(),
                expanded: true,
                first_index: hits[0],
                contains_current: current
                    .is_some_and(|cur| (start..end).contains(&cur)),
            });
            rows.extend(
                hits.into_iter()
                    .map(|index| PlaylistDisplayRow::Entry { index }),
            );
        }
        start = end;
    }
    rows
}

/// Compteur compact de la recherche playlist, affiché
/// dans la pilule de recherche : résultats visibles sur
/// total réel, pour savoir d'un coup d'œil si une grande
/// liste IPTV est vraiment filtrée. Requête vide ou
/// blanche = aucun compteur (la liste entière parle
/// d'elle-même, pied de panneau inchangé). Le compte
/// vient des lignes affichées, jamais d'un second
/// filtrage qui pourrait diverger ; borné au total en
/// défense si l'appelant passe un compte périmé.
pub fn search_results_label(
    results: usize,
    total: usize,
    query: &str,
    en: bool,
) -> Option<String> {
    if fold_text(query).split_whitespace().next().is_none() {
        return None;
    }
    Some(format!(
        "{}/{}",
        group_thousands(results.min(total), en),
        group_thousands(total, en)))
}

/// Nombre groupé par milliers pour le compteur :
/// espace fine insécable en français, virgule en
/// anglais, jamais de badge illisible sur une très
/// grande liste IPTV.
fn group_thousands(n: usize, en: bool) -> String {
    let digits = n.to_string();
    let sep = if en { "," } else { "\u{202f}" };
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push_str(sep);
        }
        out.push(c);
    }
    out
}

/// Version complète du compteur pour Narrator : le
/// compact « 12/500 » lu en toutes lettres, singulier
/// et pluriel FR/EN, même borne et même silence sans
/// requête que la version compacte.
pub fn search_results_label_full(
    results: usize,
    total: usize,
    query: &str,
    en: bool,
) -> Option<String> {
    if fold_text(query).split_whitespace().next().is_none() {
        return None;
    }
    let results = results.min(total);
    let results_label = group_thousands(results, en);
    let total_label = group_thousands(total, en);
    Some(if en {
        if results == 1 {
            format!("1 result out of {total_label}")
        } else {
            format!("{results_label} results out of {total_label}")
        }
    } else if results <= 1 {
        format!("{results_label} résultat sur {total_label}")
    } else {
        format!("{results_label} résultats sur {total_label}")
    })
}

/// Alias playlist du compteur générique : même
/// libellé, nom gardé pour les appels playlist.
pub fn playlist_search_results_label(
    results: usize, total: usize, query: &str, en: bool,
) -> Option<String> {
    search_results_label(results, total, query, en)
}

pub fn playlist_search_results_label_full(
    results: usize, total: usize, query: &str, en: bool,
) -> Option<String> {
    search_results_label_full(results, total, query, en)
}

/// Alias historique du compteur générique : la sidebar
/// Historique dit aussi résultats/total pendant une
/// recherche, comme la playlist (règle n°3, dépasser
/// IINA sans empiler un second modèle).
pub fn history_search_results_label(
    results: usize, total: usize, query: &str, en: bool,
) -> Option<String> {
    search_results_label(results, total, query, en)
}

pub fn history_search_results_label_full(
    results: usize, total: usize, query: &str, en: bool,
) -> Option<String> {
    search_results_label_full(results, total, query, en)
}

/// La playlist s'affiche-t-elle avec des en-têtes de
/// groupes ? (au moins un groupe annoncé)
pub fn playlist_is_grouped(rows: &[PlaylistDisplayRow]) -> bool {
    rows.iter()
        .any(|row| matches!(row, PlaylistDisplayRow::Header { .. }))
}

/// Indice réel de la ligne affichée, `None` pour un
/// en-tête ou hors limites : aucune action d'entrée ne
/// peut partir d'un en-tête.
pub fn playlist_entry_at_display(
    rows: &[PlaylistDisplayRow],
    display: usize,
) -> Option<usize> {
    match rows.get(display) {
        Some(PlaylistDisplayRow::Entry { index }) => Some(*index),
        _ => None,
    }
}

/// Ligne affichée d'une entrée réelle, `None` si elle
/// est cachée dans un groupe replié (ou absente) :
/// l'appelant refuse alors l'action en le disant, il ne
/// vise jamais la ligne voisine.
pub fn playlist_display_row_of_entry(
    rows: &[PlaylistDisplayRow],
    index: usize,
) -> Option<usize> {
    rows.iter().position(|row| {
        matches!(row, PlaylistDisplayRow::Entry { index: i } if *i == index)
    })
}

/// Glisser playlist en coordonnées affichées → indices
/// réels `(from, to)` finaux, sémantique
/// `Playlist::move_item` / `move_selected_to` inchangée.
/// Déposer sur un en-tête vise le début de son tronçon :
/// en descendant, juste avant sa première entrée (fin du
/// tronçon précédent) ; en remontant, à sa première
/// place. Groupe replié compris : sa première entrée
/// cachée porte la cible, le dépôt reste donc possible
/// sans déplier. `from` en-tête ou hors limites, cible
/// hors limites : `None`, aucun geste deviné.
pub fn playlist_drag_real(
    rows: &[PlaylistDisplayRow],
    from_display: usize,
    to_display: usize,
) -> Option<(usize, usize)> {
    let from = playlist_entry_at_display(rows, from_display)?;
    let to = match rows.get(to_display)? {
        PlaylistDisplayRow::Entry { index } => *index,
        PlaylistDisplayRow::Header { first_index, .. } => {
            if from < *first_index {
                first_index.checked_sub(1)?
            } else {
                *first_index
            }
        }
    };
    Some((from, to))
}

/// Résultat d'une bascule de repli de groupe playlist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaylistGroupToggle {
    Collapsed,
    Expanded,
    /// Groupe du courant : refusé, le courant reste
    /// visible (l'appelant le dit en notice).
    RefusedCurrent,
}

/// Bascule l'état replié d'un groupe dans la liste
/// persistée : présent = déplier (retirer), absent =
/// replier (ajouter), jamais de doublon. Replier le
/// groupe du courant est refusé sans toucher la liste.
pub fn toggle_playlist_collapsed(
    collapsed: &mut Vec<String>,
    key: &str,
    contains_current: bool,
) -> PlaylistGroupToggle {
    if let Some(pos) = collapsed.iter().position(|k| k == key) {
        collapsed.remove(pos);
        PlaylistGroupToggle::Expanded
    } else if contains_current {
        PlaylistGroupToggle::RefusedCurrent
    } else {
        collapsed.push(key.to_string());
        // Plafond : les replis les plus anciens sortent,
        // jamais celui qui vient d'être choisi.
        while collapsed.len() > PLAYLIST_COLLAPSED_GROUPS_MAX {
            collapsed.remove(0);
        }
        PlaylistGroupToggle::Collapsed
    }
}

/// Tout déplier / tout replier les groupes de la
/// playlist affichée, pour les grandes listes IPTV :
/// - déplier retire seulement les clés des tronçons
///   présents, les replis d'autres listes sont gardés ;
/// - replier ajoute chaque clé présente une fois,
///   sauf le tronçon du courant qui reste visible ;
/// - sans groupe ni source, aucun état fantôme ;
/// - plafond persisté respecté, les clés déjà là et
///   celles de cette liste passent avant les anciennes
///   d'autres listes seulement si le plafond force.
/// Retourne le nombre de tronçons dont l'état a changé.
pub fn set_playlist_collapsed_all(
    collapsed: &mut Vec<String>,
    items: &[PlaylistItem],
    current: Option<usize>,
    expand: bool,
) -> usize {
    if !playlist_has_sections(items) {
        return 0;
    }
    let current = current.filter(|cur| *cur < items.len());
    let current_key = current.map(|cur| {
        let section = playlist_section_of(&items[cur]);
        playlist_section_key(
            section.0.as_deref(), section.1.as_deref())
    });
    let mut keys: Vec<String> = Vec::new();
    for item in items {
        let section = playlist_section_of(item);
        let key = playlist_section_key(
            section.0.as_deref(), section.1.as_deref());
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    if expand {
        let before = collapsed.len();
        collapsed.retain(|key| !keys.contains(key));
        while collapsed.len() > PLAYLIST_COLLAPSED_GROUPS_MAX {
            collapsed.remove(0);
        }
        return before - collapsed.len();
    }
    // Le groupe du courant reste déplié pour de vrai :
    // un ancien repli persisté est retiré, sinon il
    // se refermerait dès que le courant part ailleurs.
    let mut changed = 0;
    if let Some(key) = &current_key {
        if let Some(pos) =
            collapsed.iter().position(|k| k == key)
        {
            collapsed.remove(pos);
            changed += 1;
        }
    }
    for key in keys {
        if Some(&key) == current_key.as_ref() {
            continue;
        }
        // Clé déjà repliée : rafraîchie en fin de liste,
        // le plafond évince d'abord les replis anciens
        // d'autres listes, pas ceux qu'on vient de viser.
        if let Some(pos) =
            collapsed.iter().position(|k| *k == key)
        {
            let key = collapsed.remove(pos);
            collapsed.push(key);
        } else {
            collapsed.push(key);
            changed += 1;
        }
    }
    while collapsed.len() > PLAYLIST_COLLAPSED_GROUPS_MAX {
        collapsed.remove(0);
    }
    changed
}

/// Plafond de groupes repliés persistés : au-delà, les
/// plus anciens sortent (une liste IPTV géante ne doit
/// pas faire grossir le fichier de préférences sans
/// fin). Le dépliage automatique du courant ne dépend
/// pas de ce plafond.
pub const PLAYLIST_COLLAPSED_GROUPS_MAX: usize = 128;

// ---------------------------------------------------------------------------
// 2. Chapitres
// ---------------------------------------------------------------------------

/// Un chapitre : titre et instant de début, en secondes depuis le début.
#[derive(Clone, Debug, PartialEq)]
pub struct Chapter {
    pub title: String,
    pub start_secs: f64,
}

impl Chapter {
    pub fn new(title: impl Into<String>, start_secs: f64) -> Self {
        Self { title: title.into(), start_secs }
    }
}

/// Au-delà de ce délai dans un chapitre, « précédent » revient au début du
/// chapitre courant plutôt qu'au chapitre d'avant (comportement habituel
/// des lecteurs).
pub const CHAPTER_PREVIOUS_RESTART_SECS: f64 = 2.0;

const CHAPTER_EPSILON: f64 = 1e-9;

/// Liste de chapitres triée par instant de début croissant, sans doublon
/// d'instant. Les instants invalides (NaN, infini) sont écartés, les
/// négatifs ramenés à 0, les titres vides remplacés par « Chapitre N ».
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chapters {
    items: Vec<Chapter>,
}

impl Chapters {
    pub fn new(chapters: impl IntoIterator<Item = Chapter>) -> Self {
        let mut items: Vec<Chapter> = chapters
            .into_iter()
            .filter(|c| c.start_secs.is_finite())
            .map(|mut c| {
                c.start_secs = c.start_secs.max(0.0);
                c
            })
            .collect();
        // Tri stable : à instant égal, la première occurrence fournie gagne.
        items.sort_by(|a, b| a.start_secs.partial_cmp(&b.start_secs).expect("fini vérifié"));
        items.dedup_by(|b, a| (b.start_secs - a.start_secs).abs() <= CHAPTER_EPSILON);
        for (i, chapter) in items.iter_mut().enumerate() {
            if chapter.title.trim().is_empty() {
                chapter.title = format!("Chapitre {}", i + 1);
            }
        }
        Self { items }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn chapters(&self) -> &[Chapter] {
        &self.items
    }

    pub fn get(&self, index: usize) -> Option<&Chapter> {
        self.items.get(index)
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// Insère un chapitre en gardant le tri. `false` si l'instant est
    /// invalide ou déjà occupé par un autre chapitre.
    pub fn add(&mut self, chapter: Chapter) -> bool {
        if !chapter.start_secs.is_finite() {
            return false;
        }
        let start = chapter.start_secs.max(0.0);
        if self.items.iter().any(|c| (c.start_secs - start).abs() <= CHAPTER_EPSILON) {
            return false;
        }
        let pos = self.items.partition_point(|c| c.start_secs < start);
        let title = if chapter.title.trim().is_empty() {
            format!("Chapitre {}", pos + 1)
        } else {
            chapter.title
        };
        self.items.insert(pos, Chapter { title, start_secs: start });
        true
    }

    /// Index du chapitre courant à la position `position_secs` : le dernier
    /// chapitre commencé. `None` avant le premier chapitre, ou si la
    /// position est invalide.
    pub fn current_index_at(&self, position_secs: f64) -> Option<usize> {
        if !position_secs.is_finite() {
            return None;
        }
        let started = self
            .items
            .partition_point(|c| c.start_secs <= position_secs + CHAPTER_EPSILON);
        started.checked_sub(1)
    }

    pub fn current_at(&self, position_secs: f64) -> Option<&Chapter> {
        self.current_index_at(position_secs).and_then(|i| self.items.get(i))
    }

    /// Index du chapitre suivant la position : le premier chapitre qui
    /// commence strictement après elle. Depuis exactement le début d'un
    /// chapitre, c'est donc le chapitre d'après.
    pub fn next_index_at(&self, position_secs: f64) -> Option<usize> {
        if !position_secs.is_finite() {
            return None;
        }
        let idx = self
            .items
            .partition_point(|c| c.start_secs <= position_secs + CHAPTER_EPSILON);
        (idx < self.items.len()).then_some(idx)
    }

    /// Index visé par « chapitre précédent » à la position donnée : début du
    /// chapitre courant si on y est depuis plus de
    /// [`CHAPTER_PREVIOUS_RESTART_SECS`], sinon chapitre d'avant.
    /// `None` avant le premier chapitre ou au tout début du premier.
    pub fn previous_index_at(&self, position_secs: f64) -> Option<usize> {
        let current = self.current_index_at(position_secs)?;
        let into_chapter = position_secs - self.items[current].start_secs;
        if into_chapter > CHAPTER_PREVIOUS_RESTART_SECS {
            Some(current)
        } else {
            current.checked_sub(1)
        }
    }

    /// Durée du chapitre `index`. Pour le dernier chapitre, il faut la durée
    /// totale du média ; sans elle (ou invalide), `None`.
    pub fn duration_of(&self, index: usize, media_duration_secs: Option<f64>) -> Option<f64> {
        let chapter = self.items.get(index)?;
        let end = match self.items.get(index + 1) {
            Some(next) => next.start_secs,
            None => media_duration_secs.filter(|d| d.is_finite())?,
        };
        Some((end - chapter.start_secs).max(0.0))
    }
}

// ---------------------------------------------------------------------------
// 3. Réglages rapides
// ---------------------------------------------------------------------------

/// Onglets du panneau de réglages rapides, façon IINA.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum QuickTab {
    #[default]
    Layout,
    Video,
    Audio,
    Subtitles,
}

impl QuickTab {
    pub const ALL: [QuickTab; 4] = [
        QuickTab::Layout,
        QuickTab::Video,
        QuickTab::Audio,
        QuickTab::Subtitles,
    ];

    pub fn label(self) -> &'static str {
        match self {
            QuickTab::Layout => "Mise en page",
            QuickTab::Video => "Vidéo",
            QuickTab::Audio => "Audio",
            QuickTab::Subtitles => "Sous-titres",
        }
    }

    /// Identifiants des champs affichés dans l'onglet, dans l'ordre.
    pub fn field_ids(self) -> &'static [&'static str] {
        match self {
            QuickTab::Layout => &["aspect_ratio", "rotation"],
            QuickTab::Video => &[
                "speed",
                "brightness",
                "contrast",
                "saturation",
                "gamma",
                "hue",
            ],
            QuickTab::Audio => &["audio_delay", "equalizer"],
            QuickTab::Subtitles => &["sub_delay", "sub_scale", "sub_pos", "secondary_sub_pos"],
        }
    }
}

/// Format d'image forcé. `Auto` laisse le format d'origine de la vidéo.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AspectRatio {
    #[default]
    Auto,
    Ratio16_9,
    Ratio16_10,
    Ratio4_3,
    Ratio3_2,
    Ratio21_9,
    Ratio2_35_1,
    Ratio1_1,
}

impl AspectRatio {
    pub const ALL: [AspectRatio; 8] = [
        AspectRatio::Auto,
        AspectRatio::Ratio16_9,
        AspectRatio::Ratio16_10,
        AspectRatio::Ratio4_3,
        AspectRatio::Ratio3_2,
        AspectRatio::Ratio21_9,
        AspectRatio::Ratio2_35_1,
        AspectRatio::Ratio1_1,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AspectRatio::Auto => "Automatique",
            AspectRatio::Ratio16_9 => "16:9",
            AspectRatio::Ratio16_10 => "16:10",
            AspectRatio::Ratio4_3 => "4:3",
            AspectRatio::Ratio3_2 => "3:2",
            AspectRatio::Ratio21_9 => "21:9",
            AspectRatio::Ratio2_35_1 => "2,35:1",
            AspectRatio::Ratio1_1 => "1:1",
        }
    }

    /// Valeur de la propriété mpv `video-aspect-override`
    /// (`-1` = format d'origine).
    pub fn mpv_value(self) -> &'static str {
        match self {
            AspectRatio::Auto => "-1",
            AspectRatio::Ratio16_9 => "16:9",
            AspectRatio::Ratio16_10 => "16:10",
            AspectRatio::Ratio4_3 => "4:3",
            AspectRatio::Ratio3_2 => "3:2",
            AspectRatio::Ratio21_9 => "21:9",
            AspectRatio::Ratio2_35_1 => "2.35:1",
            AspectRatio::Ratio1_1 => "1:1",
        }
    }
}

/// Rotation de l'image, par quarts de tour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Rotation {
    #[default]
    Deg0,
    Deg90,
    Deg180,
    Deg270,
}

impl Rotation {
    pub const ALL: [Rotation; 4] = [
        Rotation::Deg0,
        Rotation::Deg90,
        Rotation::Deg180,
        Rotation::Deg270,
    ];

    pub fn degrees(self) -> i32 {
        match self {
            Rotation::Deg0 => 0,
            Rotation::Deg90 => 90,
            Rotation::Deg180 => 180,
            Rotation::Deg270 => 270,
        }
    }

    /// Quart de tour suivant (0 → 90 → 180 → 270 → 0).
    pub fn cycle(self) -> Rotation {
        match self {
            Rotation::Deg0 => Rotation::Deg90,
            Rotation::Deg90 => Rotation::Deg180,
            Rotation::Deg180 => Rotation::Deg270,
            Rotation::Deg270 => Rotation::Deg0,
        }
    }

    /// Rotation correspondant à un angle multiple de 90 (normalisé),
    /// `None` sinon.
    pub fn from_degrees(degrees: i32) -> Option<Rotation> {
        match degrees.rem_euclid(360) {
            0 => Some(Rotation::Deg0),
            90 => Some(Rotation::Deg90),
            180 => Some(Rotation::Deg180),
            270 => Some(Rotation::Deg270),
            _ => None,
        }
    }
}

/// Bornes des réglages rapides (celles des propriétés mpv correspondantes).
pub const SPEED_MIN: f64 = 0.25;
pub const SPEED_MAX: f64 = 4.0;
pub const SPEED_PRESETS: [f64; 6] = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0];
/// Luminosité / contraste / saturation / gamma / teinte chez mpv : -100..=100.
pub const ADJUSTMENT_MIN: i32 = -100;
pub const ADJUSTMENT_MAX: i32 = 100;
pub const DELAY_MIN_SECS: f64 = -10.0;
pub const DELAY_MAX_SECS: f64 = 10.0;
/// Précision du glisser des délais audio/sous-titres
/// façon IINA (champ délai du panneau rapide) : un
/// dixième de seconde, jamais une fraction que les
/// anciennes rangées +/− de 0,1 s n'auraient pas produite.
pub const DELAY_DRAG_STEP_SECS: f64 = 0.1;
/// Pas Narrator/molette des délais : un demi-seconde,
/// assez grand pour traverser la plage sans répéter
/// deux cents fois le dixième du glisser.
pub const DELAY_NARRATOR_STEP_SECS: f64 = 0.5;
pub const SUB_SCALE_MIN: f64 = 0.5;
pub const SUB_SCALE_MAX: f64 = 2.0;
/// Taille des sous-titres en pour cent dans le panneau
/// rapide (curseur 50..200 %, pas Narrator 5 %) : même
/// plage que le champ Réglages, convertie en facteur
/// mpv `sub-scale` à l'application.
pub const SUB_SCALE_MIN_PERCENT: f64 = 50.0;
pub const SUB_SCALE_MAX_PERCENT: f64 = 200.0;
pub const SUB_SCALE_NARRATOR_STEP_PERCENT: f64 = 5.0;
/// Position verticale des sous-titres façon IINA
/// (propriété mpv `sub-pos`) : 0 = haut de l'image,
/// 100 = bas (défaut mpv/IINA), pas du panneau rapide.
pub const SUB_POS_MIN: f64 = 0.0;
pub const SUB_POS_MAX: f64 = 100.0;
pub const SUB_POS_DEFAULT: f64 = 100.0;
pub const SUB_POS_STEP: f64 = 5.0;

/// Position assainie : bornée 0..=100, NaN/infini =
/// défaut bas (100), jamais une valeur que mpv refuse.
pub fn sanitize_sub_pos(value: f64) -> f64 {
    clamp_f64(value, SUB_POS_MIN, SUB_POS_MAX, SUB_POS_DEFAULT)
}

/// Position du sous-titre secondaire (`secondary-sub-pos`,
/// mpv 0.38+) : défaut haut (0), comportement historique
/// du secondaire au-dessus de l'image, pas identique.
pub const SECONDARY_SUB_POS_DEFAULT: f64 = 0.0;

pub fn sanitize_secondary_sub_pos(value: f64) -> f64 {
    clamp_f64(value, SUB_POS_MIN, SUB_POS_MAX, SECONDARY_SUB_POS_DEFAULT)
}

/// Même pas borné pour le secondaire, défaut haut si
/// la valeur courante est aberrante.
pub fn secondary_sub_pos_step(current: f64, steps: i32) -> f64 {
    sanitize_secondary_sub_pos(
        sanitize_secondary_sub_pos(current) + steps as f64 * SUB_POS_STEP)
}

/// Un pas du panneau rapide : `steps` positif descend
/// (vers 100), négatif monte (vers 0), borné aux extrêmes
/// sans reboucler.
pub fn sub_pos_step(current: f64, steps: i32) -> f64 {
    sanitize_sub_pos(sanitize_sub_pos(current) + steps as f64 * SUB_POS_STEP)
}

/// Pas fin du clavier r/R façon mpv (`add sub-pos ∓1`) :
/// 1 % par touche, borné sans rebouclage, pendant que
/// le panneau rapide avance par 5.
pub fn sub_pos_step_fine(current: f64, steps: i32) -> f64 {
    sanitize_sub_pos(sanitize_sub_pos(current) + steps as f64)
}

/// Remontée temporaire du sous-titre quand la barre de
/// lecture basse est visible, façon IINA : le texte passe
/// au-dessus de la barre au lieu de derrière, puis revient
/// exactement à la position choisie quand elle se masque.
/// `osc_top_frac` = haut de la barre en fraction de la
/// hauteur fenêtre (0..=1). On ne remonte jamais un
/// sous-titre déjà placé au-dessus de la barre, et la
/// remontée est plafonnée pour rester lisible en petite
/// fenêtre. Le réglage persisté n'est jamais modifié.
pub fn effective_sub_pos(user_pos: f64, osc_shown_bottom: bool, osc_top_frac: f64) -> f64 {
    let user = sanitize_sub_pos(user_pos);
    if !osc_shown_bottom || !osc_top_frac.is_finite() {
        return user;
    }
    // Marge de respiration au-dessus de la barre : 2 % de
    // la hauteur, plafonnée avec la remontée totale à 22 %.
    let ceiling = (osc_top_frac.clamp(0.0, 1.0) * 100.0 - 2.0)
        .max(user - 22.0)
        .clamp(0.0, 100.0);
    user.min(ceiling)
}

/// Fraction 0..=1 d'une valeur sur la piste d'un curseur
/// du panneau rapide (ajustements vidéo, bandes
/// d'égaliseur, positions de sous-titres) : bornée,
/// valeur aberrante ou plage vide = début de piste,
/// jamais une pastille hors piste. Miroir exact du
/// calcul d'affichage de `ui/app.slint`.
pub fn slider_fraction(value: f64, min: f64, max: f64) -> f64 {
    if !value.is_finite() || !min.is_finite() || !max.is_finite() || max <= min {
        return 0.0;
    }
    ((value.clamp(min, max) - min) / (max - min)).clamp(0.0, 1.0)
}

/// Valeur quantifiée d'un curseur du panneau rapide :
/// bornée aux extrêmes sans rebouclage, arrondie au pas
/// du domaine depuis le minimum (1 dB, 1 point
/// d'ajustement, 1 % de position ou de taille, 0,1 s de
/// délai) pour que le glisser, Narrator SetValue et la
/// molette ne produisent jamais de fraction que les
/// setters refuseraient ou arrondiraient en silence.
/// Valeur ou pas aberrants = minimum, jamais un saut
/// inventé ; zéro négatif normalisé pour l'affichage.
pub fn slider_quantize(value: f64, min: f64, max: f64, step: f64) -> f64 {
    if !min.is_finite() || !max.is_finite() || max <= min {
        return if min.is_finite() { min } else { 0.0 };
    }
    if !value.is_finite() || !step.is_finite() || step <= 0.0 {
        return min;
    }
    let quantized =
        (min + ((value.clamp(min, max) - min) / step).round() * step)
            .clamp(min, max);
    if quantized == 0.0 {
        0.0
    } else {
        quantized
    }
}

/// Valeur d'un curseur du panneau rapide depuis la
/// fraction du pointeur sur la piste, au pas du domaine.
/// Fraction aberrante = valeur minimale.
pub fn slider_value_from_fraction_step(
    fraction: f64,
    min: f64,
    max: f64,
    step: f64,
) -> f64 {
    if !min.is_finite() || !max.is_finite() || max <= min {
        return if min.is_finite() { min } else { 0.0 };
    }
    let fraction = if fraction.is_finite() {
        fraction.clamp(0.0, 1.0)
    } else {
        0.0
    };
    slider_quantize(min + fraction * (max - min), min, max, step)
}

/// Même valeur au pas entier historique (ajustements
/// vidéo, égaliseur, positions) : un seul modèle.
pub fn slider_value_from_fraction(
    fraction: f64,
    min: f64,
    max: f64,
) -> f64 {
    slider_value_from_fraction_step(fraction, min, max, 1.0)
}

/// Valeur d'un curseur vertical (bloc égaliseur) depuis
/// la position du pointeur sur la piste : haut = maximum,
/// bas = minimum, centre de la pastille aligné sur le
/// pointeur (demi-pastille retirée aux deux bouts, comme
/// le miroir Slint `1 - (mouse-y - 5px) / (height - 10px)`).
/// Pointeur hors piste borné sans rebouclage, géométrie
/// ou position aberrante = minimum, jamais un saut.
pub fn slider_value_from_vertical_pointer(
    pointer_y: f64,
    track_height: f64,
    thumb_height: f64,
    min: f64,
    max: f64,
    step: f64,
) -> f64 {
    if !pointer_y.is_finite()
        || !track_height.is_finite()
        || !thumb_height.is_finite()
        || thumb_height < 0.0
        || track_height <= thumb_height
    {
        return slider_value_from_fraction_step(
            f64::NAN, min, max, step);
    }
    let fraction = 1.0
        - (pointer_y - thumb_height / 2.0)
            / (track_height - thumb_height);
    slider_value_from_fraction_step(fraction, min, max, step)
}

/// Saisie du champ numérique noir d'un curseur du
/// panneau rapide (cahier §5) : nombre décimal simple,
/// virgule ou point, signe +/− (moins typographique
/// accepté), suffixe d'unité facultatif parmi %, dB et
/// s, espaces autour tolérés. Tout le reste est refusé
/// (`None`) : vide, lettres, notation scientifique,
/// infini, séparateurs multiples ou saisie trop longue.
/// La valeur rendue n'est pas bornée ici : la pose du
/// domaine (`apply_quick_slider`) borne et quantifie
/// exactement comme le glisser et Narrator SetValue.
pub fn parse_slider_input(text: &str) -> Option<f64> {
    let mut s = text.trim().replace('\u{2212}', "-");
    if s.is_empty() || s.chars().count() > 32 {
        return None;
    }
    let lower = s.to_lowercase();
    for suffix in ["db", "%", "s"] {
        if lower.ends_with(suffix) {
            s.truncate(s.len() - suffix.len());
            s = s.trim_end().to_string();
            break;
        }
    }
    if s.is_empty() {
        return None;
    }
    let normalized = if s.contains(',') && !s.contains('.') {
        s.replace(',', ".")
    } else {
        s
    };
    let body = normalized
        .strip_prefix('+')
        .or_else(|| normalized.strip_prefix('-'))
        .unwrap_or(&normalized);
    if body.is_empty()
        || body.matches('.').count() > 1
        || !body.chars().all(|c| c.is_ascii_digit() || c == '.')
        || !body.chars().any(|c| c.is_ascii_digit())
    {
        return None;
    }
    normalized.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Délai affiché dans le panneau rapide : un dixième,
/// virgule française, signe explicite hors zéro
/// (« +0,3 s », « −1,0 s », « 0,0 s »). Miroir du texte
/// de glisser de `ui/app.slint`.
pub fn format_delay_secs(value: f64) -> String {
    let quantized = slider_quantize(
        value,
        DELAY_MIN_SECS,
        DELAY_MAX_SECS,
        DELAY_DRAG_STEP_SECS,
    );
    let tenths = (quantized.abs() * 10.0).round() as i64;
    let sign = if quantized > 0.0 {
        "+"
    } else if quantized < 0.0 {
        "−"
    } else {
        ""
    };
    format!("{sign}{},{} s", tenths / 10, tenths % 10)
}

fn clamp_f64(value: f64, min: f64, max: f64, fallback: f64) -> f64 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        fallback
    }
}

/// Réglages rapides du panneau latéral.
///
/// Tous les champs sont bornés par leurs setters : impossible de mettre le
/// modèle dans un état que mpv refuserait. Les valeurs par défaut sont
/// neutres (aucune correction).
#[derive(Clone, Debug, PartialEq)]
pub struct QuickSettings {
    pub active_tab: QuickTab,
    // Mise en page
    pub aspect_ratio: AspectRatio,
    pub rotation: Rotation,
    // Vidéo
    speed: f64,
    brightness: i32,
    contrast: i32,
    saturation: i32,
    gamma: i32,
    hue: i32,
    // Audio
    audio_delay_secs: f64,
    // Sous-titres
    sub_delay_secs: f64,
    sub_scale: f64,
    sub_pos: f64,
    secondary_sub_pos: f64,
}

impl Default for QuickSettings {
    fn default() -> Self {
        Self {
            active_tab: QuickTab::Layout,
            aspect_ratio: AspectRatio::Auto,
            rotation: Rotation::Deg0,
            speed: 1.0,
            brightness: 0,
            contrast: 0,
            saturation: 0,
            gamma: 0,
            hue: 0,
            audio_delay_secs: 0.0,
            sub_delay_secs: 0.0,
            sub_scale: 1.0,
            sub_pos: SUB_POS_DEFAULT,
            secondary_sub_pos: SECONDARY_SUB_POS_DEFAULT,
        }
    }
}

impl QuickSettings {
    pub fn new() -> Self {
        Self::default()
    }

    // -- Vidéo : vitesse ----------------------------------------------------

    pub fn speed(&self) -> f64 {
        self.speed
    }

    /// Règle la vitesse (bornée à [`SPEED_MIN`]..=[`SPEED_MAX`],
    /// NaN/infini → 1,0) et renvoie la valeur appliquée.
    pub fn set_speed(&mut self, speed: f64) -> f64 {
        self.speed = clamp_f64(speed, SPEED_MIN, SPEED_MAX, 1.0);
        self.speed
    }

    /// Applique un préréglage de [`SPEED_PRESETS`]. `false` si hors limites.
    pub fn set_speed_preset(&mut self, index: usize) -> bool {
        match SPEED_PRESETS.get(index) {
            Some(&speed) => {
                self.speed = speed;
                true
            }
            None => false,
        }
    }

    // -- Vidéo : corrections d'image ----------------------------------------

    pub fn brightness(&self) -> i32 {
        self.brightness
    }
    pub fn contrast(&self) -> i32 {
        self.contrast
    }
    pub fn saturation(&self) -> i32 {
        self.saturation
    }
    pub fn gamma(&self) -> i32 {
        self.gamma
    }
    pub fn hue(&self) -> i32 {
        self.hue
    }

    pub fn set_brightness(&mut self, value: i32) -> i32 {
        self.brightness = value.clamp(ADJUSTMENT_MIN, ADJUSTMENT_MAX);
        self.brightness
    }
    pub fn set_contrast(&mut self, value: i32) -> i32 {
        self.contrast = value.clamp(ADJUSTMENT_MIN, ADJUSTMENT_MAX);
        self.contrast
    }
    pub fn set_saturation(&mut self, value: i32) -> i32 {
        self.saturation = value.clamp(ADJUSTMENT_MIN, ADJUSTMENT_MAX);
        self.saturation
    }
    pub fn set_gamma(&mut self, value: i32) -> i32 {
        self.gamma = value.clamp(ADJUSTMENT_MIN, ADJUSTMENT_MAX);
        self.gamma
    }
    pub fn set_hue(&mut self, value: i32) -> i32 {
        self.hue = value.clamp(ADJUSTMENT_MIN, ADJUSTMENT_MAX);
        self.hue
    }

    /// `true` si les cinq corrections d'image sont neutres.
    pub fn adjustments_are_default(&self) -> bool {
        self.brightness == 0
            && self.contrast == 0
            && self.saturation == 0
            && self.gamma == 0
            && self.hue == 0
    }

    /// Remet les cinq corrections d'image à zéro (bouton « Réinitialiser »
    /// de l'onglet Vidéo), sans toucher au reste.
    pub fn reset_adjustments(&mut self) {
        self.brightness = 0;
        self.contrast = 0;
        self.saturation = 0;
        self.gamma = 0;
        self.hue = 0;
    }

    // -- Audio / Sous-titres -------------------------------------------------

    pub fn audio_delay_secs(&self) -> f64 {
        self.audio_delay_secs
    }

    pub fn set_audio_delay_secs(&mut self, delay: f64) -> f64 {
        self.audio_delay_secs = clamp_f64(delay, DELAY_MIN_SECS, DELAY_MAX_SECS, 0.0);
        self.audio_delay_secs
    }

    pub fn sub_delay_secs(&self) -> f64 {
        self.sub_delay_secs
    }

    pub fn set_sub_delay_secs(&mut self, delay: f64) -> f64 {
        self.sub_delay_secs = clamp_f64(delay, DELAY_MIN_SECS, DELAY_MAX_SECS, 0.0);
        self.sub_delay_secs
    }

    /// Taille relative des sous-titres (1,0 = taille normale).
    pub fn sub_scale(&self) -> f64 {
        self.sub_scale
    }

    pub fn set_sub_scale(&mut self, scale: f64) -> f64 {
        self.sub_scale = clamp_f64(scale, SUB_SCALE_MIN, SUB_SCALE_MAX, 1.0);
        self.sub_scale
    }

    /// Position verticale des sous-titres (0 haut,
    /// 100 bas), même valeur que le réglage persisté
    /// `subtitles.position` : les deux surfaces écrivent
    /// la même préférence, jamais deux vérités.
    pub fn sub_pos(&self) -> f64 {
        self.sub_pos
    }

    pub fn set_sub_pos(&mut self, pos: f64) -> f64 {
        self.sub_pos = sanitize_sub_pos(pos);
        self.sub_pos
    }

    /// Position du sous-titre secondaire (0 haut par
    /// défaut, 100 bas), même préférence partagée
    /// `subtitles.secondary_position`.
    pub fn secondary_sub_pos(&self) -> f64 {
        self.secondary_sub_pos
    }

    pub fn set_secondary_sub_pos(&mut self, pos: f64) -> f64 {
        self.secondary_sub_pos = sanitize_secondary_sub_pos(pos);
        self.secondary_sub_pos
    }

    /// Remet tous les réglages rapides à leurs valeurs neutres.
    /// L'onglet actif n'est pas un réglage : il est conservé.
    pub fn reset_all(&mut self) {
        let tab = self.active_tab;
        *self = Self::default();
        self.active_tab = tab;
    }

    /// `true` si tous les réglages sont neutres (onglet actif ignoré).
    pub fn is_default(&self) -> bool {
        let mut neutral = Self::default();
        neutral.active_tab = self.active_tab;
        *self == neutral
    }

    /// Conversion en propriétés mpv, dans un ordre stable.
    ///
    /// Toutes les propriétés sont émises, même neutres : appliquer la liste
    /// telle quelle synchronise mpv avec le modèle, sans avoir à savoir ce
    /// qui a changé.
    pub fn to_mpv_properties(&self) -> Vec<(&'static str, String)> {
        vec![
            ("video-aspect-override", self.aspect_ratio.mpv_value().to_string()),
            ("video-rotate", self.rotation.degrees().to_string()),
            ("speed", fmt_number(self.speed)),
            ("brightness", self.brightness.to_string()),
            ("contrast", self.contrast.to_string()),
            ("saturation", self.saturation.to_string()),
            ("gamma", self.gamma.to_string()),
            ("hue", self.hue.to_string()),
            ("audio-delay", fmt_number(self.audio_delay_secs)),
            ("sub-delay", fmt_number(self.sub_delay_secs)),
            ("sub-scale", fmt_number(self.sub_scale)),
            ("sub-pos", fmt_number(self.sub_pos)),
            ("secondary-sub-pos", fmt_number(self.secondary_sub_pos)),
        ]
    }
}

/// Formate un nombre pour mpv : pas de zéros inutiles, pas de « -0 ».
fn fmt_number(value: f64) -> String {
    if value == 0.0 {
        return "0".to_string();
    }
    let mut s = format!("{value:.3}");
    while s.ends_with('0') {
        s.pop();
    }
    if s.ends_with('.') {
        s.pop();
    }
    s
}

// ---------------------------------------------------------------------------
// 4. Réglages : 11 pages façon IINA
// ---------------------------------------------------------------------------

/// Périmètre produit d'un champ ou d'une page.
///
/// Le lecteur Pandia lit des fichiers locaux : ce qui suppose un réseau ou
/// un système de plugins est affiché pour ressembler à IINA, mais marqué
/// honnêtement hors périmètre plutôt que promis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    InScope,
    OutOfScope(&'static str),
}

impl Scope {
    pub fn is_out_of_scope(self) -> bool {
        matches!(self, Scope::OutOfScope(_))
    }

    pub fn label(self) -> &'static str {
        match self {
            Scope::InScope => "Dans le périmètre du lecteur",
            Scope::OutOfScope(_) => "Hors périmètre du lecteur",
        }
    }

    pub fn reason(self) -> Option<&'static str> {
        match self {
            Scope::InScope => None,
            Scope::OutOfScope(reason) => Some(reason),
        }
    }
}

/// Type d'un champ de réglage.
#[derive(Clone, Debug, PartialEq)]
pub enum SettingKind {
    Bool,
    /// Liste de choix affichés ; la valeur est l'index sélectionné.
    Choice(&'static [&'static str]),
    /// Nombre borné. `step` est une indication pour l'UI (curseur, flèches) ;
    /// la valeur n'est pas arrondie au pas.
    Number { min: f64, max: f64, step: f64, unit: &'static str },
    Text,
}

/// Valeur d'un champ de réglage.
#[derive(Clone, Debug, PartialEq)]
pub enum SettingValue {
    Bool(bool),
    Choice(usize),
    Number(f64),
    Text(String),
}

impl SettingValue {
    /// `true` si la variante correspond au type du champ.
    fn matches(&self, kind: &SettingKind) -> bool {
        matches!(
            (self, kind),
            (SettingValue::Bool(_), SettingKind::Bool)
                | (SettingValue::Choice(_), SettingKind::Choice(_))
                | (SettingValue::Number(_), SettingKind::Number { .. })
                | (SettingValue::Text(_), SettingKind::Text)
        )
    }
}

/// Un champ de réglage typé, avec sa valeur courante et sa valeur par défaut.
#[derive(Clone, Debug, PartialEq)]
pub struct SettingField {
    /// Identifiant stable et unique, ex. `"general.resume_playback"`.
    pub id: &'static str,
    pub label: &'static str,
    pub kind: SettingKind,
    pub value: SettingValue,
    pub default: SettingValue,
    pub scope: Scope,
    pub help: Option<&'static str>,
}

impl SettingField {
    fn new(
        id: &'static str,
        label: &'static str,
        kind: SettingKind,
        default: SettingValue,
        scope: Scope,
        help: Option<&'static str>,
    ) -> Self {
        debug_assert!(default.matches(&kind), "défaut incompatible pour {id}");
        if let (SettingKind::Choice(options), SettingValue::Choice(index)) = (&kind, &default) {
            debug_assert!(*index < options.len(), "choix par défaut hors limites pour {id}");
        }
        if let SettingKind::Number { min, max, .. } = kind {
            debug_assert!(min <= max, "bornes inversées pour {id}");
        }
        Self { id, label, kind, value: default.clone(), default, scope, help }
    }

    pub fn is_modified(&self) -> bool {
        self.value != self.default
    }

    pub fn reset(&mut self) {
        self.value = self.default.clone();
    }

    /// Affecte une valeur si elle correspond au type du champ ; les nombres
    /// sont bornés, un choix hors limites ou un nombre non fini est refusé.
    pub fn set_value(&mut self, value: SettingValue) -> bool {
        if !value.matches(&self.kind) {
            return false;
        }
        match (&self.kind, value) {
            (SettingKind::Choice(options), SettingValue::Choice(index)) => {
                if index >= options.len() {
                    return false;
                }
                self.value = SettingValue::Choice(index);
            }
            (SettingKind::Number { min, max, .. }, SettingValue::Number(number)) => {
                if !number.is_finite() {
                    return false;
                }
                self.value = SettingValue::Number(number.clamp(*min, *max));
            }
            (_, value) => self.value = value,
        }
        true
    }

    pub fn set_bool(&mut self, value: bool) -> bool {
        self.set_value(SettingValue::Bool(value))
    }

    pub fn set_choice(&mut self, index: usize) -> bool {
        self.set_value(SettingValue::Choice(index))
    }

    pub fn set_number(&mut self, value: f64) -> bool {
        self.set_value(SettingValue::Number(value))
    }

    pub fn set_text(&mut self, value: impl Into<String>) -> bool {
        self.set_value(SettingValue::Text(value.into()))
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self.value {
            SettingValue::Bool(v) => Some(v),
            _ => None,
        }
    }

    /// Libellé du choix sélectionné, si le champ est un choix valide.
    pub fn selected_choice_label(&self) -> Option<&'static str> {
        match (&self.kind, &self.value) {
            (SettingKind::Choice(options), SettingValue::Choice(index)) => {
                options.get(*index).copied()
            }
            _ => None,
        }
    }

    pub fn as_number(&self) -> Option<f64> {
        match self.value {
            SettingValue::Number(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_text(&self) -> Option<&str> {
        match &self.value {
            SettingValue::Text(v) => Some(v),
            _ => None,
        }
    }
}

/// Une section de page de réglages (groupe de champs sous un titre).
#[derive(Clone, Debug, PartialEq)]
pub struct SettingsSection {
    pub title: &'static str,
    pub fields: Vec<SettingField>,
}

/// Une page de réglages façon IINA.
#[derive(Clone, Debug, PartialEq)]
pub struct SettingsPage {
    pub id: &'static str,
    pub title: &'static str,
    pub scope: Scope,
    /// Note affichée en tête de page (ex. pourquoi elle est hors périmètre).
    pub note: Option<&'static str>,
    pub sections: Vec<SettingsSection>,
}

impl SettingsPage {
    pub fn fields(&self) -> impl Iterator<Item = &SettingField> {
        self.sections.iter().flat_map(|s| s.fields.iter())
    }

    pub fn field_count(&self) -> usize {
        self.fields().count()
    }

    pub fn find_field(&self, id: &str) -> Option<&SettingField> {
        self.fields().find(|f| f.id == id)
    }
}

/// Les 11 pages de réglages, dans l'ordre d'IINA :
/// Général, Interface, Vidéo, Audio, Sous-titres, Réseau, Contrôles,
/// Raccourcis, Avancé, Modules, Utilitaires.
///
/// Les valeurs par défaut sont « façon IINA » (inspirées de ses défauts,
/// adaptées à Pandia quand le projet a déjà tranché, ex. volume max 130).
/// Les pages Réseau et Modules, ainsi que leurs champs, sont hors
/// périmètre : le lecteur lit des fichiers locaux, sans plugins.
#[derive(Clone, Debug, PartialEq)]
pub struct Preferences {
    pub pages: Vec<SettingsPage>,
    /// Gains de l'égaliseur 10 bandes (equalizer.rs),
    /// réglés dans le panneau rapide Audio comme chez
    /// IINA, pas dans les Réglages : aucun champ doublon.
    /// Persistés par la ligne `audio.equalizer_gains` du
    /// fichier de préférences (serialize/deserialize).
    pub equalizer_gains: [f64; 10],
    /// Profils égaliseur enregistrés par l'utilisateur
    /// (equalizer.rs), parcourus après les 22
    /// préréglages IINA dans le panneau rapide Audio.
    /// Persistés par les lignes
    /// `audio.equalizer_user_preset.N` du fichier de
    /// préférences, plafond
    /// `EQ_USER_PRESETS_MAX`.
    pub equalizer_user_presets: Vec<crate::equalizer::EqUserPreset>,
    /// Prochain numéro de profil utilisateur, persisté
    /// pour ne jamais réattribuer un nom supprimé.
    pub equalizer_user_preset_next: usize,
    /// Groupes IPTV repliés de la sidebar playlist
    /// (clés `playlist_group_key`), persistés par les
    /// lignes `interface.playlist_collapsed_group.N` du
    /// fichier de préférences, plafond
    /// [`PLAYLIST_COLLAPSED_GROUPS_MAX`]. État d'affichage
    /// seulement : aucun champ des Réglages, le chevron
    /// de l'en-tête est le seul contrôle.
    pub playlist_collapsed_groups: Vec<String>,
    /// Favoris playlist (empreintes
    /// `playlist_favorite_key`, jamais les adresses),
    /// persistés par les lignes
    /// `interface.playlist_favorite.N`, plafond
    /// [`PLAYLIST_FAVORITES_MAX`]. État d'affichage
    /// seulement : l'étoile de ligne et le filtre du
    /// pied sont les seuls contrôles.
    pub playlist_favorites: Vec<String>,
}

const OUT_NETWORK: Scope =
    Scope::OutOfScope("lecture réseau non incluse : Pandia lit des fichiers locaux");
const OUT_PLUGINS: Scope =
    Scope::OutOfScope("système de plugins non inclus dans le lecteur");

fn bool_field(id: &'static str, label: &'static str, default: bool) -> SettingField {
    SettingField::new(id, label, SettingKind::Bool, SettingValue::Bool(default), Scope::InScope, None)
}

/// Booléen avec aide affichée sous le libellé (description
/// de ligne du panneau) : pour les réglages dont l'effet
/// dépasse Pandia et doit être dit avant de cocher.
fn bool_field_help(
    id: &'static str,
    label: &'static str,
    default: bool,
    help: &'static str,
) -> SettingField {
    SettingField::new(
        id,
        label,
        SettingKind::Bool,
        SettingValue::Bool(default),
        Scope::InScope,
        Some(help),
    )
}

fn choice_field(
    id: &'static str,
    label: &'static str,
    options: &'static [&'static str],
    default_index: usize,
) -> SettingField {
    SettingField::new(
        id,
        label,
        SettingKind::Choice(options),
        SettingValue::Choice(default_index),
        Scope::InScope,
        None,
    )
}

fn choice_field_help(
    id: &'static str,
    label: &'static str,
    options: &'static [&'static str],
    default_index: usize,
    help: &'static str,
) -> SettingField {
    SettingField::new(
        id,
        label,
        SettingKind::Choice(options),
        SettingValue::Choice(default_index),
        Scope::InScope,
        Some(help),
    )
}

fn number_field(
    id: &'static str,
    label: &'static str,
    default: f64,
    min: f64,
    max: f64,
    step: f64,
    unit: &'static str,
) -> SettingField {
    SettingField::new(
        id,
        label,
        SettingKind::Number { min, max, step, unit },
        SettingValue::Number(default),
        Scope::InScope,
        None,
    )
}

fn text_field(id: &'static str, label: &'static str, default: &str) -> SettingField {
    SettingField::new(
        id,
        label,
        SettingKind::Text,
        SettingValue::Text(default.to_string()),
        Scope::InScope,
        None,
    )
}

fn text_field_help(
    id: &'static str,
    label: &'static str,
    default: &str,
    help: &'static str,
) -> SettingField {
    SettingField::new(
        id,
        label,
        SettingKind::Text,
        SettingValue::Text(default.to_string()),
        Scope::InScope,
        Some(help),
    )
}

fn out_of_scope(mut field: SettingField, scope: Scope) -> SettingField {
    field.scope = scope;
    field
}

fn section(title: &'static str, fields: Vec<SettingField>) -> SettingsSection {
    SettingsSection { title, fields }
}

fn page(
    id: &'static str,
    title: &'static str,
    sections: Vec<SettingsSection>,
) -> SettingsPage {
    SettingsPage { id, title, scope: Scope::InScope, note: None, sections }
}

impl Default for Preferences {
    fn default() -> Self {
        Self::new()
    }
}

impl Preferences {
    pub fn new() -> Self {
        let pages = vec![
            page("general", "Général", vec![
                section("Lecture", vec![
                    bool_field("general.resume_playback", "Reprendre la lecture où elle s'était arrêtée", true),
                    bool_field("general.quit_after_playback", "Quitter après la fin de la lecture", false),
                    bool_field("general.remember_volume", "Mémoriser le volume entre les lectures", true),
                    bool_field("general.prevent_sleep", "Empêcher la veille pendant la lecture", true),
                    // Pause/reprise façon IINA (cahier §7
                    // Général) : cinq opt-in coupés par
                    // défaut, modèle pur pause_conditions.rs.
                    // Seule la pause posée par le modèle est
                    // reprise ; une pause manuelle ne l'est
                    // jamais.
                    bool_field_help(
                        "general.pause_when_minimized",
                        "Pause quand la fenêtre est réduite, reprise à la restauration",
                        false,
                        "La lecture se met en pause quand Pandia est minimisé, et reprend à la restauration seulement si c'est ce réglage qui l'avait mise en pause.",
                    ),
                    bool_field_help(
                        "general.pause_when_inactive",
                        "Pause quand une autre application passe au premier plan, reprise au retour",
                        false,
                        "La lecture se met en pause quand une autre application passe au premier plan, et reprend au retour seulement si c'est ce réglage qui l'avait mise en pause. Les fenêtres séparées de Pandia et ses dialogues comptent comme actifs ; travailler sur un autre écran compte comme une autre application.",
                    ),
                    bool_field_help(
                        "general.play_on_fullscreen_enter",
                        "Lecture à l'entrée en plein écran",
                        false,
                        "Démarre aussi une lecture mise en pause manuellement avant l'entrée en plein écran.",
                    ),
                    bool_field(
                        "general.pause_on_fullscreen_exit",
                        "Pause à la sortie du plein écran",
                        false,
                    ),
                    bool_field_help(
                        "general.pause_on_system_away",
                        "Pause à la mise en veille ou au verrouillage, reprise au réveil ou au déverrouillage",
                        false,
                        "La lecture se met en pause dès la mise en veille de Windows ou le verrouillage de la session (changement d'utilisateur compris), et reprend au réveil ou au déverrouillage seulement si c'est ce réglage qui l'avait mise en pause ; une pause manuelle n'est jamais reprise. Si « Empêcher la veille pendant la lecture » est actif, Windows ne se met pas en veille tout seul pendant un film : ce réglage couvre alors la veille demandée à la main et le verrouillage.",
                    ),
                ]),
                section("Liste de lecture", vec![
                    // Ajout automatique du dossier façon
                    // IINA (cahier §7 Général) : ouvrir un
                    // seul fichier local met les médias de
                    // même famille de son dossier dans la
                    // playlist, ordre naturel, fichier
                    // ouvert à sa place. Activé par défaut
                    // comme IINA ; l'aide dit les bornes.
                    bool_field_help(
                        "general.auto_add_folder",
                        "Ajouter automatiquement les fichiers du même dossier à la liste de lecture",
                        true,
                        "Quand tu ouvres un seul fichier local, les autres médias de même famille de son dossier (films avec un film, morceaux avec un morceau) rejoignent la liste de lecture en ordre naturel, épisode 2 avant épisode 10 : fichier suivant et précédent marchent tout de suite, 500 fichiers au plus autour de celui ouvert. Dossiers réseau, adresses, ouvertures multiples et listes de lecture ouvertes ne sont pas concernés. Coupe ce réglage pour ouvrir un fichier seul, comme avant.",
                    ),
                ]),
                section("Fichiers", vec![
                    // Transparence Jump List (jump_list.rs) :
                    // l'historique alimente aussi Windows, et
                    // couper/effacer ici ne retire pas les
                    // entrées Windows déjà ajoutées. Aucun
                    // réglage doublon : celui-ci gouverne les
                    // deux, dit dans l'aide.
                    bool_field_help(
                        "general.record_history",
                        "Enregistrer l'historique de lecture",
                        true,
                        "Alimente aussi le dossier Récents global de Windows et la Jump List de Pandia (médias locaux et réseau local/NAS réellement lus, jamais en mode portable). Un clic dans la Jump List relance Pandia ; un clic dans le dossier Récents suit l'association Windows du type de fichier, pas forcément Pandia. Couper ce réglage ou effacer l'historique Pandia n'efface pas les entrées Windows déjà ajoutées : retirez-les par clic droit sur la Jump List ou dans les réglages Windows.",
                    ),
                    text_field("general.screenshot_folder", "Dossier des captures d'écran", ""),
                    choice_field("general.language", "Langue", &["Système", "Français", "English"], 0),
                ]),
                section("Mises à jour", vec![
                    // Vérification au démarrage réelle, en
                    // local honnête : aucun canal réseau
                    // n'est inventé, Pandia regarde le
                    // dossier de paquets ci-dessous et
                    // prévient seulement. L'application
                    // reste le flux manuel confirmé du menu
                    // Pandia (sauvegarde, SHA256, rollback).
                    bool_field_help(
                        "general.check_updates",
                        "Vérifier les mises à jour au démarrage",
                        true,
                        "Au démarrage, Pandia vérifie le canal réseau ci-dessous s'il est configuré (au plus une fois par 24 heures), sinon le dossier de paquets local, et te prévient si une version plus récente complète attend. Rien n'est téléchargé ni installé sans ta confirmation : le bandeau de démarrage propose Installer, Plus tard ou Ignorer cette version. Le menu Pandia vérifie toujours immédiatement.",
                    ),
                    text_field_help(
                        "general.update_manifest_url",
                        "Adresse du manifeste de mise à jour (HTTPS)",
                        "",
                        "Canal réseau façon Sparkle : adresse HTTPS du manifeste signé servie par la distribution, sans requête (?…) ni identifiant. Vide = aucun accès réseau, seul le dossier local ci-dessous est regardé. Aucune donnée personnelle n'est envoyée : une requête GET pour le manifeste, puis, seulement après ta confirmation, une par fichier du paquet, avec redirections HTTPS éventuelles vers un hébergeur de diffusion (CDN) dont l'adresse signée peut porter une requête. User-agent neutre « Pandia », aucun identifiant, aucun cookie.",
                    ),
                    choice_field_help(
                        "general.update_channel",
                        "Canal de mise à jour",
                        &["Stable", "Bêta"],
                        0,
                        "Stable refuse les préversions, Bêta les accepte. Le manifeste signé doit annoncer le même canal, sinon il est refusé. Jamais de retour en arrière dans les deux cas.",
                    ),
                    text_field_help(
                        "general.update_public_key",
                        "Clé publique de signature (Ed25519, hexadécimal)",
                        "",
                        "Clé publique qui vérifie la signature du manifeste avant tout téléchargement : sans elle, le canal réseau refuse de télécharger. Plusieurs clés séparées par des virgules pendant une rotation. Si la distribution embarque sa clé dans Pandia, c'est elle qui prime et ce champ est ignoré.",
                    ),
                    text_field_help(
                        "general.update_folder",
                        "Dossier des paquets de mise à jour",
                        "",
                        "Dossier local absolu contenant les paquets Pandia (ou un paquet lui-même), par exemple D:\\paquets. Regardé seulement si le canal réseau ci-dessus n'est pas configuré. Les dossiers réseau sont ignorés pour ne jamais figer le démarrage. Un paquet local n'est pas authentifié par signature : ne surveille qu'un dossier à toi.",
                    ),
                    text_field_help(
                        "general.ignored_update_version",
                        "Version de mise à jour ignorée",
                        "",
                        "Rempli par le bouton « Ignorer cette version » du bandeau de démarrage : cette version précise ne sera plus proposée au démarrage, une plus récente le sera. Vide ce champ pour la revoir. Le menu Pandia > Rechercher des mises à jour… reste toujours disponible.",
                    ),
                ]),
            ]),
            page("interface", "Interface", vec![
                section("Apparence", vec![
                    choice_field("interface.theme", "Thème", &["Système", "Clair", "Sombre"], 0),
                    bool_field("interface.animations", "Animations de l'interface", true),
                    bool_field("interface.show_title_bar", "Afficher la barre de titre", true),
                    // Layout IINA (cahier §5) : densité
                    // compacte des panneaux et vidéo
                    // bord à bord, mêmes réglages que le
                    // panneau rapide Mise en page, un seul
                    // champ chacun. Compact coupé et
                    // bord-à-bord activé = comportement
                    // historique inchangé.
                    bool_field_help(
                        "interface.compact_interface",
                        "Interface compacte",
                        false,
                        "Resserre panneaux latéraux, barre de contrôle et menus : lignes, textes et onglets plus denses, comme Compact Interface dans IINA.",
                    ),
                    bool_field_help(
                        "interface.edge_to_edge",
                        "Vidéo bord à bord",
                        true,
                        "Activé : la vidéo passe sous le panneau latéral ouvert. Coupé : elle reste contenue hors du panneau, comme Edge-to-Edge Video désactivé dans IINA.",
                    ),
                    // Matériau verre façon Liquid Glass IINA
                    // (cahier §5, trois interrupteurs du
                    // panneau Layout) : adaptation Windows
                    // honnête, surfaces translucides teintées
                    // par la vidéo et bordure claire, sans
                    // flou temps réel. Coupé = surface opaque
                    // unie. Défaut activé comme les surfaces
                    // translucides historiques de Pandia.
                    bool_field_help(
                        "interface.glass_osc",
                        "Verre des contrôles",
                        true,
                        "Barre de contrôle flottante translucide teintée par la vidéo, comme Liquid Glass dans IINA. Coupé : fond opaque uni. La barre dockée et la zone musique restent opaques.",
                    ),
                    bool_field_help(
                        "interface.glass_osd",
                        "Verre des messages",
                        true,
                        "Messages à l'écran translucides teintés par la vidéo, comme Liquid Glass dans IINA. Coupé : fond opaque uni.",
                    ),
                    bool_field_help(
                        "interface.glass_sidebar",
                        "Verre du panneau latéral",
                        true,
                        "Panneau latéral translucide teinté par la vidéo, comme Liquid Glass dans IINA. Coupé : fond opaque uni.",
                    ),
                ]),
                section("Contrôles à l'écran", vec![
                    choice_field("interface.osc_position", "Position des contrôles", &["Flottante", "Dockée en bas", "Dockée en haut"], 0),
                    // Barre d'outils personnalisable façon
                    // IINA (cahier §2, menus.md Réglages
                    // Interface) : quatre interrupteurs,
                    // tous activés par défaut = barre
                    // historique inchangée. Masquer un
                    // outil ne retire que son bouton :
                    // menus et raccourcis gardent la
                    // fonction, dit dans chaque aide.
                    // Identifiants partagés avec le modèle
                    // pur layout::OSC_TOOL_PREF_IDS.
                    bool_field_help(
                        "interface.osc_tool_pip",
                        "Barre d'outils : afficher Mini / PiP",
                        true,
                        "Bouton Mini / PiP de la barre de contrôle. Masqué, la fonction reste disponible dans les menus et au clavier.",
                    ),
                    bool_field_help(
                        "interface.osc_tool_playlist",
                        "Barre d'outils : afficher Playlist et chapitres",
                        true,
                        "Bouton Playlist et chapitres de la barre de contrôle. Masqué, la fonction reste disponible dans les menus et au clavier.",
                    ),
                    bool_field_help(
                        "interface.osc_tool_quick_settings",
                        "Barre d'outils : afficher Réglages rapides",
                        true,
                        "Bouton Réglages rapides de la barre de contrôle. Masqué, la fonction reste disponible dans les menus et au clavier.",
                    ),
                    bool_field_help(
                        "interface.osc_tool_fullscreen",
                        "Barre d'outils : afficher Plein écran",
                        true,
                        "Bouton Plein écran de la barre de contrôle. Masqué, la fonction reste disponible dans les menus et au clavier.",
                    ),
                    // Barre flottante déplaçable façon IINA
                    // (cahier §2, drag + aimantation centre
                    // 5 pt) : mêmes valeurs que le glisser du
                    // fond de la barre et son double-clic
                    // (retour 50/90), voie clavier/Narrator.
                    // Centre dans la zone vidéo restante,
                    // bord bas dans la hauteur de fenêtre.
                    number_field("interface.osc_center_x", "Centre horizontal des contrôles flottants", 50.0, 0.0, 100.0, 1.0, "%"),
                    number_field("interface.osc_bottom_y", "Bord bas des contrôles flottants", 90.0, 0.0, 100.0, 1.0, "%"),
                    number_field("interface.osc_hide_delay", "Masquer les contrôles après", 3.0, 0.5, 10.0, 0.5, "s"),
                    bool_field("interface.hide_cursor", "Masquer le curseur en plein écran", true),
                    bool_field("interface.show_remaining_time", "Afficher le temps restant (ou clic sur la durée)", false),
                ]),
                section("Affichage à l'écran (OSD)", vec![
                    bool_field("interface.osd_enabled", "Messages courants à l'écran (erreurs et confirmations toujours affichées)", true),
                    bool_field("interface.osd_show_start", "Message de début / reprise", true),
                    bool_field("interface.osd_show_seek", "Message de saut (Aller à…)", true),
                    bool_field("interface.osd_show_volume", "Message de volume / muet avec progression", true),
                    bool_field("interface.osd_show_speed", "Message de vitesse avec progression", true),
                    number_field("interface.osd_hide_delay", "Masquer les messages après", 3.0, 1.0, 10.0, 0.5, "s"),
                    number_field("interface.osd_text_size", "Taille du texte des messages", 20.0, 10.0, 24.0, 1.0, "px"),
                ]),
                section("Miniatures", vec![
                    // Miniatures de seek façon IINA
                    // (seek_thumbnails.rs) : second moteur
                    // muet en arrière-plan, jamais la
                    // lecture principale, aucune image sur
                    // disque ni réseau sauf distants
                    // explicitement autorisés ci-dessous.
                    bool_field_help(
                        "interface.thumbnails_enabled",
                        "Miniatures au survol de la barre de progression",
                        true,
                        "Au survol de la timeline, une image du moment visé apparaît au-dessus de l'heure, comme dans IINA. Elle est fabriquée en arrière-plan par un second moteur silencieux, sans toucher ta lecture. Coupé : l'heure et le chapitre seuls, comme avant.",
                    ),
                    bool_field_help(
                        "interface.thumbnails_cache",
                        "Garder les miniatures en mémoire",
                        true,
                        "Les images déjà fabriquées restent en mémoire (bornée) pour réapparaître instantanément quand tu repasses au même endroit. Rien n'est écrit sur le disque : fermer Pandia les efface.",
                    ),
                    bool_field_help(
                        "interface.thumbnails_remote",
                        "Miniatures pour les fichiers distants",
                        false,
                        "Coupé par défaut comme dans IINA : pour une adresse ou un dossier réseau, Pandia ne rouvre pas la source en arrière-plan. Activé, le second moteur silencieux relit la même source distante pour fabriquer l'image, ce qui peut charger le réseau.",
                    ),
                    number_field("interface.thumbnail_width", "Largeur des miniatures", 200.0, 100.0, 320.0, 10.0, "px"),
                ]),
                section("Panneau latéral", vec![
                    // Positions gauche/droite par famille,
                    // panneau Layout IINA (cahier §5 :
                    // Settings / Playlist and Chapters /
                    // Plugins). Pandia n'a pas de plugins :
                    // deux choix réels, défaut droite comme
                    // jusqu'ici. L'ancien réglage unique
                    // `interface.sidebar_position` est migré
                    // vers les deux à la lecture.
                    choice_field("interface.sidebar_position_settings", "Position sidebar Réglages", &["Droite", "Gauche"], 0),
                    choice_field("interface.sidebar_position_playlist", "Position sidebar Playlist/Chapitres", &["Droite", "Gauche"], 0),
                    number_field("interface.sidebar_width", "Largeur sidebar Réglages", 360.0, 300.0, 500.0, 10.0, "px"),
                    // Largeur propre à la playlist : les
                    // deux sidebars simultanées se
                    // redimensionnent chacune sans déplacer
                    // l'autre. Absente d'un ancien fichier,
                    // elle hérite de la largeur unique
                    // ci-dessus à la lecture.
                    number_field("interface.sidebar_width_playlist", "Largeur sidebar Playlist/Chapitres", 360.0, 300.0, 500.0, 10.0, "px"),
                    // Groupes historique façon IINA
                    // (cahier §4) : même valeur que le
                    // basculeur Date / Dossier du panneau
                    // Historique, un seul réglage.
                    choice_field("interface.history_grouping", "Groupes de l'historique", &["Par date", "Par dossier/site"], 0),
                    // Hauteur playlist musique dépliée
                    // (cahier §8) : même valeur que le glisser
                    // du bord bas et le curseur accessible,
                    // un seul réglage. 200 = seuil de masquage
                    // automatique, affichage borné par l'écran
                    // sans écraser la valeur.
                    number_field("interface.music_playlist_height", "Hauteur playlist musique", 300.0, 200.0, 2000.0, 10.0, "px"),
                ]),
            ]),
            page("video", "Vidéo", vec![
                section("Décodage", vec![
                    choice_field("video.hardware_decoding", "Décodage matériel", &["Automatique", "Activé", "Désactivé"], 0),
                    bool_field("video.deinterlace", "Désentrelacement", false),
                ]),
                section("Image par défaut", vec![
                    choice_field("video.default_aspect", "Format d'image", &["Automatique", "16:9", "16:10", "4:3", "3:2", "21:9", "2,35:1", "1:1"], 0),
                    choice_field("video.default_rotation", "Rotation", &["0°", "90°", "180°", "270°"], 0),
                ]),
                section("Captures", vec![
                    choice_field("video.screenshot_format", "Format des captures", &["PNG", "JPEG"], 0),
                    number_field("video.screenshot_quality", "Qualité JPEG", 90.0, 1.0, 100.0, 1.0, "%"),
                ]),
            ]),
            page("audio", "Audio", vec![
                section("Volume", vec![
                    number_field("audio.max_volume", "Volume maximal", 130.0, 50.0, 200.0, 5.0, "%"),
                    bool_field("audio.normalize", "Normalisation du volume", false),
                ]),
                section("Sortie", vec![
                    text_field("audio.output_device", "Périphérique de sortie", "auto"),
                    number_field("audio.default_delay", "Délai audio par défaut", 0.0, DELAY_MIN_SECS, DELAY_MAX_SECS, 0.1, "s"),
                ]),
                section("Langues", vec![
                    text_field("audio.preferred_languages", "Langues préférées", "fr,en"),
                ]),
            ]),
            page("subtitles", "Sous-titres", vec![
                section("Chargement", vec![
                    choice_field("subtitles.auto_load", "Charger les sous-titres externes", &["Toujours", "Si aucun intégré", "Jamais"], 0),
                    text_field("subtitles.preferred_languages", "Langues préférées", "fr,en"),
                ]),
                section("Apparence", vec![
                    text_field("subtitles.font", "Police (vide = système)", ""),
                    number_field("subtitles.font_scale", "Taille relative", 100.0, 50.0, 200.0, 5.0, "%"),
                    text_field("subtitles.text_color", "Couleur du texte", "#FFFFFF"),
                    bool_field("subtitles.background", "Fond derrière le texte", false),
                    number_field("subtitles.position", "Position verticale (100 = bas)", SUB_POS_DEFAULT, SUB_POS_MIN, SUB_POS_MAX, SUB_POS_STEP, "%"),
                    number_field("subtitles.secondary_position", "Position du secondaire (0 = haut)", SECONDARY_SUB_POS_DEFAULT, SUB_POS_MIN, SUB_POS_MAX, SUB_POS_STEP, "%"),
                ]),
                section("Synchronisation", vec![
                    number_field("subtitles.default_delay", "Délai par défaut", 0.0, DELAY_MIN_SECS, DELAY_MAX_SECS, 0.1, "s"),
                ]),
            ]),
            SettingsPage {
                id: "network",
                title: "Réseau",
                scope: OUT_NETWORK,
                note: Some("Page présentée comme dans IINA, mais hors périmètre : Pandia lit des fichiers locaux, sans lecture réseau ni proxy."),
                sections: vec![
                    section("Lecture réseau", vec![
                        out_of_scope(bool_field("network.youtube_dl", "Prise en charge des sites vidéo (yt-dlp)", false), OUT_NETWORK),
                        out_of_scope(number_field("network.cache_size", "Cache réseau", 64.0, 0.0, 1024.0, 16.0, "Mio"), OUT_NETWORK),
                    ]),
                    section("Proxy", vec![
                        out_of_scope(text_field("network.proxy_host", "Serveur proxy HTTP", ""), OUT_NETWORK),
                        out_of_scope(number_field("network.proxy_port", "Port du proxy", 8080.0, 0.0, 65535.0, 1.0, ""), OUT_NETWORK),
                    ]),
                ],
            },
            page("controls", "Contrôles", vec![
                section("Souris", vec![
                    choice_field("controls.click_action", "Clic simple", &["Lecture / Pause", "Plein écran", "Ne rien faire"], 0),
                    choice_field("controls.double_click_action", "Double-clic", &["Plein écran", "Lecture / Pause", "Ne rien faire"], 0),
                    choice_field("controls.scroll_action", "Molette", &["Volume", "Recherche dans la vidéo", "Ne rien faire"], 0),
                    number_field("controls.scroll_sensitivity", "Sensibilité de la molette", 1.0, 0.1, 5.0, 0.1, "×"),
                ]),
                section("Recherche", vec![
                    number_field("controls.seek_forward", "Avance rapide", 10.0, 1.0, 120.0, 1.0, "s"),
                    number_field("controls.seek_backward", "Retour rapide", 10.0, 1.0, 120.0, 1.0, "s"),
                    bool_field("controls.gestures", "Gestes du pavé tactile", true),
                ]),
            ]),
            page("shortcuts", "Raccourcis", vec![
                section("Profil", vec![
                    choice_field("shortcuts.profile", "Profil de raccourcis", &["Façon IINA", "Façon mpv", "Personnalisé"], 0),
                ]),
                section("Lecture", vec![
                    text_field("shortcuts.play_pause", "Lecture / Pause", "Espace"),
                    text_field("shortcuts.fullscreen", "Plein écran", "F"),
                    text_field("shortcuts.next", "Élément suivant", "Maj+Droite"),
                    text_field("shortcuts.previous", "Élément précédent", "Maj+Gauche"),
                    text_field("shortcuts.chapter_next", "Chapitre suivant", "PageDown"),
                    text_field("shortcuts.chapter_previous", "Chapitre précédent", "PageUp"),
                ]),
                section("Audio et image", vec![
                    text_field("shortcuts.mute", "Couper le son", "M"),
                    text_field("shortcuts.screenshot", "Capture d'écran", "S"),
                ]),
            ]),
            page("advanced", "Avancé", vec![
                section("Moteur de lecture", vec![
                    text_field("advanced.mpv_options", "Options mpv supplémentaires", ""),
                    number_field("advanced.memory_cache", "Cache mémoire", 150.0, 0.0, 4096.0, 32.0, "Mio"),
                ]),
                section("Journaux", vec![
                    bool_field("advanced.logging", "Activer les journaux", false),
                    choice_field("advanced.log_level", "Niveau de journal", &["Erreurs", "Avertissements", "Informations", "Débogage"], 2),
                ]),
            ]),
            SettingsPage {
                id: "modules",
                title: "Modules",
                scope: OUT_PLUGINS,
                note: Some("Page présentée comme dans IINA, mais hors périmètre : Pandia n'a pas de système de plugins."),
                sections: vec![
                    section("Plugins", vec![
                        out_of_scope(bool_field("modules.plugins_enabled", "Activer les plugins", false), OUT_PLUGINS),
                        out_of_scope(text_field("modules.plugins_folder", "Dossier des plugins", ""), OUT_PLUGINS),
                        out_of_scope(bool_field("modules.check_plugin_updates", "Vérifier les mises à jour des plugins", false), OUT_PLUGINS),
                    ]),
                ],
            },
            page("utilities", "Utilitaires", vec![
                section("Entretien", vec![
                    bool_field("utilities.clear_cache_on_start", "Vider le cache au démarrage", false),
                    number_field("utilities.keep_logs_days", "Conserver les journaux", 7.0, 0.0, 365.0, 1.0, "jours"),
                ]),
                section("Bibliothèque", vec![
                    bool_field("utilities.verify_library_on_start", "Vérifier la bibliothèque au démarrage", true),
                    text_field("utilities.export_folder", "Dossier d'export", ""),
                ]),
            ]),
        ];
        Self { pages, equalizer_gains: [0.0; 10], equalizer_user_presets: Vec::new(), equalizer_user_preset_next: 1, playlist_collapsed_groups: Vec::new(), playlist_favorites: Vec::new() }
    }

    pub fn page(&self, id: &str) -> Option<&SettingsPage> {
        self.pages.iter().find(|p| p.id == id)
    }

    pub fn page_titles(&self) -> Vec<&'static str> {
        self.pages.iter().map(|p| p.title).collect()
    }

    /// Cherche un champ par identifiant dans toutes les pages.
    pub fn field(&self, id: &str) -> Option<&SettingField> {
        self.pages.iter().find_map(|p| p.find_field(id))
    }

    pub fn field_mut(&mut self, id: &str) -> Option<&mut SettingField> {
        self.pages
            .iter_mut()
            .flat_map(|p| p.sections.iter_mut())
            .flat_map(|s| s.fields.iter_mut())
            .find(|f| f.id == id)
    }

    pub fn field_count(&self) -> usize {
        self.pages.iter().map(|p| p.field_count()).sum()
    }

    /// Identifiants des champs modifiés par rapport aux défauts.
    pub fn modified_field_ids(&self) -> Vec<&'static str> {
        self.pages
            .iter()
            .flat_map(|p| p.fields())
            .filter(|f| f.is_modified())
            .map(|f| f.id)
            .collect()
    }

    pub fn serialize(&self) -> String {
        let mut out = String::from("schema=2\n");
        for page in &self.pages { for f in page.fields() {
            let v = if let Some(b)=f.as_bool() { (b as u8).to_string() }
                else if let Some(n)=f.as_number() { n.to_string() }
                else if let Some(t)=f.as_text() {
                    t.replace('\\',"\\\\").replace('\n',"\\n").replace('\r',"\\r")
                }
                else if let SettingValue::Choice(c)=f.value { c.to_string() }
                else { String::new() };
            out.push_str(&format!("{}={}\n", f.id, v));
        } }
        // Égaliseur 10 bandes : ligne dédiée, pas un champ
        // des Réglages (panneau rapide Audio seul, IINA).
        out.push_str(&format!(
            "audio.equalizer_gains={}\n",
            crate::equalizer::serialize_gains(self.equalizer_gains)
        ));
        for (index, preset) in self
            .equalizer_user_presets
            .iter()
            .take(crate::equalizer::EQ_USER_PRESETS_MAX)
            .enumerate()
        {
            out.push_str(&format!(
                "audio.equalizer_user_preset.{}={}\n",
                index + 1,
                crate::equalizer::serialize_user_preset(preset)
            ));
        }
        if self.equalizer_user_preset_next > 1 {
            out.push_str(&format!(
                "audio.equalizer_user_preset_next={}\n",
                self.equalizer_user_preset_next
            ));
        }
        // Groupes playlist repliés : lignes dédiées,
        // échappées comme les champs texte, plafond
        // appliqué à l'écriture comme à la relecture.
        for (index, key) in self
            .playlist_collapsed_groups
            .iter()
            .take(PLAYLIST_COLLAPSED_GROUPS_MAX)
            .enumerate()
        {
            out.push_str(&format!(
                "interface.playlist_collapsed_group.{}={}\n",
                index + 1,
                key.replace('\\', "\\\\")
                    .replace('\n', "\\n")
                    .replace('\r', "\\r")
            ));
        }
        for (index, key) in self
            .playlist_favorites
            .iter()
            .take(PLAYLIST_FAVORITES_MAX)
            .enumerate()
        {
            out.push_str(&format!(
                "interface.playlist_favorite.{}={key}\n",
                index + 1
            ));
        }
        out
    }
    pub fn deserialize(&mut self, text: &str) {
        // Migration Layout IINA : l'ancien choix unique
        // `interface.sidebar_position` (0 droite, 1 gauche)
        // alimente les deux familles, sauf si le fichier
        // porte déjà un choix explicite par famille — celui
        // -ci gagne quel que soit l'ordre des lignes. Valeur
        // ancienne invalide : ignorée, défauts gardés.
        let mut legacy_sidebar: Option<usize> = None;
        let mut explicit_sidebar = [false; 2];
        // Largeur playlist absente d'un ancien fichier :
        // hérite de la largeur unique existante, explicite
        // playlist gagnante quel que soit l'ordre des lignes.
        let mut explicit_playlist_width = false;
        // Migration égaliseur : l'ancien interrupteur
        // `audio.equalizer_enabled` activé devient la
        // courbe 10 bandes équivalente approchée
        // (EQ_LEGACY_GAINS_DB), sauf si le fichier porte
        // déjà des gains explicites valides — ceux-ci
        // gagnent quel que soit l'ordre des lignes.
        // Interrupteur coupé ou invalide : plat, comme
        // avant. L'ancien identifiant n'est jamais réécrit.
        let mut legacy_equalizer = false;
        let mut explicit_gains = false;
        // Migration cache (audit 23 déc. 2026) : avant le
        // schéma 2, le défaut valait 1024 Mio et la
        // sérialisation écrivait tous les champs, donc un
        // fichier ancien portant 1024 est l'ancien défaut,
        // pas un choix. Il devient 150. Un 1024 choisi
        // après migration (schéma 2) est respecté.
        let mut schema = 1u32;
        let mut legacy_cache_default = false;
        for line in text.lines() {
            let Some((id, v)) = line.split_once('=') else { continue };
            if id == "schema" {
                schema = v.trim().parse().unwrap_or(1);
                continue;
            }
            if id.trim() == "advanced.memory_cache"
                && schema < 2
                && v.trim().parse::<f64>() == Ok(1024.0)
            {
                legacy_cache_default = true;
                continue;
            }
            match id.trim() {
                "interface.sidebar_position" => {
                    if let Ok(c) = v.trim().parse::<usize>() {
                        if c <= 1 {
                            legacy_sidebar = Some(c);
                        }
                    }
                    continue;
                }
                "interface.sidebar_position_settings" => {
                    explicit_sidebar[0] |=
                        v.trim().parse::<usize>().is_ok_and(|c| c <= 1);
                }
                "interface.sidebar_position_playlist" => {
                    explicit_sidebar[1] |=
                        v.trim().parse::<usize>().is_ok_and(|c| c <= 1);
                }
                "interface.sidebar_width_playlist" => {
                    explicit_playlist_width |=
                        v.trim().parse::<f64>().is_ok_and(|n| n.is_finite());
                }
                "audio.equalizer_enabled" => {
                    legacy_equalizer |=
                        matches!(v.trim(), "1" | "true");
                    continue;
                }
                "audio.equalizer_gains" => {
                    match crate::equalizer::parse_gains(v) {
                        Some(gains) => {
                            self.equalizer_gains = gains;
                            explicit_gains = true;
                        }
                        // Corruption dite au journal, jamais
                        // une courbe à moitié devinée : plat
                        // (ou migration ci-dessous).
                        None => eprintln!(
                            "[pandia-neuf] gains égaliseur                              illisibles, ligne ignorée"
                        ),
                    }
                    continue;
                }
                "audio.equalizer_user_preset_next" => {
                    if let Ok(n) = v.trim().parse::<usize>() {
                        if n >= 1 {
                            self.equalizer_user_preset_next =
                                self.equalizer_user_preset_next.max(n);
                        }
                    }
                    continue;
                }
                id if id.starts_with("audio.equalizer_user_preset.") => {
                    // Profils utilisateur : relecture
                    // défensive, plafond, aucun doublon de
                    // nom ni de courbe, ordre du fichier
                    // gardé. Ligne illisible ignorée.
                    let parsed =
                        crate::equalizer::parse_user_preset(v);
                    if parsed.is_none() {
                        eprintln!(
                            "[pandia-neuf] profil égaliseur illisible, ligne ignorée"
                        );
                    }
                    if let Some(preset) = parsed {
                        let duplicate = self
                            .equalizer_user_presets
                            .iter()
                            .any(|kept| {
                                kept.name == preset.name
                                    || crate::equalizer::user_preset_index(
                                        preset.gains,
                                        std::slice::from_ref(kept),
                                    )
                                    .is_some()
                            });
                        if !duplicate
                            && self.equalizer_user_presets.len()
                                < crate::equalizer::EQ_USER_PRESETS_MAX
                        {
                            self.equalizer_user_presets.push(preset);
                        }
                    }
                    continue;
                }
                id if id.starts_with(
                    "interface.playlist_favorite.",
                ) => {
                    // Favoris : empreinte hexadécimale
                    // bornée seulement, aucun doublon,
                    // plafond. Ligne illisible ignorée,
                    // jamais un favori deviné.
                    let key = v.trim();
                    let valid = key.len() == 36
                        && key.starts_with("fav:")
                        && key[4..].bytes().all(|b| {
                            b.is_ascii_hexdigit()
                                && !b.is_ascii_uppercase()
                        });
                    if valid
                        && !self.playlist_favorites
                            .iter().any(|fav| fav == key)
                        && self.playlist_favorites.len()
                            < PLAYLIST_FAVORITES_MAX
                    {
                        self.playlist_favorites
                            .push(key.to_string());
                    }
                    continue;
                }
                id if id.starts_with(
                    "interface.playlist_collapsed_group.",
                ) => {
                    // Groupes playlist repliés : relecture
                    // défensive, clé préfixée et bornée,
                    // aucun doublon, plafond, ordre du
                    // fichier gardé. Ligne illisible
                    // ignorée, jamais un groupe deviné.
                    let mut key = String::with_capacity(v.len());
                    let mut chars = v.chars();
                    while let Some(c) = chars.next() {
                        if c == '\\' {
                            match chars.next() {
                                Some('n') => key.push('\n'),
                                Some('r') => key.push('\r'),
                                Some(other) => key.push(other),
                                None => key.push('\\'),
                            }
                        } else {
                            key.push(c);
                        }
                    }
                    if key.starts_with("group:")
                        && key.chars().count() <= 200
                        && !key.contains(['\n', '\r'])
                        && !self
                            .playlist_collapsed_groups
                            .contains(&key)
                        && self.playlist_collapsed_groups.len()
                            < PLAYLIST_COLLAPSED_GROUPS_MAX
                    {
                        self.playlist_collapsed_groups.push(key);
                    }
                    continue;
                }
                _ => {}
            }
            let Some(f) = self.field_mut(id.trim()) else { continue };
            match f.kind {
                SettingKind::Bool => match v.trim() {
                    "1" | "true" => { f.set_bool(true); }
                    "0" | "false" => { f.set_bool(false); }
                    _ => {} // valeur invalide : on garde l'actuelle
                },
                SettingKind::Number{..} => { if let Ok(n)=v.trim().parse() { f.set_number(n); } }
                SettingKind::Choice(_) => { if let Ok(c)=v.trim().parse() { f.set_choice(c); } }
                SettingKind::Text => {
                    let mut t = String::with_capacity(v.len());
                    let mut chars = v.chars();
                    while let Some(c) = chars.next() {
                        if c == '\\' {
                            match chars.next() {
                                Some('n') => t.push('\n'),
                                Some('r') => t.push('\r'),
                                Some(other) => t.push(other),
                                None => t.push('\\'),
                            }
                        } else { t.push(c); }
                    }
                    f.set_text(t);
                }
            }
        }
        if !explicit_playlist_width {
            let inherited = self
                .field("interface.sidebar_width")
                .and_then(|f| f.as_number());
            if let (Some(width), Some(f)) = (
                inherited,
                self.field_mut("interface.sidebar_width_playlist"),
            ) {
                f.set_number(width);
            }
        }
        if legacy_cache_default {
            if let Some(f) = self.field_mut("advanced.memory_cache") {
                f.set_number(150.0);
            }
        }
        if legacy_equalizer && !explicit_gains {
            self.equalizer_gains =
                crate::equalizer::EQ_LEGACY_GAINS_DB;
        }
        if let Some(legacy) = legacy_sidebar {
            for (explicit, id) in explicit_sidebar.iter().zip([
                "interface.sidebar_position_settings",
                "interface.sidebar_position_playlist",
            ]) {
                if !explicit {
                    if let Some(f) = self.field_mut(id) {
                        f.set_choice(legacy);
                    }
                }
            }
        }
    }
    /// Sauvegarde atomique (temp + rename), comme Settings.
    pub fn save_to(&self, path: &std::path::Path) -> std::io::Result<()> {
        crate::atomic_write::write_atomic(path, self.serialize().as_bytes())
    }
    pub fn reset_all(&mut self) {
        self.equalizer_gains = [0.0; 10];
        self.equalizer_user_presets.clear();
        self.equalizer_user_preset_next = 1;
        self.playlist_collapsed_groups.clear();
        self.playlist_favorites.clear();
        for field in self
            .pages
            .iter_mut()
            .flat_map(|p| p.sections.iter_mut())
            .flat_map(|s| s.fields.iter_mut())
        {
            field.reset();
        }
    }

    // -- Conversion mpv -------------------------------------------------------
    //
    // Lecture défensive des champs : `pages`/`value` sont publics, un champ
    // peut donc contenir une valeur d'un autre type, un choix hors limites
    // ou un nombre non fini si l'appelant a muté le modèle directement.
    // Dans ce cas on retombe sur la valeur par défaut du champ, puis sur
    // le repli codé ici (celui de `Preferences::new`), jamais sur une
    // valeur que mpv refuserait.

    fn pref_bool(&self, id: &str, fallback: bool) -> bool {
        match self.field(id) {
            Some(field) => field
                .as_bool()
                .or(match field.default {
                    SettingValue::Bool(value) => Some(value),
                    _ => None,
                })
                .unwrap_or(fallback),
            None => fallback,
        }
    }

    fn pref_choice(&self, id: &str, fallback: usize) -> usize {
        let Some(field) = self.field(id) else { return fallback };
        let option_count = match &field.kind {
            SettingKind::Choice(options) => options.len(),
            _ => return fallback,
        };
        let from_value = match field.value {
            SettingValue::Choice(index) if index < option_count => Some(index),
            _ => None,
        };
        let from_default = match field.default {
            SettingValue::Choice(index) if index < option_count => Some(index),
            _ => None,
        };
        from_value.or(from_default).unwrap_or(fallback.min(option_count.saturating_sub(1)))
    }

    fn pref_number(&self, id: &str, fallback: f64) -> f64 {
        let Some(field) = self.field(id) else { return fallback };
        let value = field
            .as_number()
            .filter(|n| n.is_finite())
            .or(match field.default {
                SettingValue::Number(n) if n.is_finite() => Some(n),
                _ => None,
            })
            .unwrap_or(fallback);
        match field.kind {
            SettingKind::Number { min, max, .. } => value.clamp(min, max),
            _ => value,
        }
    }

    fn pref_text(&self, id: &str, fallback: &str) -> String {
        match self.field(id) {
            Some(field) => field
                .as_text()
                .map(str::to_string)
                .or(match &field.default {
                    SettingValue::Text(text) => Some(text.clone()),
                    _ => None,
                })
                .unwrap_or_else(|| fallback.to_string()),
            None => fallback.to_string(),
        }
    }

    /// Conversion en propriétés mpv de tous les champs dans le périmètre
    /// qui ont un équivalent mpv réel, dans un ordre stable.
    ///
    /// Comme [`QuickSettings::to_mpv_properties`], toutes les propriétés
    /// gérées sont émises, même neutres (chaîne `af` vide, `slang` vide,
    /// dossier de captures vide…), pour que l'application de la liste
    /// synchronise mpv avec le modèle, y compris quand un réglage vient
    /// d'être désactivé. L'appelant doit appliquer les paires **dans
    /// l'ordre** (`mpv_set_property_string` une par une) : en cas de
    /// doublon, la dernière valeur gagne.
    ///
    /// Champs convertis, dans l'ordre d'émission :
    /// - `video.hardware_decoding` → `hwdec`
    ///   (Automatique = `auto-safe`, Activé = `auto`, Désactivé = `no`) ;
    /// - `video.deinterlace` → `deinterlace` ;
    /// - `video.default_aspect` → `video-aspect-override` et
    ///   `video.default_rotation` → `video-rotate` (mêmes valeurs que les
    ///   réglages rapides, via [`AspectRatio`]/[`Rotation`]) ;
    /// - `general.screenshot_folder` → `screenshot-directory` (vide =
    ///   dossier courant, défaut mpv), `video.screenshot_format` →
    ///   `screenshot-format`, `video.screenshot_quality` →
    ///   `screenshot-jpeg-quality` ;
    /// - `audio.max_volume` → `volume-max`, `audio.output_device` →
    ///   `audio-device` (vide = `auto`), `audio.default_delay` →
    ///   `audio-delay` ;
    /// - gains de l'égaliseur 10 bandes + `audio.normalize` → une seule
    ///   chaîne `af` combinée (voir
    ///   [`crate::equalizer::managed_audio_chain`]) ;
    /// - `subtitles.auto_load` → `sub-auto` (Toujours = `all`,
    ///   Si aucun intégré = `fuzzy`, Jamais = `no` ; mpv n'a pas de mode
    ///   « seulement si aucun sous-titre intégré », `fuzzy` est
    ///   l'approximation la plus proche, sans charger tout le dossier),
    /// - `audio.preferred_languages` → `alang` et
    ///   `subtitles.preferred_languages` → `slang` (nettoyés/dédoublonnés ;
    ///   le choix explicite par fichier, mémorisé dans
    ///   `track-choices.txt`, est réappliqué après chargement et
    ///   gagne sur ces préférences),
    ///   `subtitles.font` → `sub-font` (vide = `sans-serif`, défaut mpv),
    ///   `subtitles.font_scale` → `sub-scale` (% converti en facteur),
    ///   `subtitles.text_color` → `sub-color` (`#RRGGBB` converti en
    ///   `#AARRGGBB` opaque, invalide = blanc), `subtitles.background` →
    ///   `sub-border-style` + `sub-back-color` (`background-box` sur fond
    ///   noir semi-opaque, sinon `outline-and-shadow` + fond transparent),
    ///   `subtitles.default_delay` → `sub-delay`,
    ///   `subtitles.position` → `sub-pos` assaini 0..=100 ;
    /// - `advanced.memory_cache` → `cache` + `demuxer-max-bytes`
    ///   (Mio convertis en octets ; 0 = `cache=no`) ;
    /// - `advanced.logging` + `advanced.log_level` → `msg-level`
    ///   (désactivé = `all=no`, sinon `all=error|warn|info|debug` ; le
    ///   fichier de journal lui-même, `log-file`, reste à la charge de
    ///   l'application, qui seule connaît le chemin) ;
    /// - `advanced.mpv_options` → paires `clé=valeur` analysées et
    ///   filtrées par [`parse_mpv_options`], émises **en dernier** : une
    ///   option explicite de l'utilisateur avancé écrase donc le champ
    ///   géré correspondant (y compris `af`).
    ///
    /// Ne produisent volontairement aucune propriété : les pages Réseau
    /// et Modules (hors périmètre), et les champs d'application sans
    /// équivalent mpv (reprise/historique/volume mémorisé/langue/mises à
    /// jour, thème/animations/barre de titre/contrôles/panneau/curseur,
    /// souris et recherche, raccourcis, entretien et bibliothèque).
    ///
    /// Effet temporel côté mpv : la plupart des propriétés agissent
    /// immédiatement, mais `hwdec`, `sub-auto`, `slang`, `cache` et
    /// `audio-device` ne prennent pleinement effet qu'au prochain fichier
    /// (ou à la réinitialisation du flux concerné). Les réglages rapides
    /// partagent `video-aspect-override`, `video-rotate`, `audio-delay`,
    /// `sub-delay` et `sub-scale` : l'appelant doit les appliquer après
    /// cette liste pour que le panneau rapide gagne sur les défauts.
    pub fn mpv_properties(&self) -> Vec<(String, String)> {
        let mut props: Vec<(String, String)> = Vec::with_capacity(32);
        let push = |props: &mut Vec<(String, String)>, key: &str, value: String| {
            props.push((key.to_string(), value));
        };

        // Vidéo : décodage, image par défaut.
        push(&mut props, "hwdec", hwdec_value(self.pref_choice("video.hardware_decoding", 0)).to_string());
        push(&mut props, "deinterlace", yes_no(self.pref_bool("video.deinterlace", false)).to_string());
        let aspect = AspectRatio::ALL
            .get(self.pref_choice("video.default_aspect", 0))
            .copied()
            .unwrap_or_default();
        push(&mut props, "video-aspect-override", aspect.mpv_value().to_string());
        let rotation = Rotation::ALL
            .get(self.pref_choice("video.default_rotation", 0))
            .copied()
            .unwrap_or_default();
        push(&mut props, "video-rotate", rotation.degrees().to_string());

        // Captures d'écran.
        let screenshot_dir = sanitize_single_line(&self.pref_text("general.screenshot_folder", ""), "");
        push(&mut props, "screenshot-directory", screenshot_dir);
        push(
            &mut props,
            "screenshot-format",
            screenshot_format_value(self.pref_choice("video.screenshot_format", 0)).to_string(),
        );
        let quality = self.pref_number("video.screenshot_quality", 90.0).round().clamp(1.0, 100.0);
        push(&mut props, "screenshot-jpeg-quality", format!("{}", quality as i64));

        // Audio : volume, sortie, délai, filtres combinés.
        push(&mut props, "volume-max", fmt_number(self.pref_number("audio.max_volume", 130.0)));
        let device = sanitize_single_line(&self.pref_text("audio.output_device", "auto"), "auto");
        push(&mut props, "audio-device", if device.is_empty() { "auto".to_string() } else { device });
        push(&mut props, "audio-delay", fmt_number(self.pref_number("audio.default_delay", 0.0)));
        push(&mut props, "alang", sanitize_language_list(&self.pref_text("audio.preferred_languages", "fr,en")));
        push(
            &mut props,
            "af",
            crate::equalizer::managed_audio_chain(
                self.pref_bool("audio.normalize", false),
                self.equalizer_gains,
            ),
        );

        // Sous-titres : chargement, langue, apparence, délai.
        push(&mut props, "sub-auto", sub_auto_value(self.pref_choice("subtitles.auto_load", 0)).to_string());
        push(&mut props, "slang", sanitize_language_list(&self.pref_text("subtitles.preferred_languages", "fr,en")));
        let font = sanitize_single_line(&self.pref_text("subtitles.font", ""), "sans-serif");
        push(&mut props, "sub-font", if font.is_empty() { "sans-serif".to_string() } else { font });
        push(&mut props, "sub-scale", fmt_number(self.pref_number("subtitles.font_scale", 100.0) / 100.0));
        push(&mut props, "sub-color", normalize_sub_color(&self.pref_text("subtitles.text_color", "#FFFFFF")));
        if self.pref_bool("subtitles.background", false) {
            push(&mut props, "sub-border-style", "background-box".to_string());
            push(&mut props, "sub-back-color", "#A0000000".to_string());
        } else {
            push(&mut props, "sub-border-style", "outline-and-shadow".to_string());
            push(&mut props, "sub-back-color", "#00000000".to_string());
        }
        push(&mut props, "sub-delay", fmt_number(self.pref_number("subtitles.default_delay", 0.0)));
        push(&mut props, "sub-pos", fmt_number(sanitize_sub_pos(self.pref_number("subtitles.position", SUB_POS_DEFAULT))));
        push(&mut props, "secondary-sub-pos", fmt_number(sanitize_secondary_sub_pos(self.pref_number("subtitles.secondary_position", SECONDARY_SUB_POS_DEFAULT))));

        // Avancé : cache mémoire, journaux.
        let (cache, cache_bytes, cache_back_bytes) =
            cache_values(self.pref_number("advanced.memory_cache", 150.0));
        push(&mut props, "cache", cache.to_string());
        push(&mut props, "demuxer-max-bytes", cache_bytes);
        push(&mut props, "demuxer-max-back-bytes", cache_back_bytes);
        push(
            &mut props,
            "msg-level",
            msg_level_value(
                self.pref_bool("advanced.logging", false),
                self.pref_choice("advanced.log_level", 2),
            )
            .to_string(),
        );

        // Options libres de l'utilisateur avancé, en dernier (elles gagnent).
        props.extend(parse_mpv_options(&self.pref_text("advanced.mpv_options", "")));
        props
    }
}

fn yes_no(value: bool) -> &'static str {
    if value { "yes" } else { "no" }
}

/// `video.hardware_decoding` : Automatique / Activé / Désactivé.
/// `auto-safe` ne tente que les décodeurs matériels sûrs (recommandation
/// mpv) ; `auto` tente tout, y compris les chemins moins sûrs, ce qui
/// correspond à un « Activé » explicite.
fn hwdec_value(choice: usize) -> &'static str {
    match choice {
        1 => "auto",
        2 => "no",
        _ => "auto-safe",
    }
}

fn screenshot_format_value(choice: usize) -> &'static str {
    match choice {
        1 => "jpeg",
        _ => "png",
    }
}

/// `subtitles.auto_load` : Toujours / Si aucun intégré / Jamais.
fn sub_auto_value(choice: usize) -> &'static str {
    match choice {
        1 => "fuzzy",
        2 => "no",
        _ => "all",
    }
}

/// Nettoie une liste de langues préférées pour `alang`/`slang` : séparateurs
/// virgule/point-virgule/espace acceptés, jetons limités à
/// `[a-z0-9-]` (codes type `fr`, `pt-br`, `zh-hans`), minuscules,
/// dédoublonnés dans l'ordre. Tout jeton invalide est écarté ; une liste
/// entièrement invalide donne une chaîne vide (aucune préférence).
fn sanitize_language_list(text: &str) -> String {
    let mut languages: Vec<String> = Vec::new();
    for token in text.split([',', ';', ' ', '\t']) {
        let token = token.trim().to_ascii_lowercase();
        let valid = !token.is_empty()
            && token.len() <= 16
            && !token.starts_with('-')
            && !token.ends_with('-')
            && token.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        if valid && !languages.contains(&token) {
            languages.push(token);
        }
    }
    languages.join(",")
}

/// Couleur de texte des sous-titres pour `sub-color`, au format mpv
/// `#AARRGGBB`. `#RRGGBB` (le format du champ, défaut `#FFFFFF`) est
/// rendu opaque ; `#AARRGGBB` est conservé tel quel. Toute autre forme
/// retombe sur le blanc opaque plutôt que d'émettre une valeur refusée.
fn normalize_sub_color(text: &str) -> String {
    let hex = text.trim().strip_prefix('#').unwrap_or_else(|| text.trim());
    let valid = (hex.len() == 6 || hex.len() == 8)
        && hex.chars().all(|c| c.is_ascii_hexdigit());
    if !valid {
        return "#FFFFFFFF".to_string();
    }
    let hex = hex.to_ascii_uppercase();
    if hex.len() == 6 {
        format!("#FF{hex}")
    } else {
        format!("#{hex}")
    }
}

/// Texte sur une seule ligne, sans caractère de contrôle : un chemin de
/// captures, un nom de police ou un identifiant de périphérique qui en
/// contient est invalide et retombe sur `fallback`. Les espaces de bord
/// sont retirés, l'intérieur est conservé (chemins Windows, noms avec
/// espaces, identifiants `wasapi/{…}`).
fn sanitize_single_line(text: &str, fallback: &str) -> String {
    let trimmed = text.trim();
    if trimmed.chars().any(|c| c.is_control()) {
        fallback.to_string()
    } else {
        trimmed.to_string()
    }
}

/// `advanced.memory_cache` (Mio) → (`cache`, avant, arrière).
/// 0 désactive le cache ; sinon le cache est forcé (mpv ne
/// l'active par défaut que pour le réseau) avec le plafond
/// demandé. L'arrière vaut un tiers de l'avant, borné à
/// 50 Mio (défaut libmpv) : le seek arrière local relit le
/// disque, garder 512 Mio en RAM ne servait à rien.
fn cache_values(memory_cache_mib: f64) -> (&'static str, String, String) {
    let mib = if memory_cache_mib.is_finite() {
        memory_cache_mib.round().clamp(0.0, 4096.0)
    } else {
        150.0
    };
    if mib <= 0.0 {
        ("no", "0".to_string(), "0".to_string())
    } else {
        let back_mib = (mib / 3.0).floor().clamp(1.0, 50.0);
        (
            "yes",
            format!("{}", (mib as u64) * 1024 * 1024),
            format!("{}", (back_mib as u64) * 1024 * 1024),
        )
    }
}

/// `advanced.logging` + `advanced.log_level`
/// (Erreurs / Avertissements / Informations / Débogage) → `msg-level`.
fn msg_level_value(logging: bool, level_choice: usize) -> &'static str {
    if !logging {
        return "all=no";
    }
    match level_choice {
        0 => "all=error",
        1 => "all=warn",
        3 => "all=debug",
        _ => "all=info",
    }
}

/// Nombre maximal d'options libres retenues, longueur maximale d'une
/// valeur : bornes anti-abus pour un champ texte libre.
pub const MPV_OPTIONS_MAX_COUNT: usize = 128;
pub const MPV_OPTION_VALUE_MAX_CHARS: usize = 2048;

/// Analyse le champ `advanced.mpv_options` en paires `clé=valeur` sûres.
///
/// Format accepté, volontairement proche d'un `mpv.conf` :
/// - une option par ligne, ou séparées par `;` quand ce qui suit a la
///   forme `clé=` (un `;` dans une valeur, ex. un message OSD, est donc
///   conservé) ; les lignes vides et les commentaires `#…` sont ignorés ;
/// - préfixe `--` optionnel, `_` normalisé en `-`, clé en minuscules ;
/// - `clé=valeur`, valeur éventuellement entre guillemets simples ou
///   doubles (retirés) ; une clé seule vaut `yes`, `no-clé` seul vaut
///   `clé=no` (convention mpv) ;
/// - les doublons sont conservés dans l'ordre : appliquées
///   séquentiellement, la dernière valeur gagne.
///
/// Sécurité : ce champ peut venir d'un fichier de préférences importé,
/// il ne doit pas devenir un vecteur d'exécution. Sont refusées les
/// options de scripts/plugins (`script*`, `load-*`, `*plugin*`,
/// `glsl-shader*`, `lavfi-complex`), d'IPC et de configuration
/// (`input-ipc*`, `input-conf`, `*config*`, `include`, `profile*` —
/// `profile-cond` évalue des expressions), de lecture/écriture de
/// fichiers (`*file*` sauf `loop-file`, suffixes `-dir`/`-directory`/
/// `-path`/`-paths`, `log-file`, `stream-record`, `screenshot-template`,
/// options d'encodage `o`/`of`…), de réseau (`ytdl*`, `http-*`,
/// `tls-*`, `cookies*`, valeurs contenant `://`), ainsi que `vo`/`ao`
/// (le lecteur possède la sortie vidéo libmpv et le périphérique se
/// règle par `audio.output_device`), `wid` et `osc` (interface Pandia).
/// Dans les valeurs, les filtres sources FFmpeg (`movie=`, `amovie=`,
/// `subtitles=`, `textfile=`, `fontfile=`) sont refusés. Clés limitées à
/// `[a-z][a-z0-9-]*`, valeurs sans caractère de contrôle et bornées
/// ([`MPV_OPTION_VALUE_MAX_CHARS`], [`MPV_OPTIONS_MAX_COUNT`] options).
///
/// Ce filtre est une liste de refus, pas un bac à sable : mpv reste
/// juge des options inconnues ou invalides, que l'appelant doit
/// journaliser comme refusées plutôt qu'ignorer en silence.
pub fn parse_mpv_options(text: &str) -> Vec<(String, String)> {
    let mut options: Vec<(String, String)> = Vec::new();
    for raw_entry in split_mpv_option_entries(text) {
        if options.len() >= MPV_OPTIONS_MAX_COUNT {
            break;
        }
        let entry = raw_entry.trim();
        if entry.is_empty() || entry.starts_with('#') {
            continue;
        }
        let entry = entry.strip_prefix("--").unwrap_or(entry).trim_start();
        let (raw_key, raw_value) = match entry.split_once('=') {
            Some((key, value)) => (key.trim(), Some(value.trim())),
            None => (entry.trim(), None),
        };
        // Clé seule : `deinterlace` = yes, `no-deinterlace` = no.
        let (raw_key, value) = match (raw_key.strip_prefix("no-"), raw_value) {
            (Some(stripped), None) if !stripped.is_empty() => (stripped, "no".to_string()),
            (_, Some(value)) => (raw_key, unquote_mpv_value(value)),
            (_, None) => (raw_key, "yes".to_string()),
        };
        let key = raw_key.to_ascii_lowercase().replace('_', "-");
        if !is_valid_mpv_option_key(&key) || !is_safe_mpv_option(&key, &value) {
            continue;
        }
        options.push((key, value));
    }
    options
}

fn is_valid_mpv_option_key(key: &str) -> bool {
    (2..=64).contains(&key.len())
        && key.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && !key.ends_with('-')
        && !key.contains("--")
        && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn is_safe_mpv_option(key: &str, value: &str) -> bool {
    const DENIED_EXACT: &[&str] = &[
        "ao", "vo", "idle", "keep-open", "wid", "osc", "include", "use-filedir-conf", "input-conf",
        "input-commands", "input-command", "dump-stats", "stream-record",
        "stream-dump", "screenshot-template", "playlist", "input-playlist",
        "edl-playlist", "o", "of", "ofopts", "ovcopts", "oacopts", "ofps",
        "lavfi-complex", "referrer", "user-agent",
    ];
    const DENIED_PREFIXES: &[&str] = &[
        "script", "load-", "profile", "ytdl", "input-ipc", "http-", "https-",
        "tls-", "cookies", "lavf-", "stream-lavf", "demuxer-lavf",
        "watch-later",
    ];
    if DENIED_EXACT.contains(&key)
        || DENIED_PREFIXES.iter().any(|prefix| key.starts_with(prefix))
        || key.contains("script")
        || key.contains("plugin")
        || key.contains("ipc")
        || key.contains("config")
        || key.contains("include")
        || key.contains("shader")
        || (key.contains("file") && key != "loop-file")
        || key.ends_with("-dir")
        || key.ends_with("-directory")
        || key.ends_with("-path")
        || key.ends_with("-paths")
    {
        return false;
    }
    if value.chars().count() > MPV_OPTION_VALUE_MAX_CHARS
        || value.chars().any(|c| c.is_control())
        || value.contains("://")
    {
        return false;
    }
    let lower = value.to_ascii_lowercase();
    !["movie=", "amovie=", "subtitles=", "textfile=", "fontfile="]
        .iter()
        .any(|needle| lower.contains(needle))
}

/// Retire une paire de guillemets englobants. Dans des guillemets doubles,
/// `\"` et `\\` sont dé-échappés ; les guillemets simples sont littéraux.
fn unquote_mpv_value(value: &str) -> String {
    let bytes = value.as_bytes();
    if bytes.len() >= 2 && bytes[0] == bytes[bytes.len() - 1] && (bytes[0] == b'"' || bytes[0] == b'\'') {
        let inner = &value[1..value.len() - 1];
        if bytes[0] == b'"' {
            inner.replace("\\\"", "\"").replace("\\\\", "\\")
        } else {
            inner.to_string()
        }
    } else {
        value.to_string()
    }
}

/// Découpe le texte des options libres en entrées : retours à la ligne
/// toujours, `;` seulement hors guillemets et quand la suite a la forme
/// `clé=` (ou `--clé=`), pour ne pas casser une valeur contenant `;`.
/// Un guillemet n'ouvre une zone protégée que juste après un `=`, pour
/// qu'une apostrophe dans une valeur ne bloque pas le découpage.
fn split_mpv_option_entries(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut entries: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut previous_non_space: Option<char> = None;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match quote {
            Some(q) => {
                current.push(c);
                if c == q && previous_non_space != Some('\\') {
                    quote = None;
                }
            }
            None if c == '\n' || c == '\r' => {
                entries.push(std::mem::take(&mut current));
            }
            None if c == ';' && looks_like_option_start(&chars, i + 1) => {
                entries.push(std::mem::take(&mut current));
            }
            None => {
                if (c == '"' || c == '\'') && previous_non_space == Some('=') {
                    quote = Some(c);
                }
                current.push(c);
            }
        }
        if !c.is_whitespace() {
            previous_non_space = Some(c);
        }
        i += 1;
    }
    entries.push(current);
    entries
}

/// Vrai si, à partir de `start`, on trouve `[espaces] [--] clé [espaces] =`
/// avec une clé de forme plausible.
fn looks_like_option_start(chars: &[char], start: usize) -> bool {
    let mut i = start;
    while i < chars.len() && (chars[i] == ' ' || chars[i] == '\t') {
        i += 1;
    }
    if i + 1 < chars.len() && chars[i] == '-' && chars[i + 1] == '-' {
        i += 2;
    }
    let key_start = i;
    while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '-' || chars[i] == '_') {
        i += 1;
    }
    if i == key_start || !chars[key_start].is_ascii_alphabetic() {
        return false;
    }
    while i < chars.len() && (chars[i] == ' ' || chars[i] == '\t') {
        i += 1;
    }
    i < chars.len() && chars[i] == '='
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn item(name: &str) -> PlaylistItem {
        PlaylistItem::new(format!("/films/{name}.mkv"), name, Some(3600.0))
    }

    fn playlist_of(names: &[&str]) -> Playlist {
        Playlist::from_items(names.iter().map(|n| item(n)))
    }

    fn titles(playlist: &Playlist) -> Vec<&str> {
        playlist.items().iter().map(|i| i.title.as_str()).collect()
    }


    // -- Sélection multiple façon IINA --------------------------------

    fn selected_titles(p: &Playlist) -> Vec<&str> {
        p.selected_indices()
            .iter()
            .map(|i| p.items()[*i].title.as_str())
            .collect()
    }

    #[test]
    fn selection_ctrl_maj_et_clic_simple() {
        let mut p = playlist_of(&["a", "b", "c", "d", "e"]);
        // Clic simple : ligne seule, ancre posée.
        assert!(p.select_click(1, false, false));
        assert_eq!(selected_titles(&p), ["b"]);
        // Maj+clic : plage ancre..clic, ancre inchangée,
        // deuxième Maj+clic repart de la même ancre.
        assert!(p.select_click(3, false, true));
        assert_eq!(selected_titles(&p), ["b", "c", "d"]);
        assert!(p.select_click(0, false, true));
        assert_eq!(selected_titles(&p), ["a", "b"]);
        // Ctrl+clic bascule sans toucher le reste, ancre déplacée.
        assert!(p.select_click(4, true, false));
        assert_eq!(selected_titles(&p), ["a", "b", "e"]);
        assert!(p.select_click(0, true, false));
        assert_eq!(selected_titles(&p), ["b", "e"]);
        // Ctrl+Maj+clic : union de la plage depuis l'ancre (a).
        assert!(p.select_click(2, true, true));
        assert_eq!(selected_titles(&p), ["a", "b", "c", "e"]);
        // Hors limites : rien.
        assert!(!p.select_click(9, true, false));
        assert_eq!(p.selected_count(), 4);
        // Échap : efface, dit qu'il a consommé ; second Échap libre.
        assert!(p.clear_selection());
        assert!(!p.has_selection());
        assert!(!p.clear_selection());
        // Maj+clic sans ancre : ligne seule, ancre posée.
        assert!(p.select_click(2, false, true));
        assert_eq!(selected_titles(&p), ["c"]);
        assert!(p.select_click(4, false, true));
        assert_eq!(selected_titles(&p), ["c", "d", "e"]);
    }

    #[test]
    fn tout_selectionner_absentes_et_ancre() {
        let mut p = playlist_of(&["a", "b", "c"]);
        let mut absent = item("absent"); absent.missing = true;
        p.add(absent); p.set_current(1);
        p.select_click(2, false, false);
        assert_eq!(p.select_all(), 4);
        assert_eq!(selected_titles(&p), ["a","b","c","absent"]);
        // Ancre c gardée : Maj+clic repart de c.
        p.select_click(0, false, true);
        assert_eq!(selected_titles(&p), ["a","b","c"]);
        let mut q = Playlist::default();
        assert_eq!(q.select_all(), 0);
        assert!(!q.has_selection());
    }

    #[test]
    fn selection_suit_les_films_pas_les_indices() {
        let mut p = playlist_of(&["d", "b", "a", "c"]);
        p.set_current(0);
        p.select_click(0, false, false); // d
        p.select_click(2, true, false); // + a
        assert_eq!(selected_titles(&p), ["d", "a"]);
        // Tri : mêmes films sélectionnés, nouvel ordre.
        assert!(p.sort_by_name());
        assert_eq!(titles(&p), ["a", "b", "c", "d"]);
        assert_eq!(selected_titles(&p), ["a", "d"]);
        // Glisser (move_item) et mélange/démélange : idem.
        assert!(p.move_item(3, 0));
        assert_eq!(selected_titles(&p), ["d", "a"]);
        p.shuffle(7);
        assert_eq!(p.selected_count(), 2);
        assert!(p.is_selected(p.items().iter().position(|i| i.title == "a").unwrap()));
        assert!(p.unshuffle());
        assert_eq!(selected_titles(&p), ["d", "a"]);
        // Ajout : pas sélectionné d'office, sélection intacte.
        assert!(p.add(item("z")));
        assert_eq!(selected_titles(&p), ["d", "a"]);
        // Retrait unitaire d'un sélectionné : purgé, l'autre reste.
        let pos_a = p.items().iter().position(|i| i.title == "a").unwrap();
        p.remove(pos_a);
        assert_eq!(selected_titles(&p), ["d"]);
        // Resync partielle : le parti est purgé, pas de fantôme.
        let restants: Vec<PlaylistItem> = p
            .items()
            .iter()
            .filter(|i| i.title != "d")
            .cloned()
            .collect();
        p.resync_to(restants, None);
        assert!(!p.has_selection());
        assert_eq!(p.selection_label(false), None);
    }

    #[test]
    fn glisser_multi_lignes_bloc_ordre_relatif() {
        // Sélection non contiguë b+d, saisie b vers le bas :
        // le bloc atterrit groupé, ordre relatif gardé.
        let mut p = playlist_of(&["a", "b", "c", "d", "e"]);
        p.set_current(4); // e en cours, hors sélection
        p.select_click(1, false, false);
        p.select_click(3, true, false);
        assert!(p.move_selected_to(1, 3));
        assert_eq!(titles(&p), ["a", "c", "e", "b", "d"]);
        assert_eq!(selected_titles(&p), ["b", "d"]);
        assert_eq!(p.current_item().unwrap().title, "e");
        assert_eq!(p.current_index(), Some(2));
        // Saisie d (2e du bloc) vers le haut : d vise
        // l'indice 1, le bloc remonte groupé.
        assert!(p.move_selected_to(4, 1));
        assert_eq!(titles(&p), ["b", "d", "a", "c", "e"]);
        assert_eq!(selected_titles(&p), ["b", "d"]);
        // Borne basse déjà atteinte, puis d vers la fin.
        assert!(!p.move_selected_to(0, 0));
        assert!(p.move_selected_to(1, 4));
        assert_eq!(titles(&p), ["a", "c", "e", "b", "d"]);
        // Courant dans le bloc : il suit son élément.
        p.set_current(3); // b
        assert!(p.move_selected_to(4, 0));
        assert_eq!(titles(&p), ["b", "d", "a", "c", "e"]);
        assert_eq!(p.current_index(), Some(0));
        // Dépôt reproduisant le même ordre : rien ne bouge,
        // tri actif conservé.
        p.sort_mode = Some(SortMode::ByName);
        assert!(!p.move_selected_to(0, 0));
        assert_eq!(titles(&p), ["b", "d", "a", "c", "e"]);
        assert_eq!(p.sort_mode(), Some(SortMode::ByName));
        // Ligne non sélectionnée, hors limites : refus net.
        assert!(!p.move_selected_to(2, 0));
        assert!(!p.move_selected_to(9, 0));
        assert!(!p.move_selected_to(0, 9));
        assert_eq!(titles(&p), ["b", "d", "a", "c", "e"]);
        // Sélection d'un seul : pas un glisser de bloc
        // (move_item garde ce cas), absent grisé en bloc ok.
        let mut q = playlist_of(&["a", "b", "c"]);
        let mut absent = item("absent"); absent.missing = true;
        q.add(absent);
        q.select_click(0, false, false);
        assert!(!q.move_selected_to(0, 2));
        q.select_click(3, true, false); // a + absent
        assert!(q.move_selected_to(3, 1));
        assert_eq!(titles(&q), ["a", "absent", "b", "c"]);
        assert!(q.items()[1].missing);
        // Tout sélectionné : aucun ordre nouveau possible.
        q.select_all();
        assert!(!q.move_selected_to(0, 3));
        assert_eq!(titles(&q), ["a", "absent", "b", "c"]);
        // Bloc déjà au bord visé : false, tri conservé —
        // c'est la garde qui évite toute commande libmpv
        // inutile (avec la sélection totale ci-dessus).
        let mut r = playlist_of(&["a", "b", "c", "d"]);
        r.select_click(0, false, false);
        r.select_click(1, true, false); // ancre b
        r.sort_mode = Some(SortMode::ByPath);
        assert!(!r.move_selected_to(0, 0));
        assert_eq!(titles(&r), ["a", "b", "c", "d"]);
        assert_eq!(r.sort_mode(), Some(SortMode::ByPath));
        // Ancre gardée après déplacement du bloc : le
        // Maj+clic suivant repart toujours de b.
        assert!(r.move_selected_to(0, 2));
        assert_eq!(titles(&r), ["c", "d", "a", "b"]);
        r.select_click(0, false, true);
        assert_eq!(selected_titles(&r), ["c", "d", "a", "b"]);
        // Courant absent grisé dans le bloc, et courant
        // None : aucun courant inventé ni perdu.
        let mut t = playlist_of(&["a", "b", "c"]);
        let mut absent = item("absent"); absent.missing = true;
        t.add(absent);
        t.set_current(3);
        t.select_click(1, false, false);
        t.select_click(3, true, false);
        assert!(t.move_selected_to(1, 0));
        assert_eq!(titles(&t), ["b", "absent", "a", "c"]);
        assert_eq!(t.current_index(), Some(1));
        t.clear_current();
        assert!(t.move_selected_to(0, 3));
        assert_eq!(t.current_index(), None);
        // Identité API : sélection éparse saisie à sa place
        // = regroupement du bloc autour de la ligne saisie
        // (documenté ci-dessus, filtré par l'UI en vrai).
        let mut u = playlist_of(&["a", "b", "c", "d", "e"]);
        u.select_click(1, false, false);
        u.select_click(3, true, false);
        assert!(u.move_selected_to(1, 1));
        assert_eq!(titles(&u), ["a", "b", "d", "c", "e"]);
    }

    #[test]
    fn deplacer_selection_un_pas_clavier_menu() {
        // Bloc éparse : un pas par le bord, ordre relatif
        // gardé, courant et sélection suivent.
        let mut p = playlist_of(&["a", "b", "c", "d", "e"]);
        p.set_current(3);
        p.select_click(1, false, false);
        p.select_click(3, true, false);
        assert!(p.can_move_selection(true));
        assert!(p.move_selection(true));
        // Vrai pas, trou préservé : b monte en tête, d
        // avance d'un rang seulement.
        assert_eq!(titles(&p), ["b", "a", "d", "c", "e"]);
        assert_eq!(selected_titles(&p), ["b", "d"]);
        assert_eq!(p.current_item().map(|i| i.title.as_str()), Some("d"));
        // b collé en tête mais d peut encore monter :
        // le pas suivant regroupe, puis plus rien.
        assert!(p.move_selection(true));
        assert_eq!(titles(&p), ["b", "d", "a", "c", "e"]);
        assert!(!p.can_move_selection(true));
        assert!(!p.move_selection(true));
        assert_eq!(titles(&p), ["b", "d", "a", "c", "e"]);
        assert!(p.move_selection(false));
        assert_eq!(titles(&p), ["a", "b", "d", "c", "e"]);
        // Éparse au bord bas : d collé en fin, b avance
        // d'un pas, puis plus rien.
        let mut q = playlist_of(&["a", "b", "c", "d"]);
        q.select_click(1, false, false);
        q.select_click(3, true, false);
        assert!(q.move_selection(false));
        assert_eq!(titles(&q), ["a", "c", "b", "d"]);
        assert!(!q.can_move_selection(false));
        assert!(!q.move_selection(false));
        // Éparse loin du bord : aucun regroupement, chaque
        // élément avance d'un seul rang, trou préservé.
        let mut r = playlist_of(&["a", "b", "c", "d", "e"]);
        r.select_click(0, false, false);
        r.select_click(3, true, false);
        assert!(r.move_selection(true));
        assert_eq!(titles(&r), ["a", "b", "d", "c", "e"]);
        assert!(r.can_move_selection(true));
        // Un seul sélectionné : pas unitaire, bornes dites.
        let mut u = playlist_of(&["a", "b", "c"]);
        u.select_click(0, false, false);
        assert!(!u.move_selection(true));
        assert!(u.move_selection(false));
        assert_eq!(titles(&u), ["b", "a", "c"]);
        assert_eq!(selected_titles(&u), ["a"]);
        // Sans sélection / tout sélectionné : rien ne bouge.
        let mut v = playlist_of(&["a", "b"]);
        assert!(!v.move_selection(true));
        assert!(!v.can_move_selection(false));
        v.select_all();
        assert!(!v.move_selection(true));
        assert!(!v.move_selection(false));
        assert_eq!(titles(&v), ["a", "b"]);
    }

    #[test]
    fn selection_ancre_retiree_et_absentes() {
        let mut p = playlist_of(&["a", "b", "c"]);
        let mut absent = item("absent");
        absent.missing = true;
        p.add(absent);
        // Absente grisée sélectionnable comme les autres.
        p.select_click(0, false, false);
        p.select_click(3, false, true);
        assert_eq!(selected_titles(&p), ["a", "b", "c", "absent"]);
        // Ancre retirée unitairement : Maj+clic repart proprement.
        p.remove(0);
        assert_eq!(selected_titles(&p), ["b", "c", "absent"]);
        p.clear_selection();
        p.select_click(0, false, true);
        assert_eq!(selected_titles(&p), ["b"]);
        // Vider sauf en cours purge la sélection des partis.
        p.set_current(1); // c
        p.select_click(0, false, false);
        p.select_click(2, true, false); // b + absent
        assert!(p.retain_only_current());
        assert!(!p.has_selection());
        // clear() : sélection et ancre parties.
        let mut q = playlist_of(&["a", "b"]);
        q.select_click(0, false, false);
        q.select_click(1, false, true);
        q.clear();
        assert!(!q.has_selection());
        assert!(!q.clear_selection());
    }

    #[test]
    fn retrait_selection_courant_et_etiquette_honnete() {
        let mut p = Playlist::from_items([
            PlaylistItem::new("/films/a.mkv", "a", Some(3600.0)),
            PlaylistItem::new("/films/b.mkv", "b", None),
            PlaylistItem::new("/films/c.mkv", "c", Some(60.0)),
            PlaylistItem::new("/films/d.mkv", "d", Some(120.0)),
        ]);
        p.set_current(1); // b en cours
        p.select_click(0, false, false);
        p.select_click(2, false, true); // a, b, c
        // Pied : nombre + plancher honnête (b sans durée).
        assert_eq!(p.selection_label(false).as_deref(), Some("3 · ≥ 1:01:00"));
        assert_eq!(
            p.selection_label_full(false).as_deref(),
            Some("3 · ≥ 1:01:00, 1 durée(s) inconnue(s)"));
        let removed = p.remove_selected();
        assert_eq!(
            removed.iter().map(|i| i.title.as_str()).collect::<Vec<_>>(),
            ["a", "b", "c"]);
        assert_eq!(titles(&p), ["d"]);
        assert!(!p.has_selection());
        // Tout sélectionner puis retirer : liste vide, aucun courant.
        p.select_click(0, false, false);
        assert_eq!(p.selection_label(false).as_deref(), Some("1 sél. · 2:00"));
        assert_eq!(p.remove_selected().len(), 1);
        assert!(p.is_empty());
        assert_eq!(p.current_index(), None);
        // Retirer sans sélection : rien, pas de panique.
        assert!(p.remove_selected().is_empty());
        // Durées toutes inconnues : aucune durée inventée.
        let mut q = Playlist::from_items([
            PlaylistItem::new("/films/x.mkv", "x", None),
            PlaylistItem::new("/films/y.mkv", "y", None),
        ]);
        q.select_click(0, false, false);
        q.select_click(1, true, false);
        assert_eq!(
            q.selection_label(false).as_deref(),
            Some("2 sél. · ?"));
        assert_eq!(
            q.selection_label(true).as_deref(),
            Some("2 sel. · ?"));
    }

    // -- Playlist : éléments -------------------------------------------------

    #[test]
    fn item_titre_vide_devient_nom_de_fichier() {
        let it = PlaylistItem::new("/films/Mon Film.mkv", "", None);
        assert_eq!(it.title, "Mon Film");
        let it = PlaylistItem::new("/musique/piste.mp3", "  ", Some(-3.0));
        assert_eq!(it.title, "piste");
        assert_eq!(it.duration_secs, None);
        assert_eq!(PlaylistItem::new("/a/b.mkv", "B", Some(f64::NAN)).duration_secs, None);
    }

    #[test]
    fn tri_nom_naturel_accents_et_courant_suit() {
        let mut p = Playlist::from_items([
            PlaylistItem::new("/films/ep10.mkv", "Épisode 10", Some(60.0)),
            PlaylistItem::new("/films/ep2.mkv", "episode 2", Some(60.0)),
            PlaylistItem::new("/films/ep1.mkv", "ÉPISODE 01", Some(60.0)),
            PlaylistItem::new("/films/autre.mkv", "À part", Some(60.0)),
        ]);
        assert!(p.set_current(0)); // Épisode 10
        assert!(p.sort_by_name(), "ordre changé");
        assert_eq!(titles(&p), ["À part", "ÉPISODE 01", "episode 2", "Épisode 10"]);
        assert_eq!(p.current_item().unwrap().title, "Épisode 10");
        assert_eq!(p.current_index(), Some(3));
        assert!(!p.sort_by_name(), "déjà triée : rien ne bouge");
    }

    #[test]
    fn tri_chemin_et_tri_remplace_le_melange() {
        let mut p = Playlist::from_items([
            PlaylistItem::new("D:\\B\\film.mkv", "Même titre", None),
            PlaylistItem::new("D:\\A\\film.mkv", "Même titre", None),
            PlaylistItem::new("D:\\A\\autre.mkv", "Zzz", None),
        ]);
        p.shuffle(42);
        assert!(p.is_shuffled());
        assert!(p.sort_by_path());
        let paths: Vec<String> = p
            .items()
            .iter()
            .map(|i| i.path.to_string_lossy().into_owned())
            .collect();
        assert_eq!(paths, ["D:\\A\\autre.mkv", "D:\\A\\film.mkv", "D:\\B\\film.mkv"]);
        assert!(!p.is_shuffled(), "le tri devient l'ordre de référence");
        assert!(!p.unshuffle(), "plus d'ordre d'avant mélange à restaurer");
    }

    #[test]
    fn indicateur_tri_ne_ment_jamais() {
        let mut p = playlist_of(&["b", "a", "c"]);
        assert_eq!(p.sort_mode(), None);
        assert!(p.sort_by_name());
        assert_eq!(p.sort_mode(), Some(SortMode::ByName));
        // Retrait seul : l'ordre restant est toujours trié.
        assert!(p.remove(0).is_some());
        assert_eq!(p.sort_mode(), Some(SortMode::ByName));
        // Ajout en fin : plus triée, indicateur éteint.
        assert!(p.add(item("d")));
        assert_eq!(p.sort_mode(), None);
        // Déjà triée par chemin : indicateur posé quand même.
        let mut q = playlist_of(&["a", "b"]);
        assert!(!q.sort_by_path());
        assert_eq!(q.sort_mode(), Some(SortMode::ByPath));
        // Déplacement manuel : indicateur éteint.
        assert!(q.move_item(0, 1));
        assert_eq!(q.sort_mode(), None);
    }

    #[test]
    fn etiquette_duree_totale_honnete() {
        let vide = Playlist::new();
        assert_eq!(vide.total_duration_label(false), "0");
        assert_eq!(vide.total_duration_label_full(false), "0 élément");
        let mut p = Playlist::from_items([
            PlaylistItem::new("/a.mkv", "A", Some(3661.0)),
            PlaylistItem::new("/b.mkv", "B", Some(59.0)),
        ]);
        assert_eq!(p.total_duration_label(false), "2 · 1:02:00");
        assert_eq!(p.total_duration_label_full(false), "2 éléments · 1:02:00");
        assert_eq!(p.total_duration_label(true), "2 · 1:02:00");
        assert_eq!(p.total_duration_label_full(true), "2 items · 1:02:00");
        assert!(p.add(PlaylistItem::new("/c.mkv", "C", None)));
        assert_eq!(
            p.total_duration_label(false),
            "3 · ≥ 1:02:00",
            "plancher dit, jamais un total inventé"
        );
        assert_eq!(
            p.total_duration_label_full(false),
            "3 · ≥ 1:02:00, 1 durée(s) inconnue(s)"
        );
        let inconnues = Playlist::from_items([PlaylistItem::new("/x.mkv", "X", None)]);
        assert_eq!(inconnues.total_duration_label(false), "1 · ?");
        assert_eq!(inconnues.total_duration_label_full(false), "1 élément · durée inconnue");
    }

    fn grouped_item(name: &str, group: Option<&str>) -> PlaylistItem {
        let mut it = item(name);
        it.group = group.map(str::to_string);
        it
    }

    #[test]
    fn playlist_sources_nommees_troncons_distincts() {
        // Deux listes de l'utilisateur, même groupe :
        // deux tronçons distincts, libellé source · groupe,
        // repli séparé, recherche par nom de source.
        let mut a = grouped_item("a1", Some("Sport"));
        a.source = Some("Mes chaînes".into());
        let mut b = grouped_item("b1", Some("Sport"));
        b.source = Some("Autre liste".into());
        let mut c = grouped_item("c1", None);
        c.source = Some("Mes chaînes".into());
        let items = vec![a, b, c];
        let rows = playlist_display_rows(
            &items,
            &[playlist_section_key(
                Some("Mes chaînes"), Some("Sport"))],
            None,
        );
        let headers: Vec<(Option<&str>, usize, bool)> = rows
            .iter()
            .filter_map(|row| match row {
                PlaylistDisplayRow::Header {
                    label, count, expanded, ..
                } => Some((label.as_deref(), *count, *expanded)),
                _ => None,
            })
            .collect();
        assert_eq!(headers, [
            (Some("Mes chaînes · Sport"), 1, false),
            (Some("Autre liste · Sport"), 1, true),
            (Some("Mes chaînes"), 1, true),
        ]);
        // Recherche par source, accents pliés.
        let hits = playlist_display_rows_filtered(
            &items, &[], None, "chaines");
        assert_eq!(
            hits.iter().filter(|r| matches!(
                r, PlaylistDisplayRow::Entry { .. })).count(),
            2);
        // Sans source, clé historique inchangée.
        assert_eq!(playlist_group_key(Some("Sport")), "group:Sport");
    }

    #[test]
    fn playlist_tout_deplier_replier_groupes() {
        let mut a = grouped_item("a1", Some("Sport"));
        a.source = Some("Mes chaînes".into());
        let mut b = grouped_item("b1", Some("Sport"));
        b.source = Some("Autre liste".into());
        let items = vec![
            a, b, grouped_item("c1", Some("Infos"))];
        // Replier tout : courant (Infos) gardé visible,
        // sources distinctes, autre liste préservée.
        let mut collapsed = vec!["group:Ancien".to_string()];
        assert_eq!(
            set_playlist_collapsed_all(
                &mut collapsed, &items, Some(2), false),
            2);
        assert_eq!(collapsed.len(), 3);
        assert!(!collapsed.contains(
            &playlist_group_key(Some("Infos"))));
        // Idempotent, aucun doublon.
        assert_eq!(
            set_playlist_collapsed_all(
                &mut collapsed, &items, Some(2), false),
            0);
        // Déplier tout : seules les clés présentes
        // partent, l'ancien repli d'autre liste reste.
        assert_eq!(
            set_playlist_collapsed_all(
                &mut collapsed, &items, Some(2), true),
            2);
        assert_eq!(collapsed, ["group:Ancien"]);
        // Sans groupe : aucun état fantôme.
        let plats = vec![item("x"), item("y")];
        assert_eq!(
            set_playlist_collapsed_all(
                &mut collapsed, &plats, Some(0), false),
            0);
        assert_eq!(collapsed, ["group:Ancien"]);
        // Courant déjà replié en persisté : tout
        // replier le déplie pour de vrai.
        let mut courant = vec![
            playlist_group_key(Some("Infos"))];
        assert_eq!(
            set_playlist_collapsed_all(
                &mut courant, &items, Some(2), false),
            3);
        assert!(!courant.contains(
            &playlist_group_key(Some("Infos"))));
        // Courant hors limites : rien n'est protégé.
        let mut tous = Vec::new();
        assert_eq!(
            set_playlist_collapsed_all(
                &mut tous, &items, Some(99), false),
            3);
    }

    #[test]
    fn playlist_sans_groupe_affichage_historique() {
        // Films locaux : aucun en-tête, indices affichés =
        // indices réels, repli persisté sans effet.
        let items = vec![item("a"), item("b")];
        let rows = playlist_display_rows(
            &items,
            &[playlist_group_key(None)],
            Some(1),
        );
        assert_eq!(
            rows,
            [
                PlaylistDisplayRow::Entry { index: 0 },
                PlaylistDisplayRow::Entry { index: 1 },
            ]
        );
        assert!(!playlist_is_grouped(&rows));
        assert!(playlist_display_rows(&[], &[], None).is_empty());
        // Groupe vide ou blanc = sans groupe, jamais un
        // en-tête fantôme.
        let blancs = vec![
            grouped_item("a", Some("  ")),
            grouped_item("b", Some("")),
        ];
        assert!(!playlist_is_grouped(&playlist_display_rows(
            &blancs,
            &[],
            None
        )));
    }

    #[test]
    fn playlist_groupes_troncons_et_compte() {
        let items = vec![
            grouped_item("a1", Some("Sport")),
            grouped_item("a2", Some(" Sport ")),
            grouped_item("x", None),
            grouped_item("b1", Some("Infos")),
            grouped_item("a3", Some("Sport")),
        ];
        let rows = playlist_display_rows(&items, &[], Some(3));
        assert!(playlist_is_grouped(&rows));
        // Tronçons consécutifs, ordre réel jamais réécrit :
        // Sport revenu après Infos rouvre un en-tête, même
        // clé, compte du tronçon seul.
        let headers: Vec<(&str, usize, usize, bool)> = rows
            .iter()
            .filter_map(|row| match row {
                PlaylistDisplayRow::Header {
                    key,
                    count,
                    first_index,
                    contains_current,
                    ..
                } => Some((
                    key.as_str(),
                    *count,
                    *first_index,
                    *contains_current,
                )),
                _ => None,
            })
            .collect();
        assert_eq!(
            headers,
            [
                ("group:Sport", 2, 0, false),
                ("group:", 1, 2, false),
                ("group:Infos", 1, 3, true),
                ("group:Sport", 1, 4, false),
            ]
        );
        // Remappage : en-tête = aucune entrée, entrée =
        // son indice réel décalé par les en-têtes.
        assert_eq!(playlist_entry_at_display(&rows, 0), None);
        assert_eq!(playlist_entry_at_display(&rows, 1), Some(0));
        assert_eq!(playlist_entry_at_display(&rows, 4), Some(2));
        assert_eq!(playlist_entry_at_display(&rows, 99), None);
        assert_eq!(playlist_display_row_of_entry(&rows, 4), Some(8));
        assert_eq!(playlist_display_row_of_entry(&rows, 99), None);
    }

    #[test]
    fn playlist_recherche_pliee_groupes_deplies() {
        let items = vec![
            grouped_item("Chaîne Cinéma", Some("Films")),
            grouped_item("Sport Direct", Some("Sport")),
            grouped_item("Cinéma Classique", Some("Films")),
            grouped_item("Météo", None),
        ];
        let collapsed = vec![playlist_group_key(Some("Films"))];
        // Requête vide/blanche : affichage exact, repli
        // compris, aucun filtrage deviné.
        assert_eq!(
            playlist_display_rows_filtered(
                &items, &collapsed, Some(1), "  "),
            playlist_display_rows(&items, &collapsed, Some(1))
        );
        // Accents et casse pliés, chaque mot requis,
        // groupe cherchable, groupes dépliés pendant la
        // recherche malgré l'état replié persisté,
        // compte = résultats du tronçon, indices réels.
        let rows = playlist_display_rows_filtered(
            &items, &collapsed, Some(1), "CINEMA films");
        assert_eq!(rows.len(), 4);
        assert!(matches!(
            &rows[0],
            PlaylistDisplayRow::Header {
                count: 1, expanded: true, first_index: 0, ..
            }
        ));
        assert_eq!(playlist_entry_at_display(&rows, 1), Some(0));
        assert!(matches!(
            &rows[2],
            PlaylistDisplayRow::Header {
                count: 1, expanded: true, first_index: 2, ..
            }
        ));
        assert_eq!(playlist_entry_at_display(&rows, 3), Some(2));
        // Mot absent d'un titre : aucun résultat, jamais
        // la ligne voisine.
        assert!(playlist_display_rows_filtered(
            &items, &collapsed, None, "cinema sport")
            .is_empty());
        // Sans groupe : entrées filtrées seules, indices
        // réels gardés.
        let plain = vec![item("Alpha"), item("Bêta"), item("Alphabet")];
        assert_eq!(
            playlist_display_rows_filtered(
                &plain, &[], None, "alpha"),
            [
                PlaylistDisplayRow::Entry { index: 0 },
                PlaylistDisplayRow::Entry { index: 2 },
            ]
        );
    }

    #[test]
    fn playlist_recherche_compteur_resultats() {
        // Sans requête réelle : aucun compteur, la liste
        // entière et le pied parlent d'eux-mêmes.
        assert_eq!(playlist_search_results_label(4, 4, "", false), None);
        assert_eq!(playlist_search_results_label(4, 4, "  ", false), None);
        assert_eq!(
            playlist_search_results_label_full(4, 4, " ", false),
            None);
        // Compact dans la pilule, complet pour Narrator,
        // singulier et pluriel FR/EN, zéro dit honnêtement.
        assert_eq!(
            playlist_search_results_label(12, 500, "cinema", false)
                .as_deref(),
            Some("12/500"));
        assert_eq!(
            playlist_search_results_label(0, 500, "zzz", false).as_deref(),
            Some("0/500"));
        assert_eq!(
            playlist_search_results_label_full(1, 500, "cinema", false)
                .as_deref(),
            Some("1 résultat sur 500"));
        assert_eq!(
            playlist_search_results_label_full(12, 500, "cinema", false)
                .as_deref(),
            Some("12 résultats sur 500"));
        assert_eq!(
            playlist_search_results_label_full(1, 500, "cinema", true)
                .as_deref(),
            Some("1 result out of 500"));
        assert_eq!(
            playlist_search_results_label_full(0, 500, "zzz", true)
                .as_deref(),
            Some("0 results out of 500"));
        // Compte périmé borné au total, jamais de
        // « 600/500 » affiché.
        assert_eq!(
            playlist_search_results_label(600, 500, "cinema", false)
                .as_deref(),
            Some("500/500"));
        // Très grande liste : milliers groupés, badge
        // lisible, Narrator dit le nombre complet.
        assert_eq!(
            playlist_search_results_label(12345, 100000, "cinema", false)
                .as_deref(),
            Some("12\u{202f}345/100\u{202f}000"));
        assert_eq!(
            playlist_search_results_label(12345, 100000, "cinema", true)
                .as_deref(),
            Some("12,345/100,000"));
        assert_eq!(
            playlist_search_results_label_full(
                12345, 100000, "cinema", false).as_deref(),
            Some("12\u{202f}345 résultats sur 100\u{202f}000"));
    }

    #[test]
    fn historique_recherche_compteur_resultats() {
        // Même compteur que la playlist, sidebar
        // Historique : silence sans requête réelle,
        // zéro honnête, borné au total.
        assert_eq!(history_search_results_label(3, 40, "  ", false), None);
        assert_eq!(
            history_search_results_label(3, 40, "zelda", false).as_deref(),
            Some("3/40"));
        assert_eq!(
            history_search_results_label(0, 40, "zzz", true).as_deref(),
            Some("0/40"));
        assert_eq!(
            history_search_results_label_full(1, 40, "zelda", false)
                .as_deref(),
            Some("1 résultat sur 40"));
        assert_eq!(
            history_search_results_label(99, 40, "zelda", false).as_deref(),
            Some("40/40"));
        // Garde source : compteur câblé dans la pilule
        // historique et état vide sur requête réelle.
        let ui = include_str!("../ui/app.slint");
        for needle in [
            "history-search-results",
            "history-search-count",
            "root.history-search-results != \"\"",
            // Fenêtre Historique séparée : même compteur,
            // même pilule, champ rétréci avant le badge.
            "history-window-search-count",
            "root.search-results != \"\"",
            "search-results-accessible",
        ] {
            assert!(ui.contains(needle), "manque {needle}");
        }
    }

    #[test]
    fn playlist_groupe_replie_et_courant_toujours_visible() {
        let items = vec![
            grouped_item("a1", Some("Sport")),
            grouped_item("a2", Some("Sport")),
            grouped_item("b1", Some("Infos")),
        ];
        let collapsed = vec![playlist_group_key(Some("Sport"))];
        // Replié : en-tête seul, entrées cachées mais
        // comptées, remappage des visibles intact.
        let rows = playlist_display_rows(&items, &collapsed, Some(2));
        assert_eq!(rows.len(), 3);
        assert!(matches!(
            &rows[0],
            PlaylistDisplayRow::Header {
                count: 2,
                expanded: false,
                ..
            }
        ));
        assert_eq!(playlist_display_row_of_entry(&rows, 0), None);
        assert_eq!(playlist_entry_at_display(&rows, 2), Some(2));
        // Courant dans le groupe replié : déplié à
        // l'écran malgré l'état persisté, courant visible.
        let rows = playlist_display_rows(&items, &collapsed, Some(1));
        assert!(matches!(
            &rows[0],
            PlaylistDisplayRow::Header {
                expanded: true,
                contains_current: true,
                ..
            }
        ));
        assert_eq!(playlist_display_row_of_entry(&rows, 1), Some(2));
        // Courant hors limites : aucun dépliage deviné.
        let rows = playlist_display_rows(&items, &collapsed, Some(99));
        assert!(matches!(
            &rows[0],
            PlaylistDisplayRow::Header {
                expanded: false,
                contains_current: false,
                ..
            }
        ));
        // Bascule : replier, déplier, refus du courant,
        // aucun doublon, plafond tenu.
        let mut state: Vec<String> = Vec::new();
        assert_eq!(
            toggle_playlist_collapsed(&mut state, "group:Sport", false),
            PlaylistGroupToggle::Collapsed
        );
        assert_eq!(
            toggle_playlist_collapsed(&mut state, "group:Sport", false),
            PlaylistGroupToggle::Expanded
        );
        assert!(state.is_empty());
        assert_eq!(
            toggle_playlist_collapsed(&mut state, "group:Sport", true),
            PlaylistGroupToggle::RefusedCurrent
        );
        assert!(state.is_empty());
        for n in 0..(PLAYLIST_COLLAPSED_GROUPS_MAX + 5) {
            toggle_playlist_collapsed(
                &mut state,
                &format!("group:G{n}"),
                false,
            );
        }
        assert_eq!(state.len(), PLAYLIST_COLLAPSED_GROUPS_MAX);
        assert_eq!(
            state.last().map(String::as_str),
            Some(
                format!(
                    "group:G{}",
                    PLAYLIST_COLLAPSED_GROUPS_MAX + 4
                )
                .as_str()
            )
        );
    }

    #[test]
    fn favoris_playlist_empreinte_filtre_et_persistance() {
        // Empreinte stable, adresse jamais persistée.
        let mut a = grouped_item("TF1", Some("Général"));
        a.path = "https://exemple.test/live?token=secret"
            .into();
        let mut b = grouped_item("France 2", Some("Général"));
        b.path = "https://exemple.test/autre".into();
        let items = vec![a.clone(), b.clone()];
        let mut favorites: Vec<String> = Vec::new();
        assert_eq!(
            toggle_playlist_favorite(&mut favorites, &a),
            Some(true));
        assert!(playlist_is_favorite(&favorites, &a));
        assert!(!playlist_is_favorite(&favorites, &b));
        assert!(!favorites[0].contains("secret"));
        assert!(!favorites[0].contains("exemple"));
        // Média en cours par chemin seul : même verdict
        // et même bascule que l'étoile playlist.
        assert!(path_is_favorite(&favorites, &a.path));
        let mut by_path = favorites.clone();
        assert_eq!(
            toggle_path_favorite(&mut by_path, &a.path),
            Some(false));
        assert!(by_path.is_empty());
        // Filtre favoris seuls : en-tête gardé, indice
        // réel, requête cumulée.
        let rows = playlist_display_rows_filtered_favorites(
            &items, &[], None, "", true, &favorites);
        assert_eq!(rows.len(), 2);
        assert!(matches!(
            rows[1],
            PlaylistDisplayRow::Entry { index: 0 }));
        assert!(playlist_display_rows_filtered_favorites(
            &items, &[], None, "france", true, &favorites)
            .is_empty());
        // Compteur présents : orphelin ignoré, doublon
        // d'entrée compté une fois, libellés FR/EN.
        let mut favs2 = favorites.clone();
        favs2.push("fav:00000000000000000000000000000001".into());
        assert_eq!(
            playlist_favorites_present_count(
                &[a.clone(), a.clone(), b.clone()], &favs2), 1);
        assert_eq!(
            playlist_favorites_present_count(&items, &[]), 0);
        assert_eq!(
            playlist_favorites_filter_label(1, false, false),
            "Montrer les favoris seulement, 1 favori dans cette playlist");
        assert_eq!(
            playlist_favorites_filter_label(0, true, true),
            "Favorites only: on, 0 favorites in this playlist. Activate to show the whole playlist");
        // Bascule retour et plafond sans éviction.
        assert_eq!(
            toggle_playlist_favorite(&mut favorites, &a),
            Some(false));
        favorites = (0..PLAYLIST_FAVORITES_MAX)
            .map(|n| format!("fav:{n:032x}")).collect();
        assert_eq!(
            toggle_playlist_favorite(&mut favorites, &a),
            None);
        assert_eq!(favorites.len(), PLAYLIST_FAVORITES_MAX);
        // Au plafond, retirer un favori existant reste
        // toujours possible (audit conseil).
        favorites[0] = playlist_favorite_key(&a.path);
        assert_eq!(
            toggle_path_favorite(&mut favorites, &a.path),
            Some(false));
        // Persistance : aller-retour, lignes illisibles
        // ignorées, doublon écarté.
        let mut prefs = Preferences::new();
        prefs.playlist_favorites = vec![
            playlist_favorite_key(&a.path)];
        let text = prefs.serialize();
        assert!(!text.contains("secret"));
        let mut reread = Preferences::new();
        reread.deserialize(&format!(
            "{text}interface.playlist_favorite.9=pas-une-empreinte\n\
             interface.playlist_favorite.10={}\n",
            playlist_favorite_key(&a.path)));
        assert_eq!(
            reread.playlist_favorites,
            prefs.playlist_favorites);
    }

    #[test]
    fn playlist_glisser_sur_entete_et_tri_actif() {
        // a1 a2 | b1 b2 affichés H a1 a2 H b1 b2.
        let items = vec![
            grouped_item("a1", Some("A")),
            grouped_item("a2", Some("A")),
            grouped_item("b1", Some("B")),
            grouped_item("b2", Some("B")),
        ];
        let rows = playlist_display_rows(&items, &[], None);
        // Entrée sur entrée : indices réels directs.
        assert_eq!(playlist_drag_real(&rows, 1, 5), Some((0, 3)));
        // Descendre sur l'en-tête B : fin du tronçon A.
        assert_eq!(playlist_drag_real(&rows, 1, 3), Some((0, 1)));
        // Remonter sur l'en-tête A : première place.
        assert_eq!(playlist_drag_real(&rows, 5, 0), Some((3, 0)));
        // En-tête saisi ou cible hors limites : rien.
        assert_eq!(playlist_drag_real(&rows, 0, 5), None);
        assert_eq!(playlist_drag_real(&rows, 1, 99), None);
        // Groupe B replié : déposer sur son en-tête vise
        // toujours avant sa première entrée cachée.
        let rows = playlist_display_rows(
            &items,
            &[playlist_group_key(Some("B"))],
            None,
        );
        assert_eq!(playlist_drag_real(&rows, 1, 3), Some((0, 1)));
        // Tri actif : les tronçons suivent l'ordre trié,
        // le courant trié reste visible dans son groupe.
        let mut p = Playlist::from_items([
            grouped_item("z", Some("B")),
            grouped_item("a", Some("A")),
            grouped_item("m", Some("B")),
        ]);
        assert!(p.set_current(0));
        assert!(p.sort_by_name());
        let rows = playlist_display_rows(
            p.items(),
            &[playlist_group_key(Some("B"))],
            p.current_index(),
        );
        let current = p.current_index().unwrap();
        assert!(playlist_display_row_of_entry(&rows, current).is_some());
    }

    #[test]
    fn groupes_playlist_replies_persistes() {
        let mut p = Preferences::default();
        p.playlist_collapsed_groups = vec![
            "group:Sport, direct".to_string(),
            "group:".to_string(),
            "group:Été \\ hiver".to_string(),
        ];
        let text = p.serialize();
        assert!(text.contains(
            "interface.playlist_collapsed_group.1=group:Sport, direct\n"
        ));
        let mut q = Preferences::default();
        q.deserialize(&text);
        assert_eq!(q.playlist_collapsed_groups, p.playlist_collapsed_groups);
        // Relecture défensive : doublon, clé sans préfixe,
        // saut de ligne et dépassement ignorés.
        let mut r = Preferences::default();
        r.deserialize(
            "interface.playlist_collapsed_group.1=group:Sport\n\
             interface.playlist_collapsed_group.2=group:Sport\n\
             interface.playlist_collapsed_group.3=Sport\n\
             interface.playlist_collapsed_group.4=group:a\\nb\n",
        );
        assert_eq!(r.playlist_collapsed_groups, ["group:Sport"]);
        // Réinitialisation : replis effacés comme le reste.
        q.reset_all();
        assert!(q.playlist_collapsed_groups.is_empty());
    }

    #[test]
    fn playlist_apprend_les_durees_connues() {
        let mut p = Playlist::from_items([
            PlaylistItem::new("D:\\films\\Clayface.mkv", "Clayface", None),
            PlaylistItem::new("/b.mkv", "B", Some(59.0)),
            PlaylistItem::new("/c.mkv", "C", None),
        ]);
        // Casse et séparateurs Windows ignorés, durée
        // annoncée jamais écrasée, invalides ignorées.
        let learned = p.learn_durations([
            ("d:/films/clayface.mkv", 6510.0),
            ("/b.mkv", 999.0),
            ("/c.mkv", f64::NAN),
            ("/absent.mkv", 10.0),
        ]);
        assert_eq!(learned, 1);
        assert_eq!(p.items()[0].duration_secs, Some(6510.0));
        assert_eq!(p.items()[1].duration_secs, Some(59.0));
        assert_eq!(p.items()[2].duration_secs, None);
        assert_eq!(p.total_duration_label(false), "3 · ≥ 1:49:29");
        // Idempotent : réapprendre ne change rien.
        assert_eq!(p.learn_durations([("D:\\films\\Clayface.mkv", 1.0)]), 0);
        assert_eq!(p.items()[0].duration_secs, Some(6510.0));
    }

    #[test]
    fn boucle_exclusive_menus_et_mpv() {
        assert_eq!(LoopMode::from_mpv(false, false), LoopMode::Off);
        assert_eq!(LoopMode::from_mpv(true, false), LoopMode::File);
        assert_eq!(LoopMode::from_mpv(false, true), LoopMode::Playlist);
        assert_eq!(LoopMode::from_mpv(true, true), LoopMode::File);
        // Cliquer le mode actif l'éteint, l'autre le remplace.
        assert_eq!(LoopMode::File.toggled(LoopMode::File), LoopMode::Off);
        assert_eq!(LoopMode::File.toggled(LoopMode::Playlist), LoopMode::Playlist);
        assert_eq!(LoopMode::Off.toggled(LoopMode::Playlist), LoopMode::Playlist);
        // Cycle du pied de playlist : éteinte → fichier → liste.
        assert_eq!(LoopMode::Off.cycle(), LoopMode::File);
        assert_eq!(LoopMode::File.cycle(), LoopMode::Playlist);
        assert_eq!(LoopMode::Playlist.cycle(), LoopMode::Off);
    }

    #[test]
    fn ajout_sans_doublon() {
        let mut p = Playlist::new();
        assert!(p.add(item("a")));
        assert!(!p.add(item("a")), "même chemin refusé");
        assert!(p.add(item("b")));
        assert_eq!(p.len(), 2);
        assert_eq!(p.add_many([item("b"), item("c"), item("c")]), 1);
        assert_eq!(titles(&p), ["a", "b", "c"]);
    }

    #[test]
    fn from_items_ecarte_les_doublons() {
        let p = Playlist::from_items([item("a"), item("a"), item("b")]);
        assert_eq!(titles(&p), ["a", "b"]);
        assert_eq!(p.current_index(), None);
    }

    #[test]
    fn retrait_ajuste_le_courant() {
        let mut p = playlist_of(&["a", "b", "c", "d"]);
        assert!(p.set_current(2)); // c
        assert_eq!(p.remove(0).unwrap().title, "a");
        assert_eq!(p.current_item().unwrap().title, "c", "le courant suit son élément");
        assert_eq!(p.current_index(), Some(1));
        // Retrait du courant : le suivant prend sa place.
        assert_eq!(p.remove(1).unwrap().title, "c");
        assert_eq!(p.current_item().unwrap().title, "d");
        // Retrait du courant en dernière position : on recule.
        assert_eq!(p.remove(1).unwrap().title, "d");
        assert_eq!(p.current_item().unwrap().title, "b");
        // Liste vide : plus de courant.
        assert!(p.remove(0).is_some());
        assert_eq!(p.current_index(), None);
        assert!(p.remove(0).is_none());
        assert!(p.remove(99).is_none());
    }

    #[test]
    fn retrait_par_predicat_et_accueil() {
        // Suppression du fichier en cours : doublons retirés,
        // courant recalé, puis accueil sans courant.
        let mut p = Playlist::from_items([
            PlaylistItem::new(r"D:\ep1.mkv", "ep1", None),
            PlaylistItem::new(r"D:\Film.mkv", "Film", None),
            PlaylistItem::new(r"d:/film.MKV", "Film bis", None),
            PlaylistItem::new(r"D:\ep3.mkv", "ep3", None),
        ]);
        p.set_current(1);
        let key = crate::launch::dedup_key(r"D:\FILM.mkv");
        let removed = p.remove_matching(|i| {
            crate::launch::dedup_key(&i.path.to_string_lossy()) == key
        });
        assert_eq!(removed, 2);
        assert_eq!(titles(&p), ["ep1", "ep3"]);
        assert_eq!(p.current_item().unwrap().title, "ep3");
        // Aucun retrait : rien ne bouge.
        assert_eq!(p.remove_matching(|_| false), 0);
        assert_eq!(p.current_item().unwrap().title, "ep3");
        p.clear_current();
        assert_eq!(p.current_index(), None);
        assert_eq!(p.len(), 2, "la liste reste à l'accueil");
    }

    #[test]
    fn deplacement_suit_le_courant() {
        let mut p = playlist_of(&["a", "b", "c", "d"]);
        p.set_current(0); // a
        assert!(p.move_item(0, 2));
        assert_eq!(titles(&p), ["b", "c", "a", "d"]);
        assert_eq!(p.current_index(), Some(2));
        assert!(p.move_item(3, 0));
        assert_eq!(titles(&p), ["d", "b", "c", "a"]);
        assert_eq!(p.current_item().unwrap().title, "a");
        assert!(p.move_item(1, 1), "déplacement sur place accepté");
        assert!(!p.move_item(0, 4));
        assert!(!p.move_item(9, 0));
        assert_eq!(titles(&p), ["d", "b", "c", "a"], "échecs sans effet");
        // Courant traversé par le déplacement : il reste le
        // même élément, indice décalé d'un rang.
        p.set_current(1); // b
        assert!(p.move_item(3, 0));
        assert_eq!(titles(&p), ["a", "d", "b", "c"]);
        assert_eq!(p.current_index(), Some(2));
        assert!(p.move_item(0, 3));
        assert_eq!(titles(&p), ["d", "b", "c", "a"]);
        assert_eq!(p.current_index(), Some(1));
    }

    #[test]
    fn jouer_ensuite_pose_apres_le_courant() {
        // Depuis après le courant : juste derrière lui,
        // courant inchangé.
        let mut p = playlist_of(&["a", "b", "c", "d"]);
        p.set_current(0);
        assert!(p.can_play_next(3));
        assert!(p.play_next(3));
        assert_eq!(titles(&p), ["a", "d", "b", "c"]);
        assert_eq!(p.current_item().unwrap().title, "a");
        // Déjà le suivant / déjà en cours : sans effet.
        assert!(!p.can_play_next(1));
        assert!(!p.play_next(1));
        assert!(!p.play_next(0));
        assert_eq!(titles(&p), ["a", "d", "b", "c"]);
        // Depuis avant le courant : il recule d'un rang,
        // l'élément visé finit juste après lui.
        let mut p = playlist_of(&["a", "b", "c", "d"]);
        p.set_current(2); // c
        assert!(p.play_next(0));
        assert_eq!(titles(&p), ["b", "c", "a", "d"]);
        assert_eq!(p.current_index(), Some(1));
        assert_eq!(p.current_item().unwrap().title, "c");
        // Absent grisé jamais mis en file, sans courant
        // rien à suivre, hors limites refusé.
        p.set_missing(3, true);
        assert!(!p.can_play_next(3));
        assert!(!p.play_next(3));
        assert!(!p.play_next(9));
        p.clear_current();
        assert!(!p.can_play_next(0));
        assert!(!p.play_next(0));
        assert_eq!(titles(&p), ["b", "c", "a", "d"]);
    }

    #[test]
    fn jouer_ensuite_selection_multiple_en_bloc() {
        // Sélection éparse des deux côtés du courant :
        // bloc juste après lui, ordre relatif gardé,
        // courant et sélection suivent leurs films.
        let mut p = playlist_of(&["a", "b", "c", "d", "e", "f"]);
        p.set_current(2); // c
        p.select_click(0, false, false);
        p.select_click(4, true, false);
        p.select_click(5, true, false);
        assert_eq!(p.play_next_selected_state(), Some((3, true)));
        assert_eq!(p.play_next_selected(), Some(3));
        assert_eq!(titles(&p), ["b", "c", "a", "e", "f", "d"]);
        assert_eq!(p.current_item().unwrap().title, "c");
        assert_eq!(p.selected_indices(), [2, 3, 4]);
        // Déjà en place : sans effet, dit par l'état.
        assert_eq!(p.play_next_selected_state(), Some((3, false)));
        assert_eq!(p.play_next_selected(), None);
        assert_eq!(titles(&p), ["b", "c", "a", "e", "f", "d"]);
        // Courant et absente sélectionnés : exclus du
        // bloc, l'absente ne bouge pas et n'est pas
        // promise ensuite.
        let mut p = playlist_of(&["a", "b", "c", "d", "e"]);
        p.set_current(0);
        p.set_missing(3, true);
        p.select_click(0, false, false);
        p.select_click(3, true, false);
        p.select_click(4, true, false);
        assert_eq!(p.play_next_selected_state(), Some((1, true)));
        assert_eq!(p.play_next_selected(), Some(1));
        assert_eq!(titles(&p), ["a", "e", "b", "c", "d"]);
        // Aucun candidat / rien en cours : refus net.
        let mut p = playlist_of(&["a", "b"]);
        p.set_current(0);
        p.select_click(0, false, false);
        assert_eq!(p.play_next_selected_state(), Some((0, false)));
        assert_eq!(p.play_next_selected(), None);
        p.clear_current();
        assert_eq!(p.play_next_selected_state(), None);
        assert_eq!(p.play_next_selected(), None);
        assert_eq!(titles(&p), ["a", "b"]);
    }

    #[test]
    fn deplacement_doublons_courant_par_position() {
        // Même fichier en deux casses : le courant est la
        // seconde occurrence, un déplacement ne doit pas le
        // rattacher à la première (recherche par chemin).
        let mut p = Playlist::from_items([
            PlaylistItem::new(r"D:\Films\A.mkv", "A1", None),
            PlaylistItem::new(r"D:\Films\B.mkv", "B", None),
            PlaylistItem::new(r"d:\films\a.MKV", "A2", None),
        ]);
        p.set_current(2); // A2
        assert!(p.move_item(0, 2));
        assert_eq!(titles(&p), ["B", "A2", "A1"]);
        assert_eq!(p.current_index(), Some(1));
        assert_eq!(p.current_item().unwrap().title, "A2");
        assert!(p.move_item(1, 0));
        assert_eq!(titles(&p), ["A2", "B", "A1"]);
        assert_eq!(p.current_item().unwrap().title, "A2");
    }

    #[test]
    fn durees_totales() {
        let mut p = playlist_of(&["a", "b"]);
        assert!(p.all_durations_known());
        assert_eq!(p.known_total_duration_secs(), 7200.0);
        p.add(PlaylistItem::new("/x/inconnu.mkv", "inconnu", None));
        assert!(!p.all_durations_known());
        assert_eq!(p.known_total_duration_secs(), 7200.0);
    }

    // -- Playlist : navigation et boucle --------------------------------------

    #[test]
    fn suivant_precedent_sans_boucle() {
        let mut p = playlist_of(&["a", "b", "c"]);
        assert_eq!(p.next(), Some(0), "sans courant, suivant prend le premier");
        assert_eq!(p.next(), Some(1));
        assert_eq!(p.previous(), Some(0));
        assert_eq!(p.previous(), None, "début de liste sans boucle");
        assert_eq!(p.current_index(), Some(0), "le courant ne bouge pas");
        p.set_current(2);
        assert_eq!(p.next(), None, "fin de liste sans boucle");
        assert_eq!(p.current_index(), Some(2));
    }

    #[test]
    fn precedent_sans_courant_prend_le_dernier() {
        let mut p = playlist_of(&["a", "b", "c"]);
        assert_eq!(p.previous(), Some(2));
    }

    #[test]
    fn boucle_liste_reboucle_des_deux_cotes() {
        let mut p = playlist_of(&["a", "b"]);
        p.set_loop_mode(LoopMode::Playlist);
        p.set_current(1);
        assert_eq!(p.next(), Some(0));
        assert_eq!(p.previous(), Some(1));
        assert_eq!(p.advance_on_end(), Some(0));
    }

    #[test]
    fn boucle_fichier_rejoue_mais_suivant_manuel_avance() {
        let mut p = playlist_of(&["a", "b"]);
        p.set_loop_mode(LoopMode::File);
        p.set_current(0);
        assert_eq!(p.advance_on_end(), Some(0), "fin naturelle : rejoue");
        assert_eq!(p.next(), Some(1), "suivant manuel : avance");
        assert_eq!(p.next(), None, "pas de rebouclage en boucle fichier");
    }

    #[test]
    fn fin_sans_boucle_sarrete_en_fin_de_liste() {
        let mut p = playlist_of(&["a", "b"]);
        p.set_current(0);
        assert_eq!(p.advance_on_end(), Some(1));
        assert_eq!(p.advance_on_end(), None);
        assert_eq!(p.current_index(), Some(1), "reste sur le dernier");
    }

    #[test]
    fn playlist_vide_ou_sans_courant_ne_panique_pas() {
        let mut p = Playlist::new();
        assert_eq!(p.next(), None);
        assert_eq!(p.previous(), None);
        assert_eq!(p.advance_on_end(), None);
        p.add(item("a"));
        assert_eq!(p.advance_on_end(), None, "rien en cours de lecture");
        p.set_loop_mode(LoopMode::Playlist);
        assert_eq!(p.next(), Some(0));
        assert_eq!(p.next(), Some(0), "un seul élément, boucle liste");
    }

    #[test]
    fn cycle_boucle_et_proprietes_mpv() {
        assert_eq!(LoopMode::Off.cycle(), LoopMode::File);
        assert_eq!(LoopMode::File.cycle(), LoopMode::Playlist);
        assert_eq!(LoopMode::Playlist.cycle(), LoopMode::Off);
        assert_eq!(
            LoopMode::File.mpv_properties(),
            [("loop-file", "inf"), ("loop-playlist", "no")]
        );
        let mut p = Playlist::new();
        assert_eq!(p.cycle_loop_mode(), LoopMode::File);
        p.clear();
        assert_eq!(p.loop_mode(), LoopMode::File, "clear conserve la boucle");
    }

    #[test]
    fn vider_sauf_en_cours_garde_courant_et_melange_propre() {
        let mut p = playlist_of(&["a", "b", "c", "d"]);
        assert!(!p.retain_only_current(), "sans courant : refus");
        p.set_current(2);
        p.shuffle(7);
        assert!(p.retain_only_current());
        assert_eq!(titles(&p), ["c"]);
        assert_eq!(p.current_index(), Some(0));
        assert!(!p.retain_only_current(), "déjà seul : refus");
        // Dé-mélanger ne ressuscite pas les retirés.
        p.unshuffle();
        assert_eq!(titles(&p), ["c"]);
    }

    // -- Playlist : mélange ----------------------------------------------------

    #[test]
    fn resync_preserve_melange_et_boucle() {
        let mut p = playlist_of(&["a", "b", "c", "d"]);
        p.set_current(1);
        p.set_loop_mode(LoopMode::Playlist);
        p.shuffle(7);
        let items = p.items().to_vec();
        p.resync_to(items, Some(2));
        assert!(p.is_shuffled(), "mélange préservé après resync");
        assert_eq!(p.loop_mode(), LoopMode::Playlist);
        assert_eq!(p.current_index(), Some(2));
        p.unshuffle();
        assert_eq!(titles(&p), ["a", "b", "c", "d"]);
    }

    #[test]
    fn melange_deterministe_meme_graine_meme_ordre() {
        let names = ["a", "b", "c", "d", "e", "f", "g", "h"];
        let mut p1 = playlist_of(&names);
        let mut p2 = playlist_of(&names);
        p1.shuffle(42);
        p2.shuffle(42);
        assert_eq!(titles(&p1), titles(&p2));
        let mut sorted = titles(&p1);
        sorted.sort_unstable();
        assert_eq!(sorted, names, "mélange = permutation, rien perdu");
        assert_ne!(titles(&p1), names, "la graine 42 mélange vraiment");
    }

    #[test]
    fn melange_garde_le_courant_a_sa_place() {
        let mut p = playlist_of(&["a", "b", "c", "d", "e", "f"]);
        p.set_current(2);
        p.shuffle(7);
        assert_eq!(p.current_index(), Some(2));
        assert_eq!(p.current_item().unwrap().title, "c");
    }

    #[test]
    fn demelange_restaure_lordre_exact() {
        let names = ["a", "b", "c", "d", "e", "f", "g"];
        let mut p = playlist_of(&names);
        p.set_current(3);
        assert!(!p.unshuffle(), "pas mélangée : rien à restaurer");
        p.shuffle(123);
        assert!(p.is_shuffled());
        assert!(p.unshuffle());
        assert!(!p.is_shuffled());
        assert_eq!(titles(&p), names);
        assert_eq!(p.current_item().unwrap().title, "d");
        assert_eq!(p.current_index(), Some(3));
    }

    #[test]
    fn remelanger_ne_perd_pas_lordre_dorigine() {
        let names = ["a", "b", "c", "d", "e", "f"];
        let mut p = playlist_of(&names);
        p.shuffle(1);
        p.shuffle(2);
        p.shuffle(3);
        assert!(p.unshuffle());
        assert_eq!(titles(&p), names);
    }

    #[test]
    fn ajout_et_retrait_pendant_melange() {
        let mut p = playlist_of(&["a", "b", "c", "d"]);
        p.shuffle(9);
        assert!(p.add(item("e")));
        let pos_b = p.items().iter().position(|i| i.title == "b").unwrap();
        assert!(p.remove(pos_b).is_some());
        assert!(p.unshuffle());
        assert_eq!(titles(&p), ["a", "c", "d", "e"], "ajout conservé en fin, retrait retiré");
    }

    #[test]
    fn toggle_melange() {
        let mut p = playlist_of(&["a", "b", "c", "d", "e"]);
        assert!(p.toggle_shuffle(5));
        assert!(p.is_shuffled());
        assert!(!p.toggle_shuffle(5));
        assert_eq!(titles(&p), ["a", "b", "c", "d", "e"]);
    }

    // -- Chapitres -------------------------------------------------------------

    fn chapters() -> Chapters {
        Chapters::new([
            Chapter::new("Ouverture", 0.0),
            Chapter::new("Milieu", 600.0),
            Chapter::new("Final", 1200.0),
        ])
    }

    #[test]
    fn chapitres_tries_dedoublonnes_nettoyes() {
        let c = Chapters::new([
            Chapter::new("B", 100.0),
            Chapter::new("", 0.0),
            Chapter::new("Doublon", 100.0),
            Chapter::new("Invalide", f64::NAN),
            Chapter::new("Négatif", -50.0),
        ]);
        // -50 ramené à 0, en doublon avec le chapitre à 0 (le premier fourni gagne).
        assert_eq!(c.len(), 2);
        assert_eq!(c.get(0).unwrap().title, "Chapitre 1");
        assert_eq!(c.get(0).unwrap().start_secs, 0.0);
        assert_eq!(c.get(1).unwrap().title, "B");
    }

    #[test]
    fn chapitre_courant_a_une_position() {
        let c = chapters();
        assert_eq!(c.current_index_at(0.0), Some(0));
        assert_eq!(c.current_index_at(599.9), Some(0));
        assert_eq!(c.current_index_at(600.0), Some(1), "pile au début : nouveau chapitre");
        assert_eq!(c.current_at(5000.0).unwrap().title, "Final");
        assert_eq!(c.current_index_at(f64::NAN), None);
        let tard = Chapters::new([Chapter::new("Tard", 30.0)]);
        assert_eq!(tard.current_index_at(10.0), None, "avant le premier chapitre");
    }

    #[test]
    fn chapitre_suivant_et_precedent() {
        let c = chapters();
        assert_eq!(c.next_index_at(0.0), Some(1), "depuis un début, le suivant");
        assert_eq!(c.next_index_at(599.0), Some(1));
        assert_eq!(c.next_index_at(1200.0), None);
        assert_eq!(c.next_index_at(9999.0), None);
        // Précédent : loin dans le chapitre -> son début ; au début -> celui d'avant.
        assert_eq!(c.previous_index_at(900.0), Some(1), "revenir au début du chapitre");
        assert_eq!(c.previous_index_at(601.0), Some(0), "à peine commencé : chapitre d'avant");
        assert_eq!(c.previous_index_at(600.0), Some(0));
        assert_eq!(c.previous_index_at(0.0), None);
        assert_eq!(c.previous_index_at(1.0), None, "premier chapitre à peine commencé");
    }

    #[test]
    fn chapitre_ajout_insertion_triee() {
        let mut c = chapters();
        assert!(c.add(Chapter::new("Interlude", 300.0)));
        assert_eq!(c.get(1).unwrap().title, "Interlude");
        assert!(!c.add(Chapter::new("Doublon", 600.0)));
        assert!(!c.add(Chapter::new("Invalide", f64::INFINITY)));
        assert_eq!(c.len(), 4);
    }

    #[test]
    fn duree_des_chapitres() {
        let c = chapters();
        assert_eq!(c.duration_of(0, Some(1800.0)), Some(600.0));
        assert_eq!(c.duration_of(2, Some(1800.0)), Some(600.0));
        assert_eq!(c.duration_of(2, None), None, "dernier sans durée totale");
        assert_eq!(c.duration_of(9, Some(1800.0)), None);
    }

    // -- Réglages rapides -------------------------------------------------------

    #[test]
    fn onglets_reglages_rapides() {
        let labels: Vec<&str> = QuickTab::ALL.iter().map(|t| t.label()).collect();
        assert_eq!(labels, ["Mise en page", "Vidéo", "Audio", "Sous-titres"]);
        assert_eq!(QuickTab::Layout.field_ids(), ["aspect_ratio", "rotation"]);
        assert!(QuickTab::Video.field_ids().contains(&"brightness"));
        assert_eq!(QuickTab::Audio.field_ids(), ["audio_delay", "equalizer"]);
        assert_eq!(QuickTab::Subtitles.field_ids(), ["sub_delay", "sub_scale", "sub_pos", "secondary_sub_pos"]);
    }

    #[test]
    fn reglages_rapides_defauts_neutres_et_proprietes_mpv() {
        let q = QuickSettings::default();
        assert!(q.is_default());
        assert!(q.adjustments_are_default());
        assert_eq!(
            q.to_mpv_properties(),
            vec![
                ("video-aspect-override", "-1".to_string()),
                ("video-rotate", "0".to_string()),
                ("speed", "1".to_string()),
                ("brightness", "0".to_string()),
                ("contrast", "0".to_string()),
                ("saturation", "0".to_string()),
                ("gamma", "0".to_string()),
                ("hue", "0".to_string()),
                ("audio-delay", "0".to_string()),
                ("sub-delay", "0".to_string()),
                ("sub-scale", "1".to_string()),
                ("sub-pos", "100".to_string()),
                ("secondary-sub-pos", "0".to_string()),
            ]
        );
    }

    #[test]
    fn reglages_rapides_bornes() {
        let mut q = QuickSettings::new();
        assert_eq!(q.set_speed(99.0), SPEED_MAX);
        assert_eq!(q.set_speed(0.01), SPEED_MIN);
        assert_eq!(q.set_speed(f64::NAN), 1.0);
        assert_eq!(q.set_brightness(250), 100);
        assert_eq!(q.set_contrast(-250), -100);
        assert_eq!(q.set_saturation(30), 30);
        assert_eq!(q.set_gamma(101), 100);
        assert_eq!(q.set_hue(-101), -100);
        assert_eq!(q.set_audio_delay_secs(-99.0), DELAY_MIN_SECS);
        assert_eq!(q.set_sub_delay_secs(99.0), DELAY_MAX_SECS);
        assert_eq!(q.set_sub_delay_secs(f64::INFINITY), 0.0);
        assert_eq!(q.set_sub_scale(10.0), SUB_SCALE_MAX);
        assert_eq!(q.set_sub_scale(0.0), SUB_SCALE_MIN);
        assert_eq!(q.set_sub_pos(85.0), 85.0);
        assert_eq!(q.set_sub_pos(-5.0), SUB_POS_MIN);
        assert_eq!(q.set_sub_pos(999.0), SUB_POS_MAX);
        assert_eq!(q.set_sub_pos(f64::NAN), SUB_POS_DEFAULT);
        assert!(!q.is_default());
    }

    #[test]
    fn position_sous_titres_pas_borne_sans_rebouclage() {
        // Monter = vers 0 (haut), descendre = vers 100
        // (bas), extrêmes tenus, valeur aberrante = bas.
        assert_eq!(sub_pos_step(100.0, -1), 95.0);
        assert_eq!(sub_pos_step(95.0, 1), 100.0);
        assert_eq!(sub_pos_step(100.0, 1), 100.0);
        assert_eq!(sub_pos_step(0.0, -1), 0.0);
        assert_eq!(sub_pos_step(3.0, -1), 0.0);
        assert_eq!(sub_pos_step(f64::NAN, -1), 95.0);
        assert_eq!(sub_pos_step_fine(100.0, -1), 99.0);
        assert_eq!(sub_pos_step_fine(0.0, -1), 0.0);
        assert_eq!(sub_pos_step_fine(99.0, 1), 100.0);
        assert_eq!(sanitize_sub_pos(f64::INFINITY), SUB_POS_DEFAULT);
        // Secondaire : défaut haut, même pas borné.
        assert_eq!(secondary_sub_pos_step(0.0, 1), 5.0);
        assert_eq!(secondary_sub_pos_step(0.0, -1), 0.0);
        assert_eq!(secondary_sub_pos_step(100.0, 1), 100.0);
        assert_eq!(sanitize_secondary_sub_pos(f64::NAN), SECONDARY_SUB_POS_DEFAULT);
        // Remontée OSC visible façon IINA : défaut bas
        // remonté au-dessus de la barre (haut à 84 % de la
        // fenêtre, marge 2 %), retour exact au masquage,
        // position déjà haute intacte, plafond 22 % en
        // petite fenêtre, valeurs aberrantes sans effet.
        assert_eq!(effective_sub_pos(100.0, true, 0.84), 82.0);
        assert_eq!(effective_sub_pos(100.0, false, 0.84), 100.0);
        assert_eq!(effective_sub_pos(50.0, true, 0.84), 50.0);
        assert_eq!(effective_sub_pos(100.0, true, 0.40), 78.0);
        assert_eq!(effective_sub_pos(100.0, true, f64::NAN), 100.0);
        assert_eq!(effective_sub_pos(f64::NAN, true, 0.84), 82.0);
        // Le champ Réglages existe, défaut bas, pas 5.
        let prefs = Preferences::new();
        let field = prefs.field("subtitles.position").unwrap();
        assert_eq!(field.as_number(), Some(SUB_POS_DEFAULT));
        let field = prefs.field("subtitles.secondary_position").unwrap();
        assert_eq!(field.as_number(), Some(SECONDARY_SUB_POS_DEFAULT));
        // Câblage interface : rangées du panneau rapide,
        // écriture de la même préférence au clic, départ
        // depuis la préférence et resync après Réglages.
        let main = include_str!("main.rs").replace("\r\n", "\n");
        for needle in [
            "panel_stepper(\"Position\".into()",
            "Position : réinitialiser (bas)",
            "apply_quick_slider",
            "field_mut(field)",
            "quick.borrow_mut().set_sub_pos(pref_num(",
            "if field_id == \"subtitles.position\"",
            "if lang_en { \"Secondary\" } else { \"Secondaire\" }",
            "Secondaire : réinitialiser (haut)",
            "\"subtitles.secondary_position\"",
        ] {
            assert!(main.contains(needle), "câblage position absent : {needle}");
        }
    }

    #[test]
    fn curseur_panneau_rapide_fraction_et_valeur_bornees() {
        // Domaines réels des curseurs : ajustement vidéo
        // bipolaire, bande d'égaliseur, position 0..100.
        assert_eq!(slider_fraction(-100.0, -100.0, 100.0), 0.0);
        assert_eq!(slider_fraction(0.0, -100.0, 100.0), 0.5);
        assert_eq!(slider_fraction(100.0, -100.0, 100.0), 1.0);
        assert_eq!(slider_fraction(999.0, -12.0, 12.0), 1.0);
        assert_eq!(slider_fraction(f64::NAN, 0.0, 100.0), 0.0);
        assert_eq!(slider_fraction(50.0, 100.0, 100.0), 0.0);
        // Glisser : extrêmes tenus sans rebouclage, pas
        // entier, fraction aberrante = minimum.
        assert_eq!(slider_value_from_fraction(0.0, -12.0, 12.0), -12.0);
        assert_eq!(slider_value_from_fraction(0.5, -12.0, 12.0), 0.0);
        assert_eq!(slider_value_from_fraction(1.0, -12.0, 12.0), 12.0);
        assert_eq!(slider_value_from_fraction(2.0, 0.0, 100.0), 100.0);
        assert_eq!(slider_value_from_fraction(-1.0, 0.0, 100.0), 0.0);
        assert_eq!(slider_value_from_fraction(f64::NAN, -100.0, 100.0), -100.0);
        assert_eq!(slider_value_from_fraction(0.504, -100.0, 100.0), 1.0);
        // Aller-retour fraction -> valeur -> fraction sur
        // les trois domaines, à un pas près.
        for (min, max) in [(-100.0, 100.0), (-12.0, 12.0), (0.0, 100.0)] {
            for i in 0..=20 {
                let f = i as f64 / 20.0;
                let v = slider_value_from_fraction(f, min, max);
                assert!((slider_fraction(v, min, max) - f).abs() <= 1.0 / (max - min) + 1e-9);
            }
        }
        // Délais fractionnaires : dixième exact, bornes
        // tenues, centre = zéro sans signe négatif.
        assert_eq!(
            slider_value_from_fraction_step(
                0.5,
                DELAY_MIN_SECS,
                DELAY_MAX_SECS,
                DELAY_DRAG_STEP_SECS
            ),
            0.0
        );
        assert!(
            (slider_quantize(0.26, DELAY_MIN_SECS, DELAY_MAX_SECS, DELAY_DRAG_STEP_SECS)
                - 0.3)
                .abs()
                < 1e-9
        );
        assert_eq!(
            slider_quantize(-99.0, DELAY_MIN_SECS, DELAY_MAX_SECS, DELAY_DRAG_STEP_SECS),
            DELAY_MIN_SECS
        );
        assert_eq!(
            slider_quantize(f64::NAN, DELAY_MIN_SECS, DELAY_MAX_SECS, DELAY_DRAG_STEP_SECS),
            DELAY_MIN_SECS
        );
        assert_eq!(
            slider_quantize(1.0, DELAY_MIN_SECS, DELAY_MAX_SECS, 0.0),
            DELAY_MIN_SECS
        );
        assert_eq!(format_delay_secs(0.0), "0,0 s");
        assert_eq!(format_delay_secs(0.26), "+0,3 s");
        assert_eq!(format_delay_secs(-1.04), "−1,0 s");
        assert_eq!(format_delay_secs(99.0), "+10,0 s");
        assert_eq!(format_delay_secs(f64::NAN), "−10,0 s");
        // Taille sous-titres en pour cent : pas entier du
        // glisser, plage Réglages 50..200.
        assert_eq!(
            slider_value_from_fraction_step(
                0.5,
                SUB_SCALE_MIN_PERCENT,
                SUB_SCALE_MAX_PERCENT,
                1.0
            ),
            125.0
        );
        // Curseur vertical égaliseur : haut = +12, bas =
        // -12, centre = 0, hors piste borné, géométrie
        // aberrante = minimum sans saut inventé.
        let vertical = |y: f64| {
            slider_value_from_vertical_pointer(
                y, 118.0, 10.0, -12.0, 12.0, 1.0)
        };
        assert_eq!(vertical(5.0), 12.0);
        assert_eq!(vertical(113.0), -12.0);
        assert_eq!(vertical(59.0), 0.0);
        assert_eq!(vertical(-50.0), 12.0);
        assert_eq!(vertical(500.0), -12.0);
        assert_eq!(vertical(f64::NAN), -12.0);
        assert_eq!(
            slider_value_from_vertical_pointer(
                10.0, 10.0, 10.0, -12.0, 12.0, 1.0),
            -12.0);
        // Champ numérique : virgule/point, signes, unités
        // facultatives ; le reste est refusé sans valeur
        // inventée, la borne reste à la pose du domaine.
        assert_eq!(parse_slider_input("42"), Some(42.0));
        assert_eq!(parse_slider_input(" +0,3 s "), Some(0.3));
        assert_eq!(parse_slider_input("−1.0s"), Some(-1.0));
        assert_eq!(parse_slider_input("-6 dB"), Some(-6.0));
        assert_eq!(parse_slider_input("125 %"), Some(125.0));
        assert_eq!(parse_slider_input("999"), Some(999.0));
        for invalid in [
            "", " ", "+", "-", ".", ",", "abc", "1,2,3", "1.2.3",
            "1e3", "inf", "NaN", "12 px", "%", "1 2",
        ] {
            assert_eq!(parse_slider_input(invalid), None, "{invalid:?}");
        }
    }

    #[test]
    fn reglages_rapides_reset() {
        let mut q = QuickSettings::new();
        q.active_tab = QuickTab::Video;
        q.set_brightness(20);
        q.set_hue(-5);
        q.set_speed(1.5);
        q.reset_adjustments();
        assert!(q.adjustments_are_default());
        assert_eq!(q.speed(), 1.5, "reset image ne touche pas la vitesse");
        q.aspect_ratio = AspectRatio::Ratio4_3;
        q.rotation = Rotation::Deg90;
        q.reset_all();
        assert!(q.is_default());
        assert_eq!(q.active_tab, QuickTab::Video, "l'onglet actif est conservé");
    }

    #[test]
    fn reglages_rapides_conversion_mpv() {
        let mut q = QuickSettings::new();
        q.aspect_ratio = AspectRatio::Ratio16_9;
        q.rotation = q.rotation.cycle();
        assert!(q.set_speed_preset(3)); // 1,25
        assert!(!q.set_speed_preset(99));
        q.set_brightness(10);
        q.set_audio_delay_secs(-0.5);
        q.set_sub_delay_secs(0.25);
        q.set_sub_scale(1.5);
        let props = q.to_mpv_properties();
        let get = |name: &str| props.iter().find(|(n, _)| *n == name).map(|(_, v)| v.as_str());
        assert_eq!(get("video-aspect-override"), Some("16:9"));
        assert_eq!(get("video-rotate"), Some("90"));
        assert_eq!(get("speed"), Some("1.25"));
        assert_eq!(get("brightness"), Some("10"));
        assert_eq!(get("audio-delay"), Some("-0.5"));
        assert_eq!(get("sub-delay"), Some("0.25"));
        assert_eq!(get("sub-scale"), Some("1.5"));
    }

    #[test]
    fn rotation_cycle_et_degres() {
        assert_eq!(Rotation::Deg270.cycle(), Rotation::Deg0);
        assert_eq!(Rotation::from_degrees(450), Some(Rotation::Deg90));
        assert_eq!(Rotation::from_degrees(-90), Some(Rotation::Deg270));
        assert_eq!(Rotation::from_degrees(45), None);
        assert_eq!(AspectRatio::Ratio2_35_1.mpv_value(), "2.35:1");
        assert_eq!(AspectRatio::Ratio2_35_1.label(), "2,35:1");
    }

    // -- Réglages : 11 pages -----------------------------------------------------

    #[test]
    fn onze_pages_dans_lordre_iina() {
        let prefs = Preferences::new();
        assert_eq!(
            prefs.page_titles(),
            [
                "Général", "Interface", "Vidéo", "Audio", "Sous-titres", "Réseau",
                "Contrôles", "Raccourcis", "Avancé", "Modules", "Utilitaires",
            ]
        );
        for page in &prefs.pages {
            assert!(!page.sections.is_empty(), "page {} sans section", page.title);
            assert!(page.field_count() > 0, "page {} sans champ", page.title);
        }
    }

    #[test]
    fn identifiants_uniques_et_defauts_coherents() {
        let prefs = Preferences::new();
        let mut ids = HashSet::new();
        for page in &prefs.pages {
            for field in page.fields() {
                assert!(ids.insert(field.id), "identifiant en double : {}", field.id);
                assert!(field.value.matches(&field.kind), "{}", field.id);
                assert!(!field.is_modified(), "défaut déjà modifié : {}", field.id);
                match (&field.kind, &field.default) {
                    (SettingKind::Choice(options), SettingValue::Choice(index)) => {
                        assert!(*index < options.len(), "{}", field.id);
                        assert!(field.selected_choice_label().is_some(), "{}", field.id);
                    }
                    (SettingKind::Number { min, max, .. }, SettingValue::Number(value)) => {
                        assert!(*min <= *value && *value <= *max, "défaut hors bornes : {}", field.id);
                    }
                    _ => {}
                }
            }
        }
        assert_eq!(ids.len(), prefs.field_count());
        assert!(prefs.modified_field_ids().is_empty());
    }

    #[test]
    fn historique_transparence_recents_windows() {
        // Un seul réglage historique, aide qui dit
        // l'alimentation des Récents/Jump List Windows
        // et la non-rétroactivité de couper/effacer.
        let prefs = Preferences::new();
        let matches: Vec<_> = prefs
            .pages
            .iter()
            .flat_map(|page| page.fields())
            .filter(|field| field.id == "general.record_history")
            .collect();
        assert_eq!(matches.len(), 1, "aucun réglage doublon");
        let help = matches[0].help.expect("aide historique présente");
        for needle in [
            "dossier Récents global de Windows",
            "Jump List de Pandia",
            "réseau local/NAS",
            "mode portable",
            "clic dans la Jump List relance Pandia",
            "clic dans le dossier Récents suit l'association Windows du type de fichier, pas forcément Pandia",
            "n'efface pas les entrées Windows déjà ajoutées",
            "clic droit",
            "réglages Windows",
        ] {
            assert!(help.contains(needle), "aide sans « {needle} »");
        }
    }

    #[test]
    fn reseau_et_modules_hors_perimetre() {
        let prefs = Preferences::new();
        for page_id in ["network", "modules"] {
            let page = prefs.page(page_id).expect("page présente");
            assert!(page.scope.is_out_of_scope(), "{page_id}");
            assert!(page.scope.reason().is_some(), "{page_id} doit dire pourquoi");
            assert!(page.note.is_some(), "{page_id} doit porter une note honnête");
            for field in page.fields() {
                assert!(field.scope.is_out_of_scope(), "champ {} non marqué", field.id);
            }
        }
        // Les autres pages sont dans le périmètre du lecteur.
        for page in &prefs.pages {
            if page.id != "network" && page.id != "modules" {
                assert_eq!(page.scope, Scope::InScope, "{}", page.id);
                assert!(page.fields().all(|f| f.scope == Scope::InScope), "{}", page.id);
            }
        }
    }

    #[test]
    fn defauts_facon_iina() {
        let prefs = Preferences::new();
        assert_eq!(prefs.field("general.resume_playback").unwrap().as_bool(), Some(true));
        // Ajout automatique du dossier façon IINA :
        // activé par défaut, coupable dans Général.
        assert_eq!(prefs.field("general.auto_add_folder").unwrap().as_bool(), Some(true));
        // Pause/reprise IINA : cinq opt-in coupés.
        for id in ["general.pause_when_minimized", "general.pause_when_inactive",
                   "general.play_on_fullscreen_enter",
                   "general.pause_on_fullscreen_exit",
                   "general.pause_on_system_away"] {
            assert_eq!(prefs.field(id).unwrap().as_bool(), Some(false), "{id}");
        }
        assert_eq!(prefs.field("interface.theme").unwrap().selected_choice_label(), Some("Système"));
        assert_eq!(prefs.field("interface.sidebar_width").unwrap().as_number(), Some(360.0));
        // Layout IINA : bord-à-bord activé, compact coupé
        // par défaut (comportement historique inchangé).
        assert_eq!(prefs.field("interface.edge_to_edge").unwrap().as_bool(), Some(true));
        assert_eq!(prefs.field("interface.compact_interface").unwrap().as_bool(), Some(false));
        // Verre Layout IINA : trois surfaces activées
        // par défaut (translucides historiques).
        for id in ["interface.glass_osc", "interface.glass_osd",
                   "interface.glass_sidebar"] {
            assert_eq!(prefs.field(id).unwrap().as_bool(), Some(true), "{id}");
        }
        // Barre d'outils OSC personnalisable : quatre
        // outils affichés par défaut, identifiants du
        // modèle pur, aide menus/clavier sur chacun.
        for id in crate::layout::OSC_TOOL_PREF_IDS {
            let field = prefs.field(id).unwrap_or_else(|| panic!("{id} absent"));
            assert_eq!(field.as_bool(), Some(true), "{id}");
            assert!(field.label.starts_with("Barre d'outils : afficher "), "{id}");
            let help = field.help.unwrap_or_default();
            assert!(help.contains("menus") && help.contains("clavier"), "{id} : {help}");
        }
        assert_eq!(
            prefs.field("video.hardware_decoding").unwrap().selected_choice_label(),
            Some("Automatique")
        );
        assert_eq!(prefs.field("audio.max_volume").unwrap().as_number(), Some(130.0));
        assert_eq!(prefs.field("subtitles.preferred_languages").unwrap().as_text(), Some("fr,en"));
        assert_eq!(
            prefs.field("controls.click_action").unwrap().selected_choice_label(),
            Some("Lecture / Pause")
        );
        assert_eq!(prefs.field("shortcuts.play_pause").unwrap().as_text(), Some("Espace"));
        assert_eq!(prefs.field("modules.plugins_enabled").unwrap().as_bool(), Some(false));
        assert!(prefs.field("inexistant").is_none());
    }

    #[test]
    fn champs_types_validation_et_bornes() {
        let mut prefs = Preferences::new();
        // Booléen.
        assert!(prefs.field_mut("general.resume_playback").unwrap().set_bool(false));
        assert!(!prefs.field_mut("general.resume_playback").unwrap().set_number(1.0),
            "mauvais type refusé");
        // Choix : hors limites refusé, valeur inchangée.
        let theme = prefs.field_mut("interface.theme").unwrap();
        assert!(!theme.set_choice(99));
        assert_eq!(theme.selected_choice_label(), Some("Système"));
        assert!(theme.set_choice(2));
        assert_eq!(theme.selected_choice_label(), Some("Sombre"));
        // Nombre : borné, NaN refusé.
        let width = prefs.field_mut("interface.sidebar_width").unwrap();
        assert!(width.set_number(9999.0));
        assert_eq!(width.as_number(), Some(500.0));
        assert!(!width.set_number(f64::NAN));
        assert_eq!(width.as_number(), Some(500.0));
        // Texte.
        assert!(prefs.field_mut("subtitles.font").unwrap().set_text("Arial"));
        assert_eq!(prefs.field("subtitles.font").unwrap().as_text(), Some("Arial"));

        let mut modified = prefs.modified_field_ids();
        modified.sort_unstable();
        assert_eq!(
            modified,
            [
                "general.resume_playback",
                "interface.sidebar_width",
                "interface.theme",
                "subtitles.font",
            ]
        );
        prefs.reset_all();
        assert!(prefs.modified_field_ids().is_empty());
        assert_eq!(prefs.field("interface.theme").unwrap().selected_choice_label(), Some("Système"));
    }

    #[test]
    fn les_quatre_types_de_champs_existent() {
        let prefs = Preferences::new();
        let (mut bools, mut choices, mut numbers, mut texts) = (0, 0, 0, 0);
        for field in prefs.pages.iter().flat_map(|p| p.fields()) {
            match field.kind {
                SettingKind::Bool => bools += 1,
                SettingKind::Choice(_) => choices += 1,
                SettingKind::Number { .. } => numbers += 1,
                SettingKind::Text => texts += 1,
            }
        }
        assert!(bools > 0 && choices > 0 && numbers > 0 && texts > 0,
            "bool={bools} choix={choices} nombre={numbers} texte={texts}");
    }
    #[test]
    fn prefs_roundtrip() {
        let mut a = Preferences::new();
        a.field_mut("interface.animations").unwrap().set_bool(false);
        a.field_mut("general.prevent_sleep").unwrap().set_bool(false);
        a.field_mut("interface.sidebar_width").unwrap().set_number(420.0);
        a.field_mut("interface.edge_to_edge").unwrap().set_bool(false);
        a.field_mut("interface.compact_interface").unwrap().set_bool(true);
        a.field_mut("interface.glass_osc").unwrap().set_bool(false);
        a.field_mut("interface.glass_sidebar").unwrap().set_bool(false);
        a.field_mut("interface.osc_tool_pip").unwrap().set_bool(false);
        a.field_mut("interface.osc_tool_fullscreen").unwrap().set_bool(false);
        a.field_mut("general.screenshot_folder").unwrap().set_text("D:\\Mes captures = été\nligne2");
        let mut b = Preferences::new();
        b.deserialize(&a.serialize());
        assert_eq!(b.field("interface.animations").unwrap().as_bool(), Some(false));
        assert_eq!(b.field("general.prevent_sleep").unwrap().as_bool(), Some(false),
            "réglage veille persisté");
        assert_eq!(b.field("interface.sidebar_width").unwrap().as_number(), Some(420.0));
        assert_eq!(b.field("interface.edge_to_edge").unwrap().as_bool(), Some(false),
            "bord-à-bord coupé persisté");
        assert_eq!(b.field("interface.compact_interface").unwrap().as_bool(), Some(true),
            "interface compacte persistée");
        assert_eq!(b.field("interface.glass_osc").unwrap().as_bool(), Some(false),
            "verre contrôles coupé persisté");
        assert_eq!(b.field("interface.glass_osd").unwrap().as_bool(), Some(true),
            "verre messages inchangé persisté");
        assert_eq!(b.field("interface.glass_sidebar").unwrap().as_bool(), Some(false),
            "verre sidebar coupé persisté");
        assert_eq!(b.field("interface.osc_tool_pip").unwrap().as_bool(), Some(false),
            "outil PiP masqué persisté");
        assert_eq!(b.field("interface.osc_tool_playlist").unwrap().as_bool(), Some(true),
            "outil playlist inchangé persisté");
        assert_eq!(b.field("interface.osc_tool_quick_settings").unwrap().as_bool(), Some(true),
            "outil réglages rapides inchangé persisté");
        assert_eq!(b.field("interface.osc_tool_fullscreen").unwrap().as_bool(), Some(false),
            "outil plein écran masqué persisté");
        assert_eq!(b.field("general.screenshot_folder").unwrap().as_text(), Some("D:\\Mes captures = été\nligne2"));
        let mut c = Preferences::new();
        c.deserialize("interface.animations=nimporte\n");
        assert_eq!(c.field("interface.animations").unwrap().as_bool(), Some(true));
        // Ancien fichier d'avant le panneau Layout : les
        // deux champs absents retombent sur leurs défauts.
        assert_eq!(c.field("interface.edge_to_edge").unwrap().as_bool(), Some(true));
        assert_eq!(c.field("interface.compact_interface").unwrap().as_bool(), Some(false));
        assert_eq!(c.field("interface.glass_osc").unwrap().as_bool(), Some(true));
        // Ancien fichier sans les outils et valeur
        // illisible : repli sûr, outils affichés.
        for id in crate::layout::OSC_TOOL_PREF_IDS {
            assert_eq!(c.field(id).unwrap().as_bool(), Some(true), "{id}");
        }
        let mut d = Preferences::new();
        d.deserialize("interface.osc_tool_pip=nimporte\ninterface.osc_tool_playlist=0\n");
        assert_eq!(d.field("interface.osc_tool_pip").unwrap().as_bool(), Some(true),
            "valeur illisible = outil affiché");
        assert_eq!(d.field("interface.osc_tool_playlist").unwrap().as_bool(), Some(false),
            "choix explicite voisin conservé");
    }

    #[test]
    fn sidebar_largeur_playlist_heritee_puis_independante() {
        let widths = |p: &Preferences| (
            p.field("interface.sidebar_width").unwrap().as_number(),
            p.field("interface.sidebar_width_playlist")
                .unwrap().as_number(),
        );
        // Ancien fichier, largeur unique 420 : la playlist
        // hérite, aucun saut visuel à la mise à jour.
        let mut p = Preferences::new();
        p.deserialize("interface.sidebar_width=420\n");
        assert_eq!(widths(&p), (Some(420.0), Some(420.0)));
        // Explicite playlist gagnante quel que soit l'ordre.
        for text in [
            "interface.sidebar_width=420\ninterface.sidebar_width_playlist=310\n",
            "interface.sidebar_width_playlist=310\ninterface.sidebar_width=420\n",
        ] {
            let mut p = Preferences::new();
            p.deserialize(text);
            assert_eq!(widths(&p), (Some(420.0), Some(310.0)), "{text}");
        }
        // Playlist illisible : héritage, jamais un défaut
        // qui écraserait la largeur choisie.
        let mut p = Preferences::new();
        p.deserialize(
            "interface.sidebar_width=420\ninterface.sidebar_width_playlist=nimporte\n");
        assert_eq!(widths(&p), (Some(420.0), Some(420.0)));
        // Aller-retour : deux largeurs distinctes persistées.
        let mut a = Preferences::new();
        a.field_mut("interface.sidebar_width").unwrap().set_number(400.0);
        a.field_mut("interface.sidebar_width_playlist")
            .unwrap().set_number(320.0);
        let mut b = Preferences::new();
        b.deserialize(&a.serialize());
        assert_eq!(widths(&b), (Some(400.0), Some(320.0)));
    }

    #[test]
    fn sidebar_position_ancien_reglage_migre_par_famille() {
        let sides = |p: &Preferences| (
            p.field("interface.sidebar_position_settings")
                .unwrap().selected_choice_label(),
            p.field("interface.sidebar_position_playlist")
                .unwrap().selected_choice_label(),
        );
        // Ancien choix unique à gauche : les deux familles
        // héritent, aucun retour surprise à droite.
        let mut p = Preferences::new();
        p.deserialize("interface.sidebar_position=1\n");
        assert_eq!(sides(&p), (Some("Gauche"), Some("Gauche")));
        assert!(p.field("interface.sidebar_position").is_none(),
                "ancien champ encore présenté");
        // Explicite par famille gagne sur l'ancien, quel que
        // soit l'ordre des lignes dans le fichier.
        for text in [
            "interface.sidebar_position=1\ninterface.sidebar_position_playlist=0\n",
            "interface.sidebar_position_playlist=0\ninterface.sidebar_position=1\n",
        ] {
            let mut p = Preferences::new();
            p.deserialize(text);
            assert_eq!(sides(&p), (Some("Gauche"), Some("Droite")), "{text}");
        }
        // Explicite invalide : la migration s'applique,
        // ancien invalide : défauts droite gardés.
        let mut p = Preferences::new();
        p.deserialize(
            "interface.sidebar_position=1\ninterface.sidebar_position_settings=99\n");
        assert_eq!(sides(&p), (Some("Gauche"), Some("Gauche")));
        let mut p = Preferences::new();
        p.deserialize("interface.sidebar_position=7\n");
        assert_eq!(sides(&p), (Some("Droite"), Some("Droite")));
        // Aller-retour : deux valeurs distinctes persistées,
        // l'ancien identifiant ne réapparaît pas à l'écriture.
        let mut a = Preferences::new();
        a.field_mut("interface.sidebar_position_settings").unwrap().set_choice(1);
        let text = a.serialize();
        assert!(!text.lines().any(|l| l.starts_with("interface.sidebar_position=")),
                "ancien identifiant réécrit");
        let mut b = Preferences::new();
        b.deserialize(&text);
        assert_eq!(sides(&b), (Some("Gauche"), Some("Droite")));
    }

    // -- Réglages : conversion mpv ------------------------------------------------

    fn prop<'a>(props: &'a [(String, String)], key: &str) -> Option<&'a str> {
        props.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }

    #[test]
    fn prefs_mpv_defauts_exactement() {
        let props = Preferences::new().mpv_properties();
        let expected: Vec<(String, String)> = [
            ("hwdec", "auto-safe"),
            ("deinterlace", "no"),
            ("video-aspect-override", "-1"),
            ("video-rotate", "0"),
            ("screenshot-directory", ""),
            ("screenshot-format", "png"),
            ("screenshot-jpeg-quality", "90"),
            ("volume-max", "130"),
            ("audio-device", "auto"),
            ("audio-delay", "0"),
            ("alang", "fr,en"),
            ("af", ""),
            ("sub-auto", "all"),
            ("slang", "fr,en"),
            ("sub-font", "sans-serif"),
            ("sub-scale", "1"),
            ("sub-color", "#FFFFFFFF"),
            ("sub-border-style", "outline-and-shadow"),
            ("sub-back-color", "#00000000"),
            ("sub-delay", "0"),
            ("sub-pos", "100"),
            ("secondary-sub-pos", "0"),
            ("cache", "yes"),
            ("demuxer-max-bytes", "157286400"),
            ("demuxer-max-back-bytes", "52428800"),
            ("msg-level", "all=no"),
        ]
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        assert_eq!(props, expected);
    }

    #[test]
    fn prefs_mpv_champs_modifies() {
        let mut prefs = Preferences::new();
        let set = |prefs: &mut Preferences, id: &str, value: SettingValue| {
            assert!(prefs.field_mut(id).unwrap().set_value(value), "{id}");
        };
        set(&mut prefs, "video.hardware_decoding", SettingValue::Choice(2));
        set(&mut prefs, "video.deinterlace", SettingValue::Bool(true));
        set(&mut prefs, "video.default_aspect", SettingValue::Choice(6)); // 2,35:1
        set(&mut prefs, "video.default_rotation", SettingValue::Choice(1)); // 90°
        set(&mut prefs, "general.screenshot_folder", SettingValue::Text(" D:\\Mes captures ".into()));
        set(&mut prefs, "video.screenshot_format", SettingValue::Choice(1));
        set(&mut prefs, "video.screenshot_quality", SettingValue::Number(75.0));
        set(&mut prefs, "audio.max_volume", SettingValue::Number(150.0));
        set(&mut prefs, "audio.output_device", SettingValue::Text("wasapi/{abc-123}".into()));
        set(&mut prefs, "audio.default_delay", SettingValue::Number(-0.25));
        set(&mut prefs, "audio.normalize", SettingValue::Bool(true));
        prefs.equalizer_gains = crate::equalizer::EQ_LEGACY_GAINS_DB;
        set(&mut prefs, "subtitles.auto_load", SettingValue::Choice(2));
        set(&mut prefs, "subtitles.preferred_languages", SettingValue::Text("EN, fr;en pt-BR".into()));
        set(&mut prefs, "subtitles.font", SettingValue::Text("Arial".into()));
        set(&mut prefs, "subtitles.font_scale", SettingValue::Number(125.0));
        set(&mut prefs, "subtitles.text_color", SettingValue::Text("#ffcc00".into()));
        set(&mut prefs, "subtitles.background", SettingValue::Bool(true));
        set(&mut prefs, "subtitles.default_delay", SettingValue::Number(0.5));
        set(&mut prefs, "subtitles.position", SettingValue::Number(85.0));
        set(&mut prefs, "subtitles.secondary_position", SettingValue::Number(10.0));
        set(&mut prefs, "advanced.memory_cache", SettingValue::Number(256.0));
        set(&mut prefs, "advanced.logging", SettingValue::Bool(true));
        set(&mut prefs, "advanced.log_level", SettingValue::Choice(3));

        let props = prefs.mpv_properties();
        assert_eq!(prop(&props, "hwdec"), Some("no"));
        assert_eq!(prop(&props, "deinterlace"), Some("yes"));
        assert_eq!(prop(&props, "video-aspect-override"), Some("2.35:1"));
        assert_eq!(prop(&props, "video-rotate"), Some("90"));
        assert_eq!(prop(&props, "screenshot-directory"), Some("D:\\Mes captures"));
        assert_eq!(prop(&props, "screenshot-format"), Some("jpeg"));
        assert_eq!(prop(&props, "screenshot-jpeg-quality"), Some("75"));
        assert_eq!(prop(&props, "volume-max"), Some("150"));
        assert_eq!(prop(&props, "audio-device"), Some("wasapi/{abc-123}"));
        assert_eq!(prop(&props, "audio-delay"), Some("-0.25"));
        // Une seule propriété af, égaliseur puis normalisation.
        assert_eq!(props.iter().filter(|(k, _)| k == "af").count(), 1);
        let af = prop(&props, "af").unwrap();
        assert!(af.starts_with("@pandia-eq:equalizer=f=32:t=h:"), "{af}");
        assert_eq!(af.matches("equalizer=f=").count(), 10, "{af}");
        assert!(af.ends_with(",@pandia-normalize:dynaudnorm"), "{af}");
        assert_eq!(prop(&props, "sub-auto"), Some("no"));
        assert_eq!(prop(&props, "slang"), Some("en,fr,pt-br"), "nettoyé et dédoublonné");
        assert_eq!(prop(&props, "sub-font"), Some("Arial"));
        assert_eq!(prop(&props, "sub-scale"), Some("1.25"));
        assert_eq!(prop(&props, "sub-color"), Some("#FFFFCC00"), "#RRGGBB rendu opaque");
        assert_eq!(prop(&props, "sub-border-style"), Some("background-box"));
        assert_eq!(prop(&props, "sub-back-color"), Some("#A0000000"));
        assert_eq!(prop(&props, "sub-delay"), Some("0.5"));
        assert_eq!(prop(&props, "sub-pos"), Some("85"));
        assert_eq!(prop(&props, "secondary-sub-pos"), Some("10"));
        assert_eq!(prop(&props, "cache"), Some("yes"));
        assert_eq!(prop(&props, "demuxer-max-bytes"), Some("268435456"));
        assert_eq!(prop(&props, "msg-level"), Some("all=debug"));
    }

    #[test]
    fn prefs_mpv_variantes_hwdec_sub_auto_msg_level_cache() {
        assert_eq!(hwdec_value(0), "auto-safe");
        assert_eq!(hwdec_value(1), "auto");
        assert_eq!(hwdec_value(2), "no");
        assert_eq!(hwdec_value(99), "auto-safe");
        assert_eq!(sub_auto_value(0), "all");
        assert_eq!(sub_auto_value(1), "fuzzy");
        assert_eq!(sub_auto_value(2), "no");
        assert_eq!(msg_level_value(false, 3), "all=no", "journal coupé quel que soit le niveau");
        assert_eq!(msg_level_value(true, 0), "all=error");
        assert_eq!(msg_level_value(true, 1), "all=warn");
        assert_eq!(msg_level_value(true, 2), "all=info");
        assert_eq!(msg_level_value(true, 3), "all=debug");
        assert_eq!(cache_values(0.0),
            ("no", "0".to_string(), "0".to_string()));
        assert_eq!(cache_values(64.0),
            ("yes", "67108864".to_string(), "22020096".to_string()));
        assert_eq!(cache_values(150.0),
            ("yes", "157286400".to_string(), "52428800".to_string()));
        assert_eq!(cache_values(4096.0).2, "52428800",
            "arrière borné à 50 Mio même en grand cache");
        assert_eq!(cache_values(f64::NAN),
            ("yes", "157286400".to_string(), "52428800".to_string()));
    }

    #[test]
    fn cache_migration_ancien_defaut_1024() {
        // Schéma 1 : 1024 était le défaut écrit partout,
        // il devient 150. Schéma 2 : 1024 choisi est gardé.
        // Toute autre valeur ancienne est un choix, gardée.
        let cache = |p: &Preferences| p.field("advanced.memory_cache")
            .and_then(|f| f.as_number());
        let mut a = Preferences::new();
        a.deserialize("schema=1\nadvanced.memory_cache=1024\n");
        assert_eq!(cache(&a), Some(150.0));
        assert!(a.serialize().starts_with("schema=2\n"));
        let mut b = Preferences::new();
        b.deserialize("schema=2\nadvanced.memory_cache=1024\n");
        assert_eq!(cache(&b), Some(1024.0));
        let mut c = Preferences::new();
        c.deserialize("schema=1\nadvanced.memory_cache=512\n");
        assert_eq!(cache(&c), Some(512.0));
    }

    #[test]
    fn egaliseur_migration_ancien_interrupteur_et_persistance() {
        // Ancien fichier, interrupteur activé : courbe
        // 10 bandes équivalente approchée, dit honnêtement
        // (equalizer.rs), ancien identifiant jamais réécrit.
        let mut p = Preferences::new();
        p.deserialize("audio.equalizer_enabled=1\n");
        assert_eq!(p.equalizer_gains, crate::equalizer::EQ_LEGACY_GAINS_DB);
        let text = p.serialize();
        assert!(!text.contains("audio.equalizer_enabled"), "{text}");
        assert!(text.contains("audio.equalizer_gains=3,3,2,1,0,0,0,1,2,3\n"), "{text}");
        let mut q = Preferences::new();
        q.deserialize(&text);
        assert_eq!(q.equalizer_gains, p.equalizer_gains, "aller-retour");
        // Gains explicites gagnants, quel que soit l'ordre.
        for text in [
            "audio.equalizer_enabled=1\naudio.equalizer_gains=0,0,0,0,0,0,0,0,0,0\n",
            "audio.equalizer_gains=0,0,0,0,0,0,0,0,0,0\naudio.equalizer_enabled=1\n",
        ] {
            let mut p = Preferences::new();
            p.deserialize(text);
            assert_eq!(p.equalizer_gains, [0.0; 10], "{text:?}");
        }
        // Coupé ou invalide : plat, comme avant.
        for text in ["audio.equalizer_enabled=0\n", "audio.equalizer_enabled=oui\n", ""] {
            let mut p = Preferences::new();
            p.deserialize(text);
            assert_eq!(p.equalizer_gains, [0.0; 10], "{text:?}");
        }
        // Gains corrompus refusés en entier, migration alors
        // appliquée si l'ancien interrupteur était activé.
        let mut p = Preferences::new();
        p.deserialize("audio.equalizer_gains=1,2,NaN\naudio.equalizer_enabled=1\n");
        assert_eq!(p.equalizer_gains, crate::equalizer::EQ_LEGACY_GAINS_DB);
        // Plus aucun champ égaliseur dans les Réglages :
        // panneau rapide Audio seul, pas de doublon.
        assert!(Preferences::new().field("audio.equalizer_enabled").is_none());
        // Profils utilisateur : aller-retour, doublons de
        // nom/courbe et lignes corrompues écartés.
        let mut p = Preferences::new();
        p.equalizer_user_presets = vec![
            crate::equalizer::EqUserPreset {
                name: "Mon réglage 1".into(),
                gains: crate::equalizer::EQ_LEGACY_GAINS_DB,
            },
            crate::equalizer::EqUserPreset {
                name: "Mon réglage 3".into(),
                gains: [1.0; 10],
            },
        ];
        let text = p.serialize();
        assert!(text.contains(
            "audio.equalizer_user_preset.1=Mon réglage 1|3,3,2,1,0,0,0,1,2,3\n"
        ), "{text}");
        let mut q = Preferences::new();
        q.deserialize(&text);
        assert_eq!(q.equalizer_user_presets, p.equalizer_user_presets);
        let mut r = Preferences::new();
        r.deserialize(concat!(
            "audio.equalizer_user_preset.1=Mon réglage 1|3,3,2,1,0,0,0,1,2,3\n",
            "audio.equalizer_user_preset.2=Mon réglage 1|1,1,1,1,1,1,1,1,1,1\n",
            "audio.equalizer_user_preset.3=Mon réglage 2|3,3,2,1,0,0,0,1,2,3\n",
            "audio.equalizer_user_preset.4=Libre|1,1,1,1,1,1,1,1,1,1\n",
            "audio.equalizer_user_preset.5=Mon réglage 4|1,2,3\n",
        ));
        assert_eq!(r.equalizer_user_presets.len(), 1);
        assert_eq!(r.equalizer_user_presets[0].name, "Mon réglage 1");
        // Réinitialisation complète : gains remis à plat
        // et profils utilisateur effacés.
        let mut p = Preferences::new();
        p.equalizer_gains = crate::equalizer::EQ_LEGACY_GAINS_DB;
        p.equalizer_user_presets = q.equalizer_user_presets.clone();
        p.reset_all();
        assert_eq!(p.equalizer_gains, [0.0; 10]);
        assert!(p.equalizer_user_presets.is_empty());
    }

    #[test]
    fn prefs_mpv_nettoyage_langues_couleur_textes() {
        assert_eq!(sanitize_language_list("fr,en"), "fr,en");
        assert_eq!(sanitize_language_list(" FR ; en,fr, pt-BR , zh-Hans "), "fr,en,pt-br,zh-hans");
        assert_eq!(sanitize_language_list("fr;rm -rf /"), "fr,rm", "jetons invalides écartés");
        assert_eq!(sanitize_language_list(""), "");
        assert_eq!(sanitize_language_list("!!!"), "");
        assert_eq!(normalize_sub_color("#FFFFFF"), "#FFFFFFFF");
        assert_eq!(normalize_sub_color("ffcc00"), "#FFFFCC00");
        assert_eq!(normalize_sub_color("#80FFCC00"), "#80FFCC00", "alpha conservé");
        assert_eq!(normalize_sub_color("rouge"), "#FFFFFFFF", "invalide = blanc");
        assert_eq!(normalize_sub_color("#12345"), "#FFFFFFFF");
        assert_eq!(sanitize_single_line("  Arial  ", "sans-serif"), "Arial");
        assert_eq!(sanitize_single_line("a\nb", "auto"), "auto", "contrôle = repli");
        assert_eq!(sanitize_single_line("", ""), "");
    }

    #[test]
    fn prefs_mpv_hors_perimetre_et_app_sans_effet() {
        let defaults = Preferences::new().mpv_properties();
        let mut prefs = Preferences::new();
        // Hors périmètre : réseau et modules ne doivent rien émettre.
        prefs.field_mut("network.youtube_dl").unwrap().set_bool(true);
        prefs.field_mut("network.cache_size").unwrap().set_number(512.0);
        prefs.field_mut("network.proxy_host").unwrap().set_text("proxy.exemple");
        prefs.field_mut("modules.plugins_enabled").unwrap().set_bool(true);
        prefs.field_mut("modules.plugins_folder").unwrap().set_text("D:\\plugins");
        // Champs d'application sans équivalent mpv.
        prefs.field_mut("general.resume_playback").unwrap().set_bool(false);
        prefs.field_mut("general.language").unwrap().set_choice(1);
        prefs.field_mut("interface.theme").unwrap().set_choice(2);
        prefs.field_mut("interface.sidebar_width").unwrap().set_number(420.0);
        prefs.field_mut("controls.seek_forward").unwrap().set_number(30.0);
        prefs.field_mut("shortcuts.play_pause").unwrap().set_text("K");
        prefs.field_mut("utilities.clear_cache_on_start").unwrap().set_bool(true);
        assert_eq!(prefs.mpv_properties(), defaults);
    }

    #[test]
    fn prefs_mpv_valeurs_corrompues_replient_sur_defauts() {
        let mut prefs = Preferences::new();
        // Mutation directe contournant la validation des setters.
        prefs.field_mut("video.hardware_decoding").unwrap().value = SettingValue::Choice(99);
        prefs.field_mut("audio.max_volume").unwrap().value = SettingValue::Number(f64::NAN);
        prefs.field_mut("subtitles.font").unwrap().value = SettingValue::Bool(true);
        prefs.field_mut("audio.output_device").unwrap().set_text("  ");
        let props = prefs.mpv_properties();
        assert_eq!(prop(&props, "hwdec"), Some("auto-safe"));
        assert_eq!(prop(&props, "volume-max"), Some("130"));
        assert_eq!(prop(&props, "sub-font"), Some("sans-serif"));
        assert_eq!(prop(&props, "audio-device"), Some("auto"), "vide = auto");
    }

    #[test]
    fn parse_mpv_options_formes_acceptees() {
        let options = parse_mpv_options(
            "# commentaire\n\
             --hwdec=d3d11va\n\
             deinterlace\n\
             no-osc\n\
             volume_max=150 ; sub-color=#FF0000\n\
             slang=fr,en\n\
             loop-file=inf\n\
             osd-msg1=\"Bonjour; monde\"\n\
             af=dynaudnorm\n\
             hwdec=auto\n",
        );
        assert_eq!(
            options,
            vec![
                ("hwdec".to_string(), "d3d11va".to_string()),
                ("deinterlace".to_string(), "yes".to_string()),
                // osc est refusé (interface Pandia) : absent de la liste.
                ("volume-max".to_string(), "150".to_string()),
                ("sub-color".to_string(), "#FF0000".to_string()),
                ("slang".to_string(), "fr,en".to_string()),
                ("loop-file".to_string(), "inf".to_string()),
                ("osd-msg1".to_string(), "Bonjour; monde".to_string()),
                ("af".to_string(), "dynaudnorm".to_string()),
                ("hwdec".to_string(), "auto".to_string()),
            ],
            "doublons conservés, le dernier gagne à l'application"
        );
        assert!(parse_mpv_options("").is_empty());
        assert!(parse_mpv_options("\n # rien\n").is_empty());
        // Un ; qui n'introduit pas une clé= reste dans la valeur.
        assert_eq!(
            parse_mpv_options("osd-msg1=Bonjour; monde"),
            vec![("osd-msg1".to_string(), "Bonjour; monde".to_string())]
        );
    }

    #[test]
    fn parse_mpv_options_refuse_dangereux() {
        for text in [
            "script=D:\\evil.lua",
            "scripts=evil.lua",
            "script-opts=evil=1",
            "load-scripts=yes",
            "load-unsafe-playlists=yes",
            "input-ipc-server=\\\\.\\pipe\\evil",
            "input-conf=D:\\evil.conf",
            "config-dir=D:\\evil",
            "include=D:\\evil.conf",
            "profile-cond=evil",
            "log-file=D:\\evil.log",
            "stream-record=D:\\evil.mkv",
            "screenshot-directory=D:\\evil",
            "screenshot-template=../evil",
            "sub-file=D:\\evil.srt",
            "audio-file=D:\\evil.mp3",
            "glsl-shader=D:\\evil.glsl",
            "lavfi-complex=[movie=evil]",
            "vf=lavfi=[movie=D:/evil.mkv]",
            "af=lavfi=[amovie=evil.mp3]",
            "ytdl-format=best",
            "http-proxy=http://proxy.exemple:8080",
            "vo=image",
            "ao=pcm",
            "wid=12345",
            "osc=yes",
            "o=D:\\evil.mkv",
            "of=matroska",
            "cache-dir=D:\\evil",
            "sub-file-paths=D:\\evil",
            "watch-later-directory=D:\\evil",
            "1cle=valeur",
            "clé=valeur",
            "hwdec=auto\u{0}",
        ] {
            assert!(parse_mpv_options(text).is_empty(), "aurait dû être refusé : {text}");
        }
        // Une option dangereuse n'emporte pas les options saines voisines.
        assert_eq!(
            parse_mpv_options("script=evil.lua\nhwdec=auto"),
            vec![("hwdec".to_string(), "auto".to_string())]
        );
    }

    #[test]
    fn prefs_mpv_options_libres_en_dernier() {
        let mut prefs = Preferences::new();
        prefs
            .field_mut("advanced.mpv_options")
            .unwrap()
            .set_text("hwdec=d3d11va\nscript=evil.lua");
        let props = prefs.mpv_properties();
        assert_eq!(props.last().unwrap(), &("hwdec".to_string(), "d3d11va".to_string()));
        assert_eq!(prop(&props, "hwdec"), Some("d3d11va"), "l'option libre écrase le champ géré");
        assert!(props.iter().all(|(k, _)| k != "script"));
    }
    #[test]
    fn playlist_enrichit_sans_ecraser_le_premier_titre() {
        let mut pl = Playlist::new();
        // Ouverture directe : repli nom de fichier, pas de durée.
        let (index, added) = pl.add_or_enrich(
            PlaylistItem::new("/films/ep1.mkv", "ep1.mkv", None));
        assert_eq!((index, added), (0, true));
        // La même pièce via une liste (casse différente) :
        // pas de doublon, titre réel et durée repris.
        let (index, added) = pl.add_or_enrich(
            PlaylistItem::new("/FILMS/EP1.MKV", "Épisode un", Some(3723.0)));
        assert_eq!((index, added), (0, false));
        assert_eq!(pl.len(), 1);
        assert_eq!(pl.items()[0].title, "Épisode un");
        assert_eq!(pl.items()[0].duration_secs, Some(3723.0));
        // Un second vrai titre ne remplace pas le premier.
        let (_, added) = pl.add_or_enrich(
            PlaylistItem::new("/films/ep1.mkv", "Autre titre", Some(10.0)));
        assert!(!added);
        assert_eq!(pl.items()[0].title, "Épisode un");
        assert_eq!(pl.items()[0].duration_secs, Some(3723.0));
        // Adresse : comparaison exacte, enrichissement idem.
        let (index, added) = pl.add_or_enrich(
            PlaylistItem::new("https://exemple.test/flux",
                "https://exemple.test/flux", None));
        assert_eq!((index, added), (1, true));
        let (_, added) = pl.add_or_enrich(
            PlaylistItem::new("https://exemple.test/flux",
                "Flux direct", Some(60.0)));
        assert!(!added);
        assert_eq!(pl.items()[1].title, "Flux direct");
        // Titre piégé passé directement au modèle :
        // assaini avant stockage, jamais de saut de ligne.
        let mut pl = Playlist::new();
        pl.add_or_enrich(PlaylistItem::new(
            "/films/a.mkv", "Titre\nInjecté", None));
        assert_eq!(pl.items()[0].title, "Titre Injecté");
    }
}
    #[test]
    fn playlist_entetes_enrichis_sans_ecraser() {
        let mut pl = Playlist::new();
        pl.add_or_enrich(PlaylistItem::new(
            "https://exemple.test/a.m3u8", "Chaîne A", None));
        assert!(!pl.headers_not_in_mpv(0));
        // Réimport avec en-têtes : complétés, entrée
        // libmpv marquée à resynchroniser.
        let mut entry = PlaylistItem::new(
            "https://exemple.test/a.m3u8", "Chaîne A", None);
        entry.headers.user_agent = Some("Agent A".into());
        let (index, added) = pl.add_or_enrich(entry);
        assert_eq!((index, added), (0, false));
        assert_eq!(pl.items()[0].headers.user_agent.as_deref(),
            Some("Agent A"));
        assert!(pl.headers_not_in_mpv(0));
        pl.mark_headers_in_mpv(0);
        assert!(!pl.headers_not_in_mpv(0));
        // Seconde valeur différente : la première gagne,
        // pas de resynchronisation demandée pour rien ;
        // le référent absent, lui, se complète.
        let mut entry = PlaylistItem::new(
            "https://exemple.test/a.m3u8", "Chaîne A", None);
        entry.headers.user_agent = Some("Autre agent".into());
        entry.headers.referrer =
            Some("https://exemple.test/page".into());
        pl.add_or_enrich(entry);
        assert_eq!(pl.items()[0].headers.user_agent.as_deref(),
            Some("Agent A"));
        assert_eq!(pl.items()[0].headers.referrer.as_deref(),
            Some("https://exemple.test/page"));
        assert!(pl.headers_not_in_mpv(0));
        // Fichier local : en-têtes jamais stockés.
        let mut local = PlaylistItem::new("/films/a.mkv", "A", None);
        local.headers.user_agent = Some("Agent".into());
        pl.add_or_enrich(local);
        assert!(pl.items()[1].headers.is_empty());
    }

    #[test]
    fn playlist_absente_grisee_et_reimport() {
        let mut pl = Playlist::new();
        let mut absent = PlaylistItem::new(
            "/films/absent.mkv", "Absent mais titré", Some(60.0));
        absent.missing = true;
        pl.add(PlaylistItem::new("/films/ep1.mkv", "ep1", None));
        pl.add(absent);
        assert_eq!(pl.missing_count(), 1);
        assert_eq!(pl.missing_flags(), vec![false, true]);
        // Réimport après restauration : dégrisé, titre
        // premier gardé, pas de doublon.
        let (index, added) = pl.add_or_enrich(PlaylistItem::new(
            "/FILMS/ABSENT.MKV", "Autre titre", None));
        assert_eq!((index, added), (1, false));
        assert!(!pl.items()[1].missing);
        assert_eq!(pl.items()[1].title, "Absent mais titré");
        // Réimport après disparition : regrisé.
        let mut redisparu = PlaylistItem::new(
            "/films/absent.mkv", "Absent mais titré", None);
        redisparu.missing = true;
        pl.add_or_enrich(redisparu);
        assert!(pl.items()[1].missing);
        // set_missing borné.
        assert!(pl.set_missing(1, false));
        assert!(!pl.items()[1].missing);
        assert!(!pl.set_missing(9, true));
        // Retrait de l'absente : seule l'entrée part.
        let removed = pl.remove(1).expect("entrée présente");
        assert_eq!(removed.title, "Absent mais titré");
        assert_eq!(pl.len(), 1);
    }

