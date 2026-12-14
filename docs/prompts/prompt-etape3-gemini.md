# Prompt étape 3 pour Gemini — Lecteur MKV Pro (préparé le 14 déc. 2026, à envoyer seulement après la fin des tests de l'étape 2)

Contexte à rappeler à Gemini : étape 2 installée sous Windows et lancée ; playlist, suivant/précédent, vitesse de lecture et thème noir/blanc validés par l’utilisateur le 14 décembre 2026. Test des pistes audio/sous-titres intégré validé le 14 décembre 2026 sur MKV 1080p AV1 10 bits EAC3 5.1 ; libellés simplifiés par langue validés après correction 2.1.

---

On continue le lecteur LecteurMkvPro (Python + PySide6 + libmpv). L'étape 2 fonctionne sous Windows : playlist, suivant/précédent, vitesse et thème noir/blanc validés. Les pistes audio/sous-titres intégrés ont aussi été validées sur un MKV 1080p AV1 10 bits avec audio EAC3 5.1 : changement audio VFF/ENG et sous-titres Forced/Full/SDH OK, lecture fluide. Une correction 2.1 affiche maintenant la langue en premier dans les listes (ex. « Français · Complet », « Anglais · Forcé », « Arabe · SDH ») au lieu des titres techniques « Full SRT/ASS » ; ce point est validé et ne doit pas régresser.

Étape 3 : design + bibliothèque, en gardant le code ultra léger et ultra fluide, sans nouvelle dépendance lourde, et sans casser aucune fonction de l'étape 2.

0. PRIORITÉ ABSOLUE — compatibilité et légèreté (demandée explicitement par l'utilisateur avant l'étape 3) : le lecteur doit tourner sur le maximum de machines Windows possibles, y compris PC portables modestes/anciens et GPU intégrés, avec une consommation de RAM très faible et une fluidité maximale, SANS sacrifier le design. Le beau design doit être obtenu par des moyens peu coûteux (formes, couleurs, espacements, semi-transparence simple), jamais par des effets lourds.
   - Cible : Windows 10/11 64 bits, machines à partir de 4 Go de RAM ; démarrage rapide, aucune tâche de fond permanente, aucun service, aucune télémétrie.
   - Budget mémoire à viser et à mesurer (pas seulement à promettre) : interface seule aussi légère que possible, caches bornés avec limites explicites, libération mémoire à la fermeture d'une vidéo, pas de fuite sur playlist/bibliothèque volumineuse. Indiquer comment mesurer la RAM sous Windows (Gestionnaire des tâches) au repos, en lecture 1080p et en lecture 4K.
   - Décodage : matériel quand disponible (hwdec auto-safe), repli logiciel propre sans crash ; ne jamais forcer un mode qui casse sur GPU intégré ancien. Réglages libmpv sobres : caches demuxer bornés, pas de sur-échantillonnage coûteux par défaut.
   - Interface : aucun flou temps réel sur la vidéo, pas d'animation continue, pas de timers rapides inutiles, listes virtualisées/paginées si bibliothèque volumineuse, vignettes paresseuses (à la demande, petites, cache disque borné, désactivables), scan bibliothèque incrémental et annulable sans bloquer l'UI.
   - Mode « machine modeste » automatique ou manuel : si la machine est faible, réduire les effets visuels et les vignettes en gardant exactement le même design de base et toutes les fonctions.
   - Chaque choix technique de l'étape 3 doit être justifié en coût RAM/CPU ; si une fonction menace la légèreté, proposer la version légère et dire ce qu'on perd. Signaler honnêtement les limites physiques : une vidéo 4K AV1/HEVC lourde restera exigeante sur une très vieille machine sans décodage matériel, mais le lecteur lui-même ne doit jamais être le facteur limitant.

1. Design de référence confirmé par l'utilisateur (capture fournie) : vidéo bord à bord, contrôleur flottant translucide aux bords arrondis en bas, panneau latéral droit façon « Liquid Glass », thèmes Dark / Light / Auto, playlist et réglages dans la barre latérale, interface épurée inspirée d'Apple, simple et naturelle.
   - Adaptation Windows obligatoire : aucun flou temps réel lourd sur la vidéo (4K) ; panneaux semi-transparents légers uniquement, animations sobres seulement si quasi gratuites en performance.
   - Logo : petit panda assis tenant un bouton lecture corail (image fournie séparément), à intégrer comme icône/mascotte discrète, sans alourdir le démarrage.

2. Bibliothèque vidéo intégrée façon Apple : l'utilisateur choisit des dossiers/disques (SSD/HDD), scan asynchrone incrémental avec index JSON local léger, exclusion des dossiers système, recherche, récents, lecture en un clic depuis l'application, sans exiger que le lecteur soit le lecteur par défaut de Windows. Aucun envoi sur Internet. Vignettes seulement si elles ne bloquent ni ne ralentissent l'interface (cache local, génération en arrière-plan, désactivable).

3. Reprise de lecture et historique local (JSON dans %APPDATA%), avec effacement simple.

4. Zone de notification Windows (system tray, la petite flèche en bas à droite) + réglage du bouton fermer, demandé explicitement par l'utilisateur :
   - Dans les options, un choix clair : « Quand je clique sur la croix pour fermer » → soit « Réduire dans la zone de notification », soit « Fermer complètement le logiciel ». Le choix est sauvegardé localement et respecté à chaque fermeture.
   - En mode zone de notification : la fenêtre se cache, l'icône panda apparaît dans le tray ; double-clic pour rouvrir, menu clic droit minimal (Ouvrir, Lecture/Pause, Quitter). « Quitter » ferme vraiment le processus.
   - Légèreté obligatoire : en arrière-plan dans le tray, consommation quasi nulle (pas de timer rapide, pas de scan, vidéo en pause ou arrêtée proprement selon le réglage, mémoire libérée au maximum). Si la zone de notification n'est pas disponible, repli propre sur fermeture complète.
   - Aucun démarrage automatique avec Windows sans demande explicite de l'utilisateur.

Contraintes : livrer le code complet des fichiers modifiés/nouveaux, expliquer chaque choix de performance, lister les tests Windows à faire un par un, et signaler tout risque de régression sur la lecture MKV/MP4 720p/1080p/4K. Si une fonction menace la fluidité, propose la version légère et dis ce qu'on perd.
