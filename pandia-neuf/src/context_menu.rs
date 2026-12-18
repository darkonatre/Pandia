//! Menu contextuel du clic droit sur la vidéo, façon IINA :
//! modèle pur et testable.
//!
//! Aucune action nouvelle : le menu ne fait que reprendre, par
//! `id`, des éléments déjà construits par
//! [`crate::menus::build_menus`] (libellés, coches, grisés et
//! sous-menus dynamiques réels), donc déjà classés dans le
//! registre `actions::classify_menu_id` et déjà dispatchés par
//! `main.rs` (« zéro action morte »). Un id absent de
//! l'instantané est simplement omis plutôt qu'affiché mort.
//!
//! La géométrie est bornée dans la fenêtre : le panneau
//! s'ouvre au point du clic, décalé vers l'intérieur près des
//! bords, jamais hors écran. La garde d'ouverture refuse
//! l'accueil (pas de média) et toute modale ouverte : le clic
//! droit ne doit ni traverser une modale ni mettre en pause.

use crate::menus::{find_item, Menu, MenuContext, MenuItem};

/// Id du menu contextuel dans la liste des menus (à côté des
/// familles Pandia, Fichier, Lecture…).
pub const CONTEXT_MENU_ID: &str = "contexte";

/// Titre affiché en tête du panneau (bleu Pandia côté
/// interface, panda détouré à côté).
pub const CONTEXT_MENU_TITLE: &str = "Pandia";

/// Libellé sentinelle passé au gestionnaire de familles de
/// `main.rs` pour ouvrir le menu contextuel : aucune famille
/// de la barre ne porte ce nom, donc aucun conflit possible.
pub const OPEN_CONTEXT_SENTINEL: &str = "contexte-video";

/// Groupes d'ids repris des menus existants, dans l'ordre
/// d'un menu contextuel de lecteur : lecture, fenêtre,
/// pistes, image, puis capture/inspecteur/préférences. Un
/// séparateur n'est inséré qu'entre deux groupes non vides.
const GROUPS: &[&[&str]] = &[
    &[
        "lecture.pause",
        "lecture.fichier_suivant",
        "lecture.fichier_precedent",
    ],
    &["video.plein_ecran", "video.pip", "video.mode_musique"],
    &["audio.piste", "audio.muet", "sous_titres.piste"],
    &["video.format", "video.rognage"],
    &[
        "lecture.capture",
        "fenetre.inspecteur",
        "pandia.preferences",
    ],
];

fn separator(index: usize) -> MenuItem {
    MenuItem {
        id: format!("contexte.sep.{index}"),
        stable_key: None,
        label: String::new(),
        shortcut: None,
        enabled: false,
        checked: None,
        submenu: Vec::new(),
        separator: true,
    }
}

/// Compose le menu contextuel depuis un instantané de menus
/// déjà construit (même contexte, mêmes coches/grisés que la
/// barre de menus). Les éléments sont clonés tels quels :
/// sous-menus de pistes, format et rognage compris.
pub fn context_menu_from_menus(menus: &[Menu]) -> Menu {
    let mut items: Vec<MenuItem> = Vec::new();
    let mut seen: Vec<&str> = Vec::new();
    let mut separator_index = 0usize;
    for group in GROUPS {
        let mut group_items: Vec<MenuItem> = Vec::new();
        for id in *group {
            if seen.contains(id) {
                continue;
            }
            if let Some(item) = find_item(menus, id) {
                seen.push(id);
                group_items.push(item.clone());
            }
        }
        if group_items.is_empty() {
            continue;
        }
        if !items.is_empty() {
            separator_index += 1;
            items.push(separator(separator_index));
        }
        items.extend(group_items);
    }
    Menu {
        id: CONTEXT_MENU_ID.to_string(),
        label: CONTEXT_MENU_TITLE.to_string(),
        items,
    }
}

/// Menu contextuel directement depuis le contexte de menu.
pub fn build_context_menu(ctx: &MenuContext) -> Menu {
    context_menu_from_menus(&crate::menus::build_menus(ctx))
}

/// Le clic droit doit-il ouvrir le menu ? Seulement avec un
/// média en cours et aucune modale ouverte (rognage, delogo,
/// corbeille, édition, adresse, inspecteur, à propos) : ces
/// modales gardent la main, le menu ne s'empile pas dessus.
pub fn should_open_context(has_media: bool, modal_open: bool) -> bool {
    has_media && !modal_open
}

/// Position du panneau contextuel : au point du clic, bornée
/// dans la fenêtre avec une marge. Près du bord droit ou bas,
/// le panneau est décalé vers l'intérieur (comme les menus
/// natifs) plutôt que coupé ou retourné de l'autre côté du
/// curseur. Panneau plus grand que la fenêtre : plaqué à la
/// marge, il défilera. Toute valeur non finie retombe sur la
/// marge : jamais de panneau perdu hors écran.
pub fn clamp_context_position(
    window_w: f32,
    window_h: f32,
    click_x: f32,
    click_y: f32,
    panel_w: f32,
    panel_h: f32,
    margin: f32,
) -> (f32, f32) {
    let sane = |v: f32, fallback: f32| if v.is_finite() { v } else { fallback };
    let margin = sane(margin, 8.0).max(0.0);
    let window_w = sane(window_w, panel_w + 2.0 * margin).max(0.0);
    let window_h = sane(window_h, panel_h + 2.0 * margin).max(0.0);
    let panel_w = sane(panel_w, 0.0).max(0.0);
    let panel_h = sane(panel_h, 0.0).max(0.0);
    let max_x = (window_w - margin - panel_w).max(margin);
    let max_y = (window_h - margin - panel_h).max(margin);
    (
        sane(click_x, margin).clamp(margin, max_x),
        sane(click_y, margin).clamp(margin, max_y),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::{classify_menu_id, MenuActionClass};
    use crate::menus::{build_menus, Sidebar};

    fn media_ctx() -> MenuContext {
        MenuContext {
            has_media: true,
            paused: false,
            playlist_count: 3,
            current_playlist_index: Some(1),
            chapter_count: 2,
            video_track_count: 1,
            audio_track_count: 2,
            subtitle_track_count: 2,
            current_audio_track: Some(0),
            current_subtitle_track: Some(1),
            sidebar: Sidebar::None,
            libmpv_available: true,
            ..MenuContext::default()
        }
    }

    fn leaves(items: &[MenuItem], out: &mut Vec<MenuItem>) {
        for item in items {
            if item.separator {
                continue;
            }
            if item.submenu.is_empty() {
                out.push(item.clone());
            } else {
                leaves(&item.submenu, out);
            }
        }
    }

    #[test]
    fn composition_reprend_les_actions_existantes() {
        let menu = build_context_menu(&media_ctx());
        assert_eq!(menu.id, CONTEXT_MENU_ID);
        assert_eq!(menu.label, "Pandia");
        let ids: Vec<&str> = menu
            .items
            .iter()
            .filter(|item| !item.separator)
            .map(|item| item.id.as_str())
            .collect();
        assert_eq!(
            ids,
            [
                "lecture.pause",
                "lecture.fichier_suivant",
                "lecture.fichier_precedent",
                "video.plein_ecran",
                "video.pip",
                "video.mode_musique",
                "audio.piste",
                "audio.muet",
                "sous_titres.piste",
                "video.format",
                "video.rognage",
                "lecture.capture",
                "fenetre.inspecteur",
                "pandia.preferences",
            ]
        );
        // Séparateurs seulement entre groupes : ni en tête,
        // ni en queue, ni doublés, ids uniques.
        assert!(!menu.items.first().unwrap().separator);
        assert!(!menu.items.last().unwrap().separator);
        let mut all_ids: Vec<&str> =
            menu.items.iter().map(|item| item.id.as_str()).collect();
        let total = all_ids.len();
        all_ids.sort_unstable();
        all_ids.dedup();
        assert_eq!(all_ids.len(), total, "id en double dans le menu contextuel");
        // Coches et libellés viennent de l'instantané : pause
        // en lecture, piste audio courante cochée en cascade.
        let pause = find_item(std::slice::from_ref(&menu), "lecture.pause").unwrap();
        assert_eq!(pause.label, "Mettre en pause");
        assert!(pause.enabled);
        let piste = find_item(std::slice::from_ref(&menu), "audio.piste.1").unwrap();
        assert_eq!(piste.checked, Some(true));
    }

    #[test]
    fn zero_action_morte_dans_tous_les_contextes() {
        let plein = media_ctx();
        let contextes = [
            ("sans_media", MenuContext::default()),
            ("media", plein.clone()),
            (
                "musique",
                MenuContext { music_mode: true, ..plein.clone() },
            ),
            (
                "plein_ecran_pause",
                MenuContext { fullscreen: true, paused: true, ..plein.clone() },
            ),
            (
                "sans_piste",
                MenuContext {
                    audio_track_count: 0,
                    subtitle_track_count: 0,
                    playlist_count: 1,
                    ..plein
                },
            ),
        ];
        for (nom, ctx) in contextes {
            let menu = build_context_menu(&ctx);
            // Parents de cascade classés comme tels, jamais
            // dispatchés.
            for item in menu.items.iter().filter(|i| !i.separator) {
                assert!(
                    classify_menu_id(&item.id).is_some(),
                    "{nom} : id non classé {}",
                    item.id
                );
                if !item.submenu.is_empty() {
                    assert_eq!(
                        classify_menu_id(&item.id),
                        Some(MenuActionClass::ParentCascade),
                        "{nom} : parent {} mal classé",
                        item.id
                    );
                }
            }
            // Toute feuille activable est branchée ou
            // dynamique validée : rien de mort au clic.
            let mut feuilles = Vec::new();
            leaves(&menu.items, &mut feuilles);
            assert!(!feuilles.is_empty(), "{nom} : menu vide");
            for leaf in feuilles.iter().filter(|leaf| leaf.enabled) {
                assert!(
                    matches!(
                        classify_menu_id(&leaf.id),
                        Some(
                            MenuActionClass::Branchee
                                | MenuActionClass::Dynamique(_)
                        )
                    ),
                    "{nom} : feuille activable morte {}",
                    leaf.id
                );
            }
        }
    }

    #[test]
    fn id_absent_omis_plutot_que_mort() {
        // Instantané partiel : seuls les ids présents sont
        // repris, aucun séparateur orphelin.
        let menus = build_menus(&media_ctx());
        let partiel: Vec<Menu> = menus
            .into_iter()
            .filter(|menu| menu.id == "lecture")
            .collect();
        let menu = context_menu_from_menus(&partiel);
        let ids: Vec<&str> = menu.items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "lecture.pause",
                "lecture.fichier_suivant",
                "lecture.fichier_precedent",
                "contexte.sep.1",
                "lecture.capture",
            ]
        );
        let vide = context_menu_from_menus(&[]);
        assert!(vide.items.is_empty());
    }

    #[test]
    fn garde_ouverture_media_sans_modale() {
        assert!(should_open_context(true, false));
        assert!(!should_open_context(false, false));
        assert!(!should_open_context(true, true));
        assert!(!should_open_context(false, true));
    }

    #[test]
    fn position_bornee_dans_la_fenetre() {
        // Au centre : le panneau s'ouvre au clic.
        assert_eq!(
            clamp_context_position(1280.0, 720.0, 400.0, 300.0, 340.0, 300.0, 8.0),
            (400.0, 300.0)
        );
        // Bord droit/bas : décalé vers l'intérieur, jamais coupé.
        assert_eq!(
            clamp_context_position(1280.0, 720.0, 1270.0, 710.0, 340.0, 500.0, 8.0),
            (932.0, 212.0)
        );
        // Coin haut-gauche et clic négatif : marge respectée.
        assert_eq!(
            clamp_context_position(1280.0, 720.0, -50.0, 0.0, 340.0, 500.0, 8.0),
            (8.0, 8.0)
        );
        // Petite fenêtre (carré musique) : panneau plaqué à la
        // marge, il défilera dans la hauteur disponible.
        assert_eq!(
            clamp_context_position(300.0, 300.0, 290.0, 290.0, 276.0, 284.0, 8.0),
            (16.0, 8.0)
        );
        // Valeurs aberrantes : repli sur la marge, pas de NaN.
        let (x, y) = clamp_context_position(
            f32::NAN,
            f32::INFINITY,
            f32::NAN,
            f32::NEG_INFINITY,
            340.0,
            500.0,
            f32::NAN,
        );
        assert!(x.is_finite() && y.is_finite());
        assert_eq!((x, y), (8.0, 8.0));
    }

    #[test]
    fn garde_ui_clic_droit_et_overlay_inerte() {
        let ui = include_str!("../ui/app.slint").replace("\r\n", "\n");
        let main = include_str!("main.rs").replace("\r\n", "\n");
        // Clic droit sur la vidéo (zone vidéo, titre, OSC
        // masquée) et sur l'overlay menu ouvert (déplacer le
        // menu) : bouton droit à l'appui seulement, jamais le
        // clic gauche qui met en pause.
        assert!(
            ui.matches("event.button == PointerEventButton.right").count() >= 4,
            "clic droit vidéo non câblé partout"
        );
        for requis in [
            "callback video-context-menu(float, float);",
            "root.video-context-menu(",
            "menu-context",
            "show-panda: root.menu-context;",
            // Panneau fermé totalement inerte : visible
            // retardé après le fondu + enabled gaté, jamais
            // opacity 0 seule (leçon clics du 18 déc.).
            "visible: root.shown;",
            "shown: root.menu-shown;",
            "enabled: root.open;",
            // Clic extérieur : ferme sans pause.
            "clicked => { root.menu-close(); }",
            // Bleu Pandia et panda détouré gardés dans le menu.
            "color: #3b9bff;",
            "panda_transparent.png",
        ] {
            assert!(ui.contains(requis), "garde UI contextuel absente : {requis}");
        }
        for requis in [
            "on_video_context_menu",
            "should_open_context",
            "OPEN_CONTEXT_SENTINEL",
            "context_menu_from_menus",
            "MenuNav::open_context",
            "clamp_context_position",
        ] {
            assert!(main.contains(requis), "câblage contextuel absent : {requis}");
        }
        // Le gestionnaire du clic droit ne met jamais en
        // pause : ni cycle pause, ni video-click.
        let debut = main
            .find("on_video_context_menu")
            .expect("gestionnaire clic droit");
        let zone = &main[debut..(debut + 1400).min(main.len())];
        assert!(!zone.contains("cycle"), "clic droit qui met en pause");
        assert!(!zone.contains("video_click"), "clic droit qui simule un clic gauche");
    }
}
