# État du projet Pandia

Dernière mise à jour : 15 décembre 2026

## Version actuelle

- **Pandia 0.3.3**, branche `main`, dépôt privé `darkonatre/Pandia`.
- Compilée et lancée chez Redouane depuis son HDD `D:\dev\Pandia` le 15 décembre 2026.
- Redouane a confirmé : « tout est bon comme avant ».

## Ce que fait Pandia

Lecteur multimédia Windows léger et fluide, en **Rust + Slint + libmpv**, design épuré inspiré d'Apple, logo petit panda.

- Lecture MKV/MP4, décodage matériel, reprise de lecture.
- En-tête : affiche locale, titre propre du film, année et durée.
- Pilule de contrôles : temps écoulé à gauche de la progression, durée totale à droite, volume en bas à gauche, recul/avance 10 s avec arc animé, play/pause, Audio, sous-titres, vitesse 0,5× à 2×, plein écran.
- Clic gauche sur la vidéo : play/pause. Double-clic : plein écran. Molette : volume.
- Barres masquées automatiquement en lecture après environ 1,8 s.
- Barre latérale : **En cours, Bibliothèque, Favoris**.
- Bibliothèque : grille d'affiches locales cliquables, dossier de films choisissable et gardé, favoris, reprise.
- Affiches locales à côté du film ou `poster`/`cover` du dossier, cache local, repli panda. Affiche intégrée au MKV pas encore extraite.
- Icône panda sur l'exécutable, la fenêtre et le raccourci bureau.
- Bouton **Mettre à jour** avec version exacte affichée.

## Mise à jour

- Le bouton vérifie GitHub `main`, télécharge, compile en dossier séparé, remplace l'exécutable, relance et vérifie que la nouvelle version vit.
- Lancé par `cargo run`, l'assistant pouvait être tué avec le groupe de processus de Cargo. Correctif : création hors groupe par le service système Windows, tâche planifiée en repli, preuve de vie avant fermeture, journal `%TEMP%\pandia-update.log`.
- Installation comme vrai logiciel préparée : `rust/installer/Install-Pandia.ps1`, dossier `%LOCALAPPDATA%\Programs\Pandia`, raccourci bureau Pandia, aucun administrateur.
- Redouane préfère pour l'instant continuer depuis son HDD `D:\dev\Pandia` et lancer ses films comme avant.
- La vraie preuve complète du bouton sera une mise à jour réussie de bout en bout depuis une version installée.

## Méthode de travail validée

- Muse chef d'orchestre, consultation Gemini, DeepSeek, ChatGPT, Mistral, Grok, Claude selon disponibilité, sans API payante.
- Battle royale : même question aux autres IA, comparaison, choix de la meilleure solution, code en Rust, relecture croisée du code, corrections, présentation à Redouane.
- Travail directement sur `main`, pas de branches dédiées.
- Remplacer l'ancien code, supprimer le code mort, ne pas accumuler.
- Aucun push GitHub sans autorisation explicite de Redouane.
- Aucune fonction déclarée terminée avant test réel chez Redouane.
- Explications simples, une étape à la fois, toutes les étapes dites sans en sauter.

## Chaîne de code locale

- VS Code en français + Cline + Ollama local gratuit, modèle `qwen3:8b`, contexte 16384, fournisseur Ollama natif `http://127.0.0.1:11434`.
- `qwen2.5-coder:7b` et `14b` écartés pour Cline : appels d'outils incompatibles.
- UFO² et AgentIA supprimés le 15 décembre 2026, ne pas réinstaller sans accord.
- Aucun jeton GitHub à donner à Muse, son accès autorisé suffit.

## Prochaines étapes possibles

- Tester Bibliothèque avec le vrai dossier de films de Redouane et ses affiches.
- Prouver une mise à jour complète par le bouton depuis la version installée.
- Affiche intégrée au MKV, si voie légère en Rust.
- Mesures RAM, fluidité, démarrage, images perdues sur films réels.
- Distribution future : installeur propre, sans compilation chez les utilisateurs.
