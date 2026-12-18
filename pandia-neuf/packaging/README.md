# Packaging PandiaNeuf (Windows, par utilisateur)

Lancement, installation et mise à jour façon IINA, adaptés Windows.
La logique testable vit dans `../src/install.rs` (plans en données,
machine à états de mise à jour, géométries mini/musique/PiP) ; les
scripts PowerShell de ce dossier sont les seuls à toucher au disque
et au registre. **Rien ici n'a été exécuté sur Windows** : scripts
relus et logique testée côté Rust uniquement.

## Principes

- **Sans administrateur** : installation dans
  `%LOCALAPPDATA%\Programs\PandiaNeuf`, données dans
  `%APPDATA%\PandiaNeuf`. Identité séparée de l'ancien Pandia
  (dossier, raccourcis `PandiaNeuf.lnk`, clés `PandiaNeuf.*`) :
  les deux canaux ne se mélangent jamais.
- **Dry-run par défaut** : sans `-Apply`, les deux scripts
  affichent leur plan et ne modifient rien. Avec `-Apply`, une
  confirmation est demandée (sauf `-Yes` explicite).
- **Suppressions bornées** : uniquement à l'intérieur du dossier
  `PandiaNeuf`, fichiers connus seulement (liste blanche +
  manifeste), liens (reparse points) refusés, dossier laissé en
  place s'il contient des fichiers inconnus. Aucun processus
  n'est arrêté : si le lecteur tourne, le script demande de le
  fermer.
- **Associations jamais forcées** : avec `-RegisterAssociations`,
  l'installation s'enregistre sous `HKCU` (ProgID
  `PandiaNeuf.Video` / `.Audio` / `.Playlist`, commande
  `"…\PandiaNeuf.exe" "%1"`, capacités) pour apparaître dans
  « Ouvrir avec » et Paramètres > Applications par défaut.
  Aucun `UserChoice`, aucun `HKLM` : le lecteur par défaut reste
  le choix de l'utilisateur dans les réglages Windows.
- **libmpv embarquée** : `libmpv-2.dll` obligatoire à côté de
  l'exécutable (premier candidat cherché par `src/mpv.rs`).
- **Icône panda** : `panda.ico.b64.txt` versionné ici (détouré,
  multi-tailles 16/24/32/48/64/128/256, PNG transparents,
  dérivé de `rust/assets/panda_transparent.png` ; base64 texte
  car le push GitHub snapshot n'accepte que l'UTF-8).
  `build.rs` la matérialise en `panda.ico` et l'embarque dans
  l'exécutable Windows via `rc.exe` (MSVC, repli propre sans
  icône embarquée si absent) ; `install.ps1` la décode dans le
  dossier d'installation pour les raccourcis et associations.
  `panda.png` optionnel est copié s'il est présent.

## Installer

```powershell
# 1. Voir le plan, ne rien modifier
.\install.ps1 -SourceDir D:\chemin\vers\le\paquet

# 2. Installer (confirmation demandée), associations proposées
.\install.ps1 -Apply -RegisterAssociations -SourceDir D:\chemin\vers\le\paquet -Version 0.9.0
```

Le paquet source doit contenir `pandia-neuf.exe` (renommé
`PandiaNeuf.exe` à l'installation) et `libmpv-2.dll` ;
`panda.ico` est décodé depuis `panda.ico.b64.txt` du paquet ; `panda.png` est optionnel. Sans `-SourceDir`, le
script cherche à côté de lui-même, dans le dossier parent et dans
`target\release`. Raccourcis Bureau et Menu démarrer créés sauf
`-NoDesktopShortcut` / `-NoStartMenuShortcut`. Un manifeste
`install-manifest.txt` est écrit dans le dossier d'installation.

## Désinstaller

```powershell
# 1. Voir le plan
.\uninstall.ps1

# 2. Désinstaller (données conservées)
.\uninstall.ps1 -Apply

# 3. Tout retirer, données comprises (confirmation tapée en plus)
.\uninstall.ps1 -Apply -PurgeData
```

Retire les raccourcis, les clés `HKCU` créées (seulement si elles
pointent encore vers notre exécutable) et les fichiers connus du
dossier d'installation. Les données `%APPDATA%\PandiaNeuf`
(réglages, historique) restent sauf `-PurgeData`. Astuce : lancer
la copie du script depuis `packaging\` plutôt que celle installée,
sinon `uninstall.ps1` installé peut rester en place (signalé,
jamais forcé).

## Mise à jour

Protocole modélisé et testé dans `src/install.rs` :
vérifier → télécharger → fermer → remplacer → relancer, avec
rollback vers l'ancienne version si le remplacement ou la
relance échoue (sauvegarde `.update-backup` dans le dossier
d'installation, effaçable seulement après relance prouvée).
Comparaison de versions semver, canal séparé (stable refuse les
préversions, bêta les accepte), écran de progression panda bleu
(`#3b9bff`, panda détouré, barre + pourcentage lissés).

**Aucune URL n'est inventée** : `UPDATE_MANIFEST_URL` est vide et
la vérification reste désactivée tant qu'une adresse HTTPS n'est
pas configurée explicitement à la distribution.

## Instance unique

Une seule instance par session (`Local\PandiaNeuf.SingleInstance`,
canal `\\.\pipe\PandiaNeuf.Open`) : une seconde invocation
transmet ses fichiers à la fenêtre déjà ouverte puis se termine,
façon IINA. Protocole d'ouverture versionné et décision de
lancement testés dans `src/install.rs` ; le branchement
mutex/canal côté Windows reste à câbler dans `main.rs`.

## Assembler un paquet distribuable

`package.ps1` assemble le dossier a distribuer (et son ZIP avec
`-Zip`) : `PandiaNeuf.exe`, `libmpv-2.dll`, `install.ps1`,
`uninstall.ps1`, `LICENCES.txt`, `panda.ico.b64.txt`, `README.md`,
plus `VERSION.txt` et `SHA256SUMS.txt` generes. Dry-run par
defaut, liste blanche fermee, refus d'ecraser un dossier non vide
ou un ZIP existant, aucune suppression, en-tete MZ verifie sur
l'executable et la DLL.

```powershell
.\package.ps1 -Apply -Zip -ExePath ..\target\release\pandia-neuf.exe -DllPath .\libmpv-2.dll -Version 0.1.0
```
