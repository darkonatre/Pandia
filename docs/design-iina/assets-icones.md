# Assets et icônes IINA — inventaire et remplacement

## Inventaire [CODE]

- `Assets.xcassets` : **335 fichiers** au total ; répartition
  exacte par catégorie [INCONNU, non relevée]. Catégories :
  `Colors`, `DocIcons` (icônes de documents par extension),
  `Icons`, `Symbols` (symboles custom en SVG, ex.
  `liquid.glass`, `osc.bottom/floating/top`,
  `list.bullet.rectangle.fill`).
- Structure UI : 210 fichiers Swift, 9 XIB, aucun
  storyboard ; les vues sont du code AppKit/Swift, le DMG ne
  fournit pas d'images d'écrans réutilisables.
- Icônes propres IINA (PDF template, 1 PDF par imageset,
  aucune taille déclarée) : centre OSC `play`, `pause`,
  `speedl`/`speed` (flèches vitesse), `nextl`/`nextr`
  (fichier précédent/suivant) ; autres vues dans l'index
  public : `default-album-art`, `iina_arrow`,
  `osc_bottom_figure`, `toolbar_control`, `trackpad`…
  liste exhaustive [INCONNU].
- Taille rendue des glyphes play/pause/flèches dans leurs
  boutons 24×24 : [INCONNU, portée par les PDF, non mesurée].
- [TEXTE] 1.5.0 : nouveau jeu d'icônes adapté au Liquid
  Glass, images d'action dans les menus macOS 26, curseur
  volume en niveaux de gris.

## SF Symbols Apple utilisés par IINA [CODE v1.5.0]

Pas des fichiers du dépôt : appelés par nom dans le code.

- Volume : `speaker.slash.fill` (muet, taille [INCONNU]),
  `speaker.fill`, `speaker.wave.1/2/3.fill` (seuils 0 /
  1–33 / 34–66 / 67+), 13 pt regular.
- Barre d'outils OSC : `gearshape` (réglages),
  `list.bullet.rectangle` (playlist), `pip.enter`/`pip.exit`,
  `puzzlepiece.extension` (plugins), `captions.bubble.fill`
  (sous-titres), plein écran, musique, capture, Live Text…
  14 pt medium, PiP et plugins 13,5 pt ; variantes `.fill`
  pour l'état actif ; replis de noms selon version macOS.
- Onglets sidebar : icônes 14 gras + libellé 11 [CODE
  develop] ; réglages : icône linéaire par catégorie
  [IMAGE 1.5].

## Licence — pourquoi on redessine

- Dépôt IINA sous **GPL-3.0** :
  https://github.com/iina/iina/blob/v1.5.0/LICENSE — copier
  ou traduire mécaniquement code **ou assets** (PDF du
  catalogue, symboles custom SVG) ferait entrer le travail
  dérivé dans la GPL pour tout Pandia.
- **SF Symbols = licence Apple distincte** : symboles
  licenciés uniquement pour des apps sur produits Apple,
  interdits hors plateformes Apple et en logo/icône d'app —
  https://developer.apple.com/sf-symbols/ ; idem police
  SF Pro (tailles/graisses reprises, famille Windows
  équivalente Inter/Segoe UI).
- Logo et nom IINA = marque du projet, non repris ; panda
  détouré Pandia partout.
- Captures officielles : référence visuelle seulement,
  jamais embarquées dans le dépôt Pandia.

## Méthode de remplacement « à notre manière »

Décidée avec Redouane (17 déc. 2026) : reprendre **mesures,
forme, taille et emplacement** (faits géométriques),
**redessiner des glyphes originaux** en chemins Slint aux
mêmes proportions, jamais coller un fichier Apple/IINA.
Chaque icône Pandia doit donc avoir, dans le code, un
glyphe dessiné maison équivalent : lecture/pause, recul/
avance (flèches vitesse ou seek selon réglage), précédent/
suivant, volume 4 états (muet/bas/moyen/fort), engrenage,
playlist, chapitres, PiP/mini, sous-titres, plein écran,
musique, capture, infos, boucle, aléatoire, tri, ajouter,
retirer, corbeille, fermeture/repli de panneau, onglets
Layout/vidéo/audio/sous-titres, catégories de réglages.
Vérification à la reprise : comparer chaque glyphe à la
capture officielle correspondante (liens dans
`sources-manquants.md`), taille et emplacement d'abord.
