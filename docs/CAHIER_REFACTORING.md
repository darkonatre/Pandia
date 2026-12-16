# Cahier des charges — Refactoring Pandia

Demandé par Redouane le 16 décembre 2026, après validation de la 0.4.3
chez lui. Principe, dans ses mots : coder étape par étape, prendre
régulièrement du recul, réorganiser sans modifier ce que le programme
fait. Identifier les responsabilités, déplacer au bon endroit,
supprimer les répétitions, vérifier que l'architecture reste cohérente.

## Règles non négociables

- Aucune fonction, aucun design, aucun comportement changé.
- Un fichier = un rôle ; remplacer, pas empiler ; léger, RAM faible.
- Refactoring mécanique : déplacement pur ou déduplication évidente,
  tests verts avant et après (base 0.4.3 : 71 tests passés, 2 ignorés
  Windows/DLL).
- Crate unique (pas de workspace multi-crates), modèle
  `Rc<RefCell>` + channels inchangé, aucun nouvel outil/dépendance.
- Ne pas toucher : handshake/Job Object/rollback de `update.rs`, FFI
  libmpv et ordre de destruction, timings UI validés, formats persistés
  (JSON, clés de cache, `path_key`), emprunts `RefCell` calibrés.
- Push GitHub seulement après accord explicite, test réel chez Redouane.

## Audit 0.4.3 (avant)

| Fichier | Lignes | Rôle réel |
|---|---|---|
| `rust/src/main.rs` | 2 478 | Orchestration UI ; `main()` seul = 1 927 lignes, ~30 closures |
| `rust/src/update.rs` | 1 902 | Mise à jour complète, autonome, zone à risque |
| `rust/src/library.rs` | 1 623 | Scan, persistance, affiches locales/intégrées |
| `rust/src/logic.rs` | 1 398 | Logique pure testée, aucun I/O — le meilleur fichier |
| `rust/ui/app.slint` | 1 274 | Vue, déjà factorisée en composants |
| `rust/src/posters.rs` | 682 | Cascade affiches en ligne sans clé |
| `rust/src/mpv.rs` | 565 | FFI libmpv contenue |

Constats : architecture saine pour sa taille, **aucun code mort prouvé**
(suppressions sûres quasi nulles), cycle de modules `library ↔ posters`
(couplage n°1, à casser après 0.4.4), répétitions ciblées ci-dessous.
Fausses répétitions à ne pas fusionner : `image_extension` ×2
(sémantiques différentes), `dll_candidates` ×2 (homonymes), écritures
atomiques ×4 variantes, parseurs JSON ×2 (besoins différents).

## Battle royale

Conseil IA gratuit consulté, prompt public uniquement : Groq,
OpenRouter (`:free`), Cohere, Kilo ont répondu en complet ; Cloudflare
partiel tronqué ; Gemini, NVIDIA NIM, Z.AI erreurs helper ; SambaNova
non appelé (402 déjà vérifié). Convergences : crate unique, découpage
par rôle 250–600 lignes, refactoring mécanique un commit par
extraction, tests de caractérisation avant zones fragiles, pas de
Tokio ni de traits à implémentation unique, Slint en dernier avec
noms de propriétés/callbacks inchangés, FFI isolée, update hors Job
Object prouvé. Divergences tranchées : multi-crates Cohere refusé,
`Arc<Mutex>` global refusé (Kilo gagne, garder `Rc<RefCell>`), ordre
feuilles d'abord (Kilo gagne), branche dédiée adaptée au flux Pandia
(main direct, commits atomiques), `static mut`/`canonicalize`/`utils`
fourre-tout rejetés.

## Périmètre 0.4.4 (sûr, priorisé)

1. Helpers purs `format_clock`, `header_subtitle`, `library_status`
   de `main.rs` vers `logic.rs`, avec tests unitaires.
2. Trois déduplications UI : `UiState::hold_seek` (7 occurrences),
   `set_speed_ui` (3), `set_delay_labels` (2), emprunts courts gardés.
3. Renommage `embedded_image_extension` (zéro comportement) et
   commentaires périmés corrigés (en-têtes main/library/app.slint).
4. `library/embedded.rs` : affiche intégrée MKV/MP4 (EBML + covr,
   ~319 lignes) en sous-module, API externe inchangée via ré-export.
5. Version 0.4.4, `ETAT_PROJET.md` et `docs/CHANGELOG.md` à jour.

Critères : `cargo check` vert, 71+ tests verts, aucun diff de design
Slint hors commentaire, aucun fichier de zone à risque touché
(`update.rs`, `mpv.rs` intacts).

## Différé, par risque croissant

- Table d'accents partagée `path_key`/`normalize_title` (seule, avec
  tests d'équivalence avant/après).
- `library/store.rs` (~480 lignes, seul), `posters/sources.rs`.
- Casser le cycle `library ↔ posters` (signature de scan touchée).
- `AppCtx` clonable puis extraction des closures de `main()` (0.5).
- Découpage `app.slint` en composants, un par un, comparaison visuelle.
- Unification écritures atomiques / parseurs JSON : seulement si un
  besoin réel apparaît, jamais par esthétique.

Critère d'arrêt général : un gros fichier cohésif commenté vaut mieux
qu'une fragmentation artificielle ; deux itérations sans gain
mesurable = stop.
