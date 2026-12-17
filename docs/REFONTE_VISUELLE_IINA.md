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

## Animations — valeurs exactes IINA (0.7.7, poussée 04 h 26, test en attente)

Demandé par Redouane le 17 décembre 2026 à 04 h 09 : recopier
les durées/courbes d'IINA relevées dans son code public, pas une
inspiration. Valeurs lues dans le dépôt public iina/iina
(branche develop, relevé le 17 décembre 2026), réexécutées en
Slint, aucun code Mac copié. Quand IINA ne pose pas de
`timingFunction`, la courbe est le défaut système macOS
(NSAnimationContext) : elle n'est pas écrite dans le code, on
garde alors l'ease-out Pandia et on le dit, rien n'est inventé.
`AccessibilityPreferences.adjustedDuration` chez IINA met la
durée à 0 si « Disable animations » est actif ; Pandia a
le même réglage (Réglages > Fenêtre et image > Animations,
persisté, jetons Design à 0 ms quand coupé, porte qualité
9/10 du 17 décembre).

| Animation Pandia | Avant 0.7.7 | IINA source exacte | Après 0.7.7 |
|---|---|---|---|
| Barre + titre apparition/disparition | glissement y 160/180 ms ease-out | `MainWindowController` `UIAnimationDuration = 0.25`, `hideUI`/`showUI` fondu alpha, courbe non écrite | fondu alpha 250 ms ease-out, plus de glissement |
| Panneau docké ouverture | instantané | `SidebarController` `SideBarAnimationDuration = 0.24`, `animate` timing `.easeIn`, glissement bord (fondu si reduced motion + bord à bord) | glissement 240 ms ease-in |
| Onglets panneau (Playlist/Chapitres) | instantané | `SidebarPane` `transitionDuration = 0.3`, CATransition push `.easeInEaseOut` | push 24 px + fondu 300 ms ease-in-out |
| Coque musique/mini contrôles ↔ titre | bascule instantanée | `MiniPlayerWindowController` `AnimationDurationShowControl = 0.2`, `showControl`/`hideControl` fondu alpha, courbe non écrite | fondu alpha 200 ms ease-out, deux états montés |
| Pilule volume coque | instantanée | idem mini : `showVolumePopover`/`hideVolumeControl` 0.2 fondu alpha | fondu 200 ms ease-out, entrée bornée à l'état ouvert |
| OSD sortie | disparition instantanée | `MainWindowController` `OSDAnimationDuration = 0.5`, `hideOSD` fondu alpha, courbe non écrite ; apparition alpha = 1 immédiate chez IINA | apparition immédiate (durée 0 à l'entrée), fondu de sortie 500 ms ease-out |
| Réglages, indicateur de section | sans équivalent Pandia | `SettingsWindow` 0.1 s `.linear` | non appliqué : pas d'indicateur de section dans le panneau Pandia |
| Réglages, détail dépliable | sans équivalent Pandia | `SettingsItem` 0.25 s, fondu différé d'un tiers | non appliqué : pas de détail dépliable |
| Menus | instantané, survol ligne 90 ms | menus natifs macOS, aucune durée écrite dans IINA | inchangé, documenté implicite système |
| Interrupteur réglages | x + fond 150 ms ease-out | NSSwitch natif macOS, aucune durée écrite dans IINA | inchangé 150 ms Pandia, documenté |
| Survols/presse/poignées curseur | 150/120/120 ms ease-out | aucune durée de survol écrite dans IINA (contrôles natifs) | inchangés, documentés Pandia |
| Plein écran | natif Windows | durée fournie par macOS (`startCustomAnimation...withDuration`), non écrite | inchangé natif Windows |
| Recadrage (crop) | sans équivalent | `CropAnimationDuration = 0.2` | non appliqué |

## 0.7.7 navigation + animations (poussée 04 h 26 après validation de Redouane, test en attente)

- Cause navigation 0.7.6 : `WelcomeNav` sans largeur explicite,
  `min-width: 0` et libellé élagué `min-width: 0` faisaient
  s'effondrer la largeur préférée Slint à la mini icône seule,
  malgré `horizontal-stretch` dans un `HorizontalLayout` en
  `alignment: center`. Correctif : largeur de cellule explicite
  par entrée (panneau 56/96/68/68/84/68 = 440 + espacements
  10 = 450 ≤ 460 px utiles ; accueil 128/96/96/112/104),
  libellés entiers, aucune élongation devinée.
- Coque musique : elle exigeait `section == "now"`, ouvrir un
  panneau la démontait. Elle reste montée panneau ouvert,
  centrée dans la zone libre à gauche du panneau docké.
- Volume un seul % : OSD supprimé aussi quand la pilule volume
  de la coque est ouverte (son % fixe parle seul), titre de la
  coque masqué sous la pilule le temps de l'ouverture, curseur
  volume inerte quand la pilule est fermée.
- Animations : table ci-dessus, jetons `anim-ui/panel/tab/
  mini/osd-out` uniques dans `Design`, aucun polling ni
  dépendance ajouté, couleurs identiques (diff vide).

## 0.7.9 lecteur unique film + musique (poussée après validation de Redouane à 05 h 59, test en attente)

Décision de Redouane le 17 décembre 2026 à 05 h 27, après
test 0.7.8 chez lui (accueil épuré, animations et Échap
validés) et capture 05 h 25 où la pilule volume 100 % de la
coque musique recouvrait les boutons : un seul lecteur, la
musique prend l'écran du film. Écart assumé et voulu avec
IINA, où musique et mini sont la même fenêtre 300 (écran 6) :
chez Pandia, seule la fenêtre mini reste compacte.

- Musique grande fenêtre : pochette grande au centre à la
  place de l'image (intégrée/locale, panda détouré sinon,
  bascule pochette du menu conservée : masquée = panda
  détouré plus petit au centre), titre/artiste dans le titre
  fin commun, même barre confort du bas (volume permanent à
  gauche un seul %, recul −10/lecture/avance +10 au centre,
  précédent/suivant playlist + engrenage à droite à la place
  du plein écran, progression fine et temps), panneaux
  dockés (pochette recentrée dans la zone libre à gauche du
  panneau, jamais démontée), Échap hiérarchique, animations
  aux valeurs IINA inchangées (250/240/300/200/500, table
  ci-dessus ; le fondu 200 ne concerne plus que les
  contrôles/titre du mini, la pilule volume a disparu).
- Supprimé, pas masqué : coque musique séparée de la grande
  fenêtre, pilule volume recouvrante, propriété
  `shell-volume-open` et niveau Échap `CloseShellVolume`,
  doublon livre+liste du titre fin. Mini compact commun
  film+musique conservé : pochette/vidéo + zone basse 72,
  curseur volume permanent dans la rangée de contrôles,
  sans recouvrement, un seul % en étiquette de drag.
- Titre fin : une seule icône panneau, navigation complète
  dans le panneau docké (Lecture/Bibliothèque/Favoris/
  Playlist/Historique/Réglages) ; section par défaut
  Playlist en musique (enchaînement préc/suiv), Bibliothèque
  en film (choisir le prochain film).
- Petite fenêtre/mini : plancher d'échelle de barre borné
  par la largeur disponible (à 360 px la barre 359 rognait
  l'engrenage), échelle de navigation panneau calée sur le
  contenu réel (le mini 300 débordait de 14 px), navigation
  accueil espacements comptés. Navigation jamais disparue ;
  en très petite fenêtre le panneau plein cadre couvre la
  pochette comme la vidéo.
- Couleurs Pandia intactes : ensemble hexadécimal identique,
  occurrences seulement (pilule retirée, pochette centrale).
  Panda détouré, aucun asset Apple/IINA, aucun polling ni
  dépendance. Tests Linux 87 verts (61+3+23), 2 ignorés
  Windows/DLL/MKV, aucun warning. Lignes : `app.slint`
  3046→3086, `main.rs` 3624→3621, `logic.rs` 1789→1784.
- Limites : rendu Windows/DPI non prouvé (pochette centrale,
  barre musique, mini à curseur permanent, panneau depuis
  le mini, 360 px) ; pochette non carrée recadrée en carré.
  **Non poussée : audit du conseil noté, puis accord
  explicite de Redouane avant push (tête attendue
  `e7585ad`), test chez lui une question à la fois.**

## 0.8.2 barre de rêve poussée, test chez Redouane en attente — 17 décembre 2026, image de référence validée à 12 h 08, push validé à 12 h 36, audit conseil 9,1/10 aucun bloquant

- Test 0.8.1 chez Redouane : accueil satisfaisant, panneau Bibliothèque parfait, barre encore un peu trop petite. Image de référence fournie : barre ~46-48 % de la largeur fenêtre, ~12 % de la hauteur, volume icône + curseur long à gauche, recul / pause grosse / avance au centre, mini-lecteur / sous-titres / infos à droite, temps + progression bleue + durée dessous, fond sombre translucide coins arrondis.
- Appliqué : base 724x104 rayon 18 (k=1,27 à 1920x1080 => 920x132, 47,9 % x 12,2 %), boutons 36, pause 48 glyphe 72, seek glyphes 44, droite glyphes 30, volume curseur 150, progression y70 h26 temps 15. Même barre film/MP3 (droite préc/suiv/infos en musique), épisode suivant bouton conditionnel si épisode existe. Engrenage/plein écran retirés de la barre : menu clic droit / Ctrl+, (Réglages aussi via navigation panneau), plein écran double-clic / F. Accueil/panneau 0.8.1 et mini inchangés, couleurs Pandia md5 identique.
- Compact : plancher d'échelle 0,8 (boutons >= 28,8), barre à largeur disponible sous 756 px, sous 520 px curseur volume et groupe droite retirés temporairement, aucun débordement.
- 88 tests cargo verts, 2 ignorés Windows. Audit conseil tours 1-5 (toutes IA, Manus Lite comprise, Z.AI 429 arrêté transféré) : corrections épisode conditionnel, glyphes, compact plancher 0,8 ; notes finales Gemini 9,5, Kilo 9, Groq 9, Cohere 9, Manus 9, OpenRouter 9, NVIDIA 9 = 9,1/10 aucun bloquant, notes non gonflées, rendu Windows à prouver chez Redouane. **Poussée sur main après validation de Redouane à 12 h 36 (tête précédente 1414f91 vérifiée conforme avant push) ; test chez lui en attente.**

## 0.8.1 correction proportionnelle poussée, test chez Redouane en attente — 17 décembre 2026, validée par Redouane à 10 h 59, push validé à 11 h 47

- Test 0.8.0 chez Redouane (captures 10 h 41) : dimensions exactes IINA trop petites en 1920x1080 à 100 % (accueil 560x440 perdu dans le vide, barre 460x67 noyée, panneau 360 navigation minuscule, bibliothèque 1 colonne). Diagnostic et formules des deux fichiers de Redouane appliqués : physique = logique x S (Windows S = DPI/96, macOS points x backing), px Slint logiques déjà multipliés par S, jamais de double DPI, vidéo libmpv jamais scalée.
- Facteur de design unique k = clamp(min(W/1512, H/568), 1, 1.38) sur la fenêtre logique intérieure réelle, recalculé au resize/plein écran/DPI, mini forcé k=1, fenêtre de mise à jour non scalée, min/preferred constants (aucun cycle). Jetons d'interface seulement (barre, panneau, accueil, réglages, menu, OSD, polices 20/14/13/12/11/9 x k, palier 11 plancher max(12px, 11k)), bordures 1px fixes. **Arbitrage Rx (tour conseil supplémentaire) : aspect Mac 1,54 vs Windows 1,78, Rx et Ry incompatibles en k uniforme ; Rx choisi (barre/panneau/accueil ancrés largeur), borne hauteur 568 = accueil 440 + 128 réservés garantit 568k <= H. À 1920x1080, k = 1,27, barre 584x85 (Rx 30,4 % exact comme IINA), panneau 457, accueil 711x559, police 13 -> 16,5 ; l'ancien min(W/1512, H/982) = 1,10 cassait Rx de 13 %.** À 1512x982 et en dessous k=1, identité 0.8.0 ; plafond 1,38 dès 2560x1440 (barre 635x92).
- Navigation panneau refondue : cellules 62/102/62/62/84/68, libellé 11k jamais sous 11 (fini 8,58), icône 14k, hauteur 52k. Bibliothèque grille flexible : disponible = panneau moins padding réel, espacement 16k, carte cible 140k, 2 colonnes dès 360k (carte 152k, affiche 2:3), 3 en docké élargi, internes en ratios. Panneau largeur stockée en base 300-500 rendue x k, drag divisé par k, poignée zone 12k. Menu/OSD mini 72 bornés sans coordonnée négative.
- Fonctions, Échap, animations IINA, couleurs Pandia (md5 ensemble hex db6487ae identique), panda détouré inchangés. 88 tests cargo verts (62+3+23, nouveau test échelle/bibliothèque), 2 ignorés Windows, 0 warning. **Audit conseil tours 1-4 (toutes IA, Manus Lite comprise, Z.AI 429 transféré NVIDIA) : 8,97/10 aucun bloquant réel nommé, porte 9 strictement manquée d'un cheveu (Cohere 8 sans défaut précis, rendu Windows non prouvé), notes non gonflées. Non poussée : accord explicite de Redouane avant push (tête attendue 25c3a97).**

## 0.8.0 dimensions exactes IINA partout (poussée, test chez Redouane en attente)

Exigée par Redouane le 17 décembre 2026 à 09 h 42 : mêmes
dimensions exactes partout, tailles de police comprises.
Relevé dans le code public IINA (develop) : `InitialWindowController`
560×440 padding 32 en-tête 48 icône 68 titre 20 bold version 13,
lignes 32 icône 20 rayon 4 ; `HistoryWindowController` 800×600
min 400×200 ; `Titlebar` hauteur 40, titre 13, accessoires 16
glyphes 12 écart 8 trailing 8 ; `OSCFloatingView`/`OSCView`
barre 460, rayon 12, décomposition 14+24+8+13(déduite)+8=67,
padding horizontal 12, volume bouton 24 glyphe 13 écart 4
curseur 70 zone 108, centre boutons 24 écarts 20 glyphes
20/24, outils 24 écart 0 glyphes 14, progression padding 8,
temps 12 mono réserve min 46 écarts 2 curseur 344 calculé,
bas à 0,1 de la hauteur vidéo ; `SidebarController` largeur
défaut 360 (300–500, poignée 4 non appliquée), barre d'onglets
52, icônes 14 bold libellé 11 ; playlist ligne 30+2 indicateur
16 titre 13 durée 11, chapitres 40 ; réglages fenêtre 600×480,
groupe rayon 12, en-tête 14 bold, ligne padding vertical 12
(≈40), libellé 13, description 11, séparateur inset 36,
interrupteur mini implicite AppKit (32×20 assumé Pandia) ;
mini 300×(72+image), titre 13 bold, artiste 11, temps 9 mono
réserve 32 ; OSD padding 16/8 rayon 16 texte 20, à 8 sous le
titre. Menus : aucune mesure écrite chez IINA (natif macOS),
340/lignes 32 = choix Pandia documenté, police 13. Police :
tailles/graisses exactes, famille Windows équivalente
(Inter/Segoe UI), SF Pro Apple interdite hors Apple.

| Élément | Avant 0.7.9 | Après 0.8.0 |
|---|---|---|
| Barre | confort 635×92 échelle 1,38 | **460×67 fixe**, compression proportionnelle seulement fenêtre <492 (IINA compressible min 200) |
| Titre fin | 44, titre 13,5 | 40, titre 13/600, sous-titre 11 |
| Panneau docké | 600 / playlist 500 | **360** (réglages 600, fenêtre IINA) |
| Navigation panneau | h44 icône 16 | h52 icône 14 libellé 11, cellules explicites échelle (panel−52)/440, tient dans 320 utiles |
| Playlist/chapitres | 32 / 40, titre 13,5 gras courant | 30 / 40, indicateur 16, titre 13/400, durée 11 |
| Réglages | colonne 680, lignes 38, rayon 10, switch 38×22 | colonne 600, lignes 40, rayon 12, en-têtes 14 bold, switch mini 32×20 assumé |
| Polices | 13,5 / 12,5 / 11,5 partout | échelle système IINA 20/14/13/12/11/9, graisses 400/500/600/700 |
| OSD | capsule 34, texte 13,5/700 au-dessus barre | rayon 16, texte 20/400, 8 sous titre fin |
| Mini temps | 11/600 | 9/400 réserve 32 |
| Temps barre | 11/600 réserve 46 | 12/400 réserve 46, 58 si durée ≥1 h (audit) |

Écarts honnêtes restants : pas de fenêtre séparée (accueil
560×440 et historique 800×600 en compositions centrées dans la
grande fenêtre), bibliothèque grille d'affiches sans équivalent
IINA, pochette musique grande fenêtre voulue par Redouane
(0.7.9), poignée de redimensionnement panneau 4 non appliquée,
menus 340/32 implicites macOS, interrupteur mini implicite,
boutons accueil large implicites. Couleurs Pandia identiques
(md5 ensemble hex inchangé), panda détouré, fonctions/Échap/
animations inchangés. **Non poussée : audit noté, accord
explicite avant push, test Windows chez Redouane.**

- Re-audit à fond exigé par Redouane à 10 h 05 (toutes IA incl. Manus 2.0 Lite, rôles distincts, transferts quota) : tour 1 Gemini 7,5, Manus 7,8, Cohere 7, Groq 6,3, OpenRouter 5, Kilo 6 après NVIDIA timeout (contresens filtrés) ; défauts réels convergents polices hors échelle + poignée panneau absente + DPI. Corrections appliquées : polices uniquement 20/14/13/12/11/9 graisses 400-700, poignée panneau 4 px ew-resize clamp 300-500 défaut 360 session, DPI prouvé par doc Slint px logiques scalés au DPR. Tour 2 : Gemini 9, Groq 9, Cohere 9, Manus Lite 9, OpenRouter 10 et Kilo 10 généreux signalés (Z.AI 429 transféré) = 9,3/10, 9,0 même 10 plafonnés à 9, aucun bloquant. 87 tests verts, couleurs md5 db6487ae identique. **Non poussée : accord explicite avant push (tête eb3b54c), rendu Windows à confirmer par capture.**
