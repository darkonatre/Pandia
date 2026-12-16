# Cotation IINA — barre flottante Pandia 0.5.3 → 0.5.4

Date : 16 décembre 2026. Objet : reproduire la barre flottante de
référence **460 × 67** (décision de Redouane, prioritaire malgré la
densité), adaptée aux fonctions Pandia, responsive et lisible en px
logiques (DPI Windows/Slint), **couleurs Pandia inchangées, coins
arrondis actuels r20 conservés**.

## Licence et méthode — aucun code, aucun asset IINA

- Référence mesurée : IINA **v1.5.0** (tag officiel, commit
  `ed42c94dddb51c711c2f19f11c86f5b86b175280`), licence **GPL-3.0**
  vérifiée au tag (`LICENSE`, texte GPLv3 ; le fichier seul ne permet
  pas d'affirmer « or-later »). Audit complet :
  `iina-source-audit.md` (hors dépôt), mesures relevées à la lecture
  du source, sans exécution macOS.
- **Aucun code et aucun asset d'IINA n'est copié** : ni Swift, ni
  icônes PDF du catalogue, ni SF Symbols Apple. Seules des *mesures
  et une disposition* (faits géométriques) sont reprises, puis
  réimplémentées en Slint dans le code Pandia existant. Toutes les
  icônes sont des chemins vectoriels originaux Pandia (play, pause,
  volume, muet, sous-titres, plein écran préexistants ; **Audio**
  égaliseur à curseurs et **Suivant** triangle + barre dessinés pour
  la 0.5.3), aux proportions de la référence.
- Ce paragraphe n'est pas un avis juridique ; il documente la
  méthode « réimplémentation propre à partir de mesures ».

## Légende des statuts

- **Source** : constante explicite dans le source IINA v1.5.0.
- **Calculé** : déduit arithmétiquement des constantes source.
- **Estimé / inconnu** : non déductible du seul source (taille
  intrinsèque AppKit, glyphe porté par un PDF non mesuré) ; la valeur
  Pandia est alors un choix documenté, pas une mesure IINA.
- **Avant** : Pandia 0.5.2. **Implémenté** : Pandia 0.5.3 nominal
  (barre à 460 px logiques), sauf mention de palier responsive.

## Tableau de cotation

| Élément | IINA v1.5.0 (statut) | Avant 0.5.2 | Implémenté 0.5.3 | Différence / justification |
|---|---|---|---|---|
| Boîtier | 460 large (source, priorité 300 compressible, min 200) ; 67 hauteur de référence de positionnement (source), hauteur de frame réelle inconnue | Pleine largeur zone droite − 256 (1024 à 1280), hauteur 92 | **460 × 67** fixes en px logiques, plancher responsive 360 | Reproduction demandée ; hauteur 67 rendue exacte par construction (6 + 34 + 4 + 17 + 6) |
| Rayon des coins | 12 (macOS 26+) / 6 avant (source) | r20 | **r20 conservé** | Décision Pandia prioritaire, identité intacte |
| Fond / bord / reflet | Liquid Glass ou matériau popover (source) | `#111826d9`, bord 1 `#ffffff26`, reflet haut | Identiques, aucun flou sur vidéo | Couleurs gelées, diff hex vide (voir vérification) |
| Position | Centre horizontal 0,5, bas à 0,1 de la vidéo (source), glisser-déposer + aimantation 5 | x 232, marge droite 24, bas 20 | Centrée dans la zone à droite de la sidebar (x 418 à 1280, x 738 en 1920), bas 20, masquée +91 en 160 ms | Pas de drag de barre dans Pandia (fonction absente, non ajoutée) ; centrage zone droite évite la sidebar aux petites largeurs |
| Ordre des rangées | Contrôles en haut, progression en bas (source) | Progression en haut, contrôles en bas | **Contrôles en haut, progression en bas** | Fidélité à la référence |
| Paddings rangée contrôles | Haut 14, horizontal 12 (source) | 16 / 6 (global) | Haut 6, horizontal 12, rangée 34 | Cibles Pandia 28–32 plus lisibles que 24 : le padding haut absorbe l'écart, total 67 inchangé |
| Écart inter-rangées | 8 (source) | 0 | 4 | Même arbitrage lisibilité |
| Rangée progression | Padding horizontal 8, bas 8 (source) ; hauteur d'alignement 13 déduite de 67 (calculé, incertain) | Hauteur 24, padding global 16/6 | Hauteur 17 (capture), padding horizontal 8, bas 6 | Zone de capture 17 > piste visible 3 ; bas 6 au lieu de 8 pour tenir 67 avec des cibles 28–32 |
| Zone volume (gauche) | 108 = 4 + 24 + 4 + 70 + 6 (calculé) | 190 (bouton 40 + slider 110 + ressort) | 102 = bouton 28 + écart 4 + slider **70** | Slider 70 exact source ; pas de paddings internes 4/6, le padding de rangée 12 les remplace |
| Bouton muet | 24 × 24 (source), icône SF 13 regular, seuils d'ondes 0/33/66/67+ (source) | 40, icône 22 | 28 × 28, icône originale 17, 2 états (volume/muet) | Proportion glyphe/cible ≈ 13/24 conservée (17/28) ; seuils d'ondes non repris, états Pandia existants gardés |
| Slider volume | 70, contrôle « mini », barre rayon 1,5 (source) ; épaisseur inconnue | 110, piste 4→6, poignée Ø12→15 | 70, piste 3→5 au survol, poignée Ø10→13, capture 24 de haut | Rayon de piste 1,5 exact ; poignée ronde Pandia conservée |
| Boutons centre | 24 × 24 ×3, écarts 24, groupe 120 (source/calculé) | ±10 s 52, disque 44, écarts 8, groupe 164 | ±10 s 30, disque 32, écarts 10, groupe 112 | Groupe proche des 120 source ; écarts réduits car cibles plus grandes, centre absolu conservé |
| Centre play | x 218–242, centre 230 = 460/2 (calculé) | Centre entre zones latérales (non absolu) | **Centre absolu 230**, ±10 symétriques, indépendant des zones latérales et de Suivant | Vérifié arithmétiquement à toutes les largeurs 360–460, avec/sans Suivant : aucun recouvrement |
| Fonction des flèches centre | Vitesse par défaut ; seek ∓10 s seulement sur réglage (source) | ±10 s permanents | **±10 s permanents** (arc original + « 10 » 11 px) | Fonction Pandia validée, non négociable ; glyphe IINA inconnu (PDF), arc Pandia redimensionné, jamais de trait sur le chiffre |
| Disque play/pause | Aucun disque, glyphe PDF taille inconnue | Disque blanc 44, icône 24 | Disque blanc 32, icône 18 (≈ 0,56 × disque) | Identité Pandia conservée ; proportion d'icône proche de la 0.5.2 |
| Zone droite | Barre d'outils 4 × 24, écart 0, 96 (source/calculé), icônes SF 14 medium | Suivant texte 72 + Audio texte 58 + sous-titres 40 + vitesse 52 + plein écran 40, écart 6 | Suivant icône 28 (conditionnel) + Audio icône 28 + sous-titres 28 + vitesse 36 + plein écran 28, écart 2 ; 126 sans Suivant, 156 avec | Fonctions Pandia (audio/sous-titres/vitesse/plein écran + Suivant) au lieu des outils IINA (plugins/PiP/playlist/réglages) ; Audio texte → icône égaliseur originale, Suivant texte → icône, infobulles à l'appui |
| Icônes droite | SF 14 medium dans 24 (source) | 22 dans 40 | Originales 16 dans 28 | Proportion 14/24 ≈ 16/28 |
| Vitesse | Étiquettes 10 px de part et d'autre du centre, masquées à 1× (source) | Libellé court 52 à droite, toujours visible | Libellé court 36 à droite, 11 px, toujours visible (« 1,25× » tient) | Emplacement Pandia conservé ; 30 px et écart 1 quand Suivant visible sous 460 px |
| Temps progression | 11 px monospaces, largeur min 46, écarts 2 (source) | 12,5 px, réserves 54, écarts 8 | **11 px, réserves 46, écarts 2** | Exact source ; format long `1:02:03` ≈ 42 px tient dans 46 au nominal |
| Slider progression | 344 si labels 46 (calculé conditionnel), curseur 3 × 15 rayon 1, barre rayon 1,5, chapitres 1 (source) ; épaisseur inconnue | Flexible (~876 à 1280), piste 4→6, poignée Ø12→15, ticks 2 × 8 | 348 au nominal, piste 3→5, poignée Ø11→14, ticks 2 × 8, capture 17 | Largeur quasi exacte calculée ; poignée ronde + bleu Pandia conservés, ticks chapitres gardés |
| Infobulles | Non documentées dans l'audit source | Aucune | Natives Slint, contenu personnalisé aux couleurs existantes, délai interne 500 ms, supprimées menu ouvert / barre masquée | Nécessaires depuis qu'Audio et Suivant sont des icônes ; libellés avec raccourci quand il existe |
| Miniature progression | Absente de la référence auditée | 176 × 118, y = H − 252, x sur ancienne géométrie | 176 × 118 conservée, centrée sur le centre de piste réel, écart 8 au-dessus de la barre, bornée à la fenêtre | Fonction Pandia préservée intégralement (survol, délai 250 ms, paliers 10 s), seule la position est dérivée de la nouvelle géométrie |
| Satellites | — | Toast centré fenêtre, menus marge droite 28, écart bas 124 | Toast centré sur la barre, bord droit des menus aligné sur celui de la barre (borné), écart bas 99, Passer l'intro à 20 au-dessus de la barre | Positions dérivées d'une source unique `pill-x / pill-w / pill-top`, contenus intacts |
| Couleurs | Liquid Glass système | 42 valeurs hex, 112 occurrences, `white` ×26, `transparent` ×12 | **Inventaire strictement identique, occurrences comprises** | Preuve par script avant/après, voir vérification ; l'étiquette partagée infobulle/drag réutilise l'ancienne étiquette de drag sans occurrence nouvelle |

## Responsive et DPI

Tout est en **px logiques Slint** : Windows/Slint multiplie selon le
DPI (100/125/150/200 %), la barre reste 460 × 67 logiques, jamais
étirée en 4K. Paliers pilotés par la largeur réelle de la barre
(`pill-w = clamp(fenêtre − sidebar 208 − 32, 360, 460)`), resserrés
aussi quand Suivant est visible pour garder le centre absolu sans
recouvrement ; plancher 360 plutôt que d'écraser les cibles (en
dessous, la barre déborde symétriquement dans la zone vidéo) :

| `pill-w` | Bouton / disque / ±10 s | Volume | Vitesse | Temps | Icônes |
|---|---|---|---|---|---|
| ≥ 440 (nominal 460) | 28 / 32 / 30, écarts centre 10 | slider 70 | 36 (30 + écart 1 si Suivant et < 460) | 46, 11 px | 16 (muet 17) |
| 380–439 | 26 / 30 / 28 sans Suivant ; 24 / 28 / 26 avec | slider 52 | 34 / 28 | 42, 11 px | 15 |
| 360–379 | 24 / 28 / 26 sans Suivant ; 22 / 26 / 24 avec | slider 40 | 32 / 28 | 38, 10,5 px | 14 |

Au nominal avec Suivant, l'écart centre → droite vaut 6 px (36 sans
Suivant, 60 à gauche) : c'est le prix du centre absolu avec cinq
contrôles à droite, assumé et sans recouvrement à aucune largeur
360–460 (vérifié par calcul exhaustif).

## Périmètre et préservation

- **Slint uniquement** (`rust/ui/app.slint`) : `main.rs` zéro
  modification, aucune signature de callback changée. Sidebar,
  topbar, bibliothèque, contenu des menus, écran de mise à jour :
  intacts. Seules les positions dérivées des satellites changent.
- Préservés : play/pause, ±10 s, drag progression (saut au
  relâchement, étiquette temps exact, annulation), miniature +
  chapitre, muet avec restauration, volume glissable permanent,
  molette volume partout sur la barre, menus audio/sous-titres/
  vitesse, plein écran, Suivant conditionnel, auto-masquage 1,8 s,
  ticks chapitres, animations 120–200 ms.

## Vérification (16 déc. 2026, côté Muse)

- `cargo check` vert ; `cargo test` vert : **85 tests passés,
  2 ignorés** (Windows + vraie libmpv-2.dll).
- **Diff hexadécimal vide prouvé** : extraction regex de tout
  `app.slint` avant/après — 42 valeurs distinctes, 112 occurrences
  des deux côtés, aucune valeur nouvelle ni disparue, `white` ×26 et
  `transparent` ×12 inchangés.
- Budgets de largeur vérifiés par calcul exhaustif 360–460 px, avec
  et sans Suivant : centre play = centre barre, aucun recouvrement.
- **Non prouvé ici** (à valider chez Redouane sur capture) :
  lisibilité réelle des cibles 28 et du « 10 » 11 px sur son écran,
  infobulles natives (délai, clic/molette dessous, menu ouvert),
  miniature aux ratios 0 / 0,5 / 1, rendus DPI 125/150 %, petite
  fenêtre et plein écran.

## 0.5.4 — Échelle confort (diagnostic 1080p)

Cause du « trop petit » : la cotation 460 × 67 était une taille
figée en px logiques, identique en 720p et en 1080p. Elle devient
l'unité de base, multipliée par une échelle bornée pilotée par la
fenêtre logique Slint :

`échelle = clamp(min((largeur − 240) / 460, hauteur / 620), 0,78, 1,38)`

| Fenêtre logique | Échelle | Barre | Bouton / disque / icône / temps |
|---|---:|---:|---:|
| 800 × 450 (petite) | 0,78 | 359 × 52 | paliers compacts absolus 22–24 / 26–28 / 14 / 10,5 |
| 1280 × 720 (720p, ou 1080p DPI 150 %) | 1,16 | 534 × 78 | 32,5 / 37 / 18,6 / 12,8 |
| 1536 × 864 (1080p DPI 125 %) | 1,38 | 635 × 92 logiques | 38,6 / 44 / 22 / 15,2 logiques |
| 1920 × 1080 (1080p) | 1,38 | 635 × 92 | 38,6 / 44 / 22 / 15,2 |
| 2560 × 1440 / 3840 × 2160 | 1,38 plafond | 635 × 92 logiques | idem, DPI multiplie le physique |

Toutes les proportions internes de la cotation sont multipliées par
la même échelle (centre absolu conservé, écarts centre→droite avec
Suivant : 6 × échelle). Exceptions strictes : **rayon r20 non
scalé**, couleurs inchangées, paliers compacts sous échelle 1 gardés
en valeurs absolues 0.5.3 pour ne pas rétrécir deux fois. Position
clampée dans la fenêtre au resize : jamais de débordement.
