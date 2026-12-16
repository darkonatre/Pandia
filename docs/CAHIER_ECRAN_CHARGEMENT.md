# Cahier des charges — Écran de chargement de la mise à jour (0.4.6)

Demande : pendant la mise à jour, ne plus laisser l'utilisateur
devant rien (ou une fenêtre console, corrigée en 0.4.5), mais un
écran de chargement beau, façon Apple, avec le panda, une barre
bleue et un pourcentage qui dit la vérité.

## Deux écrans, une seule carte

La mise à jour traverse deux processus ; l'écran aussi, sans
rupture visuelle :

1. **Overlay dans le lecteur**, affiché instantanément au clic
   sur **Mettre à jour**, avant même le thread de vérification.
   Plein cadre, opaque, au-dessus de la vidéo, il avale clics,
   molette et clavier : le lecteur ne répond plus, c'est l'écran
   de chargement qui parle.
2. **Fenêtre de l'assistant** (`UpdateWindow` Slint), créée et
   montrée par la copie temporaire `--self-update` **avant le
   handshake**, donc pendant que le lecteur affiche encore son
   overlay. Le protocole (tirage, compilation, remplacement,
   relance) ne démarre qu'au premier tick du timer, après le
   premier rendu de la fenêtre : le handshake, qui fait fermer
   le lecteur, ne peut pas partir avant que l'écran soit
   réellement dessiné, pas de trou visuel entre les deux écrans.
   Le protocole tourne ensuite dans un thread de travail ; la
   boucle Slint principale anime la barre. Fermeture de la fenêtre interdite
   pendant le travail (`on_close_requested` →
   `KeepWindowShown`, journalisé une fois).

Les deux utilisent le même composant Slint `UpdateCard`
(`rust/ui/app.slint`) : la transition lecteur → assistant ne
change ni les couleurs, ni la carte, ni le pourcentage.

Si Slint échoue (création, affichage ou boucle de la fenêtre
assistant), la mise à jour **continue sans fenêtre**,
journalisée : l'écran est un confort, jamais un garde-fou. Le
protocole hors Job Object, le handshake, le rollback exe + DLL
et la preuve prête sont inchangés. Aucune console : l'assistant
est une copie du même exe graphique (0.4.5), ses enfants
git/cargo restent en `CREATE_NO_WINDOW`.

## Design

Palette exacte, **pas de noir** :

| Rôle | Couleur |
|---|---|
| Fond | `#1d2a42` |
| Carte | `#101826` |
| Barre | `#3b9bff` |
| Piste | `#ffffff33` |
| Bordure | `#3b9bff66` |
| Texte principal | blanc |
| Texte de phase | `#93a3b8` |

- Carte centrée, coins 28 px, bordure 1 px.
- Panda détouré 512×512 RGBA sans fond jaune, versionné en
  texte `rust/assets/panda_transparent.b64.txt` (base64, car le
  push snapshot GitHub n'accepte que l'UTF-8) et décodé par
  `build.rs` en `assets/panda_transparent.png` généré, ignoré
  par Git, octet pour octet identique, 150 px, incrusté dans un halo rond
  `#1d2a42`. Le logo 256 px `panda_logo.png` reste l'icône de
  l'exécutable et des fenêtres.
- Titre « Pandia » blanc, texte de phase gris-bleu dessous.
- Pourcentage entier blanc, aligné à droite au-dessus de la
  barre.
- Barre en bas de carte : 420×10 px, rayon 5 px, reflet discret
  en tête (dégradé blanc transparent, clippé dans le remplissage).

## Progression réelle et monotone

Chaque étape du protocole pose une cible ; l'affichage ne
recule **jamais** et ne dépasse jamais la cible. Constantes
`PROGRESS_*` dans `rust/src/update.rs`, callback
`ProgressCallback` émis par le protocole scindé en étapes
(pull/build séparés, install/relaunch séparés).

| Cible | Étape | Texte |
|---|---|---|
| 5 % | Clic, vérification | Vérification de la mise à jour… |
| 10 % | Décision (mise à jour ou recompilation) | Mise à jour trouvée… |
| 15 % | Assistant lancé + handshake | Préparation… puis Fermeture de Pandia… |
| 20 % | Lecteur fermé | Téléchargement de la nouvelle version… |
| 25 % | `git pull` en cours | Téléchargement de la nouvelle version… |
| 35 % | Pull terminé, compilation commence | Compilation de la nouvelle version… |
| → 75 % | Compilation : asymptote douce (voir animation) | Compilation de la nouvelle version… |
| 80 % | Compilation terminée | Compilation terminée… |
| 85 % | Remplacement de l'exécutable | Installation de la nouvelle version… |
| 90 % | Exécutable en place | Redémarrage de Pandia… |
| 92 % | Relance lancée | Redémarrage de Pandia… |
| 95 % | Survie 5 s vérifiée | Vérification du démarrage… |
| 98 % | Preuve prête reçue (nonce, fenêtre + libmpv) | Presque terminé… |
| 100 % | Preuve + 2 s de survie, seulement là | Mise à jour terminée |

Cas particuliers :

- **Déjà à jour** : la barre se complète en douceur jusqu'à
  100 %, texte « Déjà à jour », overlay retiré après 1,5 s.
- **Échec avant fermeture** (vérification, lancement assistant) :
  pourcentage gelé, texte « Mise à jour impossible », overlay
  retiré après 1,8 s, détail dans le statut et le journal.
- **Rollback** (pull, compilation, installation ou relance
  échoués) : pourcentage **gelé là où il est**, texte
  « Restauration de l'ancienne version… », puis « Ancienne
  version relancée » (ou « Échec de la mise à jour »), fenêtre
  fermée après 1,5 s. Jamais de barre qui recule, jamais de
  faux 100 %.
- **Succès** : 100 % affiché, tenu 600 ms, fenêtre fermée ; la
  nouvelle version est déjà ouverte derrière.

## Animation

Le lissage vit côté Rust (`ProgressTracker`, `update.rs`),
Slint ne fait qu'afficher : aucune animation déclarative qui
promettrait ce que le protocole n'a pas encore fait.

- **Timer 16 ms** (~60 img/s) dans l'overlay comme dans la
  fenêtre assistant ; arrêté hors mise à jour.
- **Lissage exponentiel** vers la cible, constante de temps
  τ = 375 ms : départ franc, arrivée douce, jamais de dépassement.
- **dt borné** à 50 ms : un hoquet de l'interface ne fait pas
  sauter la barre.
- **Vitesse maximale** 60 %/s : les grands écarts (clic →
  décision, « Déjà à jour ») restent fluides sans téléportation
  (au plus ~1 % par image).
- **Pourcentage en plancher** : on n'affiche jamais un pour-cent
  pas encore atteint. Seul accrochage : à cible 100, affichage
  exactement 100 dès 99,5 (l'asymptote du lissage n'y
  arriverait jamais, et 100 n'est émis qu'après preuve + 2 s).
- **Compilation en asymptote** : cible =
  `35 + 40 × (1 − e^(−t/45 s))`, plafond 75 % jamais atteint
  pendant la compilation (~60 % à 45 s, ~72 % à 2 min). La barre
  avance toujours, de plus en plus doucement, sans promettre la
  fin ; la fin réelle pose 80 %.
- **Gel** : en rollback, cible et asymptote s'arrêtent net, seul
  le texte change.
- Reflet de tête léger et statique (dégradé), aucun effet lourd,
  aucune boucle d'animation permanente : RAM et fluidité
  d'abord, comme partout dans Pandia.

## Fermeture fiable du lecteur

> Section historique 0.4.6, **remplacée en 0.4.7** par
> [`CAHIER_FERMETURE.md`](CAHIER_FERMETURE.md) : identité en
> faisceau par handle tenu avant handshake, grâce 6 s, abandon
> 15 s, plus aucun `tasklist`/`taskkill`. L'écran, les couleurs
> et la progression décrits ici restent inchangés.

L'échec historique « Pandia toujours ouvert après 60 s » a déjà
son filet côté lecteur (sortie du processus à 700 ms si la
boucle est bloquée, 3 s après quit si la sortie est coincée,
reprise sauvegardée avant le lancement). La 0.4.6 ajoute le
renfort côté assistant, évalué sûr :

- grâce de **12 s** après le handshake, le temps des filets du
  lecteur ;
- si le parent est toujours vivant **et** que son identité est
  prouvée, l'assistant le termine et le journalise. Identité =
  nom d'image de l'exécutable cible (`tasklist`) **et** date de
  création du processus (WMI) identique à celle relevée pendant
  la grâce, dès 3 s, en une seule tentative (relevée plus tard,
  elle pourrait décrire un PID déjà réutilisé) ;
- PID réutilisé, même par un nouvel exemplaire du même
  exécutable relancé manuellement : date de création différente,
  jamais tué, il prouve au contraire que le parent est parti ;
- identité invérifiable : on n'essaie rien, abandon à 60 s comme
  avant ; forçage tenté mais parent toujours là : abandon à
  25 s, rien touché.

Relecture du conseil IA gratuit (Gemini + Groq, 16 décembre
2026) : premier rendu avant handshake, identité par date de
création, `busy` maintenu jusqu'au masquage de l'overlay et
phase posée seulement quand elle change viennent de cette
relecture ; les autres points soulevés étaient déjà couverts
(timer `restart` vérifié dans les sources Slint, handshake
périmé nettoyé par le parent, lissage monotone testé).

## Transition honnête

La mise à jour **0.4.5 → 0.4.6** sera pilotée par l'assistant
0.4.5 : overlay absent au clic (le lecteur 0.4.5 ne le connaît
pas) et pas de fenêtre de chargement pendant la compilation.
L'écran complet apparaît dès la mise à jour suivante, quand le
lecteur et l'assistant sont en 0.4.6 ou plus.

## Tests

Unitaires (`update.rs`) : mapping strictement croissant,
cible monotone, affichage sans recul ni dépassement, lissage et
pourcentage plancher, gel, asymptote monotone sous plafond,
décision de fermeture parent, parsing image `tasklist`.
Le reste se prouve chez Redouane, clic réel à l'appui, comme
toujours.
