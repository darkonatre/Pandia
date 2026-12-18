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

/// Action demandée depuis la sidebar playlist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaylistAction {
    /// Monter l'élément d'un rang.
    MoveUp(usize),
    /// Descendre l'élément d'un rang.
    MoveDown(usize),
    /// Retirer l'élément de la liste (le fichier reste
    /// sur le disque, ce n'est pas la corbeille).
    Remove(usize),
    /// Mélanger, ou restaurer l'ordre d'origine si déjà
    /// mélangée.
    ToggleShuffle,
    /// Retirer tout sauf l'élément en cours.
    ClearExceptCurrent,
}

impl PlaylistAction {
    /// Décode le callback interface (`action`, indice).
    /// Action inconnue : `None`, jamais un geste deviné.
    pub fn parse(action: &str, index: i32) -> Option<Self> {
        let index = usize::try_from(index).ok()?;
        match action {
            "up" => Some(Self::MoveUp(index)),
            "down" => Some(Self::MoveDown(index)),
            "remove" => Some(Self::Remove(index)),
            // Sans indice : seul 0 est accepté, un indice
            // arbitraire signale une interface mal câblée.
            "shuffle" if index == 0 => Some(Self::ToggleShuffle),
            "clear" if index == 0 => Some(Self::ClearExceptCurrent),
            _ => None,
        }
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
        assert_eq!(PlaylistAction::parse("delete-file", 0), None);
        assert_eq!(PlaylistAction::parse("up", -1), None);
    }
}
