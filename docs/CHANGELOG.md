# Historique de Pandia

Tout le projet a démarré le **14 décembre 2026**. Chaque étape a été installée et testée sous Windows avant de passer à la suivante. Ce fichier garde la trace de tout, depuis le début.

## 0.8.2 barre de rêve poussée, test chez Redouane en attente — 17 décembre 2026, image de référence validée à 12 h 08, push validé à 12 h 36, audit conseil 9,1/10 aucun bloquant

- Test 0.8.1 chez Redouane : accueil satisfaisant, panneau Bibliothèque parfait, barre encore un peu trop petite. Image de référence fournie : barre ~46-48 % de la largeur fenêtre, ~12 % de la hauteur, volume icône + curseur long à gauche, recul / pause grosse / avance au centre, mini-lecteur / sous-titres / infos à droite, temps + progression bleue + durée dessous, fond sombre translucide coins arrondis.
- Appliqué : base 724x104 rayon 18 (k=1,27 à 1920x1080 => 920x132, 47,9 % x 12,2 %), boutons 36, pause 48 glyphe 72, seek glyphes 44, droite glyphes 30, volume curseur 150, progression y70 h26 temps 15. Même barre film/MP3 (droite préc/suiv/infos en musique), épisode suivant bouton conditionnel si épisode existe. Engrenage/plein écran retirés de la barre : menu clic droit / Ctrl+, (Réglages aussi via navigation panneau), plein écran double-clic / F. Accueil/panneau 0.8.1 et mini inchangés, couleurs Pandia md5 identique.
- Compact : plancher d'échelle 0,8 (boutons >= 28,8), barre à largeur disponible sous 756 px, sous 520 px curseur volume et groupe droite retirés temporairement, aucun débordement.
- 88 tests cargo verts, 2 ignorés Windows. Audit conseil tours 1-5 (toutes IA, Manus Lite comprise, Z.AI 429 arrêté transféré) : corrections épisode conditionnel, glyphes, compact plancher 0,8 ; notes finales Gemini 9,5, Kilo 9, Groq 9, Cohere 9, Manus 9, OpenRouter 9, NVIDIA 9 = 9,1/10 aucun bloquant, notes non gonflées, rendu Windows à prouver chez Redouane. **Poussée sur main après validation de Redouane à 12 h 36 (tête précédente 1414f91 vérifiée conforme avant push) ; test chez lui en attente.**

## 0.8.1 correction proportionnelle poussée, test chez Redouane en attente — 17 décembre 2026, validée par Redouane à 10 h 59, push validé à 11 h 47

- Test 0.8.0 chez Redouane (captures 10 h 41) : dimensions exactes IINA trop petites en 1920x1080 à 100 % (accueil 560x440 perdu dans le vide, barre 460x67 noyée, panneau 360 navigation minuscule, bibliothèque 1 colonne). Diagnostic et formules des deux fichiers de Redouane appliqués : physique = logique x S (Windows S = DPI/96, macOS points x backing), px Slint logiques déjà multipliés par S, jamais de double DPI, vidéo libmpv jamais scalée.
- Facteur de design unique k = clamp(min(W/1512, H/568), 1, 1.38) sur la fenêtre logique intérieure réelle, recalculé au resize/plein écran/DPI, mini forcé k=1, fenêtre de mise à jour non scalée, min/preferred constants (aucun cycle). Jetons d'interface seulement (barre, panneau, accueil, réglages, menu, OSD, polices 20/14/13/12/11/9 x k, palier 11 plancher max(12px, 11k)), bordures 1px fixes. **Arbitrage Rx (tour conseil supplémentaire) : aspect Mac 1,54 vs Windows 1,78, Rx et Ry incompatibles en k uniforme ; Rx choisi (barre/panneau/accueil ancrés largeur), borne hauteur 568 = accueil 440 + 128 réservés garantit 568k <= H. À 1920x1080, k = 1,27, barre 584x85 (Rx 30,4 % exact comme IINA), panneau 457, accueil 711x559, police 13 -> 16,5 ; l'ancien min(W/1512, H/982) = 1,10 cassait Rx de 13 %.** À 1512x982 et en dessous k=1, identité 0.8.0 ; plafond 1,38 dès 2560x1440 (barre 635x92).
- Navigation panneau refondue : cellules 62/102/62/62/84/68, libellé 11k jamais sous 11 (fini 8,58), icône 14k, hauteur 52k. Bibliothèque grille flexible : disponible = panneau moins padding réel, espacement 16k, carte cible 140k, 2 colonnes dès 360k (carte 152k, affiche 2:3), 3 en docké élargi, internes en ratios. Panneau largeur stockée en base 300-500 rendue x k, drag divisé par k, poignée zone 12k. Menu/OSD mini 72 bornés sans coordonnée négative.
- Fonctions, Échap, animations IINA, couleurs Pandia (md5 ensemble hex db6487ae identique), panda détouré inchangés. 88 tests cargo verts (62+3+23, nouveau test échelle/bibliothèque), 2 ignorés Windows, 0 warning. **Audit conseil tours 1-4 (toutes IA, Manus Lite comprise, Z.AI 429 transféré NVIDIA) : 8,97/10 aucun bloquant réel nommé, porte 9 strictement manquée d'un cheveu (Cohere 8 sans défaut précis, rendu Windows non prouvé), notes non gonflées. Non poussée : accord explicite de Redouane avant push (tête attendue 25c3a97).**

## 0.8.0 dimensions exactes IINA (poussée, test chez Redouane en attente) — 17 décembre 2026, validée par Redouane à 10 h 12 après re-audit conseil 9,3/10 aucun bloquant

- Redouane exige les mêmes dimensions exactes partout, police comprise (0.7.9 testée/validée chez lui, test 6 Animations prouvé). Barre exacte 460×67 remplace le confort 635×92 validé avant : nouveau choix explicite. Relevé sourcé code public IINA et tableau avant/après dans `docs/REFONTE_VISUELLE_IINA.md` section 0.8.0.
- Appliqué : titre fin 40, panneau 360 (réglages 600), navigation 52/icône 14/libellé 11 cellules explicites, playlist 30/chapitres 40, réglages lignes 40/rayon 12/en-têtes 14, polices système 20/14/13/12/11/9, OSD rayon 16 texte 20, mini temps 9. Écarts honnêtes : menus implicites macOS, bibliothèque grille, pochette grande voulue, pas fenêtre séparée, switch mini implicite 32×20 assumé, SF Pro interdite (famille Windows, tailles/graisses exactes).
- Audit conseil : Groq 7, Cohere 7, Gemini plafonné Windows (défaut temps ≥1 h corrigé réserve 58, nav 360 corrigée), OpenRouter sans note, Z.AI 429 transféré Manus. Notes faibles surtout inventions contraires au brief exactitude ; porte 9 non atteinte honnêtement, rendu Windows à prouver. 87 tests verts, couleurs md5 identique. **Non poussée : accord explicite avant push (tête attendue eb3b54c).**
- Re-audit à fond exigé par Redouane à 10 h 05 (toutes IA incl. Manus 2.0 Lite, rôles distincts, transferts quota) : tour 1 Gemini 7,5, Manus 7,8, Cohere 7, Groq 6,3, OpenRouter 5, Kilo 6 après NVIDIA timeout (contresens filtrés) ; défauts réels convergents polices hors échelle + poignée panneau absente + DPI. Corrections appliquées : polices uniquement 20/14/13/12/11/9 graisses 400-700, poignée panneau 4 px ew-resize clamp 300-500 défaut 360 session, DPI prouvé par doc Slint px logiques scalés au DPR. Tour 2 : Gemini 9, Groq 9, Cohere 9, Manus Lite 9, OpenRouter 10 et Kilo 10 généreux signalés (Z.AI 429 transféré) = 9,3/10, 9,0 même 10 plafonnés à 9, aucun bloquant. 87 tests verts, couleurs md5 db6487ae identique. **Non poussée : accord explicite avant push (tête eb3b54c), rendu Windows à confirmer par capture.**

---

 — Lecteur unique film + musique (poussée après validation de Redouane à 05 h 59, test en attente)

- Périmètre de Redouane le 17 décembre 2026 à 05 h 27, après test 0.7.8 chez lui (accueil épuré, animations et Échap validés) et capture 05 h 25 : la pilule volume 100 % de la coque musique recouvrait les boutons.
- Un seul lecteur : MP3/audio = même écran que le film. Pochette grande au centre à la place de l'image (intégrée/locale, panda détouré sinon ; bascule pochette du menu conservée, masquée = panda détouré plus petit au centre), titre/artiste dans le titre fin commun, même barre confort du bas (volume permanent à gauche, un seul % ; recul −10/lecture/avance +10 au centre ; précédent/suivant playlist + engrenage à droite à la place du plein écran ; progression fine et temps), panneaux dockés avec pochette recentrée dans la zone libre, Échap hiérarchique sans jamais couper la lecture, animations IINA 250/240/300/200/500 inchangées.
- Supprimé, pas masqué : coque musique séparée de la grande fenêtre, pilule volume recouvrante, propriété et niveau Échap associés, doublon livre+liste du titre fin. Mini compact commun film+musique conservé (P) : pochette/vidéo + contrôles compacts, curseur volume permanent dans la rangée, sans recouvrement.
- Titre fin : une seule icône panneau ouvrant la navigation complète du panneau docké ; section par défaut Playlist en musique, Bibliothèque en film ; libellé de navigation « Film » devenu « Lecture ».
- Fonctions musique conservées : playlist préc/suiv, menu engrenage (pistes/vitesse/infos/Réglages/mise à jour/pochette), seek/temps/volume, reprise, historique. Petite fenêtre/mini : échelles de barre et de navigation bornées au contenu réel, rien de rogné à 360 px ni dans le mini 300.
- Tests Linux : 87 verts (61+3+23), 0 échec, 2 ignorés Windows/DLL/MKV, aucun warning, ensemble de couleurs identique (occurrences seulement), panda détouré, aucun asset Apple/IINA, aucun polling/dépendance. Lignes : `app.slint` 3046→3097 (audit inclus), `main.rs` 3624→3621, `logic.rs` 1789→1784. Limites : rendu Windows/DPI à prouver chez Redouane ; panneau plein cadre en très petite fenêtre couvre la pochette comme la vidéo, navigation visible. - Audit conseil noté (extraits autorisés, rôles distincts, aucun secret/paiement) : tour 1 Gemini 6,8 bloquant mini, Groq 8,5, Cohere 8, OpenRouter 7, Manus Lite 8 (Z.AI 429→NVIDIA timeout) ; corrections réelles : min-height mini musique sans pochette 72 cohérent (108 px vides supprimés), clic pochette mini = lecture/pause, libellé nav petit panneau resserré (label-scale, ~8,6 px mini 300, panneau plein inchangé) ; tour 2 Gemini 8,8, Groq 8,3, Cohere 8, Groq-qwen 8,8 (transfert OpenRouter), Manus 9,1 = 8,6/10 aucun bloquant code ; tour 3 de contrôle 7,5-8,8 (Gemini 503/OpenRouter sans note transférés, Cohere grille incohérente signalée). **Porte 9/10 non atteinte honnêtement : plafond = rendu Windows/DPI non prouvé, comme 0.7.7 ; exception éventuelle décidée par Redouane, notes jamais gonflées.** Tests après corrections : 87 verts (61+3+23), 2 ignorés Windows, 0 warning, ensemble couleurs hex identique revérifié. Lignes app.slint 3097.
- **Poussée sur main après validation de Redouane à 05 h 59 en connaissance de l'audit 8,6/10 (tête précédente `e7585ad` vérifiée conforme avant push) ; test chez lui en attente, puis test 6 Animations à ne pas oublier.**

## 0.7.8 — Épuration des doublons + Échap retour (poussée après validation de Redouane à 05 h 04, testée chez lui : accueil épuré, animations et Échap validés)

- Validée à coder par Redouane le 17 décembre 2026 à 04 h 48 : barre MP3 trop imposante, boutons en double, Échap comme Retour sans interrompre la lecture. Test 6 Animations de la 0.7.7 toujours à faire après, non bloqué.
- Musique : la grande barre était déjà absente en musique/mini (coque compacte 300 seule : seek fin, temps, volume déployé, lecture, précédent/suivant, playlist) ; engrenage désormais visible en musique (menu avant au clic droit invisible seul), bascule pochette déplacée dans le menu. Grande barre film masquée panneau ouvert comme le titre fin.
- Doublons simultanés retirés : Bibliothèque en haut de la carte accueil (navigation basse seule), Playlist dans la pilule mini (coque seule). Navigation Historique sans lecture restaurée (aucun retour visible avant). Doublons inter-écrans gardés quand seul accès visible du contexte (titre fin, menu, mise à jour accueil+menu).
- Échap = Retour hiérarchique, un niveau par appui, jamais fermer l'app ni arrêter le média : sous-vue menu → index, menu → fermé, panneau → lecteur, pilule volume coque → fermée, plein écran → fenêtre, mini → grande fenêtre. Décision unique testée `logic::escape_action`, handler Escape explicite dans la recherche. Retour panneau relance la lecture si le panneau l'avait mise en pause sans reprise manuelle.
- Audit conseil noté : tour 1 moyenne 7,3/10 (Groq 8,5, Manus Lite 7,8, Cohere 7,5 après Gemini 503, OpenRouter free 5,5 après Z.AI 429), corrections Échap unifié/pilule volume/focus recherche/reprise panneau, tour 2 sur diff réel moyenne 9,7/10 aucun bloquant (10/10 généreux signalés, Manus 8,9). Rendu/focus Windows à prouver chez Redouane.
- Tests Linux 87 verts (61+3+23), 0 échec, 2 ignorés Windows/DLL/MKV, diff couleurs vide, panda détouré, aucun asset/polling/dépendance ajouté. **Rien poussé : présentation, accord explicite avant push sur main (tête attendue 74abe82).**

## 0.7.7 — Navigation restaurée + animations aux valeurs exactes IINA (poussée 04 h 26 après validation de Redouane, test en attente)

- Validée à coder par Redouane le 17 décembre 2026 à 04 h 09 (navigation + animations exactes), précision 04 h 10 : partager les extraits pertinents au conseil IA gratuit pour relecture/correction.
- Cause navigation 0.7.6 : `WelcomeNav` sans largeur explicite, `min-width: 0` + libellé élagué `min-width: 0` effondraient la largeur préférée Slint à la mini icône seule malgré `horizontal-stretch`. Largeurs de cellule explicites : panneau 56/96/68/68/84/68 (450 ≤ 460 px utiles), accueil 128/96/96/112/104, libellés entiers.
- Coque musique visible panneau ouvert : elle exigeait `section == "now"` et se démontait à l'ouverture d'un panneau ; centrée désormais dans la zone libre à gauche du panneau docké. Volume un seul % : OSD supprimé pilule volume coque ouverte, titre masqué sous la pilule, curseur inerte pilule fermée.
- Animations aux valeurs exactes du code public IINA : barre/titre fondu 250 ms (`UIAnimationDuration`), panneau glissement 240 ms ease-in (`SideBarAnimationDuration`), onglets panneau push 300 ms ease-in-out (`SidebarPane.transitionDuration`), coque/mini contrôles et pilule volume fondu 200 ms (`AnimationDurationShowControl`), OSD apparition immédiate + fondu de sortie 500 ms (`OSDAnimationDuration`). Courbes non écrites chez IINA (défaut système macOS) : ease-out Pandia conservé et documenté ; menus/interrupteur/survols natifs macOS sans durée écrite : valeurs Pandia inchangées documentées. Table complète dans `docs/REFONTE_VISUELLE_IINA.md`.
- Aucune couleur nouvelle (diff hexadécimal vide), panda détouré, aucun asset Apple/IINA, aucun polling/dépendance ajouté. Conseil réel : Gemini architecture (503, Cohere 404, relance répondue), Groq UX répondu, Manus 2.0 Lite anti-régression répondu, aucun paiement. Tests Linux : 86 verts (60+3+23), 0 échec, 2 ignorés Windows/DLL/MKV. Lignes : `app.slint` 2951→3019, `main.rs` 3559→3569.
- Porte qualité 9/10 (demandée 04 h 17) : notation conseil 8,4/10 moyenne initiale, aucun bloquant ; corrections OSD apparition immédiate, réglage Animations persisté (durées à 0 coupé, comme IINA), nav-scale plancher 0,6, min-width fenêtre dynamique 300 mini/360 sinon ; re-notations et note finale dans la synthèse conseil. Limites : rendu Windows/DPI, slide panneau, fondus et navigation à prouver chez Redouane ; fermeture panneau instantanée ; petite fenêtre panneau+coque à tester. **Poussée après accord explicite de Redouane le 17 décembre à 04 h 26 (audit 8,8/10, aucun bloquant) ; test chez lui une question à la fois.**

## 0.7.6 — Refonte visuelle façon IINA, écran 7 : vérification finale côte à côte (poussée après validation de Redouane le 17 décembre 2026 à 02 h 28)

- Validée à coder par Redouane le 17 décembre 2026 à 02 h 17, après capture 02 h 09 (pochette Zelda unique propre, bande vide en haut de la coque, titre/artiste non visibles) et vidéo 02 h 16 (navigation du panneau docké coupée, pourcentage volume en double).
- Bande vide corrigée à la cause : la pochette 300 sans x/y était centrée par Slint dans la coque 372 (36 px de vide en haut, bas recouvert) ; x/y 0 explicites, même correction pour la miniature de survol. Titre/artiste toujours lisibles en une ligne au-dessus des contrôles de la coque, même en pause.
- Navigation des panneaux : icône sur libellé, cellules proportionnelles au libellé, section active en bleu Pandia ; libellés entiers dans le panneau playlist docké (460 px utiles), panneau borné à la fenêtre depuis le mini 300.
- Volume : un seul afficheur par contexte — OSD supprimé pendant le glissement du curseur, étiquette de drag retirée de la coque musique (le % fixe, élargi à 32 px, parle seul), OSD et menu bornés à la coque en musique/mini.
- Même famille, faible risque : fond de coque transparent en mini vidéo, actions playlist et cœur historique cohérents au survol (visibles = cliquables), Passer l'intro et miniature réservés au contexte pilule, réglages compressibles en panneau étroit.
- Vérification côte à côte des 6 écrans contre les mesures IINA relevées : conforme ; écarts assumés inchangés (pas de fenêtre séparée, historique sans colonnes, grille Bibliothèque, panneaux sans poignée, barre confort validée, pochette carrée, cadre Windows). 1 point macOS = 1 pixel logique, juste couleur Pandia (teintes identiques), panda détouré, aucun asset Apple/IINA.
- Conseil IA gratuit, brief public, aucun code privé/paiement : Gemini, Groq, OpenRouter `:free`, Cohere répondus, aucun transfert, inventions filtrées. Tests Linux : 86 verts (60+3+23), 0 échec, 2 ignorés Windows/DLL/MKV, aucun warning. Lignes : `app.slint` 2876→2951. **Non poussée : accord explicite de Redouane requis, puis test chez lui une question à la fois.**

## 0.7.5 — Refonte visuelle façon IINA, écran 6 : musique et mini-lecteur, pochette unique (poussée le 17 décembre 2026 après validation de Redouane à 02 h 04)

- Validée à coder par Redouane le 17 décembre 2026 à 01 h 52, après test 0.7.4 chez lui (accueil panda détouré sans carré prouvé par capture, playlist vide propre ; « Bibliothèq… » coupé dans la navigation du bas noté et corrigé ici en largeurs flexibles proportionnées).
- Chez IINA, mode Musique et mini-lecteur sont la même fenêtre : coque 300 de large, pochette/vidéo en haut, zone basse 72 (repos titre gras 13 / artiste 11 centrés + slider temps ; survol rangée volume 24, précédent/lecture/suivant 28, bascules playlist/pochette 18 aux emplacements relevés, pilule volume rayon 18 slider 100, pilule retour mini 18×34 en haut à gauche). Pandia applique la même coque aux deux : musique en composition cotée 300×372 centrée (300×72 pochette masquée), mini en fenêtre 300×372 musique ou 300×(72 + vidéo au ratio réel) toujours visible, géométrie restaurée à la sortie. Pilule de lecture et titre fin masqués dans la coque : aucun contrôle en double, mêmes callbacks, précédent/suivant = playlist adjacente (boucle comprise).
- Pochette propre sans doublon : `audio-display=no` côté libmpv (plus jamais la pochette intégrée dessinée en fond plein écran), fond Pandia opaque, une seule pochette bord à bord dans la coque — locale, ou intégrée extraite par parseurs bornés maison (APIC ID3 MP3, PICTURE FLAC, covr M4A/ALAC en plus de MKV/MP4, 8 Mo max, seek sans lecture entière), ou panda détouré intégré au fond. Aucun réseau en musique, comme avant.
- 1 point macOS = 1 pixel logique Slint, DPI Windows multiplie, juste couleur Pandia (aucune teinte nouvelle), glyphes redessinés forme/taille/emplacement, aucun asset Apple/IINA, panda détouré partout.
- Optimisation : même fenêtre, même libmpv, aucun second moteur, aucun polling/dépendance ajouté, extraction pochette en arrière-plan existant avec cache. Conseil IA gratuit, brief public, aucun code privé/paiement : Gemini architecture pochette unique, Groq performance, OpenRouter `:free` cas limites, Cohere anti-doublon répondus ; NVIDIA NIM délai dépassé transféré à Kilo (fenêtre secondaire rejetée), Z.AI 429 puis OpenRouter 429 transférés à Groq-qwen navigation ; inventions filtrées (valeurs mpv, API, tailles arbitraires, double échelle DPI, titre défilant). Arbitrage du conseil suivi : Slint seul afficheur de pochette, `audio-display=no` à l'initialisation, extraction maison sans dépendance, playlist écran 5 réutilisée. Sources IINA publiques v1.5.2 (MiniPlayerWindowController : fenêtre 300×72, pochette +72, contrôles 28/24/18, pilules volume/retour). Tests Linux : 86 verts (60+3+23), 0 échec, 2 ignorés Windows/DLL/MKV, aucun warning, aucune couleur nouvelle (même ensemble de teintes, occurrences seulement). Lignes : `app.slint` 2716→2876, `main.rs` 3513→3559, `library.rs` 1619→1683, `embedded.rs` 328→490.
- Limites : pas de fenêtre séparée comme IINA Mac (composition centrée / même fenêtre compactée) ; playlist par le panneau écran 5 existant au lieu des +300 intégrés IINA ; pochette OGG/Opus/WAV intégrée non extraite (locale ou panda) ; bascule pochette non persistée entre sessions ; pochette non carrée recadrée en carré bord à bord (IINA suit le ratio réel), titre long tronqué sans défilement ; rendu Windows/DPI à prouver chez Redouane. **Poussée après validation de Redouane à 02 h 04 ; test chez lui une question à la fois.**

## 0.7.4 — Refonte visuelle façon IINA, écran 5 : playlist/chapitres en panneau latéral, logo détouré (poussée le 17 décembre 2026 après validation de Redouane à 01 h 38)

- Validée à coder par Redouane le 17 décembre 2026 à 01 h 23, après test 0.7.3 chez lui (réglages en groupes propres prouvés par vidéo ; panneau décalé ~1 s à l'ouverture noté). Précision de Redouane à 01 h 24 : logo Pandia détouré, plus de fond/carré, intégré au fond partout.
- Playlist refaite façon sidebar IINA : onglets segmentés Playlist/Chapitres, recherche fine 32 flexible, lignes fines 32 virtualisées (30 + espacement IINA) (ListView, seules les lignes visibles instanciées), numéro ou glyphe lecture bleu sur le média en cours, titre élagué, détail gris à droite, actions ↑ ↓ × au survol, barre d'outils basse 28 (Boucle, Mélanger/Démélanger à gauche, Ajouter le média à droite, emplacement IINA) à icône+libellé et état actif bleu Pandia. Chapitres dans le panneau en lignes 40 IINA avec triangle sur le chapitre en cours, mêmes données et même action que le menu. Colonne bornée 800 centrée sans film, dockée 500 max pendant le film ; navigation du panneau flexible, fini le rognage en petite fenêtre. 1 point macOS = 1 pixel logique, DPI Windows multiplie, juste couleur Pandia, glyphes redessinés, aucun asset Apple/IINA.
- Logo détouré partout dans l'application : panda transparent 512 RGBA existant (aucun halo vérifié sur fond sombre, lisible en 68/32/20) à l'accueil, en miniature d'historique sans carré derrière, en carte bibliothèque, en musique, sur l'écran de mise à jour sans disque, en icône de fenêtre ; icône Windows .ico depuis une version 256 détourée versionnée en base64 texte et générée par build.rs. Limite : l'image du README GitHub garde l'ancien fond crème (PNG transparent généré ignoré par Git, push snapshot sans binaire).
- Fantôme d'ouverture des Réglages : hauteur de contenu du panneau calculée sur le layout réel au lieu du 1120 figé qui décalait l'ouverture, redraw forcé au changement de section. À prouver chez Redouane.
- Optimisation : aucune affiche décodée pour la playlist, aucun polling/dépendance ajouté, ancien composant pastille supprimé. Aucune couleur nouvelle (occurrences de teintes existantes seulement). Lignes : `app.slint` 2495→2716, `main.rs` 3472→3513. Tests Linux : 86 verts, 0 échec, 2 ignorés Windows/DLL/MKV.
- Conseil IA gratuit, brief public, aucun code privé/paiement : Gemini UX, Groq performance, OpenRouter `:free` cas limites ; Z.AI 429 transféré à Cohere architecture ; inventions filtrées.
- Limites : pas de redimensionnement du panneau ni de glisser-déposer de réordonnancement comme IINA, musique/mini-lecteur inchangés (écran 6), rendu Windows/DPI à prouver. **Préparée, non poussée : accord explicite de Redouane requis avant push.**

## 0.7.3 — Refonte visuelle façon IINA, écran 4 : réglages en groupes et interrupteurs (poussée le 17 décembre 2026 après validation de Redouane à 01 h 11)

- Validée à coder par Redouane le 17 décembre 2026 à 01 h 03, après test 0.7.2 chez lui (menu fin façon macOS prouvé par capture ; « Chapitres — Page ↑/↓ » peu clair et bouton mise à jour en double notés).
- Réglages refaits façon préférences IINA/macOS : groupes arrondis rayon 10 (Sous-titres, Souris, Fenêtre et image, Image avancée), en-têtes de groupe, lignes 38, séparateurs inset, colonne bornée 680 centrée sans film, panneau docké 600 max pendant le film. 1 point macOS = 1 pixel logique, DPI Windows multiplie, juste couleur Pandia.
- Contrôles redessinés en Slint, aucun asset Apple/IINA : interrupteur 38×22 bouton 18 (secondaire, premier plan), contrôles segmentés hauteur 28 à segments flexibles bornés selon la largeur du panneau (molette, double-clic, format, courbe HDR), steppers valeur + −/+ joints (taille sous-titres, 5 valeurs image), boutons Capturer/Réinitialiser. Libellés flexibles qui se resserrent : rien coupé à droite, même en petit panneau.
- Nettoyage doublons : bouton mise à jour retiré du titre fin en lecture (il vit sur l'accueil et dans le menu Application, jamais en double) ; raccourci Chapitres clarifié en « Pg ↑ / Pg ↓ ».
- Aucune couleur nouvelle (occurrences de teintes existantes seulement), aucun asset copié, aucune dépendance, aucun polling. Lignes : `app.slint` 2247→2495, `main.rs` inchangé. Tests Linux : 86 verts, 0 échec, 2 ignorés Windows/DLL/MKV.
- Conseil IA gratuit, brief public, aucun code privé/paiement : Groq UX et OpenRouter `:free` performance répondus ; Gemini 503 puis timeout transféré à Kilo architecture répondu ; Z.AI 429 puis modèle de repli faible, quasi rien retenu ; inventions filtrées (hex inventés, API Slint imaginaires, fenêtre séparée).
- **Poussée après validation de Redouane à 01 h 11** : test chez lui une question à la fois.

## 0.7.2 — Refonte visuelle façon IINA, écran 3 : menus et popovers (poussée le 17 décembre 2026 après validation de Redouane à 00 h 54)

- Validée à coder par Redouane le 17 décembre 2026 à 00 h 47, après test 0.7.1 chez lui (accueil propre, vidéo bord à bord et panneaux dockés prouvés par captures et vidéo ; boutons Réglages coupés à droite dans le panneau docké).
- Menu unique façon menu macOS/IINA : largeur 340 px logiques (1 point macOS = 1 pixel logique, DPI Windows multiplie), rayon 12, padding 6, lignes fines de 32 (au lieu de 40), coche 14 à gauche, libellé 14, raccourcis et valeurs (volume %, délais) gris alignés à droite au lieu d'être concaténés au libellé, chevrons des sous-menus, séparateurs filet inset, en-têtes de section 11, surbrillance bleue Pandia arrondie 6 au survol. Vues pistes audio/sous-titres/vitesse/chapitres/infos/aide resserrées au même rythme, retour et coches conservés, entrées impossibles toujours grisées.
- OSD : capsule 36 de haut, rayon plein, au-dessus de la barre, même contenu.
- Débordements panneaux corrigés sans refaire les Réglages (écran 4) : colonne libellé 220→168 et pastilles resserrées (molette, double-clic, format d'image, courbe HDR, secondaire) pour tenir dans le panneau docké de 600 ; ligne recherche/playlist resserrée de même. Aucun contrôle retiré ni déplacé d'écran.
- Aucune couleur nouvelle (occurrences de teintes existantes seulement), aucun asset copié, aucune dépendance, aucun polling. Lignes : `app.slint` 2203→2247, `main.rs` inchangé. Tests Linux : 86 verts, 0 échec, 2 ignorés Windows/DLL/MKV.
- Conseil IA gratuit, brief public, aucun code privé/paiement : Gemini 503 transféré à Cohere architecture, Groq UX, OpenRouter `:free` performance, Z.AI cas limites répondus ; lignes 32/largeur 340/rayon 12 retenus après désaccord, inventions filtrées (raccourcis ⌘, API CSS/Slint, couleurs nouvelles).
- **Poussée après accord explicite de Redouane le 17 décembre 2026 à 00 h 54** ; test chez lui une question à la fois.

## 0.7.1 — Refonte visuelle façon IINA, écran 2 : fenêtre de lecture bord à bord (poussée le 17 décembre 2026 après validation de Redouane à 00 h 38)

- Validée à coder par Redouane le 17 décembre 2026 à 00 h 32, après test 0.7.0 chez lui (accueil sans sidebar, reprise Hunter x Hunter à 11:27 prouvées par captures ; sidebar/en-tête encore anciens en lecture, message « Format non pris en charge. » traînant sur l'accueil).
- Lecture : vidéo plein cadre sans sidebar ni en-tête permanents (composants retirés, pas masqués), titre fin 44 px logiques au survol/pause avec boutons Bibliothèque/Playlist en glyphes 24 dans des cibles 32 à gauche, titre centré, mise à jour à droite ; barre flottante centrée dans toute la fenêtre, échelle confort validée inchangée. 1 point macOS = 1 pixel logique, DPI Windows multiplie.
- Panneaux à la demande : bibliothèque/favoris/playlist/historique/réglages dockés à droite pendant le film (600 px logiques max, 48 % de la fenêtre, plancher 360), vidéo visible à gauche, navigation unique Film/Bibliothèque/Favoris/Playlist/Historique/Réglages dans le panneau ; plein cadre sans film. Ouvrir un panneau met toujours le film en pause (comportement existant conservé).
- Message « Format non pris en charge. » éphémère : effacé après 4 s par le tick existant, à la navigation et à l'ouverture réussie ; capsule transitoire en lecture au lieu du texte dans l'ancienne sidebar.
- Aucune couleur nouvelle (la teinte de l'ancienne sidebar disparaît avec elle), aucun asset copié, aucune dépendance, aucun polling ajouté. Lignes : `app.slint` 2252→2203, `main.rs` 3460→3472. Tests Linux : 86 verts, 0 échec, 2 ignorés Windows/DLL/MKV.
- Conseil IA gratuit, brief public, aucun code privé/paiement : Gemini architecture, Groq UX, OpenRouter `:free` performance répondus ; Z.AI 429 transféré à Cohere cas limites Windows/DPI répondu ; inventions filtrées (double échelle DPI, API imaginaires, chiffres inventés).
- **Poussée après accord explicite de Redouane le 17 décembre 2026 à 00 h 38** ; test chez lui une question à la fois.

## 0.7.0 — Refonte visuelle façon IINA, écran 1 : accueil + historique (poussée le 17 décembre 2026 après validation de Redouane à 00 h 23)

- Redouane a jugé le 17 décembre 2026 à 00 h 13 que Pandia ne ressemblait pas visuellement à IINA malgré les fonctions transportées, puis validé à 00 h 14 de refaire le visuel écran par écran, couleurs Pandia gardées, logo IINA non repris, symboles Apple redessinés en équivalents Slint. Inventaire des sources, comparaison, règle de conversion des tailles et plan des écrans : `docs/REFONTE_VISUELLE_IINA.md`.
- Accueil : plus de sidebar ni de barre supérieure permanentes ; composition cotée IINA 560×440 centrée (1 point macOS = 1 pixel logique, DPI Windows multiplie), padding 32, panda 68, titre 20 + version, boutons Bibliothèque/Ouvrir à droite, historique récent en lignes de 32 (vignette 20, reprise à droite, cœur au survol), navigation discrète et bouton de mise à jour sous la composition. Historique peuplé dès l'ouverture depuis le modèle existant, clic = ouvrir avec reprise.
- Historique : liste pleine largeur façon fenêtre IINA 800×600 (contenu borné 800, lignes 32, recherche conservée, retour Accueil) au lieu de la grille d'affiches.
- Boutons de barre : glyphes pleins redessinés façon IINA (recul/avance double triangle, lecture sans disque blanc, 24 cotés, espacement centre 20, rayon de barre 12) ; échelle confort validée conservée, fonctions inchangées.
- Aucune couleur nouvelle (occurrences de teintes existantes seulement), aucun asset IINA/Apple copié, aucune dépendance, aucun polling. Tests Linux : 86 verts, 0 échec, 2 ignorés Windows/DLL/MKV.
- Conseil IA gratuit, brief public, aucun code privé, aucun paiement : Groq UX et OpenRouter performance répondus (inventions filtrées), Gemini 503 et Z.AI 429 transférés à Cohere architecture et Kilo cas limites répondus.
- **Poussée après accord explicite de Redouane le 17 décembre 2026 à 00 h 23** ; test chez lui une question à la fois.

## 0.6.2 — Vérification finale (poussée le 17 décembre 2026 après validation de Redouane à 00 h 06)

- Validée à lancer par Redouane le 17 décembre 2026 à 00 h 00, après validation chez lui de la 0.6.1 (section propre, luminosité, saturation, netteté, réinitialisation prouvés).
- Audit complet : code mort prouvé retiré (3 fonctions Rust jamais appelées et leur wrapper, 3 jetons Slint inutilisés, liste de vitesses dupliquée remplacée par la source unique `logic`), version périmée retirée du User-Agent affiches. Aucun comportement validé changé, aucune dépendance touchée, timers justifiés et bornés, couleurs/logo intacts.
- Docs remises en cohérence : README (menu unique, sidebar complète, état actuel), mentions « non poussée » contradictoires corrigées, `rust/README.md` remplacé par un pointeur, checklist `rust/TESTS.md` complétée des morceaux IINA.
- Tests Linux : 86 verts, 0 échec, 2 ignorés Windows/DLL/MKV. Conseil IA gratuit : Cohere, Groq, OpenRouter `:free`, Kilo répondus après transferts (Gemini 503, Z.AI 429, NVIDIA timeout), aucun paiement/code privé, inventions filtrées.
- **Poussée après accord explicite de Redouane à 00 h 06** ; test final chez lui une question à la fois.

## 0.6.1 — Image avancée façon IINA (poussée le 16 décembre 2026 après validation de Redouane à 23 h 52)

- Validée à coder par Redouane le 16 décembre 2026 à 23 h 46, ligne directrice du plan IINA suivie morceau par morceau.
- Comportement FilterWindowController IINA compris (réglages interactifs, presets dont netteté) puis réécrit en Rust pour Windows, aucun code Mac copié : section « Image avancée » dans le panneau Réglages existant, luminosité/contraste/saturation/gamma par pas de 5 bornés à ±50, netteté 0 à 5, courbe HDR Auto/Mobius/Hable/Clip, réinitialisation complète.
- Égaliseur GPU libmpv et `sharpen` du renderer, appliqués au démarrage et au changement seulement, aucun polling, aucun filtre vidéo logiciel (décodage matériel préservé), aucune dépendance. Persistance dans le store JSON existant, valeurs bornées, ancien JSON compatible.
- HDR sans promesse d'affichage HDR : adaptation selon film, DLL et écran. Couleurs/logo intacts, aucune valeur hexadécimale nouvelle. Tests Linux : 86 verts, 2 ignorés Windows/DLL/MKV. Conseil IA gratuit : Gemini, Groq, Z.AI, OpenRouter `:free` répondus, aucun paiement/code privé, inventions filtrées.
- **Poussée après accord explicite de Redouane à 23 h 52** ; test chez lui une question à la fois, mesure fluidité/RAM comprise.

## 0.6.0 — Mode Musique façon IINA (poussée le 16 décembre 2026 après validation de Redouane à 23 h 33)

- Validée à coder par Redouane le 16 décembre 2026 à 23 h 29, après validation chez lui de la 0.5.9 (bouton « À jour », mini-lecteur prouvé par vidéo).
- Comportement IINA compris puis réécrit en Rust pour Windows, aucun code Mac copié : ouvrir un fichier audio (MP3, FLAC, M4A, AAC, OGG, Opus, WAV, WMA, AIFF, ALAC, MKA, APE) par dialogue, glisser-déposer, argument ou playlist/historique bascule en panneau compact dans la même fenêtre et le même libmpv.
- Pochette locale (`cover`, `folder`, même nom, intégrée si le conteneur la porte) ou panda, titre/artiste/album depuis les métadonnées libmpv lues une seule fois au chargement, repli nom de fichier. Contrôles, playlist, boucle/mélange, historique et mini-lecteur existants réutilisés ; aucun réseau, aucune miniature, aucune capture ni épisode suivant en musique.
- Couleurs/logo Pandia intacts, aucune valeur hexadécimale nouvelle, aucun polling ni dépendance. Tests Linux : 86 verts, 2 ignorés Windows/DLL/MKV. Conseil IA gratuit filtré : Gemini, Groq, Cohere après transfert Z.AI 429, OpenRouter `:free` répondus, aucun paiement/code privé.
- Limites : pas de fenêtre séparée, pochette intégrée ID3/FLAC non extraite par Pandia, détection par extension. Poussée après accord, installée chez Redouane (« À jour • 0.6.0 »).

## 0.5.9 — Mini-lecteur façon IINA (poussée le 16 décembre 2026 après validation de Redouane à 23 h 20)

- Mini-lecteur dans la même fenêtre et le même rendu libmpv : fenêtre compacte 560×340 toujours visible, sidebar/en-tête masqués, menu ou touche P pour entrer/sortir, Échap sort aussi, taille/position/premier plan restaurés.
- Bouton de mise à jour : « À jour » dès l'ouverture quand exe, code local et dernier origin/main connu sont alignés (vérification locale sans réseau), au lieu de « Mettre à jour » sur la version déjà installée.
- Couleurs et logo Pandia intacts, aucun second moteur vidéo.

## 0.5.8 — Réglages façon IINA (poussée après accord de Redouane le 16 décembre 2026 à 23 h 09)

- Validée à coder par Redouane le 16 décembre 2026 à 23 h 03, après test réel 0.5.7 chez lui (playlist ajoutée, historique cherché « hun »).
- Panneau Réglages unique dans la sidebar, ouvert aussi par Ctrl+, et le menu : taille du texte des sous-titres 70–160 %, sous-titre secondaire, molette volume/avance-recul/rien, double-clic plein écran ou lecture/pause, toujours au premier plan, format d'image Auto/16:9/4:3/21:9/1:1, capture d'image dans Images\Pandia.
- Persisté dans le store JSON existant, valeurs bornées et listes fermées, ancien fichier compatible, effet immédiat, aucun polling ni dépendance. Raccourcis personnalisables reportés (stabilité, anti-usine à gaz).
- Couleurs/logo intacts, aucune valeur hexadécimale nouvelle. Conseil IA gratuit filtré : Groq répondu, Gemini 503 / Z.AI 429 transférés à OpenRouter `:free`, aucun paiement/code privé.
- Poussée après accord, puis validée chez Redouane (panneau propre, sous-titres à 130 % plus gros).

## 0.5.7 — Playlist et historique façon IINA

- Validée à coder par Redouane le 16 décembre 2026 à 22 h 50, après le test réel de la 0.5.6 chez lui (bouton « À jour • 0.5.6 », délai « −0,2 s » propre).
- Comportement IINA compris (SidebarPlaylistPane, HistoryWindowController, démélange 1.5, nom de chapitre sur le curseur) puis réécrit en Rust : sections Playlist et Historique dans la sidebar, panneau bibliothèque réutilisé, aucun écran doublon.
- Playlist persistante éditable : ajouter le film en cours, réordonner ↑/↓, retirer, boucle, mélange/démélange (ordre d'origine restauré si rien n'a changé depuis le mélange), enchaînement automatique en fin de film prioritaire sur l'épisode suivant.
- Historique cherchable : recherche instantanée en mémoire sur les entrées déjà listées, accents et casse ignorés, aucun rescan disque.
- Nom du chapitre + temps au survol de la progression toujours affichés, même si les miniatures sont désactivées (carte réduite au libellé, image seulement si activée).
- Couleurs/logo Pandia intacts : aucune valeur hexadécimale nouvelle. Conseil IA gratuit : Gemini, Groq, Z.AI répondus, NVIDIA NIM 503 transféré à OpenRouter `:free`, aucun paiement, aucun code privé envoyé.
- **Poussée sur `main`** après validation explicite de Redouane le 16 décembre 2026 à 22 h 55 ; test chez lui ensuite, une question à la fois.

## 0.5.6 — Écran de mise à jour et états système façon IINA

- Validée à coder par Redouane le 16 décembre 2026 à 22 h 34, après le test réel de la 0.5.5 chez lui (barre confort gardée, menu engrenage/clic droit identique, pistes audio avec coche, sous-titres français avec OSD, vitesse 1,5× cochée).
- Comportement IINA/Sparkle compris puis réécrit en Rust : le bouton dit le verdict au lieu d'afficher toujours « Mettre à jour » — « Vérification… », « Mise à jour… », « À jour • version », « Réessayer la mise à jour » en erreur. Statuts dupliqués retirés quand le bouton et la carte parlent déjà.
- Carte de mise à jour : une phrase d'état sous la phase (recherche, déjà dernière version, rien modifié en erreur, ne pas fermer pendant le travail, prête au succès), même carte overlay lecteur et fenêtre assistant, protocole/rollback/preuve inchangés.
- Correction capture 0.5.5 : valeur du délai audio/sous-titres affichée à droite de la ligne, en court (« aucun délai », « +0,2 s »), plus jamais concaténée puis tronquée au milieu.
- Couleurs/logo Pandia intacts : aucune valeur hexadécimale nouvelle (seules 2 occurrences du gris-bleu existant ajoutées). Tests cargo côté Linux : 85 verts, 2 ignorés Windows/DLL.
- **Poussée sur `main`** après validation explicite de Redouane le 16 décembre 2026 à 22 h 40 ; validée chez lui (bouton « À jour • 0.5.6 », délai propre).

## 0.5.5 — Menus et états façon IINA (poussée après validation de Redouane le 16 décembre 2026 à 21 h 57)

- Premier ensemble du défi IINA validé par Redouane le 16 décembre 2026 à 21 h 37 : comportement des menus IINA compris (MenuController 238 fonctions, MainMenuActionHandler 52, analyse Ghidra 17 008 fonctions), puis réécrit en Rust propre, sans copier ni traduire le code Mac/Swift.
- Menu unique à deux niveaux : engrenage dans la barre (remplace les trois boutons audio/sous-titres/vitesse, barre allégée et non densifiée), clic droit et Ctrl+virgule ouvrent le même index ; vues Pistes audio, Sous-titres, Vitesse 0,5×–2×, Chapitres, Informations, Aide, chacune avec retour. Sections dupliquées en ligne supprimées.
- États façon IINA : coche sur piste/vitesse/chapitre actifs, libellés par langue d'abord, doublons de pistes départagés par numéro, entrées grisées et inactives quand l'action est impossible (sans film, sans piste, sans chapitre, délai sans piste choisie).
- OSD unique Slint complété : volume, vitesse, piste audio/sous-titres choisie, chapitre (menu et Page ↑/↓), délais ; capsule à largeur adaptée, visible même quand l'action vient du menu ouvert.
- Optimisation : listes pistes relues à l'ouverture du menu seulement, aucun polling ajouté, aucun modèle d'état dupliqué (états grisés dérivés des propriétés existantes), code mort des anciennes icônes retiré, hauteurs de menu recomptées par vue (délais audio oubliés corrigés).
- Couleurs et logo Pandia intacts : diff hexadécimal avant/après vide, occurrences comprises. Tests cargo côté Linux : 85 verts, 2 ignorés Windows/DLL. Conseil IA gratuit consulté à rôles distincts (Cohere, Groq, OpenRouter :free, Z.AI ont répondu ; Gemini timeout et NVIDIA NIM 503, rôles transférés).
- **Poussée sur `main`** après validation explicite de Redouane le 16 décembre 2026 à 21 h 57 ; validée chez lui (menu, pistes, sous-titres français, vitesse, clic droit).

## 0.5.4 — Barre IINA échelle confort responsive (poussée, test en attente)

- Diagnostic : la cotation 460 × 67 était appliquée comme taille figée en px logiques, donc trop petite en 1080p (boutons 28, icônes 16, temps 11).
- La cotation devient l'unité de base : échelle bornée `clamp(min((largeur − 240) / 460, hauteur / 620), 0,78, 1,38)` en px logiques Slint. 720p : 534 × 78 ; 1080p : 635 × 92 (boutons 39, disque play 44, icônes 22, temps 15) ; plafond conservé en 1440p/4K, le DPI Windows multiplie les px logiques sans double scaling.
- Proportions IINA conservées à toutes les échelles, centre absolu, clamp horizontal anti-débordement au resize, paliers compacts non rétrécis deux fois en petite fenêtre.
- Rayon r20 strictement conservé et non scalé, couleurs Pandia strictement identiques (diff hexadécimal vide), barre uniquement.
- Poussée sur `main` après accord le 16 décembre 2026 (commit `25c85e1`). Test chez Redouane en attente à la reprise : 1080p, petite fenêtre, plein écran, DPI 125/150 %, capture.

## 0.5.3 — Barre flottante 460 × 67 façon IINA (poussée, trop petite en 1080p)

- Décision Redouane : reproduction de la référence 460 × 67 malgré la densité, en remplacement de l'empreinte 92 px de la 0.5.2. Contrôles en haut, progression en bas, centre absolu symétrique −10/play/+10, volume permanent slider 70 à gauche, Suivant conditionnel en icône + Audio en icône égaliseur + sous-titres + vitesse + plein écran à droite, infobulles natives Slint, miniature de progression repositionnée sur la piste réelle.
- Cotation complète dans `docs/COTATION_IINA.md` : mesures IINA v1.5.0 source/calculé/inconnu, avant/après, différences justifiées, licence GPL-3.0 — aucun code ni asset IINA copié, icônes originales Pandia aux proportions de la référence, coins arrondis r20 conservés.
- Responsive px logiques/DPI : paliers 380/440, plancher 360, resserrement quand Suivant est visible, aucun recouvrement 360–460 avec/sans Suivant (calcul exhaustif). Slint uniquement, `main.rs` inchangé.
- Couleurs Pandia strictement identiques, inventaire hexadécimal avant/après diff vide occurrences comprises (42 valeurs, 112 occurrences). 85 tests cargo verts côté Muse, 2 ignorés Windows/DLL. Poussée après accord (commit `872c4d0`), testée chez Redouane en 1080p plein écran : barre trop petite (capture), d'où l'échelle confort 0.5.4.

## 0.5.2 — Design macOS, ensemble 3 pilule lecteur (poussée, photographiée, remplacée par IINA)

- Même empreinte lisible 92 px, jamais densifiée : jetons pilule centralisés, marges grille 16, centre −10/play/+10 espacé grille 8, groupe droit espacé 6.
- Boutons r10, états hover/pressed complets (fond alpha existant, échelle 0,96 à l'appui, disque play 1,03 au survol, décalage optique Play), labels et temps en typographie du système de design.
- Piste progression et volume épaissie au survol/glissement sans changer la géométrie, poignée grandie, miniature survol r12, reflet supérieur fin de la pilule.
- Couleurs Pandia strictement identiques, inventaire hexadécimal avant/après diff vide, aucun flou sur la vidéo, fonctionnalités intactes (clic play/pause, double-clic plein écran, miniature, menus). 85 tests verts côté Muse, 2 ignorés Windows/DLL. Poussée après accord (commit `73cc765`), pilule photographiée chez Redouane, puis remplacée à sa demande par la barre IINA 0.5.3.

## 0.5.1 — Design macOS, ensemble 2 Bibliothèque/Favoris (validée chez Redouane)

- Cartes-surface r16, affiches r12 entières en contain sur fond atténué, états hover/pressed, cœur favori vectoriel, progression capsule sur l'affiche.
- En-tête Bibliothèque/Favoris hiérarchisé, bouton dossier r10 avec icône dossier, grille 176×304, affiche 150×225 ratio 2:3, cœur non-favori révélé au survol, progression 3–97 % espacements grille 8.
- Couleurs Pandia strictement identiques, aucune nouvelle couleur, fonctionnalités intactes. 85 tests verts côté Muse, 2 ignorés Windows/DLL. Poussée après accord (commit `e1c84ca`), validée chez Redouane (« c'est très bien on continue »).

## 0.5.0 — Design macOS, ensembles 0 et 1 (validée visuellement chez Redouane)

- Fondation : jetons centralisés rayons/espacements/animations/typographie, inventaire couleurs avant/après identique.
- Shell : sidebar source-list macOS (section LECTEUR, lignes r8, icône active accent existant, état appuyé), en-tête toolbar 64 px, accueil panda en halo, hiérarchie typographique Inter si présente sinon Segoe UI Variable/Segoe UI système documenté.
- Aucune couleur modifiée, aucune densification, aucun flou sur vidéo, fonctionnalités intactes. 85 tests verts côté Muse, 2 ignorés Windows/DLL. Poussée après accord (commit `4521494`), validée visuellement chez Redouane (capture sidebar/en-tête).

## Version Python (Python + PySide6 + libmpv)

### Étape 1 — Premier lecteur qui marche
- Architecture choisie : Python pour l'interface, PySide6/Qt pour la fenêtre Windows, **libmpv** comme moteur vidéo natif (décodage matériel, AV1/HEVC/EAC3, sous-titres ASS).
- Ouvrir MKV/MP4/AVI/MOV/WEBM/M4V par bouton ou glisser-déposer, lecture/pause, progression, ±5 s, volume, muet, plein écran, raccourcis (Espace, flèches, F, Échap, M), interface sombre en français.
- **Validé sous Windows** : MP4 et MKV avec image et son.

### Étape 2 — Playlist et pistes
- Playlist latérale, ouverture de plusieurs fichiers et de dossiers (scan en arrière-plan), suivant/précédent, enchaînement automatique.
- Vitesse de lecture (0,5× à 2×), choix des pistes audio et sous-titres intégrés, sous-titres externes, thèmes noir/blanc.
- **Validé** : playlist, suivant/précédent, vitesse, thème, pistes sur un MKV 1080p AV1 10 bits EAC3 5.1, lecture fluide.

### Correction 2.1 — Libellés de pistes par langue
- Les pistes s'affichent par langue d'abord : « Français · Complet », « Anglais · Forcé », « Arabe · SDH », « Français · Dolby Digital 5.1 ». Fini les libellés techniques « Full SRT / Forced ASS ».
- **Validé** : les langues s'affichent bien.

### Étape 3 — Design, bibliothèque, reprise, tray
- Design Liquid Glass léger adapté à Windows (aucun flou temps réel sur la vidéo), vidéo bord à bord, contrôleur flottant translucide, panneau latéral Playlist/Bibliothèque/Réglages, thèmes Dark/Light/Auto, logo panda.
- Bibliothèque vidéo intégrée façon Apple : scan SSD/HDD en arrière-plan, index local, recherche, récents, lecture en un clic, sans être le lecteur par défaut de Windows.
- Reprise de lecture et historique locaux, zone de notification Windows avec choix : croix = réduire dans le tray ou fermer complètement.
- Animations douces façon Apple (130–190 ms), mode « machine modeste », caches bornés.
- Ancien fichier playlist supprimé du code (remplacer, pas empiler).

### Correction 3.1 — Nom Pandia et écran d'accueil
- Le lecteur prend le nom **Pandia** (panda + média), avec migration automatique des données locales.
- Écran d'accueil : panda en grand, boutons Bibliothèque / Ouvrir un fichier / Ouvrir un dossier, récents.
- Panneau Playlist/Bibliothèque/Réglages évident dès l'ouverture, barre de contrôles auto-masquée pendant le film, menus Audio/Sous-titres/Vitesse/Thème.

### Correction 3.2 / 3.2.1 — Pilule façon IINA
- Pendant le film : rien d'autre que la vidéo et une seule pilule translucide centrée en bas (volume, lecture/pause, engrenage, liste, progression fine). Suppression des doublons Playlist/Bibliothèque/Réglages.
- 3.2.1 corrige un plantage au démarrage (événement Windows reçu avant la fin de construction de la fenêtre).

### Correction 3.3 — Design de la pilule
- Vraie pilule translucide visible, icônes blanches dessinées, recul/avance de **10 secondes**, engrenage seul (flèche supprimée), bouton plein écran, **clic droit sur le film** = même menu que l'engrenage, curseurs corail.
- **Validé en vidéo** : accueil propre, pilule translucide, reprise de lecture, clic droit, plein écran.

### Correction 3.4 — Corrections issues de la vidéo de test
- Suppression des traces fantômes du panneau latéral, icônes −10/+10 plus grandes, engrenage redessiné, poignées de curseurs rondes, récents à hauteur ajustée avec noms nettoyés, pilule visible en pause plein écran, dialogues fichiers ouverts dans le dossier Vidéos, playlist sans barre horizontale.
- Préparée et livrée ; installation mise en pause au profit de l'étude Rust. Le code Python de ce dépôt est cette version 3.4 (2 068 lignes).

## Cahier des charges premium et étude Rust

- Demande : faire évoluer Pandia vers un lecteur premium inspiré d'Apple TV/macOS, **étudier** une migration Rust + Slint + libmpv (+ SQLite plus tard), sans migrer « simplement pour utiliser Rust » : bénéfices réels exigés en performances, stabilité, RAM, maintenance. Prototype d'abord, aucune fonction supprimée, aucune décision irréversible sans explication.
- Audit : Python fonctionnel mais RAM/démarrage/animations en retrait ; Rust natif et léger ; Slint = interface GPU fluide sans navigateur embarqué ; point délicat = intégration vidéo libmpv dans la fenêtre Slint sous Windows, à prouver.
- Recommandation technique (accord avec Gemini) : **Render API OpenGL de libmpv** — la vidéo est dessinée dans la fenêtre Slint, la pilule translucide se compose proprement par-dessus, décodage matériel conservé. Repli fenêtre native si vieux GPU.

## Version Rust (Rust + Slint + libmpv)

### Prototype — La preuve
- Accueil premium sombre, affiches avec animation au survol jugée **super fluide**, interface **très propre**.
- MKV 1080p AV1 lu dans la fenêtre Slint : image nette, bonne orientation, sous-titres français, pilule translucide stable par-dessus la vidéo, pause/seek/volume réactifs, retour accueil propre.
- Défauts notés : icônes −10/+10 en carrés (glyphes manquants), pas de poignée glissable sur les barres, pilule sans auto-masquage.
- **RAM mesurée pendant la lecture du même film : Rust 246 Mo, Python 228 Mo.**
- **Décision : continuer en Rust pour le design et la fluidité**, objectif RAM sous les 228 Mo, Python gardé intact comme secours.

### Stratégie de tests
- Tests unitaires sur les fonctions importantes, tests d'intégration entre composants, checklist de non-régression après chaque correction (voir `rust/TESTS.md`).
- Logique pure extraite dans `rust/src/logic.rs` pour être testable sans Windows ni libmpv.

### Étape 2 — Poignées, icônes, menu pistes
- **Poignées rondes glissables** sur la barre du film (temps exact affiché pendant le glissement, du début à la fin) et sur le volume (pourcentage exact), correspondance exacte position/valeur, comme dans VLC.
- Icônes vectorielles dessinées (lecture, pause, −10/+10 lisibles, volume, engrenage, plein écran, accueil) : fini les carrés.
- Auto-masquage pilule + curseur après 2,5 s en lecture, jamais en pause ni menu ouvert.
- Plein écran : bouton, touche F, double-clic ; Échap pour sortir.
- Menu engrenage + clic droit : pistes audio/sous-titres par langue, sous-titres désactivables, vitesse.
- Caches vidéo libmpv réduits de moitié (64→32 Mio, 16→8 Mio) pour viser sous les 228 Mo du Python.
- Raccourcis : Espace, flèches ±5 s, M muet, F plein écran.
- **32 tests automatisés verts** (21 unitaires + 11 intégration), aucune dépendance ajoutée.

## Décisions et principes durables

- **Juste un lecteur média** : propre et simple, pas une usine à gaz.
- **Machines modestes d'abord** : RAM très faible, fluidité maximale, caches bornés, aucun effet lourd, aucun flou temps réel sur la vidéo.
- **Code épuré sans accumulation** : un fichier = un rôle, remplacer plutôt qu'empiler, zéro code mort, rapporter ce qui est supprimé.
- **Design** : panda mignon en mascotte, bords arrondis, épuré façon Apple/IINA, thème noir ou blanc, animations douces 120–220 ms jamais lentes.
- **Libellés de pistes par langue** : Français/Anglais/Arabe d'abord, jamais de jargon technique.
- **Local uniquement** : aucune vidéo sur Internet, aucune télémétrie, aucun démarrage automatique sans demande.

## Pandia 0.2.3 à 0.3.3 — 15 décembre 2026

Chaque version ci-dessous a été présentée, poussée sur `main` après accord,
puis testée chez Redouane. Le récit complet, retours et diagnostics inclus,
est dans [`ETAT_PROJET.md`](../ETAT_PROJET.md).

### 0.2.3 — Bouton Mettre à jour et version exacte

- Pilule bleue « Mettre à jour • version » en haut à droite, version exacte
  avec code court GitHub.
- Vérification de `main`, refus si modifications locales, assistant
  temporaire, fermeture, récupération en avance rapide, compilation,
  relance automatique, ancienne version relancée si échec, journal.
- Design de référence Nano Banana fourni par Redouane : barre latérale
  translucide, vidéo plein cadre, pilule de verre flottante.

### 0.2.4 — Lecteur direct, sans accueil à tuiles

- Suppression de l'écran d'accueil à tuiles et de son code mort ; entrée
  directe dans le lecteur, fond noir et panda sans vidéo.
- Barre latérale En cours, Bibliothèque, Vidéos, Téléchargements, Favoris ;
  barre supérieure avec pilule Mettre à jour ; pilule de contrôles flottante.
- Relecture croisée par les autres IA : redessins fusionnés, plein écran et
  raccourcis sans vidéo, ouverture d'un autre film pendant la lecture, fin
  de fichier, vitesse resynchronisée, double mise à jour impossible, code
  mort supprimé.
- Premier échec réel du bouton : code téléchargé mais application non
  relancée, bouton bloqué sur « Déjà à jour ».

### 0.2.5 — Masquage rapide, clic vidéo, mise à jour robuste

- Pilule Mettre à jour compacte, dimensionnée par son contenu.
- Barres glissant hors écran en 160 ms ; masquage après **1,8 seconde** ;
  vidéo plein cadre sans bord mangé.
- **Clic gauche sur la vidéo : play/pause**, double-clic plein écran
  préservé.
- Bouton réparé : recompilation si le code est téléchargé mais
  l'exécutable ancien, journal complet, échec visible au démarrage suivant,
  recherche de Git et Cargo dans leurs emplacements connus.

### 0.2.6 — Pilule Nano Banana à 10 icônes

- Centre : recul 10 s, précédent, pause, suivant, avance 10 s. Droite :
  sous-titres, Aa audio, image dans l'image, playlist, plein écran.
- Volume, dossier et engrenage retirés de la pilule ; fonctions conservées
  par molette, clavier et menu.
- Retour de Redouane : pilule trop petite et illisible même sur 24 pouces,
  doublon Aa/sous-titres, précédent/suivant inutiles, menu vitesse
  incomplet, barre de volume à glisser demandée.

### 0.2.7 — Pilule lisible, barre volume, vitesse complète

- Pilule plus haute et lisible, icônes et cibles agrandies.
- Précédent et suivant supprimés ; **barre de volume permanente** à
  glisser ; bouton **Audio** distinct des sous-titres.
- Menu vitesse entier : 0,5×, 0,75×, Normale, 1,25×, 1,5×, 2×.
- Fermeture forcée de Pandia après lancement de l'assistant de mise à jour.
- Validé par Redouane : vitesse, Audio, sous-titres, barre de son, clic
  écran, recul/avance, plein écran.

### 0.2.8 — Arc 10 lisible, titre propre, bibliothèque réelle

- Image dans l'image et playlist supprimés.
- Boutons −10/+10 : grand arc ouvert autour du chiffre 10, sans trait sur
  le chiffre, animation à l'appui.
- Titre propre : le nom de fichier technique devient **Clayface 2026**.
- Barre latérale réelle : liste de films, favoris, reprise de lecture,
  scan léger hors interface, données locales persistées.
- Audit du code mort et corrections de relecture.

### 0.2.9 — Assistant de mise à jour libéré du groupe Cargo

- Diagnostic : lancé par `cargo run`, l'assistant restait prisonnier du
  Job Object de Cargo et pouvait être tué à la fermeture.
- Sortie du groupe demandée, preuve de vie de l'assistant avant fermeture,
  compilation en dossier séparé, remplacement avec sauvegarde et
  restauration, relance vérifiée vivante avant succès, journal complet.
- Validé en lecture par Redouane : « c'est extrêmement propre ».

### 0.3.0 — En-tête affiche, volume à gauche, bibliothèque affiches

- Haut gauche : affiche locale, titre du film, dessous année et durée,
  sans genre.
- Pilule : temps écoulé à gauche de la progression, durée totale à
  droite, **volume en bas à gauche**, centre −10/play/+10, droite Audio,
  sous-titres, vitesse, plein écran.
- Barre latérale réduite à **En cours, Bibliothèque, Favoris** ; Vidéos et
  Téléchargements supprimés.
- Bibliothèque et Favoris en grille d'affiches cliquables, dossier de
  films choisissable et gardé, affiches locales avec cache et repli panda.
- Limite : affiche intégrée au MKV pas encore extraite.

### 0.3.1 — Porte latérale Windows, audit, installation bureau

- Journal réel : sortie du Job Object refusée par Windows, assistant tué
  avec le groupe. Correctif : assistant créé par le service système
  Windows, tâche planifiée en repli, relance visible dans la session.
- Audit complet du code avec les autres IA, optimisations sûres seulement,
  aucun changement de design ni de comportement : cache d'affiches libéré,
  favori sans reconstruction complète, code mort retiré.
- Installation comme vrai logiciel préparée : dossier programmes de
  l'utilisateur, raccourci bureau Pandia, mise à jour de l'exécutable
  réellement lancé.
- Plantage découvert à l'ouverture d'un film dans la copie installée.

### 0.3.2 — Plantage corrigé, icône panda, dossier propre

- Cause du plantage : verrou interne gardé ouvert pendant la réaffirmation
  de la vitesse, fermeture dès l'arrivée de la durée du film. Corrigé avec
  tests de régression.
- Icône panda sur l'exécutable, la fenêtre et le raccourci bureau ;
  dossier d'installation propre, trois fichiers seulement.
- Durcissements de relecture : chemins absolus exigés pour la mise à jour,
  restauration même si l'ancien exécutable est verrouillé, code mort
  retiré.

### 0.3.3 — Icône par l'outil officiel Windows

- La ressource d'icône fabriquée à la main était rejetée par le linker
  Windows ; remplacée par l'outil officiel du Windows SDK, avec repli sans
  icône plutôt que compilation cassée si l'outil est absent.
- Compilée et lancée chez Redouane depuis son HDD le 15 décembre 2026,
  film ouvert comme avant : **« tout est bon comme avant »**.

### 0.4.0 — Top 10 de l'audit Patina / Vivi / StarPlay (15 décembre 2026)

- Raccourcis clavier complets + aide `?`/`H` : J/L ±10 s, 0–9 pourcentages,
  Page ↑/↓ chapitres, Z/X délai sous-titres, C/V délai audio, N épisode
  suivant, S passer l'intro, I informations, `,`/`.` image par image.
- Glisser-déposer depuis l'Explorateur : vidéo lue, sous-titre ajouté et
  choisi, dossier ouvert en Bibliothèque, voile « Déposez pour lire ».
- Délai sous-titres et audio ±0,1 s, mémorisé par fichier.
- Chapitres : graduations sur la progression, menu liste, saut direct.
- Épisode suivant automatique dans le même dossier (même série), bouton
  « Suivant » dans la pilule et touche N.
- Sous-titres externes appariés localement (même nom, langue, épisode,
  dossier `Subs/`), ajoutés sans Internet.
- Historique récent en tête de Bibliothèque, barre de progression sur
  les affiches en cours de lecture.
- Affiche intégrée MKV (attachment) et MP4 (`covr`) extraite par
  parseurs maison bornés, cache local, aucune dépendance nouvelle.
- Miniatures au survol de la progression : second mpv invisible dans un
  thread, cache disque borné à 200 images, désactivable dans le menu.
- OSD discret (volume, délai, chapitre, intro passée), menu
  Informations média (codec, résolution, images perdues, décodage),
  bouton « Passer l'intro » dans les chapitres d'intro/générique.
- Design inchangé : pilule lisible, sidebar En cours/Bibliothèque/Favoris,
  panda.
- Poussée sur `main` après accord explicite de Redouane le 15 décembre
  2026 à 23 h 31 (commit `38917d5`), récupérée et lancée chez lui,
  retour positif sur les nouvelles intégrations. Restent à prouver en
  détail chez lui : miniatures, glisser-déposer, chapitres, épisode
  suivant, RAM du second mpv.
- Relecture battle royale (Gemini, Groq, Cohere) appliquée : pas de
  miniature périmée, JPEG de miniature complet puis renommé, chapitres
  réessayés si mpv les livre après la durée, ouverture sans scan disque
  sur l'interface, second mpv libéré quand l'option est coupée ou qu'un
  autre film s'ouvre, caches d'affiches atomiques.
- Tests Linux : `cargo check` et `cargo test` verts, 64 tests passés,
  2 ignorés (Windows + vraie DLL + vrai MKV requis).

### 0.4.1 — Cascade d'affiches automatique (16 décembre 2026)
- Affiche automatique sans compte, sans clé, sans serveur Pandia :
  locale/intégrée, TVmaze (séries), AniList (anime), Wikipedia FR/EN
  (films, titre + année stricts), micro-moteur d'images DuckDuckGo en
  renfort désactivable (menu « Affiches automatiques »), image extraite
  du film en secours hors-ligne.
- Seuls titre propre et année sont envoyés, jamais le chemin du fichier.
  Cache local persistant, cache négatif 30 jours seulement si une source
  a répondu (hors-ligne = nouvel essai plus tard), téléchargements bornés
  et vérifiés (magic bytes, JPEG/PNG complets), thread arrière-plan.
- Client HTTPS léger `ureq` + rustls, aucune autre dépendance.
- Battle royale : Groq, Kilo, Z.AI consultés avant code, relecture Groq
  et Cohere après code ; corrections retenues appliquées.
- Contexte : Redouane a refusé toute dépendance à une clé TMDB
  personnelle ou à un compte utilisateur ; Pandia open source doit
  trouver l'affiche tout seul et vivre sans lui. Son idée de
  micro-moteur d'images caché, invisible et réservé aux affiches, est
  le renfort désactivable ci-dessus.
- Poussée sur `main` après accord le 16 décembre 2026 à 00 h 04
  (commit `7e1a949`), récupérée chez Redouane. Affiche Clayface
  trouvée mais zoomée (voir 0.4.2).

### 0.4.2 — Affiche entière, plus de zoom (16 décembre 2026)
- Cause trouvée sur Clayface : Wikipedia renvoyait un logo paysage
  500x167, affiché en `cover` dans un cadre portrait = lettres zoomées.
- Affiches en-tête et Bibliothèque en `contain` : affiche entière
  visible, fond sombre + copie atténuée derrière pour des bandes
  harmonieuses, design gardé.
- Toutes les sources en ligne rejettent désormais les images non
  portrait (ratio hors 0,50–0,85 ou trop petites), dimensions lues
  dans l'en-tête PNG/JPEG/WebP sans décoder. Anciens caches invalides
  purgés automatiquement, la cascade cherche alors la vraie affiche
  (micro-moteur) ou l'image du film.
- Conseil IA consulté au maximum : Gemini, Groq, OpenRouter, Cohere,
  Z.AI, Cloudflare ont répondu ; NVIDIA NIM erreur, Kilo réponse vide.
  Convergence : contain + rejet ratio + fond sombre. Avis cover écartés
  car ils reproduisent le zoom refusé par Redouane.
- Poussée sur `main` après accord le 16 décembre 2026
  (commit `2938f91`). Essai du bouton Mettre à jour chez Redouane :
  `git pull` ensuite « Already up to date », compilation manuelle
  réussie en 2 min 02 ; relance automatique complète toujours non
  prouvée formellement.
- **Validé chez Redouane le 16 décembre 2026 à 00 h 28** : affiche
  Clayface entière en haut à gauche et en Bibliothèque.

### 0.4.3 — Mise à jour prouvée, cahier des charges dédié (16 décembre 2026)
- Gros audit mise à jour + `docs/CAHIER_MISE_A_JOUR.md` : flux complet,
  hors Job, handshake, staging, DLL, rollback, preuve prête, journal,
  cas `cargo run` vs installé, antivirus, échecs.
- Battle royale : conseil IA 7/7 (Gemini, Groq, Cohere, Z.AI, Kilo,
  NVIDIA NIM, OpenRouter) + recherche Microsoft/GitHub. Verdict :
  garder l'assistant hors Job, rejeter `self-replace` +
  `DETACHED_PROCESS` comme système complet.
- **Repli direct sans breakaway supprimé** : échappement du Job
  prouvé (breakaway, tâche planifiée interactive, WMI assistant
  seulement) ou refus propre, Pandia reste ouvert.
- **Preuve prête** : la nouvelle version écrit nonce + PID + version
  + libmpv après fenêtre créée et chargement libmpv tenté ;
  l'assistant attend 30 s max, sinon rollback. Fini le simple
  « vivant 5 s » et le PID deviné par nom d'image comme preuve.
- Sauvegarde et rollback **exe + `libmpv-2.dll`** ensemble,
  réessais bornés sur verrou antivirus, verrou anti double mise
  à jour, manifeste d'état du swap, journal enrichi.
- Poussée sur `main` après accord (commit `66c2549`), récupérée chez
  Redouane ; compilation d'abord bloquée par l'ancienne instance
  verrouillant l'exe (`Accès refusé`), résolue par fermeture complète.
- **Validée chez Redouane le 16 décembre 2026 à 01 h 08** : 0.4.3
  affichée, affiche Clayface entière, son, avance/recul, miniature
  au survol, glisser-déposer Explorateur, tout fonctionne. Le vrai
  test bouton Mettre à jour reste pour la prochaine version :
  fermeture, compilation, réouverture automatique prouvée au journal.

### 0.4.4 — Refactoring, ménage sans changement (16 décembre 2026)
- Demande de Redouane : audit architecture + cahier des charges
  (`docs/CAHIER_REFACTORING.md`) avec les IA, puis ménage code sans
  changer fonction, design ni comportement.
- Audit : architecture saine, aucun code mort prouvé, `main()` point
  de pression, cycle `library ↔ posters` différé. Battle royale :
  Groq, OpenRouter, Cohere, Kilo complets, Cloudflare partiel ;
  crate unique, feuilles d'abord, Slint/update en dernier.
- Mécanique seulement : helpers purs `format_clock`,
  `header_subtitle`, `library_status` déplacés vers `logic.rs` avec
  tests ; `hold_seek`, `set_speed_ui`, `set_delay_labels`
  dédupliqués ; `embedded_image_extension` renommée ; affiche
  intégrée MKV/MP4 en `library/embedded.rs` (`library.rs`
  1 623 → 1 309 lignes) ; commentaires périmés corrigés.
- Zones à risque intactes : `update.rs`, `mpv.rs`, design Slint.
- Tests Linux : `cargo check` et `cargo test` verts, 72 tests passés,
  2 ignorés Windows/DLL.
- Poussée sur `main` après accord (commit `a3923e6`). **Vrai test
  bouton Mettre à jour réussi chez Redouane le 16 décembre 2026
  vers 01 h 26** : depuis la 0.4.3 ouverte, clic **Mettre à jour**,
  Pandia s'est fermée, a compilé, puis **s'est rouverte toute
  seule en 0.4.4**, version confirmée par Redouane. La mise à
  jour automatique de bout en bout est enfin prouvée.
- Défaut repéré par Redouane pendant ce test, capture à l'appui :
  une **fenêtre console noire** visible (titre chemin `AppData`)
  pendant la mise à jour. Corrigé en 0.4.5 ci-dessous.

### 0.4.5 — Fenêtre console noire supprimée (16 décembre 2026, poussée et rouverte chez Redouane)
- Cause : sans attribut `windows_subsystem`, l'exe Rust est en
  subsystem **console** ; lancé sans terminal parent (tâche
  planifiée de l'assistant de mise à jour, relance automatique,
  double-clic), Windows lui alloue une console noire visible.
  L'assistant étant une copie temporaire du même exe, il montrait
  la même fenêtre pendant toute la compilation.
- Correctif à la source, idiome Slint documenté :
  `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`
  en tête de `main.rs`. Release = application graphique, aucune
  console quel que soit le lanceur ; debug garde la console pour
  les diagnostics. Aucun design, aucune fonction, aucun
  comportement changé ; le protocole de mise à jour prouvé en
  0.4.3 → 0.4.4 est intact.
- Audit de tous les lancements de processus : enfants console
  (git, cargo, schtasks, powershell, tasklist, taskkill) déjà en
  `CREATE_NO_WINDOW` seul ; entrée standard explicitement coupée
  (`Stdio::null`) pour git/cargo ; lancement détaché de
  l'assistant/relance inchangé (`CREATE_NO_WINDOW` y serait
  ignoré par Windows, combiné à `DETACHED_PROCESS`).
- Contrepartie assumée : en release, messages console et panics
  invisibles ; le journal `%TEMP%\pandia-update.log` fait foi.
- Transition honnête : la mise à jour 0.4.4 → 0.4.5 sera encore
  pilotée par l'assistant 0.4.4 (console), la fenêtre noire peut
  donc apparaître **une dernière fois** pendant cette
  compilation ; la 0.4.5 relancée, et toutes les suivantes,
  n'en montreront plus.
- Tests Linux : `cargo check` et `cargo test` verts, 72 tests
  passés, 2 ignorés Windows/DLL. Poussée après accord (commit
  `2ae7106`) : première tentative échouée (fermeture 60 s),
  deuxième réussie, réouverture en 0.4.5 confirmée chez Redouane,
  film lisible.

### 0.4.6 — Écran de chargement de la mise à jour (16 décembre 2026, poussée et validée en lecture)
- Fini l'attente devant rien : au clic **Mettre à jour**, un
  overlay plein cadre s'affiche instantanément dans le lecteur
  (carte bleu nuit `#101826` sur fond `#1d2a42`, jamais de noir,
  panda détouré incrusté dans un
  halo, titre, texte de phase `#93a3b8`, pourcentage entier
  au-dessus d'une barre bleue `#3b9bff` 420×10 rayon 5 sur piste
  `#ffffff33`, bordure `#3b9bff66`, reflet discret en tête).
  Clics, molette et clavier sont avalés pendant l'écran.
- L'assistant `--self-update` ouvre la même carte dans sa propre
  fenêtre Slint **avant le handshake**, protocole en thread de
  travail, boucle Slint principale, fermeture de la fenêtre
  interdite pendant le travail. Échec Slint = mise à jour
  continuée sans fenêtre, journalisée. Aucune console, hors Job
  Object, handshake, rollback et preuve prête inchangés.
- Progression réelle et monotone, jamais de recul : clic 5 %,
  décision 10 %, assistant + handshake 15 %, lecteur fermé 20 %,
  pull 25 → 35 %, compilation asymptote douce plafond 75 %
  (τ ~45 s), terminée 80 %, installation 85 → 90 %, relance
  92 %, survie 95 %, preuve 98 %, 100 % seulement après preuve
  + 2 s. Rollback : pourcentage gelé, texte de restauration.
  « Déjà à jour » complète la barre en douceur.
- Animation : timer 16 ms, lissage exponentiel τ = 375 ms,
  dt borné à 50 ms, vitesse max 60 %/s, pourcentage en plancher.
  Cahier complet : `docs/CAHIER_ECRAN_CHARGEMENT.md`.
- Fermeture du lecteur renforcée côté assistant : après 12 s de
  grâce (les filets du lecteur ont eu leur chance), parent
  toujours vivant terminé seulement si son PID porte encore le
  nom d'image de l'exécutable cible ; PID réutilisé jamais tué,
  image invérifiable = abandon à 60 s comme avant, le tout
  journalisé.
- Transition honnête : la mise à jour 0.4.5 → 0.4.6 sera encore
  pilotée par l'assistant 0.4.5, **sans écran de chargement**
  (ni overlay, ni fenêtre) ; l'écran complet apparaît dès la
  mise à jour suivante.
- Asset panda détouré versionné en texte base64
  (`assets/panda_transparent.b64.txt`, le push snapshot GitHub
  n'accepte que l'UTF-8), décodé par `build.rs` sans dépendance
  en PNG généré ignoré par Git, identique octet pour octet.
- Tests Linux : `cargo check` et `cargo test` verts, 79 tests
  passés (+7 monotonie/mapping/lissage/fermeture), 2 ignorés
  Windows/DLL. Poussée après accord (commit `9c75419`) ;
  installation mouvementée (ancienne instance verrouillant l'exe),
  puis 0.4.6 validée chez Redouane : version, film, affiche
  entière. Écran panda vu à la mise à jour suivante (0.4.7).

### 0.4.7 — Fermeture fiable (16 décembre 2026, poussée et validée)
- Audit complet (`docs/CAHIER_FERMETURE.md`) : sortie normale
  coincée dans le détachement des DLL libmpv/GPU (fenêtre cachée
  zombie), teardown mpv hors contexte OpenGL courant et callback
  jamais coupé, croix sans watchdog, identité du parent vérifiée
  par PowerShell/`tasklist` en une seule tentative (échec =
  abandon 60 s), `taskkill` par PID en course contre la
  réutilisation, aucune instance unique ni énumération des
  anciennes instances, preuve de relance par nom d'image.
  Conseil IA 7/8 convergent + sources Microsoft/Slint/mpv ;
  Reddit/X/Stack Overflow sans résultat pertinent.
- Identité en faisceau, nouveau module `rust/src/process.rs`,
  FFI Win32 sans dépendance : PID + création FILETIME + chemin
  et fichier exe + SID + session. Parent transmet son identité,
  assistant ouvre le handle avant le handshake, grâce courte
  6 s, terminaison sur le handle revérifié, sortie prouvée,
  abandon 15 s. Plus aucun `tasklist`/`taskkill`. Handshake
  lui-même vérifié par identité de la copie temporaire.
- Watchdogs : croix (4 s), handshake de mise à jour (3 s),
  sortie finale (5 s), terminaison du processus par lui-même
  après sauvegarde de la reprise, plus aucun `exit(0)` de filet.
  Teardown mpv : callback coupé, contexte de rendu libéré
  seulement au teardown GL, fuite volontaire sinon.
- Anciennes instances (même fichier exe ou détentrices de
  `libmpv-2.dll`) énumérées avant tirage, avant remplacement et
  avant relance : même utilisateur/session fermées en douceur
  `WM_CLOSE` puis de force vérifiée ; autre utilisateur/session
  jamais tué, abandon propre avant remplacement ; invérifiable
  bloqueur journalisé.
- Instance unique du lecteur (mutex `Local\` de session,
  assistant exclu) : second lancement transmet le film au
  lecteur ouvert et sort proprement.
- Swap par renommages (`.new` → cible, ancien → `.previous`
  sauvegarde), relance sans doublon prouvée par identité et PID
  nouveau, commandes externes toutes bornées (git, compilation
  30 min, schtasks, PowerShell).
- Écran de chargement panda 0.4.6, couleurs, progression,
  rollback, journal et absence de console noire inchangés.
- Transition honnête : la première installation 0.4.7 reste
  pilotée par l'ancien assistant (ancien protocole une dernière
  fois) ; le protocole complet vaut dès la mise à jour suivante.
- Relecture Gemini + Groq intégrée (identité de relance
  capturée et exigée avant tout tir, parent ancien validé
  contre la cible, handles RAII, ouverture en deux temps).
  Tests Linux : `cargo check` et `cargo test` verts, 85 tests
  passés (+6 identité/fermeture), 2 ignorés Windows/DLL.
  Poussée après accord (commit `c6f8cc6`), **validée chez
  Redouane** : écran panda instantané au clic, barre smooth,
  réouverture toute seule en 0.4.7, film et affiche validés.
