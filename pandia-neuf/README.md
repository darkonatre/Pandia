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
