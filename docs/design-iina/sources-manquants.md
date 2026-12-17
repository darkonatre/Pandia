# Sources, chronologie, manques et audit du conseil

## Chronologie des versions (officiel)

Source : https://www.iina.io/download/ consultée le
17 décembre 2026. 1.3.5 (31 mai 2024), 1.4.0 (14 sept.
2025, plugins), 1.4.4 (24 juin 2026), **1.5.0 (2 oct. 2026,
refonte interface)**, 1.5.1 (5 nov. 2026), **1.5.2 (28 nov.
2026, stable actuelle, macOS 12+)**. Toute capture
antérieure au 2 oct. 2026 montre l'ancienne interface
≤1.4.4, même si l'article a été mis à jour depuis.

## Captures officielles 1.5.x (8 uniques, visionnées)

Aucune image embarquée ici (droits) ; liens seulement.

1. Fenêtre principale + barre flottante :
   https://iina.io/img/screenshot.png (page https://iina.io/)
2. Collage cartes réglages rapides :
   https://iina.io/img/ui2.png
3. Sidebar Layout : https://www.iina.io/img/blog/150-release/layout-sidebar.png
4. Docké deux sidebars : https://www.iina.io/img/blog/150-release/docked-ui.png
5. Réglages Vidéo : https://www.iina.io/img/blog/150-release/settings-video.png
6. Réglages Sous-titres : https://www.iina.io/img/blog/150-release/settings-subtitles.png
7. Boutique plugins : https://www.iina.io/img/blog/150-release/plugin-store.png
8. macOS 11 compact + playlist : https://www.iina.io/img/blog/150-release/screenshot-macos11.png

Blog : https://www.iina.io/blog/150-release/ · Release
notes : https://iina.io/release-note/1.5.0.html ·
https://www.iina.io/release-note/1.5.1.html ·
https://www.iina.io/release-note/1.5.2.html · Dépôt :
https://github.com/iina/iina · Releases :
https://github.com/iina/iina/releases/tag/v1.5.0 ·
https://github.com/iina/iina/releases/tag/v1.5.2
Les release notes et la release GitHub 1.5.0 ne contiennent
aucune capture ; le README réutilise la boutique plugins.

## YouTube et reviews (versions distinguées)

- Seule démo 1.5.x versionnée propre trouvée : vidéo
  « 5 Free Mac Apps… Real Demos », 1.5.1 déclarée, segment
  03:08–04:32 lecture MKV + SRT externe :
  https://www.youtube.com/watch?v=NoIkwujT678
  (description/chapitres indexés ; images non visionnées,
  accueil/menus/sidebars/musique/OSD non documentés).
- https://www.youtube.com/watch?v=3NM4U6SBapo : description
  recopiant les release notes 1.5, aucune preuve visuelle —
  écartée comme preuve.
- Autres vidéos : versions non déclarées ou pré-1.5
  (ancienne interface) : https://www.youtube.com/watch?v=Y-J6IWNR2cI
  https://www.youtube.com/watch?v=JID3XvYmBJQ
  https://www.youtube.com/watch?v=7QwpTgd__xs
  https://www.youtube.com/watch?v=dVxMrVJ58as
- Reviews anciennes [ANCIEN ≤1.4] : iMore (~2020)
  https://www.imore.com/iina-review-top-shelf-video-player-made-mac ;
  ComputingForGeeks (sept. 2026, captures 2020 réutilisées)
  https://computingforgeeks.com/install-iina-modern-video-player-for-macos/ ;
  eyefi (févr. 2026, ère 1.4.1) https://eyefi.com/t/iina-honest-review/2517
- À écarter : sites SEO génériques et miroirs recopiant les
  release notes comme des tests ; toute capture non datée =
  ≤1.4.4 par défaut.

## Manques honnêtes [INCONNU]

1. Aucune capture officielle 1.5 : accueil, historique,
   musique/mini, OSD en situation, menus ouverts,
   inspecteur, journal. Géométrie/inventaires issus du code
   public, à vérifier visuellement avant recopie.
2. Aucune palette hexadécimale IINA : couleurs/matériaux
   système macOS, flou/alpha Liquid Glass non écrits.
3. Répartition des 335 assets par catégorie, liste
   exhaustive des icônes propres, taille rendue des glyphes
   PDF, hauteur de frame réelle de la barre, épaisseurs des
   sliders système.
4. Dimensions chiffrées des nouveaux espacements 1.5 et
   choix de densité (Compact Interface ou non) : à trancher
   avec Redouane à la reprise.
5. Rendu français exact des menus/réglages : libellés FR du
   code, aucune capture FR officielle.
6. Animations : durées du code, courbes souvent système
   non écrites ; aucune preuve vidéo.
7. Contenus dynamiques (pistes, périphériques, récents,
   plugins, sources sous-titres) non listables.

## Audit du conseil IA (complétude du cahier)

Re-audit du dossier réel (8 fichiers) le 17 décembre 2026,
notes honnêtes jamais gonflées : Gemini 9,3, Groq 8,5
(bloquant initial retiré après citation des passages
redessin icônes et règle DPI, factuellement couverts),
Cohere 9,5, OpenRouter 9,2, NVIDIA 9,2, Kilo échec
technique transféré Gemini 9,3, Manus 2.0 Lite 9,2 ;
Z.AI 429 transféré, SambaNova non utilisé.
**Moyenne 9,2/10, aucun bloquant** : minimum 9 atteint,
9,5 visé non atteint et non gonflé. Chemin rédigé vers
9,5 (non bloquant) : gabarits fenêtres secondaires
(URL, sous-titres en ligne, inspecteur, journal), écran
PiP dédié, maquettes textuelles des écrans sans capture,
survols/contextuels formalisés, couleurs par rôles hors
accent, liste exhaustive des glyphes, étalon vidéo des
courbes système, mapping typographique par rôle.
