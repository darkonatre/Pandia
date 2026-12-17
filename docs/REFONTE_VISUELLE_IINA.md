# Refonte visuelle façon IINA — écran par écran

Décidée par Redouane le 17 décembre 2026 à 00 h 14 : les fonctions
transportées en 0.5.5–0.6.2 vivaient dans l'interface Pandia
existante (sidebar permanente, grille d'affiches) et ne
ressemblaient pas visuellement à IINA. On refait donc la couche
visuelle écran par écran. Seules contraintes d'identité énoncées :
les couleurs Pandia ; le logo IINA n'est pas repris (le panda
reste), les symboles système Apple sont redessinés en équivalents
Slint au même rendu, jamais collés depuis des fichiers Apple.

## Sources publiques utilisées comme référence de mesures/formes

- Site officiel IINA 1.5.0 : article de sortie et captures
  officielles (panneau Layout, panneaux dockés, Réglages,
  macOS 11 compact) — https://www.iina.io/blog/150-release/
- Dépôt public https://github.com/iina/iina (GPL-3.0) lu en
  référence : 210 fichiers Swift, 9 XIB (MainWindowController,
  MainMenu, MiniPlayer, Filter, OpenURL, préférences OSC/plugins),
  aucun storyboard, `Assets.xcassets` (335 fichiers : Colors,
  DocIcons par extension, Icons, Symbols custom en SVG).
- Géométrie relevée dans le code public, jamais copiée en code :
  - Accueil (`InitialWindowController`) : fenêtre 560×440,
    padding horizontal 32, en-tête à 48 du haut, icône 68,
    titre 20 gras + version secondaire, boutons Ouvrir/Ouvrir URL
    grands à droite, historique en lignes de 32, icône 20,
    survol arrondi rayon 4, actions au survol.
  - Historique (`HistoryWindowController`) : fenêtre 800×600,
    minimum 400×200, colonnes Média / Progression / Lu le,
    recherche en barre d'outils, groupes par date.
  - Barre flottante (`OSCFloatingView`/`OSCView`) : largeur 460,
    rayon 12 (macOS 26) ou 6, padding haut/bas, volume à gauche
    (curseur 70), centre recul/lecture/avance glyphes 24
    espacés de 20, outils 24 à droite, progression en bas avec
    temps réservés 46.
- Contenu DMG connu (analyse du 16 décembre 2026) : programme
  principal analysé sous Ghidra (17 008 fonctions), `iina-cli`,
  `iina-plugin`, plugins, `libmpv`, traductions. Le DMG ne donne
  pas les écrans en images réutilisables : les vues sont du code
  AppKit/Swift et des XIB compilés.
- Limites licence/marque : code et assets du dépôt sous GPL-3.0
  (copier/traduire mécaniquement imposerait la GPL à Pandia) ;
  logo et nom IINA = marque du projet, non repris ; SF Symbols =
  symboles Apple sous licence Apple, interdits hors plateformes
  Apple — on redessine des glyphes équivalents en chemins Slint.
  Les captures officielles servent de référence visuelle, elles
  ne sont pas embarquées dans Pandia.
- Manque honnête : aucune capture officielle de la fenêtre
  d'accueil 1.5 ni de l'historique 1.5 sur le site (seuls Layout,
  panneaux dockés, Réglages, plugins, macOS 11) ; leur géométrie
  vient donc du code public ci-dessus. Le rendu Liquid Glass
  macOS 26 (flou temps réel) n'est pas reproduit sous Windows :
  surfaces translucides Pandia existantes, aucun flou sur vidéo.

## Comparaison honnête avant refonte

| Élément | IINA 1.5 | Pandia 0.6.2 |
|---|---|---|
| Accueil | petite fenêtre 560×440, en-tête + liste récente | sidebar 208 + barre 64 + grand panda central |
| Historique | fenêtre liste 800×600, lignes, recherche | grille d'affiches 160×287 dans le panneau |
| Fenêtre lecture | vidéo bord à bord, titre fin, panneaux à la demande | sidebar + en-tête permanents par-dessus |
| Barre de contrôle | flottante 460, glyphes pleins 24, rayon 12 | pilule confort, disque blanc play, arcs « 10 » |
| Réglages | fenêtre dédiée, groupes, interrupteurs | panneau liste dans la sidebar |
| Playlist | panneau latéral redimensionnable, lignes | panneau pleine zone, lignes + chips |

## Règle de conversion des tailles (Mac → Windows)

1 point macOS = 1 pixel logique Slint. On écrit donc les mesures
IINA telles quelles dans le Slint (560, 440, 32, 68, 24…) et
Windows/Slint multiplient par le facteur DPI de l'écran :

| Échelle Windows | 560 pt deviennent | Ligne 32 pt | Glyphe 24 pt |
|---|---|---|---|
| 100 % | 560 px physiques | 32 px | 24 px |
| 125 % | 700 px | 40 px | 30 px |
| 150 % | 840 px | 48 px | 36 px |
| 200 % | 1120 px | 64 px | 48 px |

Bornes responsive justifiées, jamais calibrées sur un seul écran :
la composition garde ses mesures logiques ; si la fenêtre est plus
petite que la composition, elle se resserre (marges réduites,
liste qui défile) au lieu de rétrécir les cibles sous 24 px
logiques ; si la fenêtre est plus grande, la composition reste
centrée à sa taille cotée au lieu de s'étirer. Seule exception
déjà validée par Redouane : la barre de lecture garde son échelle
confort bornée (0,78–1,38) car la taille exacte 460×67 était
illisible en 1080p chez lui ; ses proportions internes sont
celles d'IINA.

## Plan des écrans, dans l'ordre

1. **Accueil + historique** (0.7.0, poussée le 17 décembre 2026, testée chez Redouane) : composition
   d'accueil cotée, historique en lignes, boutons de barre
   redessinés en glyphes pleins.
2. **Fenêtre de lecture** (0.7.1, poussée le 17 décembre 2026 après validation de Redouane à 00 h 38) :
   vidéo bord à bord, titre fin 44 au survol, panneaux dockés
   à droite à la demande (600 max), sidebar/en-tête retirés.
3. **Menus et popovers** (0.7.2, poussée le 17 décembre 2026 après validation de Redouane à 00 h 54) : menu 340, lignes 32, coche 14, raccourcis/valeurs à droite, chevrons, séparateurs inset, surbrillance bleue Pandia, OSD capsule rayon plein ; débordements du panneau docké corrigés (libellés/pastilles resserrés) sans refaire les Réglages.
4. **Réglages** (0.7.3, poussée le 17 décembre 2026 après validation de Redouane à 01 h 11) : groupes arrondis rayon 10, lignes 38, séparateurs inset, interrupteur 38×22, segmentés flexibles bornés selon panneau, steppers joints, colonne 680 centrée sans film / dockée 600 max ; mise à jour retirée du titre fin (doublon), raccourci Chapitres clarifié.
5. **Playlist/chapitres** (0.7.4, poussée le 17 décembre 2026 après validation de Redouane à 01 h 38) : onglets segmentés Playlist/Chapitres façon sidebar IINA (largeur IINA 300–500 redimensionnable défaut 360, Pandia docké 500 max sans poignée, navigation/libellés conservés), recherche 32 flexible, lignes fines 32 virtualisées (30 + espacement IINA), indicateur lecture sur le média en cours, actions ↑ ↓ × au survol, barre d'outils basse 28 Boucle/Mélanger à gauche, Ajouter à droite ; chapitres lignes 40 avec triangle, mêmes données que le menu. Logo Pandia détouré partout dans l'application (transparent 512, icône Windows 256 détourée) à la demande de Redouane du 17 décembre 2026 à 01 h 24. Fantôme d'ouverture Réglages corrigé côté code (hauteur de contenu réelle + redraw forcé), à prouver chez lui.
6. **Musique et mini-lecteur** (0.7.5, poussée le 17 décembre 2026 après validation de Redouane à 02 h 04) : chez IINA v1.5.2 les deux sont la même fenêtre 300 de large (pochette/vidéo en haut, zone basse 72 titre/artiste au repos, contrôles au survol volume 24 / précédent-lecture-suivant 28 / bascules 18, pilule volume rayon 18, pilule retour 18×34) ; Pandia : composition musique 300×372 centrée (300×72 sans pochette), mini fenêtre 300×372 ou 300×(72 + ratio vidéo réel), pilule/titre fin masqués dans la coque (zéro doublon), pochette unique bord à bord (locale ou intégrée MP3/FLAC/M4A extraite bornée, panda détouré sinon), `audio-display=no` pour supprimer le fond pochette libmpv, navigation du bas flexible (Bibliothèque plus coupée). Adaptations : pas de fenêtre séparée, playlist par le panneau écran 5 au lieu des +300 intégrés.
7. **Vérification visuelle finale côte à côte** (0.7.6, poussée après validation de Redouane le 17 décembre 2026 à 02 h 28) : les 6 écrans revérifiés contre les mesures ci-dessus, défauts prouvés par la capture 02 h 09 et la vidéo 02 h 16 corrigés à la cause — bande vide de 36 px en haut de la coque musique (pochette centrée par défaut Slint, x/y explicites), titre/artiste toujours lisibles dans la coque même en pause, navigation des panneaux en icône-sur-libellé proportionnel avec section active (libellés entiers en panneau docké), volume à un seul afficheur par contexte, fond de coque transparent en mini vidéo, survols playlist/historique cohérents, satellites bornés à la coque. Écarts assumés inchangés : pas de fenêtre séparée, historique sans colonnes/groupes, grille Bibliothèque, panneaux 600/500 sans poignée, barre confort 0,78–1,38, pochette carrée, cadre natif Windows. Test chez Redouane ensuite, une question à la fois.

Chaque écran : présentation, accord explicite avant push, test
chez Redouane avec capture, une question à la fois.
