# Design Pandia

Direction artistique de Pandia : épurée, inspirée d'Apple et de macOS,
petit panda mignon comme logo et mascotte, bords arrondis, vidéo plein
cadre, pilule de contrôles flottante translucide, animations douces de
120 à 220 ms, jamais lentes. Design original, jamais une copie exacte
d'Apple ni d'un autre lecteur.

Le cahier des charges complet est dans
[`../CAHIER_DES_CHARGES.md`](../CAHIER_DES_CHARGES.md), le brief historique
dans [`../design-brief.md`](../design-brief.md), et l'historique des choix
dans [`../../ETAT_PROJET.md`](../../ETAT_PROJET.md).

## Logo

Petit panda assis tenant un bouton lecture corail entre ses pattes, fond
crème, formes rondes et épurées. Version choisie le 14 décembre 2026.

![Logo Pandia](../../rust/assets/panda_logo.png)

- Fichier utilisé par l'application :
  [`../../rust/assets/panda_logo.png`](../../rust/assets/panda_logo.png)
- Version choisie d'origine :
  [`../references/logo-panda-choisi.webp`](../references/logo-panda-choisi.webp)

L'icône panda est présente sur l'exécutable Windows, la fenêtre et le
raccourci bureau.

## Références visuelles

### Liquid Glass léger

Vidéo bord à bord, contrôleur flottant translucide arrondi, panneau
latéral translucide, thèmes Dark/Light/Auto. Adaptation Windows prudente :
transparence et flou coûteux évités sur la vidéo, panneaux sombres
translucides denses à la place, pour garder le lecteur ultra fluide même
sur machine modeste.

![Référence Liquid Glass](../references/reference-design-liquid-glass.jpg)

### Contrôleur façon IINA

Pendant le film : rien d'autre que la vidéo et une seule pilule
translucide centrée en bas. Audio, sous-titres, vitesse et réglages cachés
dans des menus en icônes design, jamais en texte permanent, aucun doublon.

![Référence contrôleur IINA](../references/reference-iina-controleur.png)

### Zone de notification Windows

Possibilité d'envoyer Pandia dans la zone de notification Windows, avec
choix dans les options : croix = réduire dans la zone de notification ou
fermer complètement. Icône panda, double-clic pour rouvrir, aucun
démarrage automatique sans demande explicite.

![Référence zone de notification](../references/reference-zone-notification-windows.png)

### Pilule de test 3.2.1

Capture historique de la pilule translucide de la version Python 3.2.1,
conservée comme trace de l'évolution du design.

![Pilule de test 3.2.1](../references/test-3.2.1-pilule.png)

## Design actuel validé

- Entrée directe dans le lecteur, fond noir et panda sans vidéo, pas
  d'écran d'accueil à tuiles imposé.
- En haut à gauche pendant un film : affiche locale, titre propre, dessous
  année et durée, sans genre.
- Pilule du bas : temps écoulé à gauche de la progression, durée totale à
  droite, volume en bas à gauche, recul/avance 10 s avec arc animé autour
  du chiffre, play/pause au centre, Audio, sous-titres, vitesse et plein
  écran à droite.
- Barre latérale : **En cours, Bibliothèque, Favoris**. Rien d'autre.
- Bibliothèque en grille d'affiches cliquables.
- Barres masquées après environ 1,8 seconde de lecture, réapparition au
  mouvement de souris.
- Aucun bouton inutile, rien en double, tout lisible même sur écran de
  24 pouces.
