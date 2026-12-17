# Exécution et acceptation — apports du conseil IA

Ajouté après audit du conseil (17 déc. 2026) pour que le
cahier soit exécutable, pas seulement descriptif.

## États à ne pas oublier (Gemini)
États vides partout (playlist, historique, recherche,
chapitres, sous-titres absents), erreurs (fichier illisible,
format non pris en charge, réseau, sous-titres en ligne
quota/connexion), buffering/spinner réseau, conflits de
raccourcis, délais audio/sous-titres, 5+ pistes, conflits
d'association de fichiers. IINA n'a ni bibliothèque mur
d'affiches, ni transcodage, ni VOD : ne pas les lui
attribuer ; la Bibliothèque Pandia reste un ajout propre.

## Adaptation Windows des menus (Groq, filtré)
Coches et entrées désactivées conditionnelles (piste
absente), menus contextuels, Jump List Windows à la place
du Dock, suppression Services/Masquer/Zoom macOS,
Finder → Explorateur. Les raccourcis détaillés proposés par
Groq étaient inventés : seuls ceux relevés dans `menus.md`
font foi.

## Couleurs par rôles (OpenRouter, filtré)
Mapper les rôles IINA (surface, texte, secondaire,
désactivé, accent, focus) vers la palette Pandia, **bleu
Pandia gardé** ; lisibilité vérifiée sur vidéo claire et
sombre, contraste WCAG AA visé (4,5 texte, 3 grands
éléments), flou borné en coût (pas de flou continu sur
vidéo). Valeurs alpha/OSD proposées par l'IA rejetées
(inventées).

## Pièges Windows/Slint (Kilo, filtré)
Checklist symptôme → parade → test à la reprise :
borderless et zones de redimensionnement, plein écran,
DPI per-monitor 100–300 % + fractionnel, composition
libmpv sous l'UI (décider par prototype mesuré sur la
machine de Redouane, pas par vote d'IA), HDR/sous-titres
rendus par mpv, associations de fichiers, touches média
SMTC, PiP toujours visible, multi-écrans, accessibilité
UIA/Narrator, veille inhibée pendant lecture, RAM mesurée.
Conversion retenue : 1 pt = 1 px logique à 100 % + facteur
proportionnel viewport (diagnostic ×1,27), pas 0,75.

## Registre des sources (Manus)
Chaque capture/mesure utilisée à la reprise doit être
registrée : version IINA exacte, date, macOS, résolution/
DPI, thème, URL source, statut normative 1.5.2 / pré-1.5
non normative / non vérifiée. Priorité : capture 1.5.2
datée > mesure code public > documentation > observation.
Les images pré-1.5 ne servent jamais de mesure.

## Icônes redessinées (contrat)
Chaque glyphe Pandia : dessin original Slint, auteur/date,
grille optique, états (repos/survol/actif/désactivé),
aucun traçage SF Symbols, aucun fichier Apple/IINA dans le
dépôt. Liste des glyphes dans `assets-icones.md`.

## Décisions à trancher à la reprise (pas par les IA)
1. Méthode licence : relever les valeurs dans le code
   public GPL (pratique actuelle, réécriture propre) ou
   clean-room strict sans lecture du code.
2. Densité : espacements 1.5 ou Compact Interface.
3. Bibliothèque affiches : ajout Pandia gardé ou listes
   façon IINA ; musique grande fenêtre ou mini 300.
4. Plugins et Live Text : exclus par défaut, réouverture
   seulement sur demande de Redouane.
5. Licence de distribution Pandia : dépend du build
   libmpv/FFmpeg, matrice à faire avant toute distribution.

## Matrice d'acceptation par écran
Pour chaque écran refait : capture Pandia chez Redouane
comparée à la capture officielle IINA liée dans
`sources-manquants.md` (ou géométrie [CODE] si pas
d'image), proportions mesurées, états survol/pause/panneau,
animations aux durées du cahier, audit conseil ≥ 9/10 sans
bloquant avant présentation, accord explicite avant push.
