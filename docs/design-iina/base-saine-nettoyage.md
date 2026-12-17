# Base saine — décisions Redouane du 17 décembre 2026, 13 h 02

Pendant son arrêt, Redouane a tranché pour la reprise :

- **Ressembler à IINA au maximum, tout copié de A à Z**
  (fenêtres, barre, menus/sous-menus, panneaux, réglages,
  musique/mini, OSD, proportions, animations, états),
  d'après ce dossier `docs/design-iina/`.
- **Seule règle d'identité gardée : la couleur bleue
  Pandia** (+ le panda détouré existant, jamais le carré à
  fond jaune/beige). Tout le reste suit IINA. Les icônes
  Apple (SF Symbols) et assets IINA sont **redessinés à
  notre manière** (licence, voir `assets-icones.md`), jamais
  collés.
- **Les designs Pandia d'avant le reverse engineering, non
  conformes à IINA, sont à enlever** : repartir d'une base
  saine plutôt qu'empiler. Code épuré : remplacer, pas
  accumuler.
- **Code inutile et Python des débuts : à inventorier pour
  suppression à la reprise. Rien supprimer maintenant**,
  aucun plan de suppression sans présentation et accord
  explicite de Redouane, une étape à la fois.

## Inventaire des candidats au nettoyage (rien supprimé)

À valider un par un à la reprise, avec preuve d'inutilité
et sauvegarde avant suppression importante :

| Candidat | Pourquoi | État |
|---|---|---|
| `python/` (lecteur Python des débuts, étapes 1–3.4) | remplacé par Rust + Slint + libmpv depuis le 14 déc. 2026 ; secours historique | à décider : archiver/supprimer |
| Designs pré-RE dans `docs/` (`CAHIER_DESIGN_MACOS.md`, `design-brief.md`, `docs/design/`, références Liquid Glass/pilule) | antérieurs au défi IINA, non conformes | à trier : historique ou suppression |
| Barre de rêve 0.8.2 (~48 % de la fenêtre) | décision 12 h 55 : revenir vers la proportion IINA ~30 % | à remplacer à la reprise |
| Accueil composition centrée plein écran | IINA = petite fenêtre 560×440 compacte | à refaire |
| Panneau Bibliothèque grille d'affiches | aucun équivalent IINA (listes/sidebars) ; ajout Pandia propre | décision Redouane : garder comme ajout ou aligner listes |
| Coque musique grande fenêtre | IINA = mini 300 ; écart voulu 0.7.9 lecteur unique | décision Redouane à reconfirmer |
| Ancien logo fond crème (image README GitHub) | panda détouré partout exigé | à remplacer |
| Code mort / doublons menu-bouton-fonction | règle épuration permanente | audit à la reprise, suppressions rapportées lignes avant/après |
| Chez Redouane `D:\dev` (Python 3.14 à ne pas toucher, ancien lecteur, prototype, ZIP) | ménage déjà prévu, une étape à la fois | **ne rien supprimer sans guidage** |

## Règles de reprise

1. Relire ce dossier + `ETAT_PROJET.md` avant tout code.
2. Présenter le plan de nettoyage et le plan design écran
   par écran ; accord explicite avant suppression importante
   et avant chaque push, directement sur `main`.
3. Audit du conseil noté /10, minimum 9 honnête sans
   bloquant avant de présenter une mise à jour.
4. Test réel chez Redouane, capture à l'appui, une question
   à la fois ; son œil tranche la ressemblance.
