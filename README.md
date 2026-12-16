<div align="center">

<img src="rust/assets/panda_logo.png" alt="Logo Pandia, petit panda tenant un bouton lecture" width="160">

# Pandia

**Le lecteur multimédia Windows simple, fluide et épuré.**

Pandia — *panda + média* — lit vos films et vidéos locales avec une interface
inspirée d'Apple et de macOS, un petit panda comme mascotte, et une priorité
constante : rester léger, même sur un PC portable modeste.

**Version actuelle : 0.6.1 image avancée façon IINA poussée le 16 décembre 2026 après validation de Redouane à 23 h 52** (luminosité, contraste, saturation, gamma, netteté, courbe HDR, réinitialisation ; 0.6.0 mode Musique poussée après validation de Redouane à 23 h 33) ·
Rust + Slint + libmpv · Windows 10/11 64 bits

</div>

---

## Pourquoi Pandia ?

La plupart des lecteurs vidéo sont soit très puissants mais compliqués, soit
simples mais datés. Pandia cherche le juste milieu :

- **juste un lecteur média**, propre et évident, sans usine à gaz ;
- **beau** : vidéo plein cadre, pilule de contrôles flottante translucide,
  bords arrondis, animations douces de 120 à 220 ms, jamais lentes ;
- **léger** : démarrage rapide, RAM très faible, caches bornés, aucun
  navigateur embarqué, aucun flou temps réel coûteux sur la vidéo ;
- **local d'abord** : vos vidéos restent sur votre PC, aucune télémétrie.
  Les affiches sont cherchées automatiquement sans compte ni clé
  (voir plus bas) ; seuls le titre propre et l'année quittent la
  machine, et le renfort par moteur d'images est désactivable.

## Fonctionnalités

### Lecture

- Formats vidéo courants, notamment **MKV et MP4**, en 720p, 1080p et 4K.
- Moteur **libmpv** : AV1, HEVC, EAC3, sous-titres intégrés, décodage
  matériel quand il est disponible.
- Titre propre du film en haut à gauche, avec affiche entière, année et
  durée — jamais le nom de fichier technique, jamais le genre.
- Barre de contrôles flottante façon IINA à échelle confort
  responsive (cotation 460 × 67 en unité de base dans
  `docs/COTATION_IINA.md`, **635 × 92 en 1080p**, plafond 1440p/4K,
  couleurs et coins arrondis Pandia conservés) :
  - volume permanent à gauche, à glisser ;
  - recul et avance de **10 secondes** symétriques autour du play/pause
    central, arc animé autour du chiffre 10, sans trait sur le chiffre ;
  - **Audio** (icône), **sous-titres**, **vitesse** et **plein écran** à
    droite, plus **épisode suivant** quand il existe, avec infobulles ;
  - temps écoulé à gauche de la barre de progression, durée totale à droite,
    miniature au survol.
- Menus audio et sous-titres séparés, pistes affichées **par langue
  d'abord** : « Français · Dolby Digital 5.1 », « Français · Forcé »,
  jamais de jargon technique.
- Vitesse complète : 0,5×, 0,75×, Normale, 1,25×, 1,5× et 2×.
- **Clic gauche** sur la vidéo : play/pause. **Double-clic** : plein écran.
  **Molette** : volume.
- Barres masquées automatiquement pendant la lecture après environ
  1,8 seconde ; elles reviennent au moindre mouvement de souris.
- **Reprise de lecture** à la position précédente.
- **Image avancée** dans Réglages : luminosité, contraste, saturation,
  gamma, netteté et courbe HDR (Auto/Mobius/Hable/Clip), valeurs
  persistées et réinitialisables, égaliseur GPU libmpv sans filtre
  logiciel coûteux.
- **Raccourcis clavier complets** avec aide (`?`), **glisser-déposer**
  depuis l'Explorateur, **chapitres**, **épisode suivant automatique**,
  **délai sous-titres/audio** mémorisé par fichier, **sous-titres
  externes** appariés localement, **historique** avec progression sur
  les affiches, **miniatures au survol** de la progression
  (désactivables), bouton **Passer l'intro**.

### Bibliothèque

- Barre latérale simple : **En cours, Bibliothèque, Favoris**. Rien d'autre.
- Bibliothèque en **grille d'affiches cliquables** : un clic lance le film.
- **Dossier de films choisissable** par l'utilisateur et gardé dans les
  réglages ; scan léger hors de l'interface.
- **Favoris** avec cœur.
- **Affiches automatiques, zéro compte, zéro clé, zéro serveur** :
  d'abord l'image locale (même nom que le film, ou `poster`, `cover`,
  `folder`) et l'affiche intégrée MKV/MP4, puis TVmaze pour les séries,
  AniList pour l'anime, Wikipedia pour les films (titre + année
  stricts), un micro-moteur d'images caché en renfort désactivable, et
  en secours hors-ligne une image extraite du film. Affiche toujours
  entière, jamais zoomée, jamais une mauvaise affiche plutôt que rien.
  Cache local persistant.
- Titre nettoyé automatiquement : un fichier technique devient par exemple
  **Clayface 2026**.

### Mise à jour

- Bouton **Mettre à jour** avec la version exacte affichée.
- Vérification de la branche `main`, téléchargement, compilation séparée,
  remplacement de l'exécutable, relance automatique vérifiée.
- **Prouvé de bout en bout le 16 décembre 2026** : clic depuis la
  0.4.3, Pandia s'est fermée, mise à jour, puis rouverte toute seule
  en 0.4.4.
- Aucune fenêtre console noire : application graphique Windows en
  release (0.4.5), assistant de mise à jour compris.
- Écran de chargement façon Apple (0.4.6) : dès le clic, carte
  bleu nuit, panda détouré, barre bleue et pourcentage réel et
  monotone (vérification, téléchargement, compilation,
  installation, redémarrage), puis même carte dans la fenêtre de
  l'assistant jusqu'à la réouverture. Voir
  [`docs/CAHIER_ECRAN_CHARGEMENT.md`](docs/CAHIER_ECRAN_CHARGEMENT.md).
- Journal de mise à jour et restauration de l'ancienne version en cas
  d'échec.
- Fermeture fiable (0.4.7) : croix et mise à jour bornées par un
  watchdog, identité de processus vérifiée par handle Windows
  (jamais un nom ou un PID seul), anciennes instances fermées en
  douceur puis de force vérifiée, instance unique du lecteur,
  remplacement par renommage. Voir
  [`docs/CAHIER_FERMETURE.md`](docs/CAHIER_FERMETURE.md).

## Installation

> Pandia est encore en développement actif. La distribution future passera
> par un vrai installeur, sans compilation chez les utilisateurs. En
> attendant, deux façons de le lancer :

### Lancer depuis les sources (développement)

Prérequis : Windows 10/11 64 bits, [Rust](https://rustup.rs), et le fichier
`libmpv-2.dll` copié à côté de `rust/Cargo.toml` (voir plus bas).

```powershell
git clone https://github.com/darkonatre/Pandia.git
cd Pandia\rust
cargo run --release
```

On peut aussi ouvrir directement un film :

```powershell
cargo run --release -- "C:\chemin\film.mkv"
```

### Installer comme un vrai logiciel (Windows)

Après une compilation release, le script d'installation copie Pandia dans
`%LOCALAPPDATA%\Programs\Pandia`, crée le raccourci **Pandia** sur le
bureau avec l'icône panda, sans droits administrateur :

```powershell
cargo build --release --manifest-path rust\Cargo.toml
powershell -ExecutionPolicy Bypass -File rust\installer\Install-Pandia.ps1
```

### Le fichier libmpv-2.dll

La DLL du moteur vidéo (environ 117 Mo) n'est **pas** dans ce dépôt : trop
lourde pour Git. Elle vient des builds Windows de mpv (projet
`shinchiro/mpv-winbuild-cmake` sur GitHub, archive `mpv-dev-x86_64-*.7z`,
fichier `libmpv-2.dll` à l'intérieur).

- Version Rust : copier `libmpv-2.dll` à côté de `rust/Cargo.toml`.
- Version Python historique : copier `libmpv-2.dll` dans `python/assets/`.

## Développement

| Dossier | Rôle |
|---|---|
| [`rust/`](rust/) | **Version actuelle.** Rust + Slint + libmpv, tests inclus. |
| [`python/`](python/) | Version historique fonctionnelle, gardée comme secours et référence. |
| [`docs/`](docs/) | Cahier des charges, historique des versions, design, prompts et références. |

```powershell
cd rust
cargo check --all-targets
cargo test
```

La logique pure et testable vit dans `rust/src/logic.rs`, la bibliothèque
dans `rust/src/library.rs`, le moteur dans `rust/src/mpv.rs`, la mise à jour
dans `rust/src/update.rs`, l'interface dans `rust/ui/app.slint`.
Un fichier, un rôle. Voir [`rust/TESTS.md`](rust/TESTS.md) pour la stratégie
de tests et la checklist de non-régression.

### Principes

- **Toujours en Rust** pour Pandia ; une bonne idée trouvée ailleurs est
  refaite en Rust, jamais copiée telle quelle.
- **Code épuré, sans accumulation** : remplacer plutôt qu'empiler, zéro code
  mort, aucun bouton inutile, rien en double.
- **Mesurer** la RAM et la fluidité au lieu de les promettre.
- **Tester réellement** sous Windows avant de déclarer une fonction
  terminée.

## Documentation

- 📌 [**État du projet**](ETAT_PROJET.md) — mémoire complète du projet, de
  A à Z : historique, problèmes, choix, versions, prochaines étapes.
  À relire pour reprendre le travail sans se perdre, et à remplir à chaque
  nouvelle mise à jour.
- 📋 [**Cahier des charges**](docs/CAHIER_DES_CHARGES.md) — vision,
  exigences produit, design, performances et méthode de travail.
- 🕘 [**Historique des versions**](docs/CHANGELOG.md) — de la première
  version Python à Pandia 0.5.4.
- 🚪 [**Fermeture fiable**](docs/CAHIER_FERMETURE.md) — audit et protocole
  de fermeture (0.4.7) : identité par handle, watchdog, instance unique.
- 🎨 [**Design**](docs/design/README.md) — logo, références visuelles et
  direction artistique.
- 🧹 [Principes de code épuré](docs/principes-code-epure.md)
- 📝 [Brief design historique](docs/design-brief.md)

## État du projet

Journée du 16 décembre 2026 : 0.4.3 audit mise à jour validée,
0.4.4 refactoring et mise à jour automatique prouvée de bout en
bout (fermeture, compilation, réouverture toute seule), 0.4.5
fenêtre console noire supprimée, 0.4.6 écran de chargement
panda, 0.4.7 fermeture fiable validée avec écran instantané,
design macOS ensembles 1 (sidebar/en-tête) et 2
(Bibliothèque/Favoris) validés chez Redouane, ensemble 3 pilule
remplacé à sa demande par la barre flottante IINA 1.5.0
(0.5.3, jugée trop petite en 1080p), recalibrée en 0.5.4 à
échelle confort responsive, poussée et en attente de son test.
Restent : menus/états, écran système, vérification finale, et à
prouver en détail chapitres, épisode suivant et RAM.
Détail complet dans [`ETAT_PROJET.md`](ETAT_PROJET.md).
