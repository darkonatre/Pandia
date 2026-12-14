# Prompt complémentaire animations pour Gemini (à envoyer après sa réponse étape 3, demandé par l’utilisateur le 14 déc. 2026)

Complément à l'étape 3 — animations façon Apple sous Windows, demandé explicitement par l'utilisateur : il veut des animations smooth (fluides) comme sur Mac, adaptées à Windows. Les fenêtres, panneaux et menus ne doivent pas apparaître d'un coup : ouvertures/fermetures douces, belles, mais jamais lentes ni gênantes, et sans nuire à la priorité machines modestes / RAM très faible.

À intégrer au design de l'étape 3 :
- Menus et listes déroulantes (audio, sous-titres, vitesse, options) : apparition en fondu + léger glissement/échelle depuis le bouton, disparition rapide.
- Panneau latéral droit (playlist/réglages/bibliothèque) : glissement fluide depuis la droite avec fondu.
- Contrôleur flottant : apparition/disparition douce en fondu + léger déplacement vertical ; jamais de clignotement.
- Fenêtre principale et vues (bibliothèque ↔ lecteur) : transition douce à l'ouverture et au changement de vue ; plein écran sans à-coup visible si possible.
- Boutons : micro-retour visuel au survol/clic, sobre.
- Durées courtes : environ 120 à 220 ms, courbes d'accélération douces (ease-out), jamais d'animation qui retarde l'action de l'utilisateur ; si l'utilisateur clique vite, l'animation s'interrompt proprement.
- Performance obligatoire : animer uniquement opacité et position/échelle, jamais de flou animé ni de recalcul de layout coûteux, aucune animation en boucle, aucun timer permanent ; en mode « machine modeste » ou si Windows demande de réduire les animations, animations raccourcies ou désactivées en gardant le même design.
- Option dans les réglages : animations activées/désactivées.
- Livrer le code complet des fichiers modifiés, expliquer le coût CPU/RAM de chaque animation, et lister les tests Windows un par un, y compris la fluidité pendant une lecture 1080p/4K.
