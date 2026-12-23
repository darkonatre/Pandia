//! Accessibilité Windows UIA / Narrator via Slint + AccessKit.
//!
//! La feature Slint `accessibility` seule ne suffit pas :
//! AccessKit conserve dans l'arbre UIA les nœuds en
//! `opacity: 0`. Chaque surface masquée par fondu a donc une
//! visibilité retardée (`*-shown`) qui retire vraiment le
//! nœud une fois le fondu terminé, et les contrôles portent
//! un rôle, un libellé propre et la même action que le clic.
//! Les pandas décoratifs et les glyphes internes sont en
//! `accessible-role: none` pour éviter les doublons lus par
//! Narrator. Preuve réelle = arbre UIA sous Windows ; ces
//! gardes source empêchent seulement les régressions
//! silencieuses (feature retirée, surface revenue en opacité
//! seule, OSD live dupliqué, lignes redevenues de simples
//! chaînes sans sémantique).

#[cfg(test)]
mod tests {
    const UI: &str = include_str!("../ui/app.slint");
    const CARGO: &str = include_str!("../Cargo.toml");
    const MAIN: &str = include_str!("main.rs");

    fn ui() -> String {
        UI.replace("\r\n", "\n")
    }

    #[test]
    fn feature_accessibility_slint_activee() {
        assert!(CARGO.contains("\"accessibility\""),
                "feature Slint accessibility absente de Cargo.toml");
    }

    #[test]
    fn surfaces_fermees_hors_arbre_uia() {
        let ui = ui();
        // Visibilité retardée : fermé = absent de l'arbre,
        // pas seulement transparent.
        for needle in [
            "visible: root.home-shown;",
            "visible: root.music-shown;",
            "visible: root.title-shown;",
            "visible: root.osc-a11y-shown;",
            "visible: root.seek-bubble-shown;",
            "visible: root.notice-a11y-shown;",
            "visible: root.fs-status-shown;",
            "visible: root.shown;",
            "shown: root.playlist-shown;",
            "shown: root.settings-shown;",
            "visible: root.menu-bar-shown;",
            "visible: root.url-shown && !root.has-media;",
            "visible: root.url-shown && root.has-media;",
            "visible: root.delete-shown;",
        ] {
            assert!(ui.contains(needle), "visibilité retardée absente : {needle}");
        }
    }

    #[test]
    fn controles_principaux_annotes() {
        let ui = ui();
        for needle in [
            // Accueil + transport + outils OSC.
            "accessible-label: root.lang-en ? \"Open a file…\"",
            "\"Playback controls\"",
            "\"Previous\"",
            "\"Next\"",
            // Curseurs réels, pas des boutons déguisés.
            "accessible-role: slider;",
            "accessible-value: root.pos-secs;",
            "accessible-value-maximum: root.dur-secs;",
            "if (root.has-media && root.osc-shown) { root.seek-rel(10); }",
            "if (root.has-media && root.osc-shown) { root.seek-rel(-10); }",
            "accessible-value-maximum: root.volume-max;",
            "accessible-action-set-value(value) => {",
            // Menus : état coché/déplié/sélectionné porté.
            "accessible-checkable: item.checkable;",
            "accessible-label: item.accessible-label;",
            "accessible-item-selectable:\n                            (root.playlist-mode && !item.header)\n                            || (root.history-mode && !item.header);",
            "accessible-checked: item.checked;",
            "accessible-expandable: item.has-submenu;",
            "accessible-item-selected: i == root.selected;",
            // Sidebar : onglets, lignes typées, largeur.
            "accessible-role: tab-list;",
            "accessible-role: AccessibleRole.tab;",
            "accessible-label: item.accessible-label;",
            "accessible-checkable: item.checkable;",
            "accessible-label: item.accessible-label;",
            "accessible-item-selectable:\n                            (root.playlist-mode && !item.header)\n                            || (root.history-mode && !item.header);",
            "accessible-label: (root.lang-en ? \"Sidebar width: \" : \"Largeur de la sidebar : \") + root.title;",
            "root.sidebar-set-width(root.width-setting + 10)",
            // Prise bas playlist musique : curseur nommé.
            "accessible-label: root.lang-en ? \"Music playlist height\"",
            "root.music-list-set-height(root.music-list-h + 10)",
            // Modales : champs nommés, unités radio, boutons.
            "accessible-role: text-input;",
            "accessible-role: radio-group;",
            "accessible-role: radio-button;",
            "\"Move this file to the trash?\"",
            "\"Search the inspector\"",
            "\"About Pandia\"",
        ] {
            assert!(ui.contains(needle), "annotation absente : {needle}");
        }
    }

    #[test]
    fn osd_live_unique_et_erreurs_modales_live() {
        let ui = ui();
        // Une seule copie OSD annoncée (les copies accueil /
        // modale sont en none), plus l'erreur rognage,
        // l'erreur delogo, la notice de la fenêtre
        // Réglages séparée et les pieds compteurs des
        // fenêtres Journal et Inspecteur séparées, plus le
        // bandeau mise à jour (une seule de ses deux
        // instances accueil/lecture est visible à la fois),
        // progression de téléchargement réseau et les
        // trois compteurs de recherche (playlist,
        // sidebar Historique, fenêtre Historique : une
        // seule surface de recherche visible à la fois
        // dans la fenêtre principale) :
        // neuf régions live dans la source : les trois
        // compteurs de recherche partagent le composant
        // DebouncedLiveCount (une seule déclaration).
        assert_eq!(ui.matches("accessible-live-region: polite;").count(), 9,
                   "régions live dupliquées ou perdues");
        assert!(ui.contains("accessible-label: root.notice;"),
                "OSD live doit lire la notice courante, pas le texte de fondu");
    }

    #[test]
    fn recherche_compteur_live_et_pastilles_clavier() {
        let ui = ui();
        // Compteurs de recherche annoncés en direct sur
        // les trois surfaces, sans voler le focus.
        for needle in [
            "playlist-search-count := DebouncedLiveCount {",
            "history-search-count := DebouncedLiveCount {",
            "history-window-search-count := DebouncedLiveCount {",
        ] {
            let at = ui.find(needle).expect(needle);
            assert!(ui[at..at + 300].contains("pending-label:"),
                    "compteur sans libellé en attente : {needle}");
        }
        // Débounce : annonce seulement après 600 ms de
        // stabilité, effacement immédiat sans compte
        // périmé annoncé.
        for needle in [
            "component DebouncedLiveCount inherits Text {",
            "interval: 600ms;",
            "debounce-timer.restart();",
            "root.announced-label = root.pending-label;",
            "root.announced-label = \"\";",
        ] {
            assert!(ui.contains(needle),
                    "débouce compteur absent : {needle}");
        }
        // Pastilles de recherches récentes et boutons
        // effacer focalisables au clavier (Tab, Entrée /
        // Espace), focus visible en fond accent ou bord,
        // gardes identiques au clic sur chaque surface.
        for needle in [
            "playlist-chip-focus := FocusScope {",
            "playlist-clear-recent-focus := FocusScope {",
            "history-chip-focus := FocusScope {",
            "history-clear-recent-focus := FocusScope {",
            "chip-focus := FocusScope {",
            "playlist-chip-focus.has-focus",
            "history-chip-focus.has-focus",
            "chip-focus.has-focus",
        ] {
            assert!(ui.contains(needle),
                    "pastille clavier absente : {needle}");
        }
    }

    #[test]
    fn lignes_panneau_typees_pas_des_chaines() {
        let ui = ui();
        assert!(ui.contains("in-out property <[PanelRow]> playlist-items: [];"));
        assert!(ui.contains("in-out property <[PanelRow]> settings-items: [];"));
        assert!(ui.contains("in property <[PanelRow]> items: [];"));
        assert!(!ui.contains("property <[string]> playlist-items"),
                "playlist-items redevenu [string] : sémantique perdue");
        for needle in [
            "accessible-label: string,",
            "checkable: bool,",
            "has-submenu: bool,",
            "shortcut: string,",
        ] {
            assert!(ui.contains(needle), "champ sémantique absent : {needle}");
        }
    }

    #[test]
    fn rust_alimente_la_semantique() {
        for needle in [
            "accessible_label: if it.separator",
            "checkable: it.checked.is_some(),",
            "has_submenu: !it.submenu.is_empty(),",
            "fn panel_row(",
            "SettingKind::Bool",
            "scope_reason_lang(",
            "app.set_pos_secs(pos_secs);",
            "app.set_dur_secs(dur_secs);",
            "app.on_sidebar_set_width(move |panel, width| {",
            "app.on_music_list_set_height(move |height| {",
        ] {
            assert!(MAIN.contains(needle), "alimentation Rust absente : {needle}");
        }
    }

    #[test]
    fn pandas_decoratifs_hors_arbre() {
        let ui = ui();
        // Chaque image panda décorative est retirée de
        // l'arbre : aucun « image » sans nom lu par Narrator.
        let mut total = 0;
        for (index, _) in ui.match_indices("panda_transparent.png") {
            total += 1;
            let from = index.saturating_sub(400);
            assert!(ui[from..index].contains("accessible-role: none;"),
                    "panda décoratif exposé à UIA près de l'octet {index}");
        }
        assert!(total >= 5, "images panda introuvables ({total})");
    }
    #[test]
    fn pilules_haut_distinctes_et_cartes_entieres() {
        let ui = ui();
        // Pilules haut droite : mêmes actions que les
        // outils OSC, libellés Narrator distincts, et
        // absentes de l'arbre sous 1150 × k (conditionnel
        // Slint, pas une opacité).
        for needle in [
            "\"Picture in picture, top bar\"",
            "\"Mini / PiP, barre du haut\"",
            "\"Chapters, top bar\"",
            "\"Chapitres, barre du haut\"",
            "\"Quick settings, top bar\"",
            "\"Réglages rapides, barre du haut\"",
            "root.width >= 1150px * root.k;",
            "if root.top-tools-shown: HorizontalLayout {",
        ] {
            assert!(ui.contains(needle), "pilule haut : {needle}");
        }
        // Carte récents et ligne compacte : la zone
        // cliquable couvre toute la carte/ligne, le
        // cercle lecture 36 (24 en compact) n'est qu'un
        // dessin, jamais la seule cible.
        for needle in [
            "row-touch := TouchArea {",
            "compact-row-touch := TouchArea {",
            "accessible-label: row.accessible-label;",
            "width: 36px;",
            "width: 82px; height: 46px;",
        ] {
            assert!(ui.contains(needle), "carte accueil : {needle}");
        }
        // Voile bas renforcé (contraste sur affiche
        // claire, audit conseil 23 déc.).
        assert!(ui.contains("#10101299 42%"),
                "voile carte revenu au dégradé faible");
        assert!(ui.contains("#101012e6 100%"),
                "voile carte revenu au dégradé faible");
    }

    #[test]
    fn surfaces_visibles_principales_anglaises() {
        // Modales URL/édition/corbeille, pied playlist,
        // filtre Journal : visible = même langue que
        // Narrator, jamais français en dur.
        let ui = ui();
        for needle in [
            "text: root.lang-en ? \"Open a URL\" : \"Ouvrir une adresse\";",
            "text: root.lang-en ? \"Cancel\" : \"Annuler\";",
            "text: root.lang-en ? \"Open\" : \"Ouvrir\";",
            "text: root.lang-en ? \"Confirm\" : \"Valider\";",
            "text: root.lang-en ? \"Move this file to the trash?\"",
            "text: root.lang-en ? \"Move to trash\" : \"Mettre à la corbeille\";",
            "text: root.lang-en ? \"Clear except current\" : \"Vider sauf en cours\";",
            "text: root.lang-en ? \"Info\" : \"Infos\";",
        ] {
            assert!(ui.contains(needle), "surface visible non traduite : {needle}");
        }
        for gone in [
            "text: \"Ouvrir une adresse\";",
            "text: \"Annuler\";",
            "text: \"Vider sauf en cours\";",
            "text: \"Infos\";",
        ] {
            assert!(!ui.contains(gone), "texte français en dur revenu : {gone}");
        }
        // OSD volume/vitesse et boucle menu suivent la langue.
        for needle in ["Muted · volume", "Volume: {}", "Speed: {}×",
                       "confirmation_message_lang("] {
            assert!(MAIN.contains(needle), "OSD non traduit : {needle}");
        }
    }
}
