# Ressemblance IINA 1.5.2 — grille honnête

Règle Redouane (17 déc. 2026, 14:47–14:49) : priorité
absolue ressembler à IINA **dernière version 1.5.2**, viser
90–95–98 %, 99,9 % voire 100 si possible, tout le logiciel :
menus, lancement, installation, mises à jour. À chaque push
futur, annoncer le % de ressemblance **mesuré par cette
grille, jamais gonflé**. Optimisation RAM/CPU à la fin
seulement (32 Go RAM, grosse carte graphique) : totale
d'abord.

## Méthode

Chaque catégorie est notée 0–100 % contre le cahier
`docs/design-iina/` (9,2/10) : élément présent et conforme
= plein, présent mais différent = moitié, absent = 0.
Le % global = moyenne pondérée ci-dessous. Un élément non
prouvé chez Redouane (rendu Windows) compte au maximum à
moitié tant qu'il n'a pas été vu à l'écran chez lui.

| Catégorie | Poids | Prototype 0B+1 (17 déc.) | Atteignable réaliste Windows |
|---|---|---|---|
| Visuel fenêtres + barre OSC + OSD | 25 | 40 % → 10,0 | 92 % → 23,0 |
| Menus et sous-menus (FR, coches, grisés) | 15 | 5 % → 0,8 | 90 % → 13,5 |
| Fonctions lecture (pistes, sous-titres, chapitres, playlist, vitesse, capture…) | 20 | 45 % → 9,0 | 95 % → 19,0 |
| Animations (valeurs IINA) | 10 | 30 % → 3,0 | 95 % → 9,5 |
| Sidebars + réglages rapides + Réglages 11 pages | 15 | 0 % → 0 | 92 % → 13,8 |
| Musique / mini / PiP | 5 | 10 % → 0,5 | 90 % → 4,5 |
| Lancement / installation / mises à jour | 10 | 5 % → 0,5 | 90 % → 9,0 |
| **Total pondéré** | **100** | **≈ 24 %** | **≈ 92 %** |

## Pourquoi pas 99,9–100 %

Non copiables tels quels sous Windows, quoi qu'on fasse :
menus système macOS (barre du haut), Liquid Glass macOS 26,
SF Symbols Apple (redessinés, jamais collés), Live Text,
Touch Bar / Force Touch, PiP système macOS, intégrations
Finder/Dock, police SF Pro. Ces écarts plafonnent
honnêtement vers **92–95 %** avec un travail complet ;
98–100 % serait un chiffre gonflé, donc refusé.

## Lancement / installation / mises à jour (à construire)

Façon IINA adaptée Windows, dans cet ordre, après parité
lecture :
1. Lancement : associations MKV/MP4/MP3 (choix utilisateur,
   jamais forcées), glisser-déposer, ouvrir avec, reprise,
   fenêtre accueil 560×440, instance unique.
2. Installation : installateur Windows propre (dossier
   programmes, raccourcis, désinstallation), libmpv embarquée,
   icône panda détouré, aucun droit admin si possible.
3. Mises à jour : vérification au lancement + manuelle,
   écran de progression panda bleu, fermeture fiable,
   rollback — reprendre le protocole prouvé de l'ancien
   Pandia, canal séparé tant que le neuf n'est pas stable.
4. À propos / version façon IINA (fenêtre séparée non
   modale faite le 20 déc. 2026, locale) ; Points forts
   de cette version dans la même fenêtre (historique par
   version publiée absent).

## Historique des % annoncés

- 17 déc. 2026, prototype 0B+1 local (rien poussé) : **≈ 24 %**.
  Accueil 560×440 + récents/reprise, barre proportion IINA,
  OSD, fonctions de base ; menus, sidebars, réglages,
  musique/mini, installateur : pas encore.

- 17 déc. 2026, base prouvée chez Redouane (accueil, MKV
  image+son, play, seek, maximisé, plein écran/Échap ;
  espace cassé) + morceaux gelés audités + corrections
  locales (focus espace, sous-menus cascade, actions menus,
  Fermer stop, OSD 3 s, métriques masquées) : **≈ 47 %**
  (visuel 58, menus 45, fonctions 55, animations 35,
  sidebars/réglages 40, musique/mini 30, install 35).
  Non retesté sous Windows après corrections.
- 17 déc. 2026 soir, réglages effet réel + édition texte +
  playlist sync mpv/chaînage + PiP premier plan : **≈ 52 %**
  (visuel 58, menus 45, fonctions 65, animations 35,
  sidebars/réglages 60, musique/mini 40, install 35).
  Non retesté Windows après ce morceau.
- 17 déc. 2026 soir, menus zéro action morte + libellés
  réels + langues : **≈ 54 %** (menus 45→55, reste
  inchangé). Morceau noté 9,0/10 par le conseil.
- 17 déc. 2026 soir, aperçu de seek heure + chapitre +
  repères sur la piste (local, non prouvé PC) : **≈ 55 %**
  (visuel 58→60, fonctions 65→68, reste inchangé).
- 18 déc. 2026, bulle seek prouvée chez Redouane (vidéo
  23 h 59, heure + chapitre au survol) + ouverture multiple
  locale (premier joue, reste en playlist) : **≈ 56 %**
  (fonctions 68→70, lancement 35→40, reste inchangé).
  Ouverture multiple non prouvée PC.
- 18 déc. 2026, glisser-déposer complet local (plusieurs
  fichiers regroupés, dossier trié, sous-titres déposés) :
  **≈ 57 %** (fonctions 70→72, lancement 40→45, reste
  inchangé). Non prouvé PC, compté à moitié.
- 18 déc. 2026, animations IINA complètes locales (tous
  les éléments visibles animés aux durées relevées :
  250 barre/titre/menus/accueil, 240 sidebar ease-in,
  300 onglets ease-in-out, 200 contrôles/bulle/popover,
  OSD sortie 500 ; réglage coupé = 0 ms) : **≈ 59 %**
  (animations 35→58, reste inchangé ; total pondéré
  ≈ 59). Non prouvé PC : la valeur pleine estimée
  ≈ 82 % (push onglets et sortie des modales ajoutés
  au tour conseil ; manquent indicateur/détail
  réglages dédiés et recadrage) est comptée à moitié
  sur le gain, d'où 58.
- 18 déc. 2026, raccourcis personnalisables réellement
  appliqués + navigation épisode/chapitre au clavier
  locaux (Maj+Droite/Gauche, PageDown/PageUp, validation
  et anti-écrasement dans les Réglages) : **≈ 59 %**
  (fonctions 72→74 compté à moitié car non prouvé PC,
  valeur pleine ≈ 76 ; menus +1 compté à moitié ; total
  pondéré ≈ 59,4, inchangé à l'arrondi). Audit conseil 18 déc. : 9,0/10 (Groq 9, Cohere 9, Gemini 9 et Manus 9 après corrections AltGr/doublons).
- 18 déc. 2026, menus cascade + navigation clavier locaux
  (sous-menus côte à côte alignés sur le parent, flèches/
  Entrée/Échap par niveau, grisés sautés et atténués,
  famille surlignée et bascule au survol, F10, clic
  extérieur qui ferme) : **≈ 61 %** (menus 56→64 compté à
  moitié car non prouvé PC, valeur pleine ≈ 72 ; total
  pondéré ≈ 60,6). Audit conseil 18 déc. : 9,0/10
  (Groq 9, Cohere 9, Manus Lite 9 après corrections
  clic grisé/séparateur ; Gemini 503, Z.AI 429,
  OpenRouter timeout, rôles transférés).
- 18 déc. 2026, menus cascade prouvés sur le PC de
  Redouane + Audio > Périphérique de sortie local
  (liste réelle libmpv `audio-device-list`, défaut
  automatique, coche sur le courant, application
  immédiate vérifiée par relecture, persistance
  `audio.output_device`) : **≈ 62 %**. Calcul honnête :
  cascade prouvée PC, menus 64→72 à pleine valeur
  (+8 × poids 15 = +1,2 point global) ; morceau
  périphérique non prouvé PC, gain plein estimé
  +2 menus et +2 fonctions (un sous-menu et une
  fonction, pas plus) compté à moitié, soit menus
  72→73 et fonctions 74→75 (+0,15 +0,20 = +0,35).
  Détail pondéré : visuel 60×25 + menus 73×15 +
  fonctions 75×20 + animations 58×10 +
  sidebars/réglages 60×15 + musique/mini 40×5 +
  lancement 45×10 = 6 225/100 ≈ 62,3, annoncé
  **≈ 62 %**. Le reste non prouvé PC (animations,
  raccourcis, périphérique) reste compté à moitié
  comme avant ; rien d'autre n'est regonflé.
- 18 déc. 2026, corrections audit du morceau
  périphérique (retour arrière vérifié par relecture
  avec notice d'état incohérent si échec et rien
  persisté, rafraîchissement en direct menu ouvert via
  `audio-device`/`audio-device-list` observés en
  préservant cascade et sélection par clé stable, FFI
  nœud durci et testé) : **≈ 62 % inchangé**. C'est de
  la robustesse sur un morceau déjà compté à moitié
  car non prouvé PC, pas un élément visible nouveau :
  aucun point regonflé tant que le branchement menu
  ouvert n'est pas vu chez Redouane.
- 18 déc. 2026, périphérique audio prouvé chez Redouane
  (compté à pleine valeur : menus 73→74, fonctions
  75→76, le +0,35 restant du morceau) + Fichier >
  Supprimer le fichier en cours local (confirmation
  nommant le fichier, corbeille Windows
  `SHFileOperationW` `FOF_ALLOWUNDO` sans confirmation
  supprimée, lecteur fixe seulement, ordre sûr
  essai/arrêt-réessais/reprise si échec, nettoyage
  playlist/historique/récents/choix de pistes, élément
  suivant ou accueil) : **≈ 63 %**. Morceau suppression
  non prouvé PC, gain plein estimé +2 menus et
  +2 fonctions compté à moitié, soit menus 74→75 et
  fonctions 76→77 (+0,15 +0,20 = +0,35). Détail
  pondéré : visuel 60×25 + menus 75×15 + fonctions
  77×20 + animations 58×10 + sidebars/réglages 60×15 +
  musique/mini 40×5 + lancement 45×10 = 6 295/100
  ≈ 63,0, annoncé **≈ 63 %**. Rien d'autre n'est
  regonflé ; la moitié restante du morceau suppression
  attend le test sur copie jetable chez Redouane.
- 18 déc. 2026, Vidéo > Verrouiller l'aspect de la
  fenêtre local (activable vidéo seulement, coche de
  session, ratio `dwidth`/`dheight` libmpv recapturé à
  chaque fichier, forme du film prise à l'activation,
  correction au tirage sur la minuterie existante,
  suspension plein écran/maximisé/mini/accueil/audio,
  anti-boucle sur nos propres tailles) : **≈ 63 %
  inchangé à l'arrondi**. Morceau non prouvé PC, gain
  plein estimé +2 menus et +2 fonctions (une entrée et
  une fonction, pas plus) compté à moitié, soit menus
  75→76 et fonctions 77→78 (+0,15 +0,20 = +0,35).
  Détail pondéré : visuel 60×25 + menus 76×15 +
  fonctions 78×20 + animations 58×10 +
  sidebars/réglages 60×15 + musique/mini 40×5 +
  lancement 45×10 = 6 330/100 ≈ 63,3, annoncé
  **≈ 63 %**. La moitié restante attend l'audit conseil
  puis le test de tirage de coin chez Redouane ; rien
  d'autre n'est regonflé.
- 18 déc. 2026, pièces prouvées chez Redouane comptées à
  pleine valeur + Vidéo > Rognage > Personnalisé… local
  (éditeur modal %/px, aperçu libmpv `video-crop` rectangle,
  Annuler restauration exacte, validation anti-image-vide,
  coche Personnalisé) : **≈ 67 %**. Recalcul sans gonfler,
  à partir des catégories précédentes (visuel 60, menus 76,
  fonctions 78, animations 58, sidebars/réglages 60,
  musique/mini 40, lancement 45 ; total ≈ 63,3) :
  animations prouvées, 58→82 (la valeur pleine ≈ 82 déjà
  écrite à leur arrivée, moitié restante +24) ;
  raccourcis prouvés, menus +1 et fonctions +2 (moitiés
  restantes) ; corbeille prouvée, menus +1 et fonctions
  +1 ; verrou d'aspect prouvé, menus +1 et fonctions +1 ;
  rognage personnalisé non prouvé PC, gain plein estimé
  +2 menus et +2 fonctions (une entrée, un éditeur, une
  fonction, pas plus) compté à moitié, soit menus +1 et
  fonctions +1. Catégories : visuel 60, menus
  76+1+1+1+1 = 80, fonctions 78+2+1+1+1 = 83, animations
  82, sidebars/réglages 60, musique/mini 40, lancement 45.
  Détail pondéré : 60×25 + 80×15 + 83×20 + 82×10 + 60×15
  + 40×5 + 45×10 = 6 730/100 ≈ 67,3, annoncé **≈ 67 %**.
  La moitié restante du rognage attend l'audit conseil
  puis le test chez Redouane ; rien d'autre n'est regonflé
  (le visuel, les sidebars et le lancement restent à leur
  valeur précédente malgré les preuves).
- 18 déc. 2026, rognage personnalisé + Échap prouvés chez
  Redouane comptés à pleine valeur + Vidéo > Delogo…
  local (éditeur de zone X/Y/Largeur/Hauteur en % ou px,
  aperçu libmpv `vf delogo`, Annuler/Échap restauration
  exacte de la chaîne `vf` autres filtres préservés,
  coche réelle, Réinitialiser, validation bord d'1 px
  exigé par libavfilter) : **≈ 68 %**. Recalcul sans
  gonfler, à partir des catégories précédentes (visuel
  60, menus 80, fonctions 83, animations 82,
  sidebars/réglages 60, musique/mini 40, lancement 45 ;
  total ≈ 67,3) : rognage prouvé, moitié restante
  menus +1 et fonctions +1 (+0,35) ; delogo non prouvé
  PC, gain plein estimé +2 menus et +2 fonctions (une
  entrée, un éditeur, une fonction, pas plus) compté à
  moitié, soit menus +1 et fonctions +1 (+0,35).
  Catégories : visuel 60, menus 80+1+1 = 82, fonctions
  83+1+1 = 85, animations 82, sidebars/réglages 60,
  musique/mini 40, lancement 45. Détail pondéré :
  60×25 + 82×15 + 85×20 + 82×10 + 60×15 + 40×5 + 45×10
  = 6 800/100 ≈ 68,0, annoncé **≈ 68 %**. La moitié
  restante du delogo attend l'audit conseil puis le test
  chez Redouane ; rien d'autre n'est regonflé.
- 18 déc. 2026, correctif clics overlay invisible +
  delogo prouvés chez Redouane comptés à pleine valeur +
  Vidéo/Audio > Filtres enregistrés locaux (enregistrer
  la chaîne `vf`/`af` courante sous un nom, appliquer en
  remplacement de chaîne entière vérifié avec retour
  arrière, supprimer en sous-cascade, persistance
  atomique `saved-filters.txt`, filtres sources dangereux
  refusés à la relecture/enregistrement/application) :
  **≈ 69 %**. Recalcul sans gonfler, à partir des
  catégories précédentes (visuel 60, menus 82,
  fonctions 85, animations 82, sidebars/réglages 60,
  musique/mini 40, lancement 45 ; total ≈ 68,0) :
  delogo prouvé, moitié restante menus +1 et fonctions
  +1 (+0,35) ; correctif clics prouvé, robustesse sans
  point en attente (le compter en plus doublerait le
  delogo) ; filtres enregistrés non prouvés PC, gain
  plein estimé +2 menus et +2 fonctions (deux
  sous-menus, enregistrer/appliquer/supprimer, pas plus)
  compté à moitié, soit menus +1 et fonctions +1
  (+0,35). Catégories : visuel 60, menus 82+1+1 = 84,
  fonctions 85+1+1 = 87, animations 82,
  sidebars/réglages 60, musique/mini 40, lancement 45.
  Détail pondéré : 60×25 + 84×15 + 87×20 + 82×10 +
  60×15 + 40×5 + 45×10 = 6 870/100 ≈ 68,7, annoncé
  **≈ 69 %**. La moitié restante des filtres enregistrés
  attend l'audit conseil puis le test chez Redouane ;
  rien d'autre n'est regonflé.
- 18 déc. 2026, filtres enregistrés prouvés chez
  Redouane comptés à pleine valeur + sidebar playlist
  gérable locale (survol monter/descendre/retirer,
  mélanger/restaurer, vider sauf en cours, synchronisation
  libmpv vérifiée par relecture) : **≈ 70 %**. Recalcul
  sans gonfler, à partir des catégories précédentes
  (visuel 60, menus 84, fonctions 87, animations 82,
  sidebars/réglages 60, musique/mini 40, lancement 45 ;
  total ≈ 68,7) : filtres prouvés, moitié restante menus
  +1 et fonctions +1 (+0,35) ; sidebar playlist non
  prouvée PC, gain plein estimé +4 sidebars et
  +2 fonctions (gestion complète de la liste, pas plus)
  compté à moitié, soit sidebars +2 et fonctions +1
  (+0,30 +0,20 = +0,50). Catégories : visuel 60, menus
  85, fonctions 89, animations 82, sidebars/réglages 62,
  musique/mini 40, lancement 45. Détail pondéré :
  60×25 + 85×15 + 89×20 + 82×10 + 62×15 + 40×5 + 45×10
  = 6 955/100 ≈ 69,6, annoncé **≈ 70 %**. La moitié
  restante de la sidebar playlist attend l'audit conseil
  puis le test chez Redouane ; rien d'autre n'est
  regonflé.
- 18 déc. 2026, sidebar playlist prouvée chez Redouane
  comptée à pleine valeur + historique gérable local
  (date de lecture schéma 2 rétrocompatible schéma 1,
  lignes « Titre · % · aujourd'hui/hier/il y a N
  jours/date », retrait d'entrée au survol sans toucher
  au fichier, « Tout effacer » en deux temps désarmé à
  la fermeture et après 5 s) : **≈ 71 %**. Recalcul sans
  gonfler, à partir des catégories précédentes (visuel
  60, menus 85, fonctions 89, animations 82,
  sidebars/réglages 62, musique/mini 40, lancement 45 ;
  total ≈ 69,6) : playlist prouvée, moitié restante
  sidebars +2 et fonctions +1 ; historique non prouvé
  PC, gain plein estimé +4 sidebars et +2 fonctions
  (gestion complète du panneau, pas plus) compté à
  moitié, soit sidebars +2 et fonctions +1.
  Catégories : visuel 60, menus 85, fonctions
  89+1+1 = 91, animations 82, sidebars/réglages
  62+2+2 = 66, musique/mini 40, lancement 45. Détail
  pondéré : 60×25 + 85×15 + 91×20 + 82×10 + 66×15
  + 40×5 + 45×10 = 7 055/100 ≈ 70,6, annoncé
  **≈ 71 %**. La moitié restante de l'historique attend
  l'audit conseil puis le test chez Redouane ; rien
  d'autre n'est regonflé.
- 18 déc. 2026, instance unique Windows locale (mutex de
  session + canal nommé sécurisé branchés sur la logique
  `install.rs`, seconde invocation transmet fichiers/
  adresses puis quitte sans fenêtre, sans fichier = focus,
  accusé après prise en charge interface, retrait/réessai/
  repli sans perte ni doublon en file, mutex abandonné
  repris, nouvelle fenêtre explicite des menus préservée
  par argument interne jamais dans les associations) :
  **≈ 72 %**. Recalcul sans gonfler, à partir des
  catégories précédentes (visuel 60, menus 85, fonctions
  91, animations 82, sidebars/réglages 66, musique/mini
  40, lancement 45 ; total ≈ 70,6) : instance unique, gain
  plein estimé lancement +20 (45 → 65, le cœur du
  lancement façon IINA hors installation/mises à jour),
  non prouvée PC comptée à moitié, soit lancement +10
  (45 → 55, +1,0 au total). Historique gérable toujours
  non prouvé chez Redouane (pull fait, test Maj+Ctrl+H
  non confirmé ; correctif CRLF `2c33709` poussé,
  pull/test SSH attendus) : sa moitié restante n'est pas
  comptée. Catégories : visuel 60, menus 85, fonctions 91,
  animations 82, sidebars/réglages 66, musique/mini 40,
  lancement 55. Détail pondéré : 60×25 + 85×15 + 91×20 +
  82×10 + 66×15 + 40×5 + 55×10 = 7 155/100 ≈ 71,6,
  annoncé **≈ 72 %**. Les moitiés restantes de
  l'historique et de l'instance unique attendent l'audit
  conseil puis les tests chez Redouane ; rien d'autre
  n'est regonflé.
- 18 déc. 2026, OSC dockée bas/haut locale (pleine
  largeur zone vidéo, toujours visible, rayon 0, fond
  plus opaque ; haute collée sous titre fin + menus
  permanents ; sidebar ouverte = barre resserrée à la
  zone restante ; bulle seek recalculée x/y ; overlay
  masqué réservé à la flottante) : **≈ 72 %**, arrondi
  inchangé. Recalcul sans gonfler, à partir des
  catégories précédentes (visuel 60, menus 85, fonctions
  91, animations 82, sidebars/réglages 66, musique/mini
  40, lancement 55 ; total ≈ 71,6) : OSC dockée, gain
  plein estimé visuel +4 (60 → 64, le mode docké du
  cahier §2 hors rangée unique IINA non faite), non
  prouvée PC comptée à moitié, soit visuel +2
  (60 → 62, +0,5 au total). Catégories : visuel 62,
  menus 85, fonctions 91, animations 82,
  sidebars/réglages 66, musique/mini 40, lancement 55.
  Détail pondéré : 62×25 + 85×15 + 91×20 + 82×10 +
  66×15 + 40×5 + 55×10 = 7 205/100 ≈ 72,1, annoncé
  **≈ 72 %**. Les moitiés restantes de l'historique, de
  l'instance unique et de l'OSC dockée attendent les
  tests chez Redouane ; rien d'autre n'est regonflé.
- 18 déc. 2026, OSC dockée rangée unique locale
  (hauteur 44 × k, ordre transport/temps/timeline/durée/
  volume/outils façon IINA, flottante deux rangées
  inchangée au pixel près, dégradation étroite par
  seuils 700/560/360 volume/outils/étiquettes, bulle
  seek et OSD recalés) : **≈ 72 %**, arrondi inchangé.
  Recalcul sans gonfler, à partir des catégories
  précédentes (visuel 62, menus 85, fonctions 91,
  animations 82, sidebars/réglages 66, musique/mini 40,
  lancement 55 ; total ≈ 72,1) : rangée unique, gain
  plein estimé visuel +2 (62 → 64, la forme dockée du
  cahier §2 complétée, pas un mode nouveau), non
  prouvée PC comptée à moitié, soit visuel +1
  (62 → 63, +0,25 au total). Catégories : visuel 63,
  menus 85, fonctions 91, animations 82,
  sidebars/réglages 66, musique/mini 40, lancement 55.
  Détail pondéré : 63×25 + 85×15 + 91×20 + 82×10 +
  66×15 + 40×5 + 55×10 = 7 230/100 ≈ 72,3, annoncé
  **≈ 72 %**. Les moitiés restantes de l'historique, de
  l'instance unique, de l'OSC dockée et de sa rangée
  unique attendent les tests chez Redouane ; rien
  d'autre n'est regonflé.
- 18 déc. 2026, Inspecteur fichier local (Fenêtre >
  Inspecteur / Ctrl+I : carte modale défilante Fichier/
  Vidéo/Audio/Sous-titres/Chapitres, vraies propriétés
  libmpv, rafraîchissement 1×/s et collecte complète 5 s
  panneau ouvert, Échap/Ctrl+I/clic hors carte, modale
  inerte fermée) : **≈ 72 %**, arrondi prudent inchangé.
  Recalcul sans gonfler, à partir des catégories
  précédentes (visuel 63, menus 85, fonctions 91,
  animations 82, sidebars/réglages 66, musique/mini 40,
  lancement 55 ; total ≈ 72,3) : inspecteur, gain plein
  estimé fonctions +2 (91 → 93, une fenêtre IINA entière
  qui n'était qu'une notice de mesures), non prouvé PC
  compté à moitié, soit fonctions +1 (91 → 92, +0,2 au
  total). Catégories : visuel 63, menus 85, fonctions 92,
  animations 82, sidebars/réglages 66, musique/mini 40,
  lancement 55. Détail pondéré : 63×25 + 85×15 + 92×20 +
  82×10 + 66×15 + 40×5 + 55×10 = 7 250/100 ≈ 72,5,
  annoncé **≈ 72 %** par prudence (moitié PC de
  l'inspecteur et des morceaux précédents toujours en
  attente des tests chez Redouane) ; rien d'autre n'est
  regonflé.
- 18 déc. 2026, Mode musique complet local (carré 300
  premier plan non redimensionnable ancré zone de travail
  du moniteur réel, pochette intégrée ou panda centre,
  titre/artiste métadonnées, barre compacte, MP3
  automatique, retour exact taille/position, mini/PiP
  suspendu, plein écran/maximisé différés) : **≈ 73 %**.
  Recalcul sans gonfler, à partir des catégories
  précédentes (visuel 63, menus 85, fonctions 92,
  animations 82, sidebars/réglages 66, musique/mini 40,
  lancement 55 ; total ≈ 72,5) : mode musique, gain plein
  estimé musique/mini +25 (40 → 65, le mode musique IINA
  entier qui n'était qu'une bascule, mini rendu exact ;
  PiP reste le mini, pas une vraie incrustation), non
  prouvé PC compté à moitié, soit musique/mini +12
  (40 → 52, +0,6 au total). Catégories : visuel 63,
  menus 85, fonctions 92, animations 82,
  sidebars/réglages 66, musique/mini 52, lancement 55.
  Détail pondéré : 63×25 + 85×15 + 92×20 + 82×10 +
  66×15 + 52×5 + 55×10 = 7 310/100 ≈ 73,1, annoncé
  **≈ 73 %**. Les moitiés restantes du mode musique, de
  l'inspecteur, de l'historique, de l'instance unique et
  de l'OSC dockée attendent les tests chez Redouane ;
  rien d'autre n'est regonflé.
- 18 déc. 2026 soir, sidebar redimensionnable au glisser
  locale (prise 12 px bord gauche, curseur ew-resize,
  filet bleu Pandia, bornes 300–500 du réglage existant,
  conversion k, plafond 90 % sans écrasement en petite
  fenêtre, inerte en carré musique 300 et panneau fermé,
  persistance à la fin du geste, double-clic retour 360,
  annulation/Échap restauration sans écriture) : **≈ 73 %**,
  arrondi inchangé. Recalcul sans gonfler, à partir des
  catégories précédentes (visuel 63, menus 85, fonctions
  92, animations 82, sidebars/réglages 66, musique/mini
  52, lancement 55 ; total ≈ 73,1) : glisser de sidebar,
  gain plein estimé sidebars/réglages +4 (66 → 70, le
  redimensionnement façon IINA qui manquait aux sidebars
  déjà présentes, pas un panneau nouveau), non prouvé PC
  compté à moitié, soit sidebars/réglages +2 (66 → 68,
  +0,3 au total). Catégories : visuel 63, menus 85,
  fonctions 92, animations 82, sidebars/réglages 68,
  musique/mini 52, lancement 55. Détail pondéré :
  63×25 + 85×15 + 92×20 + 82×10 + 68×15 + 52×5 + 55×10
  = 7 340/100 ≈ 73,4, annoncé **≈ 73 %** par prudence.
  La moitié restante du glisser et celles des morceaux
  précédents attendent les tests chez Redouane ; rien
  d'autre n'est regonflé.
- 18 déc. 2026 soir, carte À propos locale (Pandia > À
  propos : carte modale centrée panda détouré, nom, version
  réelle du Cargo en bleu Pandia, accroche, crédits
  libmpv/Slint/Rust et référence IINA 1.5.2 honnêtes FR/EN,
  note aucun asset Apple/IINA repris, Échap/Entrée/clic hors
  carte/Fermer, contenu défilant en petite fenêtre, modale
  inerte fermée, exclusion mutuelle ; plus aucun numéro de
  version recopié en dur, accueil et diagnostic compris) :
  **≈ 73 %**, arrondi prudent inchangé. Recalcul sans
  gonfler, à partir des catégories précédentes (visuel 63,
  menus 85, fonctions 92, animations 82, sidebars/réglages
  68, musique/mini 52, lancement 55 ; total ≈ 73,4) : carte
  À propos, gain plein estimé lancement +2 (55 → 57, la
  fenêtre à propos/version du point 4 de la liste
  lancement ; notes de version et fenêtre système séparée
  absentes, pas plus), non prouvée PC comptée à moitié,
  soit lancement +1 (55 → 56, +0,1 au total). Catégories :
  visuel 63, menus 85, fonctions 92, animations 82,
  sidebars/réglages 68, musique/mini 52, lancement 56.
  Détail pondéré : 63×25 + 85×15 + 92×20 + 82×10 + 68×15
  + 52×5 + 56×10 = 7 350/100 ≈ 73,5, annoncé **≈ 73 %**
  par prudence (moitiés PC des morceaux précédents toujours
  en attente). Audit conseil et push par le parent ;
  rien d'autre n'est regonflé.
- 18 déc. 2026 soir, menu contextuel clic droit sur la
  vidéo local (ancré au point du clic borné dans la
  fenêtre, titre Pandia bleu + panda détouré, actions
  reprises par id des menus existants — pause, épisode
  suivant/précédent, plein écran, PiP, mode musique,
  pistes audio/sous-titres en cascade, muet, format,
  rognage, capture, inspecteur, préférences — zéro action
  morte, navigation clavier/souris partagée, Échap et
  clic extérieur sans pause, clic droit extérieur qui
  déplace le menu, garde modales/accueil, panneaux fermés
  inertes visible retardé + enabled gaté) : **≈ 74 %**.
  Recalcul sans gonfler, à partir des catégories
  précédentes (visuel 63, menus 85, fonctions 92,
  animations 82, sidebars/réglages 68, musique/mini 52,
  lancement 56 ; total ≈ 73,5) : menu contextuel vidéo,
  gain plein estimé menus +2 (85 → 87, le menu contextuel
  qui manquait aux menus déjà complets ; fonctions
  inchangées, aucune action nouvelle, et les contextuels
  playlist/historique IINA restent absents), non prouvé PC
  compté à moitié, soit menus +1 (85 → 86, +0,15 au
  total). Catégories : visuel 63, menus 86, fonctions 92,
  animations 82, sidebars/réglages 68, musique/mini 52,
  lancement 56. Détail pondéré : 63×25 + 86×15 + 92×20 +
  82×10 + 68×15 + 52×5 + 56×10 = 7 365/100 ≈ 73,65,
  annoncé **≈ 74 %** (la moitié restante du contextuel et
  celles des morceaux précédents attendent les tests chez
  Redouane ; rien d'autre n'est regonflé).
- 18 déc. 2026 soir, menus contextuels playlist et
  historique locaux (clic droit sur une ligne, ancré au
  clic borné fenêtre, titre bleu Pandia + panda détouré ;
  playlist Lire coché si en cours, Monter/Descendre grisés
  aux bornes avec raison, Retirer de la liste ; historique
  Ouvrir, Retirer de l'historique ; zéro action nouvelle,
  redispatch vers panel-item/playlist-action/history-remove
  existants, cible revérifiée par empreinte de liste, garde
  panneau/modales sans média exigé, clavier complet,
  overlay inerte fermé) : **≈ 74 %**, arrondi inchangé.
  Recalcul sans gonfler, à partir des catégories
  précédentes (visuel 63, menus 86, fonctions 92,
  animations 82, sidebars/réglages 68, musique/mini 52,
  lancement 56 ; total ≈ 73,65) : menus de ligne, gain
  plein estimé menus +2 (86 → 88, les contextuels
  playlist/historique qui restaient absents après celui de
  la vidéo ; fonctions inchangées, aucune action nouvelle,
  sélection multiple et glisser de réordonnancement IINA
  toujours absents), non prouvé PC compté à moitié, soit
  menus +1 (86 → 87, +0,15 au total). Catégories : visuel
  63, menus 87, fonctions 92, animations 82,
  sidebars/réglages 68, musique/mini 52, lancement 56.
  Détail pondéré : 63×25 + 87×15 + 92×20 + 82×10 + 68×15
  + 52×5 + 56×10 = 7 380/100 ≈ 73,8, annoncé **≈ 74 %**
  (la moitié restante des contextuels et celles des
  morceaux précédents attendent les tests chez Redouane ;
  rien d'autre n'est regonflé).
- 18 déc. 2026 soir, glisser-déposer de réordonnancement
  playlist local (glisser vertical d'une ligne façon
  IINA, seuil 6 px clic/glisser, un rang par pas de
  36 px cible bornée, indicateur bleu Pandia + fantôme
  sans TouchArea, curseur grab/grabbing, boutons de
  survol inertes pendant le geste, dépôt synchronisé
  libmpv par le même plan_reorder que monter/descendre
  avec relecture, relâchement sans lecture, Échap/clic
  droit annulent, sortie de colonne annule le dépôt,
  auto-défilement aux bords, doublons et élément en
  cours suivis par position jamais par chemin) :
  **≈ 74 %**, arrondi prudent inchangé. Recalcul sans
  gonfler, à partir des catégories précédentes (visuel
  63, menus 87, fonctions 92, animations 82,
  sidebars/réglages 68, musique/mini 52, lancement 56 ;
  total ≈ 73,8) : glisser playlist, gain plein estimé
  sidebars/réglages +2 (68 → 70, le glisser de
  réordonnancement IINA qui manquait à la sidebar
  playlist déjà gérable ; sélection multiple toujours
  absente), non prouvé PC compté à moitié, soit
  sidebars/réglages +1 (68 → 69, +0,15 au total).
  Catégories : visuel 63, menus 87, fonctions 92,
  animations 82, sidebars/réglages 69, musique/mini 52,
  lancement 56. Détail pondéré : 63×25 + 87×15 + 92×20
  + 82×10 + 69×15 + 52×5 + 56×10 = 7 395/100 ≈ 73,95,
  annoncé **≈ 74 %** par prudence (la moitié restante du
  glisser et celles des morceaux précédents attendent
  les tests chez Redouane ; rien d'autre n'est
  regonflé).
- 18 déc. 2026 soir, OSD heure actuelle touche O +
  étiquette durée cliquable totale/restant persistée
  (menu Lecture et contextuel vidéo « Afficher l'heure »,
  heure locale système jamais UTC déguisé, flux sans
  durée honnête, zone durée gatée barre visible) :
  **≈ 74 %**, arrondi prudent inchangé. Recalcul sans
  gonfler, à partir des catégories précédentes (visuel
  63, menus 87, fonctions 92, animations 82,
  sidebars/réglages 69, musique/mini 52, lancement 56 ;
  total ≈ 73,95) : gain plein estimé fonctions +1
  (92 → 93, heure OSD et restant cliquable IINA qui
  manquaient ; OSD panneau séparé et heure+batterie
  plein écran toujours absents), non prouvé PC compté à
  moitié, soit fonctions +0,5 (92 → 92,5, +0,10 au
  total). Catégories : visuel 63, menus 87, fonctions
  92,5, animations 82, sidebars/réglages 69,
  musique/mini 52, lancement 56. Détail pondéré :
  63×25 + 87×15 + 92,5×20 + 82×10 + 69×15 + 52×5 +
  56×10 = 7 405/100 ≈ 74,05, annoncé **≈ 74 %** par
  prudence (la moitié restante de ce morceau et celles
  des morceaux précédents attendent les tests chez
  Redouane ; rien d'autre n'est regonflé).
- 18 déc. 2026 soir, notes de version locales dans la
  carte À propos (titre composé de la version réelle du
  Cargo avec mention « en construction » FR/EN, six
  nouveautés récentes en puces défilantes sous les
  crédits, aucune zone tactile nouvelle, modale inerte
  fermée inchangée) : **≈ 74 %**, arrondi prudent
  inchangé. Recalcul sans gonfler, à partir des
  catégories précédentes (visuel 63, menus 87, fonctions
  92,5, animations 82, sidebars/réglages 69,
  musique/mini 52, lancement 56 ; total ≈ 74,05) : notes
  de version, gain plein estimé lancement +1 (56 → 57,
  la moitié restante du point 4 « À propos / notes de
  version » ; fenêtre séparée et historique par version
  publiée toujours absents), non prouvées PC comptées à
  moitié, soit lancement +0,5 (56 → 56,5, +0,05 au
  total). Catégories : visuel 63, menus 87, fonctions
  92,5, animations 82, sidebars/réglages 69,
  musique/mini 52, lancement 56,5. Détail pondéré :
  63×25 + 87×15 + 92,5×20 + 82×10 + 69×15 + 52×5 +
  56,5×10 = 7 410/100 ≈ 74,10, annoncé **≈ 74 %** par
  prudence (la moitié restante de ce morceau et celles
  des morceaux précédents attendent les tests chez
  Redouane ; rien d'autre n'est regonflé).
- 18 déc. 2026 soir, heure + batterie en plein écran
  façon IINA (pilule haut-droite liée à la visibilité
  OSC, dockée haute permanente sous la barre sans
  recouvrement, sidebar décalée, musique/mini exclus,
  aucune TouchArea, fondu Animations ; batterie Windows
  réelle GetSystemPowerStatus, PC fixe heure seule
  honnête, charge/branchée dites FR/EN) : **≈ 74 %**,
  arrondi prudent inchangé. Recalcul sans gonfler, à
  partir des catégories précédentes (visuel 63, menus
  87, fonctions 92,5, animations 82, sidebars/réglages
  69, musique/mini 52, lancement 56,5 ; total ≈ 74,10) :
  gain plein estimé fonctions +0,5 (92,5 → 93,
  l'heure+batterie plein écran qui manquait ; OSD en
  panneau séparé toujours absent), non prouvé PC compté
  à moitié, soit fonctions +0,25 (92,5 → 92,75, +0,05
  au total). Catégories : visuel 63, menus 87,
  fonctions 92,75, animations 82, sidebars/réglages 69,
  musique/mini 52, lancement 56,5. Détail pondéré :
  63×25 + 87×15 + 92,75×20 + 82×10 + 69×15 + 52×5 +
  56,5×10 = 7 415/100 ≈ 74,15, annoncé **≈ 74 %** par
  prudence (la moitié restante de ce morceau et celles
  des morceaux précédents attendent les tests chez
  Redouane ; rien d'autre n'est regonflé).
- 18 déc. 2026 soir, touches média Windows façon IINA
  (lecture/pause, suivant, précédent, stop via
  RegisterHotKey thread dédié MOD_NOREPEAT, seulement
  média ouvert donc aucun vol sans média/fermé,
  redispatch des actions existantes, stop = fermer
  playlist conservée, modales d'édition protégées,
  touche prise partielle + notice + retry, thread mort
  annoncé ; arbitrage SMTC absent, limite documentée) :
  **≈ 74 %**, arrondi prudent inchangé. Recalcul sans
  gonfler, à partir des catégories précédentes (visuel
  63, menus 87, fonctions 92,75, animations 82,
  sidebars/réglages 69, musique/mini 52, lancement
  56,5 ; total ≈ 74,15) : gain plein estimé fonctions
  +0,5 (92,75 → 93,25, touches média IINA qui
  manquaient ; arbitrage Now Playing/SMTC toujours
  absent), non prouvé PC compté à moitié, soit
  fonctions +0,25 (92,75 → 93, +0,05 au total).
  Catégories : visuel 63, menus 87, fonctions 93,
  animations 82, sidebars/réglages 69, musique/mini
  52, lancement 56,5. Détail pondéré : 63×25 + 87×15 +
  93×20 + 82×10 + 69×15 + 52×5 + 56,5×10 =
  7 420/100 ≈ 74,20, annoncé **≈ 74 %** par prudence
  (la moitié restante de ce morceau et celles des
  morceaux précédents attendent les tests chez
  Redouane ; rien d'autre n'est regonflé).
- 18 déc. 2026 soir, réglages OSD façon IINA
  (Réglages > Interface > Affichage à l'écran : messages
  courants activables, début/reprise et saut « Aller à… »
  masquables séparément, délai 1–10 s défaut 3, taille
  texte 10–24 px défaut 14 rendu historique inchangé ;
  erreurs et confirmations toujours affichées, notice
  unique donc délai/taille pour tous les messages,
  assainissement NaN/clamps, module pur
  `osd_settings.rs`) : **≈ 74 %**, arrondi prudent
  inchangé. Recalcul sans gonfler, à partir des
  catégories précédentes (visuel 63, menus 87, fonctions
  93, animations 82, sidebars/réglages 69, musique/mini
  52, lancement 56,5 ; total ≈ 74,20) : gain plein estimé
  sidebars/réglages +1 (69 → 70, réglages OSD IINA qui
  manquaient ; catégories pause/vitesse et OSD panneau
  séparé toujours absents), non prouvé PC compté à
  moitié, soit sidebars/réglages +0,5 (69 → 69,5, +0,075
  au total). Catégories : visuel 63, menus 87, fonctions
  93, animations 82, sidebars/réglages 69,5,
  musique/mini 52, lancement 56,5. Détail pondéré :
  63×25 + 87×15 + 93×20 + 82×10 + 69,5×15 + 52×5 +
  56,5×10 = 7 427,5/100 ≈ 74,28, annoncé **≈ 74 %** par
  prudence (la moitié restante attend le test chez
  Redouane ; rien d'autre n'est regonflé).
- 18 déc. 2026 soir, correctif écran noir au lancement
  (bug prouvé chez Redouane, deux lancements MKV en
  argument = écran noir, même fichier ouvert ensuite
  dans l'app = fluide ; cause : loadfile avant
  app.run()/contexte de rendu libmpv, que la doc exige
  avant la lecture ; lancement et instance unique
  attendent RENDER_SETTLED, filet 5 s journalisé,
  garde fenêtre vivante) : **≈ 74 %**, inchangé
  (réparation, aucun gain de ressemblance compté).
- 19 déc. 2026 nuit, déclencheur mise à jour locale dans
  l'app (menu Pandia > Rechercher des mises à jour… activé,
  choix d'un paquet local vérifié, confirmation, relais
  visible fermeture → update.ps1 installé de confiance →
  relance ; aucun canal réseau inventé) : **≈ 74 %**,
  arrondi prudent inchangé. Recalcul : lancement 56,5,
  gain plein estimé +2 (56,5 → 58,5, le déclencheur IINA
  qui manquait ; canal réseau et vérification au démarrage
  toujours absents), non prouvé PC compté à moitié, soit
  lancement +1 (56,5 → 57,5, +0,10 au total ≈ 74,3).
  Distribuable suivi séparément : environ 55 % → 56 %.
- 19 déc. 2026 nuit, bouton Applications par défaut
  Windows (Réglages > Général, pied de panneau bleu
  Pandia : ouvre `ms-settings:defaultapps` ciblé
  `registeredAppUser=PandiaNeuf` quand l'enregistrement
  opt-in existe, repli page générale, choix jamais forcé,
  notice FR/EN, aucun `UserChoice`) : **≈ 74 %**, arrondi
  prudent inchangé. Recalcul : lancement 57,5, gain plein
  estimé +1 (57,5 → 58,5, le geste « lecteur par défaut »
  depuis l'app qui manquait ; preuve à l'écran et page
  ciblée réelle toujours à confirmer chez Redouane), non
  prouvé PC compté à moitié, soit lancement +0,5
  (57,5 → 58, +0,05 au total ≈ 74,4). Distribuable suivi
  séparément : environ 56 % → 57 %.
- 19 déc. 2026 nuit, diagnostic support copiable complet
  sans donnée personnelle (version, système, copie
  installée, moteur, hwdec liste blanche, média, rendu ;
  copie hors thread UI bornée) : **≈ 74 %**, arrondi
  prudent inchangé (support, pas un écran IINA).
  Distribuable suivi séparément : environ 57 % → 58 %.
- 19 déc. 2026 nuit, SMTC / Now Playing Windows façon
  IINA (overlay système titre/artiste/album, état,
  position/durée, boutons play/pause/suivant/
  précédent/stop vers actions existantes, arbitrage
  Windows avec hotkeys désinscrits anti double
  bascule et repli hotkeys si SMTC indisponible,
  désactivé sans média ; pochette overlay absente,
  limite documentée) : **≈ 74 %**, arrondi prudent
  inchangé. Recalcul : fonctions 93, gain plein
  estimé +0,5 (93 → 93,5, l'arbitrage Now Playing
  qui manquait aux touches média ; pochette overlay
  toujours absente), non prouvé PC compté à moitié,
  soit fonctions +0,25 (93 → 93,25, +0,05 au total
  ≈ 74,5). Distribuable suivi séparément : environ
  60 % inchangé.
- 19 déc. 2026 nuit, paquet portable prêt à extraire
  (`package.ps1 -Portable`, marqueur inclus et vérifié
  hash + contenu, jamais copié en installation) :
  **≈ 74 %**, arrondi prudent inchangé (distribuable,
  pas un écran IINA). Distribuable suivi séparément :
  environ 60 % → 61 %.
- 19 déc. 2026 nuit, playlists locales ouvrables
  (`.m3u`/`.m3u8`/`.pls` dépliées au lancement, au dépôt
  et au dialogue Ouvrir ; relatifs résolus, encodages
  anciens, anti-cycle borné ; export et sauvegarde
  playlist en écriture atomique) : **≈ 74 %**, arrondi
  prudent inchangé. Recalcul : fonctions 93,25, gain
  plein estimé +0,5 (rouvrir la playlist enregistrée,
  boucle cassée avant ; titres EXTINF et entrées
  absentes grisées toujours absents), non prouvé PC
  compté à moitié, soit fonctions +0,25 (93,25 → 93,5,
  +0,05 au total ≈ 74,5). Distribuable suivi
  séparément : environ 61 % → 62 %.
- 19 déc. 2026 nuit, accessibilité Windows UIA/Narrator
  (feature Slint AccessKit, rôles/libellés/actions sur
  accueil/transport/menus/sidebar/modales, curseurs seek/
  volume/largeur sidebar réels, lignes PanelRow typées,
  surfaces fermées hors arbre UIA, OSD live unique) :
  **≈ 74 %**, arrondi prudent inchangé. Recalcul :
  fonctions 93,5, gain plein estimé +0,5 (piège
  UIA/Narrator du cahier traité ; preuve Narrator réelle
  absente), non prouvé PC compté à moitié, soit
  fonctions +0,25 (93,5 → 93,75, +0,05 au total
  ≈ 74,6). Distribuable suivi séparément : environ
  62 % → 63 %.
- 19 déc. 2026 matin, titres de playlist de bout en bout
  (`#EXTINF`/`TitleN` repris à l'import, affichés sidebar
  avec durée, export `.m3u` en `#EXTINF`, boucle
  enregistrer → rouvrir fermée, titres assainis) :
  **≈ 74 %**, arrondi prudent inchangé. Recalcul :
  fonctions 93,75, gain plein estimé +0,25 (titres
  EXTINF, reste du morceau playlists ; entrées absentes
  grisées toujours absentes), non prouvé PC compté à
  moitié, soit fonctions +0,125 (93,75 → 93,875,
  +0,025 au total ≈ 74,6). Distribuable suivi
  séparément : environ 63 % inchangé.
- 19 déc. 2026 midi, entrées de playlist absentes
  grisées façon IINA (import m3u/m3u8/pls gardé visible
  grisé non lisible retirable, clic notice sans crash,
  suivant/précédent/enchaînement sautent les absents,
  menus et Narrator cohérents) : **≈ 74 %**, arrondi
  prudent inchangé. Recalcul : fonctions 93,875, gain
  plein estimé +0,25 (absentes grisées, dernière
  faiblesse nommée du morceau playlists ; liste
  imbriquée absente toujours ignorée), non prouvé PC
  compté à moitié, soit fonctions +0,125
  (93,875 → 94, +0,025 au total ≈ 74,6).
  Distribuable suivi séparément : environ 63 %
  inchangé.
- 19 déc. 2026 midi, listes dans dossier déposé +
  adresse locale (listes du dossier dépliées ordre/
  titres d'abord, absents grisés, directs ensuite sans
  doublon, chemin .m3u tapé déplié, HLS intact) :
  **≈ 74 %**, arrondi prudent inchangé. Recalcul :
  fonctions 94, gain plein estimé +0,25 (dernières
  faiblesses nommées des morceaux playlists), non
  prouvé PC compté à moitié, soit fonctions +0,125
  (94 → 94,125, +0,025 au total ≈ 74,7).
  Distribuable suivi séparément : environ 63 %
  inchangé.
- 19 déc. 2026 midi, veille inhibée pendant la lecture
  (`SetThreadExecutionState` : vidéo visible écran+système,
  audio/minimisé/carré musique système seul, pause/accueil/
  réglage coupé/fermeture relâchent, réglage persisté relu
  en direct, propriétaire de thread mécanique, diagnostic
  liste blanche) : **≈ 74 %**, arrondi prudent inchangé.
  Recalcul : fonctions 94,125, gain plein estimé +0,25
  (piège veille du cahier traité ; écran de veille strict
  et Modern Standby non garantis), non prouvé PC compté à
  moitié, soit fonctions +0,125 (94,125 → 94,25, +0,025
  au total ≈ 74,7). Distribuable suivi séparément :
  environ 63 % → 64 %.
- 19 déc. 2026 midi, pochette overlay SMTC + avance/
  retour rapide (extraction MP3/FLAC/M4A bornée,
  flux mémoire WinRT, référence gardée vivante,
  extraction hors thread UI, boutons ±5 s vers
  actions existantes ; MKV/flux sans pochette,
  overlay texte) : **≈ 74 %**, arrondi prudent
  inchangé. Recalcul : fonctions 94,25, gain plein
  estimé +0,5 (Now Playing complet, dernière limite
  nommée du morceau SMTC ; preuve écran absente),
  non prouvé PC compté à moitié, soit fonctions
  +0,25 (94,25 → 94,5, +0,05 au total ≈ 74,8).
  Distribuable suivi séparément : environ 64 % → 65 %.
- 19 déc. 2026 après-midi, identité Shell / Jump List
  Windows (AppUserModelID stable processus + raccourcis
  installés, récents Windows seulement pour un média
  local confirmé chargé et historique activé, jamais en
  portable ; effacement par élément impossible côté
  Windows, limite dite) : **≈ 74 %**, arrondi prudent
  inchangé (équivalent Dock/récents, gain pondéré
  inférieur à 0,1 et non prouvé PC). Distribuable suivi
  séparément : environ 66 %, inchangé tant que
  re-audit du conseil et preuve PC absents (+1
  seulement ensuite, conditionnel, pas compté).
- 19 déc. 2026 après-midi, Jump List finalisée après
  trois tours de corrections : re-audits du conseil
  arbitrés 9,2 et 9,2, note du morceau **9,2/10**,
  561 tests verts en local (541 bibliothèque + 20
  binaire), ressemblance **≈ 74 %** inchangée à
  l'arrondi prudent. Distribuable suivi séparément :
  environ **66 % avant preuve PC** ; +1 conditionnel
  (67 %) seulement si la preuve PC en profil isolé
  réussit, pas compté d'avance. Limites : Jump List
  visuelle à l'œil de Redouane, retrait par élément
  Windows non branché, identité FileLoaded indirecte.
- 19 déc. 2026 après-midi, barre du bas playlist complète
  façon IINA locale (boucle exclusive éteinte/fichier/liste
  partagée menus Lecture et pied de playlist, mode relu
  dans libmpv et pose revérifiée avec retour arrière —
  corrige l'ancien cycle indépendant qui laissait le
  modèle croire la boucle éteinte ; tri par nom/chemin
  naturel accents pliés et 2 avant 10, synchronisé libmpv
  comme le glisser, indicateur de tri actif qui s'éteint
  dès que l'ordre change autrement ; ajouter des fichiers
  en file sans voler la lecture, doublons dits ; durée
  totale honnête plancher « ≥ » si inconnues partielles,
  « durée inconnue » si aucune ; mélanger/vider inchangés ;
  pas de sélection multiple donc pas de bouton Retirer au
  pied, retrait par survol/contextuel) : **≈ 75 %**.
  Recalcul sans gonfler, à partir des catégories
  précédentes (visuel 63, menus 87, fonctions 94,5,
  animations 82, sidebars/réglages 69,5, musique/mini 52,
  lancement 58 ; total ≈ 74,7) : barre du bas, gain plein
  estimé sidebars/réglages +2 (69,5 → 71,5, la barre du
  bas du cahier §6 qui manquait à la sidebar playlist ;
  sélection/retirer au pied toujours absents) et fonctions
  +0,5 (94,5 → 95, boucle enfin cohérente menus/pied/
  suivant-précédent et tri/ajout réels), non prouvé PC
  compté à moitié, soit sidebars/réglages +1 (→ 70,5) et
  fonctions +0,25 (→ 94,75). Détail pondéré : 63×25 +
  87×15 + 94,75×20 + 82×10 + 70,5×15 + 52×5 + 58×10 =
  7 492,5/100 ≈ 74,9, annoncé **≈ 75 %**. Distribuable
  suivi séparément : environ 68 %, inchangé (morceau
  ressemblance, pas distribution).
- 19 déc. 2026 après-midi, sélection multiple playlist
  façon IINA locale (Ctrl+clic bascule, Maj+clic plage
  depuis ancre, Ctrl+Maj union, clic simple lit et
  sélectionne la ligne ; sélection bordure blanche sur
  fond blanc translucide distincte du bleu du courant ;
  bouton Retirer (N) au pied actif si sélection, pied
  nombre + durée de sélection honnête plancher « ≥ » ;
  Suppr retire la sélection de la liste jamais les
  fichiers, Échap efface la sélection sans pause ni
  fermeture ; identité stable par clé de chemin à
  travers tri/mélange/glisser/resync, purge des partis ;
  retrait du courant par bascule libmpv sur le prochain
  lisible puis retraits décroissants relus ; Narrator
  item-selected = sélection, description sélectionné/
  non) : **≈ 75 %**. Recalcul sans gonfler, catégories
  précédentes (visuel 63, menus 87, fonctions 94,75,
  animations 82, sidebars/réglages 70,5, musique/mini 52,
  lancement 58 ; total ≈ 74,9) : gain plein estimé
  sidebars/réglages +1,5 (70,5 → 72, la sélection/
  retirer au pied qui manquait à la barre du bas) et
  fonctions +0,25 (94,75 → 95), non prouvé PC compté à
  moitié, soit sidebars/réglages +0,75 (→ 71,25) et
  fonctions +0,125 (→ 94,875). Détail pondéré : 63×25 +
  87×15 + 94,875×20 + 82×10 + 71,25×15 + 52×5 + 58×10 =
  7 506,25/100 ≈ 75,1, annoncé **≈ 75 %**. Distribuable
  suivi séparément : environ 68 %, inchangé (morceau
  ressemblance, pas distribution).
- 19 déc. 2026 après-midi, déplacement sélection au
  clavier/menu + indicateur bord de bloc locaux
  (Alt+Haut/Bas vrai pas par élément, trous éparse
  préservés ; menu Monter/Descendre les N grisé si
  aucun ne peut avancer ; deux filets aux bords réels
  du bloc groupé déposé, rang publié par ligne) :
  **≈ 75 %**, arrondi prudent inchangé (fermeture de
  limites du glisser multi-lignes déjà compté, gain
  pondéré inférieur à l'arrondi, non prouvé PC).
  Distribuable suivi séparément : environ 68 %,
  inchangé.
- 19 déc. 2026 après-midi, notices tierces complètes
  (254 composants du graphe Windows réel, 60 textes de
  licence complets dédupliqués, AccessKit couvert par
  textes canoniques joints, dérive verrouillée par
  empreinte Cargo.lock, câblées package/install/update/
  uninstall) : **≈ 75 %**, arrondi prudent inchangé
  (morceau distribuable, aucun gain de ressemblance
  compté). Distribuable suivi séparément : environ
  68 % → 69 % (+1, notices Rust joignables au paquet ;
  restent canal réseau, signature, licence produit à
  choisir, provenance libmpv/FFmpeg, preuve autre PC).
- 19 déc. 2026 après-midi, zone basse musique façon IINA
  locale + correctif empreinte CRLF (pochette/panda en zone
  haute, zone basse permanente 72 pleine largeur : titre
  gras 13 défilant si trop long + artiste 11 au repos,
  contrôles au survol fondu 200 ms — haut-parleur 24,
  transport 28, bascules 18 playlist/pochette/retour —,
  progression et temps toujours visibles, volume en pilule
  popover rayon 18 curseur + valeur fermable Échap,
  pochette masquable seulement si réelle, retour exact ;
  playlist encore en sidebar par-dessus, pas la liste
  dépliée hauteur 300 du cahier §8, menus Windows au
  survol conservés ; empreinte Cargo.lock normalisée
  CRLF/CR → LF des deux côtés + eol=lf, régression testée) :
  **≈ 75 %**, arrondi prudent inchangé. Recalcul sans
  gonfler, catégories précédentes (visuel 63, menus 87,
  fonctions 94,875, animations 82, sidebars/réglages 71,25,
  musique/mini 52, lancement 58 ; total ≈ 75,1) : gain plein
  estimé musique/mini +16 (52 → 68, la zone basse §8 qui
  manquait ; liste dépliée et menus restent), non prouvé PC
  compté à moitié, soit musique/mini +8 (→ 60, +0,4 au
  total ≈ 75,5), annoncé **≈ 75 %** par prudence.
  Distribuable suivi séparément : environ 69 %, inchangé
  (correctif CRLF = réparation des notices, preuve paquet
  chez Redouane encore à faire).
- 19 déc. 2026 soir, playlist musique dépliée hauteur
  300 façon IINA locale (fenêtre 300×300 → 300×600,
  carré pochette + zone basse 72 inchangé en haut,
  liste pleine largeur dessous glissement 240 ms,
  onglets playlist/chapitres visibles, mêmes lignes/
  barre du bas/pied réutilisés, ancrage bas conservé
  ou grandit vers le bas si place, écran bas borné,
  mini depuis déplié puis retour déplié, marge vidéo
  basse libmpv pochette dans le carré ; hauteur fixe,
  fenêtre instantanée, menus au survol restent) :
  **≈ 76 %**. Recalcul sans gonfler, catégories
  précédentes (visuel 63, menus 87, fonctions 94,875,
  animations 82, sidebars/réglages 71,25,
  musique/mini 60, lancement 58 ; total ≈ 75,5) :
  gain plein estimé musique/mini +14 (60 → 74 en
  valeur pleine de la catégorie, la liste dépliée §8
  qui manquait après la zone basse ; PiP vrai et
  redimensionnement liste restent absents), non
  prouvé PC compté à moitié, soit musique/mini +7
  (→ 67, +0,35 au total ≈ 75,9), annoncé **≈ 76 %**.
  Distribuable suivi séparément : environ 69 %,
  inchangé (morceau ressemblance).
- 19 déc. 2026 soir, position sidebar gauche/droite
  façon IINA locale (réglage persisté défaut droite,
  clic réglages rapides bascule en saut direct,
  glissement 240 ms du côté choisi, prise bord libre
  glisser miroir 300–500 plafond 90 %, OSC dockée et
  flottante centrée dans la zone vidéo restante, bulle
  seek et heure plein écran mirées, musique dépliée
  pleine largeur inchangée ; un seul panneau, pas de
  position par type ni deux sidebars simultanées) :
  **≈ 76 %**, arrondi prudent inchangé. Recalcul sans
  gonfler, catégories précédentes (visuel 63, menus 87,
  fonctions 94,875, animations 82, sidebars/réglages
  71,25, musique/mini 67, lancement 58 ; total ≈ 75,9) :
  gain plein estimé visuel +2 (flottante recentrée zone)
  et sidebars/réglages +3 (position Layout), non prouvé
  PC compté à moitié, soit visuel 64, sidebars/réglages
  72,75, total ≈ 76,4, annoncé **≈ 76 %** par prudence.
  Distribuable suivi séparément : environ 69 %,
  inchangé (morceau ressemblance).
- 19 déc. 2026 soir, OSD enrichi à progression façon
  IINA local (barre bleue enfant des deux pilules OSD,
  volume max réel 50–200 repère 100 %, muet observé
  niveau grisé, vitesse log2 repère 1×, saut clavier
  temps+%+barre, catégories réglables, optimiste
  chaîné, génération expiration, fondu aligné) :
  **≈ 77 %**. Recalcul sans gonfler, catégories
  précédentes (visuel 64, menus 87, fonctions 94,875,
  animations 82, sidebars/réglages 72,75,
  musique/mini 67, lancement 58 ; total ≈ 76,4) :
  gain plein estimé visuel +3 (OSD progression §9 qui
  manquait) et fonctions +0,5, non prouvé PC compté à
  moitié, soit visuel 65,5, fonctions 95,125, total
  ≈ 76,8, annoncé **≈ 77 %**. Distribuable suivi
  séparément : environ 69 %, inchangé.
- 19 déc. 2026 soir, hauteur playlist musique
  redimensionnable façon IINA locale (prise bord bas,
  aperçu direct plancher 160, bornes 200–zone de travail,
  ancrage bas conservé, masquage auto sous 200 au
  relâchement préférence gardée, double-clic retour 300,
  Échap annule le geste, hauteur persistée réglage +
  curseur accessible, mini puis retour garde la hauteur,
  marge pochette suit la hauteur affichée ; fenêtre
  instantanée à l'ouverture et PiP vrai restent) :
  **≈ 77 %**, arrondi prudent inchangé. Recalcul sans
  gonfler, catégories précédentes (visuel 65,5, menus 87,
  fonctions 95,125, animations 82, sidebars/réglages
  72,75, musique/mini 67, lancement 58 ; total ≈ 76,8) :
  gain plein estimé musique/mini +6 (hauteur + masquage
  §8 qui manquaient après la liste dépliée), non prouvé
  PC compté à moitié, soit musique/mini 70, total
  ≈ 76,95, annoncé **≈ 77 %**. Distribuable suivi
  séparément : environ 69 %, inchangé (morceau
  ressemblance).
- 19 déc. 2026 soir, panneau Layout IINA local
  (bord-à-bord vidéo désactivable contenu hors sidebar
  par marges libmpv, interface compacte densité panneaux
  pas 29, ajuster fenêtre à la vidéo natif borné écran
  sidebar contenue point fixe ; compact OSC/menus absent,
  marge dès ouverture pendant glissement, Fit maximisé
  non recentré) : **≈ 77 %**, arrondi prudent inchangé.
  Recalcul sans gonfler, catégories précédentes
  (visuel 65,5, menus 87, fonctions 95,125,
  animations 82, sidebars/réglages 72,75,
  musique/mini 70, lancement 58 ; total ≈ 76,95) :
  gain plein estimé visuel +3, sidebars/réglages +3,
  fonctions +0,5, non prouvé PC compté à moitié, soit
  visuel 67, sidebars/réglages 74,25, fonctions 95,375,
  total ≈ 77,5, annoncé **≈ 77 %** par prudence.
  Distribuable suivi séparément : environ 69 %,
  inchangé (morceau ressemblance).
- 19 déc. 2026 soir, interface compacte complète OSC +
  menus locale (flottante 67 → 60, dockée 44 → 38, barre
  de menus 28 → 24, ligne de menu 30 → 26, deltas
  paddings cahier haut −4 bas −3, propriétés dérivées
  uniques, constantes 67/68 supprimées, modèle pur
  `chrome_density` ; musique 72 et pilule OSD non
  resserrées) : **≈ 78 %**. Recalcul sans gonfler,
  catégories précédentes (visuel 67, menus 87, fonctions
  95,375, animations 82, sidebars/réglages 74,25,
  musique/mini 70, lancement 58 ; total ≈ 77,5) : gain
  plein estimé visuel +2 et menus +1, non prouvé PC
  compté à moitié, soit visuel 68, menus 87,5, total
  ≈ 77,8, annoncé **≈ 78 %**. Distribuable suivi
  séparément : environ 69 %, inchangé (morceau
  ressemblance).
- 19 déc. 2026 soir, positions sidebar par famille
  (Layout Settings / Playlist-Chapitres séparées,
  migration ancien réglage, saut sans traversée,
  notice de bascule) : sidebars/réglages
  74,25 → 75,25 compté à moitié, recalcul
  ≈ 77,9, annoncé **≈ 78 %** inchangé à l'arrondi
  prudent. Distribuable ≈ 69 % inchangé.
- 19 déc. 2026 soir, musique sans titre/menus au survol
  façon IINA locale (cahier §8 boutons masqués : pochette
  pleine zone, titre/menus révélés bord haut 8 × k avec
  hystérésis 76 × k ou menu famille F10, contextuel sans
  barre, OSD 8/76 animé, aide du geste ; fenêtre
  instantanée et PiP vrai restent) : **≈ 78 %**, arrondi
  prudent inchangé. Recalcul sans gonfler, catégories
  précédentes (visuel 68, menus 87,5, fonctions 95,375,
  animations 82, sidebars/réglages 75,25, musique/mini 70,
  lancement 58 ; total ≈ 77,9) : gain plein estimé
  musique/mini +6 (limite menus au survol fermée) et
  visuel +2 (pochette pleine), non prouvé PC compté à
  moitié, soit musique/mini 73, visuel 69, total ≈ 78,3,
  annoncé **≈ 78 %** par prudence. Distribuable suivi
  séparément : environ 69 %, inchangé.
- 19 déc. 2026 soir, compact musique + pilule OSD
  locale (zone basse 72 → 65 deltas −4/−3, marge basse
  13 → 10, contrôles/textes inchangés, pilule OSD
  44 → 38 défaut et 58 → 49 avec barre, texte choisi
  gardé, propriétés dérivées uniques, normal inchangé ;
  gap titre→seek 5 et preuve écran restent) : **≈ 78 %**,
  arrondi prudent inchangé. Recalcul sans gonfler,
  catégories précédentes (visuel 69, menus 87,5,
  fonctions 95,375, animations 82, sidebars/réglages
  75,25, musique/mini 73, lancement 58 ; total ≈ 78,3) :
  gain plein estimé visuel +1 et musique/mini +2, non
  prouvé PC compté à moitié, soit visuel 69,5,
  musique/mini 74, total ≈ 78,5, annoncé **≈ 78 %** par
  prudence. Distribuable suivi séparément : environ
  69 %, inchangé (morceau ressemblance).
- 19 déc. 2026 soir, fenêtre musique animée locale
  (entrée/dépliage/repli/mini/retour glissent 240 ms
  ease-in-out, durée sidebar du cahier, courbe adaptation
  Windows nommée ; glisser du bord, recadrage externe et
  accueil instantanés, Animations coupées = instantané,
  contraintes à l'arrivée exacte, poll suspendu pendant,
  plein écran forcé annule ; déplacement manuel pendant
  les 240 ms écrasé, morph contenu à valider à l'œil) :
  **≈ 79 %**. Recalcul sans gonfler, catégories
  précédentes (visuel 69,5, menus 87,5, fonctions 95,375,
  animations 82, sidebars/réglages 75,25, musique/mini 74,
  lancement 58 ; total ≈ 78,6) : gain plein estimé
  animations +4 et musique/mini +2, non prouvé PC compté
  à moitié, soit animations 84, musique/mini 75, total
  ≈ 78,8, annoncé **≈ 79 %**. Distribuable suivi
  séparément : environ 69 %, inchangé (morceau
  ressemblance).
- 19 déc. 2026 soir, fenêtre musique animée suit la main
  locale (déplacement manuel pendant les 240 ms détecté
  position relue vs dernier rectangle posé, écart > 2 px
  logiques, départ+arrivée décalés du même delta, taille
  d'arrivée exacte gardée, lecture atomique, coordonnée
  aberrante rejetée ; bord tiré non suivi en taille, snap
  et boucle modale à valider à l'œil) : **≈ 79 %**,
  arrondi prudent inchangé. Recalcul sans gonfler,
  catégories précédentes (visuel 69,5, menus 87,5,
  fonctions 95,375, animations 84, sidebars/réglages
  75,25, musique/mini 75, lancement 58 ; total ≈ 78,8) :
  gain plein estimé animations +2, non prouvé PC compté
  à moitié, soit animations 85, total ≈ 78,9, annoncé
  **≈ 79 %**. Distribuable suivi séparément : environ
  69 %, inchangé (morceau ressemblance).
- 19 déc. 2026 soir, barre OSC flottante déplaçable locale
  (fond saisissable, aimantation centre 5 pt × k, bornée
  zone vidéo/fenêtre, persistée en %, double-clic retour
  50/90, bulle seek suit la barre ; saisie fond libre
  seulement, pas d'aimant vertical, preuve écran absente) :
  **≈ 79 %**, arrondi prudent inchangé. Recalcul sans
  gonfler, catégories précédentes (visuel 69,5, menus 87,5,
  fonctions 95,375, animations 85, sidebars/réglages 75,25,
  musique/mini 75, lancement 58 ; total ≈ 78,9) : gain plein
  estimé visuel +3, non prouvé PC compté à moitié, soit
  visuel 71, total ≈ 79,3, annoncé **≈ 79 %**. Distribuable
  suivi séparément : environ 69 %, inchangé (morceau
  ressemblance).
- 19 déc. 2026 soir, historique recherche + groupes
  par date locale (pilule recherche accents/casse,
  groupes repliables + compte, tout déplier/replier,
  carte lignes→entrée ; fenêtre séparée/colonnes et
  groupes par dossier restent, preuve écran absente) :
  **≈ 79 %**, arrondi prudent inchangé. Recalcul sans
  gonfler, catégories précédentes (visuel 71, menus
  87,5, fonctions 95,375, animations 85,
  sidebars/réglages 75,25, musique/mini 75,
  lancement 58 ; total ≈ 79,3) : gain plein estimé
  sidebars/réglages +2, non prouvé PC compté à moitié,
  soit sidebars/réglages 76,25, total ≈ 79,45, annoncé
  **≈ 79 %**. Distribuable suivi séparément : environ
  69 %, inchangé (morceau ressemblance).
- 19 déc. 2026 soir, historique groupes par
  dossier/site locale (basculeur Date/Dossier persisté,
  parent complet/UNC/site sans identifiants, repli par
  mode, Café≠Cafe ; fenêtre séparée colonnes et
  recherches récentes restent, preuve écran absente) :
  **≈ 79 %**, arrondi prudent inchangé. Recalcul sans
  gonfler, catégories précédentes (visuel 71, menus
  87,5, fonctions 95,375, animations 85,
  sidebars/réglages 76,25, musique/mini 75,
  lancement 58 ; total ≈ 79,45) : gain plein estimé
  sidebars/réglages +1,5, non prouvé PC compté à
  moitié, soit sidebars/réglages 77, total ≈ 79,6,
  annoncé **≈ 79 %**. Distribuable suivi séparément :
  environ 69 %, inchangé (morceau ressemblance).
- 19 déc. 2026 soir, fenêtre historique séparée locale
  (800×600 min 400×200, colonnes Média/Progression/
  Lu le, recherches récentes persistées, sélection +
  double-clic/Entrée/Suppr, menu contextuel entrée
  sans corbeille fichier, taille gardée ; panneau
  latéral orphelin jusqu'à preuve écran, position non
  gardée, dates UTC, preuve écran absente) : **≈ 80 %**.
  Recalcul sans gonfler, catégories précédentes
  (visuel 71, menus 87,5, fonctions 95,375,
  animations 85, sidebars/réglages 77, musique/mini 75,
  lancement 58 ; total ≈ 79,55) : gain plein estimé
  sidebars/réglages +2, non prouvé PC compté à moitié,
  soit sidebars/réglages 78, total ≈ 79,7, annoncé
  **≈ 80 %**. Distribuable suivi séparément : environ
  69 %, inchangé (morceau ressemblance).
- 19 déc. 2026 soir, corbeille historique locale
  (menu §4 complet panneau + fenêtre, confirmation
  fenêtre émettrice, identité revérifiée, refus
  flux/UNC avant sonde, non-courant sans stop,
  nettoyage après disparition prouvée ; panneau
  latéral, position/dates UTC et preuve écran
  restent) : **≈ 80 %**, arrondi prudent inchangé.
  Recalcul sans gonfler, catégories précédentes
  (visuel 71, menus 87,5, fonctions 95,375,
  animations 85, sidebars/réglages 78, musique/mini
  75, lancement 58 ; total ≈ 79,7) : gain plein
  estimé sidebars/réglages +1,5, non prouvé PC
  compté à moitié, soit sidebars/réglages 78,75,
  total ≈ 79,8, annoncé **≈ 80 %**. Distribuable
  suivi séparément : environ 69 %, inchangé
  (morceau ressemblance).
- 19 déc. 2026 soir, dates historique en heure
  locale + position fenêtre historique gardée bornée
  multi-écran (schéma 2, schéma 1 relu, écran
  débranché ramené visible, maximisé/réduit et
  jamais-ouverte sans écrasement ; DPI mixte, saut
  première ouverture possible, panneau latéral et
  preuve écran restent) : **≈ 80 %**, arrondi prudent
  inchangé. Recalcul sans gonfler, catégories
  précédentes (visuel 71, menus 87,5, fonctions
  95,375, animations 85, sidebars/réglages 78,75,
  musique/mini 75, lancement 58 ; total ≈ 79,8) :
  gain plein estimé sidebars/réglages +1, non prouvé
  PC compté à moitié, soit sidebars/réglages 79,25,
  total ≈ 79,9, annoncé **≈ 80 %**. Distribuable
  suivi séparément : environ 69 %, inchangé
  (morceau ressemblance).
- 19 déc. 2026 soir, barre de titre fine + épingle
  locale (fond opaque, filet, panda 16, titre 13 gras,
  épingle 12×16 bleue si premier plan, logique menu
  partagée, Narrator forcé expliqué ; seconde icône
  droite non identifiée, vitesse conservée, preuve
  écran absente) : **≈ 80 %**, arrondi prudent inchangé.
  Recalcul sans gonfler, catégories précédentes
  (visuel 71, menus 87,5, fonctions 95,375,
  animations 85, sidebars/réglages 79,25,
  musique/mini 75, lancement 58 ; total ≈ 79,9) :
  gain plein estimé visuel +1,5, non prouvé PC compté
  à moitié, soit visuel 71,75, total ≈ 80,1, annoncé
  **≈ 80 %**. Distribuable suivi séparément : environ
  69 %, inchangé (morceau ressemblance).
- 20 déc. 2026, coller presse-papiers local
  (Édition > Coller + Ctrl+V façon IINA : fichiers
  Explorateur CF_HDROP, chemins/adresse texte, même
  chemin qu'un dépôt, bornes et ignorés annoncés,
  modales revérifiées ; ANSI historique avec perte,
  menu pendant recherche focalisée et preuve écran
  restent) : **≈ 80 %**, arrondi prudent inchangé.
  Recalcul sans gonfler, catégories précédentes
  (visuel 71,75, menus 87,5, fonctions 95,375,
  animations 85, sidebars/réglages 79,25,
  musique/mini 75, lancement 58 ; total ≈ 80,1) :
  gains pleins estimés visuel +0,5 et menus +1, non
  prouvé PC comptés à moitié, soit visuel 72 et
  menus 88, total ≈ 80,2, annoncé **≈ 80 %**.
  Distribuable suivi séparément : environ 69 %,
  inchangé (morceau ressemblance).
- 20 déc. 2026, menu contextuel playlist complet
  local (jouer ensuite synchronisé libmpv, nouvelle
  fenêtre, copier l'adresse flux, Explorateur et
  corbeille confirmée local ; sous-titres associés et
  ouvrir navigateur restent, preuve écran absente) :
  **≈ 80 %**, arrondi prudent inchangé. Recalcul sans
  gonfler, catégories précédentes (visuel 72, menus 88,
  fonctions 95,375, animations 85, sidebars/réglages
  79,25, musique/mini 75, lancement 58 ; total
  ≈ 80,2) : gains pleins estimés menus +1 et
  sidebars/réglages +1, non prouvé PC comptés à moitié,
  soit menus 88,5 et sidebars/réglages 79,75, total
  ≈ 80,4, annoncé **≈ 80 %**. Distribuable suivi
  séparément : environ 69 %, inchangé (morceau
  ressemblance).
- 20 déc. 2026, jouer ensuite sélection multiple +
  ouvrir flux navigateur local (bloc lisible après le
  courant, grisés exacts, http/https validé, rtsp
  grisé avec raison ; sous-titres associés et preuve
  écran restent) : **≈ 80 %**, arrondi prudent
  inchangé. Recalcul sans gonfler, catégories
  précédentes (visuel 72, menus 88,5, fonctions
  95,375, animations 85, sidebars/réglages 79,75,
  musique/mini 75, lancement 58 ; total ≈ 80,4) :
  gains pleins estimés menus +0,5 et
  sidebars/réglages +0,5, non prouvé PC comptés à
  moitié, soit menus 88,75 et sidebars/réglages 80,
  total ≈ 80,5, annoncé **≈ 80 %**. Distribuable
  suivi séparément : environ 69 %, inchangé
  (morceau ressemblance).
- 20 déc. 2026, sous-titres associés/ajouter/mauvais
  sous-titre du menu playlist local (dernière limite
  nommée du cahier §6 fermée ; dossier réseau non
  scanné, ajout manuel possible, preuve écran
  absente) : **≈ 80 %**, arrondi prudent inchangé.
  Recalcul sans gonfler, catégories précédentes
  (visuel 72, menus 88,75, fonctions 95,375,
  animations 85, sidebars/réglages 80, musique/mini
  75, lancement 58 ; total ≈ 80,5) : gains pleins
  estimés menus +0,5 et sidebars/réglages +0,5, non
  prouvé PC comptés à moitié, soit menus 89 et
  sidebars/réglages 80,25, total ≈ 80,6, annoncé
  **≈ 80 %**. Distribuable suivi séparément : environ
  69 %, inchangé (morceau ressemblance).
- 20 déc. 2026, fenêtre Réglages séparée locale
  (600×480 cahier §7 remplaçant le panneau latéral
  11 onglets : navigation gauche tiers, recherche
  toutes pages accents pliés par identifiant stable,
  cartes par section, interrupteurs, géométrie gardée,
  Échap recherche puis fermeture, modale texte propre ;
  glyphes Windows, parcours Tab complet et preuve
  écran restent) : **≈ 81 %**. Recalcul sans gonfler,
  catégories précédentes (visuel 72, menus 89,
  fonctions 95,375, animations 85, sidebars/réglages
  80,25, musique/mini 75, lancement 58 ; total
  ≈ 80,6) : gains pleins estimés visuel +2 et
  sidebars/réglages +6, non prouvé PC comptés à
  moitié, soit visuel 73 et sidebars/réglages 83,25,
  total ≈ 81,3, annoncé **≈ 81 %**. Distribuable
  suivi séparément : environ 69 %, inchangé
  (morceau ressemblance).
- 20 déc. 2026, OSD capture actionnable locale
  (pilule élargie RÉVÉLER / ÉDITER / SUPPRIMER après
  écriture prouvée, identité revérifiée, corbeille
  récupérable, clavier/Narrator, 8 s gardées au
  survol/focus ; preuve écran, associations Windows
  du verbe edit et capture musique restent) :
  **≈ 81 %**. Recalcul sans gonfler, catégories
  précédentes (visuel 73, menus 89, fonctions
  95,375, animations 85, sidebars/réglages 83,25,
  musique/mini 75, lancement 58 ; total ≈ 81,3) :
  gains pleins estimés visuel +1 et fonctions +0,5,
  non prouvé PC comptés à moitié, soit visuel 73,5
  et fonctions 95,625, total ≈ 81,5, annoncé
  **≈ 81 %** à l'arrondi prudent. Distribuable
  suivi séparément : environ 69 %, inchangé
  (morceau ressemblance).
- 20 déc. 2026, fenêtre Journal séparée locale
  (Ctrl+L cahier §10 remplaçant l'Explorateur :
  lecture bornée async, niveaux mpv, recherche
  accents, 5 filtres, plafond affichage 500 dit,
  copie complète, états honnêtes, géométrie gardée ;
  pas de temps réel ni sélection ligne, aucune
  capture IINA de référence, preuve écran absente) :
  **≈ 81 %**, arrondi prudent. Recalcul sans
  gonfler, catégories précédentes (visuel 73,5,
  menus 89, fonctions 95,625, animations 85,
  sidebars/réglages 83,25, musique/mini 75,
  lancement 58 ; total ≈ 81,5) : gains pleins
  estimés visuel +1 et menus +0,5, non prouvé PC
  comptés à moitié, soit visuel 74 et menus 89,25,
  total ≈ 81,7, annoncé **≈ 81 %**. Distribuable
  suivi séparément : environ 69 %, inchangé
  (morceau ressemblance).
- 20 déc. 2026, fenêtre Inspecteur séparée locale
  (Ctrl+I cahier §10 remplaçant la carte modale :
  recherche accents section+ligne, copie lignes
  visibles, état vide honnête, FR/EN, géométrie
  gardée, non modale ; dimension sans référence
  IINA, preuve écran absente) : **≈ 82 %**.
  Recalcul sans gonfler, catégories précédentes
  (visuel 74, menus 89,25, fonctions 95,625,
  animations 85, sidebars/réglages 83,25,
  musique/mini 75, lancement 58 ; total ≈ 81,6) :
  gains pleins estimés visuel +2 et menus +0,5,
  non prouvé écran comptés à moitié, soit visuel 75
  et menus 89,5, total ≈ 81,8, annoncé **≈ 82 %**.
  Distribuable suivi séparément : environ 69 %,
  inchangé (morceau ressemblance).
- 20 déc. 2026, menu chemin du titre local (clic
  panda/titre fin sans pause, panneau ancré sous le
  titre, fichier coché vers l'Explorateur, dossiers
  parents jusqu'à la racine, copie du chemin/adresse,
  navigateur http/https sans identifiants ni requête,
  nouvelle fenêtre, cible revérifiée, clavier/Narrator ;
  double-clic plein écran perdu sur la zone titre,
  aucune capture IINA du menu, preuve écran absente) :
  **≈ 82 %**, arrondi prudent inchangé. Recalcul sans
  gonfler, catégories précédentes (visuel 75, menus
  89,5, fonctions 95,625, animations 85,
  sidebars/réglages 83,25, musique/mini 75,
  lancement 58 ; total ≈ 81,8) : gains pleins estimés
  visuel +0,5 et menus +1, non prouvé écran comptés à
  moitié, soit visuel 75,25 et menus 90, total
  ≈ 81,9, annoncé **≈ 82 %**. Distribuable suivi
  séparément : environ 69 %, inchangé (morceau
  ressemblance).
- 20 déc. 2026, accueil récents clavier + survol
  local (cahier §3 : lignes typées icône nature,
  détail progression/date honnête, mini-barre reprise,
  Haut/Bas/Page/Début/Fin/Entrée/Suppr gatés accueil,
  sélection par identité, ✕ au survol retrait partagé
  Historique, Narrator sélection réelle ; pas
  d'Explorateur au survol, glyphes/contraste et preuve
  écran absents) : **≈ 82 %**, arrondi prudent
  inchangé. Recalcul sans gonfler, catégories
  précédentes (visuel 75,25, menus 90, fonctions
  95,625, animations 85, sidebars/réglages 83,25,
  musique/mini 75, lancement 58 ; total ≈ 82,0) :
  gains pleins estimés visuel +1 et lancement +1, non
  prouvé écran comptés à moitié, soit visuel 75,75 et
  lancement 58,5, total ≈ 82,2, annoncé **≈ 82 %**.
  Distribuable suivi séparément : environ 69 %,
  inchangé (morceau ressemblance).

- 20 déc. 2026, fenêtre À propos / Points forts séparée
  locale (480×620 non modale remplaçant la carte qui
  bloquait film, menus, dépôt et collage ; même fenêtre
  pour Pandia > À propos et Aide > Points forts,
  sélecteur de section, panda détouré, version réelle,
  crédits, 8 nouveautés FR/EN, défilement clavier,
  Narrator, géométrie gardée bornée à l'écran proche,
  fermeture = masquage ; historique par version
  publiée et preuve écran restent) : **≈ 82 %**,
  arrondi prudent inchangé. Recalcul sans gonfler,
  catégories précédentes (visuel 75,75, menus 90,
  fonctions 95,625, animations 85, sidebars/réglages
  83,25, musique/mini 75, lancement 58,5 ; total
  ≈ 82,2) : gains pleins estimés visuel +1, menus
  +0,5 et lancement +0,5, non prouvé PC comptés à
  moitié, soit visuel 76,25, menus 90,25 et
  lancement 58,75, total ≈ 82,3, annoncé **≈ 82 %**.
  Distribuable suivi séparément : environ 69 %,
  inchangé (morceau ressemblance).

- 20 déc. 2026, menu contextuel récents accueil local
  (clic droit = menu complet historique ancré, ligne
  sélectionnée d'abord, flux navigateur/copie au lieu
  d'Explorateur/corbeille morts, bouton dossier au
  survol local seulement place réservée, empreinte
  revérifiée, média démarré = refus ; découvrabilité
  survol, pas de Maj+F10, preuve écran absente) :
  **≈ 82 %**, arrondi prudent inchangé. Recalcul sans
  gonfler, catégories précédentes (visuel 76,25, menus
  90,25, fonctions 95,625, animations 85,
  sidebars/réglages 83,25, musique/mini 75,
  lancement 58,75 ; total ≈ 82,3) : gains pleins
  estimés visuel +0,5 et menus +0,5, non prouvé écran
  comptés à moitié, soit visuel 76,5 et menus 90,5,
  total ≈ 82,4, annoncé **≈ 82 %**. Distribuable suivi
  séparément : environ 69 %, inchangé (morceau
  ressemblance).

- 20 déc. 2026, panneau Layout complet local
  (verre OSC/OSD/sidebar façon Liquid Glass sans flou,
  verrou aspect et position contrôles dans Layout,
  ligne barre morte remplacée ; thème Layout info,
  docké/musique opaques, preuve écran absente) :
  **≈ 83 %**. Recalcul sans gonfler, catégories
  précédentes (visuel 76,5, menus 90,5, fonctions
  95,625, animations 85, sidebars/réglages 83,25,
  musique/mini 75, lancement 58,75 ; total ≈ 82,4) :
  gains pleins estimés visuel +1, sidebars/réglages
  +1 et menus +0,5, non prouvé écran comptés à
  moitié, soit visuel 77, sidebars/réglages 83,75
  et menus 90,75, total ≈ 82,6, annoncé **≈ 83 %**.
  Distribuable suivi séparément : environ 69 %,
  inchangé (morceau ressemblance).

- 20 déc. 2026, visuel validé à son écran (accueil,
  Clayface image/son, clic droit, Échap, Inspecteur,
  Historique, Réglages, musique Zelda) puis thème
  Système/Clair/Sombre complet local (palette par
  rôles toutes fenêtres synchronisées, sombre exact,
  accent clair lisible, Système Windows vivant 5 s,
  Layout cyclable ; preuve clair, contraste élevé
  Windows et erreur registre restent) : **≈ 83 %**,
  arrondi prudent inchangé. Recalcul sans gonfler,
  catégories précédentes (visuel 77, menus 90,75,
  fonctions 95,625, animations 85,
  sidebars/réglages 83,75, musique/mini 75,
  lancement 58,75 ; total ≈ 82,6) : gains pleins
  estimés visuel +2 et sidebars/réglages +1, non
  prouvé écran clair comptés à moitié, soit visuel
  78 et sidebars/réglages 84,25, total ≈ 83,0,
  annoncé **≈ 83 %**. Distribuable suivi séparément :
  environ 69 %, inchangé (morceau ressemblance).

- 20 déc. 2026, contraste élevé Windows complet local
  (prime sur Système/Clair/Sombre, couleurs système
  exactes fenêtre/texte/sélection/lien/désactivé,
  surfaces opaques toutes fenêtres, focus distinct,
  accent/danger/journal centralisés, relecture 5 s
  publication sur changement seulement ; latence 5 s,
  voiles alpha et preuve écran restent) : **≈ 83 %**,
  arrondi prudent inchangé. Recalcul sans gonfler,
  catégories précédentes (visuel 78, menus 90,75,
  fonctions 95,625, animations 85,
  sidebars/réglages 84,25, musique/mini 75,
  lancement 58,75 ; total ≈ 83,0) : gains pleins
  estimés visuel +1 et sidebars/réglages +0,5, non
  prouvé écran comptés à moitié, soit visuel 78,5 et
  sidebars/réglages 84,5, total ≈ 83,3, annoncé
  **≈ 83 %**. Distribuable suivi séparément : environ
  70 % (accessibilité système fermée).

- 20 déc. 2026, boutons barre des tâches Windows +
  progression icône local (précédent/lecture-pause/
  suivant sous la vignette, glyphes bleus DPI,
  grisés honnêtes, progression millièmes pausée
  jaune, redémarrage Explorateur géré ; preuve écran
  absente) : **≈ 84 %**. Recalcul sans gonfler,
  catégories précédentes (visuel 78,5, menus 90,75,
  fonctions 95,625, animations 85, sidebars/réglages
  84,5, musique/mini 75, lancement 58,75 ; total
  ≈ 83,3) : gains pleins estimés visuel +0,5,
  fonctions +1 et lancement +2, non prouvé écran
  comptés à moitié, soit visuel 78,75, fonctions
  96,125 et lancement 59,75, total ≈ 83,6, annoncé
  **≈ 84 %**. Distribuable suivi séparément : environ
  71 % (intégration Shell Windows fermée).
- 20 déc. 2026, pause/reprise automatiques façon IINA
  local (4 opt-in Général coupés par défaut : réduite,
  autre application, entrée plein écran lecture, sortie
  plein écran pause ; pause manuelle sacrée, causes en
  ensemble, anti-vacillation 300 ms, fenêtres séparées
  même processus actives ; veille système et preuve
  écran restent) : **≈ 84 %**, arrondi prudent inchangé.
  Recalcul sans gonfler, catégories précédentes (visuel
  78,75, menus 90,75, fonctions 96,125, animations 85,
  sidebars/réglages 84,5, musique/mini 75, lancement
  59,75 ; total ≈ 83,6) : gains pleins estimés
  fonctions +0,5 et sidebars/réglages +1, non prouvé
  écran comptés à moitié, soit fonctions 96,375 et
  sidebars/réglages 85, total ≈ 83,7, annoncé
  **≈ 84 %**. Distribuable suivi séparément : environ
  71 %, inchangé (morceau ressemblance).
- 20 déc. 2026, pause à la mise en veille / au
  verrouillage façon IINA (5e opt-in Général coupé
  par défaut, détection Windows réelle
  WM_POWERBROADCAST + WTS session + état d'écran
  veille moderne, pause immédiate au message,
  causes en ensemble, pause manuelle jamais reprise ;
  preuve écran veille/verrouillage réels reste) :
  **≈ 84 %**, arrondi prudent inchangé. Recalcul sans
  gonfler, catégories précédentes (visuel 78,75,
  menus 90,75, fonctions 96,375, animations 85,
  sidebars/réglages 85, musique/mini 75, lancement
  59,75 ; total ≈ 83,7) : gains pleins estimés
  fonctions +0,25 et sidebars/réglages +0,5, non
  prouvé écran comptés à moitié, total ≈ 84,1,
  annoncé **≈ 84 %**. Distribuable suivi séparément :
  environ 71 %, inchangé (morceau ressemblance).
- 20 déc. 2026, barre d'outils OSC personnalisable
  façon IINA (quatre interrupteurs Réglages > Interface,
  défaut tous affichés = historique exact, boutons
  masqués absents de l'arbre, géométrie dockée recollée
  sans trou, seuils adaptés, bulle seek alignée ;
  réordonnancement/ajout d'outils et preuve écran
  restent) : **≈ 84 %**, arrondi prudent inchangé.
  Recalcul sans gonfler, catégories précédentes (visuel
  78,75, menus 90,75, fonctions 96,375, animations 85,
  sidebars/réglages 85,25, musique/mini 75, lancement
  59,75 ; total ≈ 84,1) : gains pleins estimés visuel
  +0,5 et sidebars/réglages +0,5, non prouvé écran
  comptés à moitié et pondérés, soit visuel 79 et
  sidebars/réglages 85,5, total ≈ 84,2, annoncé
  **≈ 84 %**. Distribuable suivi séparément : environ
  71 %, inchangé (morceau ressemblance).
- 20 déc. 2026, vérification mise à jour au démarrage
  réelle en local (dossier de paquets surveillé, notice
  seulement, menu confirme ; canal réseau et signature
  restent) : **≈ 84 %**, arrondi prudent inchangé.
  Recalcul sans gonfler, catégories précédentes (visuel
  79, menus 90,75, fonctions 96,375, animations 85,
  sidebars/réglages 85,5, musique/mini 75, lancement
  59,75 ; total ≈ 84,2) : gains pleins estimés
  lancement +1,5 et sidebars/réglages +0,5, non prouvé
  écran comptés à moitié et pondérés, soit lancement
  60,5 et sidebars/réglages 85,75, total ≈ 84,3,
  annoncé **≈ 84 %**. Distribuable suivi séparément :
  environ 72 % (détection au démarrage ; canal réseau,
  signature, licence produit restent).
- 20 déc. 2026, menu contextuel au clavier
  Maj+F10 / touche Menu (ligne sélectionnée accueil/
  playlist ou vidéo, mêmes callbacks clic droit, ancre
  approximative bornée, historique sans sélection =
  aucun menu, preuve écran reste) : **≈ 84 %**, arrondi
  prudent inchangé. Recalcul sans gonfler, catégories
  précédentes (visuel 79, menus 90,75, fonctions
  96,375, animations 85, sidebars/réglages 85,75,
  musique/mini 75, lancement 60,5 ; total ≈ 84,3) :
  gain plein estimé menus +0,25, non prouvé écran
  compté à moitié et pondéré, soit menus 90,875,
  total ≈ 84,3, annoncé **≈ 84 %**. Distribuable suivi
  séparément : environ 72 %, inchangé.
- 20 déc. 2026, bandeau mise à jour actionnable façon
  Sparkle (Installer/Plus tard/Ignorer cette version
  persistée, accueil + lecture suivant les contrôles,
  clavier sans piège, Narrator ; canal réseau, signature
  et notes de version dans le bandeau restent, preuve
  écran reste) : **≈ 84 %**, arrondi prudent inchangé.
  Recalcul sans gonfler, catégories précédentes (visuel
  79, menus 90,875, fonctions 96,375, animations 85,
  sidebars/réglages 85,75, musique/mini 75, lancement
  60,5 ; total ≈ 84,3) : gain plein estimé lancement
  +2, non prouvé écran compté à moitié et pondéré, soit
  lancement 61,5, total ≈ 84,4, annoncé **≈ 84 %**.
  Distribuable suivi séparément : environ 73 % (choix
  de mise à jour complet ; canal réseau, signature,
  licence produit restent).
- 20 déc. 2026, notes de version du paquet dans le
  bandeau et la confirmation façon Sparkle (fichier
  optionnel anciens paquets, provenance non vérifiée
  dite, absence explicite, canal réseau et signature
  restent, preuve écran reste) : **≈ 84 %**, arrondi
  prudent inchangé. Recalcul sans gonfler, catégories
  précédentes (visuel 79, menus 90,875, fonctions
  96,375, animations 85, sidebars/réglages 85,75,
  musique/mini 75, lancement 61,5 ; total ≈ 84,4) :
  gain plein estimé lancement +1, non prouvé écran
  compté à moitié et pondéré, soit lancement 62,
  total ≈ 84,5, annoncé **≈ 84 %**. Distribuable suivi
  séparément : environ 73 %, inchangé (canal réseau,
  signature, licence produit restent).
- 20 déc. 2026, boutons Parcourir des champs dossier
  Réglages façon IINA (captures + paquets mise à jour
  seulement, sélecteur natif existant, annulation sans
  changement, même persistance que le texte, Narrator
  et clavier ; preuve écran reste) : **≈ 84 %**,
  arrondi prudent inchangé. Recalcul sans gonfler,
  catégories précédentes (visuel 79, menus 90,875,
  fonctions 96,375, animations 85, sidebars/réglages
  85,75, musique/mini 75, lancement 62 ; total
  ≈ 84,5) : gain plein estimé sidebars/réglages +1,
  non prouvé écran compté à moitié et pondéré, soit
  sidebars/réglages 86,25, total ≈ 84,6, annoncé
  **≈ 84 %**. Distribuable suivi séparément : environ
  73 %, inchangé (canal réseau, signature, licence
  produit restent).
- 20 déc. 2026, sélection clavier sidebar historique
  + Maj+F10 sur la sélection façon IINA (panneau 3
  rendu atteignable par Lecture > Afficher le panneau
  de l'historique en bascule cochée, Haut/Bas/Page/
  Début/Fin entrées visibles seulement, ligne bleue,
  Entrée/Suppr mêmes callbacks que clic/✕, sélection
  retirée si cachée, voisin après retrait, recherche
  focalisée préservée, Narrator sélection + en-têtes
  dépliables ; fenêtre séparée sans flèches, ancre
  approximative et preuve écran restent) : **≈ 84 %**,
  arrondi prudent inchangé. Recalcul sans gonfler,
  catégories précédentes (visuel 79, menus 90,875,
  fonctions 96,375, animations 85, sidebars/réglages
  86,25, musique/mini 75, lancement 62 ; total
  ≈ 84,6) : gains pleins estimés menus +0,5 et
  sidebars/réglages +1, non prouvé écran comptés à
  moitié et pondérés, soit menus 91,125 et
  sidebars/réglages 86,75, total ≈ 84,7, annoncé
  **≈ 84 %**. Distribuable suivi séparément : environ
  73 %, inchangé (canal réseau, signature, licence
  produit restent).
- 20 déc. 2026, clavier complet fenêtre historique
  séparée façon IINA (modèle HistorySelection unique
  partagé sidebar/fenêtre, Haut/Bas/Page/Début/Fin
  entrées visibles, défilement minimal, recherche qui
  rend la main à la liste, Maj+F10/touche Menu ancre
  exacte sous la ligne, menu contextuel navigable
  corbeille grisée sautée, voisin après Suppr ;
  page fixe 5, annonce Narrator et preuve écran
  restent) : **≈ 84 %**, arrondi prudent inchangé.
  Recalcul sans gonfler, catégories précédentes
  (visuel 79, menus 91,125, fonctions 96,375,
  animations 85, sidebars/réglages 86,75,
  musique/mini 75, lancement 62 ; total ≈ 84,7) :
  gains pleins estimés menus +0,25 et
  sidebars/réglages +0,5, non prouvé écran comptés à
  moitié et pondérés, soit menus 91,1875 et
  sidebars/réglages 87, total ≈ 84,8, annoncé
  **≈ 84 %**. Distribuable suivi séparément : environ
  73 %, inchangé (canal réseau, signature, licence
  produit restent).
- 20 déc. 2026, lancement sans console fenêtre avant
  moteur (note 9,2/10, audit conseil, gel UI et clic
  perdu corrigés entre tours) : ressemblance **≈ 84 %**
  inchangée, distribuable environ **74 %** (double-clic
  propre sans console, accueil immédiat ; canal réseau,
  signature, licence produit restent).
- 21 déc. 2026, PageHaut/PageBas page visible réelle
  en local (fenêtre historique séparée, sidebar
  historique et récents accueil : pas calculé depuis
  la hauteur défilante Slint réelle et la hauteur de
  ligne de chaque rendu, modèle pur unique
  `history::page_step` borné 1 à 100, repli 5 si
  hauteur inconnue, limite nommée « page fixe 5 »
  fermée ; en-têtes de groupe comptés dans la hauteur,
  annonce Narrator et preuve écran restent) :
  **≈ 84 %**, arrondi prudent inchangé. Recalcul sans
  gonfler, catégories précédentes (visuel 79, menus
  91,1875, fonctions 96,375, animations 85,
  sidebars/réglages 87, musique/mini 75, lancement 62 ;
  total ≈ 84,8) : gains pleins estimés menus +0,25 et
  sidebars/réglages +0,25, non prouvé écran comptés à
  moitié et pondérés, total toujours ≈ 84,8, annoncé
  **≈ 84 %**. Distribuable suivi séparément : environ
  74 %, inchangé (canal réseau, signature, licence
  produit restent). Preuves écran du 21 déc. 00 h 12
  enregistrées dans ETAT_PROJET.md (accueil resté
  ouvert, Clayface image et son, Parcourir dossier
  Réglages gardé après réouverture, Historique
  flèches/Maj+F10/Échap) : confirmation de morceaux
  déjà comptés, grille non gonflée.
- 21 déc. 2026, aimant vertical + repères
  d'aimantation barre flottante en local (bord bas
  aimanté au défaut 90 % au seuil centre 5 pt × k si la
  barre y tient entière, modèle pur unique
  `osc_drag_position_snapped` aimants dits tenus
  seulement sur position finale exacte, filets bleus
  Pandia centre zone vidéo et bord bas pendant le
  glisser flottant seulement, nettoyés fin/annulation/
  double-clic ; limite nommée « pas d'aimant vertical »
  fermée, repères pleine zone et preuve écran restent) :
  **≈ 84 %**, arrondi prudent inchangé. Recalcul sans
  gonfler, catégories précédentes (visuel 79, menus
  91,1875, fonctions 96,375, animations 85,
  sidebars/réglages 87, musique/mini 75, lancement 62 ;
  total ≈ 84,8) : gain plein estimé visuel +1, non
  prouvé écran compté à moitié et pondéré, soit visuel
  79,5, total ≈ 84,9, annoncé **≈ 84 %**. Distribuable
  suivi séparément : environ 74 %, inchangé (canal
  réseau, signature, licence produit restent).
- 21 déc. 2026, aimant vertical prouvé à l'écran de
  Redouane (validation vers 01 h 15 : filet bleu
  horizontal et barre collée) : confirmation du morceau
  déjà compté à moitié, grille non regonflée au-delà,
  **≈ 84 %** inchangé. Distribuable environ 74 %.
- 21 déc. 2026, position verticale des sous-titres
  primaire et secondaire en local (panneau rapide
  valeur/monter/descendre/réinitialiser grisés aux
  bornes, Réglages persistés, clavier r/R pas fin,
  `sub-pos`/`secondary-sub-pos` bornés sans
  rebouclage ; limite nommée « position absente du
  panneau rapide Sous-titres » fermée, curseur
  glissant et preuve écran restent) : **≈ 84 %**,
  arrondi prudent inchangé. Recalcul sans gonfler :
  gain plein estimé sidebars/réglages +0,5 et
  fonctions +0,25, non prouvé écran compté à moitié
  et pondéré, total toujours ≈ 84,9 annoncé **≈ 84 %**.
  Distribuable suivi séparément : environ 74 %,
  inchangé (canal réseau, signature, licence produit
  restent).
- 21 déc. 2026, position sous-titres touche r prouvée
  à l'écran de Redouane (validation vers 01 h 56 :
  sous-titres montent pas à pas) : confirmation du
  morceau déjà compté à moitié, grille non regonflée
  au-delà, **≈ 84 %** inchangé. Distribuable environ
  74 %.
- 21 déc. 2026, ajout automatique du dossier à la
  playlist façon IINA en local (un seul fichier local
  ouvert = médias de même famille du dossier en ordre
  naturel, fichier à sa place, réglage Général activé
  par défaut coupable, scan borné 2 000 et fenêtre 500
  centrée, dossier réseau écarté, tronqué dit par
  notice ; scan synchrone borné, remplacement IINA de
  la playlist existante et preuve écran restent) :
  **≈ 84 %**, arrondi prudent inchangé. Recalcul sans
  gonfler : gain plein estimé fonctions +0,5 et
  sidebars/réglages +0,5, non prouvé écran compté à
  moitié et pondéré, total toujours ≈ 84,9 annoncé
  **≈ 84 %**. Distribuable suivi séparément : environ
  74 %, inchangé (canal réseau, signature, licence
  produit restent).
- 21 déc. 2026, deux sidebars simultanées façon IINA
  en local (Playlist/Chapitres + Réglages rapides ou
  Historique ouverts ensemble, positions et largeurs
  par famille, même côté côte à côte sans
  recouvrement stable, plafond total 90 % par
  réduction proportionnelle, focus par panneau, Échap
  un niveau, coches indépendantes, musique sans
  recouvrement, Narrator par titre avec plafond réel ;
  limite nommée « un seul panneau partagé » fermée ;
  chevauchement transitoire d'animation même côté,
  ordre UIA fixe et preuve écran restent) : **≈ 85 %**.
  Recalcul sans gonfler : gains pleins estimés
  sidebars/réglages +3, visuel +0,5, menus +0,25,
  musique/mini +0,5, non prouvé écran comptés à
  moitié et pondérés, total ≈ 85,2 annoncé **≈ 85 %**.
  Distribuable suivi séparément : environ 74 %,
  inchangé (canal réseau, signature, licence produit
  restent).
- 21 déc. 2026, miniatures de seek au survol façon
  IINA en local + sondes libmpv réelles sur le PC
  (second moteur muet, rendu logiciel, drapeau
  nouvelle image obligatoire, préchargement voisins,
  cache mémoire borné, réglages Miniatures activer /
  cache / distants / largeur, crop-rotation manuels
  reflétés, repli bulle seule ; limite nommée
  « bulle heure + chapitre seulement » fermée ;
  première image ~260 ms sans pré-génération
  complète, HDR profil par défaut et preuve écran
  restent) : **≈ 85 %**, arrondi prudent inchangé.
  Recalcul sans gonfler : gains pleins estimés
  visuel +2, fonctions +1, sidebars/réglages +0,5,
  non vu écran comptés à moitié et pondérés, total
  ≈ 85,6 annoncé **≈ 85 %**. Distribuable suivi
  séparément : environ 74 %, inchangé (canal réseau,
  signature, licence produit restent).
- 21 déc. 2026, égaliseur audio 10 bandes façon IINA
  en local (fréquences et 22 préréglages IINA vérifiés,
  panneau rapide pas 1 dB boutons grisés aux bornes,
  migration et chaîne gérée unique ; curseurs glissants,
  profils utilisateur et preuve écran restent) :
  **≈ 85 %**, arrondi prudent inchangé. Distribuable
  suivi séparément : environ 74 % avant installateur
  unique et canal réseau ci-dessous.
- 21 déc. 2026, installateur unique Pandia-Setup et
  canal de mise à jour réseau signé en local (morceaux
  distribuable, aucun gain de ressemblance compté) :
  **≈ 85 %** inchangé. Distribuable à recalculer après
  preuves PC, sans gonfler ; signature, licence
  produit, hébergeur/clé réels et autre PC restent.
- 21 déc. 2026, preuve installation isolée
  Pandia-Setup + correctif journaux désinstallation
  (morceau distribuable, aucun gain de ressemblance
  compté) : **≈ 85 %** inchangé. Distribuable
  recalculé après preuve isolée : environ 74 % →
  environ 80 % ; signature, licence produit,
  hébergeur/clé réels, compte Redouane et autre PC
  restent.
- 21 déc. 2026, re-preuve isolée complète
  Pandia-Setup après correctif journaux (installation,
  lancement installé 15 s, désinstallation code 0,
  dossier retiré, données conservées ; morceau
  distribuable, aucun gain de ressemblance compté) :
  **≈ 85 %** inchangé. Distribuable confirmé après
  re-preuve propre : environ **80 %** ; signature,
  licence produit, hébergeur/clé réels, compte
  Redouane et autre PC restent.
- 21 déc. 2026, miniatures de seek validées à
  l'écran de Redouane (13 h 33, réponse « oui ») :
  confirmation du morceau déjà compté à moitié,
  grille non regonflée au-delà, **≈ 85 %** inchangé.
  Distribuable environ 80 %.
- 21 déc. 2026, curseurs glissants du panneau rapide
  façon IINA en local (vidéo -100..100, égaliseur
  10 bandes -12..12 dB, positions sous-titres 0..100,
  piste/remplissage bleu Pandia/pastille ovale/valeur,
  glisser direct sans republication, Échap restaure,
  molette un pas par cran, Narrator slider complet ;
  limites nommées « pas de curseurs glissants
  égaliseur » et « pas de curseur glissant position »
  fermées ; égaliseur vertical dédié, champ numérique,
  tactile et preuve écran restent) : **≈ 85 %**,
  arrondi prudent inchangé. Recalcul sans gonfler :
  gains pleins estimés sidebars/réglages +2, visuel
  +1, fonctions +0,5, non vu écran comptés à moitié
  et pondérés, total ≈ 85,9 annoncé **≈ 85 %**.
  Distribuable suivi séparément : environ 80 %,
  inchangé (signature, licence produit, hébergeur/clé
  réels, compte Redouane et autre PC restent).
- 21 déc. 2026, curseurs fractionnaires délai audio,
  taille et délai sous-titres (glisser 0,1 s / 1 %,
  texte virgule, anciennes rangées +/- retirées) :
  recalcul ≈ 86,0, annoncé prudemment **≈ 85 %**,
  non vu écran compté moitié. Distribuable ≈ 80 %.
- 21 déc. 2026, champs numériques noirs éditables
  des curseurs du panneau rapide (clic valeur,
  Entrée/perte focus validation unique, Échap annule,
  analyse virgule/point/suffixes, invalide notice +
  valeur réelle, Narrator bouton + champ nommé ;
  limite nommée « pas de champ numérique » fermée ;
  égaliseur vertical dédié et preuve écran restent) :
  recalcul ≈ 86,1, annoncé prudemment **≈ 85 %**,
  non vu écran compté moitié. Distribuable ≈ 80 %.
- 21 déc. 2026, égaliseur vertical dédié façon IINA
  en local (bloc unique 10 colonnes 32 Hz..16 kHz
  remplaçant les lignes horizontales, curseurs
  verticaux ±12 dB, champ noir exact par colonne,
  fréquences et échelle, préréglage/réinitialisation
  voisins, glisser/Échap/molette/clavier/Narrator ;
  limite nommée « égaliseur vertical dédié » fermée ;
  texte tronqué en très étroit, pan souris coupé
  onglet Audio et preuve écran restent) : recalcul
  ≈ 86,4, annoncé prudemment **≈ 86 %**, non vu écran
  compté moitié (gains pleins estimés
  sidebars/réglages +2, visuel +1, pondérés).
  Distribuable ≈ 80 %.
- 21 déc. 2026, profils utilisateur de l'égaliseur
  en local (enregistrer un réglage personnalisé comme
  « Mon réglage N » compteur persistant, plafond 12,
  parcours 22 préréglages IINA puis profils en boucle,
  suppression du profil courant son inchangé,
  persistance défensive doublons/corruption écartés ;
  limite nommée « profils utilisateur » fermée ;
  renommage libre, confirmation de suppression et
  preuve écran restent) : recalcul ≈ 86,5, annoncé
  prudemment **≈ 86 %**, non vu écran compté moitié.
  Distribuable ≈ 80 %.
- 21 déc. 2026, onglet Audio du panneau rapide en
  anglais quand l'interface est en anglais (délai,
  volume, préréglage, bloc égaliseur, réinitialiser,
  enregistrer, supprimer, libellés Narrator, 22 noms
  de préréglages anglais IINA, Custom, My Setting N
  affiché sans changer le nom stocké, notices EN ;
  limite nommée « libellés FR seulement » fermée pour
  cet onglet ; autres onglets FR et preuve écran
  restent) : recalcul ≈ 86,6, annoncé prudemment
  **≈ 86 %**, non vu écran compté moitié.
  Distribuable ≈ 80 %.
- 21 déc. 2026, engrenage des réglages rapides de la
  barre redessiné maison (contour fermé huit dents
  plates + trou central remplaçant le soleil à huit
  rayons lu comme une étoile par Redouane, même
  emplacement 16 × k, trait 1,6, bleu Pandia panneau
  ouvert, garde anti-retour de l'ancien chemin ;
  preuve écran et arrondis fins restent) : recalcul
  ≈ 86,7, annoncé prudemment **≈ 86 %**, non vu écran
  compté moitié. Distribuable ≈ 80 %.

## 21 déc. 2026 — police Segoe UI Variable, bloc du haut unifié, menus sans rectangles
Note du morceau **9,1/10** (conseil rôles distincts Manus compris, notes basses sur prémisses contredites écartées). Ressemblance environ **86 %** inchangée, distribuable environ **80 %** inchangé. 796 tests verts en local, windows-gnu OK, preuve PC/écran en attente (SSH fermé pendant réparation Windows).
- 21 déc. 2026, panneau rapide entièrement en
  anglais quand l'interface est en anglais (titre
  Quick Settings, onglets Layout/Video/Audio/
  Subtitles, lignes Layout/Video/Subtitles,
  descriptions Narrator, valeurs on/off, notices
  après clic Layout ; limite nommée « autres
  onglets FR » fermée ; notices menu Vidéo FR et
  preuve écran restent) : recalcul ≈ 86,8, annoncé
  prudemment **≈ 86 %**, non vu écran compté moitié.
  Distribuable ≈ 80 %.
- 21 déc. 2026, menu Vidéo et éditeurs rognage/delogo
  en anglais quand l'interface est en anglais, plus
  engrenage des réglages rapides harmonieux et arrondi
  redessiné maison (dents/vallées en courbes, trou
  central, rendu grand/petit inspecté ; limite nommée
  « notices du menu Vidéo FR » fermée ; erreur inconnue,
  filtres enregistrés et preuve écran/DPI restent) :
  recalcul ≈ 87,0, annoncé prudemment **≈ 87 %**, non
  vu écran compté moitié. Distribuable ≈ 80 %.
- 21 déc. 2026, filtres enregistrés en anglais quand
  l'interface est en anglais (notices appliquer/
  supprimer/enregistrer, modale de nom, erreurs de
  validation par modèles exacts, notice de relecture
  avec compte conservé ; limite nommée « filtres
  enregistrés hors périmètre » fermée ; menus encore
  FR, erreur inconnue et preuve écran restent) :
  recalcul ≈ 87,1, annoncé prudemment **≈ 87 %**,
  non vu écran compté moitié. Distribuable ≈ 80 %.
- 21 déc. 2026, menus principaux entièrement en
  anglais quand l'interface est en anglais (familles
  et libellés par id, valeurs dynamiques, replis
  génériques générés à la source sans traduire les
  noms utilisateur, noms de langues de pistes FR/EN,
  raccourcis Shift/Space/Right/Left ; limite nommée
  « menus encore FR » fermée pour les menus
  principaux ; menus contextuels ligne/titre FR et
  preuve écran restent) : recalcul ≈ 87,3, annoncé
  prudemment **≈ 87 %**, non vu écran compté moitié.
  Distribuable ≈ 80 %.
- 21 déc. 2026, menus contextuels ligne et titre en
  anglais quand l'interface est en anglais (playlist/
  historique/récents et chemin du titre, raisons grisées
  EN branchées ouverture/refresh/dispatch, noms
  utilisateur jamais traduits, FR inchangé ; limite
  nommée « menus contextuels ligne/titre FR » fermée ;
  changement de langue menu ouvert et preuve écran
  restent) : recalcul ≈ 87,4, annoncé prudemment
  **≈ 87 %**, non vu écran compté moitié.
  Distribuable ≈ 80 %.
- 21 déc. 2026, glyphes des 11 catégories Réglages
  dessinés maison arrondis (Path 16, trait 1,25,
  cap/join round, correspondance par id stable,
  plus aucun symbole texte de police ; preuve
  écran/DPI et libellés catégories EN restent) :
  recalcul ≈ 87,5, annoncé prudemment **≈ 87 %**,
  non vu écran compté moitié. Distribuable ≈ 80 %.
- 21 déc. 2026, coquille de la fenêtre Réglages en
  anglais quand l'interface est en anglais (11
  catégories par id stable, titre de page, en-têtes
  de sections page et recherche, Narrator catégorie,
  on/off, ligne indisponible, notes hors périmètre,
  recherche bilingue FR/EN ; limite nommée « libellés
  catégories EN » fermée ; libellés/aides de champs
  FR et preuve écran restent) : recalcul ≈ 87,6,
  annoncé prudemment **≈ 87 %**, non vu écran compté
  moitié. Distribuable ≈ 80 %.
- 21 déc. 2026, champs de la fenêtre Réglages en
  anglais quand l'interface est en anglais (105 champs
  libellé Title Case IINA, aide, choix, raison hors
  périmètre et unité par identifiant stable, recherche
  bilingue, valeurs stockées et français inchangés ;
  limite nommée « libellés/aides de champs FR » fermée ;
  valeurs texte raccourcis FR et preuve écran restent) :
  recalcul ≈ 87,7, annoncé prudemment **≈ 87 %**, non
  vu écran compté moitié. Distribuable ≈ 80 %.
- 21 déc. 2026, glyphes d'action dessinés maison
  arrondis en local (composant unique 17 formes,
  25 branchements sidebar/playlist/historique/
  accueil/fenêtre historique/Réglages/À propos,
  marqueur playlist dessiné, tri/mélange glyphe +
  libellé, mélange anglais visible, chevrons
  historique dessinés ; planche inspectée, tri/
  boucle-un/musique corrigés après audit ; preuve
  écran/DPI/Narrator restent) : recalcul ≈ 87,8,
  annoncé prudemment **≈ 87 %**, non vu écran
  compté moitié. Distribuable ≈ 80 %.
- 21 déc. 2026, valeurs raccourcis Réglages en anglais
  quand l'interface est en anglais (Space,
  Shift+Right/Left par analyse+reformatage, modale
  langue affichée, saisie EN stockée canonique FR,
  erreurs/doublon/notice EN ; limite nommée « valeurs
  texte raccourcis FR » fermée ; preuve écran/Narrator
  restent) : recalcul ≈ 87,9, annoncé prudemment
  **≈ 87 %**, non vu écran compté moitié.
  Distribuable ≈ 80 %.
- 21 déc. 2026, dernières surfaces visibles en anglais
  quand l'interface est en anglais (modales URL/édition/
  corbeille visible = Narrator, message corbeille EN nom
  jamais traduit, pied playlist, filtre Journal, OSD
  volume/vitesse point décimal, boucle menu ; limite
  nommée « surfaces visibles FR en interface EN » fermée ;
  erreurs profondes FR et preuve écran/Narrator restent) :
  recalcul ≈ 88,0, annoncé prudemment **≈ 87 %**, non
  vu écran compté moitié. Distribuable ≈ 80 %.
- 22 déc. 2026, erreurs profondes en anglais quand
  l'interface est en anglais (corbeille complète,
  mise à jour locale/réseau et raisons modules _lang,
  ~110 notices main.rs, raisons playlist/boucle par
  messages exacts ; limite nommée « erreurs profondes
  FR » fermée ; scripts relais FR, erreur inconnue et
  preuve écran/Narrator restent) : recalcul ≈ 88,1,
  annoncé prudemment **≈ 87 %**, non vu écran compté
  moitié. Distribuable ≈ 80 %.
- 22 déc. 2026, engrenage des réglages rapides
  redessiné net à la demande de Redouane (huit dents
  trapézoïdales profondes coins arrondis, trou central
  pair-impair, contour repos comme les voisins,
  silhouette pleine bleue panneau ouvert, même
  géométrie catégorie Général en contour ; limite
  nommée « engrenage pas très bon » fermée ; preuve
  écran/DPI restent) : recalcul ≈ 88,2, annoncé
  prudemment **≈ 87 %**, non vu écran compté moitié.
  Distribuable ≈ 80 %.
- 22 déc. 2026, relais PowerShell de mise à jour
  bilingue FR/EN via PANDIA_UPDATE_LANG (anglais
  seulement si en exact, français mot pour mot sinon,
  messages relais traduits ASCII, contrat sécurité
  chemins par environnement inchangé, défaut
  ErrorActionPreference corrigé après audit, gardes
  d'exhaustivité Write-Host/throw ; limite nommée
  « scripts relais FR » fermée pour le relais ;
  messages update.ps1 FR, erreur inconnue et preuve
  écran/PowerShell réel restent) : recalcul ≈ 88,3,
  annoncé prudemment **≈ 87 %**, non vu écran compté
  moitié. Distribuable ≈ 80 %.
- 22 déc. 2026, glyphes principaux OSC/musique et
  épingle du titre redessinés maison arrondis
  harmonieux aux mêmes emplacements (transport,
  haut-parleur, playlist panneau listé, PiP, plein
  écran/retour, pochette, épingle ; états actifs
  accent Pandia + fond voilé, fond pressé plus
  marqué, planche grand/petit sombre/clair
  inspectée ; preuve écran/DPI restent) : recalcul
  ≈ 88,4, annoncé prudemment **≈ 87 %**, non vu
  écran compté moitié. Distribuable ≈ 80 %.
- 22 déc. 2026, dernières fuites françaises en mode
  anglais fermées (aide de update.ps1 bilingue FR/EN :
  synopsis, description miroir complète, 5 paramètres
  et 3 exemples bilingues, ASCII, relue par l'AST
  PowerShell sur le PC ; message futur inconnu des
  cinq traductions bornées encadré en anglais
  contextuel avec détail d'origine conservé au lieu du
  français tel quel, français inchangé ; limites
  nommées « aide update.ps1 FR » et « erreur inconnue
  EN affichée telle quelle » fermées ; Get-Help cmdlet
  en session SSH et preuve écran restent) : recalcul
  ≈ 88,5, annoncé prudemment **≈ 87 %**, non vu écran
  compté moitié. Distribuable ≈ 80 % inchangé
  (signature, licence produit, hébergeur/clé réels,
  compte Redouane et autre PC restent).
- 22 déc. 2026, accueil sous la barre de menus et
  menus famille ancrés sous leur titre (captures
  Redouane : tête du panda coupée par la barre,
  Aide restait à gauche ; accueil y = barre + 24,
  menu_family_x borné droite/musique, position
  instantanée native seul fondu animé, panneau
  étroit et hauteur accueil bornés après audit ;
  preuve écran du correctif reste) : recalcul
  ≈ 88,5, annoncé prudemment **≈ 87 %**, non vu
  écran compté moitié. Distribuable ≈ 80 %.
- 22 déc. 2026, sidebars sous chrome haut, onglets
  réglages rapides/playlist visibles (tests écran
  8,5/8,3) : ressemblance prudente **≈ 87 %**,
  distribuable ≈ 80 %, preuve écran à refaire.
- 22 déc. 2026, chrome haut plein écran masqué au
  repos, révélé au bord haut, horloge avec lui
  (tests écran 8,7) : ressemblance prudente
  **≈ 87 %**, distribuable ≈ 80 %, preuve écran
  à refaire.
- 22 déc. 2026, ouverture film sans rétrécissement
  (tests écran 8,4 : accueil plein écran réduit aux
  deux tiers par 1280×720 imposé ; modèle pur layout,
  maximisé/plein écran/réduit et dimensions déjà
  grandes conservés, agrandissement borné écran
  depuis accueil petit seulement, helper unique
  fichier/URL) : ressemblance prudente **≈ 87 %**,
  distribuable ≈ 80 %, preuve écran à refaire.
