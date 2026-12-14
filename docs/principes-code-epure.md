# Principes de code épuré — Lecteur MKV Pro (demandés par l’utilisateur le 14 déc. 2026)

l’utilisateur ne veut pas accumuler énormément de code : code épuré, dans l'esprit Apple, pour que Muse et Gemini ne se perdent pas d'une étape à l'autre.

Règles à appliquer à chaque étape et à rappeler à Gemini dans chaque prompt :
1. Un fichier = un rôle clair (moteur, stockage, styles, contrôles, panneau latéral, fenêtre principale). Pas de fichier fourre-tout.
2. Remplacer plutôt qu'empiler : quand une fonction évolue, on réécrit proprement l'ancien code, on ne garde pas l'ancien « au cas où ». Zéro code mort, zéro doublon.
3. Pas de dépendance nouvelle sans justification forte ; réutiliser PySide6/libmpv et la bibliothèque standard.
4. Noms clairs en français ou anglais simple, fonctions courtes, commentaires seulement quand le « pourquoi » n'est pas évident.
5. Chaque prompt à Gemini rappelle : livrer le code complet des seuls fichiers modifiés, signaler ce qui est supprimé/remplacé, ne pas réécrire ce qui fonctionne déjà.
6. Après chaque étape validée, Muse fait le ménage : suppression des fichiers devenus inutiles (ex. ancien panneau playlist remplacé par le panneau latéral), vérification des imports, README à jour décrivant l'architecture en quelques lignes.
7. La légèreté du code sert la légèreté du lecteur : moins de code = moins de RAM, moins de bugs, démarrage plus rapide.
