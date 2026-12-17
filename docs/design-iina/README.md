# Cahier des charges design IINA — dossier visuel complet

Demandé par Redouane le 17 décembre 2026 à 12 h 57, étendu à
13 h 00–13 h 01 : pendant son arrêt, rassembler **tout le design
visuel de la dernière version d'IINA** (1.5.2, refonte 1.5.0),
images internet officielles, YouTube/reviews et sources
publiques, pour travailler dessus à la reprise. Objectif
rappelé à 12 h 55 : **s'approcher le plus d'IINA** ; la barre
de rêve 0.8.2 n'est pas prioritaire. Aucun code Pandia n'est
touché par ce dossier ; rien coder avant la reprise et
l'accord explicite de Redouane.

## Comment lire ce dossier

Chaque fait porte son étiquette de provenance, jamais mélangée :

- **[IMAGE 1.5]** : vu sur une capture officielle IINA 1.5.x
  (8 captures uniques trouvées, visionnées).
- **[TEXTE]** : affirmé par iina.io / release notes, non prouvé
  par une image.
- **[CODE]** : déduit du code public IINA (tag v1.5.2 ou
  branche develop, précisé) — mesures et inventaires, jamais
  du code copié.
- **[ANCIEN ≤1.4]** : image/review antérieure au 2 octobre
  2026, donc ancienne interface ; utile en historique, jamais
  comme référence 1.5.
- **[INCONNU]** : non documenté publiquement ; à ne pas
  inventer, à vérifier avant de recopier.

Aucune image IINA/Apple n'est embarquée dans ce dépôt
(captures officielles et assets sous droits) : seuls les
liens sources sont donnés. Les icônes Apple (SF Symbols) et
les assets IINA seront **redessinés à notre manière** en
glyphes Slint originaux, mêmes forme/taille/emplacement —
voir `assets-icones.md`.

## Sommaire

1. `fenetres-ecrans.md` — fenêtre principale, barre de
   contrôle (OSC), accueil, historique, sidebars/panneaux,
   playlist/chapitres, réglages, musique/mini, OSD,
   inspecteur/journal, états (survol/pause/plein écran).
2. `menus.md` — tous les menus et sous-menus macOS en
   français (IINA, Fichier, Édition, Lecture, Vidéo, Audio,
   Sous-titres, Plugin, Fenêtre, Aide), menus contextuels,
   adaptation Windows.
3. `assets-icones.md` — inventaire des assets/icônes,
   SF Symbols à redessiner, licence GPL-3.0 / licence Apple,
   méthode de remplacement.
4. `couleurs-proportions-animations.md` — couleurs,
   matériaux/transparences, typographie, proportions et
   tailles chiffrées, animations durées/courbes, conversion
   Mac → Windows, écart couleurs Pandia.
5. `sources-manquants.md` — toutes les sources (officielles,
   YouTube, reviews), chronologie des versions, ce qui
   manque honnêtement, audit du conseil IA noté /10.
6. `base-saine-nettoyage.md` — décisions 13 h 02 : tout
   copié A-Z, seule la couleur bleue Pandia (+ panda
   détouré) gardée, designs pré-RE non conformes à enlever,
   inventaire du code inutile/Python à supprimer à la
   reprise (rien supprimé maintenant).
7. `execution-acceptation.md` — états vides/erreurs,
   adaptation Windows, couleurs par rôles, pièges
   Windows/Slint, registre des sources, décisions à
   trancher, matrice d'acceptation par écran.

## Décisions déjà prises par Redouane (à respecter à la reprise)

- S'approcher le plus d'IINA en taille et proportions
  (12 h 55) ; avis Muse + conseil consignés dans
  `ETAT_PROJET.md` : sensation Mac oui, proportions IINA non
  en 0.8.2 (barre ~48 % contre ~30 %, accueil dans le vide
  contre petite fenêtre, panneau affiches contre listes).
- Logo panda détouré partout, jamais le carré à fond
  jaune/beige ; logo/nom IINA non repris.
- **Seule la couleur bleue Pandia est gardée** (+ panda
  détouré), décision du 17 déc. 2026 à 13 h 02 ; tout le
  reste copié d'IINA de A à Z, icônes Apple redessinées.
  Designs Pandia pré-RE non conformes à enlever, base
  saine ; code inutile/Python inventoriés pour suppression
  à la reprise, rien supprimé maintenant — voir
  `base-saine-nettoyage.md`.
- Un seul lecteur film + MP3 (0.7.9) ; chez IINA musique =
  fenêtre mini 300 (écart assumé, documenté).
- Bibliothèque d'affiches Pandia : aucun équivalent IINA
  (IINA n'a pas de bibliothèque média), design propre assumé.
- Audit du conseil noté /10, minimum 9 honnête avant de
  présenter une mise à jour ; notes jamais gonflées.
