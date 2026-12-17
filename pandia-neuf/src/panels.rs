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
//!    hors périmètre du lecteur.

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
        Self { path, title, duration_secs }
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

    /// Ajoute un élément en fin de liste. Renvoie `false` (sans rien
    /// changer) si le chemin est déjà présent.
    pub fn add(&mut self, item: PlaylistItem) -> bool {
        if self.items.iter().any(|i| i.path == item.path) {
            return false;
        }
        if let Some(original) = &mut self.original_order {
            original.push(item.path.clone());
        }
        self.items.push(item);
        true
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
        Some(removed)
    }

    /// Déplace un élément de `from` vers `to` (indices dans la liste
    /// actuelle). L'élément courant reste le même élément, où qu'il aille.
    /// `false` si un index est hors limites.
    pub fn move_item(&mut self, from: usize, to: usize) -> bool {
        if from >= self.items.len() || to >= self.items.len() {
            return false;
        }
        if from == to {
            return true;
        }
        let current_path = self.current_item().map(|i| i.path.clone());
        let item = self.items.remove(from);
        self.items.insert(to, item);
        if let Some(path) = current_path {
            self.current = self.items.iter().position(|i| i.path == path);
        }
        true
    }

    /// Vide la liste et annule le mélange. Le mode de boucle, qui est une
    /// préférence de lecture, est conservé.
    pub fn clear(&mut self) {
        self.items.clear();
        self.current = None;
        self.original_order = None;
    }

    /// Durée totale des éléments dont la durée est connue, en secondes.
    pub fn known_total_duration_secs(&self) -> f64 {
        self.items.iter().filter_map(|i| i.duration_secs).sum()
    }

    pub fn all_durations_known(&self) -> bool {
        self.items.iter().all(|i| i.duration_secs.is_some())
    }

    /// Mélange la liste de façon déterministe à partir de `seed`.
    ///
    /// L'élément courant reste à sa position (la lecture en cours n'est pas
    /// perturbée, seul l'ordre des autres éléments change). Mélanger une
    /// liste déjà mélangée remélange l'ordre affiché sans écraser l'ordre
    /// d'origine mémorisé.
    pub fn shuffle(&mut self, seed: u64) {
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
            QuickTab::Audio => &["audio_delay"],
            QuickTab::Subtitles => &["sub_delay", "sub_scale"],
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
pub const SUB_SCALE_MIN: f64 = 0.5;
pub const SUB_SCALE_MAX: f64 = 2.0;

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
}

const OUT_NETWORK: Scope =
    Scope::OutOfScope("lecture réseau non incluse : Pandia lit des fichiers locaux");
const OUT_PLUGINS: Scope =
    Scope::OutOfScope("système de plugins non inclus dans le lecteur");

fn bool_field(id: &'static str, label: &'static str, default: bool) -> SettingField {
    SettingField::new(id, label, SettingKind::Bool, SettingValue::Bool(default), Scope::InScope, None)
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
                ]),
                section("Fichiers", vec![
                    bool_field("general.record_history", "Enregistrer l'historique de lecture", true),
                    text_field("general.screenshot_folder", "Dossier des captures d'écran", ""),
                    choice_field("general.language", "Langue", &["Système", "Français", "English"], 0),
                ]),
                section("Mises à jour", vec![
                    bool_field("general.check_updates", "Vérifier les mises à jour au démarrage", true),
                ]),
            ]),
            page("interface", "Interface", vec![
                section("Apparence", vec![
                    choice_field("interface.theme", "Thème", &["Système", "Clair", "Sombre"], 0),
                    bool_field("interface.animations", "Animations de l'interface", true),
                    bool_field("interface.show_title_bar", "Afficher la barre de titre", true),
                ]),
                section("Contrôles à l'écran", vec![
                    choice_field("interface.osc_position", "Position des contrôles", &["Flottante", "En bas", "En haut"], 0),
                    number_field("interface.osc_hide_delay", "Masquer les contrôles après", 3.0, 0.5, 10.0, 0.5, "s"),
                    bool_field("interface.hide_cursor", "Masquer le curseur en plein écran", true),
                ]),
                section("Panneau latéral", vec![
                    number_field("interface.sidebar_width", "Largeur du panneau", 360.0, 300.0, 500.0, 10.0, "px"),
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
                section("Traitement", vec![
                    bool_field("audio.equalizer_enabled", "Égaliseur", false),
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
                ]),
                section("Audio et image", vec![
                    text_field("shortcuts.mute", "Couper le son", "M"),
                    text_field("shortcuts.screenshot", "Capture d'écran", "S"),
                ]),
            ]),
            page("advanced", "Avancé", vec![
                section("Moteur de lecture", vec![
                    text_field("advanced.mpv_options", "Options mpv supplémentaires", ""),
                    number_field("advanced.memory_cache", "Cache mémoire", 128.0, 0.0, 4096.0, 32.0, "Mio"),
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
        Self { pages }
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

    pub fn reset_all(&mut self) {
        for field in self
            .pages
            .iter_mut()
            .flat_map(|p| p.sections.iter_mut())
            .flat_map(|s| s.fields.iter_mut())
        {
            field.reset();
        }
    }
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

    // -- Playlist : mélange ----------------------------------------------------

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
        assert_eq!(QuickTab::Audio.field_ids(), ["audio_delay"]);
        assert_eq!(QuickTab::Subtitles.field_ids(), ["sub_delay", "sub_scale"]);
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
        assert!(!q.is_default());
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
        assert_eq!(prefs.field("interface.theme").unwrap().selected_choice_label(), Some("Système"));
        assert_eq!(prefs.field("interface.sidebar_width").unwrap().as_number(), Some(360.0));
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
}
