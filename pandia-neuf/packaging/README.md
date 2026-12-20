# Packaging PandiaNeuf (Windows, par utilisateur)

Lancement, installation et mise à jour façon IINA, adaptés Windows.
La logique testable vit dans `../src/install.rs` (plans en données,
machine à états de mise à jour, géométries mini/musique/PiP) ; les
scripts PowerShell de ce dossier sont les seuls à toucher au disque
et au registre. Installation et désinstallation réelles prouvées
chez Redouane en profil isolé le 18 déc. 2026 (cycle complet,
raccourcis et clés HKCU vérifiés puis retirés) ; assemblage du
paquet et installation depuis le paquet restent à prouver.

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
  Propriété stricte avant les copies : ProgID, capacités ou
  valeur `RegisteredApplications` étrangers = refus avant
  modification ; snapshot récursif avant écriture et
  restauration en cas d'échec.
  Depuis l'app, Réglages > Général > « Choisir Pandia par
  défaut dans Windows… » ouvre cette page (ciblée sur
  Pandia quand l'enregistrement opt-in existe, page
  générale en repli) ; sans `-RegisterAssociations`,
  Pandia n'y apparaît pas et la notice le dit.
- **Applications installées Windows** : l'installation écrit
  sous `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\PandiaNeuf`
  le nom, la version réelle, le dossier, l'icône panda, la
  taille mesurée des fichiers connus, la date et la commande
  de désinstallation (`NoModify`/`NoRepair`, aucun éditeur
  inventé). `update.ps1` synchronise version/taille à la mise
  à jour et au rollback ; `uninstall.ps1` retire l'entrée
  seulement si elle vise encore notre dossier/script exact.
  Une entrée étrangère ou contradictoire n'est ni écrasée ni
  retirée. Aucun `HKLM`, aucun droit administrateur.
- **Identité Shell / Jump List** : les raccourcis Bureau et
  Menu démarrer portent l'AppUserModelID stable
  `Pandia.PandiaNeuf` (propriété `System.AppUserModel.ID`,
  posée puis relue par `install.ps1` après un préflight COM
  borné avant toute copie : raccourci temporaire unique,
  identifiant posé/relu, temporaire nettoyé, échec = refus
  avant modification), le même que le processus pose au
  démarrage (`src/jump_list.rs`) : fenêtre, épinglage, Jump
  List et Récents Windows se rattachent à Pandia installé.
  Un média réellement chargé (local ou réseau local/NAS) est
  ajouté en attribution explicite à cet identifiant
  (`SHARD_APPIDINFOIDLIST`, PIDL + AppID) seulement si
  l'historique de lecture est activé — l'aide du réglage le
  dit — jamais en mode portable (identité distincte
  `Pandia.PandiaNeuf.Portable`, aucun ajout) et jamais si la
  pose d'identité du processus a échoué. Effet Windows
  documenté : listes Récents/Fréquents de la Jump List
  associée mises à jour ET raccourci ajouté au dossier
  Récents de l'utilisateur. Cliquer un récent de la Jump
  List relance l'application associée ; cliquer le raccourci
  du dossier Récents suit l'association du type de fichier.
  Visibilité sans associations forcées : l'installation par
  défaut enregistre `HKCU\Software\Classes\Applications\
  PandiaNeuf.exe` (`FriendlyAppName`, `DefaultIcon`,
  `shell\open\command`) sans `SupportedTypes` ni
  `NoOpenWith`, conditions Microsoft pour que
  `SHAddToRecentDocs` enregistre automatiquement le type lu
  pour Pandia (aucun `UserChoice`) ; avec
  `-RegisterAssociations`, `SupportedTypes` et les capacités
  déclarent les types (`.3gp` compris, alignés sur les médias
  ouvrables qui alimentent les récents ; les listes
  `.m3u`/`.m3u8`/`.pls` sont l'écart voulu, dépliées jamais
  ajoutées comme média). Un `SupportedTypes` vide ou complet
  déjà enregistré est conservé tel quel sans opt-in, message
  exact selon l'état relu ; un partiel est refusé hors opt-in.
  Propriété stricte de cette clé
  (étrangère/partielle = refus avant modification,
  snapshot/restauration en échec), synchronisée par
  update/rollback, retirée à la désinstallation seulement si
  elle est à nous. L'ajout Shell tourne hors thread
  interface sur un worker borné (un en vol, dernier seul en
  file, COM STA) : un NAS pendu ne gèle pas l'UI. Un
  raccourci `PandiaNeuf.lnk` existant à cible étrangère ou
  illisible fait refuser l'installation avant modification,
  et une sonde d'écriture bornée (temporaire unique créé et
  supprimé dans chaque dossier destination demandé) refuse
  avant copies si OneDrive/ACL/CFA bloque. Limites dites : effacer
  l'historique Pandia ou couper le réglage n'efface pas les
  entrées Windows déjà ajoutées (retrait par clic droit sur
  la Jump List ou réglages Windows, effacement global
  refusé). Migration : réinstallation et mise à
  jour/rollback reposent l'identifiant sur les raccourcis
  Bureau/Menu existants dont la cible vérifiée est
  l'exécutable installé (cible relative rejetée
  explicitement), sans les recréer ni scanner le profil,
  après sonde d'écriture bornée des dossiers raccourcis à
  réparer et préflight COM, avant modification ; un épinglage barre des tâches d'avant cette
  identité se désépingle puis se réépingle à la main après
  la première installation/mise à jour qui la pose.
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

## Mode portable (clé USB / autre PC)

Le paquet portable prêt à l'emploi s'assemble avec
`package.ps1 -Apply -Zip -Portable …` : le ZIP contient déjà
le marqueur, on extrait et on lance `PandiaNeuf.exe`, aucune
installation. À la main, créer à côté de `PandiaNeuf.exe`
un fichier `portable.txt` dont la première ligne est
`Pandia portable`. Réglages, historique et journaux iront
alors dans `PandiaNeufData` à côté de l'exécutable, rien
dans le profil Windows. Sans ce marqueur valide (un fichier
vide ne suffit pas), les données restent dans
`%APPDATA%\PandiaNeuf`. Aucune migration automatique :
créer ou retirer le marqueur puis relancer change
d'emplacement, les anciennes données restent où elles sont.
Le diagnostic copiable (Aide) dit « Données : portables »
sans jamais inclure le chemin. La fenêtre porte alors
l'identité Shell distincte `Pandia.PandiaNeuf.Portable`
(pas de regroupement/épinglage partagé avec l'installé)
et aucun média n'est ajouté aux Récents/Jump List
Windows de l'hôte.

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

Retire les raccourcis dont la cible lue est exactement
l'exécutable installé (étranger, relatif, illisible ou lien =
conservé et signalé), l'entrée Applications installées et les
clés `HKCU` créées seulement si leur inventaire est exactement
le nôtre (ProgID, capacités, `RegisteredApplications`, clé
Applications ; sinon conservées et signalées, aucune
suppression récursive aveugle, plan dry-run explicite) et les
fichiers connus du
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

En attendant le canal de téléchargement, `update.ps1` applique un
paquet local assemblé par `package.ps1` : intégrité SHA256
vérifiée avant toute modification, version strictement supérieure
exigée (aucun downgrade silencieux), sauvegarde
`.update-backup-<ancienne version>` jamais écrasée, staging
revérifié, rollback automatique si le remplacement échoue,
`-Rollback` pour restaurer la sauvegarde la plus récente,
`-Relaunch` pour relancer après succès. Dry-run par défaut,
aucun accès réseau, aucun processus arrêté. Lancer la copie du
paquet, pas celle installée (le script refuse de se remplacer
lui-même).

## Instance unique

Une seule instance par session : une seconde invocation transmet
ses fichiers à la fenêtre déjà ouverte puis se termine, façon
IINA (canal Windows sécurisé : mutex de session, pipe rejetant
les clients distants, identité du même exécutable vérifiée).
Branchée et testée automatiquement ; preuve à l'écran en attente.

## Assembler un paquet distribuable

`package.ps1` assemble le dossier a distribuer (et son ZIP avec
`-Zip`) : `PandiaNeuf.exe`, `libmpv-2.dll`, `install.ps1`,
`uninstall.ps1`, `update.ps1`, `LICENCES.txt`, `NOTICES-TIERS.txt`
(notices tierces complètes, régénérées par `generer-notices.py`),
`NOTES-VERSION.txt` (notes de version montrées dans le bandeau
de mise à jour et la confirmation, en-tête de version vérifiée
à l'assemblage, empreinte incluse), `panda.ico.b64.txt`,
`README.md`,
plus `VERSION.txt` et `SHA256SUMS.txt` generes. Avec
`-Portable`, le dossier/ZIP est suffixe `-portable` et
contient en plus `portable.txt` (empreinte incluse) :
extraire et lancer, donnees a cote de l'executable. Le
marqueur est verifie par `install.ps1`/`update.ps1` mais
jamais copie dans une installation classique. Dry-run par
defaut, liste blanche fermee, refus d'ecraser un dossier non vide
ou un ZIP existant, aucune suppression, en-tete MZ verifie sur
l'executable et la DLL.

```powershell
.\package.ps1 -Apply -Zip -ExePath ..\target\release\pandia-neuf.exe -DllPath .\libmpv-2.dll -Version 0.1.0
```

À l'installation depuis ce paquet, `install.ps1` vérifie chaque
fichier contre `SHA256SUMS.txt` avant toute modification (dry-run
compris) et refuse une copie corrompue ou incomplète. Honnête :
c'est une protection contre la corruption, pas une signature —
la signature de l'exécutable reste à faire.
