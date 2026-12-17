# Couleurs, proportions, typographie, animations IINA

## Couleurs et matériaux

- [CODE/INCONNU] **Aucune palette hexadécimale IINA relevée** :
  IINA s'appuie sur les couleurs système macOS (apparence
  claire/sombre suivant le système, couleur secondaire pour
  temps/vitesse, bleu système pour l'actif). Valeurs rendues
  exactes [INCONNU, système].
- [IMAGE 1.5] Sombre dominant : fenêtre et barre de titre
  gris très foncé, sidebars dockées opaques gris très foncé,
  cartes gris foncé translucides, champs numériques noirs,
  libellés blancs, descriptions grises, bleu pour sélection/
  interrupteurs/contours actifs, curseurs blancs ovales.
- [CODE/TEXTE] Matériau OSC/OSD/sidebars : **Liquid Glass**
  macOS 26/27, activable individuellement (OSD, OSC,
  sidebar) ; repli `NSVisualEffectView` matériau « popover ».
  Flou/alpha exacts [INCONNU, rendus par le système] ; non
  reproduits sous Windows : surfaces translucides Pandia,
  aucun flou temps réel sur vidéo.
- [CODE] Rayon OSC flottant 12 pt (macOS 26+) / 6 avant ;
  curseur progression dégagement 1 pt en thème sombre,
  ombre en thème clair ; volume niveaux de gris (1.5.0),
  entaille 100 % de 2 pt si volume max > 100.
- [TEXTE] Plusieurs schémas de couleur personnalisables
  annoncés ; détail des schémas 1.5 [INCONNU non relevé].
- **Écart Pandia** : couleurs Pandia gardées jusqu'ici
  (diff hexadécimal vide à chaque version). Redouane a
  demandé l'inventaire des couleurs IINA le 17 déc. 2026 à
  12 h 57 ; **aucun changement sans sa décision explicite**
  à la reprise. Si rapprochement voulu : sombre translucide
  teinté vidéo + bleu système d'actif sont les deux traits
  visibles sur les captures.

## Proportions et tailles chiffrées (pt macOS = px logiques)

| Élément | Mesures | Provenance |
|---|---|---|
| Accueil | fenêtre 560×440, padding H 32, en-tête 48, icône 68, lignes historique 32, icône 20, survol rayon 4 | [CODE develop] |
| Historique | 800×600, min 400×200, colonnes Média/Progression/Lu le | [CODE develop] |
| Titre fin | hauteur 40, titre 13, accessoires 16, glyphes 12, écarts 8 | [CODE develop] |
| Barre OSC flottante | cible 460×~67, compressible min 200, centre 0,5 / bas 0,1 vidéo, rayon 12/6, paddings 14/8, H 12/8, écart rangées 8 | [CODE v1.5.0] |
| Zones OSC | volume 108 (curseur 70), centre 120 (3×24 écarts 24), outils 96 (4×24), progression ~344, temps réserve 46 | [CODE v1.5.0] |
| Sidebar | défaut 360, 300–500 redimensionnable, onglets 52, icône 14 gras libellé 11 | [CODE develop] |
| Playlist / chapitres | ligne 30+2 indicateur 16 titre 13 durée 11 / lignes 40 | [CODE develop] |
| Réglages | fenêtre 600×480, groupes rayon 12, ligne ≈40, séparateur inset 36 | [CODE develop] |
| Mini / musique | 300 de large, zone basse 72, playlist défaut 300, pilule volume rayon 18 | [CODE develop] |
| OSD | padding 16/8, rayon 16, texte 20, 8 sous le titre | [CODE develop] |
| Menus | aucune mesure écrite (natif macOS) | [INCONNU] |
| Densité | espacements augmentés 1.5, option Compact Interface = densité ancienne | [IMAGE/TEXTE] |

Attention densité : les proportions « exactes IINA »
dépendent du réglage Compact Interface ; choisir et
documenter lequel Pandia vise à la reprise (les relevés
ci-dessus viennent du code, pas d'un choix de densité fait
par Redouane).

## Conversion Mac → Windows (formules de Redouane, 17 déc. 2026)

- Windows : physique = logique × S, S = DPI/96 (100 % =
  1,00 ; 125 % = 1,25 ; 150 % = 1,50 ; 200 % = 2,00).
  macOS : physique = points × backingScaleFactor (souvent 2).
- Slint : `px` logiques déjà multipliés par S ; **jamais de
  double scaling** manuel ; vidéo libmpv jamais scalée par
  le facteur interface.
- Proportions : Rx = composant/fenêtre. Chez Redouane
  1920×1080 à 100 %, la barre exacte 460 = 24 % contre
  ~30 % sur viewport Mac typique 1512 ; le facteur
  proportionnel k = 1,27 (0.8.1) ramenait la barre à 584 =
  30,4 % exact. La barre de rêve 0.8.2 (~920 = 48 %) s'en
  éloigne : décision 12 h 55, revenir vers la proportion
  IINA à la reprise.
- Grille flexible : carte = (disponible − (colonnes−1) ×
  espacement) / colonnes ; affiche 2:3 hauteur = largeur ×
  3/2. (Bibliothèque = ajout Pandia, pas IINA.)

## Typographie

Famille système macOS (SF) côté IINA, non transposable
(licence Apple) ; tailles/graisses relevées, équivalent
Windows Inter/Segoe UI. Échelle : **20 / 14 / 13 / 12 / 11 /
9** (+ 10 étiquettes vitesse), graisses 400/500/600/700.
Accueil titre 20 gras, version 13 ; titre fin 13 ; OSD 20 ;
playlist titre 13 durée 11 ; onglets icône 14 gras libellé
11 ; réglages en-tête 14 gras, libellé 13, description 11 ;
temps OSC monospaces (11 regular [CODE v1.5.0], 12 dans le
relevé develop — écart de version noté), réserve 46 ; mini
titre 13 gras, artiste 11, temps 9 mono réserve 32.

## Animations (durées/courbes relevées)

[CODE develop, 17 déc. 2026] Quand IINA ne pose pas de
courbe, c'est le défaut système macOS, non écrit : rien
n'est inventé. « Disable animations » (accessibilité) met
les durées à 0 ; Pandia a le même réglage.

| Animation | Durée | Courbe |
|---|---|---|
| Barre + titre apparition/disparition | 250 ms fondu alpha, pas de glissement | non écrite |
| Sidebar ouverture | 240 ms glissement de bord (fondu si reduced motion) | ease-in |
| Onglets sidebar | 300 ms transition push | ease-in-out |
| Mini contrôles ↔ titre, pilule volume | 200 ms fondu alpha | non écrite |
| OSD | apparition immédiate, sortie fondu 500 ms | non écrite |
| Réglages indicateur / détail dépliable | 100 ms linear / 250 ms fondu différé | écrites |
| Recadrage (crop) | 200 ms | — |
| Volume remplacement de symbole | animée macOS 15+, durée [INCONNU] | système |
| Survols, menus, interrupteur, plein écran | aucune durée écrite (natif) | [INCONNU] système |

[INCONNU en image] Aucune image fixe ne prouve une
animation ; les vidéos YouTube trouvées ne documentent pas
les animations (voir sources).
