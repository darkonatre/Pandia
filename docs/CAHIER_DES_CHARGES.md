# Cahier des charges — Pandia

Dernière mise à jour : 15 décembre 2026

Ce document rassemble les exigences du produit Pandia : vision, fonctions,
design, performances, architecture et méthode de travail. Il synthétise le
[cahier des charges premium Rust](cahier-des-charges-premium-rust.txt), le
[brief design](design-brief.md), les
[principes de code épuré](principes-code-epure.md) et les décisions prises
pendant le développement, racontées dans
[`ETAT_PROJET.md`](../ETAT_PROJET.md).

---

## 1. Vision

Pandia n'est pas simplement un lecteur vidéo fonctionnel. C'est un logiciel
**élégant, moderne, extrêmement fluide, intuitif et agréable au quotidien**,
avec une philosophie de conception et une qualité d'expérience proches des
applications Apple TV et macOS, adaptées à Windows.

- Donner l'impression d'un véritable produit professionnel, soigneusement
  conçu, pas d'une application classique aux composants standards.
- Être compréhensible par n'importe quel utilisateur, même quelqu'un qui ne
  connaît rien à l'informatique.
- Préférer une application parfaitement optimisée avec peu de fonctions
  superflues à une application surchargée.
- Rester **juste un lecteur média** : simple, propre, sans usine à gaz.
- Design original pour Pandia, jamais une copie exacte d'Apple ni d'un
  autre lecteur. Une bonne idée trouvée ailleurs est refaite en Rust.

## 2. Architecture technique

Architecture actuelle, décidée après prototype comparé :

- **Rust** : langage principal et logique de l'application. Toujours en
  Rust pour Pandia.
- **Slint** : interface graphique native et personnalisable, rendue par le
  GPU, sans navigateur embarqué.
- **libmpv** : moteur de lecture multimédia, intégré par sa Render API
  OpenGL — la vidéo est dessinée dans la fenêtre, l'interface translucide
  se compose proprement par-dessus, décodage matériel conservé.
- Stockage local léger pour réglages, favoris, reprises et cache
  d'affiches ; aucune base lourde sans justification.

Exigences :

- Éviter toute technologie qui embarque inutilement un navigateur complet
  ou augmente excessivement la consommation mémoire.
- Ne jamais sacrifier la qualité de lecture vidéo pour améliorer
  artificiellement l'interface.
- Aucune dépendance nouvelle sans justification forte ; réutiliser la
  bibliothèque standard quand elle suffit.
- Un fichier, un rôle clair : logique pure testable, bibliothèque, moteur,
  mise à jour, interface. Pas de fichier fourre-tout.
- Code épuré sans accumulation : remplacer plutôt qu'empiler, zéro code
  mort, zéro doublon, signaler ce qui est supprimé.
- La version Python historique reste dans le dépôt comme secours et
  référence ; elle ne reçoit plus les nouvelles fonctions.

## 3. Fonctions de lecture

- Lire les formats vidéo courants, notamment **MKV et MP4**, en 720p,
  1080p et 4K, avec image et son.
- Conserver les capacités libmpv : AV1, HEVC, EAC3, pistes audio multiples,
  sous-titres intégrés, décodage matériel, lecture fluide, plein écran.
- Ouvrir un film simplement, depuis le lecteur ou la bibliothèque.
- Contrôles évidents et lisibles, même sur un écran de 24 pouces :
  - progression glissable avec temps exact ;
  - temps écoulé à gauche de la barre, durée totale à droite ;
  - recul et avance de **10 secondes**, arc lisible autour du chiffre,
    animation à l'appui ;
  - play/pause ;
  - barre de volume permanente à glisser, en plus de la molette, pour les
    personnes qui ne connaissent pas la molette ;
  - plein écran.
- **Clic gauche** sur la vidéo : play/pause. **Double-clic** : plein
  écran. **Molette** : volume. Raccourcis clavier évidents.
- Menus **Audio** et **sous-titres** séparés, jamais de doublon entre deux
  boutons qui font la même chose.
- Pistes affichées **par langue d'abord** : « Français · Dolby Digital
  5.1 », « Français · Forcé », « Arabe · SDH ». Jamais de libellé technique
  type « Full SRT ».
- Sous-titres désactivables proprement.
- Vitesse complète et visible en entier : 0,5×, 0,75×, Normale, 1,25×,
  1,5×, 2×.
- **Reprise de lecture** à la position précédente.
- Aucun bouton inutile : pas de précédent/suivant sans playlist visible,
  pas d'image dans l'image ni de playlist décoratives.

## 4. Bibliothèque et affiches

- Barre latérale réduite à l'essentiel : **En cours, Bibliothèque,
  Favoris**.
- Bibliothèque en **grille d'affiches cliquables** : un clic lance le film.
- **Dossier de films choisissable** par l'utilisateur, choix gardé dans les
  réglages, pour rediriger la bibliothèque vers l'endroit où chacun range
  ses films, sur SSD ou HDD.
- Scan léger, hors du fil d'interface, borné, métadonnées seulement,
  aucun chargement bloquant au démarrage.
- **Favoris** avec cœur.
- Titre nettoyé automatiquement : le nom de fichier technique devient un
  titre propre avec année, par exemple **Clayface 2026**. Pendant la
  lecture, en haut à gauche : affiche, titre, dessous année et durée.
  **Pas de genre** affiché.
- Affiches cherchées **localement d'abord** : image du même nom que le
  film, puis `poster`, `cover` ou `folder` dans le dossier, et affiche
  intégrée MKV/MP4 par parseurs Rust légers et bornés ; cache local.
- **Cascade d'affiches automatique, zéro compte, zéro clé, zéro
  serveur** (décision du 15-16 décembre 2026) : l'utilisateur ne crée
  aucun compte, aucune clé personnelle du développeur ne doit être un
  point de rupture, Pandia open source doit vivre sans son auteur.
  Ordre : locale, intégrée, TVmaze (séries), AniList (anime), Wikipedia
  stricte titre + année (films), micro-moteur d'images caché et
  invisible en renfort désactivable, image extraite du film en secours
  hors-ligne. Seuls le titre propre et l'année quittent la machine,
  jamais le chemin du fichier ; hors-ligne jamais bloquant.
- Affiche toujours **entière, jamais zoomée ni coupée**, logos et
  bannières paysage rejetés ; jamais une mauvaise affiche plutôt que
  l'image du film ou le panda.
- Ne jamais imposer Pandia comme lecteur par défaut de Windows ; seulement
  avec l'accord explicite de l'utilisateur via les réglages Windows.

## 5. Design

Direction artistique inspirée d'Apple TV, des applications natives macOS et,
quand c'est pertinent, de Fluent Design sous Windows 11.

- Petit **panda mignon** comme logo et mascotte : panda assis tenant un
  bouton lecture corail, formes rondes et épurées. Icône panda sur
  l'exécutable, la fenêtre et le raccourci bureau.
- Interface sombre élégante et cinématographique, vidéo plein cadre.
- Entrée directe dans le lecteur : fond noir et panda sans vidéo, **pas
  d'écran d'accueil à tuiles imposé**.
- Pilule de contrôles flottante translucide en bas, barre supérieure
  discrète, barre latérale translucide.
- Transparence subtile quand elle apporte quelque chose, mais **aucun flou
  temps réel coûteux sur la vidéo** : panneaux sombres translucides denses,
  bordure claire faible, accent bleu.
- Coins arrondis cohérents, typographie moderne et parfaitement lisible,
  espacements généreux, hiérarchie visuelle claire.
- Affiches de films mises en valeur.
- Aucun élément décoratif inutile, aucun doublon de menu ou de fonction.
- Barres masquées automatiquement pendant la lecture après environ
  1,8 seconde, pour ne laisser que le film ; réapparition immédiate au
  mouvement de souris ; jamais masquées en pause ni menu ouvert ;
  éléments masqués non cliquables.
- Thème noir ou blanc au choix à terme, sans perdre de fonctionnalités.
- Références visuelles conservées dans [`design/`](design/README.md) :
  image Nano Banana du design voulu, Liquid Glass léger, contrôleur façon
  IINA, logo choisi.

## 6. Animations et fluidité

Priorité absolue.

- Transitions rapides et naturelles entre les vues.
- Animations de survol discrètes, effets subtils à l'ouverture des menus,
  transitions élégantes à l'ouverture d'un film.
- Navigation sans saccades, interface réactive à chaque interaction.
- Durées courtes, environ **120 à 220 ms**, jamais lentes, interruptibles.
- Animer seulement la position et l'opacité ; aucun flou animé, aucune
  boucle continue.
- Objectif : expérience visuellement fluide à 60 images par seconde, et
  davantage quand le matériel le permet.
- Les animations ne doivent jamais ralentir la navigation ; un mode
  machine modeste doit pouvoir les raccourcir ou les désactiver.

## 7. Performances et ressources

Pandia doit fonctionner correctement sur une grande variété d'ordinateurs
Windows, y compris les portables modestes : cible Windows 10/11 64 bits dès
4 Go de RAM et GPU intégré, décodage matériel si disponible, repli logiciel
propre sinon.

Optimiser :

- le temps de démarrage ;
- la consommation de RAM au repos et en lecture ;
- l'utilisation du processeur et de la carte graphique ;
- le chargement des affiches et le cache des images ;
- la gestion des tâches en arrière-plan ;
- la réactivité générale de l'interface.

Exigences :

- Caches vidéo et images **bornés** ; miniatures réduites et chargement
  paresseux.
- Aucun traitement bloquant sur le fil graphique ; scan et décodage
  d'affiches hors interface.
- Zéro copie vidéo inutile entre libmpv et l'interface ; aucun redessin
  permanent de l'interface pendant le film.
- **Mesurer réellement** : RAM au repos, en 1080p et en 4K, démarrage
  froid, images perdues, processeur et carte graphique, stabilité longue.
  Ne jamais promettre sans mesure.
- Référence mesurée : en lecture MKV 1080p, prototype Rust 246 Mo contre
  228 Mo pour Python ; objectif durable, descendre et rester bas sans
  perdre la fluidité.

## 8. Mise à jour et installation

- Bouton **Mettre à jour** visible, avec la **version exacte** affichée à
  côté.
- Après mise à jour réussie, Pandia se **redémarre tout seul**.
- Garde-fous : refus si le code local est modifié, récupération en avance
  rapide seulement, jamais de fusion surprise, compilation séparée de
  l'exécutable en cours, sauvegarde de l'ancien, restauration et relance
  de l'ancienne version en cas d'échec, journal complet.
- L'assistant de mise à jour doit survivre à la fermeture de Pandia, y
  compris quand Pandia est lancé par Cargo pendant le développement :
  création hors du groupe de processus, preuve de vie avant fermeture,
  relance vérifiée avant de déclarer le succès.
- Installation comme un vrai logiciel : dossier propre dans les programmes
  de l'utilisateur, raccourci bureau avec icône panda, aucun droit
  administrateur exigé.
- Distribution future : vrai installeur, sans demander aux utilisateurs de
  compiler le code ni de récupérer un dépôt Git.

## 9. Vie privée et sécurité

- **Local d'abord** : aucune vidéo envoyée sur Internet, aucune
  télémétrie, aucun démarrage automatique avec Windows sans demande
  explicite. Seule exception : la cascade d'affiches n'envoie que le
  titre propre et l'année, avec renfort par moteur d'images
  désactivable.
- Aucun secret, mot de passe, jeton, DLL ou exécutable compilé dans le
  dépôt Git.
- Autorisation explicite avant : suppression de fichiers importants,
  publication de code, envoi de messages ou documents, achat, opération
  financière, modification importante du système, action irréversible.
- Ne rien supprimer ni réorganiser dans le dossier de développement de
  l'utilisateur sans validation, une étape à la fois.

## 10. Méthode de travail

- L'utilisateur décide du cap produit et valide à l'écran ; il n'a pas à
  devenir développeur.
- Explications simples et concrètes, lentement, **une seule étape à la
  fois**, toutes les étapes dites sans en sauter aucune, validation avant
  l'étape suivante.
- Avant toute modification importante : analyser le projet, identifier les
  fonctions existantes et les faiblesses, évaluer bénéfices et risques,
  proposer un plan progressif. Aucune décision technique irréversible sans
  expliquer avantages, inconvénients et conséquences.
- **Battle royale des IA** : même question aux IA disponibles, sans API
  payante ; comparaison des accords et désaccords ; choix de la
  meilleure solution ; code écrit en Rust ; relecture croisée du code
  par les autres IA ; corrections ; présentation ; push seulement après
  accord ; test réel chez l'utilisateur. Conseil gratuit branché et
  testé le 15 décembre 2026, 8 voies : Gemini, Groq, NVIDIA NIM,
  OpenRouter modèles `:free` uniquement, Cloudflare Workers AI, Cohere
  en essai, Z.AI modèles Flash gratuits uniquement, Kilo sans clé
  (questions publiques seulement). Aucune carte bancaire : une limite
  gratuite atteinte bloque, elle ne facture rien ; aucun paiement sans
  accord explicite. Écartés car payants, fermés ou cassés : SambaNova
  (HTTP 402 vérifié), Cerebras, API Mistral, GitHub Models,
  Hugging Face.
- Quand une chaîne bloque : arrêter de tourner en rond, expliquer le
  problème aux autres IA, captures et journaux à l'appui, chercher aussi
  sur Internet, GitHub, Reddit et Stack Overflow si nécessaire.
- GitHub comme stockage principal des versions : travail directement sur
  `main`, une seule copie locale, remplacer l'ancien code, tester,
  présenter, attendre l'autorisation explicite avant publication.
- [`ETAT_PROJET.md`](../ETAT_PROJET.md) est la mémoire du projet de A à Z :
  à relire à chaque reprise et à remplir à chaque nouvelle mise à jour.
- Ne jamais déclarer une fonction terminée avant un test réel ; distinguer
  préparé, testé côté développement, et marche réellement chez
  l'utilisateur.

## 11. Qualité finale attendue

Pandia doit être :

- élégant ;
- minimaliste ;
- premium ;
- rapide au démarrage ;
- fluide dans toutes les interactions ;
- stable ;
- peu gourmand en ressources ;
- facile à comprendre ;
- agréable à utiliser quotidiennement.

La priorité est la qualité finale de Pandia, pas le choix d'un langage à la
mode.
