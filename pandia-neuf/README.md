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
état vide sobre façon Nami (panda 56, « Déposez une vidéo
ici », Ctrl+O) ; aucun écran d'accueil Reprendre, aucune
IPTV (supprimés le 24 déc. 2026, absents de Nami).
Historique, reprise de position, playlist locale
.m3u/.m3u8/.pls et ouverture d'URL restent. Aucune
fenêtre À propos / Points forts : absente de Nami, elle
a été purgée avec son moteur sans appelant ; seule la
version technique reste pour les mises à jour.
Aucun rognage personnalisé ni delogo : absents de Nami,
leurs éditeurs inouvrables et leurs moteurs sans
appelant ont été purgés le 24 déc. 2026.
Aucun filtre vidéo/audio enregistré : absent de Nami,
son moteur sans appelant a été purgé le 24 déc. 2026 ;
l'ancien fichier de filtres, s'il existe, est ignoré,
jamais effacé par le logiciel.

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

## Morceau Fichier > Supprimer le fichier en cours (18 déc. 2026, local)

L'entrée n'est plus grisée : corbeille réelle façon IINA,
jamais de suppression définitive silencieuse. Logique pure
`src/trash.rs` (éligibilité : fichier local existant en
cours seulement — flux, UNC/réseau, absent, dossier et lien
symbolique refusés avec raison ; confirmation nommant le
fichier et disant qu'il est récupérable dans la corbeille ;
plan d'après-suppression : premier élément suivant ou
accueil propre sans rebouclage, doublons retirés) et
déplacement système sans dépendance ajoutée : Windows
`SHFileOperationW` chargé dynamiquement de `shell32.dll`
avec `FOF_ALLOWUNDO | FOF_SILENT | FOF_NOERRORUI |
FOF_WANTNUKEWARNING`, sans `FOF_NOCONFIRMATION` — si
Windows ne peut pas recycler (corbeille désactivée,
fichier trop gros), son avertissement de suppression
définitive reste annulable ; lecteur fixe seulement
(`GetDriveTypeW`), amovible/réseau refusé avant tout appel
car la corbeille n'y est pas garantie. Linux : `gio trash`.
Menu activé seulement si éligible à l'ouverture
(`MenuContext.can_delete_current_file`), revérifié au clic
et à la confirmation (fichier en cours changé entre-temps
= annulation, jamais un autre fichier supprimé).
Confirmation modale dans l'interface (fondu 200 ms existant,
bleu Pandia) : Annuler/Échap sans aucun effet. Clavier
(état pur `DeleteConfirm` dans `src/trash.rs`, câblé par
le callback `delete-key`) : focus initial sur Annuler
(anneau extérieur bleu Pandia, visible aussi sur le bouton
bleu), donc Entrée/Espace immédiats annulent ; Tab,
Maj+Tab et flèches gauche/droite basculent entre Annuler
et « Mettre à la corbeille », Entrée/Espace activent le
bouton focalisé uniquement, Échap annule quel que soit le
focus, autres touches et raccourcis Ctrl/Alt/Meta avalés
sans effet. Clic inchangé sur les deux boutons.

Ordre sûr à la confirmation : (1) essai corbeille sans
couper la lecture ; (2) échec seulement (verrou Windows
probable) : arrêt libmpv pour libérer le fichier, réessais
bornés 30 × 50 ms ; (3) échec persistant : reprise du même
film à la même place de playlist, même position et même
pause, raison affichée en notice de reprise — la lecture
n'est pas perdue pour une corbeille refusée. Refus et
annulation dans le dialogue système ne coupent rien.
Succès : playlist libmpv reconstruite en miroir des
restants, élément suivant joué (pause respectée) ou
accueil propre 560×440 plein écran quitté, playlist
affichée, historique/récents et choix de pistes du fichier
nettoyés et sauvegardés, chapitres et reprise en attente
effacés. Registre zéro action morte : `fichier.supprimer`
branchée, 138 feuilles activables, 41 grisées raisonnées.

235 tests verts (225 bibliothèque + 10 binaire ;
14 nouveaux : éligibilité/refus, confirmation, plans
suivant/dernier/doublons/absent, reprise, chemin Windows
normalisé/refusé, drapeaux corbeille, refus absent/dossier/
lien sans toucher, faits disque, menu éligible seul,
nettoyages historique/pistes/playlist), 0 warning,
`cargo check --target x86_64-pc-windows-gnu --all-targets`
OK. Non prouvé sur le PC de Redouane : le déplacement
corbeille Windows réel, le verrou libmpv et sa libération,
le passage à l'élément suivant. Limites honnêtes :
lecteur amovible/réseau refusé (message explicite, passer
par l'Explorateur), chemins très longs > MAX_PATH et noms
non-UTF8 peuvent échouer proprement avec reprise, réessais
après arrêt bloquent l'interface au pire ~1,5 s, mini/PiP
non réinitialisé à l'accueil (comme Fermer). Test chez
Redouane uniquement sur une copie jetable, jamais un vrai
film. Aucun push, ancien Pandia intact.

Ressemblance globale ≈ 63 % (calcul dans
`RESSEMBLANCE_IINA.md` : périphérique audio depuis prouvé
chez Redouane donc compté à pleine valeur, puis ce morceau
non prouvé PC compté à moitié, menus 74→75 et fonctions
76→77 ; total pondéré ≈ 63,0).

Corrections audit conseil du même morceau (18 déc. 2026,
local ; remplacent les limites réessais/chemins longs
ci-dessus) : (1) Succès vérifié contre le disque —
logique pure `verify_outcome`/`confirm_gone` : après
`SHFileOperationW`/`gio`, l'absence du fichier doit être
prouvée (sonde `symlink_metadata`, seule l'erreur
« introuvable » vaut disparition ; `Path::exists` écarté
car il confond erreur et absence) avant tout nettoyage
playlist/historique, et `main.rs` revérifie juste avant
de nettoyer. Succès annoncé mais fichier toujours
présent, ou présence indéterminable = échec avec reprise
de lecture et notice claire, listes intactes ; un fichier
réapparu n'est pas re-supprimé. À l'inverse, disparu
prouvé malgré un code d'erreur = succès vérifié.
(2) Réessais après arrêt libmpv raccourcis : pauses
0/50/100/150/150 ms (total 450 ms ≤ 500 ms, au plus
5 appels système, contre 30 × 50 ms) — le verrou se
libère vite après `stop`, au-delà l'échec n'est presque
plus libmpv et l'interface ne reste pas figée ; mécanisme
non bloquant écarté (état playlist/historique à faire
traverser entre threads pour moins d'une demi-seconde).
(3) Chemins longs Windows : l'API shell reste limitée à
`MAX_PATH` (259 unités UTF-16 utiles) et rejette le
préfixe verbatim `\\?\` même sous la limite, donc aucun
préfixe ne sauve la corbeille shell ; le préfixe n'est
appliqué qu'aux sondes disque (éligibilité, existence,
chemin propre sans `.`/`..` seulement), où il lève la
limite sans casser `SHFileOperationW`. Au-delà de 259,
refus explicite avant confirmation (entrée menu
cliquable pour afficher le message et le remède :
raccourcir le chemin), filet sur l'absolu canonique avant
l'appel shell pour les chemins relatifs ; verbatim de
lecteur local accepté et normalisé sans préfixe,
verbatim UNC refusé comme réseau. 242 tests verts
(232 bibliothèque + 10 binaire ; 7 nouveaux), 0 warning,
check windows-gnu `--all-targets` OK. Toujours non
prouvé chez Redouane : corbeille Windows réelle et
libération du verrou. Aucun push.

UX clavier de la modale (18 déc. 2026, local) : focus
initial Annuler, bascule Tab/Maj+Tab/gauche/droite,
anneau bleu Pandia, Entrée/Espace sur le focalisé seul
(immédiats = annulation), Échap toujours annulation,
clic inchangé — détail ci-dessus. 246 tests verts
(236 bibliothèque + 10 binaire ; 4 nouveaux sur l'état
clavier), 0 warning, check windows-gnu `--all-targets`
OK. Non prouvé sur le PC de Redouane : l'anneau et les
touches dans la vraie fenêtre. Aucun push.

TOCTOU modale corbeille corrigé (18 déc. 2026, local) :
avant, un fichier remplacé ou modifié au même chemin
pendant l'affichage de la confirmation aurait été mis à
la corbeille alors que l'utilisateur n'avait confirmé
que l'ancien. Maintenant l'identité du fichier est
capturée à l'ouverture de la modale (`capture_identity`
dans `src/trash.rs` : chemin canonique normalisé —
jonctions/liens parents résolus, verbatim Windows
retiré — taille, date de modification, et couple
volume/index sans dépendance ajoutée : `dev`/`ino` Unix
via std, numéro de série de volume + index Windows via
`GetFileInformationByHandle` chargé dynamiquement de
`kernel32.dll`, poignée en attributs seuls et partage
maximal ; index indisponible = repli chemin + taille +
date, jamais un blocage) et revérifiée juste avant
chaque tentative de corbeille, premier essai et
réessais après arrêt libmpv compris
(`move_to_trash_verified`, comparaison pure
`compare_identity` : un remplacement à taille et date
restaurées est attrapé par l'index ; index connu à la
capture puis perdu = annulation fermée). Différence,
disparition ou identité illisible = refus avant tout
appel système, notice claire (« a changé depuis
l'ouverture de la confirmation… suppression annulée,
rien n'a été supprimé »), et à la première tentative la
lecture n'a jamais été coupée (notice « Lecture
inchangée », playlist/historique intacts). Identité
illisible dès l'ouverture (absent, lien, dossier, date
ou chemin réel illisibles) = modale non ouverte, pas de
confirmation à l'aveugle. 252 tests verts
(242 bibliothèque + 10 binaire ; 6 nouveaux : comparaison
pure champ par champ, normalisation canonique, capture
réelle inchangée, modifié/remplacé/disparu refusés sans
toucher au fichier, déplacement vérifié refusé fichier
intact, refus de capture absent/dossier/lien), 0 warning,
check windows-gnu `--all-targets` OK. Limites honnêtes :
l'API corbeille travaille par chemin, pas par
descripteur ouvert, donc une fenêtre de quelques
microsecondes subsiste entre revérification et appel
système (contre toute la durée de la modale avant) ;
un fichier en cours d'écriture (téléchargement) verra
sa suppression annulée et devra être reconfirmé ;
l'index Windows réel et le partage avec libmpv en
lecture restent à prouver sur le PC de Redouane, sur
copie jetable uniquement. Aucun push.

Derniers durcissements corbeille (18 déc. 2026, local) :
(1) Lecture seule détectée à l'ouverture de la
confirmation — faits disque de l'éligibilité
(`FileFacts.readonly`, attribut du fichier suivi via
std, porté par `DeleteCandidate`) — et signalée dans
la modale : « Attention : ce fichier est en lecture
seule. Windows peut refuser de le mettre à la
corbeille ; Pandia ne forcera rien (l'attribut lecture
seule ne sera pas retiré). » Pas un refus
d'éligibilité (entrée de menu et confirmation restent
possibles), et rien n'est forcé : aucun
`set_readonly` dans le code de production, drapeaux
shell inchangés, pas de suppression définitive de
remplacement si Windows refuse. (2) Notice d'échec
différenciée selon la cause au lieu du générique
« refusé par Windows (code N) » : mapping pur testé
`TrashFailureCause` — verrouillé/accès refusé (Win32
5/32/33, `DE_ACCESSDENIEDSRC`, nature d'erreur
`PermissionDenied`/`ReadOnlyFilesystem`, détail gio
FR/EN), absent (2/3, `NotFound`), chemin trop long
(206, `DE_PATHTOODEEP`/`DE_FILENAMETOOLONG`,
`InvalidFilename`), autre cause = code système
affiché tel quel (`DE_INVALIDFILES` y reste : source
invalide n'est pas une preuve d'absence). Branché sur
le code retour `SHFileOperationW`, les sondes/
canonicalisations d'identité et de chemin, le détail
`gio trash` (classé sur le texte complet, affichage
borné) et la recapture d'identité pendant la modale
(cause gardée, plus de « changé ou disparu »
générique). La cause décide aussi de l'ordre sûr :
verrouillé et cause inconnue restent réessayables
après arrêt libmpv (`Failed`), absent et chemin trop
long ressortent en refus sans couper la lecture ;
`gio`/`shell32` introuvables passent aussi en refus
(arrêter la lecture ne les ferait pas apparaître).
257 tests verts (247 bibliothèque + 10 binaire ;
5 nouveaux : lecture seule éligible + modale signalée
sans forçage, faits disque lecture seule réelle,
mapping pur codes shell Windows, mapping pur
E/S + détail système, notices différenciées et classe
de réessai), 0 warning, check windows-gnu
`--all-targets` OK. Limites honnêtes : attribut
lecture seule posé ou retiré pendant l'affichage de
la modale non re-signalé (l'identité ne le couvre
pas ; si Windows refuse ensuite, la notice nomme la
lecture seule parmi les causes possibles, et rien
n'est forcé dans les deux sens) ; comportement réel
de `SHFileOperationW` face à un fichier lecture seule
et notices sur le PC de Redouane toujours à prouver,
sur copie jetable uniquement. Aucun push.

Audit conseil morceau corbeille (18 déc. 2026) : tours
sous le seuil corrigés réellement (succès vérifié
contre disque, réessais 450 ms, chemin trop long refusé
avant confirmation, focus clavier Annuler d'abord,
identité fichier anti-substitution, lecture seule
signalée, notices par cause), re-notation finale
Groq 9 · Kilo 10 plafonné à 9 · Manus Lite 9,5
plafonné à 9, aucun bloquant (Gemini 503, Z.AI 429,
OpenRouter sans note, rôles transférés).
Note du morceau : 9,0/10. Ressemblance globale ≈ 63 %.
Aucun push, à prouver chez Redouane sur copie jetable.

## Morceau verrou d'aspect de la fenêtre (18 déc. 2026, local)

Vidéo > Verrouiller l'aspect de la fenêtre, façon IINA :
entrée activable seulement avec une vraie piste vidéo
hors mode musique (grisée à l'accueil et en audio seul),
cochée quand le verrou de session est actif, dispatch
réel par le registre (`video.verrouiller_aspect` passe
des grisées aux branchées : 139 feuilles activables,
40 grisées raisonnées). État de session seule, comme
« Flotter au-dessus » : rien persisté, repart coupé au
lancement suivant. Désactivation = retour libre
immédiat, aucune taille imposée.

Modèle pur `src/aspect_lock.rs` : ratio cible =
`dwidth`/`dheight` libmpv (affichage réel du film) à
l'activation, repli ratio courant de la fenêtre si
libmpv ne le donne pas encore, refus si rien de fiable ;
ratio recapturé à chaque nouveau fichier vidéo chargé
(épisode suivant d'un autre format), ancien gardé si
illisible. À l'activation hors suspension, la fenêtre
prend tout de suite la forme du film (largeur gardée,
hauteur corrigée, bornée à l'écran courant) pour ne pas
verrouiller les bandes de la fenêtre 16:9 d'ouverture
sur un film 2,39:1. Pendant un redimensionnement,
correction branchée sur la minuterie d'interface
existante de 100 ms (aucun polling nouveau, aucune
lecture libmpv répétée) : la dimension la plus bougée en
relatif est suivie, l'autre est déduite ; bornes
minimum 320×200 et écran courant (marges bordures/
titre/barre des tâches) en réduction proportionnelle.
Anti-boucle : la taille demandée par l'application
(correction, menu Taille, ouverture d'un film) est
mémorisée et son observation ne redéclenche rien ; si le
système borne autrement, la taille observée devient la
référence et une fenêtre immobile ne reçoit plus de
correction. Suspension sans lutte en plein écran,
maximisé, mini/PiP, fenêtre réduite, accueil et audio
seul/mode musique ; à la sortie, la taille restaurée
devient la référence sans correction rétroactive, le
prochain tirage corrige. Le panneau latéral est un
recouvrement qui ne change pas la géométrie vidéo : il
ne suspend pas. Les actions Taille moitié/normale/
double et ± respectent le ratio quand le verrou est
actif au lieu de le casser.

268 tests verts (258 bibliothèque + 10 binaire ;
11 nouveaux : coin tiré en largeur et en hauteur, bord
seul, déjà au ratio, bornes min/max et incompatibles,
vertical 9:16 et très large 2,39:1, tailles/ratio
NaN/infini/négatifs rejetés, activation qui prend la
forme du film, système qui borne autrement sans boucle,
suspension plein écran/maximisé/mini/réduit/audio et
reprise, taille programmatique, nouveau film même et
autre ratio, menu vidéo seulement et coche réelle),
0 warning, `cargo check --target
x86_64-pc-windows-gnu --all-targets` OK.

Limites honnêtes : non prouvé sur le PC de Redouane.
La correction passe par la minuterie de 100 ms, pas par
le redimensionnement natif Windows (`WM_SIZING`) :
pendant le tirage, la fenêtre peut suivre la souris
puis se recaler à la forme du film au relâchement, et
le comportement exact de Slint/winit pendant un tirage
en cours reste à voir chez lui. Changer format
d'image, rognage ou rotation pendant le verrou ne
recapture pas le ratio (décocher/recocher pour le
reprendre) ; le repli ratio-fenêtre, quand `dwidth`/
`dheight` sont indisponibles, verrouille la forme
courante et non celle du film. Bornes d'écran estimées
(marges 1 %/6 %) et DPI mixte multi-écran non prouvés.
Audit conseil fait le 18 déc. 2026 : correctifs réels
appliqués (tailles finies aberrantes rejetées avant
calcul, plafond 32 768 px logiques ; recapture du
ratio nouveau fichier réessayée chaque tick tant que
`dwidth`/`dheight` absents, bornée ~5 s), re-notation
Groq 9 · Manus Lite 9 · OpenRouter 10 plafonné à 9,
aucun bloquant (Gemini 503, Z.AI 429 après une fausse
alerte DPI vérifiée dans le code, Cohere/Kilo timeout,
rôles transférés). Note du morceau : 9,0/10. Aucun
push, ancien Pandia intact, bleu `#3b9bff` et panda
détouré inchangés.

Ressemblance globale ≈ 63 % inchangée à l'arrondi
(calcul dans `RESSEMBLANCE_IINA.md` : gain plein estimé
+2 menus et +2 fonctions compté à moitié car non prouvé
PC, menus 75→76 et fonctions 77→78 ; total pondéré
≈ 63,3).

## Morceau rognage personnalisé (18 déc. 2026, local)

Vidéo > Rognage > Personnalisé… réel, façon IINA : entrée
activable seulement avec une vraie piste vidéo hors mode
musique (grisée à l'accueil et en audio seul), cochée quand
le rognage courant est un rectangle personnalisé, dispatch
réel par le registre (`video.rognage.personnalise` passe
des grisées aux branchées : 140 feuilles activables,
39 grisées raisonnées). Bleu Pandia `#3b9bff` et panda
détouré inchangés, aucun push, ancien Pandia intact.

Éditeur modal simple : carte basse translucide (l'image
reste visible derrière, fondu 200 ms relevé pour le
recadrage, coupé = instantané par le réglage Animations),
quatre marges Gauche/Droite/Haut/Bas en % de l'image source
ou en px depuis chaque bord, bascule %/px qui convertit les
valeurs (arrondis vers le bas, jamais rogner plus), aperçu
réel en direct dans libmpv à chaque frappe valide,
Réinitialiser (marges à zéro, aperçu sans rognage),
Annuler/Échap, Appliquer, Tab/Maj+Tab entre champs,
Entrée applique, focus initial sur Gauche avec anneau
bleu Pandia sur le champ focalisé, aucun raccourci lecteur
ne traverse la modale, OSC qui ne se masque pas dessous.

Modèle pur `src/custom_crop.rs` : branchement sur la même
propriété libmpv `video-crop` que les rognages ratio
existants, sous sa forme rectangle `WxH+X+Y` — le
personnalisé remplace donc un ratio et inversement, sans
les casser, et les miroirs horizontal/vertical
(`vf toggle hflip/vflip`) ne sont jamais touchés. À
l'ouverture, aucun aperçu n'est écrit (l'image ne saute
pas) : les champs partent du rognage courant, rectangle
relu en % ou ratio converti en marges centrées
équivalentes. Annuler/Échap restaurent exactement la
chaîne `video-crop` capturée à l'ouverture (ratio,
rectangle, `no`, même une valeur inconnue) ; Appliquer
sans modification garde l'état d'origine au lieu de le
réécrire en rectangle approché ; Appliquer après
Réinitialiser retire le rognage (coche Aucun), après
marges non nulles coche Personnalisé. Validation bornes :
NaN/infini/négatif/texte rejetés avec le champ fautif
nommé (virgule décimale et suffixes %/px acceptés), jamais
d'image vide (au moins 16 px restants en large et en haut,
champ invalide = erreur affichée et dernier aperçu valide
intact, Appliquer refuse et reste ouvert), coordonnées
paires sans rogner plus que demandé. Dimensions source
lues dans `video-params/w|h` (avant rognage), replis
`width/height` puis `dwidth/dheight` ; si le fichier
change pendant l'édition, les % se réinterprètent sur la
nouvelle image et les px sont revalidés contre elle.

Correctif du 18 déc. après test chez Redouane : Échap
ne fermait pas l'éditeur (la modale est hors du
FocusScope d'accueil, la touche rejetée par un champ ne
lui remontait jamais). La modale vit maintenant dans son
propre FocusScope ancêtre des champs, capture Échap/Tab
avant le champ focalisé ; même Échap ajouté sur les
champs adresse/édition, hors FocusScope eux aussi, et
Annuler ferme toujours même si la session a disparu.

290 tests verts (279 bibliothèque + 11 binaire ;
21 nouveaux : 20 sur le modèle pur — analyse NaN/infini/
négatif, rectangles % et px, arrondi pair, image vide
refusée à 16 px près, classement/restauration exacte,
marges initiales rectangle/ratio, session
annuler/appliquer/reset/bascule d'unité/fichier changé,
focus clavier — et 1 sur le menu vidéo seulement + coche
réelle), 0 warning, `cargo check --target
x86_64-pc-windows-gnu --all-targets` OK.

Corrections d'audit conseil (18 déc. 2026, tour 1 Cohere 8,
OpenRouter 8, Manus Lite 8,5, aucun bloquant ; Groq
413/vide, Gemini 503, NVIDIA timeout, Z.AI/OVH 429, rôles
transférés) : source impaire au bord, taille impaire
gardée plutôt que rogner 1 px de plus que demandé ;
retour exact aux valeurs d'ouverture (retaper, bascule
d'unité seule) = état d'origine exact gardé, aucun aperçu
rectangle approché écrit, valeur inconnue non effacée par
un 0 retapé (Réinitialiser explicite retire toujours
vraiment) ; focus rendu au champ courant après clic
%/px/Réinitialiser ; vidéo arrêtée/en erreur ou passée en
audio seul pendant l'édition = modale annulée proprement
avec restauration de l'état d'ouverture ; message NaN
direct nommant le champ. Tour 2 (OpenRouter 8,5 prêt,
Groq 7,5, Manus 7,5, Cohere timeout) : vraie régression
trouvée par Manus et corrigée — une bascule d'unité dont
la conversion s'écarte de l'origine marque la session
modifiée et Appliquer juge les champs, jamais le seul
drapeau, donc aucune modification perdue ; grâce de
500 ms avant l'auto-annulation (changement de fichier) ;
`explicit_reset` levé dès que l'utilisateur reprend la
main avec des marges non nulles ; fichier changé avec
les mêmes % qu'à l'ouverture réinterprétés sur la
nouvelle image (`initial_source`, bloquant Manus tour 3
corrigé et testé). Re-notation finale tour 4 : Groq 9,
Cohere 9, OpenRouter 9 (tour 3, avant ce dernier
correctif), Manus Lite 9, aucun bloquant. Note du
morceau : 9,0/10. Aucun push, ancien Pandia intact.

Depuis le morceau précédent, prouvés chez Redouane et donc
comptés à pleine valeur dans la grille : verrou d'aspect,
animations IINA, raccourcis et corbeille. Ce morceau
rognage, lui, n'est pas encore prouvé sur son PC : compté
à moitié. Ressemblance globale ≈ 67 % (calcul détaillé
dans `RESSEMBLANCE_IINA.md`).

Limites honnêtes : non prouvé sur le PC de Redouane
(rendu de la carte, focus/Tab réels dans les champs,
aperçu rectangle libmpv sous Windows). Éditeur numérique
simple, pas de zone de rognage à poignées glissables comme
IINA. Le rognage n'est pas persisté (session seulement,
comme les ratios) et la propriété `video-crop` persiste
d'un fichier à l'autre dans la session : un rectangle en
px appliqué à un épisode de dimensions différentes
rognera autrement (les % de l'éditeur, eux, se
réinterprètent à la réouverture). Vidéos anamorphiques ou
avec rotation : dimensions codées utilisées, combinaison
non prouvée. Changer le rognage pendant le verrou
d'aspect ne recapture pas son ratio (décocher/recocher,
limite déjà connue).

## Morceau delogo (18 déc. 2026, local)

Vidéo > Delogo… réel, façon IINA : entrée activable
seulement avec une vraie piste vidéo hors mode musique
(grisée à l'accueil et en audio seul), cochée quand un
filtre `delogo` actif est dans la chaîne `vf` libmpv
(un delogo désactivé `!delogo` ou caché dans un `lavfi`
ne coche pas), dispatch réel par le registre
(`video.delogo` passe des grisées aux branchées : 141
feuilles activables, 38 grisées raisonnées). Bleu Pandia
`#3b9bff` et panda détouré inchangés, aucun push, ancien
Pandia intact.

Éditeur modal simple, même carte basse translucide que le
rognage prouvé (image visible derrière, fondu 200 ms
coupé = instantané par le réglage Animations, même
capture Échap/Tab par le FocusScope de la modale) : zone
X/Y/Largeur/Hauteur en % de l'image source ou en px,
bascule %/px qui convertit par les bords, aperçu réel en
direct dans libmpv à chaque frappe valide,
Réinitialiser (champs à zéro, aperçu sans delogo),
Annuler/Échap, Appliquer, Tab/Maj+Tab entre champs,
Entrée applique, focus initial sur X avec anneau bleu
Pandia, aucun raccourci lecteur ne traverse la modale,
OSC qui ne se masque pas dessous, un seul éditeur à la
fois (rognage et delogo s'excluent). Sans delogo
existant, les champs partent d'une zone par défaut
haut-droite (X 80, Y 5, Largeur 15, Hauteur 10 %) sans
aucun aperçu écrit à l'ouverture : Appliquer l'applique,
Annuler ne change rien, basculer d'unité seule ne
l'applique pas en surprise. Avec un delogo existant, les
champs partent de sa zone relue en %.

Modèle pur `src/delogo.rs` : branchement sur le filtre
libmpv `delogo=x=…:y=…:w=…:h=…` de la chaîne `vf`
(interpolation des pixels autour du logo, bande par
défaut de libmpv). Seul le segment `delogo` est remplacé
ou retiré, à sa place, libellé `@nom:` conservé : les
autres filtres (miroirs `hflip`/`vflip`, `lavfi=[…]` à
virgules internes, quoting `%n%`) sont préservés tels
quels dans leur ordre. Annuler/Échap restaurent
exactement la chaîne `vf` capturée à l'ouverture
(chaîne vide d'origine = `vf clr`) ; Appliquer sans
modification garde un delogo existant tel quel, même
illisible ou avec bande/`show` que l'éditeur ne gère pas
(remplacé dès qu'on modifie la zone ; un delogo désactivé
est activé) ; Appliquer après Réinitialiser ou champs
tout à zéro retire le delogo (coche enlevée) ; retour
exact aux valeurs d'ouverture = état d'origine gardé,
bascule d'unité seule sans décalage d'1 px. Validation
bornes : NaN/infini/négatif/texte rejetés avec le champ
fautif nommé (virgule décimale et suffixes %/px
acceptés), largeur/hauteur nulles refusées sauf tout à
zéro, zone hors image refusée, et borne libavfilter
vérifiée avec ffmpeg 8.1 le 18 déc. : au moins 1 px de
bord tout autour (`x ≥ 1`, `y ≥ 1`, bord droit/bas à
1 px de l'image), sinon le filtre refuse de se
configurer — refusé ici avec message clair plutôt
qu'envoyé cassé à libmpv. Champ invalide = erreur
affichée et dernier aperçu valide intact, Appliquer
refuse et reste ouvert. Dimensions source lues comme le
rognage (`video-params/w|h`, replis `width/height` puis
`dwidth/dheight`) ; fichier changé pendant l'édition :
les % se réinterprètent, les px sont revalidés, et si les
dimensions courantes deviennent inconnues, aperçu/
Appliquer/bascule refusent avec message au lieu de valider
sur les anciennes dimensions (audit conseil 18 déc.) ; vidéo
arrêtée ou passée en audio seul pendant l'édition =
modale annulée proprement avec restauration (grâce
500 ms, comme le rognage).

311 tests verts (299 bibliothèque + 12 binaire ;
21 nouveaux : 19 sur le modèle pur — analyse
NaN/infini/négatif, rectangles % et px, zéro/partiel,
bord d'1 px exigé partout, chaîne `vf` préservée
(miroirs, libellé, `lavfi`, quoting), coche et lecture
existant/illisible/désactivé, session
annuler/appliquer défaut/existant/reset/bascule sans
surprise ni décalage/fichier changé — 1 sur le menu
vidéo seulement + coche réelle, 1 garde Échap modale
dans le binaire), 0 warning, `cargo check --target
x86_64-pc-windows-gnu --all-targets` OK.

Depuis le morceau précédent, prouvés chez Redouane et
donc comptés à pleine valeur dans la grille : rognage
personnalisé et son Échap. Ce morceau delogo, lui, n'est
pas encore prouvé sur son PC : compté à moitié.
Ressemblance globale ≈ 68 % (calcul détaillé dans
`RESSEMBLANCE_IINA.md`).

Correctif du 18 déc. après vidéo de Redouane (accueil
maximisé, clics menus/récents/Ouvrir sans effet, fenêtre
OS vivante) : les modales rognage et delogo, FocusScope
plein écran en derniers éléments, sont désormais
totalement inertes fermées (`enabled` gaté sur
l'ouverture, `visible` retardé le temps du fondu de
sortie puis faux : ni dessin, ni click-to-focus, ni zone
de clic — l'overlay invisible ne peut plus avaler les
clics ni voler le focus, fondu de sortie préservé,
re-focus du premier champ différé d'une frame) ;
ouvertes, le fond bloque sans action, un clic hors
carte ne perd pas l'aperçu en cours.
312 tests verts (1 garde anti-régression ajoutée),
`cargo check --target x86_64-pc-windows-gnu` OK.
Même correctif, écriture `vf` durcie : commande mpv
`vf set` / `vf clr ""` au lieu de la propriété `set vf`
et d'un `vf clr` sans argument (toujours refusé par
mpv : Annuler ne restaurait jamais une chaîne d'origine
vide, l'aperçu restait collé). La commande vérifie la
recréation de la chaîne vidéo et annule si le filtre
échoue, erreur visible au lieu d'une chaîne cassée.
Non prouvé sur son PC tant qu'il n'a pas retesté :
accueil cliquable, puis Delogo Appliquer/Échap.

Limites honnêtes : non prouvé sur le PC de Redouane
(rendu de la carte, focus/Tab réels, aperçu `vf delogo`
sous Windows, présence du filtre delogo dans sa libmpv).
Éditeur numérique simple, pas de zone à poignées
glissables ni de rectangle de repérage `show=1` comme
IINA ; pas de réglage de bande (défaut libmpv, une
bande/`show` préexistants sont perdus si la zone est
modifiée, gardés si elle est inchangée). Le delogo n'est
pas persisté (session seulement) et la chaîne `vf`
persiste d'un fichier à l'autre dans la session : un
rectangle en px appliqué à un épisode de dimensions
différentes peut sortir de l'image et être refusé par
libmpv (les % de l'éditeur, eux, se réinterprètent à la
réouverture). Coordonnées dans l'image source codée :
combinaisons anamorphique/rotation/miroir/rognage non
prouvées.

## Morceau filtres enregistrés (18 déc. 2026, local)

Vidéo > Filtres vidéos enregistrés et Audio > Filtres
audio enregistrés réels, façon IINA (avant : parents
grisés « aucun filtre ») : liste des filtres enregistrés
cochée seulement si la chaîne `vf`/`af` courante relue de
libmpv est exactement la chaîne enregistrée, séparateur,
« Enregistrer les filtres actuels… » (activable seulement
avec un média, libmpv et une chaîne non vide), et
sous-cascade « Supprimer un filtre enregistré » quand la
liste n'est pas vide. Liste vide = placeholder grisé
honnête. Sans média ou sans libmpv, appliquer/enregistrer
sont grisés ; supprimer, geste local, reste possible même
à l'accueil. Registre actions.rs à jour (ids dynamiques
`.N` appliquer/supprimer bornés par les compteurs réels
du contexte, parents cascade, inventaire zéro action
morte) ; bleu Pandia `#3b9bff` et panda détouré inchangés,
aucun push, ancien Pandia intact.

Enregistrer capture la chaîne libmpv au clic, puis demande
le nom par la modale d'édition texte existante, durcie
selon la leçon clics/Échap du 18 déc. (FocusScope ancêtre
capturant Échap/Tab avant le champ, `visible` retardé
après le fondu de sortie + `enabled` gaté, jamais opacity
0 seule ; Annuler/Échap oublient l'enregistrement en
attente). Nom validé : non vide, 64 caractères maximum,
sans caractères de contrôle ni marques de direction.
Doublon de nom (insensible à la casse, par type) = refus
clair avec modale rouverte saisie gardée, jamais de
remplacement silencieux : supprimer l'ancien ou choisir
un autre nom. Persistance atomique séparée
(`saved-filters.txt`, temp + fsync + rename comme
`track-choices.txt`), relue au lancement, lignes
corrompues rejetées une à une sans crash, plafonds
64 filtres par type et chaîne de 2 048 caractères.

Sécurité : le fichier est une donnée non fiable, chaque
chaîne est revalidée à la relecture, à l'enregistrement
et à l'application. Les filtres sources qui chargent un
fichier ou un flux arbitraire sont refusés partout
(`movie=`, `amovie=`, `lavfi=[movie=…]`, `subtitles=`,
`textfile=`/`fontfile=`, paramètres `file=`/`filename=`…,
URL `://`, normalisation casse/blancs/échappements) :
une chaîne enregistrée ne devient jamais un vecteur de
lecture de fichier. Liste de refus, pas un bac à sable,
même prudence que les options mpv libres (panels.rs) ;
un texte légitime contenant « movie= » est refusé aussi,
prix assumé. Le retour arrière ne réenvoie jamais une
chaîne précédente dangereuse.

Appliquer remplace la chaîne entière, façon IINA, par la
commande mpv `vf set`/`vf clr ""` ou `af set`/`af clr ""`
(jamais la propriété) : miroirs/delogo côté vidéo,
égaliseur/normalisation gérés (`@pandia-eq`/
`@pandia-normalize`) côté audio sont remplacés aussi, et
la notice le dit, jamais en silence. Entrée du menu
revérifiée exacte dans le magasin avant effet (liste
changée = rien appliqué), chaîne précédente relue,
application vérifiée par relecture, refus libmpv =
retour arrière vérifié ou échec dit explicitement.
Supprimer retire du magasin, persiste, prévient, et ne
change pas la chaîne en cours ; échec de sauvegarde =
magasin restauré, notice claire, dans les deux sens.

322 tests verts (308 bibliothèque + 14 binaire ;
10 nouveaux : 8 sur le module pur `src/saved_filters.rs`
— noms, bornes, chaînes dangereuses, doublons/plafond,
suppression exacte, aller-retour fichier et corruption,
coche exacte, application/retour arrière simulés —,
1 sur les menus, 1 garde branchement + modale inerte
dans le binaire), 0 warning, `cargo check --target
x86_64-pc-windows-gnu --all-targets` OK.

Depuis le morceau précédent, prouvés chez Redouane et
donc comptés à pleine valeur dans la grille : correctif
clics overlay invisible (robustesse, aucun point en
attente dessus : le compter en plus doublerait le delogo)
et delogo (moitié restante menus +1, fonctions +1). Ce
morceau filtres enregistrés, lui, n'est pas encore prouvé
sur son PC : gain plein estimé +2 menus et +2 fonctions
(deux sous-menus, enregistrer/appliquer/supprimer)
compté à moitié, soit menus +1 et fonctions +1.
Ressemblance globale ≈ 69 % (calcul détaillé dans
`RESSEMBLANCE_IINA.md`).

Limites honnêtes : non prouvé sur le PC de Redouane
(cascade à trois niveaux, modale de nom, application
`vf`/`af` sous Windows). La coche exige l'égalité exacte :
si libmpv normalise une chaîne relue différemment de la
forme enregistrée, pas de coche, même si le filtre est
équivalent. Appliquer un filtre audio enregistré remplace
l'égaliseur/normalisation en cours, mais changer ensuite
un Réglage réécrira la chaîne `af` gérée (panels.rs), et
les réglages rapides peuvent réécrire `vf`/`af` : le
filtre enregistré reste dans la liste, réapplicable en un
clic. Pas de renommage ni de réordonnancement, pas
d'export/import ; nom refusé = modale rouverte, mais
chaîne/plafond/sauvegarde refusés ferment la saisie avec
notice. Un filtre vidéo reste applicable en audio seul
(libmpv juge, refus = retour arrière + notice).

Corrections audit du morceau filtres enregistrés
(18 déc. 2026, local, aucun push) : (1) Retour arrière
strict — `apply_chain` n'annonce `RefusedRolledBack` que
si la commande de retour est acceptée ET la relecture
redonne exactement la précédente ; retour refusé avec
relecture conforme = `RefusedRollbackFailed` (état non
prouvé, notice claire). Cible vide acceptée + relecture
vide = effacement `Applied`, plus un faux refus suivi
d'un retour arrière. (2) `lavfi` refusé comme segment
entier, même graphe innocent (`lavfi=[scale=…]` n'est
plus enregistrable : son langage peut embarquer
`movie=`), y compris `@libellé:lavfi`, `!lavfi` et
imbriqué en paramètre ; protocoles sans `://` refusés
dans la forme normalisée (`file:`, `pipe:`, `concat:`,
`data:`, `fd:`, `crypto:`). Faux positifs assumés et
documentés : un paramètre légitime contenant un de ces
motifs (texte affiché…) est refusé par prudence.
Homoglyphes/`%XX` non couverts : libmpv ne les décode
pas en noms de filtres ni en protocoles. (3) Fichier
temporaire de sauvegarde unique : pid + compteur
atomique + nanosecondes système (avant : pid seul, deux
instances pouvaient se marcher dessus). (4) Relecture
plus jamais silencieuse : lignes rejetées comptées
(corrompues, doublons, plafond, dangereuses), en-tête
inconnu, fichier trop gros ou illisible remontent en
notice affichée une fois au lancement (accueil ou OSD,
complétant une éventuelle notice libmpv sans l'écraser)
en plus du journal ; fichier absent/vide = aucune
notice, démarrage jamais bloqué, filtres valides gardés.
324 tests verts (310 bibliothèque + 14 binaire ;
2 nouveaux : notice de relecture, nom temporaire
unique ; cas ajoutés aux tests existants : retour
refusé, cible vide, `lavfi`, protocoles, rejets comptés),
0 warning, `cargo check --target
x86_64-pc-windows-gnu --all-targets` OK. Aucune note
revendiquée pour ces corrections. Limites restantes :
liste de refus, pas un bac à sable ; `lavfi` innocent
perdu ; notice de lancement effacée après ~3 s comme
les autres (journal en trace durable) ; toujours non
prouvé sur le PC de Redouane.

Audit conseil morceau filtres enregistrés (18 déc. 2026) :
tours sous le seuil corrigés réellement (retour arrière
strict, lavfi/protocoles refusés, temporaire unique,
relecture signalée), re-notation sur code complet
Gemini 9 · OpenRouter 9 · Groq aspects 8–10, aucun
bloquant (Cohere 404, rôles transférés).
Note du morceau : 9,0/10. Ressemblance globale ≈ 69 %.
Aucun push, à prouver chez Redouane.

## Morceau sidebar playlist gérable (18 déc. 2026, local)

La sidebar Playlist façon IINA n'est plus une liste
cliquable seulement : survol d'une ligne = monter,
descendre, retirer de la liste (le fichier reste sur le
disque, ce n'est pas la corbeille) ; pied de panneau =
Mélanger / Ordre d'origine et Vider sauf en cours ;
ligne en cours teintée bleu Pandia. Bornes grisées
(premier/dernier, mélange sous 3 éléments, vider sans
en cours ou déjà seul), clic de lecture inchangé.

Synchronisation modèle/libmpv vérifiée, logique pure
`src/playlist_ops.rs` : plan de réordonnancement en
`playlist-move` ne produisant que des déplacements
`from > to` (sémantique libmpv piégeuse : `from < to`
finit à `to - 1`, adjacent sans effet, vérifié doc et
code mpv), doublons de chemin appariés par occurrence,
garde runtime. Le modèle est modifié sur copie, le
miroir libmpv est relu avant mutation (divergence
préexistante = refus sans toucher), commandes
exécutées, ordre réel relu via `playlist/N/filename`,
copie validée seulement si conforme ; sinon restauration
vérifiée de l'ordre d'origine ou resynchronisation du
modèle sur l'ordre réel avec notice. Retrait de
l'élément en cours : suivant lancé pause respectée,
dernier = reconstruction jouant le précédent, seul
élément = arrêt et retour accueil. Mélange : élément en
cours épinglé à sa place, restauration exacte de
l'ordre d'origine, vidage sauf en cours filtrant aussi
l'ordre mémorisé.

332 tests verts (318 bibliothèque + 14 binaire ;
8 nouveaux : sémantique playlist-move, plan cible,
ensembles refusés, doublons par occurrence, comparaison
Windows, parse actions, vider sauf en cours), 0 warning,
`cargo check --target x86_64-pc-windows-gnu
--all-targets` OK. Non prouvé sur le PC de Redouane :
survol réel des actions, enchaînement après mélange,
retrait de l'élément en cours. Limites honnêtes : pas de
glisser-déposer de lignes (monter/descendre pas à pas),
pas de sélection multiple, playlist libmpv de plus de
10 000 éléments refusée par prudence anti-gel. Aucun
push, ancien Pandia intact.
Depuis : sidebar playlist prouvée chez Redouane
(survol monter/descendre/retirer, pied Mélanger/Vider),
donc comptée à pleine valeur dans la grille.

## Morceau historique gérable (18 déc. 2026, local)

Le panneau Historique (Maj+Ctrl+H) n'est plus une liste
cliquable seulement, même motif que la sidebar playlist
prouvée : chaque ligne affiche « Titre · 42 % ·
aujourd'hui / hier / il y a N jours / JJ/MM/AAAA », le
survol fait apparaître un ✕ qui retire l'entrée
(doublons de casse/séparateurs Windows compris, jamais le
fichier sur le disque, lecture en cours inchangée), et le
pied de panneau « Tout effacer » demande confirmation en
deux temps (premier clic arme « Confirmer
l'effacement ? », second efface ; désarmé à la fermeture
ou au changement de panneau, après 5 s, au retrait d'une
entrée ou à l'ouverture d'une ligne ; grisé si
l'historique est vide). L'effacement ne touche ni les
fichiers, ni la playlist en cours, ni les choix de pistes
(le « Vider la liste » du menu Fichier, lui, garde son
comportement existant). Clic de ligne = ouverture,
inchangé. Persistance atomique immédiate pour le retrait
et l'effacement ; sauvegarde en échec = historique
d'avant restauré et notice claire, jamais d'écran qui
ment sur le disque.

Date de lecture : champ `played_at` (secondes Unix) posé
à chaque ouverture, schéma d'historique passé en 2, le
schéma 1 reste lu sans perte (date inconnue = aucun
segment date affiché, pas de fausse date) et réécrit en
schéma 2 à la sauvegarde suivante. Valeurs aberrantes
assainies sans panic : négatif/texte = inconnue, jour
futur = rien affiché. Jours calculés en UTC, approximation
assumée et documentée dans `src/history.rs` (près de
minuit, « aujourd'hui »/« hier » peuvent différer d'un
jour de l'heure locale ; aucune dépendance ajoutée).

338 tests verts (324 bibliothèque + 14 binaire ;
6 nouveaux : migration schéma 1 → 2, aller-retour date et
valeurs aberrantes, libellés relatifs aux bornes
aujourd'hui/hier/2 j/29 j/30 j/futur/0, retrait d'entrée
avec doublons de casse Windows, effacement total et
confirmation deux temps, garde source UI `history-mode`
gaté panel 3 sans overlay invisible), 0 warning,
`cargo check --target x86_64-pc-windows-gnu
--all-targets` OK. Non prouvé sur le PC de Redouane :
survol du ✕, libellés de date réels, confirmation
d'effacement. Audit conseil 18 déc. : **9,0/10**, aucun
défaut bloquant (Cohere 9, Manus Lite 10 plafonné à 9
après preuves sur les points soulevés — minuterie de
désarmement, échappement tab, rename Windows —,
OpenRouter 8 sur l'interprétation des doublons de
chemin, Groq/Gemini/Z.AI quota, Kilo vide, rôles
transférés). Aucun push, ancien Pandia
intact, bleu `#3b9bff` et panda détouré inchangés.
Ressemblance globale ≈ 71 % (calcul dans
`RESSEMBLANCE_IINA.md` : playlist prouvée comptée pleine,
historique non prouvé compté à moitié).

## Morceau instance unique Windows (18 déc. 2026, local)

Façon IINA : si Pandia tourne déjà, une seconde invocation
(double-clic, « Ouvrir avec », raccourci, ligne de
commande) lui transmet ses fichiers/adresses puis quitte
sans fenêtre et sans toucher réglages/historique ; sans
fichier, elle demande seulement le retour au premier plan.
L'instance ouverte revient devant si Windows l'autorise
(`AllowSetForegroundWindow` cédé par la seconde
invocation avant l'envoi, focus winit côté principale
pendant la prise en charge ; au pire l'icône clignote, règle
anti-vol-de-focus), ouvre le premier élément et met le
reste en file par les mêmes mécanismes que le lancement.
Branchement de la logique pure existante `src/install.rs`
(mutex `Local\PandiaNeuf.SingleInstance`, canal
`\\.\pipe\PandiaNeuf.Open`, protocole
`encode/decode_open_request` inchangé) dans le nouveau
`src/single_instance.rs`, FFI Windows chargé
dynamiquement (`kernel32`/`advapi32`/`user32` via
`libloading`, patron `trash.rs`), aucune dépendance
ajoutée, compilation et tests Linux gardés (hors Windows,
chaque invocation reste indépendante).

Sécurité/bornes : mutex de session locale jamais global ;
canal rejetant les clients distants, première instance
seulement (anti-squat), descripteur de sécurité construit
depuis le SID réel du seul utilisateur courant (ni
SYSTEM ni administrateurs, jamais tout le monde ;
sans lui, pas de canal) ; identité
du processus vérifiée des deux côtés (même exécutable)
avant tout envoi de chemin ; message borné (1 Mio, 500
éléments, 32 768 caractères par élément), délais partout,
aucune commande arbitraire exécutable par le canal, seuls
des chemins/adresses validés comme au lancement normal —
et revalidés à la réception — sont ouverts. Chemins
relatifs rendus absolus avant transmission (le dossier
courant de l'instance ouverte peut différer) ; au passage,
le lancement direct stocke aussi des chemins absolus.

Accusé après prise en charge par l'interface (minuterie
150 ms, différée pendant une modale rognage/delogo/
suppression/texte/adresse) : interface pas prête dans les
6 s = demande retirée de la file avant réponse
« réessaie », seconde invocation réessayant jusqu'à 14 s (marge
écriture 2,5 s, aucune tentative tardive qui
laisserait une demande en file pendant le repli),
puis repli sans perte — fenêtre séparée avec notice si des
fichiers attendaient, sortie silencieuse si c'était un
simple focus (pas de fenêtre d'accueil en double). Mutex
abandonné ou libéré entre-temps : reprise propre de la
place d'instance principale, re-sondée après l'échéance
avant tout repli. Accusé perdu après acceptation :
déduplication PID client + empreinte du message, la
retransmission est ré-accusée sans rouvrir. Cas étroit
assumé : accusé perdu ET principale muette jusqu'à
l'échéance, le repli ouvre sa fenêtre et la principale
réveillée ensuite peut ouvrir le même fichier — ne rien
perdre prime sur ce doublon rare, la notice le dit.

Nouvelle fenêtre explicite préservée : les menus fichier/
adresse relancent le processus avec l'argument interne
exact `--pandia-neuf-fenetre-supplementaire` en première
position ; jamais écrit dans les associations (commande
enregistrée toujours `"exe" "%1"`, garde source), donc un
double-clic ne peut pas le produire. La fenêtre
supplémentaire ne prend ni mutex ni canal.

Limites honnêtes : copie de l'exécutable à un autre
chemin refusée par l'identité (fenêtre séparée + notice) ;
principale lancée en administrateur et seconde invocation
normale : l'isolation d'intégrité Windows peut refuser le
canal, même repli — ne pas lancer Pandia en
administrateur ; premier plan sans garantie Windows ; sélection
multiple dans l'Explorateur = un processus par fichier
(commande `"exe" "%1"`), chacun transmis à tour de
rôle : tous rejoignent la playlist, le dernier joue
(l'ouverture multiple en une demande reste celle des
menus/glisser-déposer).
349 tests verts (335 bibliothèque + 14 binaire ; 10
nouveaux, garde écriture tardive incluse : argument nouvelle fenêtre première position,
validation/absolutisation, message borné jamais tronqué,
accusé aller-retour/rejets, même exécutable, repli,
file/accusé/déduplication, retrait avant repli et borne,
empreinte, garde source branchement/sécurité/
associations), 0 warning, `cargo check --target
x86_64-pc-windows-gnu --all-targets` OK. Non prouvé sur
le PC de Redouane : transmission réelle double-clic,
retour premier plan, nouvelle fenêtre des menus, repli
instance muette. Historique gérable toujours non prouvé
chez lui (pull fait, test Maj+Ctrl+H non confirmé ;
correctif CRLF `2c33709` poussé, pull/test SSH attendus) :
compté à moitié, pas à pleine valeur. Aucun push, ancien
Pandia intact, bleu `#3b9bff` et panda détouré inchangés.
Audit conseil 18 déc. après correctifs réels (écriture
tardive bloquée marge 2,5 s, SD mutex/canal obligatoire,
fermeture sans accusé, dédup à l'accusé seul, interface
disparue = réessaie jamais accepté) : **9,0/10** arbitré
(Manus Lite 9,2 plafonné 9, Gemini 9, Cohere 8 sans
bloquant, défauts Groq vérifiés faux), aucun bloquant.
Ressemblance globale ≈ 72 % (calcul dans
`RESSEMBLANCE_IINA.md` : instance unique locale comptée à
moitié, historique toujours à moitié).

## Morceau OSC dockée bas/haut (18 déc. 2026, local)

Façon IINA 1.5.2 (cahier `fenetres-ecrans.md` §2) :
« Position des contrôles » devient Flottante / Dockée en
bas / Dockée en haut (valeurs 0/1/2 inchangées,
préférences existantes compatibles). Flottante inchangée :
460 × k centrée, rayon 12 × k, bas 10 %, auto-masquée.
Dockée bas : pleine largeur de la zone vidéo, collée au
bord bas, hauteur 67 × k, rayon 0, fond plus opaque
(`#10141cf2` contre `#10141cc7`), toujours visible dès
qu'un média est là, zones tactiles actives en permanence.
Dockée haut : même barre collée sous le titre fin
(40 × k) et la barre de menus Pandia (28 × k) qui le suit
— à 40 × k les menus recouvraient la rangée transport —
titre et menus alors permanents, sinon trou de 68 × k
au-dessus de la barre quand ils s'auto-masquent. En
flottante et dockée bas, titre et menus restent
auto-masqués comme avant ; en dockée, l'auto-masquage ne
pilote plus que le curseur (et le titre/menus hors dockée
haute), la barre demeure (`osc-shown` côté UI, même
définition dockée côté Rust `matches!(position, 1 | 2)`,
valeur hors 0..2 = repli flottant cohérent).

Sidebar ouverte : la dockée se resserre à la zone vidéo
restante (largeur moins sidebar, cahier §5 : les sidebars
ne recouvrent pas les OSC haut/bas), resserrement
instantané pendant le glissement de la sidebar (pas
d'animation de largeur, pour ne pas retarder le
redimensionnement de fenêtre). Bulle d'aperçu seek
recalculée dans les deux axes : y sous la dockée haute,
au-dessus de la dockée bas ; x centrée sur la piste
pleine largeur (ou resserrée sidebar ouverte, fonction
pure `osc_area_width` testée), plus sur l'ancienne piste
flottante de 460 × k. Overlay « OSC masquée » (clic =
pause) réservé à la flottante : en docké les vraies zones
répondent, aucune zone invisible active (leçon overlay).

Limites honnêtes : deux rangées conservées en docké,
IINA docké n'en a qu'une (transport/temps/timeline/
volume/icônes alignés) ; pas de glisser-déposer de la
barre ni d'aimantation (flottante IINA) dans ce morceau.
352 tests verts (338 bibliothèque + 14 binaire ;
3 nouveaux : garde source OSC dockée motifs normalisés
CRLF — géométrie, 10 zones `osc-shown`, overlay flottante
seulement, titre/menus permanents en dockée haute —,
bulle dockée pleine largeur, zone resserrée sidebar),
0 warning, `cargo check --target x86_64-pc-windows-gnu
--all-targets` OK. Non prouvé sur le PC de Redouane :
dockée bas/haut à l'écran, changement de position à
chaud, sidebar ouverte en dockée, bulle seek en dockée.
Aucun push (groupé avec l'instance unique par le parent),
ancien Pandia intact, bleu `#3b9bff` et panda détouré
inchangés. Audit conseil 18 déc. après correctifs réels
(sidebar ne recouvrant plus la dockée + bulle sur zone
resserrée, titre/menus permanents en dockée haute sans
trou de 68 × k, OSD sous la barre dockée haute) :
**9,0/10** arbitré (Cohere 10 logique d'état, OpenRouter
8 mineurs seuls sur le tour 1, Groq 6 → 8 après
correctifs avec restes vérifiés faux — overlay flottante
seulement, largeur dockée jamais négative —, Gemini 7
sur le trou dockée haute corrigé puis 503 au tour 2,
rôle transféré, Z.AI/NVIDIA timeouts, Cohere tour 2 7
sur un OSD « clics traversants » qui est le comportement
voulu et gardé par test), aucun bloquant.

## Morceau OSC dockée rangée unique (18 déc. 2026, local)

L'écart assumé du morceau docké précédent est fermé :
dockée bas/haut = une seule rangée façon IINA (cahier
§2), hauteur 44 × k au lieu de 67 × k, ordre transport
120 / temps 46 / timeline / durée 46 / volume 108 /
outils 96, marges 12, écarts 8. Mêmes contrôles dans les
deux modes, géométrie conditionnelle absolue, aucun
doublon : la flottante garde ses deux rangées et ses
positions historiques au pixel près (transport centré
sur 108, pas 120, comme les respirations flexibles
d'origine). Largeur de barre en propriété unique
`osc-w` (dockée resserrée sidebar ouverte inchangée).
Bulle seek et OSD recalés sur 44 × k (dockée haute :
bulle sous 68 + 44, OSD à 122 × k).

Dockée très étroite (mini 300, petite fenêtre + sidebar) :
dégradation par seuils, mêmes constantes UI et Rust
gardées par test — volume retiré sous 700 × k, outils
sous 560 × k (opacité 0 et zones coupées, jamais
invisibles actifs ; menus et clavier gardent l'accès),
étiquettes temps/durée sous 360 × k (sinon la durée
recouvre le temps sous 244 × k, défaut relevé par Manus
à l'audit ; piste alors de 140 × k au bord moins la
marge, retrait 152). Piste dockée : x 194 × k, retraits
480/364/260/152 selon les groupes présents, bulle seek
sur la piste réellement dessinée à chaque largeur.

353 tests verts (339 bibliothèque + 14 binaire ;
1 nouveau : bulle dockée étroite aux seuils 700/560/360
bornes incluses et cohérence des constantes ; garde
source OSC dockée étendue motifs/comptages zones 5+1+4),
0 warning, `cargo check --target
x86_64-pc-windows-gnu --all-targets` OK. Non prouvé sur
le PC de Redouane : rangée unique bas/haut à l'écran,
bascule flottante/dockée à chaud, sidebar ouverte en
dockée, bulle seek en dockée, fenêtre étroite. Aucun
push, ancien Pandia intact, bleu `#3b9bff` et panda
détouré inchangés. Audit conseil 18 déc. : tour 1
défauts inventés écartés après envoi des extraits réels
(Groq/Cohere), Cohere 10 plafonné à 9 après levée d'un
faux désaccord d'origine barre/fenêtre, Manus Lite 8,5
avec défaut réel étroit corrigé ci-dessus, re-notation
Groq 9 · Cohere aucun défaut restant (Gemini timeout,
rôles transférés). Note du morceau : **9,0/10** arbitrée,
aucun bloquant. Ressemblance globale ≈ 72 % inchangée à
l'arrondi (calcul dans `RESSEMBLANCE_IINA.md`).

## Morceau Inspecteur fichier (18 déc. 2026, local)

Fenêtre > Inspecteur / Ctrl+I façon IINA : fini la simple
notice de mesures, vraie carte modale centrée défilante
(580 × k max, panda détouré et bleu `#3b9bff` en en-tête,
fondu 200 ms coupé par le réglage Animations). Sections
Fichier (nom, chemin, format conteneur — liste lavf
« mov,mp4,… » réduite au nom de l'extension —, taille,
durée, position + %, état, vitesse si ≠ 1), Vidéo (codec,
résolution source et affichée si différentes, cadence —
« estimée » dite quand elle vient de `estimated-vf-fps` —,
débit, format de pixel, décodage matériel/logiciel),
Audio (codec, canaux + disposition, échantillonnage,
débit, format), Sous-titres et Chapitres (temps + titre,
courant coché même au-delà du plafond d'affichage).
Pistes numérotées par famille comme les menus, sélectionnée
cochée, langue en français, codec et détail `demux-*`
réels, externe/forcée/par défaut dits. Module pur
`inspector.rs` : valeurs absentes ou aberrantes = « — » ou
ligne omise, jamais un chiffre inventé ; textes du fichier
nettoyés (contrôles/bidi, 80 caractères avec ellipse) ;
plafonds 64 pistes/famille et 200 chapitres avec résumé
« et N autres » ; formats français (8,59 Go, 23,976 im/s,
640 kb/s, 44,1 kHz).

Collecte libmpv ponctuelle à l'ouverture, rafraîchissement
léger 1×/s panneau ouvert (position/état/vitesse/chapitre
courant), collecte complète toutes les 5 s et au changement
de fichier (pistes tardives et coches jamais périmées),
aucun polling panneau fermé ; publication des lignes
seulement si changées, défilement préservé. Fermeture :
Échap, Ctrl+I (bascule), clic hors carte sans pause, bouton
Fermer ; flèches/PageUp/PageDown/Début/Fin et molette
défilent, aucun raccourci lecteur ne traverse. Même garde
modale que rognage/delogo : FocusScope ancêtre capturant,
visible retardé après fondu, `enabled` gaté partout, jamais
opacity 0 seule ; exclusion mutuelle avec les autres
modales, fermeture si le média disparaît (grâce 500 ms) et
sur Fermer/Arrêter, auto-masquage OSC suspendu panneau
ouvert. Sans média : entrée grisée au menu, Ctrl+I dit
pourquoi.

363 tests verts (348 bibliothèque + 15 binaire ; 10 nouveaux
dont 9 module pur inspecteur : film complet, MP3 sans vidéo, instantané vide,
valeurs aberrantes, formats français dont zéro significatif,
textes hostiles et plafonds, anamorphique, format lavf,
cadence estimée et chapitre courant hors plafond ; 1 garde
source modale inerte/dispatch/collecte), 0 warning,
`cargo check --target x86_64-pc-windows-gnu --all-targets`
OK. Non prouvé sur le PC de Redouane : carte à l'écran,
Échap/Ctrl+I réels, clic hors carte, défilement, valeurs
libmpv d'un vrai MKV (codec, débit, canaux, chapitres).
Aucun push, ancien Pandia intact, bleu `#3b9bff` et panda
détouré inchangés. Audit conseil 18 déc. : tour 1 défauts
inventés écartés après envoi des extraits réels
(Groq/Cohere/Manus, propriétés libmpv et garde modale
vérifiées dans le code), défaut réel commun corrigé —
instantané périmé si pistes/métadonnées arrivent après
l'ouverture (collecte complète 5 s), durée inconnue
redevenue « — », cadence estimée dite, chapitre courant
hors plafond coché —, re-notation Groq 7 sur des limites
assumées seules (plafonds résumés, animations coupées =
réglage respecté), Cohere 10 et Manus Lite 9,5 plafonnés
à 9. Note du morceau :
**9,0/10** arbitrée, aucun bloquant. Ressemblance globale
≈ 72 % inchangée à l'arrondi prudent (calcul dans
`RESSEMBLANCE_IINA.md`).

## Mode musique façon IINA (18 déc. 2026, local)

Vidéo > Mode musique et ouverture d'un fichier audio
(MP3, FLAC, OGG, M4A, WAV, Opus, AAC, adresse `.mp3…`
comprise) : fenêtre carrée 300×300 ancrée bas-droite de
la zone de travail du moniteur de la fenêtre
(`MonitorFromPoint` + `GetMonitorInfoW` sous Windows,
barre des tâches évitée), premier plan permanent, non
redimensionnable (spécification `install.rs`
`music_geometry`/`mode_spec`). Pochette intégrée rendue
par libmpv (piste `albumart` sélectionnée) sous
l'interface, sinon panda détouré au centre ; titre et
artiste — album depuis les métadonnées libmpv
(`metadata/by-key/…`, nettoyés, repli nom de fichier
propre, collecte au changement de fichier puis toutes
les 5 s en présentation audio) au-dessus d'une barre
compacte (transport centré, timeline et temps gardés,
volume/outils retirés, menus et clavier en accès,
familles de menus en libellés courts dans le carré).

Retour exact taille et position à la sortie manuelle
(maximisé retrouvé, recadrage seulement si la fenêtre
serait introuvable). MP3 automatique depuis l'accueil
puis film : fenêtre film 1280×720, pas le format
d'accueil ; depuis un film puis film : retour exact.
Musique manuelle conservée d'un fichier à l'autre ;
sortie manuelle pendant un MP3 : pochette en grande
fenêtre et refus de la réentrée automatique jusqu'au
prochain film. Mini/PiP pendant la musique : suspension
300×200 au même endroit, retour au carré exact (déplacé
compris) ; film suivant en mini suspendu : mini conservé.
Plein écran refusé depuis le carré (menu grisé, notice),
entrée depuis plein écran/maximisé différée avec capture
de la géométrie restaurée stable sur deux observations,
abandon borné 5 s dit. Fermeture/arrêt/erreur : accueil
recadré, premier plan rendu au réglage utilisateur.
Tailles/zoom/flotter grisés en musique/mini, dispatch
revérifié. Module pur `music_mode.rs`, état
`audio_only` séparé de la présentation dans `state.rs`.

385 tests verts (369 bibliothèque + 16 binaire ; 22
nouveaux dont 20 module pur musique : manuel/auto,
retours exacts, opt-out, mini suspendu et juste déplacé,
plein écran/maximisé différés et géométrie intermédiaire
ignorée, abandon borné, fermeture, géométries aberrantes,
métadonnées et tags hostiles ; 1 menus grisés/coches ;
1 garde source câblage), 0 warning,
`cargo check --target x86_64-pc-windows-gnu --all-targets`
OK. Non prouvé sur le PC de Redouane : carré à l'écran,
pochette d'un vrai MP3, titre/artiste réels, retour exact
position, mini suspendu, MP3 puis film en playlist.
Aucun push, ancien Pandia intact, bleu `#3b9bff` et panda
détouré inchangés. Audit conseil 18 déc. : défauts réels
corrigés — zone de travail du moniteur principal seul
(`SPI_GETWORKAREA`) remplacée par le moniteur réel de la
fenêtre, capture d'une géométrie intermédiaire pendant
l'animation Windows (stabilité 2 observations), mini
depuis un carré juste déplacé —, défauts inventés
écartés après vérification du code (DPI logique, opt-out
reset à la fermeture, APIC = piste albumart, volume
molette/clavier/menu, panneau menu non tronqué) ;
Gemini 429 rôle transféré. Re-notation Cohere 9, Manus
Lite 8,5 et Groq 8 sur des limites assumées seules
(polling 100 ms de la minuterie existante, moniteur du
centre si fenêtre à cheval, repli sans zone de travail).
Note du morceau : **9,0/10** arbitrée, aucun bloquant.
Ressemblance globale ≈ 73 % (calcul dans
`RESSEMBLANCE_IINA.md`).

## Sidebar redimensionnable au glisser (18 déc. 2026 soir, local)

Bord gauche de la sidebar ouverte (playlist/chapitres,
réglages rapides, historique, Réglages) : bande de prise
12 px à l'intérieur du panneau (contenu à 16 px, aucun
clic de ligne volé), curseur `ew-resize`, filet bleu
Pandia `#3b9bff` au survol et pendant le glisser. La
largeur suit le pointeur en direct, bornée 300–500 en
unités du réglage existant `interface.sidebar_width`
(affichage = réglage × k, plafond 90 % de la fenêtre
inchangé). Logique pure `layout::sidebar_drag_width` :
conversion delta/k, élargissement plafonné à ce que la
fenêtre affiche (aucune valeur invisible persistée),
réglage de départ jamais écrasé au plafond d'une petite
fenêtre, glisser inerte quand même le minimum 300 est
plafonné à l'écran (carré musique 300 : le réglage
survit intact, comportement musique non aggravé).
Persistance une seule fois à la fin du geste (jamais par
pixel), relue au lancement comme avant, Réglages et
réglages rapides (« Sidebar : droite N ») reflètent la
valeur après le geste. Double-clic sur le bord = retour
à 360. Annulation système ou panneau fermé en plein
glisser (Échap) : largeur de départ restaurée, rien
persisté. Pendant le glisser, le glissement
d'ouverture 240 ms tombe à 0 (x suit le pointeur sans
retard) puis revient ; sidebar fermée, zone gatée
`panel != 0` et hors écran, totalement inerte. OSC
dockée resserrée et bulle seek lisent `sidebar-w` en
direct, formules inchangées.

390 tests verts (374 bibliothèque + 16 binaire ; 4
nouveaux : conversion k/bornes, plafond fenêtre sans
écrasement + musique inerte, double-clic 360, garde UI
prise inerte/câblage/sans écriture par pixel), 0
warning, `cargo check --target x86_64-pc-windows-gnu
--all-targets` OK. Non prouvé sur le PC de Redouane :
prise au bord, curseur, suivi en direct, double-clic,
persistance après relance. Audit conseil 18 déc. soir :
Groq 9 (logique pure), Cohere 9 (UI Slint), Manus Lite
9 (revue adversariale), aucun défaut bloquant ; défaut
réel corrigé en auto-revue — relâchement bouton droit
pendant un glisser gauche ne termine plus le geste ;
Gemini 503, Z.AI 429 et NVIDIA timeout sans réponse, rôles transférés ; OpenRouter a
signalé des défauts inventés (double-clic « manquant »
alors que le gestionnaire était dans l'extrait, plafond
« absent » alors qu'il est dans la fonction pure
testée), écartés après vérification du code. Note du
morceau : **9,0/10**, aucun bloquant. Ressemblance
globale ≈ 73 % inchangée à l'arrondi (calcul dans
`RESSEMBLANCE_IINA.md`). Aucun push par ce morceau,
ancien Pandia intact, bleu et panda détouré inchangés.

## Carte À propos façon IINA (18 déc. 2026 soir)

Pandia > À propos de Pandia : fini la simple notice, vraie
carte modale centrée (400 × k max, fond translucide, panda
détouré 84 px, nom Pandia, version en bleu `#3b9bff`,
accroche, séparateur, crédits, note d'honnêteté, bouton
Fermer bleu). La version est la vraie version du
`Cargo.toml`, lue par `env!("CARGO_PKG_VERSION")` dans le
module pur `about.rs` et publiée à l'interface : plus aucun
numéro recopié en dur, ni dans la carte, ni dans la ligne
d'accueil « Neuf … — façon IINA 1.5.2 » (composée par le
même module, dans la langue courante), ni dans le
diagnostic copié. Crédits honnêtes dans les deux langues :
moteur libmpv (mpv), interface Slint, langage Rust,
référence de design IINA 1.5.2 ; la note dit la
réimplémentation indépendante, aucun code ni asset
Apple/IINA repris, glyphes redessinés, seuls le bleu Pandia
et le panda détouré gardés.

Fermeture : Échap, Entrée, clic hors carte (sans pause) ou
bouton Fermer ; clic dans la carte bloqué. Contenu défilant
(molette, flèches) si la fenêtre est petite — carré musique
300 compris — bouton Fermer toujours visible ; fondu
200 ms coupé par le réglage Animations (instantané). Même
garde modale que l'inspecteur (leçon clics du 18 déc.) :
FocusScope ancêtre capturant le clavier, `visible` retardé
après le fondu, `enabled` gaté partout, jamais opacity 0
seule, fermée totalement inerte ; aucun raccourci lecteur
ne traverse. Exclusion mutuelle dans les deux sens : la
carte ne s'ouvre pas par-dessus rognage/delogo/inspecteur/
corbeille/édition/adresse (logique pure
`about::OtherModals`), et inspecteur/rognage/delogo ne
s'ouvrent pas sous elle ; auto-masquage OSC suspendu carte
ouverte. Limites honnêtes : carte modale dans la fenêtre,
pas une fenêtre système séparée comme IINA ; pas de notes
de version ni de liens licences ; carte sombre comme
l'inspecteur, thème clair non décliné.

395 tests verts (378 bibliothèque + 17 binaire ; 5
nouveaux : 4 module pur à propos — version relue dans
`Cargo.toml`, ligne d'accueil composée, crédits honnêtes
FR/EN, exclusion de chaque autre modale — et 1 garde
source modale inerte/dispatch/aucune version recopiée ;
garde panda passée de 3 à 4 usages, même image détourée),
0 warning, `cargo check --target x86_64-pc-windows-gnu
--all-targets` OK. Non prouvé sur le PC de Redouane :
carte à l'écran depuis l'accueil et en lecture, Échap,
clic hors carte, défilement en petite fenêtre, clics
vivants après fermeture. Audit conseil : Manus Lite 10 plafonné à 9, OpenRouter 9,
défauts Groq/Cohere vérifiés faux dans le code, Gemini
429 rôle transféré. Note du morceau : **9,0/10**,
aucun bloquant. Ressemblance globale
≈ 73 % inchangée à l'arrondi prudent (calcul dans
`RESSEMBLANCE_IINA.md`). Push groupé automatisé autorisé si note au moins 9/10, ancien
Pandia intact, bleu et panda détouré inchangés.

## Menu contextuel clic droit sur la vidéo (18 déc. 2026 soir, local)

Clic droit sur la vidéo (zone vidéo, titre fin, emplacement
de l'OSC masquée) : menu contextuel façon IINA ancré au
point du clic, borné dans la fenêtre (décalé vers
l'intérieur près des bords, jamais coupé ni hors écran,
cascade retournée à gauche si besoin). Titre « Pandia » en
bleu `#3b9bff` avec le petit panda détouré, sélection bleu
Pandia, fondu 200 ms coupé par le réglage Animations,
position sans glissement depuis l'ancien panneau. Le menu
ne fait surgir ni la barre de menus ni l'OSC masqués.

Aucune action nouvelle : le module pur `context_menu.rs`
reprend par `id` des éléments déjà construits par
`menus::build_menus` dans le même instantané libmpv que la
barre (coches, grisés, libellés de pistes réels), donc déjà
classés au registre `actions.rs` et déjà dispatchés par
`main.rs` — zéro action morte, prouvé par test dans cinq
contextes. Contenu : Lire/Mettre en pause, Fichier
suivant/précédent ; Plein écran, PiP, Mode musique ; Piste
audio (cascade), Couper le son, Sous-titres (cascade) ;
Format d'image et Rognage (cascades) ; Capture d'écran,
Inspecteur, Préférences. Un id absent de l'instantané est
omis plutôt qu'affiché mort.

Navigation partagée avec les menus de famille
(`menu_nav.rs`, menu autonome) : survol et clic, flèches
sautant grisés et séparateurs, cascade au survol et à
droite, première lettre, Échap referme d'abord la cascade
puis le menu, sans jamais mettre en pause. Gauche/droite
sur une feuille ne changent pas de famille ; survoler la
barre de menus visible bascule sur la famille visée.
Clic gauche extérieur : ferme sans pause. Clic droit
extérieur : le menu se rouvre au nouveau point, sans
pause. Clic droit dans le panneau ou sur la barre :
bloqué, rien ne se rouvre sous le curseur. Garde
d'ouverture pure : média en cours et aucune modale ouverte
(rognage, delogo, corbeille, édition, adresse, inspecteur,
à propos), sinon rien ne se passe ; à l'accueil, pas de
menu contextuel. Panneaux fermés totalement inertes :
`enabled` gaté dès la fermeture et `visible` retardé après
le fondu de sortie, jamais opacity 0 seule (leçon clics du
18 déc.) ; l'overlay de fermeture n'existe que menu
ouvert. Rafraîchissement périphériques audio menu ouvert :
le contextuel suit comme une famille, ancre et sélection
préservées. Au passage, la largeur de panneau utilisée
pour borner la cascade est alignée sur celle de
l'interface en fenêtre étroite (avant, la cascade du carré
musique pouvait dépasser le bord droit).

Limites honnêtes : clic droit sur l'OSC visible, la
sidebar ou l'accueil = pas de menu contextuel (vidéo
seulement) ; pas de menu contextuel playlist/historique
façon IINA, ce morceau-ci est celui de la vidéo ; contenu
composé depuis les actions Pandia existantes, le cahier
design ne documente pas de menu vidéo IINA à recopier.

403 tests verts (386 bibliothèque + 17 binaire ; 8
nouveaux : 6 module contextuel — composition par ids,
zéro action morte en cinq contextes, id absent omis,
garde d'ouverture, position bornée aux extrêmes, garde UI
clic droit/overlay inerte/panda/bleu — et 2 navigation
contextuelle autonome/Échap/cascade/refresh/bascule
famille ; garde panda passée de 4 à 5 usages, même image
détourée), 0 warning, `cargo check --target
x86_64-pc-windows-gnu --all-targets` OK. Non prouvé sur le
PC de Redouane : clic droit en lecture et en plein écran,
ancrage près des bords, cascades pistes/format, Échap et
clics extérieurs sans pause, clics vivants après
fermeture. Ressemblance globale ≈ 74 % (calcul dans
`RESSEMBLANCE_IINA.md`, non prouvé PC compté à moitié).
Non poussé par ce morceau ; ancien Pandia intact, bleu et
panda détouré inchangés, aucun asset Apple/IINA.

## Menu contextuel playlist et historique (18 déc. 2026 soir)

Clic droit sur une ligne de la sidebar playlist ou
historique : menu contextuel façon IINA ancré au point du
clic et borné dans la fenêtre, titre Playlist/Historique
bleu Pandia `#3b9bff` avec le panda détouré, même panneau
et même navigation que les menus (flèches sautant
séparateurs et grisés, Entrée, Échap, début/fin,
tabulation, première lettre, survol souris partagé).
Playlist : Lire (coché si c'est l'élément en cours),
Monter/Descendre grisés aux bornes avec raison affichée
au clic, Retirer de la liste. Historique : Ouvrir,
Retirer de l'historique. Aucune action nouvelle : chaque
entrée repart vers le callback sidebar déjà existant
(`panel-item`, `playlist-action` up/down/remove,
`history-remove`), qui revalide panneau et bornes ; le
fichier reste toujours sur le disque. La ligne visée est
capturée avec l'empreinte complète de la liste (chemins
dans l'ordre) à l'ouverture et revérifiée à l'action :
liste bougée menu ouvert (fin de fichier, historique
réordonné, doublons du même chemin compris) ou panneau
changé = refus dit, jamais une action sur la mauvaise
occurrence. Garde
d'ouverture pure : playlist (panneau 1 onglet 0) ou
historique (panneau 3) seulement — chapitres, réglages
rapides et Réglages n'ont pas de menu de ligne — aucune
modale ouverte, aucun média exigé (historique depuis
l'accueil), jamais une pause ni la lecture immédiate au
clic droit. Clic droit sur les boutons au survol de la
ligne (↑/↓/✕) : même menu. Menu de ligne ouvert, clic
droit dans la sidebar = fermer (le suivant ouvre l'autre
ligne), sur la vidéo avec un média = menu vidéo, sans
média = fermer ; survoler une famille de la barre bascule
dessus comme depuis le menu vidéo. Rafraîchissement
périphériques audio menu ouvert : le menu de ligne est
reconstruit depuis la cible revérifiée, jamais remplacé
par le menu vidéo ; cible périmée = fermeture propre.
Panneaux fermés totalement inertes (visible retardé +
enabled gaté, overlay seulement menu ouvert, leçon clics
du 18 déc.).

Limites honnêtes : pas de sélection multiple ni de
glisser-déposer de réordonnancement (IINA les a) ; pas
d'entrées Mélanger/Vider/Tout effacer dans le menu de
ligne, elles restent au pied de sidebar en un clic ;
contenu composé depuis les actions Pandia existantes, le
cahier design ne documente pas les menus de ligne IINA à
recopier.

408 tests verts (391 bibliothèque + 17 binaire ; 5
nouveaux : menu playlist bornes/coche/unique/inexistant,
menu historique + parse des actions zéro mort, garde
d'ouverture et cible périmée, garde UI clic droit ligne,
navigation ligne autonome clavier), 0 warning,
`cargo check --target x86_64-pc-windows-gnu
--all-targets` OK. Non prouvé sur le PC de Redouane :
clic droit playlist/historique, ancrage près du bord
droit, Monter/Descendre/Retirer depuis le menu, Échap et
clics extérieurs sans pause, historique depuis l'accueil.
Ressemblance globale ≈ 74 % inchangée à l'arrondi
(calcul dans `RESSEMBLANCE_IINA.md`, non prouvé PC compté
à moitié). Ancien Pandia intact, bleu et panda détouré
inchangés, aucun asset Apple/IINA.

## Glisser-déposer de réordonnancement playlist (18 déc. 2026 soir)

Glisser vertical d'une ligne de la sidebar playlist façon
IINA : appui sur une ligne, seuil de 6 px avant que le
geste devienne un déplacement (en dessous, c'est encore
un clic qui lit), un rang par pas de ligne de 36 px
(34 px + 2 px d'espacement), cible bornée à la liste,
indicateur d'insertion bleu Pandia `#3b9bff` et fantôme
de la ligne qui suit le pointeur (sans TouchArea propre,
il ne vole aucun clic), curseur grab/grabbing en playlist
seulement, boutons de survol ↑/↓/✕ masqués et inertes
pendant le glisser (invisibles, ils n'avalent plus
l'appui qui démarre le geste, tactile sans survol
compris ; même garde sur le ✕ historique). Relâchement
sur une autre cible : dépôt via le nouveau callback
`playlist-move-to(from, to)`, décodé en
`PlaylistAction::MoveTo` et traité par le même
gestionnaire partagé que monter/descendre — modèle
modifié sur copie, synchronisation libmpv par
`plan_reorder`, relecture de l'ordre réel, copie validée
seulement si l'ordre confirme la cible ; identité ou
indices hors liste (liste changée pendant le geste) =
rien, ni modèle ni libmpv. Le relâchement après glisser
ne lit jamais rien (clic supprimé). Échap ou clic droit
pendant le geste : annulation sans dépôt ni lecture,
raccourcis avalés pendant le glisser ; pointeur sorti de
la colonne : indicateur atténué, dépôt annulé.
Auto-défilement aux bords (pointeur maintenu dans les
36 px du haut/bas, pas de 10 px toutes les 50 ms, cible
recalculée en coordonnées du contenu) pour atteindre une
cible hors écran. Pan souris du Flickable coupé en mode
playlist seulement (molette et autres panneaux intacts).
Changement de panneau ou d'onglet en plein geste : reset
complet du glisser. Déplacement par position, jamais par
valeur : deux occurrences du même fichier (casse
différente comprise) restent distinctes, et l'élément en
cours est suivi par position dans `Playlist::move_item`,
plus jamais retrouvé par chemin. Logique pure dans
`src/playlist_ops.rs` (seuil, cible, `apply_move_to`,
`move_to_target`, parse du callback), miroir exact de la
formule d'indicateur Slint gardé par test.

Limites honnêtes : pas de sélection multiple (IINA l'a) ;
glisser vertical seulement, pas de glisser vers une
autre fenêtre ni d'export ; le menu de ligne et les
boutons ↑/↓ restent le chemin pas à pas.

414 tests verts (397 bibliothèque + 17 binaire ; 6
nouveaux : seuil et cible du glisser bornée, move_to
bornes/identité/doublons, plan de synchronisation
libmpv du dépôt, parse du callback, garde UI glisser
complète, courant suivi par position avec doublons),
0 warning, `cargo check --target
x86_64-pc-windows-gnu --all-targets` OK. Non prouvé sur
le PC de Redouane : glisser une ligne de playlist vers
le haut/bas et relâcher (ordre changé, lecture pas
interrompue, pas de lecture au relâchement), Échap en
plein glisser, auto-défilement sur longue liste, clic
simple qui lit toujours. Ressemblance globale ≈ 74 %
inchangée à l'arrondi prudent (calcul dans
`RESSEMBLANCE_IINA.md`, non prouvé PC compté à moitié).
Ancien Pandia intact, bleu et panda détouré inchangés,
aucun asset Apple/IINA.

## OSD heure actuelle et temps restant (18 déc. 2026 soir)

Touche O façon IINA (cahier design : « raccourci O =
heure courante ») : OSD « Heure : 21:47:05 · 1:02:03 /
1:45:00 · reste 42:57 · 59 % » dans la notice existante
(3 s, fondu de sortie 500 ms, aucune TouchArea, les clics
traversent vers la vidéo). Même action au menu Lecture >
Afficher l'heure (raccourci O affiché, grisée sans média)
et au menu contextuel vidéo, un seul helper de dispatch,
zéro action morte au registre. O seul n'ouvre plus un
fichier : Ctrl+O reste « ouvrir » comme Cmd+O chez IINA,
un raccourci personnalisé peut toujours prendre O
(priorité avant la touche intégrée), O sans média est
inerte. Heure locale système réelle (GetLocalTime sous
Windows, localtime_r via le crate libc sous Unix,
définitions C officielles plutôt qu'un struct tm recopié),
jamais de repli UTC déguisé : illisible = dit. Flux sans
durée : « position 12:34 · durée inconnue », position
bornée à la durée, pourcentage 0–100, valeurs NaN/
négatives assainies. Logique pure dans `src/osd_time.rs`.

Étiquette de durée de l'OSC cliquable façon IINA :
bascule durée totale / temps restant « -42:57 » (jamais
« -0:00 », fin = « 0:00 » ; durée inconnue = pas de faux
restant). Source unique persistée
`interface.show_remaining_time` (défaut totale, visible
dans Réglages > Interface, clic et réglage basculent le
même champ, minuterie existante relit). Zone active
seulement média + barre + étiquettes visibles, curseur
main, survol blanc, boîte fixe monospace (aucun
sautillement des voisins).

Limites honnêtes : OSD dans la notice existante (pas un
panneau OSD séparé façon IINA), heure en 24 h avec
secondes, pas d'heure+batterie plein écran.

422 tests verts (405 bibliothèque + 17 binaire ; 8
nouveaux : horloge validée/seconde intercalaire, message
début/fin/dépassement/flux/NaN/sans horloge, étiquette
restant/fin/inconnue, horloge système, préférence
persistée aller-retour, garde UI OSD sans TouchArea +
zone durée gatée), 0 warning, `cargo check --target
x86_64-pc-windows-gnu --all-targets` OK. Audit conseil :
défauts réels corrigés (struct tm recopié → libc,
« -0:00 », restant non persisté), note 9,0/10. Non prouvé
sur le PC de Redouane : touche O pendant un film (heure
juste à l'écran), menu Lecture > Afficher l'heure, clic
sur la durée totale/restant et persistance après
relance. Ressemblance globale ≈ 74 % inchangée à
l'arrondi prudent (calcul dans `RESSEMBLANCE_IINA.md`,
non prouvé PC compté à moitié). Ancien Pandia intact,
bleu et panda détouré inchangés, aucun asset Apple/IINA.

## Notes de version dans la carte À propos (18 déc. 2026 soir)

Façon IINA : la carte Pandia > À propos de Pandia porte
maintenant, sous les crédits et dans la même zone
défilante (Fermer toujours visible, carré musique 300
compris), les notes de version : titre bleu Pandia
« Notes de version — X (en construction) » composé depuis
la version réelle du Cargo (`CARGO_PKG_VERSION`, jamais un
numéro recopié, FR/EN), puis six nouveautés récentes en
puces qui reviennent à la ligne, de la plus récente à la
plus ancienne (ce morceau, OSD heure/restant, glisser
playlist, menus clic droit, À propos/sidebar/mode musique,
inspecteur/barre dockée). Contenu pur dans `src/about.rs`,
publié à l'ouverture dans la langue courante comme les
crédits ; aucune zone tactile nouvelle, modale inerte
fermée et exclusion mutuelle inchangées. Limite honnête :
notes locales des morceaux présents, pas une fenêtre de
notes séparée ni un historique par version publiée — le
lecteur neuf est dit « en construction » dans le titre.

423 tests verts (406 bibliothèque + 17 binaire ; 1
nouveau : titre version réelle + mention construction,
puces non vides ≤ 120 octets sans doublon, FR/EN
distinctes ; garde UI étendue titre/boucle/wrap/setters),
0 warning, `cargo check --target x86_64-pc-windows-gnu
--all-targets` OK. Audit conseil rôles distincts : Groq 9
(logique), Cohere 9 (honnêteté FR/EN), Manus Lite 9
(revue globale), aucun bloquant ; Gemini 429 et
OpenRouter timeout, rôles transférés. Note arbitrée
9,0/10. Non prouvé sur le PC de Redouane : ouvrir
Pandia > À propos, faire défiler jusqu'aux notes, Échap
ferme, clics vivants juste après. Ressemblance globale
≈ 74 % inchangée à l'arrondi prudent (calcul dans
`RESSEMBLANCE_IINA.md`, non prouvé PC compté à moitié).
Ancien Pandia intact, bleu et panda détouré inchangés,
aucun asset Apple/IINA.

## Heure + batterie en plein écran (18 déc. 2026 soir)

Façon IINA : en plein écran avec un média, une pilule
haut-droite dit l'heure locale « 21:47 » et, sur un
portable, « Batterie 82 % », « · en charge » quand ça
charge, « · branchée » sur secteur sans charge (FR/EN).
Batterie Windows réelle via `GetSystemPowerStatus`
(structure documentée 12 octets verrouillée à la
compilation, retour vérifié, pourcentage borné 0–100,
drapeau 0 = niveau moyen 33–66 % vraie batterie).
PC fixe sans batterie (drapeau 128) ou état inconnu
(255) : heure seule, jamais un pourcentage inventé ;
heure et batterie toutes deux illisibles : pilule
retirée plutôt qu'un fond vide. Heure réutilisée de
`osd_time::local_clock` (jamais d'UTC déguisé), logique
pure dans `src/fullscreen_status.rs`.

La pilule est liée à la visibilité des contrôles : elle
suit l'auto-masquage de l'OSC en flottante et dockée
bas, reste en dockée haute permanente comme titre,
menus et barre, posée sous eux (122 × k, comme l'OSD,
aucun recouvrement ; 76 × k sinon, sous titre + menus),
décalée quand la sidebar est ouverte, largeur au texte
(heure seule = petite pilule). Musique et mini/PiP
exclus. Aucune TouchArea : les clics traversent vers la
vidéo. Fondu du réglage Animations (coupé =
instantané). Heure/batterie relues seulement pilule
affichée, une fois par seconde et immédiatement à
l'apparition, libellé republié seulement s'il change,
décision dans le même cycle minuterie que
l'auto-masquage OSC. Limite honnête : batterie lue sous
Windows seulement (heure seule ailleurs), pas encore
d'OSD en panneau séparé façon IINA.

428 tests verts (411 bibliothèque + 17 binaire ; 5
nouveaux : décodage Windows charge/branchée/moyen/
faible/critique/secteur inconnu, PC fixe et inconnus
heure seule + bornes, libellés FR/EN heure/batterie/
charge/branchée/illisibles, visibilité liée OSC
dockée haute/musique/mini, garde UI pilule sans
TouchArea + fondu + dockée haute + sidebar), 0
warning, `cargo check --target x86_64-pc-windows-gnu
--all-targets` OK. Audit conseil rôles distincts :
Groq 9 après re-notation (format Rust 2021 et drapeau
0 moyen vérifiés chez Microsoft, test verrouillé),
Cohere 9 (honnêteté libellés), OpenRouter 9 après
correctif (assert taille FFI 12 octets, libellé vide
documenté), Gemini timeout, rôle transféré ; aucun
bloquant. Note arbitrée 9,0/10. Non prouvé sur le PC
de Redouane : pilule à l'écran en plein écran (heure
seule attendue sur son PC fixe), départ avec
l'auto-masquage, retour au mouvement de souris, clics
vivants à travers. Ressemblance globale ≈ 74 %
inchangée à l'arrondi prudent (calcul dans
`RESSEMBLANCE_IINA.md`, non prouvé PC compté à
moitié). Ancien Pandia intact, bleu et panda détouré
inchangés, aucun asset Apple/IINA.

## Touches média Windows (18 déc. 2026 soir)

Façon IINA : les touches média du clavier ou du casque
(lecture/pause, suivant, précédent, stop) pilotent
Pandia même fenêtre en arrière-plan, via
`RegisterHotKey` sur un thread dédié avec
`MOD_NOREPEAT` (touche maintenue = une seule action,
pas de pause en rafale), logique pure dans
`src/media_keys.rs`, aucune dépendance ajoutée.
Chaque touche redispatch l'action de menu existante :
`lecture.pause`, `lecture.fichier_suivant`,
`lecture.fichier_precedent`, et stop =
`fichier.fermer` (lecture arrêtée, retour accueil,
playlist conservée — jamais `lecture.arreter`, qui
efface la playlist : une touche globale ne détruit
pas la liste). Zéro action nouvelle, prouvé au
registre des menus.

Les touches ne sont enregistrées que pendant qu'un
média est ouvert : sans média, à l'accueil ou Pandia
fermé, elles restent libres pour les autres
programmes. Désinscription à la fermeture du média
et à la sortie, avant les sauvegardes ; garde
anti-panic du thread avec désinscription finale dans
tous les cas. Modale d'édition ou de confirmation
ouverte (rognage, delogo, suppression, saisie) :
suivant/précédent/stop ignorés pour ne pas changer de
fichier sous l'édition, lecture/pause permise.
Touche déjà prise par un autre programme (ou par une
première fenêtre Pandia) : les autres marchent,
notice FR/EN une fois par ensemble refusé, nouvel
essai toutes les 5 s ; demande d'enregistrement
perdue réémise à 500 ms ; thread mort annoncé
« indisponibles », jamais confondu avec une touche
prise. Limites honnêtes : `RegisterHotKey` est global
par nature — média ouvert, la touche va à Pandia même
si un autre lecteur est au premier plan (arbitrage
SMTC/Now Playing non branché) ; hors Windows, inerte.

437 tests verts (420 bibliothèque + 17 binaire ; 9
nouveaux : codes VK/ids documentés, actions existantes
branchées, inerte sans média et modale protégée,
reconcile enregistre/désinscrit/retente, touche prise
partielle puis libérée, désinscription refusée jamais
oubliée ni annoncée comme prise, retry borné + notice
dédupliquée + synchronisation perdue + post
thread-mort/file-pleine, contrôleur inerte, garde
source), 0 warning, `cargo check --target
x86_64-pc-windows-gnu --all-targets` OK. Audit conseil
rôles distincts, 2 tours : défauts réels corrigés
(panic thread sans désinscription, échecs
enregistrement/désinscription confondus, post perdu
sans réémission, shutdown détaché silencieux), Manus
Lite 9, Z.AI 9, Cohere 10 plafonné à 9, Groq 8 et
OpenRouter 7 sans bloquant vérifié (points triviaux,
documentés ou faux), Gemini/OVH 429 rôles transférés.
Note arbitrée 9,0/10. Non prouvé sur le PC de
Redouane : touches physiques lecture/pause,
suivant/précédent, stop, et liberté des touches sans
média/Pandia fermé. Ressemblance globale ≈ 74 %
inchangée à l'arrondi prudent (calcul dans
`RESSEMBLANCE_IINA.md`, non prouvé PC compté à
moitié). Ancien Pandia intact, bleu et panda détouré
inchangés, aucun asset Apple/IINA.

## Applications par défaut Windows (19 déc. 2026 nuit)

Réglages > Général, pied de panneau : bouton bleu Pandia
« Choisir Pandia par défaut dans Windows… » (FR/EN selon
la langue), aide dessous. Il ouvre la page Windows
*Applications par défaut* via l'URI documentée par
Microsoft `ms-settings:defaultapps`, ciblée sur Pandia
(`registeredAppUser=PandiaNeuf`, le nom posé sous
`HKCU\Software\RegisteredApplications` par l'installation
opt-in `-RegisterAssociations`, verrouillé par test sur
`install::APP_NAME` et le plan de registre) ; si
l'ouverture ciblée échoue, repli sur la page générale ;
si les deux échouent, notice avec les codes d'erreur
Windows et le chemin manuel ; hors Windows, refus dit.
Ouverture par `ShellExecuteExW` lié directement à
`shell32` (`SEE_MASK_FLAG_NO_UI`, pas de dialogue système
en double, structure taille + offsets assertés), logique
pure dans `src/default_apps.rs`, aucune dépendance
ajoutée. Le succès du shell ne prouve pas la page ciblée
sur un Windows qui ignore le paramètre (avant la mise à
jour cumulative 2023-04) ou sans enregistrement opt-in :
la notice dit seulement page ouverte, choisis Pandia,
et Pandia absent = réinstaller avec les associations
proposées. Aucun registre écrit, aucun `UserChoice`,
choix jamais forcé. Bouton gaté Réglages > Général
(panel 4, onglet 0), hauteur 0 et clic coupé ailleurs :
aucun overlay invisible, aucun champ de réglage factice
persisté.

455 tests verts (437 bibliothèque + 18 binaire ; 4
nouveaux : alignement URI/enregistrement opt-in sans
`UserChoice`/`HKLM`, enchaînement ciblée → repli général
→ échec codes gardés, libellés/notices FR/EN, garde
source bouton branché sans overlay invisible), 0 warning,
`cargo check --target x86_64-pc-windows-gnu --all-targets`
OK (liaison locale impossible, `dlltool` absent de la VM ;
prouvée par les tests sur le PC de Redouane). Audit
conseil rôles distincts : défauts réels corrigés
(chargement dynamique `shell32.dll` remplacé par liaison
directe `ShellExecuteExW` sans dialogue système, outcome
« ciblé » renommé « ouvert » car le succès shell ne
prouve pas la page ciblée, `#[link]` au niveau module,
offsets FFI assertés en plus de la taille), Groq
sécurité 8 → 9, Z.AI 7 sur prémisse fausse (tests absents
de l'extrait) → 9 après envoi des tests, Manus Lite 8
sans bloquant (réserve preuve écran), OpenRouter 7 sur
même prémisse fausse, Cohere timeout et Gemini 429 rôles
transférés. Note arbitrée 9,0/10, aucun bloquant. Non
prouvé sur le PC de Redouane : bouton à l'écran, page
Windows ouverte (ciblée Pandia si installé avec les
associations, générale sinon), choix effectif puis
double-clic MKV dans Pandia. Ressemblance globale ≈ 74 %
inchangée à l'arrondi prudent (lancement +0,5 compté à
moitié), distribuable environ 56 % → 57 %. Ancien Pandia
intact, bleu et panda détouré inchangés, aucun asset
Apple/IINA.

## 19 déc. 2026 nuit — entrée Applications installées, 9,0/10, distribuable environ 59 %
Entrée HKCU `Uninstall\PandiaNeuf` synchronisée à
l'installation, la mise à jour et le rollback : version
réelle, icône panda, taille mesurée, date, désinstallation
exacte, aucun éditeur inventé, aucun HKLM/admin. Propriété
stricte (nom/dossier/commandes/types), entrée étrangère ou
partielle jamais écrasée ni retirée, snapshot registre
restauré si écriture échoue. Audit conseil plusieurs tours,
Manus Lite 4 → 9,0 après correctifs réels, Cohere 9.
464 tests verts, ressemblance environ 74 % inchangée,
distribuable environ 58 % → 59 %. Preuve Paramètres
Windows sur le PC de Redouane en attente.

## 19 déc. 2026 nuit — SMTC / Now Playing Windows, 9,0/10
Overlay média système Windows façon IINA
(`src/smtc.rs`, FFI WinRT directe sans dépendance) :
titre/artiste/album des métadonnées, état
lecture/pause, position/durée, boutons
play/pause/suivant/précédent/stop vers les actions
existantes. SMTC actif = hotkeys globaux désinscrits
(anti double bascule, arbitrage Windows) ; SMTC
indisponible = repli touches média ; sans média =
désactivé. Pochette overlay absente, limite
documentée. 475 tests verts, windows-gnu 0 warning,
audit conseil 9,0/10, ressemblance ≈ 74 %,
distribuable environ 60 %. Preuve overlay sur le PC
de Redouane en attente.

## 19 déc. 2026 après-midi — zone basse musique + correctif CRLF, 9,0/10
Zone basse 72 pleine largeur façon IINA §8 dans le carré
musique : titre défilant/artiste au repos, contrôles au
survol (haut-parleur, transport 28, bascules playlist/
pochette/retour), progression permanente, volume en
pilule popover rayon 18 fermable Échap. Playlist encore
en sidebar, liste dépliée 300 à venir. Correctif joint :
empreinte Cargo.lock des notices normalisée CRLF/CR → LF
(test Rust + générateur + `.gitattributes` eol=lf),
régression testée, empreinte annoncée inchangée.
586 tests verts en local, windows-gnu OK, ressemblance
environ 75 %, distribuable environ 69 %. Preuve PC et
écran chez Redouane en attente.

## 19 déc. 2026 soir — playlist musique dépliée 300, 9,1/10
Bouton liste du carré musique : fenêtre dépliée
300×600 façon IINA §8, pochette + zone basse 72 dans
le carré du haut, playlist hauteur 300 pleine largeur
dessous (glissement 240 ms, onglets playlist/chapitres,
mêmes actions/barre du bas/pied que la sidebar),
re-clic/Échap replie au carré. Ancrage bas conservé ou
grandit vers le bas si place, écran bas borné, mini
depuis déplié puis retour déplié, marge vidéo basse
libmpv pour la pochette. Hauteur fixe et fenêtre
instantanée assumées. 590 tests verts en local,
windows-gnu OK, ressemblance environ 76 %,
distribuable environ 69 %. Preuve PC et écran chez
Redouane en attente.
