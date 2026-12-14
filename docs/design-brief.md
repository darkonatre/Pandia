# Direction design — Lecteur MKV Pro

- Petit panda mignon comme logo/mascotte pour lancer l'application (à créer dans une étape design dédiée).
- Ensemble harmonieux, bords arrondis, lecteur mignon et très léger.
- Style épuré inspiré d'Apple : simple, naturel, clair.
- Thème noir ou blanc au choix, sans perdre de fonctionnalités.
- Toutes les fonctionnalités utiles présentes, mais interface épurée.
- Bibliothèque vidéo intégrée façon Apple : détecter et présenter simplement les vidéos du PC (SSD/HDD), recherche et lecture en un clic depuis l'application, sans devoir définir le lecteur comme lecteur par défaut de Windows.
- Scan des disques/dossiers choisi par l'utilisateur, index local léger et incrémental, exclusion des dossiers système, aucun envoi sur Internet.
- Association par défaut dans Windows uniquement avec l'accord explicite de l'utilisateur via les réglages Windows (une application ne peut pas la prendre en silence).

## Logo choisi le 14 décembre 2026

- Version 2 validée par l’utilisateur : petit panda assis tenant un bouton lecture corail entre ses pattes, fond crème, formes rondes et épurées.
- Fichier de travail : `logo-panda-choisi.webp` dans ce dossier.
- À intégrer dans l'étape design / packaging, pas pendant le test de l'étape 2.

## Référence visuelle envoyée le 14 décembre 2026

- Capture envoyée par l’utilisateur sans texte, conservée dans `reference-design-liquid-glass.png`.
- Éléments visibles : vidéo bord à bord, contrôleur flottant translucide arrondi en bas, panneau latéral droit translucide, thème Dark/Light/Auto, réglages Liquid Glass, interface compacte, position du contrôleur (Floating/Top/Bottom), playlist/chapitres et réglages dans la barre latérale.
- Style confirmé par l’utilisateur le 14 décembre 2026 : c'est bien le style voulu pour le lecteur.
- Adaptation Windows à prévoir avec prudence : transparence/flou coûteux à éviter sur la vidéo 4K ; privilégier des panneaux semi-transparents légers, sans flou temps réel lourd, pour garder le lecteur ultra fluide.

## Priorité compatibilité / légèreté (14 décembre 2026)

- l’utilisateur veut que le lecteur tourne sur le maximum de machines Windows possibles, y compris PC portables modestes, avec une RAM très faible et une fluidité maximale, sans sacrifier le design.
- Design beau mais peu coûteux : formes/couleurs/espacements/semi-transparence simple, aucun flou temps réel sur la vidéo, pas d'animation continue.
- Cible Windows 10/11 64 bits dès 4 Go de RAM, GPU intégré, décodage matériel si dispo avec repli logiciel propre, caches bornés, vignettes paresseuses désactivables, scan incrémental annulable.
- Mode machine modeste : réduire effets/vignettes en gardant le même design de base et toutes les fonctions.
- Mesurer la RAM réelle sous Windows au repos, en 1080p et en 4K ; ne pas promettre sans mesure.

## Zone de notification Windows (14 décembre 2026)

- l’utilisateur veut pouvoir envoyer le lecteur dans la zone de notification Windows (petite flèche en bas à droite, capture conservée dans `reference-zone-notification-windows.png`) quand il clique sur la croix pour fermer.
- Choix dans les options : croix = réduire dans la zone de notification OU fermer complètement le logiciel ; choix sauvegardé.
- Icône panda dans le tray, double-clic pour rouvrir, menu clic droit Ouvrir / Lecture-Pause / Quitter ; Quitter ferme vraiment.
- En arrière-plan : consommation quasi nulle, mémoire libérée au maximum ; aucun démarrage auto avec Windows sans demande explicite.

## Animations façon Apple (14 décembre 2026)

- l’utilisateur veut des animations smooth façon Apple sous Windows : fenêtres, panneaux et menus qui s'ouvrent en douceur, jamais d'apparition d'un coup, belles mais pas lentes.
- Menus en fondu + léger glissement, panneau latéral qui glisse, contrôleur flottant en fondu doux, transitions de vues douces, micro-retours sur les boutons.
- Durées courtes ~120-220 ms, ease-out, interruptibles, opacité/position seulement, aucun flou animé, aucune boucle ; mode machine modeste et option réglages pour raccourcir/désactiver.
- Prompt complémentaire préparé : `prompt-etape3bis-animations-gemini.md`, à envoyer à Gemini après sa réponse d'étape 3 (le prompt étape 3 était déjà en cours d'envoi).

## Nom du lecteur (14 décembre 2026)

- l’utilisateur a choisi **Pandia** (panda + média) parmi les propositions Pandia, Bao Play, Bamboo, Pando, Mochi Play, Pandio, Bambou Play, PandaPlay.
- À appliquer proprement à une prochaine étape : titre de fenêtre, en-tête, zone de notification, README, futur exécutable ; migrer les données locales sans perte si le dossier %APPDATA% change de nom.
- Vérifier plus tard qu'aucun produit connu ne porte déjà ce nom dans le même domaine avant un éventuel usage public.

## Retours test étape 3 (14 décembre 2026, captures)

- Panda trop petit en haut à gauche, dans un carré : doit être intégré proprement (fond transparent/arrondi), visible sur l'écran d'accueil sans vidéo, et se cacher pendant la lecture.
- Panneau latéral non visible sans média : l’utilisateur ne le trouvait pas ; il n'apparaît qu'après ajout d'un film. Accès Bibliothèque/Playlist/Réglages doit être évident dès l'ouverture, même sans vidéo.
- Contrôles du bas sur deux lignes, denses, pas encore le contrôleur flottant translucide de la référence.
- Film MKV 1080p AV1 EAC3 lu, libellés « Français · Dolby Digital 5.1 » et « Français · Forcé » corrects sur capture.
- Captures : `~/workspace/user/media_library/image/image-5900c237.png`, `image-9cbfb64d.png`.

## Retours test 3.1 (14 décembre 2026, captures)

- Accueil Pandia validé dans l'esprit : panda en grand arrondi, boutons évidents, récents. Modifications ultérieures possibles, mais « déjà pas mal », « beaucoup progressé ».
- Lecture NON satisfaisante : barre du bas encore surchargée (Ouvrir, Dossier, Audio, Sous-titres, vitesse, thème en texte), pas le contrôleur translucide flottant de la référence.
- Doublons à supprimer : Playlist/Bibliothèque/Réglages en haut + bouton panneau en bas + onglets dans le panneau. Une seule entrée par fonction.
- Référence explicite : IINA (capture `reference-iina-controleur.png`) — vidéo bord à bord, petite pilule translucide centrée en bas : volume à gauche, précédent/lecture-pause/suivant au centre, engrenage réglages et liste (playlist) à droite, progression en dessous. Audio/sous-titres/vitesse/thème cachés dans le menu engrenage, en icônes design, jamais en texte permanent.
- Captures 3.1 : image-bdbcdcad.png (accueil), image-058020bd.png (lecture), image-987f436a.png (panneau), image-78654008.png (IINA).
