# Cahier des charges — Design macOS de Pandia

Date : 16 décembre 2026. Version de départ : Pandia 0.4.7 validée chez Redouane.
Phase actuelle : réflexion collective et plan. Aucun code modifié dans cette phase.

## 1. Règle absolue

Pandia ne change pas d'univers. On emprunte à macOS uniquement son langage
géométrique et ses finitions :

- arrondis et rayons de bordure ;
- formes des fenêtres, panneaux, menus, boutons et barre latérale ;
- contours et délimitations ;
- proportions et espacements ;
- ombres, profondeur et superpositions ;
- animations de transition, ouverture et fermeture ;
- typographie et icônes en esprit macOS (correction de Redouane du
  16 décembre 2026 : elles peuvent être changées).

Strictement intacts :

- palette de couleurs, fonds et dégradés Pandia
  (bleu nuit `#1d2a42`, carte `#101826`, accent `#3b9bff`) ;
- identité visuelle générale, panda, signatures Pandia
  (pilule Mettre à jour capsule, bouton Ouvrir capsule, pilule vidéo).

Ne pas refaire l'application. Ne pas réinterpréter son design.
Faire évoluer ses formes et ses finitions, une étape testable à la fois.

## 2. Référence étudiée

Dépôt public `ceorkm/macos-design-skill`, étudié le 16 décembre 2026.
Licence : MIT, utilisation libre dans nos projets.
Contenu : système de design macOS (layout, références visuelles,
interactions), valeurs exactes : rayons fenêtre 10 px, carte 8 px,
bouton et champ 6 px ; grille d'espacement 8 px ; animations
150 ms rapide, 250 ms normal, ease-out ; ombres en couches avec
contour fin 0,5 px ; vibrancy par flou.

Ce qu'on en retient pour Pandia : les rayons comme repères (pas comme
ordres), la grille 8 px interne, les durées d'animation, le contour fin
plutôt que la bordure lourde.

Ce qu'on n'en retient pas : ses couleurs, sa typographie SF Pro
(non redistribuable dans une application Windows open source),
la vibrancy/flou acrylique (coûteux au-dessus de la vidéo libmpv),
les feux tricolores, la barre de menus macOS, la densité macOS
(cibles trop petites pour un lecteur vidéo, pilule déjà jugée trop
petite et illisible en 0.2.6).

## 3. Équipe multi-IA et rôles

Muse est chef d'orchestre : distribution, confrontation, arbitrage,
contrôle qualité, validation avant intégration. Aucune IA ne décide
seule de l'architecture ou de l'identité visuelle.

Rôles attribués selon les capacités réelles testées les 15 et
16 décembre 2026 (conseil gratuit, aucune carte, limites qui bloquent
sans facturer) :

| IA | Rôle | Justification réelle |
|---|---|---|
| Gemini | Architecture et design system | Lit images et fichiers, relectures fiables, architecte du conseil |
| Groq (GPT-OSS 120B) | Critique tranchante, audit indépendant | Réponses rapides et directes, bonnes relectures croisées |
| OpenRouter (modèles `:free`) | Proportions, deuxième avis | Utile en confrontation, à filtrer |
| Cohere (Command A+) | Lisibilité et accessibilité | Bon sens usage, limites d'essai connues |
| Kilo (sans clé) | Avocat du diable | Questions publiques seulement, jamais de données privées |
| NVIDIA NIM | Rendu et performance Slint | Bon technique, timeouts fréquents à gérer |
| Z.AI (Flash gratuits) | Checklist réversible | Réponses parfois faibles, jamais seul décideur |
| Cloudflare Workers AI | Renfort et contrôles ciblés | Petit modèle, 10 000 Neurons gratuits par jour |

SambaNova exclue : paiement requis vérifié, jamais réutilisée.
Frontend Slint et backend Rust restent codés et intégrés par Muse,
relus par le conseil, testés chez Redouane. Aucune IA ne modifie les
mêmes fichiers en parallèle sans coordination.

Méthode : réflexion collective, planification, développement progressif,
contrôle qualité ciblé, validation finale chez Redouane. Un audit
initial, des contrôles ciblés, une vérification finale. Pas d'audits
identiques répétés.

## 4. Réflexion collective du 16 décembre 2026

Consultation réelle des 7 voies joignables ce soir-là, gratuit
uniquement, aucune donnée privée. Les 7 ont fini par répondre
(après retries documentés : Gemini 503 puis modèle de repli,
NVIDIA timeouts puis modèle de repli, Z.AI 429 puis modèle de repli).

Convergences fortes :

- Ne pas densifier : garder sidebar 208, barre supérieure 64,
  pilule vidéo 92, seek 52, items et boutons 40, disque 44.
  La densité macOS (barre 52, pilule 72, items 32 à 36) est écartée :
  cibles trop petites, contraire au retour réel de Redouane.
- Rayons, voie médiane : item sidebar et menus r9 vers r8 ;
  cartes affiches et miniature r14 vers r12 ; boutons 40 r12 vers
  r10 en test ; carte de mise à jour r28 vers r16 à r20 ;
  pilule Mettre à jour et bouton Ouvrir gardés en capsule,
  ce sont des signatures Pandia.
- Grille 8 px interne seulement : paddings et marges,
  pas de redimensionnement des conteneurs.
- Fenêtre : laisser Windows gérer ses coins, ne pas forcer un
  rayon maison (snap et maximisé doivent rester natifs).
- Typographie : Inter embarquée (licence OFL), graisses 400, 500,
  600 seulement, repli Segoe UI Variable. SF Pro interdite
  (non redistribuable). Échelle : 11 à 12 px secondaire et temps,
  13 px sidebar, menus et boutons, 15 à 18 px titres,
  20 px héros. Jamais de graisse light sur bleu nuit.
  Chiffres tabulaires pour les temps : besoin unanime, faisabilité
  Slint à vérifier avant de promettre.
- Icônes esprit SF Symbols : grille 20 px dans les boutons 40,
  16 px sidebar, trait 1,5 à 1,75 px, bouts arrondis,
  contour au repos, plein et accent `#3b9bff` à l'état actif,
  décalage optique du Play. Sources légales possibles :
  Lucide, Fluent, Phosphor, ou tracés maison existants affinés.
- Animations : 150 à 180 ms survol, 200 à 250 ms menus, ease-out,
  opacité et translation uniquement.
- Performance Slint : rayon statique et espacements gratuits ;
  ombres à grand flou, clips arrondis sur images et animations de
  rayon ou de taille coûteux, surtout au-dessus de libmpv.
  Ne jamais clipper le viewport vidéo. Préférer un contour 1 px
  semi-transparent aux ombres ; ombre éventuelle réservée à la
  carte de mise à jour, jamais animée.

Désaccords tranchés par Muse :

- Pilule vidéo r20 : clivage réel. Décision : essai r16 seulement,
  défaut r20 conservé, validation visuelle par Redouane.
- Typographie et icônes couplées ou séparées : validation séparée,
  une étape à la fois, rythme de Redouane.
- Format icônes SVG ou PNG pré-rastérisé : à trancher par mesure
  de performance, pas par opinion.
- Réponses écartées : SF Pro et SF Symbols tels quels (faux
  juridiquement), proportions absurdes, icônes invisibles sur
  fond nuit, densification.

## 5. Audit initial ciblé, formes actuelles

État 0.4.7 relevé dans `rust/ui/app.slint` :

- Sidebar 208 px, items 40 px rayon 9, sélection accent translucide.
- Barre supérieure 64 px, affiche 38×52 rayon 6, titre à droite.
- Pilule vidéo 92 px rayon 20, boutons 40 rayon 12, disque 44,
  seek 52 avec arc animé, sliders piste 4 poignée 12.
- Menus lignes 40 rayon 9.
- Cartes bibliothèque 150×210 rayon 14, cœur 38 rond.
- Pilule Mettre à jour 36 rayon 18 capsule, bouton Ouvrir 210×48
  rayon 24 capsule, Passer l'intro 168×44 capsule.
- Carte de mise à jour 520×424 rayon 28, panda détouré en halo rond,
  barre 10 rayon 5, pourcentage au-dessus.
- Miniature survol 176×118 rayon 14, étiquette glissement rayon 8.
- Animations existantes 120 à 200 ms ease-out, masquage barres
  160 ms, déjà proches des durées macOS.
- Typographie système actuelle, graisses 400 à 800, tailles 12 à 34.
- Icônes tracées maison grille 24, trait proportionnel, bouts ronds.

Verdict : Pandia est déjà proche du langage macOS par sa pilule,
sa sidebar translucide et ses capsules. L'écart principal est
l'absence de système : rayons voisins mais non hiérarchisés
(6, 8, 9, 12, 14, 18, 20, 24, 28), typographie non embarquée,
icônes sans grille d'états. Le travail est une harmonisation,
pas une refonte.

## 6. Plan d'action, priorités réversibles

Chaque étape : capture avant/après, test réel chez Redouane,
validation avant la suivante. Retour arrière simple à chaque étape.

0. Jetons centralisés : rayons, espacements et échelle typographique
   dans un seul endroit du fichier Slint. Aucun changement visuel.
   Retour arrière : un seul fichier.
1. Typographie seule : Inter embarquée sous-ensemblée, échelle
   11/13/15 à 18/20, temps tabulaires si Slint le permet,
   sinon solution mesurée. Capture et lisibilité validées.
2. Icônes seules : grille 20/16, trait 1,5 à 1,75, contour au
   repos, plein accent à l'état actif. Capture validée.
   Ne pas coupler avec l'étape 1 avant validation séparée.
3. Espacements internes grille 8, item sidebar et menus r8.
   Quasi gratuit, risque nul.
4. Cartes affiches et miniature r12.
5. Boutons r10 en test, pilule vidéo r16 en essai seulement,
   défaut r20. Validation visuelle par Redouane.
6. Carte de mise à jour r16 à r20, contours 1 px harmonisés,
   ombre éventuelle ici seulement, jamais animée.
7. Animations : survol 150 à 180 ms, menus 200 à 250 ms,
   opacité et translation, une fois les formes verrouillées.
8. Vérification finale globale : lecture vidéo, fluidité,
   RAM, captures, aucune régression, documentation à jour.

Hors plan sauf demande contraire de Redouane : densification macOS,
vibrancy/flou, feux tricolores, barre de menus, SF Pro,
changement de couleurs, fonds, dégradés ou identité.

## 7. Risques

- Lisibilité : densité ou graisses light sur bleu nuit illisibles
  sur Windows. Garde-fou : cibles 40 px minimum, validation capture.
- Performance : ombres floues et clips arrondis au-dessus de libmpv
  peuvent coûter des images. Garde-fou : contour 1 px, mesures,
  test lecture et survol chez Redouane.
- Juridique : SF Pro et SF Symbols non redistribuables.
  Garde-fou : Inter OFL, icônes libres ou maison.
- Poids : police embarquée à sous-ensembler, 2 à 3 graisses.
- Régression : chaque étape réversible, aucune fonction touchée,
  backend Rust et protocole de mise à jour hors périmètre.
- Goût : la pilule et les capsules sont des signatures Pandia,
  tout essai de rayon se valide à l'écran par Redouane.

## 8. Validation

Aucune étape déclarée terminée sans test réel chez Redouane.
Distinguer préparé, testé côté Muse, marche sur son PC.
Documentation `ETAT_PROJET.md` et changelog à jour à chaque version.
Push GitHub uniquement après accord explicite de Redouane.

## 9. Nouvelle directive du 16 décembre 2026 — transformation aboutie

Redouane précise : pas une simple harmonisation, une vraie langue macOS,
par ensembles cohérents, couleurs Pandia strictement identiques,
typographie et icônes modifiables, lisibilité et fonctionnalités
préservées. Aucun code avant validation de ce nouveau plan.

### Dépôt étudié réellement

`ceorkm/macos-design-skill` contient uniquement de la documentation :
README, SKILL.md et trois références (layout, visual-design,
interaction-patterns). Aucun composant React/CSS autonome/Slint/Rust,
aucune icône, police ou asset. README annonce MIT mais aucun fichier
LICENSE formel : utiliser idées et valeurs géométriques, ne pas copier
textes ou snippets. SF Pro et SF Symbols restent interdits.

Réutilisables comme constantes : rayons 4/6/8/10/12, capsule hauteur/2,
espacements 4/6/8/12/16/20/24, hauteurs 28/32/34/44/50, icônes
12/16/20 trait 1,5–2, animations 150/250/300 ms courbes ease-out.
Adaptables en Slint : sidebar source-list, toolbar, boutons, cartes,
popovers/menus r10–12, capsule lecteur, toasts, panneaux glissants,
échelle typographique, icônes monoline originales.
Incompatibles : CSS/React, backdrop-filter saturate, traffic lights,
palette Apple, SF Pro/Symbols, conventions ⌘/Finder/Spotlight.

### Audit Pandia et verrou couleurs

Un seul fichier UI `rust/ui/app.slint`. Verrou sur toute la palette
actuelle, extraction hexadécimale avant/après chaque ensemble, diff
vide exigé. Parties concernées : fenêtre, sidebar, en-tête, accueil,
pilule vidéo, menus, bibliothèque/favoris, écran chargement, toast,
miniature, dépôt, états hover/pressed/focus/sélection, animations,
typographie, icônes. Risques : aucun flou ni ombre animée sur vidéo
libmpv, clips arrondis limités, constantes couplées menus/bibliothèque/
masquage à synchroniser, pilule jamais densifiée.

### Conseil IA réel

5 IA ont répondu : Gemini, Groq, OpenRouter, Cohere, Kilo.
NVIDIA NIM timeout, Z.AI 429, SambaNova exclue paiement, Cloudflare
sans helper. Convergences : ensembles cohérents, couleurs gelées,
grille 8, pas de traffic lights, pilule lisible, pas de blur vidéo,
animations 120–220 ms sans rebond, chiffres tabulaires.
Décisions : Inter libre, icônes SVG libres trait arrondi, rayons
8 lignes/boutons, 10–12 affiches, 12 popovers, 16 surfaces flottantes,
texte minimum 12, cibles 36 minimum et transport inchangé.

### Ensembles de réalisation, validation visuelle à chaque fois

0. Fondation invisible : tokens, inventaire couleurs/icônes, captures.
1. Shell : sidebar source-list + en-tête toolbar + accueil.
2. Bibliothèque/favoris : cartes, cœur, progression, dossier.
3. Pilule lecteur seule : réorganisation interne, même empreinte lisible.
4. Menus/popovers et états complets hover/pressed/focus/sélection.
5. Écran mise à jour et états système, mêmes tokens.
6. Vérification finale : captures, DPI 100/125/150, vidéo claire/sombre,
   checklist fonctionnelle, performance avant/après.

Typographie et icônes intégrées dans la fondation puis validées avec
chaque ensemble, jamais couplées aveuglément à un changement de forme.
Chaque ensemble : capture avant/après, test chez Redouane, validation
avant le suivant, retour arrière simple, push après accord explicite.


## Ensemble 2 réalisé en 0.5.1, validé chez Redouane

Bibliothèque/Favoris : cartes-surface r16, affiches r12 entières en
contain, hover/pressed, cœur vectoriel, progression capsule, bouton
dossier r10 avec icône, grille 176×304, affiche 150×225 ratio 2:3, cœur non-favori révélé au survol, progression 3–97 %. Couleurs gelées, aucune
nouvelle couleur. Validé visuellement par Redouane le 16 déc. 2026
(« c'est très bien on continue »).

## Ensemble 3 réalisé en 0.5.2, en attente validation

Pilule lecteur seule, même empreinte 92 px lisible, jamais densifiée :
jetons pilule, marges grille 16, boutons r10, états hover/pressed
(échelle 0,96, disque play 1,03 au survol), piste progression/volume
épaissie au survol sans géométrie changée, miniature r12, reflet
supérieur fin. Conseil IA réel 5/7 (Groq, OpenRouter, Cohere, Z.AI,
NVIDIA NIM ; Gemini et Kilo sans réponse exploitable). Couleurs
gelées, inventaire hexadécimal avant/après diff vide, aucun flou
vidéo, fonctionnalités intactes, 85 tests verts. Validation visuelle
Redouane avant ensemble 4 menus/états.
