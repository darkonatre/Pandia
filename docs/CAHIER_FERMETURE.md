# Cahier des charges — Fermeture fiable (0.4.7)

Demande : Pandia doit se fermer à tous les coups — croix de la
fenêtre, clic **Mettre à jour**, anciennes instances oubliées —
sans jamais tuer le mauvais processus, sans doublon à la
relance, et sans perdre l'écran de chargement panda de la
0.4.6, ses couleurs, sa progression, le rollback, le journal,
ni faire réapparaître une console noire.

Ce document est l'audit, le protocole retenu, les tests et la
transition. Le code correspondant : `rust/src/process.rs`
(identité et fermeture, nouveau), `rust/src/update.rs`
(protocole assistant), `rust/src/main.rs` (croix, watchdog,
instance unique), `rust/src/mpv.rs` (teardown).

## Audit : pourquoi Pandia restait ouvert

Symptôme historique, journal à l'appui : après le handshake de
mise à jour, « Pandia toujours ouvert après 60 s », mise à jour
abandonnée, ou première tentative échouée puis deuxième
réussie. Causes établies par l'audit (conseil de 7 IA sur 8
convergentes + sources Microsoft, Slint et mpv ci-dessous) :

1. **Sortie normale coincée.** Le filet du lecteur appelait
   `std::process::exit(0)`, donc `ExitProcess` : détachement
   des DLL en cours (libmpv, pilotes GPU), destructeurs et
   threads natifs peuvent s'y coincer. Résultat : fenêtre
   cachée, processus zombie qui tient l'exe et la DLL.
2. **Teardown mpv hors contexte.** `Mpv::Drop` libérait le
   contexte de rendu (`mpv_render_context_free`) là où il se
   trouvait, sans garantie que le contexte OpenGL de Slint
   soit courant, callback de nouvelle image jamais
   désenregistré, puis `mpv_terminate_destroy` sans borne.
3. **Croix sans watchdog.** Fermer par la croix ne programmait
   aucun filet : si la sortie se coinçait, le zombie restait
   indéfiniment, invisible.
4. **Identité de l'assistant fragile.** L'identité du parent
   était vérifiée par PowerShell et `tasklist`, en une seule
   tentative pendant la grâce : un échec de relevé valait
   abandon à 60 s. Le nom d'image seul ne distingue ni les
   copies, ni les utilisateurs. Et `taskkill /PID` rouvre le
   processus par numéro au moment de tirer : course entre
   vérification et tir si le PID a été réutilisé.
5. **Aucune instance unique, aucune énumération.** Rien
   n'empêchait deux lecteurs, rien ne cherchait les anciennes
   instances tenant le même exe ou la DLL avant le tirage ou
   le remplacement : doublon au rollback, exe verrouillé,
   preuve de relance par nom d'image qui pouvait désigner un
   autre exemplaire.

Recherches Reddit, X et Stack Overflow : aucun résultat
pertinent pour ce cas précis, rien n'en est tiré. Les sources
utiles sont la documentation Microsoft Win32, les sources et
la documentation Slint, et la documentation libmpv.

## Sources

- Microsoft, `OpenProcess`, `TerminateProcess`,
  `WaitForSingleObject`, `GetProcessTimes`,
  `QueryFullProcessImageNameW`, `ProcessIdToSessionId`,
  `OpenProcessToken` / `GetTokenInformation` (TokenUser, SID),
  `ConvertSidToStringSidW` : identité lue sur handle, jamais
  par nom.
- Microsoft, `CreateMutexW` et namespaces `Local\` / `Global\` :
  instance unique par session, sans droits administrateur.
- Microsoft, `CreateToolhelp32Snapshot` / `Process32FirstW` :
  énumération des processus ; `EnumProcessModulesEx` /
  `GetModuleFileNameExW` (psapi) : modules chargés, donc
  détenteurs de `libmpv-2.dll`.
- Microsoft, `EnumWindows` / `PostMessageW` (`WM_CLOSE`) :
  demande de fermeture douce aux fenêtres d'un processus.
- Microsoft, renommage d'un exécutable en cours d'exécution :
  Windows refuse souvent de supprimer un exe tenu mais accepte
  de le renommer, ce qui libère le nom cible (swap et rollback
  par renommage, déjà utilisé pour `.dead`, généralisé ici).
- Slint, `RenderingState::RenderingSetup / BeforeRendering /
  RenderingTeardown` et `on_close_requested` : le teardown GL
  est le seul moment garanti contexte courant pour libérer le
  rendu mpv ; la croix peut être interceptée pour sauvegarder
  et armer le watchdog avant masquage.
- mpv, render API (`render.h`) : callback de mise à jour à
  désenregistrer avant libération, contexte de rendu à libérer
  avec le contexte OpenGL courant, avant destruction du handle.

## Protocole retenu

### Identité en faisceau, handle tenu

L'identité d'un processus Pandia n'est jamais un PID seul ni
un nom seul, mais le faisceau :

- PID ;
- heure de création FILETIME (`GetProcessTimes`) ;
- chemin complet de l'exécutable
  (`QueryFullProcessImageNameW`), normalisé (préfixes `\\?\`,
  casse, segments `.`/`..`) ;
- identité du fichier exe quand lisible (volume + index,
  `GetFileInformationByHandle`) : reconnaît le même fichier
  derrière deux chemins, sans jamais faire échouer une
  identité dont le chemin concorde (exe remplacé sous un
  processus vivant) ;
- SID de l'utilisateur (jeton du processus) ;
- session Windows (`ProcessIdToSessionId`).

Le parent transmet son identité à l'assistant en arguments
supplémentaires après les arguments historiques
`--self-update <pid> <repo> <cible>` ; un assistant ancien les
ignore, un parent ancien ne les envoie pas et l'assistant
relit alors l'identité sur le handle. Dans tous les cas,
l'assistant **ouvre le handle du parent avant le handshake**,
exige la concordance en faisceau complet quand l'identité est
transmise, tient le handle pendant toute l'attente, revérifie
l'identité **sur ce handle** juste avant de terminer, termine
par `TerminateProcess(handle)` et prouve la sortie par
`WaitForSingleObject` borné. Identité divergente à
l'ouverture = le parent visé est déjà parti et le PID a été
réutilisé : le nouveau propriétaire n'est jamais touché.
Ouverture refusée = invérifiable : attente sans jamais tirer,
abandon borné.

FFI Win32 directe, aucune dépendance ajoutée (kernel32,
advapi32, psapi, user32), dans le même esprit que le
chargement manuel de libmpv. Hors Windows, la logique pure
reste testée et les fonctions système répondent
« invérifiable » plutôt qu'un faux positif.

### Fermeture graduée

- **Croix du lecteur** : reprise sauvegardée, callback mpv
  neutralisé puis coupé, watchdog armé à 4 s, fenêtre masquée.
  Sortie normale si tout va bien ; sinon le processus se
  termine lui-même par `TerminateProcess` sur soi, sans passer
  par le détachement de DLL coincé. Pendant l'écran de
  chargement de mise à jour, la croix est refusée, comme dans
  la fenêtre assistant.
- **Mise à jour, côté lecteur** : reprise sauvegardée au clic,
  overlay panda dès le clic (0.4.6 inchangée), sur handshake
  vérifié : masquage, `quit_event_loop`, watchdog armé à 3 s,
  terminaison directe si la boucle est injoignable. Plus aucun
  `exit(0)` de filet.
- **Mise à jour, côté assistant** : handle tenu avant
  handshake, grâce courte de 6 s (le watchdog du lecteur a eu
  sa chance), puis terminaison forcée sur le handle, identité
  revérifiée, attente de sortie 5 s, abandon à 15 s dans tous
  les cas. Fini l'abandon à 60 s et la tentative unique
  PowerShell/`tasklist` : plus aucun `tasklist` ni `taskkill`
  dans le protocole.
- **Handshake vérifié** : le PID écrit par l'assistant doit
  désigner la copie temporaire lancée, même utilisateur, même
  session, identité relue sur handle. Un fichier périmé ou un
  PID réutilisé ne déclenche jamais la fermeture du lecteur.
- **Sortie finale** : après la boucle, sauvegarde, destruction
  mpv explicite, watchdog à 5 s si la sortie normale coince
  ensuite dans le détachement des DLL.

### Teardown mpv

Callback de nouvelle image coupé dès la fermeture décidée
(drapeau `SHUTTING_DOWN` côté interface, désenregistrement
libmpv au teardown). Contexte de rendu libéré uniquement en
`RenderingTeardown`, contexte OpenGL courant, callback coupé
d'abord, pointeur remis à nul pour une éventuelle
réapparition de la fenêtre. Si le teardown GL n'a pas eu lieu,
`Drop` ne libère pas hors contexte et ne détruit pas mpv sous
un contexte de rendu vivant : fuite volontaire, le processus
sort et le watchdog borne la sortie. Sans contexte de rendu
(miniatures, teardown passé), destruction normale.

### Anciennes instances et détenteurs de DLL

Avant le tirage, avant le remplacement et avant toute relance
(nouvelle ou ancienne version), énumération des processus qui
exécutent **le même fichier exe** que la cible ou qui ont
chargé **une DLL Pandia** (`libmpv-2.dll` voisine de la cible
ou de `rust/`), assistant et parent exclus :

- même SID, même session : fermeture douce `WM_CLOSE` aux
  fenêtres du processus, grâce 3 s, puis forcée vérifiée sur
  handle, sortie prouvée, ré-énumération de contrôle, bornée
  à 3 passages ;
- autre SID ou autre session : **jamais tué**. Avant tirage et
  avant remplacement, bloqueur : abandon propre, journal,
  ancienne version relancée dans notre session. Avant relance
  de l'ancienne version, seulement journalisé : cette instance
  préexistait dans son autre session, restaurer la nôtre
  n'est pas un doublon ;
- Pandia-like illisible (ouverture refusée, identité
  incomplète, modules illisibles) : bloqueur invérifiable dans
  tous les cas, abandon propre avant tout remplacement. Un
  processus système illisible au nom sans rapport est ignoré :
  sans cela, aucun remplacement ne serait jamais possible.
  Limite assumée : un exécutable renommé, d'un autre
  utilisateur, tenant la DLL sans nom Pandia-like et illisible
  sans privilège, n'est pas détectable ; le swap par renommage
  et l'abandon propre bornent alors le risque.

### Instance unique

Mutex `Local\Pandia.Player.SingleInstance.v1`, tenu pendant
toute la vie du lecteur, libéré par Windows à la sortie même
forcée. L'assistant ne le prend jamais. Un second lancement
transmet le film demandé au lecteur déjà ouvert (fichier de
demande dans le temporaire de l'utilisateur, relevé sur le
tick de 250 ms, jamais pendant l'écran de chargement) et sort
proprement, sans fenêtre doublon ni accès concurrent au store.
Mutex invérifiable : le lecteur démarre quand même, journalisé,
plutôt que de bloquer l'utilisateur. Autre session : mutex
`Local\` distinct, chaque session a son lecteur, cohérent avec
la règle « autre session jamais tuée ».

### Swap par renommage et relance sans doublon

Remplacement : nouveau exe copié en `.new` dans le même
dossier, ancien renommé en `.previous` (la sauvegarde de
rollback est l'ancien fichier lui-même), `.new` renommé sur le
nom cible ; tout échec remet l'ancien en place par renommage
inverse. Plus de suppression de l'exe en place. Rollback
exe + DLL, manifeste d'état, verrou anti double mise à jour et
journal inchangés.

Relance : fermeture graduée des autres instances d'abord
(ci-dessus), puis preuve par identité — handle enfant
(`try_wait`) quand il existe, sinon énumération par fichier
exe + SID + session sur handle tenu, jamais par nom d'image.
Preuve prête : nonce, PID **nouveau** exactement celui lancé,
identité exe/utilisateur/session revérifiée sur handle tenu
pendant la survie de 2 s après preuve, libmpv comme avant.
Processus de relance défaillant terminé seulement si son
identité prouve la cible, même utilisateur, même session,
sortie vérifiée, avant rollback.

### Commandes externes bornées

Toutes les commandes critiques sont bornées, sorties lues par
threads pour ne pas bloquer sur un tube plein, entrée coupée,
`GIT_TERMINAL_PROMPT=0`, aucune console : vérification git
30 s (fetch 20 s), tirage 180 s, compilation 30 min (borne
généreuse pour HDD modeste, mais une borne : rollback ensuite),
schtasks et PowerShell WMI 30/20 s. Limite assumée : tuer
l'enfant direct d'une commande expirée peut laisser ses
petits-enfants (rustc sous cargo) survivre un moment dans le
staging, jamais dans le dossier installé.

### Ce qui ne change pas

Écran de chargement panda 0.4.6 (overlay dès le clic, fenêtre
assistant avant handshake, carte et couleurs Pandia sans noir,
progression réelle monotone, gel en rollback), hors Job
Object, handshake, staging séparé, rollback exe + DLL, preuve
prête, journal `%TEMP%\pandia-update.log`, aucune console
noire en release, design et fonctions du lecteur.

## Tests

Automatisés, côté Linux (`cargo check --all-targets`,
`cargo test`) :

- normalisation des chemins Windows (`\\?\`, UNC, casse,
  segments `.`/`..`, racine jamais franchie) ;
- même exe par chemin ou par identité de fichier, même nom
  autre dossier refusé ;
- identité en faisceau complet : PID réutilisé (création
  différente), autre SID, autre session, autre copie refusés ;
  exe remplacé au même chemin accepté ;
- classification autre utilisateur/session jamais fermable ;
- nom Pandia-like : bloqueur si illisible, jamais une preuve ;
- identité transmise par arguments, aller-retour, faisceau
  incomplet et SID absurde refusés ;
- demande d'ouverture du second lancement, aller-retour ;
- décision d'attente du parent : grâce 6 s, tir unique,
  abandon 15 s ;
- intégration : arguments historiques + identité, assistant
  ancien qui ignore, PID réutilisé jamais confondu.

Vérification croisée Windows : `cargo check --all-targets
--target x86_64-pc-windows-gnu` quand la cible est disponible,
pour compiler le FFI Win32. Elle ne prouve pas le comportement
sous Windows : seul le test chez Redouane le prouve.

À prouver chez Redouane, une étape à la fois, journal à
l'appui :

1. Croix pendant un film : fenêtre fermée, aucun processus
   Pandia restant dans le Gestionnaire des tâches, reprise
   retrouvée à la réouverture.
2. Double lancement : second double-clic sur un film, le
   lecteur déjà ouvert joue le nouveau film, une seule fenêtre.
3. Clic Mettre à jour : overlay panda, fenêtre assistant,
   fermeture, compilation, réouverture en nouvelle version,
   pourcentage jusqu'à 100 %, aucune console noire, journal
   sans abandon.
4. Ancienne instance oubliée : laisser un Pandia ouvert,
   lancer la mise à jour depuis un autre exemplaire, vérifier
   au journal la fermeture graduée vérifiée avant tirage.
5. Mise à jour suivante depuis la 0.4.7 : c'est elle qui
   prouve le protocole complet des deux côtés.

## Transition honnête

La première installation de la 0.4.7 sera pilotée par
l'assistant de la version précédente, qui ne connaît ni
l'identité transmise (il ignore les arguments
supplémentaires), ni l'énumération, ni le handle tenu : son
ancien protocole s'applique une dernière fois, avec ses
grâces et son abandon possibles. Le lecteur 0.4.7, lui, a déjà
son watchdog et son instance unique dès ce premier lancement.
Le protocole complet — identité en faisceau, handle avant
handshake, énumération avant tirage et avant remplacement,
relance prouvée par identité — ne s'applique qu'à partir de la
mise à jour **suivante**, quand le lecteur et l'assistant sont
tous deux en 0.4.7 ou plus. Si la première tentative échoue
comme avant, recliquer : la deuxième a historiquement réussi,
et le journal dira exactement où l'ancien protocole s'est
arrêté.

## Relecture IA

Relecture du code critique par deux IA gratuites différentes
(Gemini et Groq, 16 décembre 2026). Points retenus et corrigés :
identité du processus relancé capturée au lancement et exigée
pour toute terminaison ultérieure (un PID réutilisé par un
exemplaire relancé manuellement n'est jamais tué, un PID de
preuve inconnu n'est jamais terminé à l'aveugle), identité
relue d'un parent ancien validée contre la cible et
l'utilisateur/session avant tout tir, garde RAII sur les
handles d'énumération, ouverture en deux temps (lecture et
identité d'abord, droit de terminaison ensuite, identité
revérifiée). Points écartés après vérification : les courses
PID alléguées entre revérification et `TerminateProcess` ne
peuvent pas atteindre un processus réutilisateur, le tir porte
sur le handle tenu et l'identité complète (FILETIME, SID,
session) est relue sur ce handle juste avant.

## Risques restants

- FFI Win32 non exécuté sous Windows tant que Redouane n'a pas
  testé : signatures relues et compilées en cible Windows si
  disponible, comportement réel à prouver chez lui.
- `WM_CLOSE` envoyé à un PID dont le processus vient de sortir
  et dont le numéro serait réutilisé dans la même fraction de
  seconde : identité revérifiée sur handle et vie contrôlée
  juste avant l'envoi, risque résiduel négligeable mais non
  nul ; la terminaison forcée, elle, ne tire que sur handle.
- Processus protégé ou élevé tenant l'exe/la DLL sous le même
  utilisateur : invérifiable, abandon propre, l'utilisateur
  ferme à la main puis reclique.
- Compilation expirée à 30 min : rollback, petits-enfants de
  cargo possibles un moment dans le staging.
