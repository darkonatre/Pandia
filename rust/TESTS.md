# Pandia — stratégie de tests

Pandia est **juste un lecteur média**. Les tests servent à une seule
chose : corriger sans casser ce qui marchait. Pas d'usine à gaz :
trois niveaux, du plus rapide au plus réel.

## 1. Tests unitaires (automatiques, partout)

Ils vérifient la logique pure dans `src/logic.rs` : formatage du temps,
volume et déplacements bornés (jamais avant 0, jamais après la fin du
film), progression, géométrie des poignées rondes (position du
pointeur et valeur se correspondent exactement), étiquettes de
glissement (temps et pourcentage), libellés de pistes par langue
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
la fluidité, la RAM. À faire sur la machine de test, dans l'ordre, après
**chaque** correction livrée. Un seul échec = on corrige avant
d'ajouter quoi que ce soit.

- [ ] L'accueil s'ouvre, panda et affiches propres, survol fluide
- [ ] Ouvrir un MKV 1080p AV1 (le film de test habituel) : image + son
- [ ] La pilule translucide est visible par-dessus le film, sans
      scintillement, icônes dessinées lisibles (aucun carré)
- [ ] Pause / lecture répondent tout de suite
- [ ] Reculer / avancer de 10 s (boutons −10 / +10)
- [ ] Poignée du film : attraper, glisser du début à la fin, temps
      exact affiché pendant le glissement, saut au relâchement ;
      clic simple dans la barre aussi
- [ ] Poignée du volume : glisser, pourcentage affiché, son qui
      suit exactement ; couper et remettre le son (bouton et M)
- [ ] Auto-masquage : pilule + curseur disparaissent après ~2,5 s
      sans bouger en lecture, reviennent au mouvement ; jamais
      masquée en pause, menu ouvert ou souris sur la pilule
- [ ] Plein écran : bouton, touche F, double-clic ; Échap pour
      sortir ; pilule toujours là en pause plein écran
- [ ] Menu engrenage : pistes audio et sous-titres par langue
      d'abord (Français/Anglais/Arabe, Forcé/Complet/SDH),
      changer de piste, désactiver les sous-titres, vitesse
- [ ] Clic droit sur le film : même menu que l'engrenage
- [ ] Raccourcis : Espace, flèches ±5 s, M, F, Échap
- [ ] Retour accueil, puis rouvrir le film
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
  prototype validé sur la machine de test. À prouver à chaque itération :
  MKV fluide, pilule propre par-dessus la vidéo, animations nettes,
  RAM qui descend sous la version Python (228 Mo en lecture).
