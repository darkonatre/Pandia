# Fenêtres et écrans IINA 1.5.x — visuel

Version de référence : **1.5.2** (28 nov. 2026), refonte
**1.5.0** (2 oct. 2026, « plus grosse refonte d'interface
depuis le lancement » [TEXTE] https://www.iina.io/blog/150-release/).
Toute capture antérieure au 2 oct. 2026 = ancienne interface
≤1.4.4, étiquetée [ANCIEN ≤1.4].

## 1. Fenêtre principale de lecture

- [IMAGE 1.5] Fenêtre macOS sombre, coins très arrondis,
  barre de titre opaque gris très foncé séparée de la vidéo
  par une ligne fine ; à gauche boutons rouge/jaune/vert
  macOS, icône de fichier, nom du fichier en blanc gras ;
  à droite deux petites icônes dont une épingle. Vidéo plein
  cadre sous la barre de titre, aucune sidebar par défaut.
  Capture : https://iina.io/img/screenshot.png (page
  https://iina.io/).
- [IMAGE 1.5] Vidéo bord à bord : elle passe aussi sous la
  sidebar translucide et sous la barre flottante
  (https://www.iina.io/img/blog/150-release/layout-sidebar.png).
- [TEXTE] Edge-to-Edge Video désactivable (panneau Layout) :
  la vidéo reste alors dans sa zone, hors sidebars.
- [TEXTE] Ratio de fenêtre verrouillable/déverrouillable
  (nouveau en 1.5, panneau Layout et menu).
- [CODE] Titre fin : hauteur 40, titre 13, accessoires
  hauteur 16, glyphes 12, écarts 8.
- Adaptation Windows : pas de feux tricolores macOS, cadre
  natif Windows ; titre fin et vidéo bord à bord repris.

## 2. Barre de contrôle (OSC)

- [IMAGE 1.5] Barre **flottante**, centrée horizontalement,
  détachée des bords, fond sombre translucide teinté par la
  vidéo, coins arrondis, bordure claire très fine. Deux
  rangées : rangée supérieure volume + curseur à gauche
  (absent dans certaines configurations), précédent / pause /
  suivant au centre (pause nettement plus grande), icônes
  d'outils à droite (plein écran/PiP, plugins, playlist,
  engrenage) ; rangée inférieure temps écoulé à gauche,
  timeline longue au centre, durée totale à droite. Curseur
  timeline = fine barre verticale blanche, partie écoulée
  plus claire ; curseur volume = pastille ovale blanche sur
  piste grise.
- [IMAGE 1.5, mesure] Largeur quasi constante sur trois
  captures officielles : ~922, ~929, ~926 px PNG, soit
  ~460 pt si @2x (facteur non indiqué, hypothèse) : la barre
  garde une **largeur cible fixe** et se resserre seulement
  si l'espace l'exige — ~62 % de la fenêtre sans sidebar,
  ~36 % de la fenêtre totale avec sidebar Layout, ~87 % de
  la colonne vidéo entre deux sidebars compactes.
- [CODE v1.5.0] Largeur cible 460 (priorité 300 compressible,
  min 200), hauteur de référence 67 (constante de clamp ;
  hauteur de frame réelle [INCONNU]), position centre 0,5 /
  bas 0,1 de la vidéo, drag + aimantation centre 5 pt,
  paddings haut 14 (10 compact), bas 8 (5 compact),
  horizontal 12 haut / 8 bas, écart inter-rangées 8, rayon
  12 (macOS 26+) / 6 avant.
- [CODE v1.5.0] Zones : volume 108 (bouton 24 + curseur 70
  mini), centre groupe 120 (3 boutons 24, écarts 24, lecture
  centrée), outils 4×24 écart 0 = 96 (défaut plugins / PiP /
  playlist / réglages, personnalisable), progression curseur
  calculé ~344 si labels temps 46, temps chiffres
  monospaces, couleur secondaire, vitesse 10 masquée à 1×.
- [IMAGE 1.5] Mode **docké** : barre ancrée en bas, pleine
  largeur de la zone vidéo, une seule rangée (transport,
  temps, timeline, durée, volume, icônes), toujours visible
  (https://www.iina.io/img/blog/150-release/docked-ui.png).
  [TEXTE] Positions flottant / haut / bas au choix (cartes
  illustrées dans le panneau Layout), docking optionnel —
  le flottant qui disparaît reste le défaut.
- [TEXTE] Nom du chapitre affiché sur le curseur à côté du
  temps (1.5.0) ; miniatures au survol, largeur configurable ;
  boutons reflétant l'état courant ; curseur volume en
  niveaux de gris (1.5.0).
- États : [CODE] flèches centre = vitesse par défaut, seek
  ∓10 s seulement sur réglage, ou fichier précédent/suivant
  selon réglage (icônes différentes) ; glyphe pause en
  lecture, lecture en pause.

## 3. Fenêtre d'accueil (welcome)

- [INCONNU en image] Aucune capture officielle 1.5 de
  l'accueil trouvée (site, blog, release notes, README,
  YouTube/reviews) ; [TEXTE] accueil redessiné en 1.5.0.
- [CODE develop] Fenêtre **560×440** (petite fenêtre
  compacte ajustée au contenu, pas un plein écran), padding
  horizontal 32, en-tête à 48 du haut, icône 68, titre 20
  gras + version 13 secondaire, boutons Ouvrir un fichier… /
  Ouvrir une adresse… grands à droite, bouton Reprendre +
  nom du dernier fichier si reprise activée, liste des
  documents récents en lignes de 32 (icône 20, survol
  arrondi rayon 4, actions au survol), navigation clavier,
  glisser-déposer/coller acceptés, badge si bêta/nightly.
- [ANCIEN ≤1.4] Reviews : ouvrir fichier / URL / lien du
  presse-papiers, récents, reprise de session, glisser-déposer
  sur fenêtre ou icône Dock.
- Conséquence Pandia : ne pas « recopier » l'accueil 1.5
  sans capture réelle ; la géométrie 560×440 ci-dessus est
  la référence chiffrée, et l'écart actuel (composition
  centrée dans un grand vide plein écran) est le défaut
  pointé par Muse + conseil le 17 déc. 2026.

## 4. Historique de lecture

- [INCONNU en image] Pas de capture officielle 1.5.
- [CODE] Fenêtre **800×600**, minimum 400×200, colonnes
  Média / Progression / Lu le, titre du média affiché
  (1.5.0), recherche en barre d'outils (nom ou chemin,
  recherches récentes), groupes par date ou par dossier/site,
  tout développer/replier, effacer l'historique.
- [CODE] Menu contextuel : Ouvrir · Ouvrir dans une nouvelle
  fenêtre · Afficher dans le Finder · Supprimer… (entrée) ·
  Déplacer dans la corbeille… (fichier).

## 5. Sidebars / panneaux latéraux

- [IMAGE 1.5] Sidebar droite **Layout** translucide teintée
  par la vidéo, ligne verticale fine ; en haut bouton
  circulaire de repli à gauche, groupe d'onglets en pilule à
  droite (Layout sélectionné, icônes vidéo/audio/sous-titres).
  Contenu en cartes arrondies : thème Dark/Light/Auto,
  Liquid Glass (OSD/OSC/sidebar, interrupteurs bleus),
  Compact Interface, Edge-to-Edge Video, Lock Window Aspect
  Ratio, bouton large Fit Window to Video, section On Screen
  Controller (cartes Floating/Top/Bottom, sélection contour
  bleu), section Sidebar Position (Settings / Playlist and
  Chapters / Plugins, choix gauche/droite). Largeur mesurée
  ~28,5 % de la fenêtre (~363 pt si @2x).
- [IMAGE 1.5] Deux sidebars **simultanées** gauche + droite ;
  en mode docké elles sont opaques gris très foncé,
  séparateurs nets, vidéo contenue entre elles sans passer
  dessous ; barre de titre dockée au-dessus de la seule zone
  vidéo. Exemple : plugin à gauche, réglages rapides à droite.
- [IMAGE 1.5] macOS 11 + Compact Interface : deux sidebars
  translucides teintées, plus étroites (~300 pt si @2x),
  densité compacte (https://www.iina.io/img/blog/150-release/screenshot-macos11.png).
- [CODE] Trois sidebars : **Paramètres rapides**,
  **Playlist/Chapitres**, **Plugins** ; largeur défaut 360,
  redimensionnable 300–500, barre d'onglets 52, icônes 14
  gras, libellé 11. Ne recouvrent plus les OSC haut/bas ;
  boutons fenêtre toujours visibles sidebar de tête affichée ;
  onglets en Liquid Glass depuis 1.5.2.
- [CODE] Paramètres rapides, onglets Mise en page / Vidéo /
  Audio / Sous-titres (défaut Vidéo) :
  - Mise en page : thème, Liquid Glass ×3, interface
    compacte, bord à bord, verrouiller l'aspect, barre +
    titre rattachées, ajuster fenêtre à la vidéo, position
    OSC, position de chaque sidebar.
  - Vidéo : sélecteur de piste, format d'image, rogner
    (+ personnalisé), rotation, vitesse, décodage matériel,
    HDR si dispo, égaliseur luminosité/contraste/saturation/
    gamma/teinte avec réinitialisation.
  - Audio : sélecteur de piste, ajouter piste externe,
    délai, égaliseur 10 bandes ±12 dB, préréglages.
  - Sous-titres : primaire/secondaire, ajouter, chercher en
    ligne, délai, position, échelle, police, couleur/bordure/
    ombre, avertissements ASS.
- [IMAGE 1.5] Collage marketing des cartes de réglages
  rapides (https://iina.io/img/ui2.png) : cartes gris foncé
  translucides, grands coins arrondis, libellés blancs gras,
  icônes linéaires, curseurs blancs ovales, bleu système
  pour l'actif, champs numériques noirs ; délai −5/+5 s,
  égaliseur, ratio/crop/rotation segmentés, sous-titres
  échelle/police/taille/couleur/fond/bordure, thème,
  Liquid Glass ×3, primaire/secondaire, image, vitesse
  0,25×–16×, bord à bord, docking, Fit Window.

## 6. Playlist et chapitres

- [IMAGE 1.5] Sidebar Playlist : onglet Playlist sélectionné,
  onglet chapitres à côté, ligne de média avec triangle de
  lecture, titre, durée, lignes séparées par des filets ;
  bas : répétition, aléatoire, tri, durée totale, ajouter,
  retirer, corbeille.
- [CODE] Ligne playlist 30+2, indicateur 16, titre 13,
  durée 11 ; titre/artiste-album si métadonnées ; double-clic
  = lire ; glisser-déposer fichiers/URL/texte ; barre du bas
  boucle (repeat/repeat.1), aléatoire, tri nom/chemin,
  durée totale ou sélection, ajouter fichier/URL, retirer,
  vider. Chapitres : lignes 40, titre ou « Chapter N »,
  durée, indicateur du chapitre courant, tooltip.
- [CODE] Menu contextuel playlist : Jouer ensuite · Ouvrir
  dans une nouvelle fenêtre · Enlever · sous-titres associés/
  ajouter/mauvais sous-titre · ouvrir dans le navigateur/
  copier URL · Supprimer/Afficher dans le Finder · actions
  plugins.
- [ANCIEN ≤1.4] Playlist alimentée par les fichiers du même
  dossier ; sidebar OpenSubtitles dédiée en 1.4.0.

## 7. Fenêtre Réglages

- [IMAGE 1.5] Fenêtre séparée sombre presque carrée, coins
  arrondis ; navigation gauche gris moyen ~1/3 (boutons
  macOS, recherche en pilule, catégories à icônes linéaires,
  sélection en grande pilule bleue, sous-sections reliées
  par ligne verticale à point) ; zone droite plus foncée,
  grand titre, cartes regroupées très arrondies, descriptions
  secondaires grises, interrupteurs à droite, cartes radio à
  contour bleu pour le choix actif, titre restant visible au
  défilement avec effet translucide. Captures :
  https://www.iina.io/img/blog/150-release/settings-video.png
  https://www.iina.io/img/blog/150-release/settings-subtitles.png
- [CODE] 11 pages dans l'ordre : Général, Interface, Vidéo,
  Audio, Sous-titres, Réseau, Contrôles, Raccourcis clavier,
  Avancé, Modules externes, Utilitaires. Fenêtre 600×480,
  groupes rayon 12, en-tête 14 gras, ligne ≈40 (padding
  vertical 12), libellé 13, description 11, séparateur
  inset 36, interrupteur mini implicite AppKit [taille non
  écrite]. Détail des sections page par page : voir
  `menus.md` § Réglages (inventaire complet [CODE]).
- [IMAGE 1.5] Boutique de plugins en feuille modale sur les
  Réglages : champ owner/repo contour bleu, bouton Install
  bleu, deux colonnes officiel/communauté + détail, Done
  (https://www.iina.io/img/blog/150-release/plugin-store.png).
  Plugins = hors périmètre Pandia par défaut (décision
  antérieure), documenté pour complétude.
- [TEXTE] Objectif 1.5 : navigation directe, moins de menus
  déroulants/pop-ups/sous-pages, moins d'espace total mais
  sensation plus spacieuse.

## 8. Musique et mini-lecteur

- [INCONNU en image 1.5] Aucune capture officielle 1.5.x
  musique/mini trouvée ; [TEXTE] boutons reflétant l'état,
  défilement playlist corrigé, mode musique autonome.
- [CODE] Même fenêtre 300 de large : pochette/vidéo en haut,
  zone basse 72, titre défilant gras 13, artiste–album 11
  secondaire, progression avec temps, précédent/lecture/
  suivant, bascule playlist (hauteur défaut 300, masquage
  auto < 200), bascule pochette, volume en popover (curseur
  + valeur, pilule rayon 18), retour fenêtre principale,
  boutons macOS masqués, contrôles au survol (volume 24,
  transport 28, bascules 18), titre/artiste au repos.
- [ANCIEN ≤1.4] Bascule auto sur audio pur, pochette et
  playlist masquables/dépliables, titre défilant, playlist
  sous la pochette ; fenêtre musique minimisable en 1.4.0.
- Distinction : Music Mode/mini ≠ Picture-in-Picture
  (fenêtre vidéo flottante système séparée).
- Écart Pandia assumé : lecteur unique grande fenêtre
  (0.7.9, décision Redouane), mini compact conservé.

## 9. OSD (affichage à l'écran)

- [INCONNU en image] Aucune capture officielle ne montre un
  OSD en situation.
- [CODE] Padding 16/8, rayon 16, texte 20, à 8 sous le
  titre ; types : normal, avec texte, avec progression,
  avec position. Messages : début de fichier, pause/reprise,
  seek temps + %, heure/position, volume progression,
  vitesse, format, rognage, rotation, désentrelacer,
  décodage matériel, délais ±10 s en progression, échelle/
  position/visibilité sous-titres, muet, capture d'écran
  avec actions RÉVÉLER/ÉDITER/SUPPRIMER, boucle A-B, arrêté,
  chapitre, changement de piste, ajout playlist, égaliseur,
  filtres, sous-titres en ligne + erreurs, boucles, message
  plugin. Libellés FR existants (clés osd.*).
- [TEXTE] OSD enrichi 1.5.0 (curseurs volume), Liquid Glass
  OSD activable séparément, raccourci O = heure courante.
- [CODE] Réglages OSD : activer, supprimer certains messages
  (début, pause/lecture, seek, vitesse), délai de masquage,
  taille du texte, heure + batterie en plein écran.

## 10. Fenêtres auxiliaires

- [TEXTE] Inspecteur et journal redessinés en 1.5.0 ;
  [INCONNU en image] aucune capture officielle.
- [CODE] Inspecteur (⌘I), journal (⌘L), filtres vidéo/audio,
  ouvrir URL, préférences OSC/plugins (XIB) : 9 XIB au total,
  aucun storyboard.

## 11. États visuels

- Survol : ligne d'historique surlignée rayon 4 + actions
  révélées ; actions playlist au survol ; mini : contrôles
  remplacent titre/artiste (fondu 200 ms) ; barre/titre
  apparaissent au mouvement (fondu 250 ms). Durées de survol
  des boutons [INCONNU, non écrites].
- Pause : glyphe lecture, Live Text utilisable sur image en
  pause (1.5.0), étiquettes de vitesse si ≠ 1×.
- Plein écran : transition native macOS [durée système],
  sidebar gauche sans réserve boutons fenêtre (fix 1.5.2),
  vidéo bord à bord sauf réglage contraire.
- Panneau ouvert : sidebars gauche + droite simultanées,
  dockées ou flottantes, redimensionnables, OSC non bloqués.
- Actif/sélectionné : bleu système (pilules, contours,
  interrupteurs), variantes .fill des icônes d'outils.
