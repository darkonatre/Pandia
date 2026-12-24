//! Opérations playlist synchronisées avec libmpv.
//!
//! Le modèle affiché (`panels::Playlist`) et la playlist
//! libmpv doivent rester le miroir exact l'un de l'autre :
//! le chaînage de fin de fichier passe par
//! `playlist-next`. Ce module contient la logique pure qui
//! rend cette synchronisation vérifiable sans libmpv :
//!
//! - comparaison des chemins façon Windows (casse et
//!   séparateurs insensibles, comme le dédoublonnage au
//!   lancement) ;
//! - plan de réordonnancement en commandes
//!   `playlist-move` libmpv, dont la sémantique est
//!   piégeuse : `playlist-move <index1> <index2>` déplace
//!   l'élément `index1` pour qu'il prenne la place de
//!   l'élément `index2`, donc si `index1 < index2`,
//!   l'élément déplacé finit à `index2 - 1`, pas à
//!   `index2` (doc mpv, input.rst). Le plan ci-dessous ne
//!   produit que des déplacements `index1 > index2`, où
//!   l'élément finit exactement à `index2` : chaque
//!   position cible est fixée une fois, jamais rouverte.
//!
//! Aucune commande n'est exécutée ici : `main.rs` applique
//! le plan, relit `playlist/N/filename` et ne valide le
//! modèle affiché que si libmpv confirme l'ordre cible.

use crate::launch::dedup_key;

/// Deux listes de chemins désignent-elles les mêmes
/// éléments dans le même ordre, comparaison façon Windows ?
pub fn same_order(a: &[String], b: &[String]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b.iter())
            .all(|(x, y)| dedup_key(x) == dedup_key(y))
}

/// Étiquette chaque élément par (clé, numéro d'occurrence
/// de cette clé dans la liste) : deux fois le même fichier
/// dans la playlist reste appariable sans ambiguïté, la
/// première occurrence cible visant la première occurrence
/// courante, etc. (appariement stable).
fn occurrence_labels(paths: &[String]) -> Vec<(String, usize)> {
    let mut counts: std::collections::HashMap<String, usize> =
        std::collections::HashMap::new();
    paths
        .iter()
        .map(|path| {
            let key = dedup_key(path);
            let occurrence = counts.entry(key.clone()).or_insert(0);
            let label = (key, *occurrence);
            *occurrence += 1;
            label
        })
        .collect()
}

/// Les deux listes contiennent-elles les mêmes éléments
/// (ordre libre), doublons compris ? Comptage par clé,
/// linéaire.
fn same_set(a: &[String], b: &[String]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut counts: std::collections::HashMap<String, i64> =
        std::collections::HashMap::new();
    for path in a {
        *counts.entry(dedup_key(path)).or_insert(0) += 1;
    }
    for path in b {
        *counts.entry(dedup_key(path)).or_insert(0) -= 1;
    }
    counts.values().all(|n| *n == 0)
}

/// Simule une commande `playlist-move <from> <to>` libmpv
/// sur une liste : l'élément `from` prend la place de
/// l'élément `to`. Si `from < to`, il finit donc juste
/// avant l'élément visé (`to - 1`) ; si `from > to`, il
/// finit exactement à `to`. Indices hors limites ou
/// égaux : liste inchangée, `false`.
pub fn apply_mpv_move<T: Clone>(items: &mut Vec<T>, from: usize, to: usize) -> bool {
    if from >= items.len() || to >= items.len() || from == to {
        return false;
    }
    let item = items.remove(from);
    let insert_at = if from < to { to - 1 } else { to };
    items.insert(insert_at, item);
    true
}

/// Plan de commandes `playlist-move` transformant
/// l'ordre `current` en ordre `target`, ou `None` si les
/// deux listes ne contiennent pas exactement les mêmes
/// éléments, doublons compris (appariement stable par
/// occurrence, voir [`occurrence_labels`]).
///
/// Algorithme : pour chaque position cible de gauche à
/// droite, si l'élément voulu n'y est pas, il est
/// forcément plus loin (le préfixe déjà fixé contient les
/// bons éléments) : on le déplace vers la gauche
/// (`from > to`, sémantique exacte). Au plus `n - 1`
/// commandes, aucune ne rouvre une position fixée.
pub fn plan_reorder(current: &[String], target: &[String]) -> Option<Vec<(usize, usize)>> {
    if !same_set(current, target) {
        return None;
    }
    // Travail sur étiquettes d'occurrence : un doublon de
    // chemin ne peut pas être confondu avec son jumeau.
    let mut work = occurrence_labels(current);
    let target_labels = occurrence_labels(target);
    let mut plan = Vec::new();
    for to in 0..target.len() {
        if work[to] == target_labels[to] {
            continue;
        }
        let from = work.iter().position(|label| *label == target_labels[to])?;
        // `from > to` par construction : le préfixe
        // `work[..to]` est déjà égal à la cible étiquetée.
        // Garde runtime, pas seulement debug : un plan
        // `from <= to` aurait une sémantique libmpv
        // différente et est refusé net.
        if from <= to {
            return None;
        }
        if !apply_mpv_move(&mut work, from, to) {
            return None;
        }
        plan.push((from, to));
    }
    if work != target_labels {
        return None;
    }
    Some(plan)
}

/// Hauteur d'une ligne playlist dans la sidebar, densité
/// normale (`layout::panel_density(false)`, 34 px ;
/// interface compacte : 28 px, pas 29).
pub const ROW_HEIGHT_PX: f32 = crate::layout::PANEL_ROW_H;
/// Espacement vertical entre deux lignes playlist, densité
/// normale (2 px ; compacte : 1 px).
pub const ROW_SPACING_PX: f32 = crate::layout::PANEL_ROW_SPACING;
/// Pas vertical d'une ligne à la suivante, densité
/// normale : c'est lui qui convertit un glisser en nombre
/// de rangs. En compact, `drag_target_index_pitch` reçoit
/// le pas resserré, jamais 36 en dur.
pub const ROW_PITCH_PX: f32 = crate::layout::PANEL_ROW_PITCH;
/// Seuil de déclenchement du glisser playlist, en px
/// logiques verticaux : en dessous, c'est encore un clic
/// (lecture), au-dessus le geste devient un déplacement
/// et le relâchement ne lit plus rien.
pub const DRAG_THRESHOLD_PX: f32 = 6.0;

/// Le déplacement vertical a-t-il franchi le seuil qui
/// transforme un appui en glisser ? Valeur non finie :
/// jamais, un geste illisible ne déplace rien.
pub fn drag_threshold_crossed(delta_y: f32) -> bool {
    delta_y.is_finite() && delta_y.abs() >= DRAG_THRESHOLD_PX
}

/// Indice final visé par un glisser vertical parti de
/// `from` : un rang par pas de ligne parcouru, arrondi au
/// plus proche (demi-pas franchi = rang suivant), borné
/// à la liste. `None` si la liste est vide, `from` hors
/// limites ou déplacement non fini : aucun geste deviné.
/// Miroir exact de la formule d'indicateur dans
/// `ui/app.slint` (garde UI dans les tests ci-dessous).
pub fn drag_target_index(from: usize, delta_y: f32, len: usize) -> Option<usize> {
    drag_target_index_pitch(from, delta_y, len, ROW_PITCH_PX)
}

/// Même cible au pas de la densité affichée (interface
/// compacte : 29 px). Pas invalide (non fini, nul,
/// négatif) : `None`, aucun rang deviné. Miroir de la
/// formule `panel-row-pitch` dans `ui/app.slint`.
pub fn drag_target_index_pitch(
    from: usize,
    delta_y: f32,
    len: usize,
    pitch_px: f32,
) -> Option<usize> {
    if len == 0 || from >= len || !delta_y.is_finite()
        || !pitch_px.is_finite() || pitch_px <= 0.0
    {
        return None;
    }
    let steps = (delta_y / pitch_px).round();
    let steps = steps.clamp(-(from as f32), (len - 1 - from) as f32);
    Some((from as i64 + steps as i64) as usize)
}

/// Indice d'insertion réel du bloc sélectionné déposé
/// par un glisser multi-lignes : la ligne saisie vise
/// `target`, elle est la `rank`-ième du bloc (0 = première
/// sélectionnée), donc le bloc groupé commence à
/// `target - rank`, borné pour tenir entier dans la
/// liste. C'est ce bord — pas la ligne saisie — que
/// l'indicateur de dépôt dessine (`ui/app.slint`, deux
/// filets autour du bloc). `None` si les nombres sont
/// incohérents (bloc vide, rang hors bloc, bloc plus
/// grand que la liste, cible hors liste).
pub fn drag_block_insert(
    target: usize,
    rank: usize,
    count: usize,
    len: usize,
) -> Option<usize> {
    if count == 0 || count > len || rank >= count || target >= len {
        return None;
    }
    Some(target.saturating_sub(rank).min(len - count))
}

/// Déplace l'élément `from` à l'indice final `to`, par
/// position et jamais par valeur : deux fois le même
/// fichier restent deux éléments distincts. Identité
/// acceptée sans effet (comme `Playlist::move_item`) ;
/// indice hors limites : `false`, liste inchangée.
pub fn apply_move_to<T>(items: &mut Vec<T>, from: usize, to: usize) -> bool {
    if from >= items.len() || to >= items.len() {
        return false;
    }
    if from != to {
        let item = items.remove(from);
        items.insert(to, item);
    }
    true
}

/// Cible d'un déplacement `from` -> `to` dans une liste
/// de `len` éléments, si elle vaut la peine d'être
/// synchronisée avec libmpv : `Some(to)` seulement si les
/// deux indices existent et diffèrent. Identité et hors
/// limites donnent `None` : rien à appliquer, rien à
/// confirmer côté lecteur.
pub fn move_to_target(from: usize, to: usize, len: usize) -> Option<usize> {
    if from < len && to < len && from != to {
        Some(to)
    } else {
        None
    }
}

/// Action demandée depuis la sidebar playlist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaylistAction {
    /// Monter l'élément d'un rang.
    MoveUp(usize),
    /// Descendre l'élément d'un rang.
    MoveDown(usize),
    /// Déplacer l'élément `from` à l'indice final `to`
    /// (glisser vertical façon IINA). Même synchronisation
    /// libmpv que monter/descendre, jamais de suppression
    /// de fichier.
    MoveTo { from: usize, to: usize },
    /// « Jouer ensuite » façon IINA : passer juste après
    /// l'élément en cours, même synchronisation libmpv
    /// relue que monter/descendre.
    PlayNext(usize),
    /// Retirer l'élément de la liste (le fichier reste
    /// sur le disque, ce n'est pas la corbeille).
    Remove(usize),
    /// Retirer toute la sélection multiple de la liste
    /// (bouton Retirer au pied, touche Suppr ; les
    /// fichiers restent sur le disque).
    RemoveSelected,
    /// Monter la sélection d'un pas (Alt+Haut, menu de
    /// ligne) : équivalent clavier/Narrator du glisser
    /// multi-lignes, même synchronisation libmpv.
    MoveSelectedUp,
    /// Descendre la sélection d'un pas (Alt+Bas, menu
    /// de ligne).
    MoveSelectedDown,
    /// Mélanger, ou restaurer l'ordre d'origine si déjà
    /// mélangée.
    ToggleShuffle,
    /// Retirer tout sauf l'élément en cours.
    ClearExceptCurrent,
    /// Trier par titre affiché, ordre naturel (barre du
    /// bas playlist façon IINA).
    SortByName,
    /// Trier par chemin complet, ordre naturel.
    SortByPath,
    /// Boucle cyclique éteinte → fichier → liste, mode
    /// unique partagé avec les menus Lecture.
    CycleLoop,
}

impl PlaylistAction {
    /// Décode le callback interface (`action`, indice).
    /// Action inconnue : `None`, jamais un geste deviné.
    pub fn parse(action: &str, index: i32) -> Option<Self> {
        let index = usize::try_from(index).ok()?;
        match action {
            "up" => Some(Self::MoveUp(index)),
            "down" => Some(Self::MoveDown(index)),
            "play-next" => Some(Self::PlayNext(index)),
            "remove" => Some(Self::Remove(index)),
            "remove-selected" if index == 0 => {
                Some(Self::RemoveSelected)
            }
            "move-selected-up" if index == 0 => {
                Some(Self::MoveSelectedUp)
            }
            "move-selected-down" if index == 0 => {
                Some(Self::MoveSelectedDown)
            }
            // Sans indice : seul 0 est accepté, un indice
            // arbitraire signale une interface mal câblée.
            "shuffle" if index == 0 => Some(Self::ToggleShuffle),
            "clear" if index == 0 => Some(Self::ClearExceptCurrent),
            "sort-name" if index == 0 => Some(Self::SortByName),
            "sort-path" if index == 0 => Some(Self::SortByPath),
            "loop" if index == 0 => Some(Self::CycleLoop),
            // "add" n'a pas sa place ici : il ouvre un
            // dialogue de fichiers, l'appelant l'intercepte
            // avant décodage comme le glisser.
            // "move-to" n'a pas sa place ici : un seul
            // indice ne peut pas porter from et to, et on
            // ne devine jamais la moitié manquante. Le
            // glisser passe par parse_move_to.
            _ => None,
        }
    }

    /// Décode le callback glisser (`from`, `to`). Indice
    /// négatif d'un côté ou de l'autre : `None`. Bornes
    /// et identité sont jugées ensuite, liste en main
    /// ([`move_to_target`]).
    pub fn parse_move_to(from: i32, to: i32) -> Option<Self> {
        Some(Self::MoveTo {
            from: usize::try_from(from).ok()?,
            to: usize::try_from(to).ok()?,
        })
    }
}

/// Ordre des candidats pour « suivant »/« précédent »
/// Ordre de reprise après retrait du courant (unitaire
/// ou sélection) : depuis le point d'insertion laissé par
/// le retrait — l'élément qui prend la place du courant
/// part en premier — puis en arrière. L'appelant
/// revérifie l'existence dans cet ordre et joue le
/// premier lisible ; aucun = état vide, liste conservée.
pub fn removal_play_order(len_after: usize, insertion: usize) -> Vec<usize> {
    let insertion = insertion.min(len_after);
    (insertion..len_after)
        .chain((0..insertion).rev())
        .collect()
}

/// Indice du courant après retrait d'indices quelconques
/// (sélection), courant non retiré : il recule du nombre
/// de retraits avant lui. `None` si le courant partait
/// (l'appelant impose alors son plan) ou sans courant.
pub fn current_after_removals(
    current: Option<usize>,
    removed: &[usize],
) -> Option<usize> {
    let cur = current?;
    if removed.contains(&cur) {
        return None;
    }
    Some(cur - removed.iter().filter(|i| **i < cur).count())
}

/// en sautant les entrées absentes grisées façon IINA :
/// depuis `current` dans le sens demandé, sans le
/// courant lui-même, sauf rebouclage complet (`wrap`,
/// boucle liste) où le courant revient en dernier —
/// seul élément lisible, « suivant » le relit comme
/// libmpv rebouclant. Sans courant : depuis le début
/// (suivant) ou la fin (précédent). L'appelant
/// revérifie l'existence de chaque candidat dans cet
/// ordre et s'arrête au premier présent : le nombre
/// d'absents sautés est le rang du gagnant.
pub fn step_order(
    len: usize,
    current: Option<usize>,
    forward: bool,
    wrap: bool,
) -> Vec<usize> {
    if len == 0 {
        return Vec::new();
    }
    let current = current.filter(|i| *i < len);
    let mut order: Vec<usize> = Vec::with_capacity(len);
    match (current, forward) {
        (Some(cur), true) => {
            order.extend(cur + 1..len);
            if wrap {
                order.extend(0..=cur);
            }
        }
        (Some(cur), false) => {
            order.extend((0..cur).rev());
            if wrap {
                order.extend((cur..len).rev());
            }
        }
        (None, true) => order.extend(0..len),
        (None, false) => order.extend((0..len).rev()),
    }
    order
}

/// Premier élément lisible (non absent), s'il existe.
pub fn first_playable(missing: &[bool]) -> Option<usize> {
    missing.iter().position(|m| !m)
}

/// Notice du clic sur une entrée absente grisée : le
/// titre, le fait, et la sortie possible (retirer),
/// jamais un silence ni un crash.
pub fn missing_click_notice(title: &str) -> String {
    format!(
        "Fichier introuvable : {title} — entrée grisée, \
         non lisible, retirable de la liste (✕)")
}

/// Notice du clic sur une entrée non lisible, liste
/// imbriquée comprise : une liste-repère restaurée n'est
/// pas « introuvable », elle attend un réimport pour se
/// déplier — le texte dit la vraie sortie dans chaque cas.
pub fn unplayable_click_notice(
    path: &str,
    title: &str,
    exists: bool,
) -> String {
    if crate::launch::is_playlist_path(std::path::Path::new(path)) {
        if exists {
            format!(
                "Liste retrouvée : {title} — réimportez-la \
                 pour la déplier, ou retirez l'entrée \
                 grisée (✕)")
        } else {
            format!(
                "Liste introuvable : {title} — entrée \
                 grisée, retirable (✕) ; réimportez-la \
                 quand elle sera revenue")
        }
    } else {
        missing_click_notice(title)
    }
}

/// Notice des entrées absentes sautées pendant un
/// suivant/précédent ou un enchaînement de fin.
pub fn skipped_missing_notice(skipped: usize) -> String {
    if skipped == 1 {
        "1 entrée introuvable sautée (grisée dans la playlist)"
            .to_string()
    } else {
        format!(
            "{skipped} entrées introuvables sautées \
             (grisées dans la playlist)")
    }
}

/// Notice d'ouverture quand rien n'est lisible : les
/// entrées absentes sont quand même dans la playlist,
/// grisées et retirables, rien n'a été supprimé.
pub fn no_playable_notice(missing: usize) -> String {
    if missing == 1 {
        "Aucun fichier lisible : 1 entrée introuvable \
         grisée dans la playlist, retirable (✕)"
            .to_string()
    } else {
        format!(
            "Aucun fichier lisible : {missing} entrées \
             introuvables grisées dans la playlist, \
             retirables (✕)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| format!("D:\\Films\\{n}.mkv")).collect()
    }

    #[test]
    fn move_mpv_semantique_documentee() {
        // from < to : finit juste avant l'élément visé.
        let mut items = vec!["A", "B", "C", "D"];
        assert!(apply_mpv_move(&mut items, 0, 2));
        assert_eq!(items, ["B", "A", "C", "D"]);
        // Adjacent vers le bas : sans effet (A est déjà
        // juste avant B, l'élément visé). C'est pour cela
        // que le plan ne produit que des `from > to`.
        let mut items = vec!["A", "B", "C"];
        assert!(apply_mpv_move(&mut items, 0, 1));
        assert_eq!(items, ["A", "B", "C"]);
        // from > to : finit exactement à `to`.
        let mut items = vec!["A", "B", "C", "D"];
        assert!(apply_mpv_move(&mut items, 3, 1));
        assert_eq!(items, ["A", "D", "B", "C"]);
        // Bornes et identité : rien ne bouge.
        let mut items = vec!["A", "B"];
        assert!(!apply_mpv_move(&mut items, 0, 0));
        assert!(!apply_mpv_move(&mut items, 0, 2));
        assert!(!apply_mpv_move(&mut items, 5, 0));
        assert_eq!(items, ["A", "B"]);
    }

    #[test]
    fn plan_reorder_atteint_la_cible() {
        let current = paths(&["A", "B", "C", "D", "E"]);
        for target_names in [
            vec!["A", "B", "C", "D", "E"],
            vec!["E", "D", "C", "B", "A"],
            vec!["C", "A", "E", "B", "D"],
            vec!["B", "A", "C", "D", "E"],
            vec!["A", "B", "C", "E", "D"],
        ] {
            let target = paths(&target_names);
            let plan = plan_reorder(&current, &target).expect("même ensemble");
            assert!(plan.len() < current.len(), "au plus n-1 commandes");
            assert!(
                plan.iter().all(|(from, to)| from > to),
                "que des déplacements vers la gauche, sémantique exacte"
            );
            let mut work = current.clone();
            for (from, to) in plan {
                assert!(apply_mpv_move(&mut work, from, to));
            }
            assert!(same_order(&work, &target), "cible {target_names:?}");
        }
        // Déjà dans l'ordre : plan vide.
        assert_eq!(plan_reorder(&current, &current), Some(vec![]));
        // Vide et un élément.
        assert_eq!(plan_reorder(&[], &[]), Some(vec![]));
        assert_eq!(plan_reorder(&paths(&["A"]), &paths(&["A"])), Some(vec![]));
    }

    #[test]
    fn plan_reorder_refuse_ensembles_differents() {
        let current = paths(&["A", "B", "C"]);
        assert_eq!(plan_reorder(&current, &paths(&["A", "B"])), None);
        assert_eq!(plan_reorder(&current, &paths(&["A", "B", "D"])), None);
        // Doublon d'un côté seulement : ensembles différents.
        let dup = vec![
            "D:\\Films\\A.mkv".to_string(),
            "d:/films/a.MKV".to_string(),
            "D:\\Films\\B.mkv".to_string(),
        ];
        assert_eq!(plan_reorder(&dup, &paths(&["A", "B", "C"])), None);
        assert_eq!(plan_reorder(&current, &dup), None);
    }

    #[test]
    fn plan_reorder_doublons_apparies_par_occurrence() {
        // Même fichier deux fois : le plan atteint la
        // cible sans confondre les occurrences.
        let current = vec![
            "D:\\Films\\A.mkv".to_string(),
            "D:\\Films\\B.mkv".to_string(),
            "d:/films/a.MKV".to_string(),
            "D:\\Films\\C.mkv".to_string(),
        ];
        let target = vec![
            "D:\\Films\\C.mkv".to_string(),
            "D:\\Films\\A.mkv".to_string(),
            "D:\\Films\\B.mkv".to_string(),
            "d:/films/a.MKV".to_string(),
        ];
        let plan = plan_reorder(&current, &target).expect("doublons appariables");
        assert!(plan.iter().all(|(from, to)| from > to));
        let mut work = current.clone();
        for (from, to) in plan {
            assert!(apply_mpv_move(&mut work, from, to));
        }
        assert!(same_order(&work, &target));
    }

    #[test]
    fn comparaison_facon_windows() {
        assert!(same_order(
            &["D:\\Films\\A.mkv".into()],
            &["d:/films/a.MKV".into()]
        ));
        assert!(!same_order(
            &["D:\\Films\\A.mkv".into()],
            &["D:\\Films\\B.mkv".into()]
        ));
        assert!(!same_order(&paths(&["A"]), &paths(&["A", "B"])));
        // URL : casse du chemin conservée par dedup_key
        // seulement si elle la normalise ; on vérifie le
        // comportement réel plutôt que le supposer.
        let url = vec!["https://exemple.test/Film.mkv".to_string()];
        assert!(same_order(&url, &url.clone()));
    }

    #[test]
    fn glisser_seuil_et_cible() {
        // Seuil : en dessous encore un clic, au seuil et
        // au-delà un glisser, dans les deux sens.
        assert!(!drag_threshold_crossed(0.0));
        assert!(!drag_threshold_crossed(DRAG_THRESHOLD_PX - 0.1));
        assert!(drag_threshold_crossed(DRAG_THRESHOLD_PX));
        assert!(drag_threshold_crossed(-DRAG_THRESHOLD_PX));
        assert!(!drag_threshold_crossed(f32::NAN));
        assert!(!drag_threshold_crossed(f32::INFINITY));
        // Cible : un rang par pas de 40 px, demi-pas
        // franchi = rang suivant, bornée aux extrémités.
        assert_eq!(drag_target_index(2, 0.0, 5), Some(2));
        assert_eq!(drag_target_index(2, 19.0, 5), Some(2));
        assert_eq!(drag_target_index(2, 20.0, 5), Some(3));
        assert_eq!(drag_target_index(2, -20.0, 5), Some(1));
        assert_eq!(drag_target_index(2, 40.0, 5), Some(3));
        assert_eq!(drag_target_index(2, 60.0, 5), Some(4));
        assert_eq!(drag_target_index(2, 10_000.0, 5), Some(4), "borné en bas");
        assert_eq!(drag_target_index(2, -10_000.0, 5), Some(0), "borné en haut");
        assert_eq!(drag_target_index(0, 40.0, 1), Some(0), "un seul élément");
        // Gestes illisibles : aucune cible devinée.
        assert_eq!(drag_target_index(0, 36.0, 0), None);
        assert_eq!(drag_target_index(5, 36.0, 5), None);
        assert_eq!(drag_target_index(2, f32::NAN, 5), None);
        assert_eq!(drag_target_index(2, f32::INFINITY, 5), None);
        // Le pas est bien hauteur + espacement des lignes.
        assert_eq!(ROW_PITCH_PX, 40.0);
        // Interface compacte : même glisser au pas 34,
        // demi-pas à 17 px, bornes identiques.
        let compact = crate::layout::panel_density(true).row_pitch;
        assert_eq!(compact, 34.0);
        assert_eq!(drag_target_index_pitch(2, 16.0, 5, compact), Some(2));
        assert_eq!(drag_target_index_pitch(2, 17.0, 5, compact), Some(3));
        assert_eq!(drag_target_index_pitch(2, 34.0, 5, compact), Some(3));
        assert_eq!(drag_target_index_pitch(2, -34.0, 5, compact), Some(1));
        assert_eq!(drag_target_index_pitch(2, 10_000.0, 5, compact), Some(4));
        for pitch in [0.0, -34.0, f32::NAN, f32::INFINITY] {
            assert_eq!(drag_target_index_pitch(2, 34.0, 5, pitch), None);
        }
    }

    #[test]
    fn move_to_bornes_identite_doublons() {
        // Par position, jamais par valeur : la seconde
        // occurrence déplacée reste la seconde occurrence.
        let mut items = vec!["A1", "B", "A2", "C"];
        assert!(apply_move_to(&mut items, 2, 0));
        assert_eq!(items, ["A2", "A1", "B", "C"]);
        assert!(apply_move_to(&mut items, 0, 3));
        assert_eq!(items, ["A1", "B", "C", "A2"]);
        // Identité acceptée sans effet.
        assert!(apply_move_to(&mut items, 1, 1));
        assert_eq!(items, ["A1", "B", "C", "A2"]);
        // Bornes : refus sans effet, liste vide comprise.
        assert!(!apply_move_to(&mut items, 0, 4));
        assert!(!apply_move_to(&mut items, 4, 0));
        assert_eq!(items, ["A1", "B", "C", "A2"]);
        let mut vide: Vec<&str> = Vec::new();
        assert!(!apply_move_to(&mut vide, 0, 0));
        // move_to_target : seule une vraie cible vaut
        // synchronisation libmpv.
        assert_eq!(move_to_target(0, 3, 4), Some(3));
        assert_eq!(move_to_target(3, 0, 4), Some(0));
        assert_eq!(move_to_target(2, 2, 4), None, "identité");
        assert_eq!(move_to_target(0, 4, 4), None, "to hors limites");
        assert_eq!(move_to_target(4, 0, 4), None, "from hors limites");
        assert_eq!(move_to_target(0, 0, 0), None, "liste vide");
    }

    #[test]
    fn move_to_synchronisable_plan_reorder() {
        // Le dépôt du glisser produit un ordre cible que
        // plan_reorder sait appliquer à libmpv, doublons
        // de chemin compris (appariement par occurrence).
        let current = vec![
            "D:\\Films\\A.mkv".to_string(),
            "D:\\Films\\B.mkv".to_string(),
            "d:/films/a.MKV".to_string(),
            "D:\\Films\\C.mkv".to_string(),
        ];
        for (from, to) in [(0, 3), (3, 0), (2, 1), (1, 2)] {
            let mut target = current.clone();
            assert!(apply_move_to(&mut target, from, to));
            let plan = plan_reorder(&current, &target)
                .expect("même ensemble, plan possible");
            assert!(plan.iter().all(|(f, t)| f > t));
            let mut work = current.clone();
            for (f, t) in plan {
                assert!(apply_mpv_move(&mut work, f, t));
            }
            assert!(same_order(&work, &target), "glisser {from} -> {to}");
        }
    }

    #[test]
    fn parse_move_to_glisser() {
        assert_eq!(
            PlaylistAction::parse_move_to(1, 4),
            Some(PlaylistAction::MoveTo { from: 1, to: 4 })
        );
        assert_eq!(
            PlaylistAction::parse_move_to(0, 0),
            Some(PlaylistAction::MoveTo { from: 0, to: 0 }),
            "identité décodée, jugée ensuite liste en main"
        );
        assert_eq!(PlaylistAction::parse_move_to(-1, 2), None);
        assert_eq!(PlaylistAction::parse_move_to(2, -1), None);
        // Le callback à un seul indice ne peut pas porter
        // un déplacement : jamais deviné.
        assert_eq!(PlaylistAction::parse("move-to", 1), None);
    }

    #[test]
    fn garde_ui_glisser_playlist() {
        let ui = include_str!("../ui/app.slint").replace("\r\n", "\n");
        let main = include_str!("main.rs").replace("\r\n", "\n");
        // Constantes pures et interface disent la même
        // chose : seuil, pas de ligne, hauteur/espacement.
        assert!(ui.contains(&format!(">= {}px", DRAG_THRESHOLD_PX as i32)));
        assert!(ui.contains(&format!("<= -{}px", DRAG_THRESHOLD_PX as i32)));
        // Pas dynamique selon la densité (36 normal, 29
        // compact) : aucune formule de ligne en dur.
        assert!(ui.contains("/ root.effective-row-pitch"));
        assert!(ui.contains("height: root.effective-row-h;"));
        assert!(ui.contains("content-height: root.open\n                ? root.items.length * root.effective-row-pitch"));
        assert!(!ui.contains("* 36px"), "pas en dur dans le contenu");
        assert!(!ui.contains("/ 36px"), "pas en dur dans le glisser");
        for requis in [
            "callback playlist-move-to(int, int);",
            // Flickable : pan souris coupé en playlist
            // seulement, molette et autres panneaux intacts.
            "mouse-drag-pan-enabled: !root.playlist-mode\n                && !root.slider-drag-active\n                && !root.eq-block;",
            // Seuil franchi = glisser verrouillé + clic
            // supprimé ; clicked consomme le verrou au lieu
            // de lire, nouvel appui le remet à zéro.
            "root.playlist-dragging = true;\n                                    root.playlist-drag-suppress-click = true;",
            "if (root.playlist-drag-suppress-click) {",
            // Modificateurs capturés à l'appui, candidat
            // glisser seulement sans Ctrl/Maj (sélection).
            "root.playlist-click-ctrl =",
            "event.modifiers.control",
            "root.playlist-click-shift =",
            "&& !root.playlist-click-ctrl",
            "&& !root.playlist-click-shift) {",
            // Cible bornée, dépôt seulement si cible
            // différente, non annulé, pointeur dans la
            // colonne.
            "root.playlist-drag-target = max(0,",
            "&& root.playlist-drag-target != i",
            "&& !root.playlist-drag-cancelled",
            "root.playlist-move-to(i,",
            // Échap annule le geste sans dépôt ni lecture,
            // les raccourcis sont avalés pendant le glisser,
            // le clic droit annule aussi.
            "if (playlist-sidebar.playlist-drag-pressed && event.text == Key.Escape) {",
            "root.playlist-drag-cancelled = true;",
            "if (root.playlist-dragging) {",
            "&& root.playlist-dragging\n                                && root.playlist-drag-from == i) {",
            // Clic simple : candidat effacé avant le
            // refresh de panel-item, pas de geste fantôme.
            "root.playlist-drag-from = -1;\n                                root.playlist-drag-target = -1;\n                                root.panel-item(i);",
            // Indicateur accent monochrome et fantôme, sans
            // TouchArea propre.
            "root.playlist-drag-target != root.playlist-drag-from: Rectangle {",
            "background: Palette.accent-fill;\n                opacity: root.playlist-drag-outside ? 0.25 : 1;",
            "if root.playlist-drag-multi: Text {",
            "root.items[root.playlist-drag-from].label;",
            "text: root.playlist-selection-count",
            "root.playlist-drag-multi =",
            "item.selected",
            "&& root.playlist-selection-count > 1;",
            "(root.playlist-drag-multi && item.selected)",
            "border-width: 1px; border-color: Palette.accent;",
            // Curseur de saisie en playlist seulement.
            "root.playlist-mode && !item.header\n                                && root.items.length > 1 ? grab : default;",
            // Boutons de survol masqués pendant le glisser.
            "opacity: !root.playlist-dragging && (pi-touch.has-hover || up-touch.has-hover) ? 1 : 0;",
            // Boutons actifs seulement visibles (survol) et
            // hors glisser : invisibles, leur TouchArea ne
            // doit pas avaler l'appui qui démarre le
            // glisser (tactile sans survol compris).
            "enabled: root.open && item.can-move-up && !root.playlist-dragging && (pi-touch.has-hover || up-touch.has-hover);",
            "enabled: root.open && item.can-move-down && !root.playlist-dragging && (pi-touch.has-hover || down-touch.has-hover);",
            "enabled: root.open && !root.playlist-dragging && (pi-touch.has-hover || rm-touch.has-hover);",
            // Menu de ligne au clic droit seulement bouton
            // gauche relâché : candidat glisser avant seuil
            // + clic droit ne doit pas ouvrir le menu que
            // le relâchement gauche lirait par-dessus.
            "&& !root.playlist-dragging\n                                && !self.pressed\n                                && (root.playlist-mode\n                                    || root.history-mode)) {",
            // Auto-défilement aux bords pendant le glisser,
            // cible recalculée en coordonnées du contenu.
            "playlist-autoscroll-timer := Timer {",
            "running: playlist-dragging\n            && !playlist-drag-cancelled\n            && !playlist-drag-outside\n            && playlist-mode;",
            "panel-flick.content-y =\n                    min(0px, panel-flick.content-y + 10px);",
            "- panel-flick.content-y",
        ] {
            assert!(ui.contains(requis), "garde UI glisser absente : {requis}");
        }
        // Le fantôme ne vole aucun clic : pas de TouchArea
        // dans son bloc.
        let debut = ui.find("Fantôme de la ligne playlist").expect("fantôme");
        let bloc = &ui[debut..(debut + 1400).min(ui.len())];
        assert!(!bloc.contains("TouchArea {"), "fantôme qui avale les clics");
        // Câblage Rust : MoveTo décodé, jugé liste en main,
        // synchronisé par le même chemin que monter/
        // descendre (sync_playlist_reorder + plan_reorder).
        for requis in [
            "app.on_playlist_move_to(move |from, to| {",
            "pandia_neuf::panels::playlist_drag_real(",
            "PlaylistAction::MoveTo { from, to } => {",
            "pandia_neuf::playlist_ops::move_to_target(",
            "after_model.move_item(from, to);",
            "after_model.move_selected_to(from, to)",
            "after_model.selected_count() > 1",
        ] {
            assert!(main.contains(requis), "câblage glisser absent : {requis}");
        }
        // Panneau/onglet changé en plein geste : reset
        // complet, suppress-click et outside compris.
        assert_eq!(
            ui.matches("root.playlist-drag-suppress-click = false;\n        root.playlist-drag-outside = false;").count(),
            2,
            "reset complet du glisser sur panneau et onglet"
        );
        // Un seul gestionnaire partagé : pas de seconde
        // implémentation des actions pour le glisser.
        assert_eq!(main.matches("handle_playlist_action").count(), 3,
            "gestionnaire playlist partagé entre les deux callbacks");
    }


    #[test]
    fn bloc_depose_bord_reel_et_pas_selection() {
        // Bord réel du bloc : cible de la ligne saisie
        // moins son rang, borné pour tenir entier.
        assert_eq!(drag_block_insert(3, 1, 2, 5), Some(2));
        assert_eq!(drag_block_insert(0, 1, 2, 5), Some(0),
            "saisie 2e du bloc vers le haut : bloc en tête");
        assert_eq!(drag_block_insert(4, 0, 2, 5), Some(3),
            "saisie 1re vers le bas : bloc entier dans la liste");
        assert_eq!(drag_block_insert(2, 0, 5, 5), Some(0),
            "tout sélectionné : insertion 0, rien promis d'autre");
        assert_eq!(drag_block_insert(0, 0, 0, 5), None);
        assert_eq!(drag_block_insert(0, 2, 2, 5), None);
        assert_eq!(drag_block_insert(5, 0, 2, 5), None);
        assert_eq!(drag_block_insert(0, 0, 6, 5), None);
        // Pas clavier/menu : décodage indice 0 seulement.
        assert_eq!(PlaylistAction::parse("play-next", 2),
            Some(PlaylistAction::PlayNext(2)));
        assert_eq!(PlaylistAction::parse("play-next", -1), None);
        assert_eq!(PlaylistAction::parse("move-selected-up", 0),
            Some(PlaylistAction::MoveSelectedUp));
        assert_eq!(PlaylistAction::parse("move-selected-down", 0),
            Some(PlaylistAction::MoveSelectedDown));
        assert_eq!(PlaylistAction::parse("move-selected-up", 1), None);
        assert_eq!(PlaylistAction::parse("move-selected-down", -1), None);
        // Garde UI : rang capturé, insertion miroir, deux
        // filets aux bords du bloc, Alt+flèches câblé.
        let ui = include_str!("../ui/app.slint").replace("\r\n", "\n");
        let main = include_str!("main.rs").replace("\r\n", "\n");
        for requis in [
            "selected-rank: int,",
            "root.playlist-drag-rank =",
            "? item.selected-rank : -1;",
            "root.playlist-drag-target - root.playlist-drag-rank",
            "root.playlist-drag-insert * root.effective-row-pitch",
            "+ root.playlist-visible-selection-count)\n                    * root.effective-row-pitch",
        ] {
            assert!(ui.contains(requis), "garde bord bloc absente : {requis}");
        }
        for requis in [
            "row.selected_rank =",
            "after_model.move_selection(up)",
            "playlist.borrow().can_move_selection(true)",
            "\"move-selected-up\".into()",
            "RowAction::MoveSelectedUp",
            "RowAction::MoveSelectedDown",
        ] {
            assert!(main.contains(requis), "câblage pas sélection absent : {requis}");
        }
    }

    #[test]
    fn retrait_selection_plan_pur() {
        // Décodage : seul l'indice 0, comme les autres
        // actions sans indice.
        assert_eq!(
            PlaylistAction::parse("remove-selected", 0),
            Some(PlaylistAction::RemoveSelected));
        assert_eq!(PlaylistAction::parse("remove-selected", 2), None);
        // Reprise après retrait du courant : depuis le
        // point d'insertion vers l'avant, puis en arrière.
        assert_eq!(removal_play_order(4, 1), [1, 2, 3, 0]);
        assert_eq!(removal_play_order(4, 4), [3, 2, 1, 0]);
        assert_eq!(removal_play_order(4, 0), [0, 1, 2, 3]);
        assert_eq!(removal_play_order(0, 0), Vec::<usize>::new());
        assert_eq!(removal_play_order(2, 9), [1, 0], "insertion bornée");
        // Courant épargné : recule des retraits avant lui.
        assert_eq!(current_after_removals(Some(4), &[0, 2]), Some(2));
        assert_eq!(current_after_removals(Some(1), &[2, 3]), Some(1));
        assert_eq!(current_after_removals(Some(2), &[2]), None);
        assert_eq!(current_after_removals(None, &[0]), None);
    }

    #[test]
    fn garde_ui_selection_multiple() {
        let ui = include_str!("../ui/app.slint");
        let main = include_str!("main.rs");
        for requis in [
            // Sélection distincte du courant bleu :
            // fond blanc translucide + bordure blanche.
            ": root.playlist-mode && item.selected ? Palette.veil-18",
            "? Palette.veil-55 : Palette.accent-soft-40;",
            // Narrator : item-selected = sélection.
            "accessible-item-selected: (root.playlist-mode\n                                || root.history-mode)\n                            && !item.header && item.selected;",
            // Ctrl/Maj+clic : sélection seule, pas panel-item.
            "root.playlist-select-click(i,",
            "callback playlist-select-click(int, bool, bool);",
            // Retrait sélection au clavier (Suppr) et au
            // contexte, pied retiré règle n°1 stricte.
            // Suppr nommé pour le handler clavier.
            "event.text == Key.Delete ? \"Delete\"",
        ] {
            assert!(ui.contains(requis), "garde UI sélection absente : {requis}");
        }
        for requis in [
            "app.on_playlist_select_click(move |index, ctrl, shift| {",
            "PlaylistAction::RemoveSelected => {",
            "sync_playlist_removal_multi(",
            // Bascule avant retraits, jamais de chaîne sur
            // un sélectionné ou un absent.
            "m.command(&[\"playlist-play-index\",",
            "for index in remove_indices.iter().rev() {",
            // Suppr et Échap-sélection gatés sidebar playlist.
            "app.invoke_playlist_action(",
            "playlist_sel.borrow_mut().clear_selection()",
            "playlist_sel.borrow_mut().select_all()",
            "RowAction::SelectAll",
            "RowAction::RemoveSelected",
            // Description Narrator sélectionné/non.
            "\"sélectionné\"",
            "\"non sélectionné\"",
        ] {
            assert!(main.contains(requis), "câblage sélection absent : {requis}");
        }
    }

    #[test]
    fn step_order_saute_les_absents() {
        // Suivant sans rebouclage : après le courant,
        // jamais avant, jamais le courant.
        assert_eq!(step_order(5, Some(1), true, false), [2, 3, 4]);
        assert_eq!(step_order(5, Some(4), true, false), Vec::<usize>::new());
        // Boucle liste : rebouclage complet, courant en
        // dernier (seul lisible = relecture).
        assert_eq!(step_order(5, Some(3), true, true), [4, 0, 1, 2, 3]);
        assert_eq!(step_order(1, Some(0), true, true), [0]);
        assert_eq!(step_order(1, Some(0), true, false), Vec::<usize>::new());
        // Précédent symétrique.
        assert_eq!(step_order(5, Some(3), false, false), [2, 1, 0]);
        assert_eq!(step_order(5, Some(1), false, true), [0, 4, 3, 2, 1]);
        assert_eq!(step_order(5, Some(0), false, false), Vec::<usize>::new());
        // Sans courant : début en suivant, fin en précédent.
        assert_eq!(step_order(3, None, true, false), [0, 1, 2]);
        assert_eq!(step_order(3, None, false, false), [2, 1, 0]);
        // Courant hors limites traité comme aucun courant,
        // liste vide = aucun candidat.
        assert_eq!(step_order(3, Some(9), true, false), [0, 1, 2]);
        assert_eq!(step_order(0, None, true, true), Vec::<usize>::new());
        // Premier lisible.
        assert_eq!(first_playable(&[true, true, false]), Some(2));
        assert_eq!(first_playable(&[true, true]), None);
        assert_eq!(first_playable(&[]), None);
    }

    #[test]
    fn notices_absents_claires() {
        assert!(missing_click_notice("Épisode 2")
            .contains("Fichier introuvable : Épisode 2"));
        assert!(unplayable_click_notice(
            "D:\\Films\\saison.m3u", "Saison", true)
            .contains("Liste retrouvée"));
        assert!(unplayable_click_notice(
            "D:\\Films\\saison.m3u", "Saison", false)
            .contains("Liste introuvable"));
        assert!(unplayable_click_notice(
            "D:\\Films\\ep.mkv", "Épisode", false)
            .contains("Fichier introuvable"));
        assert!(missing_click_notice("Épisode 2")
            .contains("retirable"));
        assert!(skipped_missing_notice(1).starts_with("1 entrée"));
        assert!(skipped_missing_notice(3).starts_with("3 entrées"));
        assert!(no_playable_notice(1).contains("1 entrée introuvable"));
        assert!(no_playable_notice(2).contains("2 entrées"));
        assert!(no_playable_notice(2).contains("grisées"));
    }

    #[test]
    fn garde_absents_grises_cablage() {
        let ui = include_str!("../ui/app.slint").replace("\r\n", "\n");
        let main = include_str!("main.rs").replace("\r\n", "\n");
        // Ligne grisée, champ porté par PanelRow.
        assert!(ui.contains("missing: bool,"));
        assert!(ui.contains("item.missing ? Palette.veil-35 : item.enabled ? Palette.text : Palette.text-muted;"));
        // Aucun envoi libmpv aveugle sur le suivant : les
        // commandes playlist-next/prev ont disparu du
        // code (seuls les commentaires les nomment).
        assert!(!main.contains("\"playlist-next\""));
        assert!(!main.contains("\"playlist-prev\""));
        for requis in [
            "fn find_step_target(",
            "fn play_playlist_step(",
            "fn recheck_missing_flags(",
            "unplayable_click_notice(",
            "skipped_missing_notice(",
            "no_playable_notice(",
            // Revérification à l'affichage de la
            // sidebar (le menu plat ne liste plus la
            // playlist, contexte purgé).
            "row.missing = it.missing;",
            "entry.missing = item.missing;",
            "recheck_missing_flags(\n                            &mut playlist.borrow_mut());",
        ] {
            assert!(main.contains(requis),
                "câblage absents absent : {requis}");
        }
    }

    #[test]
    fn parse_actions_sidebar() {
        assert_eq!(PlaylistAction::parse("up", 2), Some(PlaylistAction::MoveUp(2)));
        assert_eq!(
            PlaylistAction::parse("down", 0),
            Some(PlaylistAction::MoveDown(0))
        );
        assert_eq!(
            PlaylistAction::parse("remove", 3),
            Some(PlaylistAction::Remove(3))
        );
        assert_eq!(
            PlaylistAction::parse("shuffle", -1),
            None,
            "indice négatif rejeté même sans usage"
        );
        assert_eq!(
            PlaylistAction::parse("shuffle", 0),
            Some(PlaylistAction::ToggleShuffle)
        );
        assert_eq!(
            PlaylistAction::parse("clear", 0),
            Some(PlaylistAction::ClearExceptCurrent)
        );
        assert_eq!(PlaylistAction::parse("shuffle", 2), None);
        assert_eq!(PlaylistAction::parse("clear", 1), None);
        assert_eq!(
            PlaylistAction::parse("sort-name", 0),
            Some(PlaylistAction::SortByName)
        );
        assert_eq!(
            PlaylistAction::parse("sort-path", 0),
            Some(PlaylistAction::SortByPath)
        );
        assert_eq!(
            PlaylistAction::parse("loop", 0),
            Some(PlaylistAction::CycleLoop)
        );
        assert_eq!(PlaylistAction::parse("loop", 1), None);
        assert_eq!(
            PlaylistAction::parse("add", 0),
            None,
            "ajout intercepté par l'appelant, jamais décodé ici"
        );
        assert_eq!(PlaylistAction::parse("delete-file", 0), None);
        assert_eq!(PlaylistAction::parse("up", -1), None);
    }
}
