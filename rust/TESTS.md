# Pandia — stratégie de tests

Pandia est **juste un lecteur média**. Les tests servent à une seule
chose : corriger sans casser ce qui marchait. Pas d'usine à gaz :
trois niveaux, du plus rapide au plus réel.

## 1. Tests unitaires (automatiques, partout)

Ils vérifient la logique pure dans `src/logic.rs` : formatage du temps,
volume et déplacements bornés (jamais avant 0, jamais après la fin du
film), progression, géométrie des poignées rondes (position du
pointeur et valeur se correspondent exactement, remplissage blanc
arrêté exactement au centre de la poignée), étiquettes de
glissement (temps et pourcentage), temps restant en négatif
(façon MacLC), libellés de pistes par langue
(jamais « Full SRT »), vitesses, auto-masquage de la pilule,
raccourcis clavier, extensions vidéo, chemins de recherche de
`libmpv-2.dll`, commandes envoyées à mpv, options de légèreté et
caches RAM, états lecture/pause/accueil. Cas limites inclus (durée
inconnue, valeurs absurdes).

Ils ne demandent ni Windows, ni DLL, ni film. Ils tournent en
quelques secondes.

## 2. Tests d'intégration (automatiques, partout)

Dans `tests/integration.rs`, ils vérifient que les composants
travaillent ensemble : DLL absente = message clair au lieu d'un
crash, options mpv complètes et sans doublon (caches réduits
inclus), enchaînement ouverture → lecture → pause → retour
accueil, progression → seek → commande mpv → affichage du temps,
poignée du film (glissement → temps exact → relâchement → seek),
poignée du volume (pointeur → pourcentage exact), menu pistes
(libellés par langue → commandes aid/sid), vitesses et
raccourcis, scénarios d'auto-masquage, cohérence des extensions.

Deux tests ont besoin du vrai Windows + vraie DLL + vrai film : ils
sont marqués `#[ignore]` avec la raison écrite, et ne tournent que
si on le demande explicitement.

## 3. Non-régression manuelle (Windows, après chaque correction)

Ce que les tests automatiques ne peuvent pas voir : l'image, le son,
la fluidité, la RAM. À faire chez Redouane, dans l'ordre, après
**chaque** correction livrée. Un seul échec = on corrige avant
d'ajouter quoi que ce soit.

- [ ] L'accueil s'ouvre, panda et affiches propres, survol fluide
- [ ] Ouvrir un MKV 1080p AV1 (le film de test habituel) : image + son
- [ ] La pilule translucide est visible par-dessus le film, sans
      scintillement, icônes dessinées lisibles (aucun carré)
- [ ] Pause / lecture répondent tout de suite, icônes arrondies
      (triangle aux coins ronds, barres de pause aux bouts ronds),
      dans le même style que accueil et plein écran
- [ ] Reculer / avancer de 10 s : boutons −10 / +10 nettement
      plus grands que les autres, flèche circulaire épaisse et
      « 10 » bien lisible au centre, sans plisser les yeux
- [ ] Barre du film façon MacLC : fine et blanche, reste translucide
      fondu dans la pilule (aucun orange/gris), temps écoulé à
      gauche, temps restant en négatif à droite (ex. -1:14:00)
- [ ] Poignée du film : attraper, glisser du début à la fin, une
      seule étiquette de temps exact pendant le glissement,
      remplissage blanc arrêté exactement sur la poignée (jamais
      devant), saut au relâchement ; clic simple dans la barre aussi
- [ ] Poignée du volume : barre blanche fine comme le film, glisser,
      une seule étiquette de pourcentage, son qui
      suit exactement ; couper et remettre le son (bouton et M)
- [ ] Auto-masquage : pilule + curseur disparaissent après ~1,8 s
      sans bouger en lecture, reviennent au mouvement ; jamais
      masquée en pause, menu ouvert ou souris sur la pilule
- [ ] Plein écran : bouton, touche F, double-clic ; Échap pour
      sortir ; pilule toujours là en pause plein écran
- [ ] Icône engrenage reconnaissable (vraie roue dentée, pas un soleil)
- [ ] Menu engrenage : pistes audio et sous-titres par langue
      d'abord (Français/Anglais/Arabe, Forcé/Complet/SDH),
      changer de piste, désactiver les sous-titres, vitesse
- [ ] Clic droit sur le film : même menu que l'engrenage
- [ ] Raccourcis : Espace, flèches ±5 s, M, F, Échap
- [ ] Retour accueil, puis rouvrir le film
- [ ] Playlist : ajouter, réordonner, retirer, boucle, mélange
- [ ] Historique : recherche instantanée, reprise à la position
- [ ] Réglages : taille sous-titres, molette, double-clic, premier
      plan, format d'image, capture d'image
- [ ] Mini-lecteur touche P : compact toujours visible, retour propre
- [ ] Lecteur unique musique : MP3/FLAC, pochette grande au centre, même barre que le film, préc/suiv playlist, mini sans recouvrement
- [ ] Image avancée : luminosité, saturation, netteté, réinitialiser
- [ ] Bouton mise à jour : « À jour » dès l'ouverture si dernière version
- [ ] RAM dans le Gestionnaire des tâches : au repos et en lecture,
      notée et comparée à la version Python (228 Mo en lecture
      MKV 1080p ; prototype itération 1 : 246 Mo)

## Comment lancer les tests automatiques

Dans le dossier du prototype :

```powershell
cargo test
```

Tout doit être vert (`test result: ok`). Si un test échoue, on ne
livre pas la correction : on comprend d'abord pourquoi.

Tests réels Windows/DLL (optionnel, à la main) :

```powershell
cargo test -- --ignored
```

## Règles simples

- Toute nouvelle logique pure arrive avec ses tests unitaires.
- Toute correction d'un bug ajoute le test qui aurait attrapé le bug.
- On remplace le code mort, on ne l'empile pas ; les tests suivent.
- Migration progressive Rust décidée pour le design/fluidité après
  prototype validé chez Redouane. À prouver à chaque itération :
  MKV fluide, pilule propre par-dessus la vidéo, animations nettes,
  RAM qui descend sous la version Python (228 Mo en lecture).
