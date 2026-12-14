# Prompt étape 2 pour Gemini — prêt à coller dans Edge

À utiliser seulement après le retour de l’utilisateur sur le test MKV (étape 10). Remplacer la ligne entre crochets par son résultat exact, sans inventer la ligne [INFO MÉDIA] s'il ne l'a pas fournie.

---

Bonjour Gemini, on continue le projet « Lecteur MKV Pro ».

Résultat de l'étape 1 chez l'utilisateur, sous Windows :
- Python 3.14.11 64 bits installé et vérifié.
- Projet extrait dans D:\dev\LecteurMkvPro-etape1\LecteurMkvPro.
- libmpv-2.dll copiée dans LecteurMkvPro\assets.
- Environnement venv créé et activé ; PySide6 6.12.1 et python-mpv 1.0.8 installés.
- Le lecteur démarre avec `python -m src.main`.
- Un fichier MP4 fonctionne, avec image et son.
- [Résultat du test MKV à insérer ici : fonctionne / saccade / ne se lance pas, résolution si connue, ligne [INFO MÉDIA] si fournie.]

Exigence confirmée par l'utilisateur : lire le maximum de formats vidéo (MKV, MP4 et autres formats courants), en 720p, 1080p et 4K, avec un code ultra léger et ultra fluide. Nous sommes d'accord sur l'architecture Python + PySide6 + libmpv : Python pour l'interface, libmpv natif et décodage matériel pour la vidéo. Ne change pas d'architecture sans justification technique forte ; signale explicitement tout point qui nuirait à la légèreté ou à la fluidité.

Pour l'étape 2, propose uniquement l'ajout suivant, sans réécrire tout le projet :
1. playlist latérale escamotable ;
2. ajout de plusieurs fichiers et d'un dossier ;
3. suivant / précédent et lecture automatique du fichier suivant ;
4. vitesse de lecture ;
5. choix des pistes audio et des sous-titres intégrés ;
6. chargement de sous-titres externes SRT/ASS/VTT.

Contraintes :
- interface en français, thème sombre actuel conservé ;
- code complet uniquement pour les fichiers nouveaux ou modifiés, avec leur chemin exact ;
- aucune dépendance supplémentaire sans justification ;
- ne pas bloquer l'interface pendant la lecture ou le scan d'un dossier ;
- instructions d'installation limitées au strict nécessaire, étape par étape ;
- terminer par une liste courte de tests à rapporter avant l'étape 3, dont un MKV 1080p ou 4K si disponible.
