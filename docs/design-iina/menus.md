# Menus et sous-menus IINA 1.5.2 — inventaire complet

[CODE] Source : code public au tag v1.5.2, `MainMenu.xib` +
localisation française `fr.lproj/MainMenu.strings` (le
français existe) + remplissage dynamique `MenuController.swift`.
[INCONNU en image] Aucune capture officielle de menu ouvert ;
les menus sont les menus natifs macOS (aucune mesure écrite :
hauteur de ligne, rayon, ombre = système). Sur Windows,
l'équivalent Pandia (menu dans la fenêtre / clic droit) est
une **adaptation**, pas une copie de la barre système.
[TEXTE] Images d'action dans les menus sur macOS 26 (1.5.0).

Ordre réel de la barre : **IINA · Fichier · Édition ·
Lecture · Vidéo · Audio · Sous-titres · Plugin · Fenêtre ·
Aide** (Édition et Plugin s'ajoutent à la liste habituelle).

## IINA
À propos d'IINA · Rechercher des mises à jour… · — ·
Préférences… (⌘,) · — · Services ▸ (système macOS
[INCONNU détail]) · — · Masquer IINA (⌘H) · Masquer les
autres (⌥⌘H) · Tout afficher · — · Quitter IINA (⌘Q)

## Fichier
Ouvrir un fichier… (⌘O) · Ouvrir un fichier dans une
nouvelle fenêtre… (⇧⌘O) · Ouvrir une URL… · Ouvrir une
adresse dans une nouvelle fenêtre… · Ouvrir l'élément
récent ▸ (dynamique + Vider la liste) · — · Voir
l'historique de lecture… (⇧⌘H) · — · Afficher le fichier
actuel dans le Finder · Supprimer le fichier en cours
(libellé FR trompeur, EN « Delete Current File ») ·
Sauvegarder la liste de lecture en cours… · — · Fermer
(⌘W). Masqués : Nouvelle fenêtre (⌘N).

## Édition (standard macOS)
Annuler · Rétablir · — · Couper · Copier · Coller ·
Supprimer · Tout sélectionner · — · Transformations ▸
(majuscules/minuscules/capitale) · Parole ▸ (Commencer/
Arrêter la lecture)

## Lecture
Mettre en pause · Arrêter et effacer les listes de lecture ·
— · Avancer de 5 s · Image suivante · Reculer de 5 s ·
Image précédente · Aller au début · Aller à… (⌘J) · — ·
« Vitesse : » (titre désactivé) · Accélérer 2x · Accélérer
de 1.1x · Ralentir jusqu'à 0.5x · Ralentir de 0.9x ·
Réinitialiser la vitesse · — · Prendre une capture d'écran
(⇧⌘S) · Ouvrir le dossier des captures d'écran · — ·
Boucle A-B · Boucle de fichiers · — · Afficher le panneau
des listes de lecture · Lire la liste de lecture en boucle ·
Liste de lecture ▸ (dynamique) · — · Fichier suivant ·
Fichier précédent · — · Afficher le panneau des chapitres ·
Chapitres ▸ (dynamique) · — · Chapitre suivant · Chapitre
précédent

## Vidéo
Afficher le panneau vidéo · — · Boucler les pistes vidéo ·
Piste vidéo ▸ (dynamique) · — · Taille moitiée · Taille
normale · Taille double · Ajuster à l'écran · — ·
Augmenter/Diminuer la taille · — · Activer le mode
Incrustation (PiP) · Plein écran · Flotter au-dessus ·
Verrouiller l'aspect de la fenêtre · Texte en temps réel
(Live Text, masqué si macOS < 13) · — · Mode musique · — ·
Format d'image ▸ (Défaut, 4:3, 5:4, 16:9, 16:10, 1:1,
3:2, 2.21:1, 2.35:1, 2.39:1) · Rognage ▸ (Aucun + mêmes
ratios + Personnalisé…) · Rotation ▸ (0°/90°/180°/270°) ·
Pivoter ▸ (Horizontalement miroir / Verticalement) ·
Désentrelacer · Delogo · — · Filtres vidéo… (⇧⌘F) ·
Filtres vidéos enregistrés ▸ (dynamique)

## Audio
Afficher le panneau audio · — · Boucler les pistes audio ·
Piste audio ▸ · Ajouter une piste audio externe… · — ·
« Volume : » · Volume +5 %/+1 %/−5 %/−1 % · Couper le son ·
— · « Délai audio : » · +0.5 s/+0.1 s/−0.5 s/−0.1 s ·
Réinitialiser le délai audio · — · Périphérique audio ▸
(dynamique) · — · Filtres audio… (⇧⌘G) · Filtres audio
enregistrés ▸

## Sous-titres
Afficher le panneau des sous-titres · — · Boucler les
sous-titres · Sous-titres ▸ (<Aucune> + pistes) · Hide
Subtitles (non traduit FR) · Sous-titre secondaire ▸ ·
Hide Secondary Subtitles (non traduit) · Ajouter un fichier
de sous-titres… · — · Chercher des sous-titres en ligne… ·
Chercher des sous-titres en ligne sur ▸ (sources,
dynamique) · Sauvegarder le sous-titre téléchargé… · — ·
Encodage ▸ (Auto + liste [INCONNU exacte]) · — ·
Augmenter/Diminuer la taille · Réinitialiser la taille · — ·
« Délai des sous-titres : » · +0.5 s/+0.1 s/−0.5 s/−0.1 s ·
Réinitialiser le délai · — · Police de caractères…

## Plugin (dynamique)
Gérer les plugins · Afficher/Masquer le panneau des
plugins · — · entrées plugins par section (max 5 au premier
niveau, puis « Plus… ») · — · Outil développeur ▸ ·
Recharger tous les plugins. Masqué si plugins désactivés.
Hors périmètre Pandia par défaut, documenté pour complétude.

## Fenêtre
Placer dans le Dock (⌘M) · Réduire/agrandir (Zoom) · — ·
Inspecteur (⌘I) · Affichage des journaux (⌘L) · — · Tout
ramener au premier plan (+ liste des fenêtres macOS)

## Aide
Aide d'IINA (⌘?) · Dump Debug Info (non traduit, item
alternatif ⌥) · — · Points forts de cette version · — ·
GitHub · Site internet

## Menus contextuels [CODE]
- Playlist : Jouer ensuite · Ouvrir dans une nouvelle
  fenêtre · Enlever · sous-titres associés/ajouter/mauvais
  sous-titre · ouvrir dans le navigateur/copier URL ·
  Supprimer/Afficher dans le Finder · actions plugins.
- Historique : Ouvrir · Ouvrir dans une nouvelle fenêtre ·
  Afficher dans le Finder · Supprimer… · Déplacer dans la
  corbeille…
- Barre de titre : clic = menu chemin/fichier, Commande +
  icône document = menu de chemin (1.5.1) [TEXTE].

## Réglages — sections des 11 pages [CODE]

1. **Général** : Comportement (démarrage, ouverture fichier,
   pause/lecture quand…, fenêtres multiples, quitter sans
   fenêtre, garder ouvert après fin, ancien plein écran,
   assombrir autres moniteurs, économiseur, mode musique
   auto, mises à jour + bêta) · Historique (reprendre,
   activer, récents) · Liste de lecture (ajout auto dossier,
   suivant auto, métadonnées) · Captures d'écran
   (destination, format, sous-titres inclus, aperçu)
2. **Interface** : Apparence (thème/matériau, Liquid Glass
   OSD/OSC/sidebar, compacte) · Fenêtre (taille/position,
   redimensionnement, Retina, flotter) · OSC (disposition,
   barre d'outils personnalisable, flèches, masquage auto,
   chapitre, temps restant, molette) · OSD · Miniatures
   (activer, cache, distants, largeur) · PiP · Accessibilité
   (désactiver animations)
3. **Vidéo** : Décodage (threads, matériel, GPU dédié) ·
   Texte en temps réel · Couleur et HDR (ICC, HDR, tone
   mapping, target peak)
4. **Audio** : Matériel (threads, pilote, périphérique,
   S/PDIF) · Volume (max, ReplayGain) · Autre (gapless,
   langue préférée)
5. **Sous-titres** : Chargement auto · ASS · Texte (police,
   couleur, bordure, ombre, flou, espacement) · Position
   (alignement, marges, verticale, échelle, letterbox) ·
   En ligne (source, recherche auto) · Autre (langue,
   encodage)
6. **Réseau** : Cache · Réseau (user agent, proxy) · Vidéos
   en ligne (yt-dlp) — hors périmètre Pandia par défaut
7. **Contrôles** : Trackpad (pincement, Force Touch) ·
   Souris (clics, défilement, seek exact, sensibilités)
8. **Raccourcis clavier** : touches média, ensembles
   (choisir/dupliquer/créer/importer, table d'édition)
9. **Avancé** : activer, journalisation, paramètres mpv
10. **Modules externes** : installer, liste, préférences
11. **Utilitaires** : application par défaut, rétablir
    alertes, vider cache, extensions navigateur

## Adaptation Windows pour Pandia (à valider à la reprise)
Pas de barre de menus système : menu dans la fenêtre (clic
droit / engrenage / Ctrl+, déjà en place), mêmes hiérarchies
et libellés français, coches d'état, entrées impossibles
grisées, raccourcis affichés à droite, chevrons de sous-menu.
Mesures Pandia actuelles (menu 340, lignes 32) = choix
documenté, aucune mesure écrite chez IINA.
