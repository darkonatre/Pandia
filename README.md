# Pandia 🐼

**Pandia** (panda + média) est un lecteur multimédia pour Windows : simple, rapide, fluide, avec un petit panda comme mascotte. Il lit les vidéos locales — MKV, MP4 et les autres formats courants, en 720p, 1080p et 4K — sans rien envoyer sur Internet.

L'objectif : un lecteur propre et épuré, inspiré d'Apple et d'IINA, qui tourne même sur des PC portables modestes, avec une mémoire (RAM) très faible et des animations douces.

## État actuel (14 décembre 2026)

Le projet existe en deux versions, toutes les deux dans ce dépôt :

| Version | Dossier | État |
|---|---|---|
| **Rust + Slint + libmpv** | [`rust/`](rust/) | **Version en cours.** Étape 2 : poignées rondes glissables, icônes dessinées, pilule auto-masquée, plein écran, pistes audio/sous-titres par langue, vitesse. 32 tests automatisés verts. |
| **Python + PySide6 + libmpv** | [`python/`](python/) | Version historique fonctionnelle (3.3 installée et testée, 3.4 préparée). Gardée comme secours et référence pendant la migration. |

Le moteur vidéo est **libmpv** dans les deux cas : c'est lui qui décode le film (AV1, HEVC, EAC3, sous-titres ASS…) avec l'accélération de la carte graphique. L'interface, elle, reste légère.

### Pourquoi Rust ?

Un prototype Rust + Slint a été comparé à la version Python sur la même machine, avec le même film MKV 1080p AV1 :

- **RAM pendant la lecture : Rust 246 Mo, Python 228 Mo.** Rust ne gagne donc pas encore sur la mémoire (l'essentiel vient du cache vidéo de libmpv). L'étape 2 réduit ces caches pour passer sous les 228 Mo, à remesurer.
- **Design et fluidité : Rust gagne nettement** — animations super fluides, accueil très propre, pilule translucide composée proprement par-dessus la vidéo dans une seule fenêtre.

**Décision : continuer en Rust pour le design et la fluidité**, en gardant la version Python intacte comme secours. Migration progressive, fonction par fonction, sans rien supprimer.

## Lancer la version Rust

Prérequis : Windows 10/11 64 bits, [Rust](https://rustup.rs) installé, et le fichier `libmpv-2.dll` (voir ci-dessous).

```powershell
cd rust
cargo run --release
```

On peut aussi ouvrir directement un film : `cargo run --release -- "C:\chemin\film.mkv"`.

Tests : `cargo test` (voir [`rust/TESTS.md`](rust/TESTS.md) pour la stratégie complète et la checklist de non-régression).

## Lancer la version Python

Prérequis : Python 3.11+ 64 bits, et le fichier `libmpv-2.dll` dans `python/assets/`.

```powershell
cd python
python -m venv venv
.\venv\Scripts\python.exe -m pip install -r requirements.txt
.\venv\Scripts\python.exe -m src.main
```

## Le fichier libmpv-2.dll

La DLL du moteur vidéo (environ 117 Mo) n'est **pas** dans ce dépôt : trop lourde pour Git. Elle vient des builds Windows de mpv (projet `shinchiro/mpv-winbuild-cmake` sur GitHub, archive `mpv-dev-x86_64-*.7z`, fichier `libmpv-2.dll` à l'intérieur).

- Version Rust : copier `libmpv-2.dll` à côté de `rust/Cargo.toml`.
- Version Python : copier `libmpv-2.dll` dans `python/assets/`.

## Structure du dépôt

```
pandia-repo/
├── README.md          ← ce fichier
├── rust/              ← version en cours (Rust + Slint + libmpv, tests inclus)
├── python/            ← version historique (Python + PySide6 + libmpv)
└── docs/
    ├── CHANGELOG.md   ← historique complet, étape par étape
    ├── cahier-des-charges-premium-rust.txt
    ├── design-brief.md
    ├── principes-code-epure.md
    ├── prompts/       ← brief initial et prompts utilisés avec Gemini
    └── references/    ← logo choisi et captures de référence design
```

## Historique résumé

Tout a été construit le 14 décembre 2026, par étapes testées une à une sous Windows. Détail complet dans [`docs/CHANGELOG.md`](docs/CHANGELOG.md).

1. **Python étape 1** — premier lecteur MKV/MP4 qui marche (image + son).
2. **Python étape 2** — playlist, vitesse, pistes audio/sous-titres, thèmes noir/blanc ; correction 2.1 : libellés de pistes par langue (Français/Anglais/Arabe).
3. **Python étape 3 → 3.4** — design Liquid Glass léger, bibliothèque SSD/HDD, reprise de lecture, zone de notification Windows, animations douces, nom **Pandia**, accueil panda, pilule translucide façon IINA, clic droit, recul/avance 10 s.
4. **Cahier des charges premium** — étudier Rust + Slint sans migrer « pour la mode » : bénéfices réels exigés, prototype d'abord.
5. **Prototype Rust** — accueil super fluide, MKV lu avec pilule par-dessus la vidéo, RAM mesurée (246 vs 228 Mo), décision : continuer en Rust.
6. **Rust étape 2** — poignées rondes glissables avec temps/pourcentage exacts, icônes dessinées, auto-masquage, plein écran, menu pistes/vitesse, caches réduits, 32 tests verts.

## Principes du projet

- **Juste un lecteur média** : simple, pas une usine à gaz.
- **Léger avant tout** : RAM faible, démarrage rapide, caches bornés, machines modestes.
- **Code épuré, sans accumulation** : un fichier = un rôle, on remplace plutôt qu'on empile, zéro code mort (voir [`docs/principes-code-epure.md`](docs/principes-code-epure.md)).
- **Tests à chaque correction** : unitaires, intégration, non-régression (voir [`rust/TESTS.md`](rust/TESTS.md)).
- **Local uniquement** : aucune vidéo envoyée sur Internet, aucune télémétrie.
