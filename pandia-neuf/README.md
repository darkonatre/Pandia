# Pandia neuf — prototype 0B (local, non distribué)

Lecteur neuf façon IINA 1.5.2, reparti de zéro le 17 déc. 2026.
L'ancien Pandia (0.8.2) reste intact en secours ; rien ici
n'est poussé ni distribué sans accord de Redouane.

## Décisions appliquées

- Copier IINA au maximum d'après le cahier
  `docs/design-iina/` du dépôt Pandia (9,2/10) + carte Ghidra.
- **Seuls gardés : bleu Pandia `#3b9bff` et panda détouré.**
- Aucune limite RAM/CPU (Redouane 14:23) : décodage matériel
  auto, profil `gpu-hq`, deband, interpolation
  display-resample, cache 1 Gio. On mesure quand même
  fluidité/stabilité (ligne de mesures à l'écran + journal).
- Licence : réimplémentation indépendante Rust, aucun code
  Swift traduit, aucun asset Apple/IINA collé, glyphes
  redessinés. Prototype privé ; choix de licence avant tout
  partage.

## Prototype 0B — composition vidéo

- libmpv chargé dynamiquement (`libmpv-2.dll` à côté de
  l'exécutable sous Windows, `PANDIA_LIBMPV` pour forcer).
- Render API OpenGL : vidéo dessinée dans le framebuffer de
  la fenêtre Slint, sous l'interface, bord à bord, une seule
  fenêtre (pas de HWND enfant).
- Thread d'événements `mpv_wait_event`, propriétés observées,
  file coalescente (temps/volume), aucun polling libmpv.
- Barre OSC flottante cible 460 × k (k proportion viewport,
  584 chez Redouane en 1920, ~30,4 %), titre fin 40, fondu
  250 ms, volume, recul/avance 10 s, progression cliquable,
  plein écran.
- État composé orthogonal, registre d'actions unique,
  persistance atomique dans un dossier de données séparé
  (`PandiaNeuf` / `pandia-neuf`), thème par rôles, typo
  20/14/13/12/11/9.

## Lancer (test chez Redouane, après accord de push)

```
pandia-neuf.exe [fichier.mkv]
```
`libmpv-2.dll` à côté de l'exécutable. Sans argument :
accueil panda + bouton Ouvrir.

## Reste à prouver chez Redouane

Rendu Windows/DPI réel, fluidité MKV, resize sans
scintillement, pause/seek ressentis, RAM. Ici (Linux, pas de
libmpv système) : compilation + tests unitaires seulement.

## État 17 déc. 2026 — audit honnête

20 tests unitaires verts, 0 warning, compilation réelle OK
(Linux ; pas d'écran ni libmpv système ici, donc aucun rendu
prouvé de ce nouveau code). Conseil : tour 1 4–7/10,
corrections réelles (auto-masquage, glyphes formes, zones
exactes, filet frame-drop, OSD, clavier), tour 2 Manus
8/10, Groq 7,5, OpenRouter 6, re-audit code 8,7/10 ;
Gemini 503, Cohere 404, NVIDIA timeout, Z.AI 429, Kilo
tronqué au tour 1. **Le 9/10 n'est pas atteint honnêtement** :
le point manquant est le test de ce nouveau code sur le
Windows de Redouane (la composition elle-même y est déjà
prouvée par l'ancien lecteur) + DPI 125/150/200. Rien
poussé, rien supprimé, ancien intact.

Corrections post-audit architecture (même jour) : résolution
OpenGL Windows corrigée (adresse du symbole, sentinelles
rejetées), arrêt explicite thread d'événements joint avant
destruction, canal borné 256 non bloquant, erreurs de
lecture réelles remontées (retour accueil + notice), OSC
masqué ne vole plus les clics, OSD notice en lecture,
clavier espace/flèches/F/O, isolation `config=no`/
`load-scripts=no`, `hwdec=auto-safe`, `publish=false`,
NaN réglages rejetés. 20 tests verts, 0 warning après
corrections. Re-audit code avant corrections : 8,7/10 ;
le 9/10 reste à prouver par le test Windows de Redouane.

## Tour 17 déc. après-midi — corrections + morceau 1

Accueil IINA 560×440 (icône 68, boutons Ouvrir fichier/
adresse, récents lignes 32, reprise, glisser-déposer),
historique atomique séparé, centre barre précédent/suivant
(défaut IINA, pas seek), vitesse/muet/Échap, double-clic
plein écran, événements critiques jamais perdus, arrêt
joint avant destruction, sanitize valeurs libmpv, RSS
Windows, simulation DPI testée (100/125/150/200, sans
double scaling). **26 tests verts, 0 warning,
`cargo check --target x86_64-pc-windows-gnu` OK.**
Rendu Windows toujours non prouvé ici (Linux sans libmpv,
capture Xvfb bloquée par libxkbcommon-x11 absente).
Ressemblance IINA globale : **≈ 24 %** (grille
`RESSEMBLANCE_IINA.md`), atteignable réaliste ≈ 92 %.

## Exception test 17 déc. 2026 15:09

Redouane : « go tester, on push le début ». Exception
validée malgré ressemblance annoncée ≈ 24 % et audit
global ≈ 4,5/10 au rapport de 15:02, avant le seuil 9/10
habituel. Dossier poussé à côté de l'ancien (intact) pour
son test Windows uniquement ; le 9/10 reste la règle pour
la suite. Morceaux menus/sidebars/réglages/musique-mini/
install-update construits en local avant le gel, non
audités par le conseil, rendu Windows non prouvé.
96 tests verts, `cargo check --target
x86_64-pc-windows-gnu` OK au gel.

## Base prouvée + corrections 17 déc. 2026 soir

Chez Redouane : accueil, MKV image+son, play bouton, seek
milieu, maximisé, plein écran double-clic + Échap OK.
RAM accueil 263 Mo, film 1 436 Mo (totale assumée).
Défaut : espace inopérant → FocusScope jamais focalisé,
corrigé localement (init + refocus au clic vidéo/play),
**à retester sous Windows**. Audit morceaux gelés :
sous-menus inaccessibles (corrigés en cascade), Fermer
factice (stop mpv ajouté), OSD sans fin (3 s), métriques
prototype masquées, URL en lecture, menus à l'accueil,
récents vidés persistés, panda local. Restent : Réglages
11 pages sans effet/persistance, mini=PiP sans premier
plan, install/update non câblés/non exécutés Windows.
96 tests verts, check Windows OK. Ressemblance ≈ 47 %.
Aucun push sans accord de Redouane.

## Audit scopé du morceau corrections (17 déc. soir)

Redouane demande la note du morceau réalisé, pas du projet.
Tour 1 morceau seul (espace/focus, cascade, actions menus,
persistance réglages) : Manus 5,5 · Groq 6 · Cohere 6 ·
OpenRouter 5 (Gemini/Z.AI 429, NVIDIA 503, Kilo timeout),
moyenne ≈ 5,6/10. À distinguer : global ≈ 4,7/10,
ressemblance ≈ 47 %.
Corrections ensuite : preferences.txt réellement écrit
(atomique, changement + fermeture), Animations appliquée,
pas des nombres respecté, hors-périmètre verrouillé,
serialize échappé/bool strict, 9 ratios format branchés,
contexte menus réel libmpv (pistes/coches/délais), effet
réel de 8 réglages. 97 tests verts, check Windows OK.
Non retesté sous Windows chez Redouane. Aucun push.
Re-notation morceau après corrections : Manus 7,5 ·
Kilo 7,5 · Groq 6 · Cohere 6 · OpenRouter 6, moyenne
≈ 6,6/10 (Gemini timeout, NVIDIA 503, Z.AI 429).
Plafond honnête sans retest Windows chez Redouane :
9/10 non atteignable pour ce morceau.

## Morceau réglages/playlist/PiP (17 déc. soir, local)
Effet réel de tous champs in-scope (mpv_properties testé +
app), édition texte overlay, playlist synchronisée mpv
(append/play-index, playlist-pos/path, EndFile EOF
chaînage), PiP AlwaysOnTop + restauration taille.
116 tests verts, check Windows OK. Audit scopé morceau :
tour1 ≈7,3/10, corrections (export réel, EQ audible,
langue EN, check_updates verrouillé), re-notation
Groq 8 · Cohere 8 · Manus (voir rapport) — plafond :
retest Windows chez Redouane requis pour 9 honnête.
Ressemblance globale ≈ 52 %. Aucun push.

## Morceau « zéro action de menu morte » (17 déc. 2026, local)

Registre pur dans `src/actions.rs` (`classify_menu_id`) : chaque
id de `build_menus` hors séparateurs est classé branchée,
dynamique (préfixe + paramètre validé contre les compteurs réels
du menu ouvert), parent cascade, ou grisée honnête avec raison.
Le dispatch `on_menu_item` de `src/main.rs` passe par ce
registre ; le fallback « pas encore branché » a disparu, une
entrée grisée cliquée affiche sa raison.

Inventaire mesuré (union de contextes sans média / média
complet pistes-chapitres-playlist-récents / plein écran /
extrêmes vitesse-volume / listes à un élément) : 250 ids dont
179 feuilles, 20 parents, 41 séparateurs, 10 menus. Avant :
144 feuilles activables quelque part, dont 43 tombaient sur le
fallback mort et 35 jamais activables. Après : 137 feuilles
activables toutes branchées (95 statiques + dynamiques
récents/playlist/chapitres/pistes/secondaire/format/rognage/
rotation) et 42 feuilles grisées avec raison, jamais
activables. Branchées au passage : récents et playlist en
cascade, piste audio externe (`audio-add`), sous-titres
externes (`sub-add`), secondaire et encodage, rognage
(`video-crop`), miroirs (`vf toggle`), mode musique, flotter
(premier plan de la fenêtre), taille ±/ajuster, masquer,
Explorateur, dossier des captures, sauvegarde playlist `.m3u`,
aller à (secondes ou mm:ss), filtres vidéo/audio (panneaux),
police (Réglages > Sous-titres), nouvelle fenêtre fichier et
adresse (nouveau processus), diagnostic copié, journaux,
aide et points forts réels, raccourcis Ctrl affichés câblés
au clavier. Grisées honnêtement faute de branchement propre :
suppression du fichier (pas de corbeille/confirmation),
delogo (pas d'éditeur de zone), verrouillage d'aspect,
rognage personnalisé, mises à jour (canal non configuré),
GitHub/site (aucun public), en plus des grisés existants
(Édition, Plugin, macOS, sous-titres en ligne, en-têtes,
listes vides, périphérique, filtres enregistrés).

Tests : inventaire récursif sur 10 contextes (toute feuille
activable branchée/dynamique, tout grisé avec raison et jamais
activable, ids uniques hors séparateurs, raccourcis affichés
cohérents avec le registre), paramètres dynamiques rejetés si
non-numériques/zéro/hors bornes/slug inconnu, garde lisant
`main.rs` (chaque branchée a un dispatch, fallback absent).
122 tests verts, 0 warning,
`cargo check --target x86_64-pc-windows-gnu --all-targets` OK.
Aucun push, ancien intact, bleu `#3b9bff` et panda inchangés.

Limites honnêtes : rien de ce morceau n'est prouvé sous
Windows chez Redouane (rendu, clics réels). À y vérifier en
priorité : valeurs mpv `video-crop` (dont `no` pour aucun),
`sub-codepage` forcé (`+utf-8`/`+cp1252`), `vf toggle
hflip/vflip`, ids de pistes supposés 1..n par type, texte des
raccourcis Ctrl remonté par Slint/winit, `explorer /select,`,
presse-papiers `clip`, nouvelle fenêtre en second processus
(fichiers de réglages/historique partagés). Les libellés des
sous-menus dynamiques alors génériques (« Piste 1 »,
« Élément récent 1 ») sont corrigés ci-dessous.

## Correction audit : libellés dynamiques réels (17 déc. 2026, local)

Défaut relevé par le conseil sur le morceau « zéro action
morte » : sous-menus dynamiques aux libellés génériques.
`MenuContext` porte maintenant, alignés par index sur les
compteurs (qui restent l'autorité des ids/bornes), les
libellés réels injectés à l'ouverture du menu depuis
libmpv (`track-list/N/lang` + `title`, repli nom propre du
fichier externe ; `chapter-list/N/title`), l'historique
(récents : titre réel ou nom de fichier propre) et la
playlist (nom de l'élément). Pistes vidéo/audio/sous-titres
et secondaire : « Langue — Titre » si les deux existent
(codes courants traduits en français, code inconnu affiché
tel quel, `und` = absent). Repli générique numéroté
uniquement si le titre est absent/vide/blanc. Tout libellé
est nettoyé à la construction des menus (contrôles, sauts
de ligne et marques de direction Unicode neutralisés,
blancs réduits) et borné à 80 caractères, ellipse comprise ;
les doublons dans un même sous-menu sont distingués par
« (1) », « (2) »… Compteurs libmpv bornés (512 pistes,
1 000 chapitres) pour ne pas figer l'ouverture du menu.

Tests : libellés réels utilisés partout (récents, playlist,
chapitres, pistes, secondaire), repli générique, doublons
distingués, nettoyage/borne, nom de fichier propre
(Windows/URL, extension média retirée, année conservée).
126 tests verts, 0 warning,
`cargo check --target x86_64-pc-windows-gnu --all-targets`
OK. Aucune note de conseil pour cette correction à ce
stade, aucun push.

Limites honnêtes : non prouvé sous Windows chez Redouane
(rendu réel des libellés libmpv selon les fichiers) ; la
qualité des titres dépend des métadonnées du fichier
(absentes = repli générique ou nom de fichier) ; table des
langues alors partielle (étendue depuis, voir ci-dessous) ;
l'index du
sous-titre secondaire reste déduit de `secondary-sid - 1`
(limite préexistante) ; titres tronqués au-delà de
80 caractères.

## Correction audit : table des langues étendue (17 déc. 2026, local)

Marge relevée par le conseil sur le morceau menus : table des
langues partielle dans `track_menu_label` (`src/menus.rs`).
Table devenue une donnée testable : 140 langues aux noms
français (297 codes reconnus avec les codes spéciaux ISO
`mul`/`mis`), en ISO 639-1 et 639-2/3, variantes
bibliographiques 639-2/B comprises (`fre`/`fra`/`fr`,
`ger`/`deu`, `chi`/`zho`…) et quelques anciens codes (`iw`,
`in`, `ji`, `sh`). Reconnaissance insensible à la casse ;
suffixes régionaux ou d'écriture (`fr-FR`, `pt-BR`, `zh-Hans`,
séparateur `-` ou `_`, quelle que soit la forme du code de
base) qualifiés pour 23 variantes connues (« Portugais
(Brésil) », « Français (Canada) », « Chinois traditionnel »…),
sinon repli sur la langue de base sans région inventée. Code
inconnu affiché tel quel, nettoyé ; `und`/`zxx`/vide valent
absence (le titre de piste seul reste affiché).

Tests dédiés : couverture (au moins 60 langues), aucun code en
double et chaque code/variante de la table se reconnaît,
variantes ISO et casse, suffixes régionaux et replis
(inconnu brut, `und` absent). 129 tests verts, 0 warning,
`cargo check --target x86_64-pc-windows-gnu --all-targets`
OK. Aucune note de conseil pour cette correction à ce stade,
aucun push.

Limites honnêtes : non prouvé sous Windows chez Redouane
(rendu réel selon les métadonnées des fichiers) ; une langue
hors table s'affiche en code brut ; un suffixe régional hors
des 23 variantes connues retombe sur la langue de base.

## Morceau menus 9/10 (17 déc. 2026 soir, local)
« Zéro action de menu morte » : 250 ids inventoriés,
137 feuilles activables branchées, 42 grisées raisonnées,
registre pur + validation dynamique, libellés réels
(libmpv/historique/playlist), langues 140/297 codes.
129 tests verts, 0 warning, check Windows OK.
Audit conseil scopé morceau (qualité du code réalisé) :
Gemini 9 · Groq 9 · Cohere 9 · OpenRouter 9 · Z.AI 9 ·
Manus Lite 9 (NVIDIA 503, Kilo timeout, rôles couverts),
moyenne 9,0/10, aucun bloquant. Exécution Windows chez
Redouane = étape séparée, push non autorisé à ce stade.
Ressemblance globale ≈ 54 %. Aucun push.

## Morceau anti-crash (17 déc. 2026 soir, local)

Crash réel chez Redouane après push du morceau menus :
panic `RefCell already borrowed` (main.rs:533), emprunt
temporaire de l'historique vivant pendant `open_path`.
Morceau élargi à toute la classe : audit exhaustif des
emprunts (tous dans `main.rs`, aucun dans les 13 autres
fichiers), invariant écrit (aucun emprunt ne traverse un
appel interface/dialogue/E/S/`invoke_*`, valeurs possédées
extraites puis relâche ; exception documentée : commande
libmpv, qui ne rappelle jamais Rust synchroniquement),
minuterie réécrite (effets collectés, instantané d'état,
cycle reporté sans consommer le canal d'événements),
rendu en `try_borrow` (frame sautée journalisée une fois
au lieu de panic, init Setup reportée retentée au frame
suivant car Slint ne réémet jamais RenderingSetup,
teardown GL en emprunt direct assumé dernière chance), `refresh_recents`/`apply_preferences`
sur instantané, sauvegardes historique/préférences sur
clone hors E/S, panneau réglages à effets collectés,
chapitres bornés 1 000, `lock_tolerant` (poison récupéré,
taille pré-mini assainie), journal de crash
(`pandia-neuf-crash.log`). Preuve mono-thread testée :
callback rendu libmpv sans `borrow`/`Rc`, `mpv.rs` sans
`RefCell`/`Rc` (thread événements = SyncSender + atomiques).
136 tests verts (129 lib + 7 main), 0 warning, check
Windows OK. Audit conseil scopé morceau : Groq 9 ·
Cohere 9 (robustesse puis architecture/simplicité
transférées) · Manus Lite 9,1 ; Gemini/OpenRouter/Z.AI
429, NVIDIA timeout, rôles couverts ; moyenne ≈ 9,0/10,
aucun bloquant. Exécution Windows du correctif à prouver
chez Redouane après accord de push. Ressemblance globale
≈ 54 % (inchangée). Aucun push, ancien intact.

## Morceau aperçu de seek (17 déc. 2026 soir, local)

Survol de la barre de progression façon IINA : bulle
heure visée + nom du chapitre, curseur bleu, repères de
chapitres sur la piste. Logique pure `src/seek_preview.rs`
(fraction/durée invalides rejetées, libellé nettoyé borné,
repères fusionnés si trop proches), chapitres chargés à
`FileLoaded` (borne 1 000, repères recalculés quand la
durée arrive après), survol sans seek, drag inchangé, OSC
maintenu pendant le survol. 154 tests verts, check Windows
OK. Non prouvé sur le PC de Redouane, aucun push.
Ressemblance globale ≈ 55 %.
Audit conseil scopé morceau (qualité du code, preuve PC
étape séparée) : Groq 9 · Manus Lite 9, aucun bloquant ;
Gemini/OpenRouter/Z.AI/OVHcloud 429, rôles transférés.
Note du morceau : 9/10. Ressemblance globale ≈ 55 %.

Correctif bulle invisible (vidéo Redouane 17 déc. 23 h 40 :
repères visibles, glisser OK, bulle absente au survol) :
cause = `moved` Slint seulement bouton pressé, et
`pointer-event` seulement bouton pressé/relâché (doc
Slint) : aucun ne voit le survol libre. Survol via
`changed mouse-x` (mis à jour dès que le curseur bouge
sur la zone), fermeture sur sortie/relâchement dehors,
bulle deux lignes heure + chapitre, géométrie pure
`bubble_geometry` testée aux extrêmes (1920, fenêtres
320/200/100/0, NaN), tactile = bulle pendant drag
seulement. 157 tests verts, check Windows OK, local,
aucun push, à prouver chez Redouane.
Re-notation conseil après corrections : Groq 9 ·
Cohere 9 · Manus Lite 9,2, aucun bloquant.
Note du morceau : environ 9,1/10.
Ressemblance globale ≈ 55 % (inchangée, bulle non
encore prouvée sur son PC).

## Morceau ouverture multiple (18 déc. 2026, local)

Façon IINA : plusieurs fichiers d'un coup, le premier joue,
les autres attendent dans la playlist. Logique pure
`src/launch.rs` (options/vides/non-médias écartés, doublons
insensibles à la casse écartés, guillemets nettoyés, borne
500, adresses http/https/rtsp/rtmp), file `queue_items`
(playlist affichée + playlist mpv en append, doublons et
fichiers absents écartés, notice « N fichier(s) en file »),
dialogue « Ouvrir » en sélection multiple, arguments de
lancement filtrés par existence. Avant : seul le premier
argument était pris. 164 tests verts, check Windows OK.
Non prouvé sur le PC de Redouane, aucun push.
Ressemblance globale ≈ 56 % (fonctions 68→70,
lancement 35→40).
Audit conseil scopé morceau : Groq 9 · Manus Lite 9,1,
aucun bloquant (Gemini 429, rôle transféré à Manus).
Note du morceau : environ 9,0/10.
Ressemblance globale ≈ 56 %.

## Morceau glisser-déposer complet (18 déc. 2026, local)

Façon IINA : déposer plusieurs fichiers d'un coup, un
dossier, ou des sous-titres. Avant, winit livrant un
événement par fichier, chaque dépôt remplaçait le
précédent : trois épisodes déposés n'en gardaient qu'un.
Maintenant le dépôt est regroupé (300 ms de calme, minuteur
réarmable, référence `Weak` sans cycle) : premier média
joue, reste en file dans la playlist, doublons écartés.
Un dossier déposé devient ses médias et sous-titres
directs, triés naturellement (épisode 2 avant 10), sans
récursion, fichiers cachés écartés, scan borné
globalement à 5 000 entrées avec arrêt net. Des
sous-titres déposés seuls s'ajoutent au film en cours
(premier sélectionné, suivants en réserve, déjà chargé
resélectionné sans doublon, choix mémorisé) ; déposés
avec un film, ils s'appliquent à son chargement, après
les choix mémorisés, et périment après 60 s sans
chargement. Dépôt sans rien d'ouvrable ou sous-titres
sans film : message clair, rien ne casse. Accueil :
« Glissez des films, un dossier ou des sous-titres ici. »
170 tests verts, 0 warning,
`cargo check --target x86_64-pc-windows-gnu --all-targets`
OK. Non prouvé sur le PC de Redouane, aucun push.
Ressemblance globale ≈ 57 % (fonctions 70→72,
lancement 40→45, élément non prouvé compté à moitié).
Audit conseil scopé morceau : Groq 9 · Manus Lite 10
plafonné à 9 par honnêteté, aucun bloquant après
corrections (cycle Rc, budget de scan, ignorés comptés,
cachés, doublon de sous-titre) ; Gemini/OpenRouter/Z.AI
429, rôles transférés. Note du morceau : environ 9,0/10.
Ressemblance globale ≈ 57 %.

## Morceau animations IINA complètes (18 déc. 2026, local)

Avant : fondu OSC 250 ms seul, et `animate x` sidebar
240 ms qui ne s'animait jamais (panneau créé par `if` à sa
position finale). Maintenant chaque élément visible
apparaît/disparaît aux durées relevées du cahier IINA,
toutes coupées à 0 ms par le réglage Animations
(`theme.rs` `AnimElement` pur et testé, 5 propriétés
durée nommées dans `ui/app.slint`, aucun `animate` en
durée littérale — garde de régression lisant le fichier) :
barre/titre/barre de menus/accueil/audio seul fondu
250 ms, sidebar vrai glissement de bord 240 ms ease-in
(fermée hors écran, contenu retenu pendant la sortie),
onglets pilule 300 ms ease-in-out, contrôles 200 ms
(glyphes lecture/pause en fondu croisé, vitesse, curseur
et bulle seek sans animer x pour suivre le curseur,
reprise accueil, survols), popover menu 200 ms
(adaptation : natif macOS sans durée écrite), OSD
apparition immédiate et sortie fondu 500 ms avec texte
retenu pendant la sortie. Overlays modaux (adresse,
édition texte) : fondu
d'entrée et de sortie 200 ms (présence retenue, clics
coupés dès la fermeture, focus champ à l'ouverture,
Échap ferme et rend le focus). Onglets : pilule 300 ms
plus transition push directionnelle du contenu
(décalage 24 px clippé, retour animé 300 ms). Courbes
non écrites chez IINA = défaut système macOS
ease-in-ease-out, plus aucun ease-out. Éléments masqués
sans vol de clics : TouchAreas `enabled` liées à l'état
visible, listes fermées `interactive` coupé +
`content-height` 0 (molette ignorée, vérifié dans le
code Slint 1.19.1), défilement des listes remis à zéro
à l'ouverture, overlay OSC masqué aligné sur la
position OSC choisie et sur la vidéo (double-clic
plein écran, molette volume), fonds bloquants
sidebar/menu/modales (un clic dans le vide ne met plus
la vidéo en pause ni ne traverse un fondu modal),
zone titre active. Réveil de l'OSC au mouvement libre
de la souris par `changed mouse-x/y` (vidéo, fond OSC,
overlay masqué, menus, titre, sidebar, popover) :
`moved` ne part que bouton pressé, et le blocage des
clics de l'OSC masqué avait supprimé l'ancien chemin
de réveil par la piste seek invisible. Auto-masquage
suspendu menu/panneau/modale ouverts (la barre de
menus s'éteignait sous un menu ouvert). Survol des
lignes de listes instantané comme les listes natives
macOS, aucune animation par ligne sur les grandes
playlists ; boutons en fondu 200 ms. Libellé vitesse
retenu pendant son fondu de sortie. Limites honnêtes :
indicateur/détail Réglages (100/250 ms) et recadrage
(200 ms) en constantes `theme.rs` sans élément dédié.
174 tests verts, 0 warning,
`cargo check --target x86_64-pc-windows-gnu --all-targets`
OK. Non prouvé sur le PC de Redouane, aucun push.
Ressemblance globale ≈ 59 % (animations 35→58 compté
à moitié car non prouvé PC, valeur pleine ≈ 82).
Audit conseil scopé morceau, tour final après
corrections des défauts réels relevés (auto-masquage,
clics traversants, focus/Échap modales, sortie modale,
push onglets, courbes système) : Manus Lite 9,5
plafonné à 9 · Cohere 9 · Groq 9 · Kilo 10 plafonné
à 9 · Z.AI Flash 10 plafonné à 9 (Gemini 429,
NVIDIA NIM 503, OVHcloud anonyme 429, rôles
transférés). Aucun bloquant réel restant selon les
cinq voix ; les réserves restantes portent sur les
constantes sans élément dédié et des durées à exposer
individuellement, ce qu'IINA ne fait pas (seul
l'interrupteur Disable animations existe, présent).
Note du morceau : 9,0/10. Ressemblance globale ≈ 59 %.

## Morceau raccourcis + navigation clavier (18 déc. 2026, local)

Choisi distinct des animations non encore prouvées chez
Redouane (fonctionnel, aucun changement visuel sauf les
raccourcis affichés dans le menu Lecture) pour ne pas
brouiller son test. Trou réel corrigé : les champs
Réglages « Élément suivant/précédent » (Maj+Droite/Gauche,
profil mpv `>`/`<`) n'étaient jamais appliqués —
Maj+Droite faisait un seek. Résolution clavier sortie de
`ui/app.slint` vers le module pur `src/shortcuts.rs`
(l'interface envoie touche nommée/caractère + Ctrl/Maj/
Alt/Meta, Rust rend l'action du dispatch existant) :
priorité Meta jamais interceptée, F1 et Ctrl des menus
réservés, 8 raccourcis personnalisables (ajout chapitre
suivant/précédent PageDown/PageUp), touches simples
historiques inchangées, Alt/AltGr sans effet. Édition
dans les Réglages validée (forme FR/EN, réservés, doublon
entre les 8) avec refus expliqué, acceptation = profil
Personnalisé ; le profil ne s'applique plus qu'au clic du
champ profil (avant, tout clic Réglages écrasait les
personnalisations). Champ invalide/réservé d'un ancien
fichier de réglages = repli sur le défaut. 184 tests
verts (9 nouveaux), 0 warning,
`cargo check --target x86_64-pc-windows-gnu --all-targets`
OK. Non prouvé sur le PC de Redouane, aucun push.
Ressemblance globale ≈ 59 % (inchangée à l'arrondi :
fonctions 72→74 compté à moitié car non prouvé PC,
valeur pleine ≈ 76, menus +1 compté à moitié).
**Audit conseil IA non réalisé dans cette session** :
appels sortants bloqués (403 tunnel / connexions fermées
sur Gemini, Groq, NVIDIA, OpenRouter, Cohere, Z.AI, Kilo,
OVHcloud ; Manus non tenté après le blocage confirmé).
Auto-audit adversarial fait (Ctrl+G libéré, seuls
Maj+Ctrl+G réservé), mais **aucune note /10 revendiquée**
tant que le conseil n'a pas noté : prompt d'audit prêt
dans la session de préparation, à lancer depuis le chat
principal avant présentation comme morceau prêt.

## Morceau menus cascade + clavier (18 déc. 2026, local)

Choisi indépendant du test animations en cours chez
Redouane. Avant : un sous-menu remplaçait la liste dans le
même panneau, pas de retour, aucune navigation au clavier,
grisés en blanc comme les actifs, clic extérieur = pause
vidéo menu toujours ouvert. Maintenant état pur
`src/menu_nav.rs` (pile menu + cascade, sélection unique
partagée souris/clavier) et deux panneaux côte à côte
(composant `MenuPanel`, fondu 200 ms existant, Animations
coupé = instantané) : flèches haut/bas sautant grisés et
séparateurs en bouclant, droite ouvre le sous-menu, gauche
le referme (au premier niveau sur une feuille : famille
suivante/précédente), Entrée valide (parent = ouvre),
Échap referme d'abord le sous-menu puis le menu,
début/fin/tabulation/page/première lettre (accents
ignorés), F10 ouvre la barre au clavier, modificateur seul
inerte (Maj avant Maj+Tab ne ferme plus), Ctrl/Alt ferment
puis laissent le raccourci agir. Souris cohérente : survol
parent = cascade ouverte, feuille/grisé = cascade refermée
après délai d'intention 300 ms (viser en diagonale),
famille surlignée en bleu Pandia et bascule au survol de la
barre, recliquer la famille ouverte ferme, clic extérieur
ferme sans pause, sélection bleue, grisés atténués,
séparateurs en trait, coches/libellés dynamiques/
raccourcis affichés préservés, dispatch par id partagé
clic/Entrée (zéro action morte inchangé). Cascade alignée
sur la ligne du parent même menu défilé (défilement suivi),
retournée à gauche ou panneaux resserrés si fenêtre étroite
(accueil 560), sélection clavier toujours visible
(défilement minimal), survol ignoré 300 ms après le clavier
(le défilement de révélation ne vole pas la sélection),
menu fermé si la fenêtre est redimensionnée. 198 tests
verts (14 nouveaux), 0 warning,
`cargo check --target x86_64-pc-windows-gnu --all-targets`
OK. Non prouvé sur le PC de Redouane, aucun push.
Ressemblance globale ≈ 61 % (menus 56→64 compté à moitié
car non prouvé PC, valeur pleine ≈ 72).
Audit conseil scopé morceau (18 déc. 2026, prompts par
rôle `~/workspace/proactivity/menu-cascade-audit/`) :
tour 1 Cohere 7 (séparateurs interactifs, F10), Groq
défauts sans note complète ; corrections réelles ensuite
(clic grisé garde menu+cascade ouverts, survol séparateur
inerte, tests ajoutés ; F10 menu ouvert = referme,
convention Windows documentée). Re-notation : Groq 9 ·
Cohere 9 · Manus Lite 9, aucun bloquant (Gemini 503,
Z.AI 429, OpenRouter timeout, rôles transférés).
Note du morceau : 9,0/10. Ressemblance globale ≈ 61 %.
Limites honnêtes : délai d'intention et alignement
cascade à ressentir chez Redouane, pas de mnémoniques
Alt+lettre (initiales en double), clic droit extérieur
sans effet. Aucun push.
Depuis : menus cascade prouvés sur le PC de Redouane,
donc menus comptés à leur valeur pleine 72 (voir
morceau suivant), et non plus 64 compté à moitié.

## Morceau Audio > Périphérique de sortie (18 déc. 2026, local)

Le sous-menu n'est plus grisé : modèle pur
`src/audio_devices.rs` (analyse des maps
`name`/`description`, `auto` écarté de la liste car
représenté par « Par défaut (automatique) », doublons
dédoublonnés, bornes 64 périphériques / 512 caractères,
sélection Default/Device/Unknown sans fausse coche),
lecture du nœud libmpv `audio-device-list` dans
`src/mpv.rs` (`mpv_get_property` format node,
copie bornée 256 entrées / 32 clés, libération par
`mpv_free_node_contents`, pointeurs nuls et formats
inattendus sans déréférencement aveugle), menu réel
dans `src/menus.rs` (défaut toujours activable même
sans média, périphériques réels cochés sur le courant,
libellés nettoyés/bornés et doublons distingués,
placeholder grisé honnête si liste vide), registre
`src/actions.rs` (famille dynamique indexée
`audio.peripherique.N` bornée par le compteur réel,
`defaut` branché, `aucun` grisé avec raison, parent
cascade ; zéro action morte inchangé) et dispatch
`src/main.rs` : liste relue au clic (périphérique
débranché entre-temps = message clair, rien changé),
`audio-device` appliqué à libmpv puis relu pour
vérification (refus = retour à la valeur précédente,
rien persisté), persistance dans le réglage existant
`audio.output_device` (même valeur que
`mpv_properties` réémet au lancement, Réglages
synchronisés si ouverts), notice OSD honnête (sans
libmpv : enregistré pour le prochain lancement
seulement ; échec de sauvegarde dit, pas masqué).
Sans libmpv, la coche retombe sur le réglage persisté.

204 tests verts (194 bibliothèque + 10 binaire ;
6 nouveaux : 5 `audio_devices` + 1 menu), 0 warning,
`cargo check --target x86_64-pc-windows-gnu
--all-targets` OK. Non prouvé sur le PC de
Redouane : la liste WASAPI réelle, le basculement
audible et la coche après redémarrage restent à voir
chez lui. Limites honnêtes : pas d'icône par type de
sortie, libellé = description libmpv (repli
identifiant, jamais inventé), vérification par
relecture exacte de `audio-device` (une normalisation
libmpv de la valeur serait traitée comme un refus avec
retour arrière). Aucun push, ancien Pandia intact.

Corrections audit conseil du même morceau (18 déc.
2026, local) : (1) retour arrière vérifié — logique
pure testée `apply_with_verified_rollback` : après un
refus, le précédent est réappliqué puis relu ; seul un
retour relu à l'identique est annoncé comme restauré,
sinon notice explicite d'état audio incohérent (ou
précédent illisible, retour au défaut tenté sans
garantie) et, dans tous les cas de refus, rien n'est
persisté ; liste illisible au clic ne conclut plus à
un débranchement, l'application vérifiée protège.
(2) Rafraîchissement en direct : `audio-device` et
`audio-device-list` observés libmpv (événements
coalescés jamais perdus, copie du nœud d'événement
sans le libérer car il appartient à libmpv, format
NONE/indisponible signalé sans vider la liste) ; menu
ouvert, l'instantané est reconstruit depuis le même
contexte en préservant famille, cascade et sélections
(`menu_nav::refresh_menus`, clé stable = nom du
périphérique car les ids sont positionnels, repli
actif le plus proche, survol différé annulé, bornes de
dispatch mises à jour) ; relecture à l'ouverture et
revérification au clic restent en filet si libmpv ne
notifie pas un changement de liste, et une observation
refusée est journalisée. (3) FFI nœud durci : code
retour `mpv_get_property` vérifié avant toute lecture
(erreur = rien lu, rien libéré), garde de libération
`mpv_free_node_contents` exactement une fois même en
forme inattendue, compteurs incohérents rejetés sans
fabriquer de liste vide, disposition des structures
`client.h` et copies possédées testées sur nœuds
synthétiques. 221 tests verts (211 bibliothèque + 10
binaire ; 17 nouveaux), 0 warning, check
windows-gnu `--all-targets` OK. Toujours non prouvé
chez Redouane : notification libmpv d'un branchement
WASAPI menu ouvert et basculement audible. Aucun push.

Ressemblance globale ≈ 62 % (calcul dans
`RESSEMBLANCE_IINA.md` : menus cascade prouvés PC
64→72 à pleine valeur, puis ce morceau non prouvé
compté à moitié, menus 72→73 et fonctions 74→75 ;
total pondéré ≈ 62,3).

Audit conseil morceau périphérique audio (18 déc. 2026) :
tour 1 sous le seuil (refresh live, rollback vérifié),
corrections réelles ci-dessus, re-notation Groq 9,2 ·
Gemini 9,5 · Manus Lite 10 plafonnés à 9 par honnêteté,
aucun bloquant (Cohere sans note exploitable, rôle
couvert). Note du morceau : 9,0/10. Ressemblance
globale ≈ 62 %. Aucun push.
