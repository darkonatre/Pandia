# Cahier des charges — Mise à jour Pandia en un clic

Date : 16 décembre 2026. Version visée : 0.4.3.
Objectif de Redouane, en mots simples : cliquer **Mettre à jour**,
Pandia se ferme, se met à jour, et **se rouvre tout seul, prouvé**.

> Fermeture du parent, anciennes instances et relance sans
> doublon : protocole 0.4.7 dans
> [`CAHIER_FERMETURE.md`](CAHIER_FERMETURE.md), qui remplace
> l'attente de 60 s et les vérifications par nom/PID décrites
> historiquement ci-dessous.

## 1. Audit de l'existant (avant 0.4.3)

Ce qui existait déjà et qu'on garde : assistant copie temporaire,
lancement hors Job Object (breakaway, sinon WMI pour l'assistant,
tâche planifiée interactive pour la relance), handshake PID,
compilation en staging séparé, sauvegarde de l'ancien exe,
remplacement Pandia fermé, relance vérifiée 5 s, rollback,
journal `%TEMP%\pandia-update.log`.

Échecs passés et causes : bouton qui télécharge mais ne relance
pas (0.2.3 à 0.2.9). Cause racine : lancé par `cargo run`,
Pandia vit dans un Job Object Windows qui tue ses enfants à la
fermeture ; `DETACHED_PROCESS` seul ne fait pas sortir du Job
(documentation Microsoft). Breakaway refusé vu au journal
(os error 5) : un job ancêtre (terminal, VS Code) peut interdire
la sortie même si Cargo l'autorise. WMI lance en session 0
invisible : jamais pour relancer la fenêtre.

Faiblesses trouvées à l'audit 0.4.3, confirmées par le conseil
IA (7/7 : Gemini, Groq, Cohere, Z.AI, Kilo, NVIDIA NIM,
OpenRouter) et la recherche Microsoft/GitHub :

1. **Repli direct sans breakaway accepté** : cause n°1 possible
   de « build OK mais app jamais rouverte ». Handshake reçu,
   Pandia fermé, Job fermé, assistant tué en silence.
2. **Preuve de relance trop faible** : « processus vivant 5 s »
   ne prouve ni fenêtre affichée, ni libmpv chargée ; recherche
   du PID par nom d'image = faux positifs possibles.
3. **DLL `libmpv-2.dll` non sauvegardée** : exe et DLL doivent
   être traités comme une paire, rollback des deux.
4. **Remplacement sans réessais** : antivirus/indexeur peuvent
   verrouiller brièvement (erreurs 5/32/33), échec évitable.
5. **Pas de verrou anti double mise à jour** hors bouton occupé.
6. **Pas de manifeste d'état** : assistant tué en plein swap =
   état inconnu au prochain lancement.

Proposition `self-replace` + `DETACHED_PROCESS` évaluée et
rejetée comme système complet (voir
`~/workspace/lecteur-multimedia/mise-a-jour-methode.md`) : ne
sort pas du Job, ne gère ni DLL, ni rollback, ni preuve.

## 2. Flux exigé

1. Clic : bouton occupé « Mise à jour… », statut discret,
   reprise de lecture sauvegardée. Un seul update à la fois
   (verrou fichier en plus du bouton).
2. Vérification : modifications locales refusées (jamais
   d'écrasement, jamais de `reset`), exe compilé comparé au
   code local et à `origin/main`, fetch borné 20 s.
3. Assistant copie temporaire lancé **hors Job prouvé** :
   breakaway direct, sinon tâche planifiée interactive
   (assistant et relance), sinon WMI (assistant seulement,
   jamais la fenêtre). **Aucun repli direct dans le Job** :
   si aucun échappement ne réussit, refus propre, Pandia
   reste ouvert, message clair, journal.
4. Handshake : l'assistant écrit son PID, le parent vérifie
   méthode d'échappement + PID avant de se fermer. Sans
   handshake en 15 s : annulation, Pandia reste ouvert.
5. Fermeture propre, filet de sortie si boucle bloquée.
   L'assistant attend la fin réelle du PID parent (60 s max),
   sinon abandon sans rien toucher.
6. `git pull --ff-only`, compilation release en staging
   séparé (`rust/target/update-staging`), jamais dans le
   `target/release` vivant. Échec : ancienne version
   relancée et vérifiée, échec journalisé en dernier.
7. Manifeste d'état écrit avant le swap (étape, cible,
   sauvegarde exe, sauvegardes DLL), mis à jour à chaque
   étape, dans `%TEMP%\pandia-update-state.txt`.
8. Swap : sauvegarde exe + DLL, copie `.new` même dossier,
   retrait/renommage avec réessais bornés (antivirus),
   renommage final. Tout échec restaure exe + DLL.
9. Relance nouvelle version avec demande de preuve
   `--update-ready <fichier> <nonce>` : la nouvelle Pandia
   écrit la preuve (nonce, PID, version, libmpv ok/ko)
   seulement après fenêtre créée et tentative de chargement
   libmpv. L'assistant attend la preuve (30 s max, Defender
   peut scanner le nouvel exe), vérifie nonce + PID vivant.
10. Preuve reçue : succès journalisé, sauvegardes nettoyées,
    verrou et manifeste retirés. Pas de preuve ou mort :
    rollback exe + DLL, ancienne version relancée et
    vérifiée vivante, échec journalisé.

## 3. Cas particuliers

- **`cargo run`** : cible `target/release`, dossier courant
  `rust/` (DLL), échappement Job obligatoire et prouvé.
  Un futur `cargo run` manuel peut recompiler par-dessus :
  accepté, documenté.
- **Installé** (`%LOCALAPPDATA%\Programs\Pandia`) : cible
  l'exe réellement lancé, `repo-path.txt` retrouve le dépôt,
  DLL voisine conservée et sauvegardée, même protocole.
- **Hors ligne** : recompilation du code déjà téléchargé
  proposée, sinon message clair, rien touché.
- **Antivirus** : réessais bornés avec backoff, journal de
  chaque tentative, jamais demander de le désactiver.
- **Double clic** : bouton occupé + verrou fichier ; second
  update refusé proprement, verrou périmé (> 2 h) ignoré.
- **Assistant tué en plein swap** : manifeste d'état conservé,
  journal complet ; récupération automatique complète =
  chantier ultérieur, jamais d'état mixte silencieux visé.
- **libmpv absente avant update** : preuve acceptée en mode
  dégradé journalisé si aucune DLL n'existait ; si une DLL
  existait et ne charge plus, rollback.

## 4. Journal et preuves

`%TEMP%\pandia-update.log`, borné 256 Kio, chaque étape :
méthode d'échappement, PID, commandes et sorties git/cargo,
swap, réessais, preuve ready, verdict `SUCCÈS`/`ÉCHEC` en
dernier. Au démarrage suivant, un échec récent (< 24 h)
s'affiche dans le statut du bouton.

## 5. Hors périmètre 0.4.3

Installeur et artefacts compilés téléchargés (vraie
distribution), signature Authenticode, assistant séparé
`PandiaUpdater.exe` hors `%TEMP%`, dossiers `versions\X\`,
récupération automatique après kill en plein swap. À traiter
quand Pandia aura un vrai installeur.

## 6. Test d'acceptation chez Redouane

Depuis `cargo run` : clic Mettre à jour, Pandia se ferme,
compile, se rouvre seul en nouvelle version, affiche entière,
film lisible. Journal montrant échappement, handshake, swap,
preuve ready, `SUCCÈS`. Tant que ce test n'est pas passé chez
lui, la mise à jour automatique n'est pas déclarée validée.

**Résultat : test passé chez Redouane le 16 décembre 2026 vers
01 h 26**, de la 0.4.3 (refactoring 0.4.4 poussée, commit
`a3923e6`) : clic **Mettre à jour**, Pandia s'est fermée, a
compilé, puis s'est rouverte toute seule en 0.4.4, version
confirmée par Redouane. La mise à jour automatique de bout en
bout est validée.

## 7. Aucune fenêtre console noire (0.4.5)

Défaut repéré par Redouane pendant le test ci-dessus, capture à
l'appui : fenêtre console noire visible, titre chemin `AppData`,
pendant la mise à jour. Cause : sans attribut
`windows_subsystem`, l'exe Rust est en subsystem console ;
lancé sans terminal parent (tâche planifiée de l'assistant,
relance automatique, double-clic), Windows lui alloue une
console visible avant même `main`. L'assistant étant une copie
du même exe, il la montrait pendant toute la compilation.

Exigence durable :

- Release en subsystem graphique :
  `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`
  en tête de `main.rs` (idiome Slint). Aucune console quel que
  soit le lanceur ; debug garde la console de diagnostic.
- Enfants console (git, cargo, schtasks, powershell, tasklist,
  taskkill) : `CREATE_NO_WINDOW` **seul**, entrée standard
  coupée, sorties capturées par pipes. Ne jamais le combiner à
  `DETACHED_PROCESS` : Windows l'ignore alors.
- Assistant et relance détachés inchangés (échappement Job,
  handshake, preuve prête) : le subsystem graphique rend la
  console impossible à la source, sans toucher au protocole
  prouvé.
- Contrepartie : messages console et panics invisibles en
  release ; le journal `%TEMP%\pandia-update.log` fait foi.
- Transition : la mise à jour vers la première version
  graphique est encore pilotée par l'ancien assistant console,
  fenêtre possible une dernière fois pendant cette compilation ;
  ensuite, plus jamais.
