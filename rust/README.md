# Pandia — prototype Rust + Slint + libmpv, itération 2.2

Redouane a décidé de continuer en Rust pour le **design et la
fluidité**. Mesures chez lui, même MKV 1080p en lecture :
prototype Rust **246 Mo**, Pandia Python **228 Mo**. La RAM ne
gagne donc pas encore : cette itération réduit les caches vidéo
pour viser sous les 228 Mo, à remesurer. Pandia Python reste
intact comme secours. Pandia reste **juste un lecteur média**.

## Correction 2.2 — icônes du centre arrondies et lisibles

Retour de Redouane : barres et engrenage parfaits, mais les
boutons reculer/avancer de 10 secondes illisibles. Ils sont
maintenant **nettement plus grands** (33 px contre 24), flèche
circulaire épaisse façon SF Symbols avec un **« 10 » bien
lisible** au centre, et zones cliquables élargies. Lecture et
pause sont **arrondies** (triangle aux coins ronds, barres de
pause aux extrémités rondes), légèrement plus grandes, dans le
même style que les boutons accueil et plein écran. Rien d'autre
ne change.

## Correction 2.1 — visuel façon MacLC

Barres du film et du volume **fines et blanches** sur le verre fumé
(partie déjà lue en blanc, reste en blanc très translucide ; fini
l'orange et le gris), remplissage arrêté exactement au centre de la
poignée ronde, **une seule étiquette** de temps/pourcentage pendant
le glissement, temps écoulé à gauche et **temps restant en négatif**
à droite (ex. `-1:14:00`), icône engrenage redessinée en vraie roue
dentée. Tout le reste de l'itération 2 est inchangé.

## Ce que contient l'itération 2

1. **Poignées rondes glissables** : barre du film avec poignée
   ronde qu'on attrape et glisse du début à la fin, **temps exact
   affiché pendant le glissement** avant de relâcher ; barre de
   volume avec la même poignée et **pourcentage affiché** pendant
   le réglage. Le clic simple sur les barres marche toujours.
2. **Icônes dessinées** blanches (lecture/pause, −10/+10, volume,
   engrenage, plein écran, accueil) : fini les carrés.
3. **Auto-masquage** : pilule et curseur disparaissent après
   environ 2,5 s sans bouger la souris pendant le film, reviennent
   en fondu au moindre mouvement. Jamais masquée en pause, menu
   ouvert ou souris sur la pilule.
4. **Plein écran** : bouton, touche **F**, double-clic sur le film ;
   **Échap** pour sortir. Pilule visible en pause plein écran.
5. **Menu engrenage et clic droit sur le film** : pistes audio et
   sous-titres avec libellés par langue d'abord
   (« Français · Dolby Digital 5.1 », « Français · Forcé »,
   jamais « Full SRT »), sous-titres désactivables, vitesse
   0,5 / 0,75 / normale / 1,25 / 1,5 / 2.
6. **Raccourcis** : Espace pause, flèches ±5 s, M muet, F plein écran.
7. **Caches vidéo réduits** pour la RAM : cache avant 32 MiB
   (avant 64), cache arrière 8 MiB (avant 16), avance limitée à
   5 secondes. Objectif : repasser sous les 228 Mo de Python
   sans perdre la fluidité.

## Installation par-dessus l'ancien prototype, une étape à la fois

Rust et la DLL sont déjà en place chez toi : on remplace juste
les fichiers du programme, on garde `libmpv-2.dll` et le dossier
`target` (la recompilation sera rapide).

### Étape 1 — Fermer le prototype

Ferme la fenêtre du prototype Rust si elle est ouverte, et le
terminal qui l'a lancé. Arrête-toi là et valide.

### Étape 2 — Extraire le ZIP dans D:\dev

Télécharge `Pandia-rust-etape2.zip` depuis Edge, mets-le dans
`D:\dev`, clic droit → **Extraire tout**. Tu obtiens un dossier
`pandia-rust-prototype` dans le dossier extrait. Arrête-toi là
et valide (screen si tu n'es pas sûr).

### Étape 3 — Copier par-dessus, sans toucher à la DLL ni à target

1. Ouvre le dossier extrait, puis `pandia-rust-prototype`.
2. Sélectionne tout (**Ctrl+A**), copie (**Ctrl+C**).
3. Va dans ton dossier actuel `D:\dev\pandia-rust-prototype`.
4. Colle (**Ctrl+V**) et choisis **Remplacer les fichiers**.
5. Vérifie que `libmpv-2.dll` et le dossier `target` sont
   toujours là : le ZIP ne les contient pas, ils ne sont pas
   touchés. Arrête-toi là et valide.

### Étape 4 — Relancer

Dans `D:\dev\pandia-rust-prototype`, clic droit dans le vide →
**Ouvrir dans le terminal**, puis :

```powershell
cargo run --release
```

Compilation plus courte que la première fois. L'accueil Pandia
doit s'ouvrir. Screen bienvenu, ou copie le message d'erreur
complet s'il y en a un rouge.

## Tests à faire, un par un

1. **Accueil** : panda, titre, affiches, survol fluide.
2. **Lecture** : ouvre ton MKV 1080p habituel, image + son,
   pilule translucide avec les nouvelles icônes dessinées.
3. **Poignée du film** : attrape la poignée ronde, glisse
   lentement : le temps exact doit s'afficher au-dessus et
   suivre ton doigt ; relâche, le film saute à ce moment.
   Clique aussi simplement dans la barre.
4. **Poignée du volume** : glisse, le pourcentage s'affiche
   et le son suit exactement.
5. **Auto-masquage** : laisse le film jouer sans bouger la
   souris : pilule et curseur disparaissent ; bouge la souris,
   tout revient en douceur. En pause, la pilule reste.
6. **Plein écran** : bouton ou touche F, pause dedans
   (pilule visible), Échap pour sortir.
7. **Menu** : engrenage puis clic droit sur le film : pistes
   audio/sous-titres en français d'abord, change de piste,
   désactive les sous-titres, change la vitesse.
8. **Raccourcis** : Espace, flèches, M, F.
9. **RAM** : Gestionnaire des tâches, `pandia-prototype`,
   colonne Mémoire pendant le même film : on compare aux
   246 Mo d'avant et aux 228 Mo de Python.

La checklist complète de non-régression est dans `TESTS.md`,
à repasser après chaque correction.

## Si quelque chose ne marche pas

- **« libmpv-2.dll introuvable »** en bas de l'accueil : la DLL
  n'est plus à côté de `Cargo.toml` (étape 3). L'accueil
  fonctionne quand même, seule la lecture est inactive.
- **Écran noir avec le son** : note le film et la résolution,
  on corrigera ensemble.
- **Erreur de compilation** : copie le message complet, ne
  réinstalle rien au hasard, ne supprime pas `target`.

## Choix technique et risques connus

- **Intégration vidéo** : render API OpenGL de libmpv, dessinée
  sous l'interface Slint dans la même fenêtre. C'est l'approche
  recommandée par mpv et par Gemini (texture partagée ou
  framebuffer partagé ; ici framebuffer, zéro copie). L'alternative
  `wid` (fenêtre enfant Windows) reste le repli documenté si un
  vieux GPU pose problème, en acceptant une pilule séparée.
- **Décodage matériel** `hwdec=auto-safe`, comme la version
  Python. Confirmé fluide sur le MKV 1080p AV1 de Redouane ;
  4K réelle encore à tester.
- **Licence Slint** : gratuite pour un usage personnel ;
  à revérifier avant toute distribution publique de Pandia.
- **Pas encore** : bibliothèque, reprise de lecture, playlist,
  zone de notification. Volontaire : d'abord un lecteur média
  impeccable, fonction par fonction, sans rien accumuler.

## Décision prise, critères restants

Migration progressive Rust décidée pour le design/fluidité,
après prototype validé chez Redouane : MKV fluide, pilule propre
par-dessus la vidéo, animations nettes. Reste à prouver à chaque
itération : RAM qui descend sous Python (228 Mo), plein écran,
pistes, et la checklist de non-régression de `TESTS.md`.
