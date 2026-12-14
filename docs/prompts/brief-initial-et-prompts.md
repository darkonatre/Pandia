# Lecteur multimédia Windows — brief et prompts

## Objectif
Développer de A à Z, pour l’utilisateur (Windows), un lecteur multimédia moderne capable de lire des vidéos locales MKV et MP4, avec une expérience simple, rapide et agréable.

## Point technique important
Un lecteur uniquement basé sur le navigateur lira bien beaucoup de MP4, mais le MKV dépendra des codecs contenus dans le fichier (par exemple HEVC/H.265, AC3, DTS, sous-titres intégrés). Pour un vrai lecteur Windows complet, privilégier une application de bureau utilisant un moteur vidéo robuste comme mpv/libmpv, plutôt que le seul lecteur HTML5.

## Fonctionnalités visées
- Ouvrir un ou plusieurs fichiers vidéo (MKV, MP4, et si possible AVI, MOV, WEBM, M4V)
- Glisser-déposer de fichiers et de dossiers
- Liste de lecture, suivant/précédent, lecture automatique du fichier suivant
- Lecture/pause, barre de progression, avance/retour rapides, volume, muet
- Plein écran, toujours au premier plan si possible, mode mini-lecteur / picture-in-picture si faisable
- Vitesse de lecture réglable
- Choix de la piste audio et des sous-titres intégrés au MKV
- Chargement de sous-titres externes (.srt, .ass/.ssa, .vtt), réglage du décalage des sous-titres
- Reprise de lecture là où elle s'était arrêtée, historique des vidéos récentes
- Raccourcis clavier (espace, flèches, F plein écran, M muet, etc.)
- Interface en français, sombre, claire, utilisable à la souris et au clavier
- Gestion propre des erreurs : fichier illisible, codec non pris en charge, fichier déplacé
- Aucun envoi des vidéos sur Internet : lecture locale uniquement

## Prompt principal à donner à une autre IA de développement
Tu es un développeur senior. Développe de A à Z une application Windows de lecteur multimédia pour lire des vidéos locales MKV et MP4. Je suis sur Windows et je veux un résultat réellement utilisable, pas seulement une maquette.

Contraintes et demandes :
1. Choisis une architecture adaptée à Windows et explique brièvement pourquoi. Tiens compte du fait qu'un lecteur HTML5 seul ne lit pas tous les MKV selon les codecs : propose une solution robuste, par exemple une application de bureau avec mpv/libmpv ou une alternative équivalente.
2. Interface en français, moderne et sombre : zone vidéo centrale, contrôles en bas, liste de lecture latérale escamotable, glisser-déposer de fichiers/dossiers.
3. Fonctions minimales : ouvrir des fichiers, playlist, suivant/précédent, lecture/pause, progression, volume, plein écran, vitesse de lecture, choix piste audio, choix sous-titres intégrés, sous-titres externes SRT/ASS/VTT, décalage des sous-titres, reprise de lecture, vidéos récentes, raccourcis clavier.
4. Lecture 100 % locale, sans compte et sans envoi des fichiers sur Internet.
5. Fournis le code complet, organisé en fichiers, avec les instructions d'installation, de lancement en développement et de génération d'un exécutable Windows.
6. Avance par étapes vérifiables : d'abord l'architecture et la structure du projet, puis une première version qui lit un MP4 et un MKV, puis la playlist et les sous-titres, puis les finitions. À chaque étape, dis-moi exactement quoi tester et quels résultats te rapporter.
7. Si une fonction est impossible ou risquée, dis-le clairement et propose l'alternative la plus simple.

Commence par me proposer l'architecture, la structure des fichiers et la première étape de code, sans me poser plus de trois questions bloquantes.

## Prompts de suivi
### Étape 2 — Première version lisible
Implémente maintenant la première version : ouverture d'un fichier MKV/MP4 par bouton et glisser-déposer, lecture/pause, progression, volume, plein écran et messages d'erreur clairs. Donne le code complet des fichiers modifiés et les commandes exactes à lancer sous Windows.

### Étape 3 — Playlist et reprise
Ajoute la liste de lecture, l'ouverture de plusieurs fichiers et de dossiers, suivant/précédent, lecture automatique du suivant, vidéos récentes et reprise de lecture. Vérifie qu'un fichier supprimé ou déplacé ne fait pas planter l'application.

### Étape 4 — Audio et sous-titres
Ajoute le choix des pistes audio et des sous-titres intégrés au MKV, le chargement de sous-titres externes SRT/ASS/VTT et le réglage du décalage. Explique comment tester avec un MKV contenant plusieurs pistes.

### Étape 5 — Finitions et exécutable
Ajoute les raccourcis clavier, la vitesse de lecture, les réglages persistants et les finitions d'interface. Puis donne la procédure complète pour produire un exécutable Windows installable ou portable, et une checklist de tests finale.

## Questions encore à trancher
- Application Windows installable/portable, ou simple page web ?
- Nom du lecteur et style visuel souhaité
- Priorité : films/séries locaux, ou aussi musique et images ?
