//! Proportions IINA -> Windows.
//! 1 pt macOS = 1 px logique Slint ; le DPI Windows (S) est
//! appliqué par Slint, jamais remultiplié ici (pas de double
//! scaling). Hors musique, l'échelle est unique : `k = 1`
//! à toute largeur, donc OSC, chrome, sidebars, état vide,
//! panneaux et menus partagent la même densité. Le mode
//! musique garde son échelle propre, calculée depuis le
//! carré réel dans `main.rs`, et n'utilise pas ce facteur.

pub const OSC_TARGET_W: f32 = 520.0;
pub const OSC_H: f32 = 86.0;
pub const OSC_MIN_W: f32 = 200.0;
pub const OSC_RADIUS: f32 = 8.0;
/// Icônes de la barre flottante remodelée : valeurs
/// relevées seules, glyphes redessinés maison dans
/// app.slint, aucun asset copié. Boutons 32, lecture 40,
/// icônes 16, lecture/pause 26 ; dockée et musique
/// gardent leurs glyphes historiques.
pub const OSC_BTN: f32 = 32.0;
pub const OSC_PLAY_BTN: f32 = 40.0;
pub const OSC_ICON: f32 = 16.0;
pub const OSC_PLAY_ICON: f32 = 26.0;
pub const SIDEBAR_W: f32 = 360.0;
/// Onglets sidebar remodelés : valeurs relevées seules,
/// rendu redessiné maison dans app.slint, aucun asset
/// copié. Texte 14 régulier, indicateur 16x3 rayon 1,5.
pub const SIDEBAR_TAB_INDICATOR_W: f32 = 16.0;
pub const SIDEBAR_TAB_INDICATOR_H: f32 = 3.0;
pub const SIDEBAR_TAB_INDICATOR_R: f32 = 1.5;
/// Contenu des sidebars remodelé Nami (24 déc., valeurs
/// relevées seules, aucun code/asset GPL) : surlignage
/// de ligne rayon 4 jusqu'à 4 px des bords du panneau,
/// aucune carte ni pied, boutons icône rayon 6,
/// en-tête de section 12 semibold secondaire, titre de
/// ligne 13, durée/temps 12, interrupteur 40x20 pouce
/// 12, pouce de curseur rond 20, ouverture 220 ms
/// ease-out et fermeture 200 ms ease-in.
pub const SIDEBAR_ROW_RADIUS: f32 = 4.0;
pub const SIDEBAR_LIST_GUTTER: f32 = 4.0;
pub const SIDEBAR_ICON_BTN_RADIUS: f32 = 6.0;
pub const SIDEBAR_SECTION_FONT: f32 = 12.0;
pub const SIDEBAR_TOGGLE_W: f32 = 40.0;
pub const SIDEBAR_TOGGLE_H: f32 = 20.0;
pub const SIDEBAR_TOGGLE_THUMB: f32 = 12.0;
pub const SIDEBAR_SLIDER_THUMB: f32 = 20.0;
pub const SIDEBAR_OPEN_MS: f32 = 220.0;
pub const SIDEBAR_CLOSE_MS: f32 = 200.0;
/// Menus remodelés : valeurs relevées seules, rendu
/// redessiné maison dans app.slint, aucun code ni
/// asset copié. Panneau menu 8, ligne 4, inset x4 y2
/// concentrique (8 - 4 = 4), hauteur de ligne gardée
/// 28/24. Les panneaux menus, sans ombre, portent
/// clip: true.
pub const MENU_PANEL_RADIUS: f32 = 8.0;
pub const MENU_ROW_RADIUS: f32 = 4.0;
pub const MENU_INSET_X: f32 = 4.0;
pub const MENU_INSET_Y: f32 = 2.0;
/// Réglages complets remodelés Nami (24 déc., valeurs
/// relevées seules, aucun code/asset GPL) : fenêtre
/// 900×640, navigation 210, item 36 texte 14 icône 16
/// pilule accent 3×16, contenu padding 28/8/24,
/// colonne max 720, liste continue sans cartes ni
/// séparateurs, espacement 10, titre/sections 12
/// semibold secondaire, contrôles 32 rayon 4,
/// interrupteur libellé au-dessus rail 40×20 pouce
/// 12, pied bordure 1 bouton min 96, aucune
/// recherche/description/animation de page. Écart :
/// pas d'Enregistrer explicite, application immédiate
/// gardée. Modale texte 8, scrollbar 2 gardés.
pub const SETTINGS_CONTROL_RADIUS: f32 = 4.0;
pub const SETTINGS_MODAL_RADIUS: f32 = 8.0;
pub const SETTINGS_SCROLLBAR_RADIUS: f32 = 2.0;
pub const SETTINGS_NAV_W: f32 = 210.0;
pub const SETTINGS_NAV_ITEM_H: f32 = 36.0;
pub const SETTINGS_NAV_ICON: f32 = 16.0;
pub const SETTINGS_NAV_PILL_W: f32 = 3.0;
pub const SETTINGS_NAV_PILL_H: f32 = 16.0;
pub const SETTINGS_CONTENT_PAD_X: f32 = 28.0;
pub const SETTINGS_CONTENT_PAD_TOP: f32 = 8.0;
pub const SETTINGS_CONTENT_PAD_BOTTOM: f32 = 24.0;
pub const SETTINGS_COLUMN_MAX_W: f32 = 720.0;
pub const SETTINGS_LIST_SPACING: f32 = 10.0;
pub const SETTINGS_SECTION_FONT: f32 = 12.0;
pub const SETTINGS_CONTROL_H: f32 = 32.0;
pub const SETTINGS_TOGGLE_W: f32 = 40.0;
pub const SETTINGS_TOGGLE_H: f32 = 20.0;
pub const SETTINGS_TOGGLE_THUMB: f32 = 12.0;
pub const SETTINGS_FOOTER_BTN_MIN_W: f32 = 96.0;
pub const SIDEBAR_MIN: f32 = 300.0;
pub const SIDEBAR_MAX: f32 = 500.0;
/// Fenêtre au démarrage sans média : 560×440 gardés
/// (ancienne fenêtre d'accueil IINA ; Nami ne publie
/// pas de taille par défaut dans son README/XAML).
pub const EMPTY_W: f32 = 560.0;
pub const EMPTY_H: f32 = 440.0;
/// État vide sans média remodelé Nami (24 déc. 2026,
/// valeurs relevées seules dans le dépôt public,
/// aucun code/asset GPL) : pile centrée, espacement
/// 12, icône 56, titre 16, aide 12, aucun bouton ni
/// carte. Écart Pandia : le panda détouré tient lieu
/// d'icône (opacité 0,65), texte français, couleurs
/// monochromes.
pub const EMPTY_ICON: f32 = 56.0;
pub const EMPTY_SPACING: f32 = 12.0;
pub const EMPTY_TITLE_FONT: f32 = 16.0;
pub const EMPTY_HINT_FONT: f32 = 12.0;
pub const HISTORY_W: f32 = 800.0;
pub const HISTORY_H: f32 = 600.0;
pub const SETTINGS_W: f32 = 900.0;
pub const SETTINGS_H: f32 = 640.0;
pub const MINI_W: f32 = 300.0;

/// Densité des panneaux latéraux (Layout IINA, cahier §5) :
/// valeurs normales historiques et valeurs resserrées de
/// l'interface compacte. Source unique côté Rust ; l'interface
/// Slint porte les mêmes nombres en formules conditionnelles
/// sur `compact-interface`, prouvées par les gardes source
/// des tests ci-dessous. Coupé = actuel strictement inchangé
/// (ligne 34 + espacement 2 = pas 36, onglets 32).
pub const PANEL_ROW_H: f32 = 40.0;
pub const PANEL_ROW_SPACING: f32 = 0.0;
pub const PANEL_ROW_PITCH: f32 = PANEL_ROW_H + PANEL_ROW_SPACING;
pub const PANEL_ROW_FONT: f32 = 13.0;
pub const PANEL_TAB_H: f32 = 34.0;
pub const PANEL_TAB_FONT: f32 = 14.0;
pub const PANEL_HEADER_H: f32 = 36.0;
pub const PANEL_TITLE_FONT: f32 = 18.0;
pub const PANEL_FOOTER_H: f32 = 32.0;
pub const PANEL_FOOTER2_H: f32 = 36.0;
pub const PANEL_FOOTER_FONT: f32 = 14.0;
pub const PANEL_HOVER_BTN: f32 = 28.0;
pub const PANEL_PAD_X: f32 = 16.0;
pub const PANEL_PAD_Y: f32 = 14.0;
pub const PANEL_LAYOUT_SPACING: f32 = 10.0;

pub const COMPACT_ROW_H: f32 = 34.0;
pub const COMPACT_ROW_SPACING: f32 = 0.0;
pub const COMPACT_ROW_PITCH: f32 = COMPACT_ROW_H + COMPACT_ROW_SPACING;
pub const COMPACT_ROW_FONT: f32 = 12.0;
pub const COMPACT_TAB_H: f32 = 28.0;
pub const COMPACT_TAB_FONT: f32 = 13.0;
pub const COMPACT_HEADER_H: f32 = 30.0;
pub const COMPACT_TITLE_FONT: f32 = 14.0;
pub const COMPACT_FOOTER_H: f32 = 28.0;
pub const COMPACT_FOOTER2_H: f32 = 30.0;
pub const COMPACT_FOOTER_FONT: f32 = 13.0;
pub const COMPACT_HOVER_BTN: f32 = 24.0;
pub const COMPACT_PAD_X: f32 = 12.0;
pub const COMPACT_PAD_Y: f32 = 10.0;
pub const COMPACT_LAYOUT_SPACING: f32 = 6.0;

/// Cartes des réglages rapides façon IINA (cahier §5 :
/// contenu en cartes arrondies, libellés gras, grands
/// coins) : lignes plus hautes que la playlist pour
/// remplir le panneau sans vide mort en bas, écart de
/// groupe visible entre cartes, aucun changement de
/// largeur (360 défaut IINA gardé, redimensionnable
/// 300-500). Source unique côté Rust ; Slint porte les
/// mêmes nombres en formules conditionnelles sur le
/// panneau 2, prouvées par les gardes source des tests.
pub const QUICK_ROW_H: f32 = 44.0;
pub const QUICK_ROW_SPACING: f32 = 12.0;
pub const QUICK_ROW_PITCH: f32 = QUICK_ROW_H + QUICK_ROW_SPACING;
pub const QUICK_ROW_FONT: f32 = 13.0;
pub const QUICK_COMPACT_ROW_H: f32 = 36.0;
pub const QUICK_COMPACT_ROW_SPACING: f32 = 10.0;
pub const QUICK_COMPACT_ROW_PITCH: f32 =
    QUICK_COMPACT_ROW_H + QUICK_COMPACT_ROW_SPACING;
pub const QUICK_COMPACT_ROW_FONT: f32 = 12.0;
/// Hauteur du titre de groupe au-dessus de chaque carte
/// des réglages rapides (texte 12/11 px semibold secondaire,
/// aligné bas, respiration avant la carte comprise).
/// Aucune ligne ajoutée : les indices d'action ne bougent
/// pas, le titre vit hors des lignes, dans le budget de
/// densité et de hauteur de contenu défilant.
pub const QUICK_GROUP_TITLE_H: f32 = 30.0;
pub const QUICK_COMPACT_GROUP_TITLE_H: f32 = 24.0;
/// Densité adaptative des cartes quand la sidebar est
/// haute : une fraction seulement du surplus est répartie,
/// moitié en hauteur de ligne et moitié en écart, avec
/// plafonds stricts et réserve basse toujours gardée.
/// Le contenu ne remplit donc jamais tout le viewport et
/// ne paraît pas étiré ; quand il ne tient pas, la
/// densité de base et le défilement restent inchangés.
pub const QUICK_ADAPTIVE_RESERVE: f32 = 28.0;
pub const QUICK_ADAPTIVE_FACTOR: f32 = 0.10;
pub const QUICK_ADAPTIVE_MAX_EXTRA: f32 = 8.0;
pub const QUICK_COMPACT_ADAPTIVE_MAX_EXTRA: f32 = 6.0;
pub const QUICK_EQ_ROW_H: f32 = 186.0;
pub const QUICK_COMPACT_EQ_ROW_H: f32 = 158.0;

/// Densité effective des réglages rapides pour une hauteur
/// de viewport donnée : `(hauteur ligne, écart, pas)`.
/// La ligne égaliseur, plus haute et fixe, est incluse
/// dans le budget avant tout calcul ; l'extra de hauteur
/// ne s'applique qu'aux lignes ordinaires. Formule
/// continue et monotone : aucun seuil, donc aucune
/// oscillation au redimensionnement. Valeurs invalides
/// ou contenu trop grand : densité de base exacte.
pub fn quick_adaptive_density(
    viewport_h: f32,
    rows: usize,
    compact: bool,
    eq_block: bool,
    title_count: usize,
) -> (f32, f32, f32) {
    let (base_h, base_spacing, max_extra, eq_h, title_h) =
        if compact {
            (
                QUICK_COMPACT_ROW_H,
                QUICK_COMPACT_ROW_SPACING,
                QUICK_COMPACT_ADAPTIVE_MAX_EXTRA,
                QUICK_COMPACT_EQ_ROW_H,
                QUICK_COMPACT_GROUP_TITLE_H,
            )
        } else {
            (
                QUICK_ROW_H,
                QUICK_ROW_SPACING,
                QUICK_ADAPTIVE_MAX_EXTRA,
                QUICK_EQ_ROW_H,
                QUICK_GROUP_TITLE_H,
            )
        };
    let base = (base_h, base_spacing, base_h + base_spacing);
    if rows == 0 || !viewport_h.is_finite() || viewport_h <= 0.0 {
        return base;
    }
    let fixed_extra = if eq_block { eq_h - base_h } else { 0.0 };
    let base_content = rows as f32 * base_h
        + (rows - 1) as f32 * base_spacing
        + fixed_extra
        + title_count as f32 * title_h;
    let surplus = viewport_h - QUICK_ADAPTIVE_RESERVE - base_content;
    if surplus <= 0.0 {
        return base;
    }
    let extra = (surplus * QUICK_ADAPTIVE_FACTOR / rows as f32)
        .min(max_extra);
    let row_h = base_h + extra;
    let spacing = base_spacing + extra;
    (row_h, spacing, row_h + spacing)
}

/// Densité adaptative de la playlist quand peu
/// d'éléments laissent un grand vide central en fenêtre
/// haute (défaut écran 22 déc.) : même logique bornée
/// que les réglages rapides, plafonds plus sobres pour
/// rester une liste IINA (ligne 34→41, écart 2→5,5, pas plafonné 46,5 ;
/// compact 28→33, écart 1→3,5, pas 36,5), réserve basse gardée,
/// fraction du surplus seulement. Chapitres, historique,
/// musique dépliée et réglages gardent la base exacte :
/// le miroir Slint ne l'applique qu'en playlist-mode
/// hors music-expanded. Le pas effectif est lu par le
/// glisser, le dépôt et l'auto-défilement, jamais 36 en
/// dur. Formule continue monotone, aucune oscillation.
pub const PLAYLIST_ADAPTIVE_RESERVE: f32 = 28.0;
pub const PLAYLIST_ADAPTIVE_FACTOR: f32 = 0.25;
pub const PLAYLIST_ADAPTIVE_MAX_EXTRA: f32 = 10.0;
pub const PLAYLIST_COMPACT_ADAPTIVE_MAX_EXTRA: f32 = 8.0;
pub const PLAYLIST_ADAPTIVE_SPACING_RATIO: f32 = 0.5;

pub fn playlist_adaptive_density(
    viewport_h: f32,
    rows: usize,
    compact: bool,
) -> (f32, f32, f32) {
    let (base_h, base_spacing, max_extra) = if compact {
        (
            COMPACT_ROW_H,
            COMPACT_ROW_SPACING,
            PLAYLIST_COMPACT_ADAPTIVE_MAX_EXTRA,
        )
    } else {
        (
            PANEL_ROW_H,
            PANEL_ROW_SPACING,
            PLAYLIST_ADAPTIVE_MAX_EXTRA,
        )
    };
    let base = (base_h, base_spacing, base_h + base_spacing);
    if rows == 0 || !viewport_h.is_finite() || viewport_h <= 0.0 {
        return base;
    }
    let base_content = rows as f32 * base_h
        + (rows - 1) as f32 * base_spacing;
    let surplus =
        viewport_h - PLAYLIST_ADAPTIVE_RESERVE - base_content;
    if surplus <= 0.0 {
        return base;
    }
    let extra = (surplus * PLAYLIST_ADAPTIVE_FACTOR
        / rows as f32)
        .min(max_extra);
    let row_h = base_h + extra;
    let spacing =
        base_spacing + extra * PLAYLIST_ADAPTIVE_SPACING_RATIO;
    (row_h, spacing, row_h + spacing)
}

/// Bornes de section d'une ligne des réglages rapides :
/// (première, dernière) de son groupe, par onglet, sans
/// jamais ajouter ni déplacer de ligne (les indices
/// portent les actions). Mise en page : apparence,
/// verres, fenêtre, barre et sidebars, groupes de
/// trois. Vidéo : format, curseurs d'image, réinitialiser.
/// Audio : délai et volume, puis égaliseur entier
/// (profils utilisateur variables en fin de liste).
/// Sous-titres : taille et délai, position, secondaire.
/// Onglet ou indice inconnu : section d'une seule ligne,
/// jamais de groupe inventé.
pub fn quick_section_bounds(tab: i32, index: usize, count: usize)
    -> (bool, bool) {
    if index >= count {
        return (true, true);
    }
    let groups: &[(usize, usize)] = match tab {
        0 => &[(0, 3), (3, 6), (6, 9), (9, 12)],
        1 => &[(0, 3), (3, 9)],
        2 => &[(0, 2), (2, usize::MAX)],
        3 => &[(0, 2), (2, 4), (4, 6)],
        _ => return (true, true),
    };
    for &(start, end) in groups {
        if index >= start && index < end {
            return (index == start,
                    index + 1 == end.min(count));
        }
    }
    (true, true)
}

/// Titre du groupe dont `index` est la première ligne,
/// ou `None` pour toute autre ligne : un titre par section
/// des réglages rapides, FR/EN, aucun titre inventé hors
/// des quatre onglets ou hors liste. Miroir exact de
/// `section-title` dans app.slint, prouvé par gardes source.
pub fn quick_group_title(
    tab: i32,
    index: usize,
    count: usize,
    lang_en: bool,
) -> Option<&'static str> {
    if index >= count
        || !quick_section_bounds(tab, index, count).0
    {
        return None;
    }
    Some(match (tab, index, lang_en) {
        (0, 0, false) => "Apparence",
        (0, 0, true) => "Appearance",
        (0, 3, _) => "Liquid Glass",
        (0, 6, false) => "Fenêtre et animations",
        (0, 6, true) => "Window and animations",
        (0, 9, false) => "Barre et panneaux latéraux",
        (0, 9, true) => "Bar and sidebars",
        (1, 0, false) => "Format et lecture",
        (1, 0, true) => "Format and playback",
        (1, 3, false) => "Ajustements d'image",
        (1, 3, true) => "Image adjustments",
        (2, 0, false) => "Délai et volume",
        (2, 0, true) => "Delay and volume",
        (2, 2, false) => "Égaliseur",
        (2, 2, true) => "Equalizer",
        (3, 0, false) => "Taille et délai",
        (3, 0, true) => "Size and delay",
        (3, 2, false) => "Position principale",
        (3, 2, true) => "Main position",
        (3, 4, false) => "Sous-titre secondaire",
        (3, 4, true) => "Secondary subtitle",
        _ => return None,
    })
}

/// Nombre de titres de groupe d'un onglet pour `count`
/// lignes réelles : budget de densité et de contenu.
pub fn quick_group_title_count(tab: i32, count: usize)
    -> usize {
    (0..count)
        .filter(|&i| {
            quick_group_title(tab, i, count, false).is_some()
        })
        .count()
}

/// État vide centré d'un panneau latéral : titre court
/// et aide utile, FR/EN, selon le contexte réel. Miroir
/// exact de `empty-title` / `empty-hint` dans app.slint,
/// prouvé par gardes source. Aucune action inventée :
/// l'aide ne cite que les boutons déjà présents ou le
/// geste d'effacer la recherche.
pub fn panel_empty_state(
    playlist: bool,
    history: bool,
    chapters: bool,
    searching: bool,
    lang_en: bool,
) -> (&'static str, &'static str) {
    panel_empty_state_favorites(
        playlist, history, chapters, searching, false, lang_en)
}

/// Même état vide, filtre favoris seulement compris :
/// aucun favori visible dit l'étoile à poser ou le
/// filtre à éteindre, jamais « playlist vide » faux.
pub fn panel_empty_state_favorites(
    playlist: bool,
    history: bool,
    chapters: bool,
    searching: bool,
    favorites_only: bool,
    lang_en: bool,
) -> (&'static str, &'static str) {
    if playlist && favorites_only && searching {
        return if lang_en {
            ("No favorite matches this search.",
             "Try another word, or clear the search and the favorites filter.")
        } else {
            ("Aucun favori ne correspond à cette recherche.",
             "Essayez un autre mot, ou effacez la recherche et le filtre favoris.")
        };
    }
    if playlist && favorites_only && !searching {
        return if lang_en {
            ("No favorites here yet.",
             "Star a playlist item, or turn off the favorites filter below.")
        } else {
            ("Aucun favori ici pour l’instant.",
             "Étoilez un élément de la playlist, ou éteignez le filtre favoris ci-dessous.")
        };
    }
    match (history, playlist, chapters, searching, lang_en) {
        (true, _, _, true, false) => (
            "Aucun historique ne correspond à cette recherche.",
            "Essayez un autre mot ou effacez la recherche.",
        ),
        (true, _, _, true, true) => (
            "No history matches this search.",
            "Try another word or clear the search.",
        ),
        (_, true, _, true, false) => (
            "Aucun élément ne correspond à cette recherche.",
            "Essayez un autre mot ou effacez la recherche.",
        ),
        (_, true, _, true, true) => (
            "No playlist item matches this search.",
            "Try another word or clear the search.",
        ),
        (true, _, _, false, false) => (
            "Aucun historique pour l’instant.",
            "Les médias lus apparaîtront ici.",
        ),
        (true, _, _, false, true) => (
            "No history yet.",
            "Media you play will appear here.",
        ),
        (_, true, _, false, false) => (
            "La playlist est vide.",
            "Ajoutez des fichiers ou une liste M3U/M3U8 avec les boutons ci-dessous.",
        ),
        (_, true, _, false, true) => (
            "The playlist is empty.",
            "Add files or an M3U/M3U8 list with the buttons below.",
        ),
        (_, _, true, _, false) => (
            "Aucun chapitre dans ce média.",
            "Les chapitres du fichier apparaîtront ici quand il en contient.",
        ),
        (_, _, true, _, true) => (
            "No chapters in this media.",
            "File chapters will appear here when it has any.",
        ),
        (_, _, _, _, false) => ("Rien ici pour l’instant.", ""),
        (_, _, _, _, true) => ("Nothing here yet.", ""),
    }
}

/// Une densité complète de panneau : le pas (`row_pitch`)
/// est toujours hauteur + espacement, jamais recopié, pour
/// que contenu défilant, glisser playlist, indicateurs de
/// dépôt et auto-défilement disent tous la même chose.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanelDensity {
    pub row_h: f32,
    pub row_spacing: f32,
    pub row_pitch: f32,
    pub row_font: f32,
    pub tab_h: f32,
    pub tab_font: f32,
    pub header_h: f32,
    pub title_font: f32,
    pub footer_h: f32,
    pub footer2_h: f32,
    pub footer_font: f32,
    pub hover_btn: f32,
    pub pad_x: f32,
    pub pad_y: f32,
    pub layout_spacing: f32,
}

pub fn panel_density(compact: bool) -> PanelDensity {
    if compact {
        PanelDensity {
            row_h: COMPACT_ROW_H,
            row_spacing: COMPACT_ROW_SPACING,
            row_pitch: COMPACT_ROW_PITCH,
            row_font: COMPACT_ROW_FONT,
            tab_h: COMPACT_TAB_H,
            tab_font: COMPACT_TAB_FONT,
            header_h: COMPACT_HEADER_H,
            title_font: COMPACT_TITLE_FONT,
            footer_h: COMPACT_FOOTER_H,
            footer2_h: COMPACT_FOOTER2_H,
            footer_font: COMPACT_FOOTER_FONT,
            hover_btn: COMPACT_HOVER_BTN,
            pad_x: COMPACT_PAD_X,
            pad_y: COMPACT_PAD_Y,
            layout_spacing: COMPACT_LAYOUT_SPACING,
        }
    } else {
        PanelDensity {
            row_h: PANEL_ROW_H,
            row_spacing: PANEL_ROW_SPACING,
            row_pitch: PANEL_ROW_PITCH,
            row_font: PANEL_ROW_FONT,
            tab_h: PANEL_TAB_H,
            tab_font: PANEL_TAB_FONT,
            header_h: PANEL_HEADER_H,
            title_font: PANEL_TITLE_FONT,
            footer_h: PANEL_FOOTER_H,
            footer2_h: PANEL_FOOTER2_H,
            footer_font: PANEL_FOOTER_FONT,
            hover_btn: PANEL_HOVER_BTN,
            pad_x: PANEL_PAD_X,
            pad_y: PANEL_PAD_Y,
            layout_spacing: PANEL_LAYOUT_SPACING,
        }
    }
}

/// Densité OSC + menus de l'interface compacte (cahier
/// §2/§5/§6 : paddings OSC flottante haut 14 → 10 compact,
/// bas 8 → 5, écart inter-rangées 8, boutons 24, rangée
/// progression 13 : 14+24+8+13+8 = 67, compact
/// 10+24+8+13+5 = 60, les deux hauteurs relevées).
/// Dockée et menus gardent leur géométrie, seuls les
/// respirations compactes s'y resserrent. Source unique
/// côté Rust ; Slint porte les mêmes nombres en
/// propriétés dérivées de `compact-interface`, prouvées
/// par les gardes source.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChromeDensity {
    /// Hauteur OSC flottante (deux rangées).
    pub osc_float_h: f32,
    /// Hauteur OSC dockée (rangée unique).
    pub osc_dock_h: f32,
    /// Padding haut = Y de la rangée transport, flottante.
    pub osc_row_y: f32,
    /// Hauteur de la rangée transport flottante (boutons
    /// 24 relevés, écart 8 jusqu'à la progression).
    pub osc_row_h: f32,
    /// Y de la rangée transport/outils/volume, dockée.
    pub osc_dock_row_y: f32,
    /// Hauteur de la rangée progression/temps.
    pub osc_seek_h: f32,
    /// Marge basse sous la rangée progression, flottante.
    pub osc_pad_bottom: f32,
    /// Y de la rangée progression, dockée.
    pub osc_dock_seek_y: f32,
    /// Hauteur de la barre de menus Pandia.
    pub menu_bar_h: f32,
    /// Fonte des libellés de la barre de menus.
    pub menu_bar_font: f32,
    /// Hauteur d'une ligne de menu déroulant/contextuel.
    pub menu_row_h: f32,
    /// Fonte d'une ligne de menu.
    pub menu_row_font: f32,
    /// Hauteur de la zone basse musique permanente
    /// (96 normal, 88 compact : titre/artiste, contrôles
    /// et progression toujours visibles, règle n°3).
    pub music_bottom_h: f32,
    /// Y de la rangée progression dans la zone basse
    /// musique (72 normal, 66 compact).
    pub music_seek_y: f32,
    /// Hauteur minimale de la pilule OSD (cahier §9).
    pub osd_pill_min_h: f32,
    /// Facteur hauteur de ligne/texte de la pilule OSD.
    pub osd_pill_text_factor: f32,
    /// Padding vertical total de la pilule OSD (8+8 relevé
    /// §9, 6+6 en compact) : hauteur = ligne + padding.
    pub osd_pill_pad_v: f32,
    /// Hauteur ajoutée à la pilule quand la barre de
    /// progression OSD est montrée.
    pub osd_bar_extra_h: f32,
}

pub fn chrome_density(compact: bool) -> ChromeDensity {
    if compact {
        ChromeDensity {
            osc_float_h: 76.0,
            osc_dock_h: 38.0,
            osc_row_y: 6.0,
            osc_row_h: 36.0,
            osc_dock_row_y: 4.0,
            osc_seek_h: 24.0,
            osc_pad_bottom: 6.0,
            osc_dock_seek_y: 11.0,
            menu_bar_h: 32.0,
            menu_bar_font: 13.0,
            menu_row_h: 24.0,
            menu_row_font: 13.0,
            music_bottom_h: 88.0,
            music_seek_y: 66.0,
            osd_pill_min_h: 36.0,
            osd_pill_text_factor: 1.2,
            osd_pill_pad_v: 12.0,
            osd_bar_extra_h: 11.0,
        }
    } else {
        ChromeDensity {
            osc_float_h: OSC_H,
            osc_dock_h: 44.0,
            osc_row_y: 8.0,
            osc_row_h: 40.0,
            osc_dock_row_y: 7.0,
            osc_seek_h: 28.0,
            osc_pad_bottom: 8.0,
            osc_dock_seek_y: 14.0,
            menu_bar_h: 44.0,
            menu_bar_font: 14.0,
            menu_row_h: 28.0,
            menu_row_font: 14.0,
            music_bottom_h: 96.0,
            music_seek_y: 72.0,
            osd_pill_min_h: 40.0,
            osd_pill_text_factor: 1.2,
            osd_pill_pad_v: 16.0,
            osd_bar_extra_h: 14.0,
        }
    }
}

impl ChromeDensity {
    /// Y du haut de l'OSC dockée en haut : titre fin 40 +
    /// barre de menus, jamais un 68 recopié qui survivrait
    /// au resserrement de la barre.
    pub fn osc_top_y(&self) -> f32 {
        self.menu_bar_h
    }

    /// X du panneau déroulant d'une famille de menus :
    /// directement sous son titre dans la barre, comme
    /// les menus natifs macOS/IINA (capture Redouane du
    /// 22 déc. 2026 : Aide restait à gauche). Même
    /// géométrie que la barre en Slint : marge 12 × k,
    /// familles espacées de 4 × k, resserrées par
    /// `menu-scale` quand la réserve droite de la ligne
    /// fusionnée (épingle + boutons fenêtre,
    /// window_chrome.rs) ne laisserait plus la place ;
    /// en musique/mini, marge 4 et dix familles égales
    /// sur la largeur avant cette réserve. Borné à
    /// droite pour que le panneau reste dans la
    /// fenêtre, jamais avant 8.
    pub fn menu_family_x(&self, _family: i32, win_w: f32,
                         panel_w: f32, k: f32,
                         _music_or_mini: bool) -> f32 {
        // Bouton unique : panneau ancré sous le hamburger.
        (12.0 * k.max(0.1)).min((win_w - panel_w - 8.0).max(8.0)).max(8.0)
    }

    /// Libellés courts des familles quand la ligne est
    /// resserrée (état vide 560 : échelle ≈ 0,59, libellés
    /// pleins élidés illisibles, capture Redouane du
    /// 22 déc. 2026) ou en musique/mini. Même seuil que
    /// `menu-short` en Slint ; le clic et Narrator
    /// gardent toujours le nom complet.
    pub fn menu_short_labels(scale: f32,
                             music_or_mini: bool) -> bool {
        music_or_mini || !scale.is_finite() || scale < 0.9
    }

    /// Titre du média dans la ligne unique : visible
    /// seulement si la place après les menus laisse au
    /// moins 180 pt au titre avant vitesse et réserve
    /// droite, jamais écrasé contre les boutons.
    pub fn title_in_bar(win_w: f32, menus_end: f32,
                        reserve: f32, speed_w: f32) -> bool {
        win_w.is_finite() && menus_end.is_finite()
            && win_w - menus_end - reserve - speed_w >= 180.0
    }

    /// Hauteur totale d'un panneau de menu natif :
    /// marges 2 + 2, aucun en-tête répété, lignes en px
    /// logiques non gonflées par le facteur proportionnel
    /// de la fenêtre (le zoom Windows s'applique déjà).
    /// Même formule que `MenuPanel` en Slint. Le paramètre
    /// Séparateurs en demi-rangée de 9, comme les menus natifs.
    pub fn menu_panel_h(&self, rows: usize, separators: usize) -> f32 {
        let separators = separators.min(rows);
        2.0 * MENU_INSET_Y
            + (rows - separators) as f32 * self.menu_row_h
            + separators as f32 * 9.0
    }

    /// Largeur d'un panneau de menu : 320 px logiques au
    /// plus, jamais plus que la fenêtre moins ses marges,
    /// sans rupture à un seuil (carré musique compris).
    pub fn menu_panel_w(win_w: f32) -> f32 {
        if win_w.is_finite() {
            (win_w - 24.0).clamp(0.0, 320.0)
        } else {
            320.0
        }
    }

    /// Y de la rangée progression dans l'OSC flottante :
    /// hauteur − marge basse − rangée, jamais recopié.
    pub fn osc_seek_y(&self) -> f32 {
        self.osc_float_h - self.osc_pad_bottom - self.osc_seek_h
    }

    /// Hauteur de la pilule OSD pour une taille de texte
    /// (réglage 10–24, assaini) : même formule que la
    /// propriété `osd-pill-h` en Slint, jamais recopiée.
    pub fn osd_pill_h(&self, text_size: f32, bar_shown: bool) -> f32 {
        let text = if text_size.is_finite() {
            text_size.clamp(10.0, 24.0)
        } else {
            20.0
        };
        (text * self.osd_pill_text_factor + self.osd_pill_pad_v)
            .max(self.osd_pill_min_h)
            + if bar_shown { self.osd_bar_extra_h } else { 0.0 }
    }

    /// Marge sous la rangée progression dans la zone
    /// basse musique : 11 normal, 9 compact, jamais
    /// négative.
    pub fn music_bottom_pad(&self) -> f32 {
        (self.music_bottom_h - self.music_seek_y - 13.0).max(0.0)
    }
}

/// Chrome haut (titre fin + barre de menus Windows) en
/// mode musique façon IINA (cahier §8 : boutons macOS
/// masqués, pochette pleine zone au-dessus des 96 du bas).
/// Le survol ordinaire de la pochette ne fait plus surgir
/// titre/menus sur l'image : ils ne reviennent que si le
/// pointeur touche le bord haut (révélation type barre de
/// menus macOS) ou si un menu de famille est ouvert (F10,
/// clic sur une famille révélée) — le menu contextuel
/// clic droit, lui, ne ressuscite pas la barre. Hors
/// musique, rien ne change. Même formule en Slint
/// (`chrome-wanted`), prouvée par la garde source.
pub fn music_chrome_wanted(
    music_mode: bool,
    revealed: bool,
    menu_family_open: bool,
) -> bool {
    !music_mode || revealed || menu_family_open
}

/// Bande du bord haut qui révèle le chrome musique
/// (px logiques × k) et seuil bas qui le referme :
/// hystérésis volontaire — révélé, le chrome tient tant
/// que le pointeur reste dans titre + menus + 8 de marge
/// (76 = 40 + 28 + 8, densité normale ; en compact la
/// barre fait 24, la marge absorbe l'écart), sinon il se
/// refermerait dès la descente vers une famille.
pub const MUSIC_CHROME_REVEAL_Y: f32 = 8.0;
pub const MUSIC_CHROME_HIDE_Y: f32 = 76.0;

/// Nouvel état de révélation selon le Y du pointeur
/// (px logiques fenêtre) : bord haut = révélé, sous le
/// chrome = refermé, entre les deux = état gardé.
/// Y aberrant = état gardé, jamais un basculement inventé.
pub fn music_chrome_reveal_update(revealed: bool, mouse_y: f32, k: f32) -> bool {
    if !mouse_y.is_finite() {
        return revealed;
    }
    let k = sidebar_k(k);
    if mouse_y <= MUSIC_CHROME_REVEAL_Y * k {
        true
    } else if mouse_y > MUSIC_CHROME_HIDE_Y * k {
        false
    } else {
        revealed
    }
}

/// Chrome du haut en lecture (tests écran 22-24 déc.
/// 2026, conseil 24 déc. : barre opaque gardée en
/// fenêtre normale, immersion en maximisé). Plein
/// écran film : masqué au repos même OSC visible et
/// même en pause, révélé au bord haut, menu de famille
/// ou OSC dockée haut. Fenêtre maximisée en lecture :
/// même masquage, mais la pause ramène le chrome
/// (Menu et boutons Windows sans geste secret).
/// Fenêtre normale et état vide : chrome suit l'OSC, la
/// pause et l'absence de média. Musique/mini gardent
/// leur propre révélation (`chrome_wanted` côté
/// Slint, passé ici en paramètre). Même formule en
/// Slint (`top-chrome-visible`), garde source à l'appui.
#[allow(clippy::too_many_arguments)]
pub fn top_chrome_visible(
    chrome_wanted: bool,
    fullscreen: bool,
    maximized: bool,
    paused: bool,
    has_media: bool,
    music_mode: bool,
    mini_mode: bool,
    revealed: bool,
    menu_family_open: bool,
    osc_visible: bool,
    osc_position: i32,
) -> bool {
    if !chrome_wanted {
        return false;
    }
    if has_media && !music_mode && !mini_mode
        && (fullscreen || (maximized && !paused))
    {
        revealed || menu_family_open || osc_position == 2
    } else {
        osc_visible || !has_media || paused || osc_position == 2
    }
}

/// Révélation du chrome plein écran : mêmes seuils et
/// hystérésis que la musique (bord haut 8 × k, referme
/// sous 76 × k), état séparé côté Slint.
pub fn top_chrome_reveal_update(revealed: bool, mouse_y: f32, k: f32) -> bool {
    music_chrome_reveal_update(revealed, mouse_y, k)
}

/// Échelle unique hors musique. L'ancien facteur viewport
/// (1,27 à 1920) gonflait OSC, chrome et sidebars pendant
/// que l'état vide, les panneaux et les menus déroulants
/// restaient en pixels fixes : deux densités dans la même
/// fenêtre, écart fondamental relevé à l'écran le
/// 23 décembre 2026. L'API est conservée pour ne toucher
/// aucune formule Slint ; le retour arrière éventuel est
/// cette seule fonction. Le mode musique ne passe pas
/// ici : son `k` vient du carré réel (voir `main.rs`).
pub fn proportion_k(_window_w: f32) -> f32 {
    1.0
}

/// Largeur OSC : cible IINA à l'échelle unique, resserrée
/// seulement si la fenêtre l'exige (marge 16 px logiques
/// de chaque côté).
pub fn osc_width(window_w: f32) -> f32 {
    let target = OSC_TARGET_W * proportion_k(window_w);
    target.min((window_w - 32.0).max(OSC_MIN_W.min(window_w.max(0.0))))
}

/// Nombre de zones OSC atteignables au clavier : les
/// treize zones d'infobulle, indices 0..12 dans l'ordre
/// prev/play/next, musique (muet, playlist, pochette,
/// retour), durée, volume, outils (PiP, playlist,
/// mode musique, réglages rapides, plein écran).
/// L'interface publie le
/// masque des zones présentes dans le mode courant
/// (`osc-focus-mask` dans app.slint, source unique
/// `osc-focus-available`) ; ce modèle pur ne fait que
/// naviguer dedans.
pub const OSC_FOCUS_ZONES: i32 = 14;

/// Pas Tab (Maj+Tab si `shift`) dans les boutons OSC :
/// depuis -1 (lecteur), entre sur la première zone
/// atteignable, ou la dernière en Maj+Tab ; avance en
/// sautant les zones absentes du masque ; sortir des
/// deux bouts rend -1, le clavier revient au lecteur
/// (Espace redevient lecture/pause), jamais de piège
/// ni de bouclage. Masque vide ou indice aberrant :
/// -1, aucun focus inventé.
pub fn osc_focus_step(current: i32, shift: bool, mask: u32) -> i32 {
    let mask = mask & ((1u32 << OSC_FOCUS_ZONES) - 1);
    if mask == 0 {
        return -1;
    }
    let mut i = if (0..OSC_FOCUS_ZONES).contains(&current) {
        current
    } else if shift {
        OSC_FOCUS_ZONES
    } else {
        -1
    };
    loop {
        i += if shift { -1 } else { 1 };
        if !(0..OSC_FOCUS_ZONES).contains(&i) {
            return -1;
        }
        if mask & (1u32 << i) != 0 {
            return i;
        }
    }
}

pub fn sidebar_width(requested: f32) -> f32 {
    if requested.is_finite() { requested.clamp(SIDEBAR_MIN, SIDEBAR_MAX) } else { SIDEBAR_W }
}

/// Facteur `k` assaini pour les conversions du glisser :
/// hors musique il vaut 1 ; en musique il peut suivre le
/// carré réel, borné ici pour ne jamais diviser par zéro
/// ni accepter un facteur aberrant venu de l'interface.
fn sidebar_k(k: f32) -> f32 {
    if k.is_finite() { k.clamp(1.0, 1.38) } else { 1.0 }
}

/// Largeur affichée de la sidebar (px logiques) : réglage
/// × k, plafonnée à 90 % de la fenêtre, comme dans
/// `ui/app.slint`. Le plafond ne modifie jamais le réglage.
pub fn sidebar_display_width(setting: f32, k: f32, window_w: f32) -> f32 {
    if !window_w.is_finite() || window_w <= 0.0 {
        return 0.0;
    }
    (sidebar_width(setting) * sidebar_k(k)).min(window_w * 0.9)
}

/// Nouvelle valeur du réglage `interface.sidebar_width`
/// pendant/après un glisser du bord gauche, en unités de
/// réglage (300–500, arrondie au px). `delta_px` est le
/// déplacement horizontal du pointeur en px logiques depuis
/// le début du glisser (négatif = vers la gauche = plus
/// large) ; divisé par `k` car l'affichage vaut réglage × k.
///
/// Plafond fenêtre : on ne peut pas élargir au-delà de ce
/// que la fenêtre affiche (90 % / k), donc aucune valeur
/// invisible n'est persistée. Mais si le réglage de départ
/// dépasse déjà ce plafond (petite fenêtre), il n'est pas
/// écrasé au plafond : rétrécir suit le pointeur depuis la
/// valeur de départ, élargir ne dépasse pas le départ.
/// Fenêtre si étroite que même le minimum 300 est plafonné
/// à l'écran (carré musique 300) : glisser inerte, valeur
/// de départ rendue telle quelle, rien d'invisible persisté.
pub fn sidebar_drag_width(start: f32, delta_px: f32, k: f32, window_w: f32) -> f32 {
    sidebar_drag_width_side(start, delta_px, k, window_w, false)
}

/// Même glisser, sidebar à gauche façon IINA (panneau
/// Layout, position gauche/droite) : le bord libre est à
/// droite du panneau, tirer vers la droite élargit — signe
/// du delta inversé, toutes les autres bornes identiques
/// (conversion k, plafond 90 % sans écrasement, carré
/// musique inerte).
pub fn sidebar_drag_width_side(
    start: f32,
    delta_px: f32,
    k: f32,
    window_w: f32,
    left: bool,
) -> f32 {
    sidebar_drag_width_dual(start, delta_px, k, window_w, left, 0.0)
}

/// Même glisser quand l'autre sidebar est aussi ouverte
/// (deux sidebars simultanées façon IINA) : le plafond
/// tient compte de la largeur affichée de l'autre panneau,
/// le total des deux ne dépasse jamais 90 % de la fenêtre,
/// donc aucune largeur invisible n'est persistée. Autre
/// panneau fermé (`other_display_w = 0`) : historique exact.
pub fn sidebar_drag_width_dual(
    start: f32,
    delta_px: f32,
    k: f32,
    window_w: f32,
    left: bool,
    other_display_w: f32,
) -> f32 {
    let delta_px = if left { -delta_px } else { delta_px };
    let start = sidebar_width(start);
    if !delta_px.is_finite() || !window_w.is_finite() || window_w <= 0.0 {
        return start;
    }
    let other = if other_display_w.is_finite() {
        other_display_w.clamp(0.0, window_w * 0.9)
    } else {
        0.0
    };
    let k = sidebar_k(k);
    let cap = ((window_w * 0.9 - other) / k).floor();
    if cap < SIDEBAR_MIN {
        return start;
    }
    let upper = cap.min(SIDEBAR_MAX).max(start);
    (start - delta_px / k).round().clamp(SIDEBAR_MIN, upper)
}

/// Un emplacement de sidebar ouverte : côté choisi par
/// famille et largeur réglée propre à la famille
/// (300–500, défaut 360 chacune, comme les deux positions
/// IINA §5). `None` = famille fermée.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidebarSlot {
    pub left: bool,
    pub setting: f32,
}

/// Géométrie des deux sidebars simultanées façon IINA
/// (cahier §5 : Playlist/Chapitres d'un côté, Réglages
/// rapides de l'autre, positions par famille). Même côté
/// choisi pour les deux familles : elles se rangent côte à
/// côte sans se recouvrir, playlist contre le bord de la
/// fenêtre et réglages vers la vidéo — jamais de
/// superposition. Largeurs affichées : réglage × k chacune,
/// total plafonné à 90 % de la fenêtre par réduction
/// proportionnelle des deux (le rapport des largeurs
/// choisies est gardé, aucune ne disparaît avant l'autre) ;
/// un seul panneau ouvert = plafond historique 90 % exact.
/// Zone vidéo = ce qui reste entre les totaux gauche et
/// droit. Source unique pour l'interface Slint (mêmes
/// formules), l'OSC dockée/flottante, la bulle seek,
/// l'heure plein écran et les marges bord-à-bord.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DualSidebarLayout {
    pub playlist_x: f32,
    pub playlist_w: f32,
    pub settings_x: f32,
    pub settings_w: f32,
    pub left_total: f32,
    pub right_total: f32,
    pub video_x: f32,
    pub video_w: f32,
}

pub fn dual_sidebar_layout(
    window_w: f32,
    k: f32,
    playlist: Option<SidebarSlot>,
    settings: Option<SidebarSlot>,
) -> DualSidebarLayout {
    if !window_w.is_finite() || window_w <= 0.0 {
        return DualSidebarLayout::default();
    }
    let k = sidebar_k(k);
    let desired = |slot: Option<SidebarSlot>| {
        slot.map(|s| sidebar_width(s.setting) * k).unwrap_or(0.0)
    };
    let (want_p, want_s) = (desired(playlist), desired(settings));
    let total_want = want_p + want_s;
    let cap = window_w * 0.9;
    let scale = if total_want > cap && total_want > 0.0 {
        cap / total_want
    } else {
        1.0
    };
    let (playlist_w, settings_w) = (want_p * scale, want_s * scale);
    let left_total = (if playlist.is_some_and(|s| s.left) {
        playlist_w
    } else {
        0.0
    }) + (if settings.is_some_and(|s| s.left) {
        settings_w
    } else {
        0.0
    });
    let right_total = (if playlist.is_some_and(|s| !s.left) {
        playlist_w
    } else {
        0.0
    }) + (if settings.is_some_and(|s| !s.left) {
        settings_w
    } else {
        0.0
    });
    // Playlist contre le bord, réglages vers la vidéo quand
    // les deux familles partagent un côté.
    let playlist_x = match playlist {
        Some(s) if s.left => 0.0,
        Some(_) => window_w - playlist_w,
        None => 0.0,
    };
    let settings_x = match settings {
        Some(s) if s.left => {
            if playlist.is_some_and(|p| p.left) {
                playlist_w
            } else {
                0.0
            }
        }
        Some(_) => {
            window_w
                - settings_w
                - if playlist.is_some_and(|p| !p.left) {
                    playlist_w
                } else {
                    0.0
                }
        }
        None => 0.0,
    };
    DualSidebarLayout {
        playlist_x,
        playlist_w,
        settings_x,
        settings_w,
        left_total,
        right_total,
        video_x: left_total,
        video_w: (window_w - left_total - right_total).max(0.0),
    }
}

/// État des deux emplacements de panneaux : playlist/
/// chapitres (1) et famille Réglages (2 rapides, 3
/// historique, un seul des deux à la fois dans son
/// emplacement). `focus` = dernier panneau ouvert ou
/// touché, celui que le clavier (Échap, flèches historique,
/// sélection playlist, menu contextuel clavier) vise ;
/// fermer le panneau focalisé rend le focus à l'autre
/// encore ouvert, jamais à un panneau fermé.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DualPanels {
    pub playlist_open: bool,
    pub settings_panel: i32,
    pub focus: i32,
}

impl DualPanels {
    pub fn any_open(self) -> bool {
        self.playlist_open || self.settings_panel != 0
    }

    pub fn is_open(self, panel: i32) -> bool {
        match panel {
            1 => self.playlist_open,
            2 => self.settings_panel == panel,
            _ => false,
        }
    }

    /// Ouvre (ou remplace dans son emplacement) un panneau
    /// sans toucher à l'autre famille ; il prend le focus.
    pub fn open(mut self, panel: i32) -> Self {
        match panel {
            1 => self.playlist_open = true,
            2 => self.settings_panel = panel,
            _ => return self,
        }
        self.focus = panel;
        self
    }

    /// Bascule d'un panneau : ouvert = fermé lui seul,
    /// fermé = ouvert sans fermer l'autre famille.
    pub fn toggle(self, panel: i32) -> Self {
        if self.is_open(panel) {
            self.close(panel)
        } else {
            self.open(panel)
        }
    }

    pub fn close(mut self, panel: i32) -> Self {
        match panel {
            1 => self.playlist_open = false,
            2 => {
                if self.settings_panel == panel {
                    self.settings_panel = 0;
                }
            }
            _ => {}
        }
        if !self.is_open(self.focus) {
            self.focus = if self.playlist_open {
                1
            } else {
                self.settings_panel
            };
        }
        self
    }

    pub fn close_all(self) -> Self {
        Self::default()
    }

    /// Un clic dans un panneau ouvert lui donne le focus
    /// clavier ; un panneau fermé ne le prend jamais.
    pub fn focus_panel(mut self, panel: i32) -> Self {
        if self.is_open(panel) {
            self.focus = panel;
        }
        self
    }

    /// Échap ferme un seul niveau : le panneau focalisé
    /// d'abord, l'autre au second Échap. `None` = aucun
    /// panneau, l'appelant garde son sens suivant (plein
    /// écran).
    pub fn escape(self) -> Option<Self> {
        if self.focus != 0 && self.is_open(self.focus) {
            Some(self.close(self.focus))
        } else if self.playlist_open {
            // Focus incohérent (ne devrait pas arriver) :
            // un seul niveau quand même, jamais tout fermer.
            Some(self.close(1))
        } else if self.settings_panel != 0 {
            Some(self.close(self.settings_panel))
        } else {
            None
        }
    }
}

/// Position de la barre OSC flottante déplaçable façon
/// IINA (cahier §2 : position centre 0,5 / bas 0,1 de la
/// vidéo, drag + aimantation centre 5 pt). Stockée en
/// fractions : centre horizontal dans la zone vidéo
/// restante (sidebar ouverte comprise, la barre ne passe
/// jamais sous le panneau) et bord bas dans la hauteur de
/// fenêtre. Défaut = historique exact (centrée, bord bas à
/// 90 % de la hauteur). Dockée et musique : position fixe,
/// jamais déplaçable.
pub const OSC_DEFAULT_CENTER_FRAC: f32 = 0.5;
pub const OSC_DEFAULT_BOTTOM_FRAC: f32 = 0.9;
/// Aimantation relevée au cahier : 5 pt, échelle `k`
/// comme les autres mesures OSC (460 × k). Même seuil
/// pour le centre horizontal (cahier §2) et pour le bord
/// bas par défaut à 90 % : retrouver la position IINA au
/// glisser sans viser au pixel, repère bleu affiché tant
/// que l'aimant tient.
pub const OSC_SNAP_CENTER_PT: f32 = 5.0;

/// Fractions assainies : non finies = défaut IINA, sinon
/// bornées 0–1. L'affichage borne en plus la barre entière
/// dans la zone/fenêtre (voir `osc_drag_position`), donc
/// aucune valeur persistée ne peut la perdre hors écran.
pub fn osc_position_sanitized(center_frac: f32, bottom_frac: f32) -> (f32, f32) {
    (
        if center_frac.is_finite() {
            center_frac.clamp(0.0, 1.0)
        } else {
            OSC_DEFAULT_CENTER_FRAC
        },
        if bottom_frac.is_finite() {
            bottom_frac.clamp(0.0, 1.0)
        } else {
            OSC_DEFAULT_BOTTOM_FRAC
        },
    )
}

/// Nouvelle position pendant/après un glisser du fond de la
/// barre flottante. `delta_x`/`delta_y` : déplacement du
/// pointeur en px logiques depuis la prise. Le centre suit
/// le pointeur, s'aimante exactement au centre de la zone
/// à 5 pt × k près (cahier §2), et reste borné pour que la
/// barre entière tienne dans la zone vidéo ; le bord bas
/// suit le pointeur, s'aimante exactement au bord bas par
/// défaut (90 % de la hauteur) au même seuil quand la
/// barre y tient entière, et reste borné pour que la barre
/// entière tienne dans la hauteur de fenêtre (jamais sous
/// le bord bas, jamais au-dessus du haut). Zone ou fenêtre
/// invalide, delta aberrant : position de départ assainie
/// rendue telle quelle, rien d'inventé.
#[allow(clippy::too_many_arguments)]
pub fn osc_drag_position(
    start_center_frac: f32,
    start_bottom_frac: f32,
    delta_x: f32,
    delta_y: f32,
    zone_w: f32,
    window_h: f32,
    osc_w: f32,
    osc_h: f32,
    k: f32,
) -> (f32, f32) {
    let (center, bottom, _, _) = osc_drag_position_snapped(
        start_center_frac,
        start_bottom_frac,
        delta_x,
        delta_y,
        zone_w,
        window_h,
        osc_w,
        osc_h,
        k,
    );
    (center, bottom)
}

/// Même glisser, avec l'état des deux aimants pour les
/// repères visuels : `(centre, bord bas, aimant centre,
/// aimant bas)`. Un aimant n'est dit tenu que si la
/// position rendue est exactement la position aimantée
/// après bornes : barre trop haute pour le bord bas par
/// défaut ou entrées invalides = aucun repère mensonger.
#[allow(clippy::too_many_arguments)]
pub fn osc_drag_position_snapped(
    start_center_frac: f32,
    start_bottom_frac: f32,
    delta_x: f32,
    delta_y: f32,
    zone_w: f32,
    window_h: f32,
    osc_w: f32,
    osc_h: f32,
    k: f32,
) -> (f32, f32, bool, bool) {
    let start = osc_position_sanitized(start_center_frac, start_bottom_frac);
    if !delta_x.is_finite()
        || !delta_y.is_finite()
        || !zone_w.is_finite()
        || !window_h.is_finite()
        || !osc_w.is_finite()
        || !osc_h.is_finite()
        || zone_w <= 0.0
        || window_h <= 0.0
        || osc_w < 0.0
        || osc_h < 0.0
    {
        return (start.0, start.1, false, false);
    }
    // Delta aberrant mais fini (coordonnée système
    // corrompue) : borné bien au-delà de tout écran, le
    // clamp final décide, aucun dépassement flottant.
    let delta_x = delta_x.clamp(-100_000.0, 100_000.0);
    let delta_y = delta_y.clamp(-100_000.0, 100_000.0);
    let seuil = OSC_SNAP_CENTER_PT * sidebar_k(k);
    let mut center_px = start.0 * zone_w + delta_x;
    let snap_center = (center_px - zone_w / 2.0).abs() <= seuil;
    if snap_center {
        center_px = zone_w / 2.0;
    }
    let half = osc_w / 2.0;
    let center_px = if half * 2.0 >= zone_w {
        zone_w / 2.0
    } else {
        center_px.clamp(half, zone_w - half)
    };
    let default_bottom_px = OSC_DEFAULT_BOTTOM_FRAC * window_h;
    let mut bottom_px = start.1 * window_h + delta_y;
    // Aimant bas seulement si la barre tient entière
    // au-dessus du bord par défaut : sinon la borne
    // déplacerait la barre et le repère mentirait.
    let snap_bottom = (bottom_px - default_bottom_px).abs() <= seuil
        && default_bottom_px >= osc_h.min(window_h);
    if snap_bottom {
        bottom_px = default_bottom_px;
    }
    let bottom_px = bottom_px.clamp(osc_h.min(window_h), window_h);
    (
        center_px / zone_w,
        bottom_px / window_h,
        snap_center && center_px == zone_w / 2.0,
        snap_bottom && bottom_px == default_bottom_px,
    )
}

/// Famille de sidebar au sens du panneau Layout IINA
/// (cahier §5 : « Sidebar Position — Settings / Playlist
/// and Chapters / Plugins », choix gauche/droite pour
/// chaque famille, affichées simultanément). Pas de
/// plugins (hors périmètre) : deux familles
/// réelles, jamais un choix Plugins inerte. Le panneau
/// Playlist/Chapitres (1) suit sa propre position ; les
/// réglages rapides (2), l'historique (3) et les Réglages
/// (4) suivent la famille Réglages. Fermé (0) ou inconnu :
/// famille Réglages, le côté de repos du panneau fermé.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidebarKind {
    Settings,
    PlaylistChapters,
}

pub fn sidebar_kind(panel: i32) -> SidebarKind {
    if panel == 1 {
        SidebarKind::PlaylistChapters
    } else {
        SidebarKind::Settings
    }
}

/// Réglage persisté de position d'une famille (0 = droite,
/// défaut historique, 1 = gauche). L'ancien réglage unique
/// `interface.sidebar_position` est migré vers les deux
/// familles à la lecture (panels.rs), jamais relu ensuite.
pub fn sidebar_pref_id(kind: SidebarKind) -> &'static str {
    match kind {
        SidebarKind::Settings => "interface.sidebar_position_settings",
        SidebarKind::PlaylistChapters => "interface.sidebar_position_playlist",
    }
}

/// Côté effectif du panneau courant : chaque famille garde
/// son choix, ouvrir la playlist à gauche ne déplace pas
/// les réglages restés à droite, et inversement.
/// Réglage persisté de largeur d'une famille (300–500,
/// défaut 360) : chaque sidebar se redimensionne sans
/// déplacer l'autre, comme ses positions. L'ancien réglage
/// unique `interface.sidebar_width` reste celui de la
/// famille Réglages et alimente la playlist à la première
/// lecture si sa largeur propre est absente (panels.rs).
pub fn sidebar_width_pref_id(kind: SidebarKind) -> &'static str {
    match kind {
        SidebarKind::Settings => "interface.sidebar_width",
        SidebarKind::PlaylistChapters => {
            "interface.sidebar_width_playlist"
        }
    }
}

pub fn sidebar_left_for_panel(
    panel: i32,
    settings_left: bool,
    playlist_left: bool,
) -> bool {
    match sidebar_kind(panel) {
        SidebarKind::Settings => settings_left,
        SidebarKind::PlaylistChapters => playlist_left,
    }
}

/// Double-clic sur le bord : retour à la largeur IINA de
/// départ, indépendamment de la fenêtre (l'affichage reste
/// plafonné à 90 % si elle est petite, le réglage vaut 360).
pub fn sidebar_reset_width() -> f32 {
    SIDEBAR_W
}

/// Simulation DPI Windows : Slint convertit logique->physique
/// avec S (1.00/1.25/1.50/2.00) ; k (proportion viewport)
/// s'applique AVANT, en logique, jamais remultiplié par S.
/// Retourne (largeur OSC logique, largeur OSC physique).
pub fn osc_physical(window_logical_w: f32, scale: f32) -> (f32, f32) {
    let logical = osc_width(window_logical_w);
    let s = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    (logical, logical * s)
}

/// Zones OSC relevées cahier : volume 108 + centre 120 +
/// outils 96 + paddings 24 = 348 <= cible 460 (le reste =
/// respirations flexibles). Vérifié par test.
pub const OSC_ZONES_SUM: f32 = 118.0 + 116.0 + 128.0 + 28.0;

/// Marges latérales libmpv du bord-à-bord coupé (Layout
/// IINA, cahier §5) : `(video-margin-ratio-left,
/// video-margin-ratio-right)`. Bord-à-bord activé (défaut),
/// aucun panneau ou géométrie musique/mini verrouillée :
/// `(0, 0)`, la vidéo passe sous les panneaux. Coupé :
/// la vidéo est contenue entre les sidebars ouvertes,
/// chaque marge vaut exactement le total affiché de son
/// côté / largeur fenêtre (même géométrie que
/// `dual_sidebar_layout`, deux panneaux du même côté
/// additionnés). Fenêtre invalide : `(0, 0)`, jamais un
/// ratio inventé. La marge basse musique
/// (`video-margin-ratio-bottom`) n'est pas touchée ici :
/// les réserves se composent côté libmpv.
pub fn edge_to_edge_margins(
    edge_to_edge: bool,
    music_locked: bool,
    playlist: Option<SidebarSlot>,
    settings: Option<SidebarSlot>,
    k: f32,
    window_w: f32,
) -> (f64, f64) {
    if edge_to_edge || music_locked {
        return (0.0, 0.0);
    }
    if !window_w.is_finite() || window_w <= 0.0 {
        return (0.0, 0.0);
    }
    let layout = dual_sidebar_layout(window_w, k, playlist, settings);
    (
        f64::from((layout.left_total / window_w).clamp(0.0, 0.9)),
        f64::from((layout.right_total / window_w).clamp(0.0, 0.9)),
    )
}

/// Contexte d'éligibilité de « Ajuster la fenêtre à la
/// vidéo » (Fit Window to Video, Layout IINA) : mêmes
/// conditions pour la ligne du panneau rapide, l'entrée du
/// menu Vidéo et le refus au clic, jamais trois vérités.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FitContext {
    pub has_media: bool,
    /// Audio seul (pochette comprise) : pas de forme de
    /// film à ajuster, même si libmpv expose une piste
    /// image de pochette.
    pub audio_only: bool,
    /// Taille d'affichage réelle connue (`dwidth`/
    /// `dheight` libmpv positifs) : sans elle, aucune
    /// taille native honnête à appliquer.
    pub has_video: bool,
    pub music: bool,
    pub mini: bool,
    pub fullscreen: bool,
}

/// Refus honnête de l'ajustement, `None` si l'action peut
/// partir. L'ordre dit la raison la plus proche de
/// l'utilisateur (musique/mini/plein écran d'abord, ce sont
/// des géométries verrouillées, pas des absences de vidéo).
pub fn fit_refusal(ctx: FitContext) -> Option<&'static str> {
    if ctx.music {
        Some("Ajuster la fenêtre à la vidéo : taille verrouillée en mode musique")
    } else if ctx.mini {
        Some("Ajuster la fenêtre à la vidéo : taille verrouillée en mini-lecteur")
    } else if ctx.fullscreen {
        Some("Ajuster la fenêtre à la vidéo : sortir du plein écran d'abord")
    } else if !ctx.has_media || ctx.audio_only || !ctx.has_video {
        Some("Ajuster la fenêtre à la vidéo : seulement avec une vidéo en cours")
    } else {
        None
    }
}

pub fn fit_available(ctx: FitContext) -> bool {
    fit_refusal(ctx).is_none()
}

/// Taille de fenêtre « ajustée à la vidéo » : la zone
/// vidéo prend la taille native d'affichage
/// (`dwidth`/`dheight`), bornée à l'écran en gardant le
/// ratio du film (réduction proportionnelle seulement,
/// jamais d'agrandissement au-delà du natif, sauf plancher
/// d'usage ci-dessous). Panneau ouvert et bord-à-bord
/// coupé (`sidebar_settings` = largeurs réglées des
/// sidebars ouvertes) : la largeur totale ajoute les
/// sidebars affichées à la taille obtenue,
/// pour que la zone vidéo contenue garde la taille visée ;
/// bord-à-bord activé ou panneau fermé (`None`) : la
/// fenêtre vaut la vidéo seule, le panneau recouvre.
///
/// La largeur affichée de la sidebar dépend de la fenêtre
/// finale (réglage × k(fenêtre), plafond 90 %) : on résout
/// donc le point fixe par itération bornée plutôt que
/// d'ajouter la largeur d'avant le redimensionnement, qui
/// laisserait la zone vidéo plus petite que visé dès que
/// k grandit. Convergence : la sidebar croît au plus de
/// réglage/1512 par px de fenêtre (< 0,34), contraction
/// franche ; 16 tours suffisent très largement.
///
/// Bornes : `max_w`/`max_h` = écran (l'appelant resserre,
/// marges système comprises), `min_w`/`min_h` = plancher
/// d'usage du lecteur (une vidéo minuscule est agrandie
/// proportionnellement jusqu'au plancher, l'écran gagne
/// toujours sur le plancher). Vidéo ou bornes invalides :
/// `None`, l'appelant refuse sans toucher la fenêtre.
pub fn fit_window_size(
    video_w: f32,
    video_h: f32,
    min_w: f32,
    min_h: f32,
    max_w: f32,
    max_h: f32,
    sidebar_settings: &[f32],
) -> Option<(f32, f32)> {
    // Même modèle que les tailles au clavier, cible =
    // largeur native : aucun doublon de calcul.
    window_size_at_aspect(
        video_w, video_w, video_h,
        min_w, min_h, max_w, max_h, sidebar_settings,
    )
}

/// Taille de fenêtre au clavier façon Nami : zone vidéo
/// visée `target_w` de large au ratio `aspect_w:aspect_h`
/// (moitié/taille réelle/double = largeur native ×
/// 0,5/1/2, ajustement à l'écran = cible immense bornée,
/// plus petit/plus grand = largeur courante × 1/1,1 ou
/// 1,1), bornée à la zone de travail en gardant le ratio,
/// plancher d'usage proportionnel comme l'ajustement à
/// la vidéo, sidebars contenues ajoutées à la totale par
/// le même point fixe. Cible, ratio ou bornes invalides :
/// `None`, l'appelant refuse sans toucher la fenêtre.
pub fn window_size_at_aspect(
    target_w: f32,
    aspect_w: f32,
    aspect_h: f32,
    min_w: f32,
    min_h: f32,
    max_w: f32,
    max_h: f32,
    sidebar_settings: &[f32],
) -> Option<(f32, f32)> {
    let plausible = |v: f32| v.is_finite() && v > 0.0 && v <= 32_768.0;
    if !plausible(target_w) || !plausible(aspect_w)
        || !plausible(aspect_h) || !plausible(max_w)
        || !plausible(max_h)
    {
        return None;
    }
    let min_w = if plausible(min_w) { min_w.min(max_w) } else { 0.0 };
    let min_h = if plausible(min_h) { min_h.min(max_h) } else { 0.0 };
    let sidebar_at = |total_w: f32| {
        let k = proportion_k(total_w);
        let desired: f32 = sidebar_settings
            .iter()
            .map(|setting| sidebar_width(*setting) * k)
            .sum();
        desired.min(total_w * 0.9)
    };
    let mut total_w = target_w.min(max_w);
    let mut height = (target_w * aspect_h / aspect_w).min(max_h);
    for _ in 0..16 {
        let sidebar = sidebar_at(total_w);
        let avail_w = max_w - sidebar;
        if avail_w <= 0.0 {
            return None;
        }
        // Échelle de la cible : visée, réduite si l'écran
        // l'exige, agrandie seulement jusqu'au plancher.
        let cap = (avail_w / target_w)
            .min(max_h * aspect_w / (target_w * aspect_h));
        let floor = (min_h * aspect_w / (target_w * aspect_h))
            .max(((min_w - sidebar).max(0.0)) / target_w);
        let scale = 1.0_f32.min(cap).max(floor.min(cap));
        let next_total = target_w * scale + sidebar;
        let next_height = target_w * scale * aspect_h / aspect_w;
        let done = (next_total - total_w).abs() < 0.01
            && (next_height - height).abs() < 0.01;
        total_w = next_total;
        height = next_height;
        if done {
            break;
        }
    }
    Some((
        total_w.clamp(min_w.max(max_w.min(1.0)), max_w),
        height.clamp(min_h.max(max_h.min(1.0)), max_h),
    ))
}

/// Position centrée dans la zone de travail pour une
/// taille donnée, façon Nami : centre de la zone, bornée
/// dedans par `clamp_window_position`.
pub fn centered_window_position(
    work_x: f32,
    work_y: f32,
    work_w: f32,
    work_h: f32,
    w: f32,
    h: f32,
) -> (f32, f32) {
    clamp_window_position(
        work_x + (work_w - w) / 2.0,
        work_y + (work_h - h) / 2.0,
        w, h, work_x, work_y, work_w, work_h,
    )
}

/// Barre d'outils OSC personnalisable façon Nami :
/// cinq outils 24 × k, défaut PiP / playlist /
/// réglages rapides / plein écran, mode musique
/// configurable absent de la barre par défaut comme
/// chez Nami (bouton de barre d'outils des
/// Préférences Interface).
/// Modèle pur, source unique des identifiants de
/// préférences, du nombre d'outils, de leur largeur et de
/// la géométrie dockée qui en dépend (volume, durée,
/// piste, seuils de retrait) ; l'interface Slint porte
/// les mêmes formules, gardées par les tests source.
/// Défaut = géométrie historique exacte (quatre
/// outils 96, volume à 224 du bord droit, piste −480,
/// seuils 700/560) ; musique activée = un outil de
/// plus, mêmes formules. Aucun outil = zone absente,
/// aucun trou :
/// volume et durée se recollent au bord droit et la
/// piste récupère la place.
pub const OSC_TOOL_W_PT: f32 = 24.0;
pub const OSC_TOOL_PREF_IDS: [&str; 5] = [
    "interface.osc_tool_pip",
    "interface.osc_tool_playlist",
    "interface.osc_tool_music",
    "interface.osc_tool_quick_settings",
    "interface.osc_tool_fullscreen",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OscTools {
    pub pip: bool,
    pub playlist: bool,
    pub music: bool,
    pub quick_settings: bool,
    pub fullscreen: bool,
}

impl Default for OscTools {
    fn default() -> Self {
        Self {
            pip: true, playlist: true, music: false,
            quick_settings: true, fullscreen: true,
        }
    }
}

impl OscTools {
    /// Préférences absentes ou illisibles (`None`) =
    /// défaut Nami de chaque outil (musique masquée,
    /// les quatre autres affichés) ; jamais un outil
    /// perdu ni inventé sur une valeur corrompue.
    pub fn from_options(options: [Option<bool>; 5]) -> Self {
        let defaults = [true, true, false, true, true];
        let [pip, playlist, music, quick_settings, fullscreen] =
            std::array::from_fn(|i| {
                options[i].unwrap_or(defaults[i])
            });
        Self { pip, playlist, music, quick_settings, fullscreen }
    }

    pub fn as_array(self) -> [bool; 5] {
        [
            self.pip, self.playlist, self.music,
            self.quick_settings, self.fullscreen,
        ]
    }

    pub fn count(self) -> usize {
        self.as_array().into_iter().filter(|shown| *shown).count()
    }

    /// Largeur totale des outils, 24 × nombre (0 si aucun).
    pub fn width_pt(self) -> f32 {
        OSC_TOOL_W_PT * self.count() as f32
    }

    /// Place prise à droite de la rangée dockée par les
    /// outils et leur écart de 8 avec le volume ; zéro
    /// sans outil, pour ne laisser ni trou ni écart fantôme.
    pub fn cluster_pt(self) -> f32 {
        if self.count() == 0 { 0.0 } else { self.width_pt() + 8.0 }
    }

    /// Distance du bord droit au bord gauche des outils
    /// (marge droite 12, historique 108 à quatre outils).
    pub fn tools_right_pt(self) -> f32 {
        12.0 + self.width_pt()
    }

    /// Distance du bord droit au bord gauche du volume
    /// docké (108 de large, historique 224).
    pub fn volume_right_pt(self) -> f32 {
        120.0 + self.cluster_pt()
    }

    /// Largeur dockée minimale pour garder les outils :
    /// la piste garde ses 196 × k historiques, donc le
    /// seuil baisse de 24 par outil masqué (560 à quatre).
    /// `None` sans outil : rien à montrer, à aucune largeur.
    pub fn docked_tools_min_w_pt(self) -> Option<f32> {
        (self.count() > 0).then(|| 464.0 + self.width_pt())
    }

    /// Largeur dockée minimale pour garder le volume :
    /// piste historique 220 × k préservée (700 à quatre
    /// outils, 596 sans outil).
    pub fn docked_volume_min_w_pt(self) -> f32 {
        596.0 + self.cluster_pt()
    }

    fn docked_at_least(osc_w: f32, k: f32, min_pt: f32) -> bool {
        let k = if k.is_finite() && k > 0.0 { k } else { 1.0 };
        osc_w.is_finite() && osc_w >= min_pt * k
    }

    pub fn docked_tools_shown(self, osc_w: f32, k: f32) -> bool {
        self.docked_tools_min_w_pt()
            .is_some_and(|min_pt| Self::docked_at_least(osc_w, k, min_pt))
    }

    pub fn docked_volume_shown(self, osc_w: f32, k: f32) -> bool {
        Self::docked_at_least(osc_w, k, self.docked_volume_min_w_pt())
    }

    /// Décalage et retrait total de la piste dockée selon
    /// les groupes présents à cette largeur : volume
    /// (historique −480), outils seuls (−364), étiquettes
    /// seules (−260), puis sans étiquettes (140/−152).
    /// Mêmes formules que l'interface Slint et que la
    /// bulle seek (seek_preview), gardées par tests.
    pub fn docked_track_geometry_pt(self, osc_w: f32, k: f32) -> (f32, f32) {
        if self.docked_volume_shown(osc_w, k) {
            (194.0, 376.0 + self.cluster_pt())
        } else if self.docked_tools_shown(osc_w, k) {
            (194.0, 268.0 + self.width_pt())
        } else if Self::docked_at_least(osc_w, k, 360.0) {
            (194.0, 260.0)
        } else {
            (140.0, 152.0)
        }
    }

    /// Distance du bord droit au bord gauche de
    /// l'étiquette durée dockée (46 de large, écart 8
    /// avec le groupe suivant, marge 12 sans groupe ;
    /// historique 278 / 162 / 58).
    pub fn docked_duration_right_pt(self, osc_w: f32, k: f32) -> f32 {
        if self.docked_volume_shown(osc_w, k) {
            174.0 + self.cluster_pt()
        } else if self.docked_tools_shown(osc_w, k) {
            66.0 + self.width_pt()
        } else {
            58.0
        }
    }
}

/// Taille visée à la première ouverture d'un film depuis
/// l'état vide petit (560×440) : fenêtre de lecture façon
/// IINA, jamais imposée à une fenêtre déjà grande.
pub const OPEN_MEDIA_TARGET_W: f32 = 1280.0;
pub const OPEN_MEDIA_TARGET_H: f32 = 720.0;

/// Décision pure d'ouverture (fichier et URL, même chemin) :
/// `Some(taille)` seulement s'il faut agrandir, `None` si la
/// géométrie en cours fait foi. Plein écran, maximisé ou
/// réduit : jamais touchés (le défaut écran du 22 déc. :
/// état vide plein écran/maximisé rétréci à 1280×720 par un
/// `set_size` inconditionnel). Sinon agrandissement
/// dimension par dimension : une largeur ou une hauteur déjà
/// au moins égale à la cible est conservée telle quelle
/// (jamais de rétrécissement, même si elle dépasse l'écran
/// rapporté — l'utilisateur l'a placée ainsi), l'autre
/// monte vers la cible bornée à l'écran (`max_w`/`max_h`,
/// marges système déjà retirées par l'appelant). Fenêtre
/// déjà assez grande des deux côtés, ou taille courante
/// invalide : `None`, aucun saut inventé. Bornes écran
/// invalides : cible pleine, le système borne le reste.
pub fn open_media_window_size(
    current_w: f32,
    current_h: f32,
    max_w: f32,
    max_h: f32,
    fullscreen: bool,
    maximized: bool,
    minimized: bool,
) -> Option<(f32, f32)> {
    if fullscreen || maximized || minimized {
        return None;
    }
    let plausible = |v: f32| v.is_finite() && v > 0.0 && v <= 32_768.0;
    if !plausible(current_w) || !plausible(current_h) {
        return None;
    }
    let target_w = if plausible(max_w) {
        OPEN_MEDIA_TARGET_W.min(max_w)
    } else {
        OPEN_MEDIA_TARGET_W
    };
    let target_h = if plausible(max_h) {
        OPEN_MEDIA_TARGET_H.min(max_h)
    } else {
        OPEN_MEDIA_TARGET_H
    };
    let w = current_w.max(target_w);
    let h = current_h.max(target_h);
    if (w - current_w).abs() < 0.5 && (h - current_h).abs() < 0.5 {
        None
    } else {
        Some((w, h))
    }
}

/// Position fenêtre ramenée dans la zone de travail après
/// un ajustement qui agrandit : déplacement minimal, la
/// fenêtre ne bouge que si elle déborderait à droite ou en
/// bas (ou déjà hors zone à gauche/haut). Fenêtre plus
/// grande que la zone : ancrée au coin de la zone, le
/// système borne le reste. Valeurs invalides : position
/// rendue telle quelle, aucun saut inventé.
pub fn clamp_window_position(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    work_x: f32,
    work_y: f32,
    work_w: f32,
    work_h: f32,
) -> (f32, f32) {
    if ![x, y, w, h, work_x, work_y, work_w, work_h]
        .iter()
        .all(|v| v.is_finite())
        || w <= 0.0 || h <= 0.0 || work_w <= 0.0 || work_h <= 0.0
    {
        return (x, y);
    }
    (
        x.clamp(work_x, (work_x + work_w - w).max(work_x)),
        y.clamp(work_y, (work_y + work_h - h).max(work_y)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Tranche source entre deux marqueurs, pour les
    /// gardes ciblées par composant (jamais globales).
    fn section<'a>(ui: &'a str, debut: &str, fin: &str)
        -> &'a str {
        let a = ui.find(debut)
            .unwrap_or_else(|| panic!("début absent : {debut}"));
        let b = ui[a..].find(fin)
            .unwrap_or_else(|| panic!("fin absente : {fin}"))
            + a;
        &ui[a..b]
    }
    #[test]
    fn echelle_unique_chez_redouane() {
        // 1920 : plus de gonflement viewport. OSC à sa
        // taille IINA de base, alignée sur l'état vide, les
        // panneaux et les menus déjà en pixels fixes.
        assert_eq!(proportion_k(1920.0), 1.0);
        assert_eq!(osc_width(1920.0), OSC_TARGET_W);
        assert!((osc_width(1920.0) / 1920.0 - 0.2708).abs() < 0.001);
        assert_eq!(sidebar_display_width(360.0, proportion_k(1920.0), 1920.0), 360.0);
    }
    #[test]
    fn echelle_unique_toutes_largeurs() {
        for w in [300.0, 800.0, 1512.0, 1920.0, 2560.0, 5120.0, 0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert_eq!(proportion_k(w), 1.0, "largeur {w}");
        }
    }
    #[test]
    fn echelle_unique_bornes_osc_et_marges() {
        // OSC fixe 460 dès que la fenêtre le permet, jamais
        // regonflée en 2560/3840, resserrée seulement par
        // la fenêtre elle-même en petite largeur.
        for (w, osc) in [
            (320.0, 288.0), (800.0, 520.0), (1024.0, 520.0),
            (1280.0, 520.0), (1920.0, 520.0), (2560.0, 520.0),
            (3840.0, 520.0),
        ] {
            assert_eq!(osc_width(w), osc, "fenêtre {w}");
        }
        // Marge libmpv à l'échelle unique : sidebar 360
        // exacte sur 1920, pas l'ancienne 457,2.
        let slot = Some(SidebarSlot { left: false, setting: 360.0 });
        let (l, r) = edge_to_edge_margins(
            false, false, None, slot, proportion_k(1920.0), 1920.0);
        assert_eq!(l, 0.0);
        assert!((r - 360.0 / 1920.0).abs() < 0.0001, "droite {r}");
    }
    #[test]
    fn osc_petite_fenetre() {
        assert!(osc_width(500.0) <= 468.0);
        assert!(osc_width(300.0) <= 300.0);
    }
    #[test]
    fn dpi_simulation_sans_double_scaling() {
        // Fenêtre logique 1920 à tout DPI : k inchangé, seule
        // la taille physique suit S.
        for (scale, phys) in [(1.0, 520.0), (1.25, 650.0), (1.5, 780.0), (2.0, 1040.0)] {
            let (logical, physical) = osc_physical(1920.0, scale);
            assert!((logical - 520.0).abs() < 0.1, "logique {logical}");
            assert!((physical - phys).abs() < 1.5, "physique {physical} vs {phys}");
        }
        // Écran 1920 physique à 150 % : fenêtre logique 1280,
        // échelle unique, barre logique 460, physique 690
        // (jamais de facteur viewport remultiplié par le DPI).
        let (logical, physical) = osc_physical(1280.0, 1.5);
        assert!((logical - 520.0).abs() < 0.1);
        assert!((physical - 780.0).abs() < 0.1);
    }
    #[test]
    fn zones_osc_tiennent_dans_cible() {
        assert!(OSC_ZONES_SUM <= OSC_TARGET_W);
        assert_eq!(OSC_ZONES_SUM, 390.0);
        assert_eq!((OSC_TARGET_W, OSC_H, OSC_RADIUS), (520.0, 86.0, 8.0));
    }
    #[test]
    fn garde_ui_icones_osc_flottante_16_26() {
        assert_eq!(
            (OSC_BTN, OSC_PLAY_BTN, OSC_ICON, OSC_PLAY_ICON),
            (32.0, 40.0, 16.0, 26.0)
        );
        let ui = include_str!("../ui/app.slint").replace("\r\n", "\n");
        for requis in [
            "property <bool> osc-floating-video: !root.music-mode && !root.osc-docked-video;",
            // Précédent/suivant : boîte 16 large centrée.
            "width: (root.osc-floating-video ? 16px : 22px) * root.k;",
            // Lecture/pause : hauteur 26, décalage optique +1.
            "height: (root.osc-floating-video ? 26px : 20px) * root.k;",
            "+ (root.osc-floating-video ? 1px * root.k : 0px);",
            // Haut-parleur et PiP ramenés à 16, contours
            // harmonisés, engrenage régulier 1,25.
            "width: (root.osc-floating-video ? 16px : 20px) * root.k;",
            "width: (root.osc-floating-video ? 16px : 18px) * root.k;",
            "stroke-width: 1.25px;",
            "stroke-width: root.osc-floating-video ? 1.6px : 1.8px;",
            // Playlist centrée exactement sur sa hauteur.
            "y: (parent.height - 14px * root.k) / 2;",
        ] {
            assert!(ui.contains(requis), "garde icônes OSC absente : {requis}");
        }
        // L'ancien centrage playlist décalé ne revient pas.
        assert!(!ui.contains(
            "x: (parent.width - 16px * root.k) / 2; y: (parent.height - 13px * root.k) / 2;"),
            "ancien centrage playlist revenu");
    }
    #[test]
    fn garde_ui_onglets_sidebar_nami() {
        assert_eq!(
            (SIDEBAR_TAB_INDICATOR_W, SIDEBAR_TAB_INDICATOR_H, SIDEBAR_TAB_INDICATOR_R),
            (16.0, 3.0, 1.5)
        );
        assert_eq!((PANEL_TAB_H, PANEL_TAB_FONT), (34.0, 14.0));
        let ui = include_str!("../ui/app.slint").replace("\r\n", "\n");
        for requis in [
            "width: 16px; height: 3px; border-radius: 1.5px;",
            "opacity: tab-touch.pressed ? 0.7 : 1;",
            "color: i == root.tab || tab-touch.has-hover ? Palette.text : Palette.text-secondary;",
            "font-size: root.panel-tab-font; font-weight: 400;",
        ] {
            assert!(ui.contains(requis), "garde onglets sidebar absente : {requis}");
        }
        assert!(!ui.contains(
            "background: i == root.tab ? Palette.accent-fill : tab-touch.has-hover"),
            "ancienne pilule onglet revenue");
    }
    #[test]
    fn garde_ui_contenu_sidebar_nami() {
        assert_eq!(
            (SIDEBAR_ROW_RADIUS, SIDEBAR_LIST_GUTTER,
             SIDEBAR_ICON_BTN_RADIUS, SIDEBAR_SECTION_FONT),
            (4.0, 4.0, 6.0, 12.0));
        assert_eq!(
            (SIDEBAR_TOGGLE_W, SIDEBAR_TOGGLE_H,
             SIDEBAR_TOGGLE_THUMB, SIDEBAR_SLIDER_THUMB,
             SIDEBAR_OPEN_MS, SIDEBAR_CLOSE_MS),
            (40.0, 20.0, 12.0, 20.0, 220.0, 200.0));
        assert_eq!(
            (PANEL_ROW_H, PANEL_ROW_SPACING, PANEL_ROW_FONT),
            (40.0, 0.0, 13.0));
        let ui = include_str!("../ui/app.slint")
            .replace("\r\n", "\n");
        let sidebar = section(&ui, "component SidebarPanel",
            "export component App");
        for requis in [
            "x: -(root.panel-pad-x - 4px);",
            "border-radius: 4px;",
            "in property <bool> quick-mode: false;",
            "property <duration> tabs-dur: 0ms;",
            "font-size: 12px;",
            "width: 40px; height: 20px;",
            "width: 12px; height: 12px;",
            "width: 20px; height: 20px;",
            "root.open ? 220ms : 200ms",
            "easing: root.open ? ease-out : ease-in;",
            "border-radius: 6px;",
            "+ 24px",
        ] {
            assert!(sidebar.contains(requis),
                "garde contenu sidebar absente : {requis}");
        }
        for interdit in [
            "border-radius: root.compact ? 6px : 8px;",
            "? (root.compact ? 12px : 14px) : 0px;",
            "border-radius: self.height / 2;",
            "width: 44px; height: 24px;",
            "width: 16px; height: 10px;",
            "Filet de liste continue",
            // Règle n°1 stricte : ni carte, ni pied, ni
            // recherche/pastilles/basculeur dans les
            // sidebars, ni glissement d'onglet.
            "card-mode", "group-card", "panel-footer",
            "playlist-search :=", "history-search :=",
            "playlist-recent-searches.length",
            "history-recent-searches.length",
            "root.history-grouping(true)",
            "Pied de sidebar", "Barre du bas playlist",
            "tab-slide", "Fond de carte continu",
        ] {
            assert!(!sidebar.contains(interdit),
                "ancien contenu sidebar revenu : {interdit}");
        }
    }
    #[test]
    fn garde_ui_menus_reglages_rayons() {
        // Constantes et concentricité panneau/ligne.
        assert_eq!(
            (MENU_PANEL_RADIUS, MENU_ROW_RADIUS,
             MENU_INSET_X, MENU_INSET_Y),
            (8.0, 4.0, 4.0, 2.0));
        assert_eq!(MENU_PANEL_RADIUS - MENU_INSET_X,
            MENU_ROW_RADIUS);
        assert_eq!(
            (SETTINGS_CONTROL_RADIUS, SETTINGS_MODAL_RADIUS,
             SETTINGS_SCROLLBAR_RADIUS),
            (4.0, 8.0, 2.0));
        // Mesures Nami des Réglages complets.
        assert_eq!(
            (SETTINGS_W, SETTINGS_H, SETTINGS_NAV_W,
             SETTINGS_NAV_ITEM_H, SETTINGS_NAV_ICON,
             SETTINGS_NAV_PILL_W, SETTINGS_NAV_PILL_H),
            (900.0, 640.0, 210.0, 36.0, 16.0, 3.0, 16.0));
        assert_eq!(
            (SETTINGS_CONTENT_PAD_X, SETTINGS_CONTENT_PAD_TOP,
             SETTINGS_CONTENT_PAD_BOTTOM,
             SETTINGS_COLUMN_MAX_W, SETTINGS_LIST_SPACING,
             SETTINGS_SECTION_FONT, SETTINGS_CONTROL_H),
            (28.0, 8.0, 24.0, 720.0, 10.0, 12.0, 32.0));
        assert_eq!(
            (SETTINGS_TOGGLE_W, SETTINGS_TOGGLE_H,
             SETTINGS_TOGGLE_THUMB,
             SETTINGS_FOOTER_BTN_MIN_W),
            (40.0, 20.0, 12.0, 96.0));
        // Hauteur de ligne gardée, panneau 4 + lignes.
        assert_eq!(chrome_density(false).menu_row_h, 28.0);
        assert_eq!(chrome_density(true).menu_row_h, 24.0);
        assert_eq!(chrome_density(false).menu_panel_h(1, 0),
            32.0);
        let ui = include_str!("../ui/app.slint")
            .replace("\r\n", "\n");
        // Sections ciblées, jamais un grep global : le
        // même rayon ailleurs (OSC, état vide, sidebar)
        // ne doit ni passer ni casser cette garde.
        let menu = section(&ui, "component MenuPanel",
            "component OsdActionButton");
        for requis in [
            "border-radius: 8px;",
            "clip: true;",
            "GlassBevel { bevel-radius: 8px;",
            "x: 4px; y: 2px; width: parent.width - 8px; height: parent.height - 4px;",
            "height: item.separator ? 9px : root.row-h; border-radius: 4px;",
            "x: 8px; width: parent.width - 16px;",
        ] {
            assert!(menu.contains(requis),
                "garde menu absente : {requis}");
        }
        for interdit in ["border-radius: 10px;",
            "bevel-radius: 10px", "border-radius: 6px;",
            "x: 6px; y: 6px;"] {
            assert!(!menu.contains(interdit),
                "ancien rayon menu revenu : {interdit}");
        }
        let history = section(&ui,
            "export component HistoryWindow",
            "export component SettingsWindow");
        for requis in [
            "height: 182px;",
            "root.height - 190px",
            "border-radius: 8px;",
            "clip: true;",
            "padding-left: 4px; padding-right: 4px;",
            "padding-top: 2px; padding-bottom: 2px;",
            "height: 34px;\n                        border-radius: 4px;",
            // Anneau focus modale suppression déjà
            // concentrique : bouton 8 + décalage 3 = 11.
            "border-radius: 11px; border-width: 2px;",
        ] {
            assert!(history.contains(requis),
                "garde historique absente : {requis}");
        }
        for interdit in ["height: 196px;",
            "root.height - 204px"] {
            assert!(!history.contains(interdit),
                "ancienne géométrie historique : {interdit}");
        }
        let settings = section(&ui,
            "export component SettingsWindow",
            "export component LogWindow");
        for requis in [
            "preferred-width: 900px;",
            "preferred-height: 640px;",
            "width: 210px;",
            "height: 36px;",
            "width: 3px; height: 16px;",
            "padding-left: 28px;",
            "padding-top: 8px;",
            "padding-bottom: 24px;",
            "max-width: 720px;",
            "spacing: 10px;",
            "font-size: 12px; font-weight: 600;",
            "height: 32px;",
            "width: 40px; height: 20px;",
            "width: 12px; height: 12px;",
            "min-width: 96px;",
            "border-radius: 4px;",
            "height: 196px;",
            "border-radius: 8px;\n                background: Palette.surface-3;",
            "width: 110px; height: 32px;\n                            border-radius: 4px;",
            "border-radius: 2px;\n                            background: Palette.veil-55;",
        ] {
            assert!(settings.contains(requis),
                "garde réglages Nami absente : {requis}");
        }
        assert_eq!(settings.matches(
            "width: 110px; height: 32px;\n                            border-radius: 4px;")
            .count(), 2);
        // Règle stricte : ni recherche, ni description,
        // ni carte/groupe, ni animation de page, ni
        // ancienne géométrie 600×480.
        for interdit in [
            "settings-search", "root.query", "root.searching",
            "settings-desc", "item.description-lines",
            "item.group-first", "item.group-last",
            "settings-indicator-dur", "settings-detail-dur",
            "preferred-width: 600px;",
            "width: 44px; height: 24px;",
            "border-radius: self.height / 2;",
        ] {
            assert!(!settings.contains(interdit),
                "ancien réglages revenu : {interdit}");
        }
    }

    #[test]
    fn osc_deplacable_defaut_et_aimant_centre() {
        // Défaut IINA : centre 0,5 / bas 0,9, assaini.
        assert_eq!(osc_position_sanitized(f32::NAN, f32::INFINITY), (0.5, 0.9));
        assert_eq!(osc_position_sanitized(-2.0, 3.0), (0.0, 1.0));
        // Zone 1920, fenêtre 1080, barre 584×85, k 1,27 :
        // tirer de 100 px à droite et 50 vers le haut suit
        // le pointeur au px près.
        let (c, b) = osc_drag_position(0.5, 0.9, 100.0, -50.0, 1920.0, 1080.0, 584.0, 85.0, 1.27);
        assert!((c - 1060.0 / 1920.0).abs() < 0.0001, "{c}");
        assert!((b - 922.0 / 1080.0).abs() < 0.0001, "{b}");
        // Aimantation centre 5 pt × k : à 6 px du centre
        // (k 1,27, seuil 6,35) la barre se recentre exacte ;
        // à 7 px elle reste où la main l'a mise.
        let (c, _) = osc_drag_position(0.5, 0.9, 6.0, 0.0, 1920.0, 1080.0, 584.0, 85.0, 1.27);
        assert_eq!(c, 0.5);
        let (c, _) = osc_drag_position(0.5, 0.9, -6.0, 0.0, 1920.0, 1080.0, 584.0, 85.0, 1.27);
        assert_eq!(c, 0.5);
        let (c, _) = osc_drag_position(0.5, 0.9, 7.0, 0.0, 1920.0, 1080.0, 584.0, 85.0, 1.27);
        assert!((c - 967.0 / 1920.0).abs() < 0.0001, "{c}");
        // k aberrant = 1 : seuil 5 px, pas d'aimant géant.
        let (c, _) = osc_drag_position(0.5, 0.9, 6.0, 0.0, 1920.0, 1080.0, 584.0, 85.0, f32::NAN);
        assert!((c - 966.0 / 1920.0).abs() < 0.0001, "{c}");
    }
    #[test]
    fn osc_deplacable_bornes_jamais_perdue() {
        // Tirer très loin : barre entière dans la zone et
        // dans la fenêtre, jamais perdue hors écran.
        let (c, b) = osc_drag_position(0.5, 0.9, -10_000.0, -10_000.0, 1920.0, 1080.0, 584.0, 85.0, 1.27);
        assert!((c - 292.0 / 1920.0).abs() < 0.0001, "{c}");
        assert!((b - 85.0 / 1080.0).abs() < 0.0001, "{b}");
        let (c, b) = osc_drag_position(0.5, 0.9, 10_000.0, 10_000.0, 1920.0, 1080.0, 584.0, 85.0, 1.27);
        assert!((c - 1628.0 / 1920.0).abs() < 0.0001, "{c}");
        assert_eq!(b, 1.0);
        // Sidebar ouverte : zone resserrée 1200, le centre
        // reste dans la zone, pas dans la fenêtre entière.
        let (c, _) = osc_drag_position(0.5, 0.9, 10_000.0, 0.0, 1200.0, 1080.0, 460.0, 67.0, 1.0);
        assert!((c - 970.0 / 1200.0).abs() < 0.0001, "{c}");
        // Barre aussi large que la zone : centrée forcée.
        let (c, _) = osc_drag_position(0.2, 0.9, 300.0, 0.0, 400.0, 600.0, 400.0, 67.0, 1.0);
        assert_eq!(c, 0.5);
        // Fenêtre plus basse que la barre : bord bas au bas.
        let (_, b) = osc_drag_position(0.5, 0.9, 0.0, -500.0, 800.0, 50.0, 460.0, 67.0, 1.0);
        assert_eq!(b, 1.0);
        // Entrées aberrantes : départ assaini inchangé.
        assert_eq!(
            osc_drag_position(0.3, 0.7, f32::NAN, 0.0, 1920.0, 1080.0, 584.0, 85.0, 1.27),
            (0.3, 0.7)
        );
        assert_eq!(
            osc_drag_position(f32::NAN, f32::NAN, 100.0, 100.0, 0.0, 1080.0, 584.0, 85.0, 1.27),
            (0.5, 0.9)
        );
        // Dimensions barre aberrantes : départ assaini
        // rendu, comme les autres entrées invalides.
        assert_eq!(
            osc_drag_position(0.3, 0.7, 100.0, 100.0, 1920.0, 1080.0, f32::NAN, 85.0, 1.27),
            (0.3, 0.7)
        );
        assert_eq!(
            osc_drag_position(0.3, 0.7, 100.0, 100.0, 1920.0, 1080.0, 584.0, -1.0, 1.27),
            (0.3, 0.7)
        );
        // Delta gigantesque mais fini : borné, fractions
        // toujours dans 0–1, jamais NaN ni infini.
        let (c, b) = osc_drag_position(0.5, 0.9, 3.0e38, -3.0e38, 1920.0, 1080.0, 584.0, 85.0, 1.27);
        assert!((0.0..=1.0).contains(&c) && (0.0..=1.0).contains(&b), "{c} {b}");
    }
    #[test]
    fn osc_aimant_bas_defaut_et_reperes() {
        // Bord bas par défaut 90 % de 1080 = 972, seuil
        // 5 pt × k 1,27 = 6,35 px : à 6 px près la barre
        // s'aimante exactement à 0,9 et le repère est dit ;
        // à 7 px elle reste où la main l'a mise, sans repère.
        let (c, b, sc, sb) =
            osc_drag_position_snapped(0.5, 0.9, 0.0, 6.0, 1920.0, 1080.0, 584.0, 85.0, 1.27);
        assert_eq!((c, b), (0.5, 0.9));
        assert!(sc && sb, "les deux aimants tiennent au défaut");
        let (_, b, _, sb) =
            osc_drag_position_snapped(0.5, 0.9, 0.0, -6.0, 1920.0, 1080.0, 584.0, 85.0, 1.27);
        assert_eq!(b, 0.9);
        assert!(sb);
        let (_, b, _, sb) =
            osc_drag_position_snapped(0.5, 0.9, 0.0, 7.0, 1920.0, 1080.0, 584.0, 85.0, 1.27);
        assert!((b - 979.0 / 1080.0).abs() < 0.0001, "{b}");
        assert!(!sb);
        // Retrouver le défaut depuis une position déplacée :
        // départ bas 0,7 (756), tirer de +210 = 966, à 6 px
        // du défaut, aimanté ; centre loin, pas de repère.
        let (c, b, sc, sb) =
            osc_drag_position_snapped(0.3, 0.7, 0.0, 210.0, 1920.0, 1080.0, 584.0, 85.0, 1.27);
        assert_eq!(b, 0.9);
        assert!(sb && !sc);
        assert!((c - 0.3).abs() < 0.0001, "{c}");
        // k aberrant = 1 : seuil 5 px, pas d'aimant géant.
        let (_, b, _, sb) =
            osc_drag_position_snapped(0.5, 0.9, 0.0, 6.0, 1920.0, 1080.0, 584.0, 85.0, f32::NAN);
        assert!((b - 978.0 / 1080.0).abs() < 0.0001, "{b}");
        assert!(!sb);
        // k extrêmes bornés par sidebar_k (fini borné
        // 1–1,38, non fini = 1) : jamais d'aimant géant ni
        // de seuil NaN, à 6 px du défaut on reste libre.
        for k in [0.0, -3.0, f32::INFINITY] {
            let (_, b, _, sb) =
                osc_drag_position_snapped(0.5, 0.9, 0.0, 6.0, 1920.0, 1080.0, 584.0, 85.0, k);
            assert!((b - 978.0 / 1080.0).abs() < 0.0001, "k={k} b={b}");
            assert!(!sb, "k={k}");
        }
        // Fenêtre trop basse pour le défaut (80 de haut,
        // barre 85, défaut 72) : aucun aimant, borne au bas,
        // repère jamais mensonger.
        let (_, b, _, sb) =
            osc_drag_position_snapped(0.5, 0.9, 0.0, 0.0, 800.0, 80.0, 460.0, 85.0, 1.0);
        assert_eq!(b, 1.0);
        assert!(!sb);
        // Entrées invalides : départ assaini, aucun repère.
        assert_eq!(
            osc_drag_position_snapped(0.3, 0.7, f32::NAN, 0.0, 1920.0, 1080.0, 584.0, 85.0, 1.27),
            (0.3, 0.7, false, false)
        );
        // Le wrapper historique rend la même position.
        assert_eq!(
            osc_drag_position(0.5, 0.9, 6.0, 6.0, 1920.0, 1080.0, 584.0, 85.0, 1.27),
            (0.5, 0.9)
        );
    }
    #[test]
    fn sidebar_bornee() {
        assert_eq!(sidebar_width(200.0), 300.0);
        assert_eq!(sidebar_width(900.0), 500.0);
        assert_eq!(sidebar_width(360.0), 360.0);
        assert_eq!(sidebar_width(f32::NAN), 360.0);
    }
    #[test]
    fn sidebar_glisser_conversion_k_et_bornes() {
        // Chez Redouane : fenêtre 1920, k 1,27. Glisser de
        // 127 px vers la gauche = +100 unités de réglage.
        assert_eq!(sidebar_drag_width(360.0, -127.0, 1.27, 1920.0), 460.0);
        assert_eq!(sidebar_drag_width(360.0, 63.5, 1.27, 1920.0), 310.0);
        // Bornes 300-500 en unités de réglage, quel que soit k.
        assert_eq!(sidebar_drag_width(360.0, -10_000.0, 1.27, 1920.0), 500.0);
        assert_eq!(sidebar_drag_width(360.0, 10_000.0, 1.27, 1920.0), 300.0);
        // Arrondi au px de réglage, départ aberrant assaini.
        assert_eq!(sidebar_drag_width(360.0, -10.0, 1.27, 1920.0), 368.0);
        assert_eq!(sidebar_drag_width(f32::NAN, 0.0, 1.0, 1920.0), 360.0);
        assert_eq!(sidebar_drag_width(360.0, f32::NAN, 1.0, 1920.0), 360.0);
        assert_eq!(sidebar_drag_width(360.0, -50.0, f32::NAN, 1920.0), 410.0);
        assert_eq!(sidebar_drag_width(360.0, -50.0, 0.0, 1920.0), 410.0);
    }
    #[test]
    fn sidebar_glisser_plafond_fenetre_sans_ecrasement() {
        // Fenêtre 500, k 1 : plafond affichage 450. Élargir
        // depuis 360 s'arrête à 450, jamais 500 invisible.
        assert_eq!(sidebar_drag_width(360.0, -500.0, 1.0, 500.0), 450.0);
        assert_eq!(sidebar_display_width(500.0, 1.0, 500.0), 450.0);
        // Départ 460 déjà au-dessus du plafond 360 (fenêtre
        // 400) : un micro-glisser ne persiste pas 360 écrasé,
        // rétrécir suit le pointeur, élargir ne dépasse pas
        // le départ invisible.
        assert_eq!(sidebar_drag_width(460.0, 0.0, 1.0, 400.0), 460.0);
        assert_eq!(sidebar_drag_width(460.0, 20.0, 1.0, 400.0), 440.0);
        assert_eq!(sidebar_drag_width(460.0, -20.0, 1.0, 400.0), 460.0);
        // Carré musique 300 : plafond 270 < minimum 300,
        // glisser inerte, le réglage 460 survit intact.
        assert_eq!(sidebar_drag_width(460.0, 100.0, 1.0, 300.0), 460.0);
        assert_eq!(sidebar_drag_width(460.0, -100.0, 1.0, 300.0), 460.0);
        assert_eq!(sidebar_display_width(460.0, 1.0, 300.0), 270.0);
        // Fenêtre aberrante : départ inchangé.
        assert_eq!(sidebar_drag_width(420.0, -50.0, 1.0, 0.0), 420.0);
        assert_eq!(sidebar_drag_width(420.0, -50.0, 1.0, f32::NAN), 420.0);
        assert_eq!(sidebar_display_width(420.0, 1.0, f32::NAN), 0.0);
    }
    #[test]
    fn sidebar_gauche_glisser_miroir() {
        // Gauche : tirer le bord droit vers la droite
        // élargit, vers la gauche rétrécit, mêmes bornes.
        assert_eq!(sidebar_drag_width_side(360.0, 127.0, 1.27, 1920.0, true), 460.0);
        assert_eq!(sidebar_drag_width_side(360.0, -63.5, 1.27, 1920.0, true), 310.0);
        assert_eq!(sidebar_drag_width_side(360.0, 10_000.0, 1.27, 1920.0, true), 500.0);
        assert_eq!(sidebar_drag_width_side(360.0, -10_000.0, 1.27, 1920.0, true), 300.0);
        // Droite inchangée, plafond fenêtre et inerte
        // musique identiques des deux côtés.
        assert_eq!(sidebar_drag_width_side(360.0, -127.0, 1.27, 1920.0, false), 460.0);
        assert_eq!(sidebar_drag_width_side(360.0, 500.0, 1.0, 500.0, true), 450.0);
        assert_eq!(sidebar_drag_width_side(460.0, -100.0, 1.0, 300.0, true), 460.0);
        assert_eq!(sidebar_drag_width_side(420.0, 50.0, 1.0, f32::NAN, true), 420.0);
    }
    #[test]
    fn deux_sidebars_simultanees_geometrie() {
        let slot = |left, setting| Some(SidebarSlot { left, setting });
        // Aucune : zone = fenêtre entière.
        let l = dual_sidebar_layout(1920.0, 1.27, None, None);
        assert_eq!((l.video_x, l.video_w), (0.0, 1920.0));
        // Une seule (historique exact) : 360 × 1,27 = 457,2,
        // zone 1 462,8, x miroir selon le côté.
        let l = dual_sidebar_layout(1920.0, 1.27, None, slot(false, 360.0));
        assert_eq!(l.video_x, 0.0);
        assert!((l.video_w - 1462.8).abs() < 0.1);
        assert!((l.settings_x - (1920.0 - 457.2)).abs() < 0.1);
        let l = dual_sidebar_layout(1920.0, 1.27, slot(true, 360.0), None);
        assert!((l.video_x - 457.2).abs() < 0.1);
        assert!((l.video_w - 1462.8).abs() < 0.1);
        assert_eq!(l.playlist_x, 0.0);
        // Deux simultanées opposées façon IINA : playlist
        // gauche, réglages droite, vidéo contenue entre les
        // deux, largeurs propres à chaque famille.
        let l = dual_sidebar_layout(
            1920.0, 1.0, slot(true, 300.0), slot(false, 500.0));
        assert_eq!((l.playlist_x, l.playlist_w), (0.0, 300.0));
        assert_eq!((l.settings_x, l.settings_w), (1420.0, 500.0));
        assert_eq!((l.video_x, l.video_w), (300.0, 1120.0));
        // Même côté gauche : côte à côte sans recouvrement,
        // playlist contre le bord, réglages vers la vidéo.
        let l = dual_sidebar_layout(
            1920.0, 1.0, slot(true, 300.0), slot(true, 400.0));
        assert_eq!((l.playlist_x, l.settings_x), (0.0, 300.0));
        assert_eq!((l.video_x, l.video_w), (700.0, 1220.0));
        // Même côté droite, miroir exact.
        let l = dual_sidebar_layout(
            1920.0, 1.0, slot(false, 300.0), slot(false, 400.0));
        assert_eq!((l.playlist_x, l.settings_x), (1620.0, 1220.0));
        assert_eq!((l.video_x, l.video_w), (0.0, 1220.0));
        // Fenêtre étroite : total plafonné à 90 % par
        // réduction proportionnelle (rapport 300:500 gardé),
        // zone jamais négative, aucune sidebar écrasée seule.
        let l = dual_sidebar_layout(
            800.0, 1.0, slot(true, 300.0), slot(false, 500.0));
        assert!((l.playlist_w + l.settings_w - 720.0).abs() < 0.1);
        assert!((l.playlist_w / l.settings_w - 0.6).abs() < 0.001);
        assert!((l.video_w - 80.0).abs() < 0.1);
        // Une seule petite fenêtre : plafond 90 % historique.
        let l = dual_sidebar_layout(400.0, 1.0, slot(true, 500.0), None);
        assert_eq!((l.video_x, l.video_w), (360.0, 40.0));
        // Invalides assainis, jamais de géométrie inventée.
        assert_eq!(dual_sidebar_layout(f32::NAN, 1.0, slot(true, 360.0), None),
                   DualSidebarLayout::default());
        let l = dual_sidebar_layout(
            1920.0, f32::NAN, slot(true, f32::NAN), None);
        assert_eq!(l.playlist_w, 360.0);
    }
    #[test]
    fn deux_sidebars_etat_focus_echap() {
        let p = DualPanels::default();
        assert!(!p.any_open());
        assert_eq!(p.escape(), None);
        // Ouvrir la playlist puis les réglages rapides : les
        // deux restent, focus au dernier ouvert.
        let p = p.open(1).open(2);
        assert!(p.is_open(1) && p.is_open(2));
        assert_eq!(p.focus, 2);
        // L'ancien panneau historique (3) n'existe plus :
        // l'historique est un onglet de la sidebar
        // playlist/chapitres façon Nami, ouvrir 3 est
        // ignoré sans état inventé.
        assert_eq!(p.open(3), p);
        assert!(!p.is_open(3));
        // Échap ferme le focalisé seul, focus rendu à
        // l'autre ; second Échap ferme le dernier.
        let p = p.escape().unwrap();
        assert!(p.is_open(1) && !p.is_open(2));
        assert_eq!(p.focus, 1);
        let p = p.escape().unwrap();
        assert!(!p.any_open() && p.focus == 0);
        // Bascule : fermer la playlist ne touche pas les
        // réglages, rouvrir ne les ferme pas non plus.
        let p = DualPanels::default().open(2).toggle(1).toggle(1);
        assert!(p.is_open(2) && !p.is_open(1));
        assert_eq!(p.focus, 2);
        let p = p.toggle(1);
        assert!(p.is_open(1) && p.is_open(2));
        // Clic focalise un panneau ouvert seulement.
        assert_eq!(p.focus_panel(2).focus, 2);
        assert_eq!(p.focus_panel(3).focus, 1);
        // Inconnus ignorés, aucun état inventé.
        assert_eq!(p.open(99), p);
        assert_eq!(p.close(99), p);
    }
    #[test]
    fn sidebar_glisser_autre_panneau_ouvert() {
        // Autre panneau affiché 457,2 : plafond total 90 %
        // de 1920 = 1728, reste 1270,8 / k 1,27 = 1000,
        // borné 500 comme d'habitude sur grande fenêtre.
        assert_eq!(
            sidebar_drag_width_dual(360.0, -127.0, 1.27, 1920.0, false, 457.2),
            460.0);
        // Fenêtre 1000, autre 400 affichés : plafond
        // (900 − 400) / 1 = 500, élargir au-delà refusé.
        assert_eq!(
            sidebar_drag_width_dual(360.0, -10_000.0, 1.0, 1000.0, false, 400.0),
            500.0);
        // Fenêtre 800, autre 400 : plafond 320, le glisser
        // ne persiste aucune largeur invisible.
        assert_eq!(
            sidebar_drag_width_dual(300.0, -10_000.0, 1.0, 800.0, false, 400.0),
            320.0);
        // Départ déjà au-dessus du plafond (fenêtre rétrécie) :
        // pas d'écrasement, rétrécir suit le pointeur.
        assert_eq!(
            sidebar_drag_width_dual(460.0, 20.0, 1.0, 800.0, false, 400.0),
            440.0);
        // Autre aberrant = fermé, historique exact.
        assert_eq!(
            sidebar_drag_width_dual(360.0, -127.0, 1.27, 1920.0, false, f32::NAN),
            460.0);
    }
    #[test]
    fn sidebar_position_par_famille_iina() {
        // Cahier §5 : Settings et Playlist/Chapitres ont
        // chacun leur côté ; historique et Réglages suivent
        // la famille Réglages, fermé/inconnu = repos Réglages.
        assert_eq!(sidebar_kind(1), SidebarKind::PlaylistChapters);
        for panel in [0, 2, 3, 4, 99, -1] {
            assert_eq!(sidebar_kind(panel), SidebarKind::Settings, "panneau {panel}");
        }
        // Playlist à gauche, réglages à droite : chaque
        // panneau garde son côté, aucun ne déplace l'autre.
        assert!(sidebar_left_for_panel(1, false, true));
        assert!(!sidebar_left_for_panel(2, false, true));
        assert!(!sidebar_left_for_panel(3, false, true));
        assert!(!sidebar_left_for_panel(4, false, true));
        assert!(!sidebar_left_for_panel(0, false, true));
        // Inverse et cas identiques.
        assert!(!sidebar_left_for_panel(1, true, false));
        assert!(sidebar_left_for_panel(2, true, false));
        assert!(sidebar_left_for_panel(1, true, true));
        assert!(!sidebar_left_for_panel(1, false, false));
        // Deux réglages distincts, jamais l'ancien unique.
        assert_eq!(sidebar_pref_id(SidebarKind::Settings),
                   "interface.sidebar_position_settings");
        assert_eq!(sidebar_pref_id(SidebarKind::PlaylistChapters),
                   "interface.sidebar_position_playlist");
        assert_eq!(sidebar_width_pref_id(SidebarKind::Settings),
                   "interface.sidebar_width");
        assert_eq!(sidebar_width_pref_id(SidebarKind::PlaylistChapters),
                   "interface.sidebar_width_playlist");
    }
    #[test]
    fn sidebar_double_clic_retour_360() {
        assert_eq!(sidebar_reset_width(), 360.0);
        assert_eq!(sidebar_reset_width(), SIDEBAR_W);
    }
    #[test]
    fn bord_a_bord_marges_contenues() {
        let slot = |left, setting| Some(SidebarSlot { left, setting });
        // Coupé, réglages droite chez Redouane : marge droite
        // = affichée 457,2 / 1920, gauche 0. Gauche miroir.
        let (l, r) = edge_to_edge_margins(
            false, false, None, slot(false, 360.0), 1.27, 1920.0);
        assert_eq!(l, 0.0);
        assert!((r - 457.2 / 1920.0).abs() < 0.0001, "droite {r}");
        let (l, r) = edge_to_edge_margins(
            false, false, slot(true, 360.0), None, 1.27, 1920.0);
        assert!((l - 457.2 / 1920.0).abs() < 0.0001, "gauche {l}");
        assert_eq!(r, 0.0);
        // Deux sidebars opposées : une marge de chaque côté,
        // vidéo contenue entre les deux.
        let (l, r) = edge_to_edge_margins(
            false, false, slot(true, 300.0), slot(false, 500.0),
            1.0, 1920.0);
        assert!((l - 300.0 / 1920.0).abs() < 0.0001);
        assert!((r - 500.0 / 1920.0).abs() < 0.0001);
        // Même côté : les deux largeurs s'additionnent du
        // même côté, rien en face.
        let (l, r) = edge_to_edge_margins(
            false, false, slot(true, 300.0), slot(true, 400.0),
            1.0, 1920.0);
        assert!((l - 700.0 / 1920.0).abs() < 0.0001);
        assert_eq!(r, 0.0);
        // Réactivé, aucun panneau, musique/mini verrouillé :
        // zéro des deux côtés.
        for (edge, locked, playlist, settings) in [
            (true, false, slot(true, 360.0), slot(false, 360.0)),
            (false, false, None, None),
            (false, true, slot(true, 360.0), slot(false, 360.0)),
        ] {
            assert_eq!(
                edge_to_edge_margins(edge, locked, playlist, settings, 1.27, 1920.0),
                (0.0, 0.0)
            );
        }
        // Petite fenêtre deux panneaux : total plafonné
        // 90 %, marges proportionnelles, jamais au-delà.
        let (l, r) = edge_to_edge_margins(
            false, false, slot(true, 300.0), slot(false, 500.0),
            1.0, 800.0);
        assert!((l + r - 0.9).abs() < 0.0001);
        assert!((l / r - 0.6).abs() < 0.001);
        // Fenêtre invalide ou réglage aberrant : zéro ou
        // défaut assaini, jamais de ratio inventé.
        assert_eq!(
            edge_to_edge_margins(
                false, false, None, slot(false, 360.0), 1.0, f32::NAN),
            (0.0, 0.0)
        );
        let (_, r) = edge_to_edge_margins(
            false, false, None, slot(false, f32::NAN), f32::NAN, 1920.0);
        assert!((r - 360.0 / 1920.0).abs() < 0.0001);
    }

    #[test]
    fn densite_compacte_coherente_et_normale_inchangee() {
        let normal = panel_density(false);
        assert_eq!(normal.row_h, 40.0);
        assert_eq!(normal.row_pitch, 40.0, "ligne Nami 40, titre 13");
        assert_eq!(normal.tab_h, 34.0);
        let compact = panel_density(true);
        assert_eq!(compact.row_h, 34.0);
        assert_eq!(compact.row_pitch, 34.0);
        // Pas = hauteur + espacement des deux côtés, et
        // tout est réellement resserré, pas un seul champ.
        for d in [normal, compact] {
            assert_eq!(d.row_pitch, d.row_h + d.row_spacing);
        }
        assert!(compact.row_font < normal.row_font);
        assert!(compact.tab_h < normal.tab_h);
        assert!(compact.tab_font < normal.tab_font);
        assert!(compact.header_h < normal.header_h);
        assert!(compact.title_font < normal.title_font);
        assert!(compact.footer_h < normal.footer_h);
        assert!(compact.footer2_h < normal.footer2_h);
        assert!(compact.footer_font < normal.footer_font);
        assert!(compact.hover_btn < normal.hover_btn);
        assert!(compact.hover_btn <= compact.row_h);
        assert!(compact.pad_x < normal.pad_x);
        assert!(compact.pad_y < normal.pad_y);
        assert!(compact.layout_spacing < normal.layout_spacing);
    }

    #[test]
    fn densite_chrome_compacte_coherente_et_normale_inchangee() {
        let normal = chrome_density(false);
        // Historique strictement inchangé, coupé.
        assert_eq!(normal.osc_float_h, 86.0);
        assert_eq!(normal.osc_dock_h, 44.0);
        assert_eq!(normal.osc_row_y, 8.0);
        assert_eq!(normal.osc_dock_row_y, 7.0);
        assert_eq!(normal.menu_bar_h, 44.0);
        assert_eq!(normal.menu_row_h, 28.0);
        assert_eq!(normal.osc_top_y(), 44.0);
        assert_eq!(normal.menu_panel_h(5, 0), 4.0 + 5.0 * 28.0);
        assert_eq!(normal.menu_panel_h(7, 2), 4.0 + 5.0 * 28.0 + 18.0);
        // Largeur continue, aucune rupture de seuil :
        // carré musique 300, fenêtre étroite, plein écran.
        assert_eq!(ChromeDensity::menu_panel_w(300.0), 276.0);
        assert_eq!(ChromeDensity::menu_panel_w(559.0), 320.0);
        assert_eq!(ChromeDensity::menu_panel_w(560.0), 320.0);
        assert_eq!(ChromeDensity::menu_panel_w(1920.0), 320.0);
        assert_eq!(ChromeDensity::menu_panel_w(f32::NAN), 320.0);
        assert_eq!(normal.osc_seek_y(), 50.0);
        assert_eq!(normal.music_bottom_h, 96.0);
        assert_eq!(normal.music_seek_y, 72.0);
        assert_eq!(normal.music_bottom_pad(), 11.0);
        assert_eq!(normal.osd_pill_h(20.0, false), 40.0);
        assert_eq!(normal.osd_pill_h(20.0, true), 54.0);
        let compact = chrome_density(true);
        // Deltas du cahier appliqués : haut −4, bas −3,
        // dockée −6 ; rangée progression 13 aux deux
        // densités (temps 11 relevé, cible tactile élargie
        // par la TouchArea, pas par la rangée).
        assert_eq!(compact.osc_float_h, 76.0);
        assert_eq!(compact.osc_dock_h, 38.0);
        assert_eq!(normal.osc_row_y - compact.osc_row_y, 2.0);
        assert_eq!(normal.osc_pad_bottom - compact.osc_pad_bottom, 2.0);
        assert_eq!(compact.osc_seek_h, 24.0);
        assert!(compact.menu_bar_h < normal.menu_bar_h);
        assert!(compact.menu_bar_font < normal.menu_bar_font);
        assert!(compact.menu_row_h < normal.menu_row_h);
        assert!(compact.menu_row_font < normal.menu_row_font);
        assert_eq!(compact.osc_top_y(), 32.0);
        assert_eq!(compact.menu_panel_h(5, 0), 4.0 + 5.0 * 24.0);
        assert_eq!(compact.osc_seek_y(), 46.0);
        // Zone basse musique permanente 96 → 88 en
        // compact, progression 72 → 66, marge basse
        // 11 → 9, pilule défaut texte 20
        // = 40 → 36 (54 → 47 avec barre), padding 8 → 6.
        assert_eq!(compact.music_bottom_h, 88.0);
        assert_eq!(compact.music_seek_y, 66.0);
        assert_eq!(normal.music_bottom_h - compact.music_bottom_h, 8.0);
        assert_eq!(compact.music_bottom_pad(), 9.0);
        assert_eq!(compact.osd_pill_h(20.0, false), 36.0);
        assert_eq!(compact.osd_pill_h(20.0, true), 47.0);
        assert_eq!(compact.osd_pill_h(24.0, true), 24.0 * 1.2 + 12.0 + 11.0);
        assert_eq!(normal.osd_pill_h(24.0, true), 24.0 * 1.2 + 16.0 + 14.0);
        assert_eq!(compact.osd_pill_h(f32::NAN, false), 36.0);
        assert_eq!(compact.osd_pill_h(99.0, false), 24.0 * 1.2 + 12.0);
        assert_eq!(normal.osd_pill_h(10.0, false), 40.0);
        // Cohérence interne des deux densités : somme
        // relevée exacte haut+24+8+13+bas = hauteur, la
        // rangée dockée (30, inchangée) tient dans la
        // dockée, progression dockée 16 inchangée aussi.
        for d in [normal, compact] {
            assert!(d.osc_dock_row_y + 30.0 <= d.osc_dock_h);
            assert_eq!(d.osc_seek_y() + d.osc_seek_h + d.osc_pad_bottom,
                d.osc_float_h);
            assert!(d.osc_row_y + d.osc_row_h <= d.osc_seek_y(),
                "rangées OSC sans recouvrement");
            assert!(d.osc_dock_seek_y + 16.0 <= d.osc_dock_h);
            assert_eq!(d.menu_panel_h(0, 3), 4.0);
        }
    }

    #[test]
    fn menu_famille_ancre_sous_son_titre() {
        let d = chrome_density(false);
        // Barre 1920, panneau 340 : chaque famille sous
        // son titre (12 + i × 80), Aide (9) à 732, plus
        // jamais figé à gauche.
        assert_eq!(d.menu_family_x(0, 1920.0, 340.0, 1.0, false), 12.0);
        assert_eq!(d.menu_family_x(1, 1920.0, 340.0, 1.0, false), 12.0);
        assert_eq!(d.menu_family_x(9, 1920.0, 340.0, 1.0, false), 12.0);
        // k suit la barre, fenêtre étroite bornée à
        // droite, index aberrant ramené dans la barre.
        assert_eq!(d.menu_family_x(9, 1920.0, 340.0, 1.25, false), 15.0);
        assert_eq!(d.menu_family_x(9, 800.0, 340.0, 1.0, false), 12.0);
        assert_eq!(d.menu_family_x(-3, 1920.0, 340.0, 1.0, false), 12.0);
        assert_eq!(d.menu_family_x(99, 1920.0, 340.0, 1.0, false), 12.0);
        // Carré musique 300 : dix familles égales, panneau
        // presque pleine largeur borné dans la fenêtre.
        // Fenêtre étroite 700 : familles resserrées
        // avant la réserve épingle + boutons (178),
        // Aide ancrée sous son titre resserré.
        let aide700 = d.menu_family_x(9, 700.0, 200.0, 1.0, false);
        assert_eq!(aide700, 12.0);
        assert_eq!(d.menu_family_x(0, 300.0, 276.0, 1.0, true), 12.0);
        assert_eq!(d.menu_family_x(9, 300.0, 276.0, 1.0, true), 12.0);
        // Garde source : état vide centré (pile Nami),
        // aucun contenu d'accueil sous la barre de menus.
        let ui = include_str!("../ui/app.slint").replace("\r\n", "\n");
        assert!(ui.contains(
            "visible: root.empty-shown;"));
        assert!(ui.contains(
            "alignment: center;\n            spacing: 12px;"));
        assert!(!ui.contains(concat!("home-", "col-w")));
        let main = include_str!("main.rs").replace("\r\n", "\n");
        assert!(main.contains("chrome.menu_family_x(view.family"));
        // Petite fenêtre : libellés courts lisibles,
        // pleine largeur : libellés pleins IINA.
        assert!(ChromeDensity::menu_short_labels(0.59, false));
        assert!(ChromeDensity::menu_short_labels(1.0, true));
        assert!(!ChromeDensity::menu_short_labels(0.9, false));
        assert!(!ChromeDensity::menu_short_labels(1.0, false));
        assert!(ChromeDensity::menu_short_labels(f32::NAN, false));
        // Titre dans la ligne : place réelle exigée.
        assert!(ChromeDensity::title_in_bar(
            1920.0, 594.0, 178.0, 0.0));
        assert!(!ChromeDensity::title_in_bar(
            800.0, 594.0, 178.0, 0.0));
        assert!(!ChromeDensity::title_in_bar(
            f32::NAN, 594.0, 178.0, 0.0));
        let ui = include_str!("../ui/app.slint")
            .replace("\r\n", "\n");
        assert!(ui.contains("menu-btn-touch := TouchArea"));
        assert!(ui.contains("root.menu-family(\"Menu\")"));
        // Libellé visible « Menu » à côté du hamburger
        // (audit 23 déc. 2026) et réserve de barre
        // alignée sur le bouton élargi.
        assert!(ui.contains("text: \"Menu\";"));
        assert!(ui.contains("width: 96px * root.k; height: 32px * root.k;"));
        assert!(ui.contains("property <length> menus-end-w: 116px * root.k;"));
        assert!(ui.contains("root.title-in-bar"));
    }

    #[test]
    fn garde_ui_chrome_compact_sans_constante_orpheline() {
        let ui = include_str!("../ui/app.slint").replace("\r\n", "\n");
        let main = include_str!("main.rs").replace("\r\n", "\n");
        // Propriétés dérivées uniques : toutes les positions
        // qui dépendaient de 67/44/68/28 en dur passent par
        // elles, aux mêmes nombres que le modèle pur.
        for requis in [
            "property <length> osc-float-h: (root.compact-interface ? 76px : 86px) * root.k;",
            "property <length> osc-dock-h: (root.compact-interface ? 38px : 44px) * root.k;",
            "property <length> menu-bar-h: (root.compact-interface ? 32px : 44px) * root.k;",
            "property <length> osc-top-y: root.menu-bar-h;",
            "property <length> music-bottom-h: (root.compact-interface ? 88px : 96px) * root.k;",
            "height: root.music-mode ? root.music-bottom-h : root.osc-docked-video ? root.osc-dock-h : root.osc-float-h;",
            "property <length> osc-row-y: (root.compact-interface ? 6px : 8px) * root.k;",
            "property <length> osc-seek-y: root.osc-float-h - (root.compact-interface ? 30px : 36px) * root.k;",
            "property <length> osd-pill-h: (max(root.compact-interface ? 36px : 40px, root.osd-text-size * 1.2px + (root.compact-interface ? 12px : 16px)) + (root.osd-bar-shown ? (root.compact-interface ? 11px : 14px) : 0px)) * root.k;",
            "height: max(root.osd-pill-h,",
            "root.osc-position == 2 ? root.osc-top-y",
            "root.osc-float-y - self.height - 10px",
            "parent.height - root.osc-dock-h - self.height - 10px",
            "root.osc-top-y + root.osc-dock-h + 10px * root.k",
            "(root.osc-position == 1 ? parent.height - root.osc-dock-h : root.osc-float-y)",
            "y: root.osc-float-y;",
            "height: root.osc-float-h;",
            "height: root.menu-bar-h;",
            // MenuPanel reçoit la densité, lignes et en-tête
            // resserrés, hauteur dérivée jamais recopiée.
            "in property <bool> compact: false;",
            "property <length> row-h: root.compact ? 24px : 28px;",
            "height: min(root.panel-max-height, 4px + (root.items.length - root.separator-count) * root.row-h + root.separator-count * 9px);",
            "content-height: root.open ? (root.items.length - root.separator-count) * root.row-h + root.separator-count * 9px : 0px;",
            "compact: root.compact-interface;",
            // Barre flottante déplaçable (cahier §2) :
            // fractions, position bornée source unique,
            // fond saisissable flottante seulement.
            "in-out property <float> osc-center-frac: 0.5;",
            "in-out property <float> osc-bottom-frac: 0.9;",
            "property <length> osc-float-x: root.video-zone-x + max(0px, min(root.osc-center-frac * root.video-zone-w - root.osc-w / 2, max(0px, root.video-zone-w - root.osc-w)));",
            "property <length> osc-float-y: max(0px, min(root.osc-bottom-frac * root.height - root.osc-float-h, max(0px, root.height - root.osc-float-h)));",
            "x: root.music-mode ? 0px : root.osc-docked-video ? root.video-zone-x : root.osc-float-x;",
            "callback osc-drag-started();",
            "callback osc-reset();",
            "mouse-cursor: root.osc-dragging ? grabbing",
        ] {
            assert!(ui.contains(requis), "garde UI chrome absente : {requis}");
        }
        // Plus aucune constante orpheline de l'ancienne
        // géométrie dans les positions dépendantes.
        // (Le −44 de la pilule volume musique et la largeur
        // 44 du libellé vitesse sont d'autres géométries,
        // hors densité OSC.)
        for interdit in ["460px * root.k", "68px * root.k",
            "osc-docked ? 44px", "height - 44px",
            "72px * root.k - self.height",
            "max(44px, root.osd-text-size"] {
            assert!(!ui.contains(interdit),
                "constante orpheline encore présente : {interdit}");
        }
        // Comptage, pas seulement présence : la pilule OSD
        // principale (hauteur + rangée d'actions capture),
        // son texte, ses boutons et la pilule au-dessus des
        // modales lisent la propriété dérivée unique.
        assert_eq!(ui.matches("root.osd-pill-h").count(), 6);
        assert!(ui.contains("height: max(root.osd-pill-h,"));
        assert!(ui.contains("osd-label.preferred-height"));
        assert!(ui.contains(
            "+ (root.screenshot-actions-shown ? 42px * root.k : 0px);"));
        assert_eq!(ui.matches("root.music-bottom-h").count(), 3);
        // Position flottante lue par la barre, l'overlay
        // masquée et la bulle/bloc titre : source unique,
        // plus aucune formule 0,9 recopiée.
        assert!(!ui.contains("parent.height * 0.9"));
        assert!(main.contains("osc_drag_position_snapped("));
        // Repères d'aimantation : propriétés publiées par
        // Rust, lignes bleues pendant le glisser seulement.
        for requis in [
            "in-out property <bool> osc-snap-center: false;",
            "in-out property <bool> osc-snap-bottom: false;",
            "visible: root.osc-dragging && root.osc-snap-center",
            "visible: root.osc-dragging && root.osc-snap-bottom",
        ] {
            assert!(ui.contains(requis), "repère aimant absent : {requis}");
        }
        for requis in [
            "app.set_osc_snap_center(position.2);",
            "app.set_osc_snap_bottom(position.3);",
            "app.set_osc_snap_center(false);",
            "app.set_osc_snap_bottom(false);",
        ] {
            assert!(main.contains(requis), "câblage repère absent : {requis}");
        }
        assert!(main.contains("interface.osc_center_x"));
        // Câblage Rust : géométrie des menus depuis le
        // modèle pur, plus de 42/30/68 recopiés.
        for requis in [
            "pandia_neuf::layout::chrome_density(app.get_compact_interface())",
            "chrome.menu_panel_h(root_len, root_separators)",
            "chrome.menu_panel_h(sub_len, sub_separators)",
            "chrome.osc_top_y() * k",
            "chrome.menu_bar_h * k",
            "separators_before_parent as f32 * (chrome.menu_row_h - 9.0)",
            "app.set_menu_selected_separators_before",
            "app.set_menu_sub_selected_separators_before",
        ] {
            assert!(main.contains(requis), "câblage chrome absent : {requis}");
        }
    }

    #[test]
    fn garde_ui_finition_osc_osd_iina() {
        // Finition visuelle OSC + OSD (cahier §2/§9) :
        // géométrie relevée, ombres des surfaces flottantes
        // seulement, niveaux de gris, volume 0..max avec
        // entaille, vitesse 10, OSD au contenu texte 20.
        let ui = include_str!("../ui/app.slint").replace("\r\n", "\n");
        let main = include_str!("main.rs").replace("\r\n", "\n");
        for requis in [
            "property <length> osc-row-h: (root.music-mode ? 28px : root.osc-docked-video ? 30px : root.compact-interface ? 36px : 40px) * root.k;",
            "drop-shadow-blur: root.music-mode || root.osc-docked ? 0px : 24px * root.k;",
            "out property <color> shadow: high-contrast ? transparent",
            "background: Palette.veil-55;",
            "width: 3px * root.k;",
            "if root.volume-max > 100: Rectangle {",
            "x: parent.width * 100 / root.volume-max - 1px * root.k;",
            "width: 16px * root.k;",
            "accessible-value-maximum: root.volume-max;",
            "in-out property <float> volume-max: 130;",
            "in-out property <float> osd-text-size: 20;",
            "osd-label.preferred-width + 32px * root.k",
            "osd-modal-label.preferred-width + 32px * root.k",
        ] {
            assert!(ui.contains(requis), "finition OSC/OSD absente : {requis}");
        }
        // Vitesse masquée à 1x, temps Caption 12.
        assert!(ui.contains("visible: root.title-in-bar && root.speed != 1.0;"));
        assert_eq!(ui.matches("font-size: 12px * root.k;").count() >= 2, true);
        // Plus aucun plafond volume 130 en dur dans l'UI.
        assert!(!ui.contains("min(130,"));
        assert!(main.contains("app.set_volume_max(max_volume(prefs) as f32);"));
        // Piste flottante 344 à largeur cible 460.
        assert_eq!(crate::seek_preview::OSC_WIDTH_PT
            - crate::seek_preview::TRACK_INSET_PT, 380.0);
        assert_eq!(crate::seek_preview::TRACK_OFFSET_PT, 70.0);
    }

    #[test]
    fn chrome_musique_masque_sauf_bord_haut_ou_menu_famille() {
        // Hors musique : chrome toujours voulu, inchangé.
        for revealed in [false, true] {
            for menu in [false, true] {
                assert!(music_chrome_wanted(false, revealed, menu));
            }
        }
        // Musique au repos / survol pochette : masqué.
        assert!(!music_chrome_wanted(true, false, false));
        // Bord haut révélé ou menu de famille (F10) : là.
        assert!(music_chrome_wanted(true, true, false));
        assert!(music_chrome_wanted(true, false, true));
        assert!(music_chrome_wanted(true, true, true));
        // Hystérésis : bord haut révèle, sous le chrome
        // referme, entre les deux l'état tient (descente
        // vers une famille sans clignotement).
        assert!(music_chrome_reveal_update(false, 0.0, 1.0));
        assert!(music_chrome_reveal_update(false, 8.0, 1.0));
        assert!(!music_chrome_reveal_update(false, 8.1, 1.0));
        assert!(music_chrome_reveal_update(true, 68.0, 1.0));
        assert!(music_chrome_reveal_update(true, 76.0, 1.0));
        assert!(!music_chrome_reveal_update(true, 76.1, 1.0));
        assert!(!music_chrome_reveal_update(false, 200.0, 1.0));
        // Seuils × k, k aberrant assaini, Y aberrant = gardé.
        assert!(music_chrome_reveal_update(false, 10.0, 1.27));
        assert!(!music_chrome_reveal_update(false, 10.2, 1.27));
        assert!(music_chrome_reveal_update(true, 96.0, 1.27));
        assert!(!music_chrome_reveal_update(true, 97.0, 1.27));
        assert!(music_chrome_reveal_update(true, f32::NAN, 1.0));
        assert!(!music_chrome_reveal_update(false, f32::NAN, f32::NAN));
        assert!(music_chrome_reveal_update(false, 8.0, f32::NAN));
    }

    #[test]
    fn chrome_plein_ecran_masque_sauf_bord_haut() {
        // Plein écran film au repos : masqué même OSC
        // visible et même en pause (inchangé).
        assert!(!top_chrome_visible(
            true, true, false, false, true, false, false, false, false, true, 0));
        assert!(!top_chrome_visible(
            true, true, false, true, true, false, false, false, false, true, 0));
        // Bord haut révélé ou menu de famille : là.
        assert!(top_chrome_visible(
            true, true, false, false, true, false, false, true, false, false, 0));
        assert!(top_chrome_visible(
            true, true, false, false, true, false, false, false, true, false, 0));
        // Dockée haut : permanent, pas de trou au-dessus.
        assert!(top_chrome_visible(
            true, true, false, false, true, false, false, false, false, false, 2));
        // Maximisé en lecture : masqué au repos même OSC
        // visible, révélé au bord haut, pause = chrome là.
        assert!(!top_chrome_visible(
            true, false, true, false, true, false, false, false, false, true, 0));
        assert!(top_chrome_visible(
            true, false, true, false, true, false, false, true, false, false, 0));
        assert!(top_chrome_visible(
            true, false, true, true, true, false, false, false, false, false, 0));
        // Fenêtre normale en lecture : historique, suit
        // l'OSC, pause force le chrome.
        assert!(top_chrome_visible(
            true, false, false, false, true, false, false, false, false, true, 0));
        assert!(!top_chrome_visible(
            true, false, false, false, true, false, false, false, false, false, 0));
        assert!(top_chrome_visible(
            true, false, false, true, true, false, false, false, false, false, 0));
        // État vide maximisé : menus là même sans OSC.
        assert!(top_chrome_visible(
            true, false, true, true, false, false, false, false, false, false, 0));
        // Musique/mini non révélés : chrome-wanted faux
        // tranche avant tout, même plein écran.
        assert!(!top_chrome_visible(
            false, true, true, false, true, true, false, true, true, true, 2));
        // Musique révélée : formule historique, pas la
        // branche film maximisé.
        assert!(top_chrome_visible(
            true, false, true, false, true, true, false, false, false, true, 0));
        // Mêmes seuils de révélation que la musique.
        assert!(top_chrome_reveal_update(false, 8.0, 1.0));
        assert!(!top_chrome_reveal_update(false, 8.1, 1.0));
        assert!(top_chrome_reveal_update(true, 76.0, 1.0));
        assert!(!top_chrome_reveal_update(true, 76.1, 1.0));
    }

    #[test]
    fn garde_ui_chrome_musique_bord_haut() {
        let ui = include_str!("../ui/app.slint").replace("\r\n", "\n");
        let main = include_str!("main.rs").replace("\r\n", "\n");
        for requis in [
            "property <bool> music-chrome-revealed: false;",
            "property <bool> chrome-wanted: (!root.music-mode && !root.mini-mode)",
            "|| root.music-chrome-revealed",
            "|| (root.menu-open && !root.menu-context);",
            "root.music-chrome-revealed = false;",
            "property <bool> top-chrome-visible: root.chrome-wanted",
            "property <bool> menu-bar-wanted: root.top-chrome-visible;",
            "property <bool> top-chrome-revealed: false;",
            "root.window-maximized && !root.paused",
            "root.has-media && !root.music-mode && !root.mini-mode && !root.top-chrome-visible",
            "property <bool> top-chrome-visible: root.chrome-wanted",
            "root.top-chrome-revealed = true;",
            "root.top-chrome-revealed = false;",
            "opacity: root.top-chrome-visible ? 1 : 0;",
            "enabled: root.top-chrome-visible;",
            "opacity: root.title-wanted ? 1 : 0;",
            "opacity: root.fs-status-wanted ? 1 : 0;",
            "if (root.playlist-open) {",
            "if (root.settings-panel != 0) {",
            "y: root.music-mode || root.mini-mode || root.fullscreen",
            "|| root.window-maximized",
            "height: root.music-mode || root.mini-mode || root.fullscreen",
            "&& self.mouse-y > 76px * root.k) {",
            "if ((root.music-mode || root.mini-mode)",
            "visible: root.mini-mode && root.has-media && !root.music-mode;",
            "opacity: root.mini-mode && !root.osc-visible ? 1 : 0;",
            "root.music-chrome-revealed = true;",
            "property <length> osd-y: (root.music-mode",
            "? (root.chrome-wanted ? 44px : 8px) * root.k",
        ] {
            assert!(ui.contains(requis),
                "garde UI chrome musique absente : {requis}");
        }
        // Les deux pilules OSD (normale + modale) lisent la
        // même position dérivée, aucune recopie 48 en dur.
        assert_eq!(ui.matches("y: root.osd-y;").count(), 2);
        assert!(!ui.contains("y: 48px * root.k;"),
            "OSD encore calé sous un titre absent en musique");
        // Aide : le geste bord haut / F10 est dit par la
        // touche aide F1 (bras menu Aide purgé, absent de
        // Nami), jamais un geste secret.
        assert_eq!(main.matches(
            "Maj+F10/touche Menu menu contextuel").count(), 1);
    }

    #[test]
    fn ajuster_fenetre_native_bornee_ecran() {
        // Native sous l'écran : taille exacte du film.
        assert_eq!(
            fit_window_size(1280.0, 720.0, 320.0, 200.0, 1900.0, 1015.0, &[]),
            Some((1280.0, 720.0))
        );
        // 4K sur écran 1920 borné 1900×1015 : réduction au
        // ratio, hauteur d'abord ici.
        let (w, h) = fit_window_size(3840.0, 2160.0, 320.0, 200.0, 1900.0, 1015.0, &[])
            .unwrap();
        assert!((h - 1015.0).abs() < 0.5, "hauteur {h}");
        assert!((w / h - 3840.0 / 2160.0).abs() < 0.001);
        assert!(w <= 1900.0);
        // Vertical : hauteur bornée, ratio gardé.
        let (w, h) = fit_window_size(720.0, 1280.0, 320.0, 200.0, 1900.0, 1015.0, &[])
            .unwrap();
        assert!((h - 1015.0).abs() < 0.5);
        assert!((w - 571.0).abs() < 1.0, "largeur {w}");
        // Minuscule : plancher d'usage proportionnel.
        let (w, h) = fit_window_size(160.0, 90.0, 320.0, 200.0, 1900.0, 1015.0, &[])
            .unwrap();
        assert!((h - 200.0).abs() < 0.5);
        assert!(w >= 320.0);
        // Invalides : refus, aucune taille devinée.
        for (vw, vh) in [(0.0, 720.0), (1280.0, -1.0), (f32::NAN, 720.0)] {
            assert_eq!(
                fit_window_size(vw, vh, 320.0, 200.0, 1900.0, 1015.0, &[]),
                None
            );
        }
        assert_eq!(
            fit_window_size(1280.0, 720.0, 320.0, 200.0, f32::NAN, 1015.0, &[]),
            None
        );
        // Bornes minuscules : pas de panique de clamp,
        // l'écran gagne sur le plancher.
        assert_eq!(
            fit_window_size(1280.0, 720.0, 320.0, 200.0, 0.5, 0.5, &[]),
            Some((0.5, 0.5))
        );
    }

    #[test]
    fn ajuster_fenetre_sidebar_contenue_point_fixe() {
        // Panneau ouvert bord-à-bord coupé : totale = vidéo
        // native + sidebar affichée à l'échelle unique,
        // donc zone vidéo contenue = native.
        let (w, h) = fit_window_size(
            1280.0, 720.0, 320.0, 200.0, 1900.0, 1015.0, &[360.0],
        )
        .unwrap();
        assert_eq!(h, 720.0);
        let sidebar = sidebar_display_width(360.0, proportion_k(w), w);
        assert!((w - sidebar - 1280.0).abs() < 1.0,
            "totale {w}, sidebar {sidebar}, zone {}", w - sidebar);
        assert_eq!(w, 1280.0 + 360.0, "échelle unique : {w}");
        // Borné écran avec sidebar : totale dans l'écran,
        // zone = totale - sidebar finale, ratio du film.
        let (w, h) = fit_window_size(
            1920.0, 1080.0, 320.0, 200.0, 1900.0, 1015.0, &[360.0],
        )
        .unwrap();
        assert!(w <= 1900.0 && h <= 1015.0, "{w}×{h}");
        let sidebar = sidebar_display_width(360.0, proportion_k(w), w);
        assert!(((w - sidebar) / h - 1920.0 / 1080.0).abs() < 0.002,
            "zone {}×{h}", w - sidebar);
        // Deux sidebars ouvertes : totale = vidéo native +
        // les deux affichées à la taille finale.
        let (w, h) = fit_window_size(
            1280.0, 720.0, 320.0, 200.0, 2560.0, 1440.0,
            &[300.0, 400.0],
        )
        .unwrap();
        assert_eq!(h, 720.0);
        let sidebars = (300.0 + 400.0) * proportion_k(w);
        assert!((w - sidebars.min(w * 0.9) - 1280.0).abs() < 1.0,
            "totale {w}, sidebars {sidebars}, zone {}",
            w - sidebars.min(w * 0.9));
        // Bord-à-bord activé / panneau fermé : pas de
        // réserve, totale = vidéo seule.
        assert_eq!(
            fit_window_size(1280.0, 720.0, 320.0, 200.0, 1900.0, 1015.0, &[]),
            Some((1280.0, 720.0))
        );
    }

    #[test]
    fn tailles_fenetre_clavier_nami() {
        // Moitié / réelle / double d'une vidéo 1280×720,
        // bornées à la zone de travail, ratio gardé.
        let half = window_size_at_aspect(
            640.0, 1280.0, 720.0, 320.0, 200.0,
            1900.0, 1015.0, &[]).unwrap();
        assert_eq!(half, (640.0, 360.0));
        let actual = window_size_at_aspect(
            1280.0, 1280.0, 720.0, 320.0, 200.0,
            1900.0, 1015.0, &[]).unwrap();
        assert_eq!(actual, (1280.0, 720.0));
        // Double borné par la hauteur de travail.
        let (w, h) = window_size_at_aspect(
            2560.0, 1280.0, 720.0, 320.0, 200.0,
            1900.0, 1015.0, &[]).unwrap();
        assert!(w <= 1900.0 && (h - 1015.0).abs() < 0.1,
                "double borné {w}×{h}");
        assert!((w / h - 1280.0 / 720.0).abs() < 0.001);
        // Ajustement à l'écran : cible immense, plus
        // grande taille au ratio dans la zone.
        let (w, h) = window_size_at_aspect(
            32768.0, 1280.0, 720.0, 320.0, 200.0,
            1900.0, 1015.0, &[]).unwrap();
        assert!((h - 1015.0).abs() < 0.1 && w <= 1900.0);
        // Plus petit / plus grand : ×1/1,1 et ×1,1, aller
        // et retour exacts hors bornes.
        let smaller = window_size_at_aspect(
            1280.0 / 1.1, 1280.0, 720.0, 320.0, 200.0,
            1900.0, 1015.0, &[]).unwrap();
        let back = window_size_at_aspect(
            smaller.0 * 1.1, 1280.0, 720.0, 320.0, 200.0,
            1900.0, 1015.0, &[]).unwrap();
        assert!((back.0 - 1280.0).abs() < 0.1
            && (back.1 - 720.0).abs() < 0.1);
        // Plancher d'usage : moitié d'une petite vidéo
        // agrandie proportionnellement au plancher.
        let (w, h) = window_size_at_aspect(
            160.0, 320.0, 180.0, 320.0, 200.0,
            1900.0, 1015.0, &[]).unwrap();
        assert!(w >= 320.0 && h >= 200.0, "plancher {w}×{h}");
        // Sidebar contenue ajoutée à la totale, zone
        // vidéo à la taille visée.
        let (w, h) = window_size_at_aspect(
            1280.0, 1280.0, 720.0, 320.0, 200.0,
            2560.0, 1440.0, &[360.0]).unwrap();
        assert!((w - 1640.0).abs() < 1.0 && (h - 720.0).abs() < 0.1,
                "sidebar contenue {w}×{h}");
        // Invalides : refus net, aucune taille inventée.
        for (t, aw, ah) in [
            (0.0, 1280.0, 720.0), (f32::NAN, 1280.0, 720.0),
            (640.0, 0.0, 720.0), (640.0, 1280.0, -1.0),
        ] {
            assert!(window_size_at_aspect(
                t, aw, ah, 320.0, 200.0, 1900.0, 1015.0, &[])
                .is_none());
        }
        // Centrage dans la zone de travail, borné dedans.
        assert_eq!(
            centered_window_position(
                0.0, 0.0, 1920.0, 1040.0, 1280.0, 720.0),
            (320.0, 160.0));
        assert_eq!(
            centered_window_position(
                1920.0, 0.0, 1920.0, 1040.0, 2560.0, 1440.0),
            (1920.0, 0.0));
    }

    #[test]
    fn ajuster_fenetre_refus_honnetes() {
        let ok = FitContext {
            has_media: true, audio_only: false, has_video: true,
            music: false, mini: false, fullscreen: false,
        };
        assert!(fit_available(ok));
        assert_eq!(fit_refusal(ok), None);
        for ctx in [
            FitContext { has_media: false, ..ok },
            FitContext { audio_only: true, ..ok },
            FitContext { has_video: false, ..ok },
            FitContext { music: true, ..ok },
            FitContext { mini: true, ..ok },
            FitContext { fullscreen: true, ..ok },
        ] {
            assert!(!fit_available(ctx), "{ctx:?}");
            assert!(fit_refusal(ctx).is_some_and(|m| !m.is_empty()));
        }
        // Géométrie verrouillée dite avant l'absence vidéo.
        let ctx = FitContext { music: true, has_media: false, ..ok };
        assert!(fit_refusal(ctx).unwrap().contains("musique"));
    }

    #[test]
    fn ajuster_fenetre_position_dans_zone_travail() {
        // Tient déjà : aucun déplacement.
        assert_eq!(
            clamp_window_position(100.0, 50.0, 1280.0, 720.0, 0.0, 0.0, 1920.0, 1040.0),
            (100.0, 50.0)
        );
        // Déborde à droite/bas : ramenée juste assez.
        assert_eq!(
            clamp_window_position(1000.0, 600.0, 1280.0, 720.0, 0.0, 0.0, 1920.0, 1040.0),
            (640.0, 320.0)
        );
        // Second écran (zone décalée) respecté.
        assert_eq!(
            clamp_window_position(2000.0, 100.0, 1280.0, 720.0, 1920.0, 0.0, 1920.0, 1040.0),
            (2000.0, 100.0)
        );
        // Plus grande que la zone : coin de la zone.
        assert_eq!(
            clamp_window_position(500.0, 500.0, 2500.0, 720.0, 0.0, 0.0, 1920.0, 1040.0),
            (0.0, 320.0)
        );
        assert_eq!(
            clamp_window_position(f32::NAN, 0.0, 1280.0, 720.0, 0.0, 0.0, 1920.0, 1040.0).1,
            0.0
        );
    }

    #[test]
    fn garde_ui_layout_densite_et_proprietes() {
        let ui = include_str!("../ui/app.slint").replace("\r\n", "\n");
        let main = include_str!("main.rs").replace("\r\n", "\n");
        // Propriétés publiées par Rust, densité dérivée en
        // formules conditionnelles aux mêmes nombres que le
        // modèle pur (normal = historique, compact resserré).
        for requis in [
            "in-out property <bool> edge-to-edge: true;",
            "in-out property <bool> compact-interface: false;",
            "property <length> panel-row-h: root.compact-interface ? 34px : 40px;",
            "property <length> panel-row-spacing: 0px;",
            "property <length> panel-row-pitch: root.panel-row-h + root.panel-row-spacing;",
            "property <length> panel-row-font: root.compact-interface ? 12px : Palette.font-row;",
            "property <length> panel-tab-h: root.compact-interface ? 28px : 34px;",
            "property <length> panel-tab-font: root.compact-interface ? 13px : Palette.font-body;",
            // Sidebars sous le chrome du haut, onglets jamais
            // coupés par titre + menus (tests écran 22 déc.).
            "property <length> sidebar-top-y: root.has-media && !root.music-mode && !root.mini-mode && !root.top-chrome-visible",
            "? 0px : root.menu-bar-h;",
            ": root.sidebar-top-y;",
            "panel-y: root.sidebar-top-y;",
            "max(0px, root.height - root.sidebar-top-y)",
            // Pas dynamique partout : contenu, glisser,
            // indicateurs, auto-défilement. Aucun 36 en dur
            // dans la géométrie des lignes.
            "content-height: root.open\n                ? root.items.length * root.effective-row-pitch",
            "spacing: root.effective-row-spacing;",
            "height: item.kind == 8\n                        ? root.eq-row-h : root.effective-row-h;",
            "/ root.effective-row-pitch))",
            "root.playlist-drag-insert * root.effective-row-pitch",
            "+ panel-flick.height - root.effective-row-pitch",
            "playlist-drag-from * root.effective-row-pitch",
        ] {
            assert!(ui.contains(requis), "garde UI layout absente : {requis}");
        }
        assert!(!ui.contains("* 36px"), "pas de ligne encore en dur");
        assert!(!ui.contains("/ 36px"), "glisser encore en dur");
        // Câblage Rust : préférences, marges au changement,
        // marge basse musique intacte à côté.
        for requis in [
            "\"interface.edge_to_edge\"",
            "\"interface.compact_interface\"",
            "app.set_edge_to_edge(edge_to_edge);",
            "app.set_compact_interface(compact_interface);",
            "pandia_neuf::layout::edge_to_edge_margins(",
            "\"video-margin-ratio-left\"",
            "\"video-margin-ratio-right\"",
            "\"video-margin-ratio-bottom\"",
            "edge_margins_applied",
        ] {
            assert!(main.contains(requis), "câblage layout absent : {requis}");
        }
    }
    #[test]
    fn garde_ui_barre_titre_epingle() {
        let ui = include_str!("../ui/app.slint").replace("\r\n", "\n");
        let main = include_str!("main.rs").replace("\r\n", "\n");
        // Barre de titre fine IINA (cahier §1) : filet,
        // titre 13 centré sans panda (23 déc. 2026),
        // épingle 12 monochrome si premier plan, zone
        // fermée sans clic avalé.
        for requis in [
            "in-out property <bool> pin-on-top: false;",
            "width: 16px * root.k; height: 16px * root.k;",
            "font-weight: 700;",
            "width: 12px * root.k; height: 16px * root.k;",
            "root.pin-on-top || root.music-mode || root.mini-mode ? Palette.accent : Palette.text",
            "accessible-checked: root.pin-on-top || root.music-mode || root.mini-mode;",
            "enabled: root.title-wanted;",
            "root.tool-clicked(\"pin\");",
            "background: Palette.surface;",
            "x: root.title-bar-x;",
            "Imposé en mode musique/mini",
        ] {
            assert!(ui.contains(requis), "garde titre absente : {requis}");
        }
        // Une seule logique partagée menu + épingle.
        for requis in [
            "fn toggle_user_always_on_top(",
            "app.set_pin_on_top(on);",
            "\"pin\" => {",
            "toggle_user_always_on_top(",
            "Always on top in music/mini mode",
        ] {
            assert!(main.contains(requis), "câblage épingle absent : {requis}");
        }
        assert_eq!(
            main.matches("Premier plan permanent en mode musique/mini").count(),
            1,
            "logique premier plan dupliquée"
        );
    }

    #[test]
    fn outils_osc_defaut_historique_exact() {
        // Absent/illisible = défaut Nami (musique
        // masquée, quatre autres affichés), géométrie
        // historique au point près : aucun changement
        // visible pour qui ne touche pas au réglage.
        for tools in [OscTools::default(), OscTools::from_options([None; 5])] {
            assert_eq!(tools.as_array(),
                [true, true, false, true, true]);
            assert_eq!(tools.count(), 4);
            assert_eq!(tools.width_pt(), 96.0);
            assert_eq!(tools.cluster_pt(), 104.0);
            assert_eq!(tools.tools_right_pt(), 108.0);
            assert_eq!(tools.volume_right_pt(), 224.0);
            assert_eq!(tools.docked_tools_min_w_pt(), Some(560.0));
            assert_eq!(tools.docked_volume_min_w_pt(), 700.0);
            assert_eq!(tools.docked_track_geometry_pt(700.0, 1.0), (194.0, 480.0));
            assert_eq!(tools.docked_track_geometry_pt(699.0, 1.0), (194.0, 364.0));
            assert_eq!(tools.docked_track_geometry_pt(559.0, 1.0), (194.0, 260.0));
            assert_eq!(tools.docked_track_geometry_pt(359.0, 1.0), (140.0, 152.0));
            assert_eq!(tools.docked_duration_right_pt(700.0, 1.0), 278.0);
            assert_eq!(tools.docked_duration_right_pt(560.0, 1.0), 162.0);
            assert_eq!(tools.docked_duration_right_pt(400.0, 1.0), 58.0);
        }
        // Une valeur illisible isolée ne perd que son
        // repli : les choix explicites voisins tiennent.
        let mixte = OscTools::from_options(
            [Some(false), None, Some(true), None, None]);
        assert_eq!(mixte.as_array(),
            [false, true, true, true, true]);
        assert_eq!(mixte.count(), 4);
    }

    #[test]
    fn outils_osc_trente_deux_combinaisons() {
        // Exhaustif : nombre, largeur 24 × n, groupe
        // docké, seuils et retraits suivent le seul
        // nombre d'outils, quel que soit lesquels.
        for mask in 0u8..32 {
            let shown = [
                mask & 1 != 0, mask & 2 != 0,
                mask & 4 != 0, mask & 8 != 0,
                mask & 16 != 0,
            ];
            let tools = OscTools::from_options(shown.map(Some));
            let n = shown.into_iter().filter(|v| *v).count();
            assert_eq!(tools.count(), n, "masque {mask}");
            assert_eq!(tools.width_pt(), 24.0 * n as f32, "masque {mask}");
            let cluster = if n == 0 { 0.0 } else { 24.0 * n as f32 + 8.0 };
            assert_eq!(tools.cluster_pt(), cluster, "masque {mask}");
            assert_eq!(tools.tools_right_pt(), 12.0 + 24.0 * n as f32);
            assert_eq!(tools.volume_right_pt(), 120.0 + cluster);
            assert_eq!(tools.docked_volume_min_w_pt(), 596.0 + cluster);
            // Piste préservée aux seuils : 220 × k avec
            // volume, 196 × k avec outils seuls.
            let volume_min = tools.docked_volume_min_w_pt();
            assert!(tools.docked_volume_shown(volume_min, 1.0));
            assert!(!tools.docked_volume_shown(volume_min - 1.0, 1.0));
            assert_eq!(
                tools.docked_track_geometry_pt(volume_min, 1.0),
                (194.0, 376.0 + cluster), "masque {mask}");
            assert_eq!(volume_min - (376.0 + cluster), 220.0);
            match tools.docked_tools_min_w_pt() {
                Some(tools_min) => {
                    assert_eq!(tools_min, 464.0 + 24.0 * n as f32);
                    assert!(tools.docked_tools_shown(tools_min, 1.0));
                    assert!(!tools.docked_tools_shown(tools_min - 1.0, 1.0));
                    assert_eq!(
                        tools.docked_track_geometry_pt(tools_min, 1.0),
                        (194.0, 268.0 + 24.0 * n as f32), "masque {mask}");
                    assert_eq!(tools_min - (268.0 + 24.0 * n as f32), 196.0);
                    assert_eq!(
                        tools.docked_duration_right_pt(tools_min, 1.0),
                        66.0 + 24.0 * n as f32);
                }
                None => {
                    assert_eq!(n, 0);
                    // Aucun outil : jamais montrés, même
                    // très large ; volume recollé à droite
                    // (marge 12), piste et durée sans trou.
                    assert!(!tools.docked_tools_shown(4000.0, 1.0));
                    assert_eq!(tools.volume_right_pt(), 120.0);
                    assert_eq!(
                        tools.docked_track_geometry_pt(4000.0, 1.0),
                        (194.0, 376.0));
                    assert_eq!(tools.docked_duration_right_pt(4000.0, 1.0), 174.0);
                    assert_eq!(
                        tools.docked_track_geometry_pt(500.0, 1.0),
                        (194.0, 260.0));
                }
            }
            // k invalide ou largeur illisible : repli sûr,
            // aucun groupe inventé.
            assert!(!tools.docked_volume_shown(f32::NAN, 1.0));
            assert_eq!(
                tools.docked_volume_shown(volume_min, f32::NAN),
                tools.docked_volume_shown(volume_min, 1.0));
        }
    }

    #[test]
    fn osc_focus_clavier_navigation() {
        // Vidéo flottante par défaut : transport, durée,
        // volume, quatre outils (indices 0,1,2,7,8,9,10,
        // 12,13 ; mode musique 11 masqué par défaut),
        // zones musique absentes sautées.
        let video = 0b11_0111_1000_0111u32;
        assert_eq!(osc_focus_step(-1, false, video), 0);
        assert_eq!(osc_focus_step(0, false, video), 1);
        assert_eq!(osc_focus_step(2, false, video), 7);
        assert_eq!(osc_focus_step(10, false, video), 12);
        assert_eq!(osc_focus_step(13, false, video), -1);
        assert_eq!(osc_focus_step(-1, true, video), 13);
        // Bouton musique activé : il entre entre
        // playlist (10) et réglages rapides (12).
        let video_music = video | 1 << 11;
        assert_eq!(osc_focus_step(10, false, video_music), 11);
        assert_eq!(osc_focus_step(11, false, video_music), 12);
        assert_eq!(osc_focus_step(7, true, video), 2);
        assert_eq!(osc_focus_step(0, true, video), -1);
        // Musique, pilule volume fermée : transport,
        // musique, durée (0..7 sauf volume), pas d'outils.
        let music = 0b0_0000_1000_0111u32 | 0b1111 << 3;
        assert_eq!(osc_focus_step(2, false, music), 3);
        assert_eq!(osc_focus_step(6, false, music), 7);
        assert_eq!(osc_focus_step(7, false, music), -1);
        assert_eq!(osc_focus_step(-1, true, music), 7);
        // Pilule volume ouverte : le curseur entre après
        // la durée, avant la sortie.
        let music_vol = music | 1 << 8;
        assert_eq!(osc_focus_step(7, false, music_vol), 8);
        assert_eq!(osc_focus_step(8, false, music_vol), -1);
        // Outils personnalisés réduits, étiquettes et
        // volume retirés en dockée étroite : seuls le
        // transport et l'outil restant sont atteignables.
        let narrow = 0b111 | 1 << 13;
        assert_eq!(osc_focus_step(2, false, narrow), 13);
        assert_eq!(osc_focus_step(13, true, narrow), 2);
        // Aucune zone, indice aberrant, bits hors zones :
        // retour lecteur, jamais de focus inventé.
        assert_eq!(osc_focus_step(-1, false, 0), -1);
        assert_eq!(osc_focus_step(3, true, 0), -1);
        assert_eq!(osc_focus_step(99, false, video), 0);
        assert_eq!(osc_focus_step(-5, true, video), 13);
        assert_eq!(osc_focus_step(-1, false, 1 << 20), -1);
    }

    #[test]
    fn garde_ui_infobulles_osc() {
        let ui = include_str!("../ui/app.slint").replace("\r\n", "\n");
        // Infobulle unique : un seul Timer 600 ms partagé,
        // cible remplacée à chaque survol, fenêtre chaude
        // 400 ms entre boutons voisins, masquée au clic et
        // quand la barre se masque, aucune TouchArea dessus.
        for requis in [
            "property <string> osc-tip-kind: \"\";",
            "public function osc-tip-hover(kind: string, cx: length, top: length, bottom: length) {",
            "osc-tip-timer := Timer {",
            "interval: 600ms; running: false;",
            "osc-tip-warm-timer := Timer {",
            "interval: 400ms; running: false;",
            "root.osc-tip-kind == \"volume\" ? \"Volume · \" + root.volume + \" %\"",
            "root.osc-tip-kind == \"play\" ? (root.paused",
            "root.osc-tip-kind == \"fullscreen\" ? (root.fullscreen",
            "else { osc-hide-timer.running = true; root.osc-tip-hide(); }",
            "osc-tip-label := Text {",
            "font-size: 14px * root.k;",
            "root.osc-position == 2 && !root.music-mode",
        ] {
            assert!(ui.contains(requis), "garde infobulle OSC absente : {requis}");
        }
        // Quatorze zones câblées : transport, musique,
        // durée, volume et cinq outils. La définition
        // de la fonction compte pour un appel de plus.
        assert_eq!(ui.matches("root.osc-tip-hover(").count(), 14,
            "zones infobulle OSC");
        assert_eq!(ui.matches("root.osc-tip-leave()").count(), 14,
            "sorties infobulle OSC");
        assert_eq!(ui.matches("if (self.pressed) { root.osc-tip-hide(); }").count(), 14,
            "masquage au clic infobulle OSC");
        // Table zone -> kind exhaustive : playlist deux
        // fois (musique et outils), les autres une fois.
        // Un kind faux ou renommé casse la garde, pas
        // seulement le compte total.
        for (kind, attendu) in [
            ("prev", 1), ("play", 1), ("next", 1),
            ("mute", 1), ("playlist", 2), ("cover", 1),
            ("back-main", 1), ("duration", 1),
            ("volume", 1), ("pip", 1), ("music", 1),
            ("quick", 1),
            ("fullscreen", 1),
        ] {
            let appel = format!("root.osc-tip-hover(\"{kind}\",");
            assert_eq!(ui.matches(&appel).count(), attendu,
                "kind infobulle OSC {kind}");
            let branche = format!("root.osc-tip-kind == \"{kind}\"");
            assert_eq!(ui.matches(&branche).count(), 1,
                "branche infobulle OSC {kind}");
        }
        assert!(!ui.contains("osc-tip-pending"),
            "ancien texte figé infobulle OSC");
        // Focus clavier seul : même pilule, même délai,
        // source hover/focus unique, anneau monochrome,
        // barre gardée éveillée, perte de focus quand la
        // zone disparaît ou qu'un menu/panneau prend la
        // priorité. Quatorze zones focalisables, table
        // indice -> kind exhaustive comme le survol.
        for requis in [
            "property <int> osc-focus: -1;",
            "property <string> osc-tip-source: \"\";",
            "public pure function osc-focus-available(i: int) -> bool {",
            "property <int> osc-focus-mask:",
            "changed osc-focus-mask => {",
            "public function osc-focus-clear() {",
            "public function osc-tip-arm(kind: string, cx: length, top: length, bottom: length) {",
            "public function osc-tip-focus(kind: string, cx: length, top: length, bottom: length) {",
            "callback osc-focus-step(int, bool, int) -> int;",
            "root.osc-focus = root.osc-focus-step(",
            "running: root.osc-tip-shown || root.osc-focus >= 0;",
            "|| root.music-mode || root.osc-focus >= 0;",
            "border-color: Palette.text;",
        ] {
            assert!(ui.contains(requis),
                "garde focus OSC absente : {requis}");
        }
        assert_eq!(ui.matches("root.osc-tip-focus(\"").count(), 28,
            "zones focus infobulle OSC");
        assert_eq!(ui.matches("property <bool> kb-focused: root.osc-focus ==")
            .count(), 14, "zones focalisables OSC");
        // Deux appels par zone : entrée du focus et
        // suivi d'ancre au déplacement de la barre.
        for (kind, attendu) in [
            ("prev", 2), ("play", 2), ("next", 2),
            ("mute", 2), ("playlist", 4), ("cover", 2),
            ("back-main", 2), ("duration", 2),
            ("volume", 2), ("pip", 2), ("music", 2),
            ("quick", 2),
            ("fullscreen", 2),
        ] {
            let appel = format!("root.osc-tip-focus(\"{kind}\",");
            assert_eq!(ui.matches(&appel).count(), attendu,
                "kind focus infobulle OSC {kind}");
        }
        // Chaque indice 0..13 porte son anneau et son
        // activation Entrée/Espace par le même clic que
        // la souris (volume : muet, flèches par 5).
        for i in 0..14 {
            let anneau = format!("border-width: root.osc-focus == {i} ? 2px");
            assert!(ui.contains(&anneau),
                "anneau focus OSC absent : {i}");
        }
        for requis in [
            "back-touch.clicked()",
            "play-touch.clicked()",
            "fwd-touch.clicked()",
            "music-speaker-touch.clicked()",
            "music-list-touch.clicked()",
            "music-cover-touch.clicked()",
            "music-return-touch.clicked()",
            "dur-touch.clicked()",
            "root.tool-clicked(\"pip\")",
            "root.tool-clicked(\"playlist\")",
            "root.tool-clicked(\"quick\")",
            "root.toggle-fullscreen()",
            "root.key-action(\"mute\")",
        ] {
            assert!(ui.contains(requis),
                "activation focus OSC absente : {requis}");
        }
        // Le handler Rust branche le modèle pur, rien
        // d'autre : pas de navigation dupliquée.
        let main = include_str!("main.rs").replace("\r\n", "\n");
        assert!(main.contains("app.on_osc_focus_step("),
            "handler focus OSC absent");
        assert!(main.contains(
            "pandia_neuf::layout::osc_focus_step(current, shift, mask.max(0) as u32)"),
            "modèle pur focus OSC non branché");
    }

    #[test]
    fn garde_ui_outils_osc_personnalisables() {
        let ui = include_str!("../ui/app.slint").replace("\r\n", "\n");
        let main = include_str!("main.rs").replace("\r\n", "\n");
        // Quatre propriétés publiées, défaut affiché :
        // rendu historique sans toucher aux réglages.
        for requis in [
            "in-out property <bool> osc-tool-pip: true;",
            "in-out property <bool> osc-tool-playlist: true;",
            "in-out property <bool> osc-tool-music: false;",
            "in-out property <bool> osc-tool-quick-settings: true;",
            "in-out property <bool> osc-tool-fullscreen: true;",
            // Nombre et groupe dérivés, source unique
            // côté interface, mêmes formules que le modèle.
            "property <int> osc-tool-count: (root.osc-tool-pip ? 1 : 0) + (root.osc-tool-playlist ? 1 : 0) + (root.osc-tool-music ? 1 : 0) + (root.osc-tool-quick-settings ? 1 : 0) + (root.osc-tool-fullscreen ? 1 : 0);",
            "property <length> osc-tools-cluster-w: root.osc-tool-count > 0 ? (24px * root.osc-tool-count + 8px) * root.k : 0px;",
            // Seuils dockés adaptés au nombre d'outils,
            // musique inchangée (outils déjà masqués).
            "property <bool> osc-volume-shown: root.music-mode ? root.music-volume-open : (!root.osc-docked-video || root.osc-w >= 596px * root.k + root.osc-tools-cluster-w);",
            "property <bool> osc-tools-shown: root.osc-tool-count > 0 && !root.music-mode && (!root.osc-docked-video || root.osc-w >= (464px + 24px * root.osc-tool-count) * root.k);",
            // Piste, durée et volume dockés recollés sans
            // trou quand des outils sont masqués.
            "width: root.osc-docked-video ? max(0px, parent.width - (root.osc-volume-shown ? 376px * root.k + root.osc-tools-cluster-w : root.osc-tools-shown ? (268px + 24px * root.osc-tool-count) * root.k : root.osc-labels-shown ? 260px * root.k : 152px * root.k)) : parent.width - (root.music-mode ? 116px : 140px) * root.k;",
            "x: root.osc-docked-video ? parent.width - (root.osc-volume-shown ? 174px * root.k + root.osc-tools-cluster-w : root.osc-tools-shown ? (66px + 24px * root.osc-tool-count) * root.k : 58px * root.k) : parent.width - (root.music-mode ? 54px : 60px) * root.k;",
            "x: root.music-mode ? 8px * root.k : root.osc-docked-video ? parent.width - 120px * root.k - root.osc-tools-cluster-w : 14px * root.k;",
            // Rangée collée à droite, marge 12, largeur
            // 24 × nombre ; aucun outil = rangée absente.
            "visible: root.osc-tools-shown;",
            "x: parent.width - ((root.osc-docked-video ? 12px : 14px) + (root.osc-docked-video ? 24px : 34px) * root.osc-tool-count - (root.osc-docked-video ? 0px : 2px)) * root.k;",
            "width: ((root.osc-docked-video ? 24px : 34px) * root.osc-tool-count - (root.osc-docked-video ? 0px : 2px)) * root.k;",
            // Outil masqué = élément conditionnel absent
            // de l'arbre (Narrator compris), aucune place
            // prise dans la rangée, aucune zone fantôme.
            "if root.osc-tool-pip: Rectangle {",
            "if root.osc-tool-playlist: Rectangle {",
            "if root.osc-tool-music: Rectangle {",
            "if root.osc-tool-quick-settings: Rectangle {",
            "if root.osc-tool-fullscreen: Rectangle {",
        ] {
            assert!(ui.contains(requis), "garde outils OSC absente : {requis}");
        }
        // Engrenage des réglages rapides : contour net
        // au repos, silhouette pleine monochrome
        // panneau ouvert, huit dents trapézoïdales
        // profondes aux coins arrondis, vrai trou
        // central en remplissage pair-impair ; ni
        // l'ancien soleil à
        // huit rayons, ni le polygone anguleux, ni le
        // contour fin aux dents molles lu comme une
        // fleur ne reviennent.
        for requis in [
            "commands: \"M 6.04 3.26 Q 6.49 3.08 6.57 2.53",
            "M 5.75 8 a 2.25 2.25 0 1 0 4.5 0",
            "fill: root.settings-panel == 2 ? Palette.accent : transparent;",
            "stroke: root.settings-panel == 2 ? transparent : Palette.text;",
            "fill-rule: evenodd;",
        ] {
            assert!(ui.contains(requis), "garde engrenage absente : {requis}");
        }
        assert!(!ui.contains("M 5.95 3.06 Q 6.40 3.07"),
            "ancien engrenage contour mou revenu");
        assert!(!ui.contains(
            "M 8 1 L 8 4 M 8 12 L 8 15 M 1 8 L 4 8"),
            "ancien glyphe étoile des réglages revenu");
        assert!(!ui.contains("M 6.40 2.84 L 6.80 1.00"),
            "ancien engrenage anguleux revenu");
        // Glyphes principaux OSC/musique et épingle du
        // titre : formes maison arrondies harmonisées
        // avec l'engrenage, mêmes emplacements relevés,
        // playlist en panneau listé, haut-parleur et
        // plein écran/retour aux extrémités rondes,
        // états actifs monochromes et fond pressé plus
        // marqué. Aucun ancien tracé anguleux ne revient,
        // aucune zone ni libellé Narrator ne change.
        for requis in [
            "commands: \"M 3.8 1 H 8.2 Q 9 1 8.9 1.8",
            ": \"M 3 2.5 Q 3 1 4.5 1 Q 6 1 6 2.5",
            ": \"M 1 2.6 Q 1 1 2.5 1.9 L 12.6 7.9",
            ": \"M 2 2.8 Q 2 1 3.6 1.8 L 12.4 6.2",
            "border-radius: (root.osc-floating-video ? 2.5px : 2px) * root.k; background: Palette.text;",
            "commands: \"M 3.5 1 H 12.5 Q 15 1 15 3.5",
            "fill: root.playlist-open ? Palette.accent-soft-20 : transparent;",
            "stroke: root.playlist-open ? Palette.accent : Palette.text;",
            "commands: \"M 1 6 V 2.8 Q 1 1 2.8 1 H 6",
            "stroke: root.fullscreen ? Palette.accent : Palette.text;",
            "border-color: root.mini-mode ? Palette.accent : Palette.text;",
            "background: root.mini-mode ? Palette.accent : Palette.text;",
            "background: back-touch.pressed ? Palette.veil-18",
            "background: play-touch.pressed ? Palette.veil-18",
            "background: list-touch.pressed ? Palette.veil-18 : list-touch.has-hover || root.playlist-open",
            "background: gear-touch.pressed ? Palette.veil-18 : gear-touch.has-hover || root.settings-panel == 2",
            "background: fs-touch.pressed ? Palette.veil-18 : fs-touch.has-hover || root.fullscreen",
        ] {
            assert!(ui.contains(requis),
                "garde glyphes OSC arrondis absente : {requis}");
        }
        assert_eq!(
            ui.matches("M 3.5 1 H 12.5 Q 15 1 15 3.5").count(),
            2, "glyphe playlist OSC + musique");
        assert_eq!(
            ui.matches("M 1 6 V 2.8 Q 1 1 2.8 1 H 6").count(),
            2, "glyphe plein écran + retour musique");
        for ancien in [
            "M 3 1 L 9 1 L 8 6 L 11 9",
            "M 3 1 L 6 1 L 6 13 L 3 13 Z M 20 1",
            "M 1 1 L 14 9 L 1 17 Z",
            "M 2 1 L 14 7 L 2 13 Z M 16 1",
            "M 1 2 L 15 2 M 1 7 L 15 7",
            "M 1 6 L 1 1 L 6 1 M 10 1 L 15 1",
            "M 0 6 L 5 1 L 9 4 L 11 2 L 14 6",
        ] {
            assert!(!ui.contains(ancien),
                "ancien glyphe OSC anguleux revenu : {ancien}");
        }
        // Catégories Réglages : sept glyphes dessinés
        // maison arrondis, aucun symbole texte dépendant
        // de la police, sélection et Narrator inchangés.
        for requis in [
            "icon-kind: int,",
            "commands: category.icon-kind == 1",
            "category.icon-kind == 8",
            "category.icon-kind == 9",
            "stroke-line-cap: round;",
            "stroke-line-join: round;",
            "accessible-label: category.accessible-label;",
        ] {
            assert!(ui.contains(requis),
                "garde glyphes catégories absente : {requis}");
        }
        assert!(!ui.contains("text: category.icon;"),
            "symbole texte de catégorie revenu");
        assert!(main.contains("category_icon_kind(page.id)"),
            "branchement glyphes catégories absent");
        assert!(!ui.contains("category.icon-kind == 10"),
            "glyphe catégorie purgée revenu");
        assert!(!main.contains("const ICONS: [&str; 11]"),
            "anciens symboles texte de catégories revenus");
        // Petits glyphes d'action : un seul composant
        // dessiné maison arrondi remplace les symboles
        // texte fermer/effacer/retirer, pas à pas,
        // monter/descendre, dépliage historique,
        // chevron Réglages, aux mêmes
        // emplacements et avec les mêmes couleurs
        // d'état ; aucun asset copié, aucune zone
        // tactile ni libellé Narrator nouveau.
        for requis in [
            "component DrawnGlyph inherits Rectangle {",
            "commands: root.kind == 1",
            "root.kind == 13",
            "root.kind == 16",
            "if root.playlist-mode && i == root.panel-current-index: DrawnGlyph {",
            "glyph-kind: root.width >= 620px ? -1 : 14;",
            "glyph-kind: root.width >= 620px ? -1 : 15;",
            "kind: item.collapsed ? 5 : 16;",
            "kind: item.favorite ? 18 : 17;",
        ] {
            assert!(ui.contains(requis),
                "garde glyphes dessinés absente : {requis}");
        }
        assert!(ui.matches("DrawnGlyph {").count() >= 17,
            "branchements glyphes dessinés incomplets");
        for symbole in [
            "text: \"✕\"", "text: \"↑\"", "text: \"↓\"",
            "text: \"›\"", "text: \"•\"", "text: \"−\"",
            "\"↻\"", "\"⇅ ", "\"⇄ ", "\"♪\"", "\"◎\"",
            "\"▶\"", "\"▾▾\"", "\"▸▸\"", "\"▸ \"", "\"▾ \"",
        ] {
            assert!(!ui.contains(symbole),
                "symbole texte d'action revenu : {symbole}");
        }
        assert!(!main.contains("▶"),
            "marqueur texte du film en cours revenu");
        // Un futur kind inconnu ne doit pas retomber
        // silencieusement sur le X : tout littéral de
        // branchement reste dans l'inventaire 0..=16
        // dessiné par le composant.
        for (pos, _) in ui.match_indices("kind: ") {
            let reste = &ui[pos + "kind: ".len()..];
            let chiffres: String = reste.chars()
                .take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(kind) = chiffres.parse::<i32>() {
                assert!((0..=16).contains(&kind),
                    "kind de glyphe inconnu : {kind}");
            }
        }
        // Police Windows 11 partout (demande Redouane
        // 21 déc. 2026, revérifiée 23 déc. : menus pas
        // en police Windows à son œil) : nom exact
        // unique « Segoe UI Variable », jamais une
        // liste à virgules que Slint ne lit pas comme
        // une pile de replis. Cinq fenêtres, et plus
        // aucune famille explicite concurrente.
        assert_eq!(
            ui.matches("default-font-family: \"Segoe UI Variable\";").count(),
            5, "police Segoe UI Variable sur les cinq fenêtres");
        assert!(!ui.contains("Segoe UI Variable Text,"),
            "liste de polices à virgules revenue");
        // Titre centré façon IINA, sans panda dans la
        // barre haute (test écran 23 déc. 2026).
        assert!(ui.contains("horizontal-alignment: center;\n                vertical-alignment: center;\n                overflow: elide;"),
            "titre de barre haute non centré");
        assert!(ui.contains("property <length> title-center-w:"),
            "titre non centré sur la fenêtre entière");
        assert!(!ui.contains("Consolas"),
            "ancienne police explicite revenue");
        // Menus sans rectangles : coche et chevron de
        // cascade dessinés en formes, raccourci à droite,
        // aucun glyphe texte collé au libellé côté Rust.
        for requis in [
            "commands: \"M 1 5.5 L 4.5 9 L 11 1\";",
            "commands: \"M 1 1 L 5 5 L 1 9\";",
            "if !item.separator && item.has-submenu: Path {",
            "if !item.separator && item.shortcut != \"\": Text {",
        ] {
            assert!(ui.contains(requis), "garde menus sans rectangles absente : {requis}");
        }
        let main = include_str!("main.rs").replace("\r\n", "\n");
        assert!(!main.contains("\\u{25b8}") || main.matches("\\u{25b8}").count() == 1,
            "chevron texte revenu dans les libellés de menu");
        // Bloc du haut unifié : barre de menus opaque
        // même fond que le titre, plus de vidéo qui
        // transparaît sous les menus.
        assert!(ui.contains("background: Palette.surface;\n        Rectangle {\n            accessible-role: none;\n            y: parent.height - 1px;"),
            "barre de menus opaque unifiée absente");
        // Les cinq zones gardent leurs conditions
        // actuelles (média, barre montrée, rangée montrée).
        assert_eq!(
            ui.matches("enabled: root.has-media && root.osc-shown && root.osc-tools-shown;").count(),
            10, "zones outils souris + miroirs Narrator");
        // Publication à chaque apply_preferences (donc à
        // chaud depuis Réglages), repli absent = affiché,
        // identifiants du modèle pur, aucun doublon.
        for requis in [
            "pandia_neuf::layout::OscTools::from_options(",
            "app.set_osc_tool_pip(osc_tools.pip);",
            "app.set_osc_tool_playlist(osc_tools.playlist);",
            "app.set_osc_tool_music(osc_tools.music);",
            "app.set_osc_tool_quick_settings(osc_tools.quick_settings);",
            "app.set_osc_tool_fullscreen(osc_tools.fullscreen);",
        ] {
            assert!(main.contains(requis), "publication outils absente : {requis}");
        }
        for id in OSC_TOOL_PREF_IDS {
            assert_eq!(main.matches(id).count(), 0,
                "identifiant {id} recopié dans main au lieu du modèle");
        }
    }

    #[test]
    fn ouverture_film_ne_retrecit_jamais_la_fenetre() {
        // État vide petit 560×440 : agrandi vers la cible.
        assert_eq!(
            open_media_window_size(560.0, 440.0, 1900.0, 1015.0,
                                   false, false, false),
            Some((1280.0, 720.0)));
        // État vide maximisé / plein écran / réduit : intact.
        for (fs, max, min) in [(true, false, false),
                               (false, true, false),
                               (false, false, true)] {
            assert_eq!(
                open_media_window_size(1920.0, 1040.0, 1900.0,
                                       1015.0, fs, max, min),
                None);
            assert_eq!(
                open_media_window_size(560.0, 440.0, 1900.0,
                                       1015.0, fs, max, min),
                None);
        }
        // Déjà grande des deux côtés : aucun resize.
        assert_eq!(
            open_media_window_size(1600.0, 900.0, 1900.0, 1015.0,
                                   false, false, false),
            None);
        assert_eq!(
            open_media_window_size(1280.0, 720.0, 1900.0, 1015.0,
                                   false, false, false),
            None);
        // Une dimension déjà grande conservée, l'autre monte.
        assert_eq!(
            open_media_window_size(1600.0, 600.0, 1900.0, 1015.0,
                                   false, false, false),
            Some((1600.0, 720.0)));
        assert_eq!(
            open_media_window_size(900.0, 900.0, 1900.0, 1015.0,
                                   false, false, false),
            Some((1280.0, 900.0)));
        // Petit écran : cible bornée, jamais au-delà.
        assert_eq!(
            open_media_window_size(560.0, 440.0, 1024.0, 600.0,
                                   false, false, false),
            Some((1024.0, 600.0)));
        // Fenêtre plus grande que l'écran rapporté : pas
        // de rétrécissement forcé vers les bornes.
        assert_eq!(
            open_media_window_size(2000.0, 500.0, 1900.0, 1015.0,
                                   false, false, false),
            Some((2000.0, 720.0)));
        // Tailles invalides : rien d'inventé ; bornes
        // invalides : cible pleine.
        for (w, h) in [(0.0, 440.0), (560.0, f32::NAN),
                       (f32::INFINITY, 720.0)] {
            assert_eq!(
                open_media_window_size(w, h, 1900.0, 1015.0,
                                       false, false, false),
                None);
        }
        assert_eq!(
            open_media_window_size(560.0, 440.0, 0.0, f32::NAN,
                                   false, false, false),
            Some((1280.0, 720.0)));
    }

    #[test]
    fn sections_reglages_rapides_groupes_et_densite() {
        // Pas toujours hauteur + écart de groupe.
        assert_eq!(QUICK_ROW_PITCH, 56.0);
        assert_eq!(QUICK_COMPACT_ROW_PITCH, 46.0);
        assert!(QUICK_ROW_H > PANEL_ROW_H);
        assert!(QUICK_COMPACT_ROW_H > COMPACT_ROW_H);
        assert!(QUICK_COMPACT_ROW_PITCH < QUICK_ROW_PITCH);
        // Mise en page, 12 lignes : quatre sections de trois.
        for (i, want) in [(0, (true, false)), (1, (false, false)),
                          (2, (false, true)), (3, (true, false)),
                          (5, (false, true)), (6, (true, false)),
                          (8, (false, true)), (9, (true, false)),
                          (11, (false, true))] {
            assert_eq!(quick_section_bounds(0, i, 12), want, "layout {i}");
        }
        // Vidéo, 9 lignes : format et lecture, puis
        // ajustements d'image réinitialisation comprise.
        assert_eq!(quick_section_bounds(1, 0, 9), (true, false));
        assert_eq!(quick_section_bounds(1, 2, 9), (false, true));
        assert_eq!(quick_section_bounds(1, 3, 9), (true, false));
        assert_eq!(quick_section_bounds(1, 7, 9), (false, false));
        assert_eq!(quick_section_bounds(1, 8, 9), (false, true));
        // Un titre par section, FR/EN, aucun ailleurs.
        for (tab, count, want) in [
            (0, 12, 4), (1, 9, 2), (2, 5, 2), (2, 7, 2),
            (3, 6, 3), (9, 4, 0), (0, 0, 0),
        ] {
            assert_eq!(
                quick_group_title_count(tab, count), want,
                "titres onglet {tab} count {count}");
        }
        assert_eq!(quick_group_title(0, 0, 12, false),
                   Some("Apparence"));
        assert_eq!(quick_group_title(0, 3, 12, true),
                   Some("Liquid Glass"));
        assert_eq!(quick_group_title(1, 3, 9, false),
                   Some("Ajustements d'image"));
        assert_eq!(quick_group_title(1, 8, 9, false), None);
        assert_eq!(quick_group_title(2, 2, 7, true),
                   Some("Equalizer"));
        assert_eq!(quick_group_title(3, 4, 6, false),
                   Some("Sous-titre secondaire"));
        assert_eq!(quick_group_title(0, 1, 12, false), None);
        assert_eq!(quick_group_title(0, 12, 12, false), None);
        // Audio : profils variables, la section égaliseur
        // finit toujours à la dernière ligne réelle.
        for count in [5usize, 6, 7] {
            assert_eq!(quick_section_bounds(2, 1, count), (false, true));
            assert_eq!(quick_section_bounds(2, 2, count), (true, false));
            assert_eq!(quick_section_bounds(2, count - 1, count),
                       (false, true));
        }
        // Sous-titres, 6 lignes : trois sections de deux.
        for i in [0usize, 2, 4] {
            assert_eq!(quick_section_bounds(3, i, 6), (true, false));
            assert_eq!(quick_section_bounds(3, i + 1, 6), (false, true));
        }
        // Inconnu ou hors liste : section seule, rien inventé.
        assert_eq!(quick_section_bounds(9, 0, 4), (true, true));
        assert_eq!(quick_section_bounds(0, 12, 12), (true, true));
        assert_eq!(quick_section_bounds(0, 0, 0), (true, true));
        // Gardes source : Slint porte les mêmes nombres et
        // les mêmes groupes, seulement sur le panneau 2.
        let ui = include_str!("../ui/app.slint")
            .replace("\r\n", "\n");
        for needle in [
            "in property <bool> quick-mode: false;",
            "root.compact-interface ? 36px : 44px",
            "root.compact-interface ? 10px : 12px",
            "root.compact-interface ? 46px : 56px",
            "root.compact-interface ? 12px : 13px",
            "function section-title(tab: int, index: int, count: int, lang-en: bool) -> string",
            "\"Apparence\"",
            "\"Liquid Glass\"",
            "\"Ajustements d'image\"",
            "\"Sous-titre secondaire\"",
            "root.compact ? 24px : 30px",
        ] {
            assert!(ui.contains(needle), "garde source absente : {needle}");
        }
    }

    #[test]
    fn densite_adaptative_reglages_rapides_bornee() {
        // Vidéo 9 lignes en fenêtre haute : autour de
        // 48/16, jamais le plafond 52/20 d'emblée, réserve
        // basse gardée, contenu toujours dans le viewport.
        // Vidéo réelle : 2 titres de groupe dans le budget.
        let (row_h, spacing, pitch) =
            quick_adaptive_density(934.0, 9, false, false, 2);
        assert!((47.5..48.5).contains(&row_h), "{row_h}");
        assert!((15.5..16.5).contains(&spacing), "{spacing}");
        assert_eq!(pitch, row_h + spacing);
        let content = 9.0 * row_h + 8.0 * spacing
            + 2.0 * QUICK_GROUP_TITLE_H;
        assert!(content + QUICK_ADAPTIVE_RESERVE <= 934.0);
        // Plafonds stricts même en très grande hauteur.
        assert_eq!(
            quick_adaptive_density(4000.0, 9, false, false, 0),
            (52.0, 20.0, 72.0)
        );
        assert_eq!(
            quick_adaptive_density(4000.0, 9, true, false, 0),
            (42.0, 16.0, 58.0)
        );
        // Trop petit, invalide ou vide : base exacte,
        // défilement inchangé.
        for viewport in [0.0, -10.0, 400.0, f32::NAN, f32::INFINITY] {
            assert_eq!(
                quick_adaptive_density(viewport, 9, false, false, 0),
                (QUICK_ROW_H, QUICK_ROW_SPACING, QUICK_ROW_PITCH)
            );
        }
        assert_eq!(
            quick_adaptive_density(934.0, 0, false, false, 0),
            (QUICK_ROW_H, QUICK_ROW_SPACING, QUICK_ROW_PITCH)
        );
        // Égaliseur inclus dans le budget : à viewport
        // égal, l'extra est plus faible qu'sans lui, et le
        // contenu réel reste dans le viewport.
        let (eq_row_h, eq_spacing, _) =
            quick_adaptive_density(934.0, 10, false, true, 0);
        let (plain_row_h, _, _) =
            quick_adaptive_density(934.0, 10, false, false, 0);
        assert!(eq_row_h < plain_row_h);
        let eq_content = 9.0 * eq_row_h + QUICK_EQ_ROW_H
            + 9.0 * eq_spacing;
        assert!(eq_content + QUICK_ADAPTIVE_RESERVE <= 934.0);
        // Monotone et sans dépassement sur tout le balayage :
        // dès que la base tient, l'adaptatif tient aussi.
        let mut previous = 0.0;
        for viewport in (520..=1600).step_by(20) {
            let viewport = viewport as f32;
            let (row_h, spacing, _) =
                quick_adaptive_density(viewport, 9, false, false, 0);
            assert!(row_h >= previous, "{viewport}");
            previous = row_h;
            let content = 9.0 * row_h + 8.0 * spacing;
            assert!(
                content + QUICK_ADAPTIVE_RESERVE <= viewport,
                "{viewport} {content}"
            );
        }
        // Gardes source : Slint porte la même formule.
        let ui = include_str!("../ui/app.slint")
            .replace("\r\n", "\n");
        for needle in [
            "property <length> effective-row-h:",
            "property <length> effective-row-spacing:",
            "property <length> effective-row-pitch:",
            "root.quick-surplus * 0.10",
            "root.compact ? 6px : 8px",
            "panel-flick.height - 28px",
            "root.section-title-count * root.section-title-h",
        ] {
            assert!(ui.contains(needle), "garde source absente : {needle}");
        }
    }

    #[test]
    fn densite_adaptative_playlist_bornee() {
        // 3 éléments en plein écran : plafond atteint,
        // lignes 50 écart 5, réserve gardée, vide réduit
        // sans look étiré (capture 23 déc. 15 h).
        let (row_h, spacing, pitch) =
            playlist_adaptive_density(934.0, 3, false);
        assert_eq!((row_h, spacing, pitch), (50.0, 5.0, 55.0));
        assert!(3.0 * row_h + 2.0 * spacing
            + PLAYLIST_ADAPTIVE_RESERVE <= 934.0);
        // Compact borné aussi, jamais au-delà.
        assert_eq!(
            playlist_adaptive_density(4000.0, 3, true),
            (42.0, 4.0, 46.0)
        );
        // Compact trop plein : repli 30/1, jamais 36/2.
        assert_eq!(
            playlist_adaptive_density(300.0, 20, true),
            (COMPACT_ROW_H, COMPACT_ROW_SPACING, COMPACT_ROW_PITCH)
        );
        // Beaucoup d'éléments ou viewport petit/invalide :
        // base exacte, défilement inchangé.
        for (viewport, rows) in [
            (934.0, 40),
            (300.0, 20),
            (0.0, 3),
            (-10.0, 3),
            (f32::NAN, 3),
            (f32::INFINITY, 3),
            (934.0, 0),
        ] {
            assert_eq!(
                playlist_adaptive_density(viewport, rows, false),
                (PANEL_ROW_H, PANEL_ROW_SPACING, PANEL_ROW_PITCH),
                "{viewport} {rows}"
            );
        }
        // Monotone, contenu toujours dans le viewport dès
        // que la base y tient.
        let mut previous = 0.0;
        for viewport in (200..=1600).step_by(20) {
            let viewport = viewport as f32;
            let (row_h, spacing, pitch) =
                playlist_adaptive_density(viewport, 5, false);
            assert!(row_h >= previous, "{viewport}");
            assert_eq!(pitch, row_h + spacing);
            previous = row_h;
            let content = 5.0 * row_h + 4.0 * spacing;
            assert!(
                content + PLAYLIST_ADAPTIVE_RESERVE <= viewport
                    || viewport < 5.0 * PANEL_ROW_H
                        + 4.0 * PANEL_ROW_SPACING
                        + PLAYLIST_ADAPTIVE_RESERVE,
                "{viewport} {content}"
            );
        }
        // Gardes source : Slint porte la même formule,
        // playlist seulement hors musique dépliée.
        let ui = include_str!("../ui/app.slint")
            .replace("\r\n", "\n");
        for needle in [
            "root.playlist-mode && !root.music-expanded",
            "root.playlist-surplus * 0.25",
            "root.compact ? 8px : 10px",
            "root.playlist-extra * 0.5",
        ] {
            assert!(ui.contains(needle), "garde source absente : {needle}");
        }
    }

    #[test]
    fn etat_vide_sans_media_nami_sans_accueil() {
        // Valeurs Nami relevées : icône 56, espacement
        // 12, titre 16, aide 12, fenêtre 560×440.
        assert_eq!(EMPTY_W, 560.0);
        assert_eq!(EMPTY_H, 440.0);
        assert_eq!(EMPTY_ICON, 56.0);
        assert_eq!(EMPTY_SPACING, 12.0);
        assert_eq!(EMPTY_TITLE_FONT, 16.0);
        assert_eq!(EMPTY_HINT_FONT, 12.0);
        let ui = include_str!("../ui/app.slint")
            .replace("\r\n", "\n");
        for needle in [
            "width: 56px; height: 56px;",
            "spacing: 12px;",
            "font-size: 16px;",
            "font-size: 12px;",
            "Déposez une vidéo ici",
            "Ctrl+O pour ouvrir un fichier",
        ] {
            assert!(ui.contains(needle),
                "état vide Nami absent : {needle}");
        }
        // État vide Reprendre supprimé : ni cartes, ni
        // récents, ni bouton d'ouverture dans l'état
        // vide (le menu et Ctrl+O restent).
        for absent in [
            concat!("Home", "Recent"),
            concat!("recent-", "card"),
            concat!("resume-", "card"),
            concat!("home-", "large"),
            concat!("Ouvrir un fichier", "…"),
        ] {
            assert!(!ui.contains(absent),
                "accueil revenu dans l'UI : {absent}");
        }
    }

    #[test]
    fn etat_vide_panneau_centre_bilingue() {
        assert_eq!(
            panel_empty_state(true, false, false, false, false).0,
            "La playlist est vide."
        );
        assert!(panel_empty_state(true, false, false, false, true)
            .1
            .contains("M3U/M3U8"));
        assert_eq!(
            panel_empty_state(true, false, false, true, true).0,
            "No playlist item matches this search."
        );
        assert_eq!(
            panel_empty_state(false, true, false, false, false).0,
            "Aucun historique pour l’instant."
        );
        assert_eq!(
            panel_empty_state(false, true, false, true, true).0,
            "No history matches this search."
        );
        assert_eq!(
            panel_empty_state(false, false, true, false, true).0,
            "No chapters in this media."
        );
        assert_eq!(
            panel_empty_state(false, false, false, false, true),
            ("Nothing here yet.", "")
        );
        // Gardes source : centré dans la liste, aide
        // enroulée, ancien message du bas remplacé.
        let ui = include_str!("../ui/app.slint")
            .replace("\r\n", "\n");
        for needle in [
            "property <string> empty-title:",
            "property <string> empty-hint:",
            "if root.open && root.items.length == 0:",
            "alignment: center;",
            "wrap: word-wrap;",
            "\"Nothing here yet.\"",
        ] {
            assert!(ui.contains(needle), "garde source absente : {needle}");
        }
        assert_eq!(ui.matches("Rien ici pour l’instant.").count(), 1);
        assert_eq!(
            panel_empty_state_favorites(
                true, false, false, false, true, false).0,
            "Aucun favori ici pour l’instant."
        );
        assert!(ui.contains("Aucun favori ici pour l’instant."));
        assert_eq!(
            panel_empty_state_favorites(
                true, false, false, true, true, true).0,
            "No favorite matches this search."
        );
        assert!(ui.contains("No favorite matches this search."));
    }
}
