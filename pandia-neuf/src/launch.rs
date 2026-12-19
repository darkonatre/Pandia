//! Ouverture multiple façon IINA : quand plusieurs fichiers
//! arrivent d'un coup (arguments du lancement, « Ouvrir avec »,
//! sélection multiple), le premier joue et les autres attendent
//! dans la playlist, dans l'ordre donné. Logique pure, testée
//! sans fenêtre ni libmpv.

use std::collections::HashSet;
use std::path::PathBuf;

/// Borne dure : un lancement ne doit jamais noyer la playlist
/// (dossier entier passé par erreur, script fou). IINA ouvre
/// ce qu'on lui donne ; nous gardons les 500 premiers médias.
pub const MAX_LAUNCH_ITEMS: usize = 500;

pub const MEDIA_EXTENSIONS: &[&str] = &[
    "mkv", "mp4", "m4v", "avi", "mov", "webm", "ts", "m2ts", "mpg", "mpeg", "wmv", "flv",
    "mp3", "flac", "ogg", "oga", "m4a", "wav", "opus", "aac", "wma",
];

/// Une adresse réseau ouvrable telle quelle (http/https/rtsp/rtmp).
pub fn is_stream_url(s: &str) -> bool {
    let lower = s.trim().to_ascii_lowercase();
    ["http://", "https://", "rtsp://", "rtmp://"]
        .iter()
        .any(|p| lower.starts_with(p) && lower.len() > p.len())
}

/// Un chemin local semble être un média (extension connue).
/// Sans extension ou extension inconnue : écarté, pour ne pas
/// mettre un .txt ou un dossier dans la playlist par accident.
pub fn is_media_path(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| MEDIA_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// Trie les arguments de lancement : garde, dans l'ordre, les
/// médias locaux et les adresses réseau ; écarte les options
/// (`-…`), les vides et les doublons (première occurrence
/// gagne, comparaison insensible à la casse façon Windows).
/// Ne touche pas au disque : l'existence est vérifiée par
/// l'appelant pour les chemins locaux.
pub fn launch_items(args: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<String> = Vec::new();
    for arg in args {
        if out.len() >= MAX_LAUNCH_ITEMS {
            break;
        }
        let item = arg.trim().trim_matches('"').trim().to_string();
        // Option seulement si ce n'est pas un média : un
        // fichier nommé « -film.mkv » reste ouvrable.
        if item.is_empty()
            || (item.starts_with('-')
                && !is_media_path(std::path::Path::new(&item))
                && !is_stream_url(&item))
        {
            continue;
        }
        if !is_stream_url(&item) && !is_media_path(std::path::Path::new(&item)) {
            continue;
        }
        let key = dedup_key(&item);
        if !seen.insert(key) {
            continue;
        }
        out.push(item);
    }
    out
}

/// Clé de doublon unique, partagée lancement et file :
/// chemin local normalisé Windows (casse, / contre \),
/// URL exacte (un serveur peut distinguer /A.mkv et /a.mkv).
pub fn dedup_key(item: &str) -> String {
    if is_stream_url(item) {
        item.to_string()
    } else {
        item.to_lowercase().replace('\\', "/")
    }
}

/// Modales qui bloquent un dépôt de fichiers : déposer un
/// film pendant l'édition du rognage/delogo changeait le
/// média sous la session, puis Annuler/Échap réécrivait le
/// rognage de l'ancien film sur le nouveau. Même danger
/// sous confirmation de suppression, édition de texte,
/// adresse, inspecteur et À propos : le dépôt est refusé
/// franchement, jamais mis en file en silence. Les menus
/// ouverts ne bloquent pas (ils se ferment au dépôt).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ModalState {
    pub crop: bool,
    pub delogo: bool,
    pub delete: bool,
    pub text_edit: bool,
    pub url: bool,
    pub inspector: bool,
    pub about: bool,
}

impl ModalState {
    pub fn blocks_drop(&self) -> bool {
        self.crop || self.delogo || self.delete || self.text_edit
            || self.url || self.inspector || self.about
    }
}

/// Premier élément à jouer + reste à mettre en file, ou `None`
/// si rien d'ouvrable. Le premier gagne toujours : c'est celui
/// que l'utilisateur a désigné en premier.
pub fn split_first(items: Vec<String>) -> Option<(String, Vec<String>)> {
    let mut iter = items.into_iter();
    let first = iter.next()?;
    Some((first, iter.collect()))
}

/// Titre d'affichage d'un élément de file : nom de fichier pour
/// un chemin, adresse telle quelle pour un flux.
pub fn queue_title(item: &str) -> String {
    if is_stream_url(item) {
        // Jamais d'identifiants affichés : on ne retire le
        // userinfo que dans l'autorité (avant le premier /),
        // un @ dans le chemin ou la query reste intact.
        if let Some((scheme, rest)) = item.split_once("://") {
            let (authority, tail) = match rest.find('/') {
                Some(i) => (&rest[..i], &rest[i..]),
                None => (rest, ""),
            };
            let host = authority.rsplit('@').next().unwrap_or(authority);
            return format!("{scheme}://{host}{tail}");
        }
        return item.to_string();
    }
    PathBuf::from(item)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| item.to_string())
}

/// Extensions de sous-titres externes acceptées en dépôt
/// (mêmes que le dialogue « Ajouter un fichier »).
pub const SUBTITLE_EXTENSIONS: &[&str] = &["srt", "ass", "ssa", "vtt", "sub"];

/// Borne des sous-titres d'un même dépôt : au-delà, ce n'est
/// plus un geste d'utilisateur mais un dossier entier.
pub const MAX_DROP_SUBTITLES: usize = 20;

/// Fenêtre de regroupement d'un dépôt : winit livre un
/// événement par fichier déposé ; ceux qui arrivent dans
/// cette fenêtre forment UN dépôt façon IINA (premier joue,
/// reste en file), pas une suite de remplacements.
pub const DROP_BATCH_WINDOW_MS: u64 = 300;

/// Un chemin local semble être un sous-titre externe.
pub fn is_subtitle_path(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| SUBTITLE_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// Plan d'un dépôt regroupé : médias à ouvrir (premier joue,
/// reste en file), sous-titres à ajouter au film, et nombre
/// d'éléments écartés (ni média ni sous-titre, doublons —
/// médias dédoublonnés par `launch_items`, sous-titres ici —
/// surplus au-delà des bornes ; minimum si le budget de
/// scan d'un dossier géant a interrompu le comptage).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct DropPlan {
    pub media: Vec<String>,
    pub subtitles: Vec<String>,
    pub ignored: usize,
}

pub fn classify_dropped(items: Vec<String>) -> DropPlan {
    let total = items.len();
    let mut subtitle_candidates: Vec<String> = Vec::new();
    let mut media_candidates: Vec<String> = Vec::new();
    for item in items {
        // Guillemets puis espaces à l'intérieur des
        // guillemets : nettoyer dans les deux sens.
        let clean = item.trim().trim_matches('"').trim()
            .trim_matches('"').trim().to_string();
        if is_subtitle_path(std::path::Path::new(&clean)) {
            subtitle_candidates.push(clean);
        } else {
            media_candidates.push(clean);
        }
    }
    let media = launch_items(media_candidates);
    let mut seen: HashSet<String> = HashSet::new();
    let mut subtitles: Vec<String> = Vec::new();
    for sub in subtitle_candidates {
        if subtitles.len() >= MAX_DROP_SUBTITLES {
            break;
        }
        if seen.insert(dedup_key(&sub)) {
            subtitles.push(sub);
        }
    }
    let ignored = total.saturating_sub(media.len() + subtitles.len());
    DropPlan { media, subtitles, ignored }
}

/// Piste de sous-titre externe déjà chargée pour ce
/// fichier (comparaison Windows casse/séparateurs) :
/// redéposer le même sous-titre le resélectionne au lieu
/// d'empiler un doublon dans la liste des pistes.
pub fn existing_subtitle_id(
    existing: &[(i64, String)],
    subtitle: &str,
) -> Option<i64> {
    let key = dedup_key(subtitle);
    existing.iter()
        .find(|(_, ext)| dedup_key(ext) == key)
        .map(|(id, _)| *id)
}

/// Comparaison « naturelle » insensible à la casse : les
/// suites de chiffres se comparent en nombre (épisode 2
/// avant épisode 10), comme l'Explorateur Windows.
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let (a, b): (Vec<char>, Vec<char>) = (
        a.chars().flat_map(|c| c.to_lowercase()).collect(),
        b.chars().flat_map(|c| c.to_lowercase()).collect(),
    );
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let (mut x, mut y) = (i, j);
            while x < a.len() && a[x].is_ascii_digit() { x += 1; }
            while y < b.len() && b[y].is_ascii_digit() { y += 1; }
            // Nombre : d'abord le nombre de chiffres
            // significatifs, puis l'ordre lexicographique.
            let na: String = a[i..x].iter().collect::<String>()
                .trim_start_matches('0').to_string();
            let nb: String = b[j..y].iter().collect::<String>()
                .trim_start_matches('0').to_string();
            match na.len().cmp(&nb.len()).then_with(|| na.cmp(&nb)) {
                Ordering::Equal => { i = x; j = y; continue; }
                other => return other,
            }
        }
        match a[i].cmp(&b[j]) {
            Ordering::Equal => { i += 1; j += 1; }
            other => return other,
        }
    }
    (a.len() - i).cmp(&(b.len() - j))
}

/// Étend un élément déposé : un dossier devient ses médias
/// et sous-titres directs (pas de récursion : déposer un
/// dossier de saison ne doit pas aspirer toute la
/// bibliothèque), triés naturellement par nom, fichiers
/// cachés écartés. `budget` borne le scan TOTAL d'un dépôt
/// (plusieurs dossiers compris) pour ne pas figer
/// l'interface ; chaque entrée examinée le consomme.
/// Rend (chemins retenus, nombre écarté : non-médias du
/// dossier, cachés, sous-dossiers, surplus de budget).
/// Un fichier (ou un chemin absent) passe tel quel : le
/// tri se fait dans `classify_dropped`.
pub fn expand_dropped_path(
    path: &std::path::Path,
    budget: &mut usize,
) -> (Vec<String>, usize) {
    if !path.is_dir() {
        // Caché déposé directement : écarté aussi, même
        // contrat que dans un dossier.
        let hidden = path.file_name()
            .map(|n| n.to_string_lossy().starts_with('.'))
            .unwrap_or(false);
        if hidden {
            return (Vec::new(), 1);
        }
        return (vec![path.to_string_lossy().into_owned()], 0);
    }
    let Ok(entries) = std::fs::read_dir(path) else {
        return (Vec::new(), 1);
    };
    let mut names: Vec<(String, String)> = Vec::new();
    let mut ignored = 0usize;
    for entry in entries {
        if *budget == 0 {
            // Arrêt net : continuer à compter les entrées
            // restantes monopoliserait l'interface sur un
            // dossier gigantesque. Au moins une écartée.
            ignored += 1;
            break;
        }
        *budget -= 1;
        let Ok(entry) = entry else { ignored += 1; continue };
        let p = entry.path();
        let Some(name) = p.file_name().map(|n| n.to_string_lossy().into_owned())
        else { ignored += 1; continue };
        if name.starts_with('.') || !p.is_file() {
            ignored += 1;
            continue;
        }
        if is_media_path(&p) || is_subtitle_path(&p) {
            names.push((name, p.to_string_lossy().into_owned()));
        } else {
            ignored += 1;
        }
    }
    names.sort_by(|x, y| natural_cmp(&x.0, &y.0).then_with(|| x.1.cmp(&y.1)));
    (names.into_iter().map(|(_, p)| p).collect(), ignored)
}

/// Regroupement temporel d'un dépôt multi-fichiers.
/// Horloge injectée (millisecondes monotones) pour rester
/// testable sans fenêtre.
#[derive(Debug, Default)]
pub struct DropBatch {
    items: Vec<String>,
    last_push_ms: Option<u64>,
    dropped: usize,
}

impl DropBatch {
    pub fn push(&mut self, item: String, now_ms: u64) {
        // Borne dure : un dépôt géant ne doit pas grossir
        // sans fin pendant la fenêtre de regroupement.
        if self.items.len() < MAX_LAUNCH_ITEMS + MAX_DROP_SUBTITLES {
            self.items.push(item);
        } else {
            self.dropped += 1;
        }
        self.last_push_ms = Some(now_ms);
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn dropped_count(&self) -> usize {
        self.dropped
    }

    /// Le dépôt est mûr quand plus rien n'est arrivé depuis
    /// la fenêtre de regroupement.
    pub fn due(&self, now_ms: u64) -> bool {
        match self.last_push_ms {
            Some(last) => now_ms.saturating_sub(last) >= DROP_BATCH_WINDOW_MS,
            None => false,
        }
    }

    /// Millisecondes restantes avant maturité (0 si mûr ou vide).
    pub fn remaining_ms(&self, now_ms: u64) -> u64 {
        match self.last_push_ms {
            Some(last) => DROP_BATCH_WINDOW_MS
                .saturating_sub(now_ms.saturating_sub(last)),
            None => 0,
        }
    }

    /// Éléments regroupés + nombre abandonné au-delà de la
    /// borne (jamais silencieux : l'appelant l'ajoute aux
    /// ignorés du plan).
    pub fn take(&mut self) -> (Vec<String>, usize) {
        self.last_push_ms = None;
        (std::mem::take(&mut self.items), std::mem::take(&mut self.dropped))
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn premier_joue_reste_en_file_dans_l_ordre() {
        let items = launch_items(v(&["D:/b.mkv", "D:/a.mp4", "D:/c.mp3"]));
        let (first, rest) = split_first(items).unwrap();
        assert_eq!(first, "D:/b.mkv");
        assert_eq!(rest, v(&["D:/a.mp4", "D:/c.mp3"]));
    }

    #[test]
    fn options_vides_et_non_medias_ecartes() {
        let items = launch_items(v(&[
            "--fullscreen", "", "  ", "D:/notes.txt", "D:/dossier",
            "D:/film.MKV", "-x", "https://exemple.test/video",
        ]));
        assert_eq!(items, v(&["D:/film.MKV", "https://exemple.test/video"]));
        assert_eq!(launch_items(v(&["-film.mkv"])), v(&["-film.mkv"]));
    }

    #[test]
    fn doublons_ecartes_casse_windows() {
        let items = launch_items(v(&["D:/Film.mkv", "d:/film.MKV", "D:/autre.mkv"]));
        assert_eq!(items, v(&["D:/Film.mkv", "D:/autre.mkv"]));
        assert_eq!(launch_items(v(&["D:/Film.mkv", "D:\\film.mkv"])).len(), 1);
    }

    #[test]
    fn guillemets_et_espaces_nettoyes() {
        let items = launch_items(v(&[" \"D:/mon film.mkv\" "]));
        assert_eq!(items, v(&["D:/mon film.mkv"]));
    }

    #[test]
    fn borne_500() {
        let many: Vec<String> = (0..600).map(|i| format!("D:/f{i}.mkv")).collect();
        assert_eq!(launch_items(many).len(), MAX_LAUNCH_ITEMS);
    }

    #[test]
    fn rien_d_ouvrable() {
        assert!(split_first(launch_items(v(&["--help", "x.txt"]))).is_none());
        assert!(split_first(Vec::new()).is_none());
    }

    #[test]
    fn titres_de_file() {
        assert_eq!(queue_title("D:/films/Clayface.mkv"), "Clayface.mkv");
        assert_eq!(queue_title("https://exemple.test/v"), "https://exemple.test/v");
        assert_eq!(queue_title("https://user:secret@exemple.test/v"), "https://exemple.test/v");
        assert_eq!(queue_title("https://exemple.test/chemin@segment"), "https://exemple.test/chemin@segment");
        assert_eq!(launch_items(v(&["https://h/A.mkv", "https://h/a.mkv"])).len(), 2);
        assert_ne!(dedup_key("https://h/A.mkv"), dedup_key("https://h/a.mkv"));
        assert_eq!(dedup_key("D:/Film.mkv"), dedup_key("d:\\film.MKV"));
    }

    #[test]
    fn depot_classe_medias_sous_titres_et_reste() {
        let plan = classify_dropped(v(&[
            "D:/ep1.mkv", "D:/ep1.fr.SRT", "D:/notes.txt",
            "D:/ep2.mkv", "d:/EP1.fr.srt", "D:/ep1.mkv",
        ]));
        assert_eq!(plan.media, v(&["D:/ep1.mkv", "D:/ep2.mkv"]));
        assert_eq!(plan.subtitles, v(&["D:/ep1.fr.SRT"]));
        assert_eq!(plan.ignored, 3);
        assert!(is_subtitle_path(std::path::Path::new("x.ASS")));
        let plan = classify_dropped(v(&["\" D:/film.mkv \""]));
        assert_eq!(plan.media, v(&["D:/film.mkv"]));
        assert!(!is_subtitle_path(std::path::Path::new("x.mkv")));
    }

    #[test]
    fn depot_sous_titres_seuls_et_borne() {
        let many: Vec<String> = (0..30).map(|i| format!("D:/s{i}.srt")).collect();
        let plan = classify_dropped(many);
        assert!(plan.media.is_empty());
        assert_eq!(plan.subtitles.len(), MAX_DROP_SUBTITLES);
        assert_eq!(plan.ignored, 10);
        assert_eq!(classify_dropped(Vec::new()), DropPlan::default());
    }

    #[test]
    fn sous_titre_deja_charge_retrouve() {
        let existing = vec![(3, "D:\\subs\\Film.fr.srt".to_string())];
        assert_eq!(existing_subtitle_id(&existing, "d:/subs/film.FR.srt"), Some(3));
        assert_eq!(existing_subtitle_id(&existing, "D:/subs/autre.srt"), None);
    }

    #[test]
    fn tri_naturel_episodes() {
        use std::cmp::Ordering;
        assert_eq!(natural_cmp("Ep2.mkv", "ep10.mkv"), Ordering::Less);
        assert_eq!(natural_cmp("ep10.mkv", "Ep2.mkv"), Ordering::Greater);
        assert_eq!(natural_cmp("film.mkv", "Film.mkv"), Ordering::Equal);
        assert_eq!(natural_cmp("s01e09", "s01e10"), Ordering::Less);
        assert_eq!(natural_cmp("a", "a1"), Ordering::Less);
    }

    #[test]
    fn dossier_depose_etendu_trie_sans_recursion() {
        let dir = std::env::temp_dir().join(format!(
            "pandia-neuf-drop-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sous-dossier")).unwrap();
        for name in ["ep10.mkv", "ep2.mkv", "ep2.fr.srt", "notes.txt",
                     ".cache.mkv"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        std::fs::write(dir.join("sous-dossier/ep1.mkv"), b"x").unwrap();
        let mut budget = 5000;
        let (expanded, ignored) = expand_dropped_path(&dir, &mut budget);
        // notes.txt + .cache.mkv + sous-dossier écartés.
        assert_eq!(ignored, 3);
        let names: Vec<String> = expanded.iter()
            .map(|p| queue_title(p)).collect();
        assert_eq!(names, v(&["ep2.fr.srt", "ep2.mkv", "ep10.mkv"]));
        // Un fichier passe tel quel, même non-média.
        assert_eq!(expand_dropped_path(&dir.join("notes.txt"), &mut budget).0.len(), 1);
        // Budget global épuisé : rien retenu, tout compté écarté.
        let (none, ignored) = expand_dropped_path(&dir, &mut 0);
        assert!(none.is_empty());
        assert_eq!(ignored, 1);
        // Caché déposé directement : écarté, compté.
        let (none, ignored) =
            expand_dropped_path(&dir.join(".cache.mkv"), &mut budget);
        assert!(none.is_empty());
        assert_eq!(ignored, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn regroupement_depot_fenetre() {
        let mut batch = DropBatch::default();
        assert!(!batch.due(10_000));
        batch.push("D:/a.mkv".into(), 1_000);
        batch.push("D:/b.mkv".into(), 1_100);
        assert!(!batch.due(1_399));
        assert_eq!(batch.remaining_ms(1_200), 200);
        assert!(batch.due(1_400));
        assert_eq!(batch.take(), (v(&["D:/a.mkv", "D:/b.mkv"]), 0));
        assert!(batch.is_empty());
        assert!(!batch.due(99_999));
    }

    #[test]
    fn depot_bloque_sous_modale() {
        assert!(!ModalState::default().blocks_drop());
        for state in [
            ModalState { crop: true, ..Default::default() },
            ModalState { delogo: true, ..Default::default() },
            ModalState { delete: true, ..Default::default() },
            ModalState { text_edit: true, ..Default::default() },
            ModalState { url: true, ..Default::default() },
            ModalState { inspector: true, ..Default::default() },
            ModalState { about: true, ..Default::default() },
        ] {
            assert!(state.blocks_drop(), "{state:?}");
        }
    }
}
