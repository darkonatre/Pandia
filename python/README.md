# Pandia — Étape 3.4

Lecteur vidéo Windows pour fichiers locaux MKV et MP4 (et AVI, MOV, WEBM,
M4V…), développé avec Python, PySide6 (Qt 6) et libmpv. Lecture 100 % locale,
aucun envoi sur Internet. Conçu pour tourner sur le maximum de machines
Windows, y compris PC portables modestes : RAM très faible, fluidité
maximale, beau design obtenu par des moyens peu coûteux.

## Architecture (code épuré, un fichier = un rôle)

- `src/main.py` — point d'entrée, icône panda
- `src/engine.py` — moteur vidéo libmpv (caches bornés, décodage matériel)
- `src/storage.py` — réglages, bibliothèque, historique, reprise (JSON local)
- `src/animations.py` — animations smooth (130-190 ms, interruptibles)
- `src/styles.py` — thèmes Dark / Light façon Liquid Glass léger
- `src/ui/home.py` — écran d'accueil (panda, boutons, récents)
- `src/ui/controls.py` — pilule flottante façon IINA, menu engrenage, libellés par langue
- `src/ui/sidebar.py` — panneau Playlist / Bibliothèque / Réglages + scan
- `src/ui/thumbnails.py` — vignettes paresseuses (désactivées par défaut)
- `src/ui/main_window.py` — fenêtre principale, tray, raccourcis

## Nouveautés de l'étape 3.4 (lecture épurée façon IINA)

- **Pendant un film : la vidéo, rien d'autre.** Plus de barre du haut,
  plus de boutons texte permanents, plus de doublons
  Playlist/Bibliothèque/Réglages.
- **Une seule petite pilule translucide arrondie**, centrée en bas et
  flottant par-dessus l'image : volume à gauche,
  précédent / lecture-pause / suivant au centre, **engrenage ⚙** et
  **liste ☰** à droite, progression fine et temps en dessous.
  Icônes seulement, infobulles en français.
- **Engrenage** : Audio, Sous-titres (+ externes), Vitesse, Thème
  Dark/Light/Auto, Ouvrir fichier/dossier, Plein écran, Réglages.
  Libellés par langue inchangés (« Français · Complet »…).
- **Liste ☰** : panneau Playlist / Bibliothèque / Réglages, onglets
  uniquement dans le panneau. Une seule entrée par fonction.
- **Auto-masquage** : pilule et curseur cachés après ~2,5 s de lecture,
  retour en fondu doux au mouvement de souris ; jamais cachés en pause,
  menu ouvert, ou souris sur la pilule/le panneau. Plein écran idem.
- **Accueil inchangé** (panda, boutons, récents) avec seulement deux
  icônes discrètes ⚙/☰ en haut à droite pour Réglages et Playlist
  sans vidéo ; le bouton Bibliothèque de l'accueil reste l'entrée
  bibliothèque. Aucun doublon.
- Technique : la pilule est une petite fenêtre superposée translucide
  (semi-transparence simple, aucun flou temps réel) qui suit la fenêtre
  principale (déplacement, redimensionnement, plein écran, panneau,
  minimisation, tray). Code remplacé, pas empilé : ancienne barre
  complète, barre du haut et animateur de listes devenu mort supprimés.

## Fonctions de l'étape 3 (conservées)

- Design Liquid Glass léger, thèmes **Dark / Light / Auto**, animations
  smooth 130-190 ms (réglage « Animations fluides », coupées en mode
  machine modeste et si Windows réduit les animations).
- Bibliothèque vidéo intégrée : dossier ou disque (SSD/HDD) dans l'onglet
  Bibliothèque, scan en arrière-plan annulable, index local, recherche,
  récents, double-clic pour lire — sans définir Pandia comme lecteur par
  défaut de Windows. Vignettes optionnelles (désactivées par défaut).
- Reprise de lecture et historique local dans `%APPDATA%\Pandia`,
  effaçables en un clic dans les Réglages.
- Zone de notification Windows : dans les Réglages, choisissez ce que fait
  la croix pour fermer — **fermer complètement** ou **réduire dans la zone
  de notification**. Double-clic sur le panda pour rouvrir, clic droit
  pour Lecture/Pause ou Quitter. En arrière-plan, vidéo en pause,
  consommation quasi nulle.
- Mode machine modeste (Auto / Toujours / Jamais) : caches réduits,
  animations et vignettes coupées, même design, mêmes fonctions.
- Playlist, suivant/précédent (N / P), lecture automatique du suivant,
  vitesse 0,5× à 2×, pistes audio et sous-titres intégrés, sous-titres
  externes SRT/ASS/VTT (menu ou glisser-déposer), glisser-déposer
  fichiers et dossiers.
- Raccourcis : Espace, ←/→ (±5 s), ↑/↓ (volume), F ou F11 (plein écran),
  Échap (quitter le plein écran), M (muet), L (panneau), double-clic vidéo.

## Mise à jour depuis l'étape 3.1

1. Fermez le lecteur (gardez le terminal PowerShell ouvert).
2. Extrayez le ZIP `Pandia-etape3.4.zip` dans `D:\dev`.
3. Copiez le contenu de `Pandia-etape3.4\LecteurMkvPro` par-dessus votre
   dossier actuel du lecteur, en remplaçant les fichiers.
   Gardez votre `assets\libmpv-2.dll` et votre dossier `venv` :
   ils ne sont pas dans le ZIP et ne seront pas écrasés.
   (Le dossier garde son ancien nom technique, c'est normal et sans
   importance ; seul le nom affiché devient Pandia.)
4. Si l'ancien fichier `src\ui\playlist.py` existe encore chez vous,
   supprimez-le : il n'est plus utilisé depuis l'étape 3.
5. Aucune nouvelle dépendance. Relancez avec le venv activé :

```powershell
python -m src.main
```

Vos réglages, votre bibliothèque et vos reprises sont conservés
(migration automatique vers `%APPDATA%\Pandia`, voir plus haut).

## Installation neuve (résumé)

Python 3.10+ 64 bits, `libmpv-2.dll` (build Windows 64 bits) dans
`assets`, puis `python -m venv venv`, activation du venv,
`pip install -r requirements.txt`, `python -m src.main`.

## Mesurer la RAM

Gestionnaire des tâches Windows → onglet Détails → colonne « Mémoire ».
Relevez la valeur au repos (accueil), en lecture 1080p, puis en 4K,
et notez-les pour comparer d'une étape à l'autre.

## À tester, un par un

1. Accueil : panda, boutons, récents ; icônes ⚙/☰ en haut à droite
   ouvrent Réglages/Playlist sans vidéo ; Bibliothèque par le bouton.
2. Ouvrir le film MKV habituel : vidéo bord à bord, aucune barre du
   haut, seule la petite pilule translucide centrée en bas.
3. Pilule : volume/muet, précédent/lecture-pause/suivant, progression
   et temps ; aucun texte permanent, aucun doublon.
4. Engrenage ⚙ : Audio et Sous-titres avec les langues, sous-titres
   externes, Vitesse, Thème Dark/Light/Auto, Plein écran, Réglages.
5. Liste ☰ : panneau Playlist/Bibliothèque/Réglages, lecture depuis
   la bibliothèque, fermeture du panneau ; pilule bien recentrée.
6. Auto-masquage : souris immobile (pilule + curseur cachés), bouger
   (retour en fondu), pause (pilule visible), menu ouvert (visible).
7. Déplacer/redimensionner la fenêtre et plein écran F/Échap : la
   pilule suit, reste centrée, ne flotte pas sur les autres fenêtres ;
   minimiser puis revenir, croix/tray selon votre réglage.
8. Non-régression : Espace, flèches, M, N/P, L, double-clic,
   glisser-déposer, reprise de lecture, enchaînement suivant.
9. RAM à l'accueil, 1080p, 4K (voir ci-dessus) ; fluidité 4K.

Notez toute erreur complète affichée dans le terminal.
