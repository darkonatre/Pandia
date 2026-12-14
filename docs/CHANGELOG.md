# Historique de Pandia

Tout le projet a démarré le **14 décembre 2026**. Chaque étape a été installée et testée sous Windows avant de passer à la suivante. Ce fichier garde la trace de tout, depuis le début.

## Version Python (Python + PySide6 + libmpv)

### Étape 1 — Premier lecteur qui marche
- Architecture choisie : Python pour l'interface, PySide6/Qt pour la fenêtre Windows, **libmpv** comme moteur vidéo natif (décodage matériel, AV1/HEVC/EAC3, sous-titres ASS).
- Ouvrir MKV/MP4/AVI/MOV/WEBM/M4V par bouton ou glisser-déposer, lecture/pause, progression, ±5 s, volume, muet, plein écran, raccourcis (Espace, flèches, F, Échap, M), interface sombre en français.
- **Validé sous Windows** : MP4 et MKV avec image et son.

### Étape 2 — Playlist et pistes
- Playlist latérale, ouverture de plusieurs fichiers et de dossiers (scan en arrière-plan), suivant/précédent, enchaînement automatique.
- Vitesse de lecture (0,5× à 2×), choix des pistes audio et sous-titres intégrés, sous-titres externes, thèmes noir/blanc.
- **Validé** : playlist, suivant/précédent, vitesse, thème, pistes sur un MKV 1080p AV1 10 bits EAC3 5.1, lecture fluide.

### Correction 2.1 — Libellés de pistes par langue
- Les pistes s'affichent par langue d'abord : « Français · Complet », « Anglais · Forcé », « Arabe · SDH », « Français · Dolby Digital 5.1 ». Fini les libellés techniques « Full SRT / Forced ASS ».
- **Validé** : les langues s'affichent bien.

### Étape 3 — Design, bibliothèque, reprise, tray
- Design Liquid Glass léger adapté à Windows (aucun flou temps réel sur la vidéo), vidéo bord à bord, contrôleur flottant translucide, panneau latéral Playlist/Bibliothèque/Réglages, thèmes Dark/Light/Auto, logo panda.
- Bibliothèque vidéo intégrée façon Apple : scan SSD/HDD en arrière-plan, index local, recherche, récents, lecture en un clic, sans être le lecteur par défaut de Windows.
- Reprise de lecture et historique locaux, zone de notification Windows avec choix : croix = réduire dans le tray ou fermer complètement.
- Animations douces façon Apple (130–190 ms), mode « machine modeste », caches bornés.
- Ancien fichier playlist supprimé du code (remplacer, pas empiler).

### Correction 3.1 — Nom Pandia et écran d'accueil
- Le lecteur prend le nom **Pandia** (panda + média), avec migration automatique des données locales.
- Écran d'accueil : panda en grand, boutons Bibliothèque / Ouvrir un fichier / Ouvrir un dossier, récents.
- Panneau Playlist/Bibliothèque/Réglages évident dès l'ouverture, barre de contrôles auto-masquée pendant le film, menus Audio/Sous-titres/Vitesse/Thème.

### Correction 3.2 / 3.2.1 — Pilule façon IINA
- Pendant le film : rien d'autre que la vidéo et une seule pilule translucide centrée en bas (volume, lecture/pause, engrenage, liste, progression fine). Suppression des doublons Playlist/Bibliothèque/Réglages.
- 3.2.1 corrige un plantage au démarrage (événement Windows reçu avant la fin de construction de la fenêtre).

### Correction 3.3 — Design de la pilule
- Vraie pilule translucide visible, icônes blanches dessinées, recul/avance de **10 secondes**, engrenage seul (flèche supprimée), bouton plein écran, **clic droit sur le film** = même menu que l'engrenage, curseurs corail.
- **Validé en vidéo** : accueil propre, pilule translucide, reprise de lecture, clic droit, plein écran.

### Correction 3.4 — Corrections issues de la vidéo de test
- Suppression des traces fantômes du panneau latéral, icônes −10/+10 plus grandes, engrenage redessiné, poignées de curseurs rondes, récents à hauteur ajustée avec noms nettoyés, pilule visible en pause plein écran, dialogues fichiers ouverts dans le dossier Vidéos, playlist sans barre horizontale.
- Préparée et livrée ; installation mise en pause au profit de l'étude Rust. Le code Python de ce dépôt est cette version 3.4 (2 068 lignes).

## Cahier des charges premium et étude Rust

- Demande : faire évoluer Pandia vers un lecteur premium inspiré d'Apple TV/macOS, **étudier** une migration Rust + Slint + libmpv (+ SQLite plus tard), sans migrer « simplement pour utiliser Rust » : bénéfices réels exigés en performances, stabilité, RAM, maintenance. Prototype d'abord, aucune fonction supprimée, aucune décision irréversible sans explication.
- Audit : Python fonctionnel mais RAM/démarrage/animations en retrait ; Rust natif et léger ; Slint = interface GPU fluide sans navigateur embarqué ; point délicat = intégration vidéo libmpv dans la fenêtre Slint sous Windows, à prouver.
- Recommandation technique (accord avec Gemini) : **Render API OpenGL de libmpv** — la vidéo est dessinée dans la fenêtre Slint, la pilule translucide se compose proprement par-dessus, décodage matériel conservé. Repli fenêtre native si vieux GPU.

## Version Rust (Rust + Slint + libmpv)

### Prototype — La preuve
- Accueil premium sombre, affiches avec animation au survol jugée **super fluide**, interface **très propre**.
- MKV 1080p AV1 lu dans la fenêtre Slint : image nette, bonne orientation, sous-titres français, pilule translucide stable par-dessus la vidéo, pause/seek/volume réactifs, retour accueil propre.
- Défauts notés : icônes −10/+10 en carrés (glyphes manquants), pas de poignée glissable sur les barres, pilule sans auto-masquage.
- **RAM mesurée pendant la lecture du même film : Rust 246 Mo, Python 228 Mo.**
- **Décision : continuer en Rust pour le design et la fluidité**, objectif RAM sous les 228 Mo, Python gardé intact comme secours.

### Stratégie de tests
- Tests unitaires sur les fonctions importantes, tests d'intégration entre composants, checklist de non-régression après chaque correction (voir `rust/TESTS.md`).
- Logique pure extraite dans `rust/src/logic.rs` pour être testable sans Windows ni libmpv.

### Étape 2 — Poignées, icônes, menu pistes
- **Poignées rondes glissables** sur la barre du film (temps exact affiché pendant le glissement, du début à la fin) et sur le volume (pourcentage exact), correspondance exacte position/valeur, comme dans VLC.
- Icônes vectorielles dessinées (lecture, pause, −10/+10 lisibles, volume, engrenage, plein écran, accueil) : fini les carrés.
- Auto-masquage pilule + curseur après 2,5 s en lecture, jamais en pause ni menu ouvert.
- Plein écran : bouton, touche F, double-clic ; Échap pour sortir.
- Menu engrenage + clic droit : pistes audio/sous-titres par langue, sous-titres désactivables, vitesse.
- Caches vidéo libmpv réduits de moitié (64→32 Mio, 16→8 Mio) pour viser sous les 228 Mo du Python.
- Raccourcis : Espace, flèches ±5 s, M muet, F plein écran.
- **32 tests automatisés verts** (21 unitaires + 11 intégration), aucune dépendance ajoutée.

## Décisions et principes durables

- **Juste un lecteur média** : propre et simple, pas une usine à gaz.
- **Machines modestes d'abord** : RAM très faible, fluidité maximale, caches bornés, aucun effet lourd, aucun flou temps réel sur la vidéo.
- **Code épuré sans accumulation** : un fichier = un rôle, remplacer plutôt qu'empiler, zéro code mort, rapporter ce qui est supprimé.
- **Design** : panda mignon en mascotte, bords arrondis, épuré façon Apple/IINA, thème noir ou blanc, animations douces 120–220 ms jamais lentes.
- **Libellés de pistes par langue** : Français/Anglais/Arabe d'abord, jamais de jargon technique.
- **Local uniquement** : aucune vidéo sur Internet, aucune télémétrie, aucun démarrage automatique sans demande.
