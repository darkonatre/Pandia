//! Fenêtre Réglages séparée façon IINA (cahier §7) :
//! modèle pur de recherche toutes pages et géométrie
//! gardée. La fenêtre Slint ne fait qu'afficher les
//! lignes calculées ici et renvoyer les gestes ; chaque
//! ligne de champ porte son identifiant stable, donc un
//! résultat de recherche édite toujours le bon champ,
//! jamais un indice de page devenu périmé.

use std::path::{Path, PathBuf};

use crate::panels::{fold_text, Preferences, SettingKind};

/// Dimensions du cahier IINA §7 : fenêtre 600×480,
/// navigation gauche environ un tiers. Minimum Pandia
/// assez large pour garder navigation + contenu lisibles.
pub const SETTINGS_WINDOW_W: f32 = 600.0;
pub const SETTINGS_WINDOW_H: f32 = 480.0;
pub const SETTINGS_WINDOW_MIN_W: f32 = 480.0;
pub const SETTINGS_WINDOW_MIN_H: f32 = 360.0;

/// Une ligne affichée dans la fenêtre Réglages : en-tête
/// de section (`field_id` absent) ou champ réel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsDisplayRow {
    pub header: Option<String>,
    pub field_id: Option<String>,
    pub page_index: usize,
    pub page_title: String,
    pub section_title: String,
}

impl SettingsDisplayRow {
    fn header(
        label: String,
        page_index: usize,
        page_title: &str,
        section_title: &str,
    ) -> Self {
        Self {
            header: Some(label),
            field_id: None,
            page_index,
            page_title: page_title.to_string(),
            section_title: section_title.to_string(),
        }
    }

    fn field(
        field_id: &str,
        page_index: usize,
        page_title: &str,
        section_title: &str,
    ) -> Self {
        Self {
            header: None,
            field_id: Some(field_id.to_string()),
            page_index,
            page_title: page_title.to_string(),
            section_title: section_title.to_string(),
        }
    }
}

/// Recherche Réglages façon IINA : tous les mots exigés,
/// casse et accents pliés par la table partagée du tri
/// naturel/recherche historique. Le texte cherché couvre
/// page, section, libellé, aide, choix proposés et
/// identifiant stable ; jamais la valeur texte saisie par
/// l'utilisateur (un chemin privé ne doit pas devenir un
/// critère ni fuiter dans un résultat).
fn field_matches(
    page_id: &str,
    page_title: &str,
    section_title: &str,
    field: &crate::panels::SettingField,
    words: &[String],
) -> bool {
    if words.is_empty() {
        return true;
    }
    // Page et section cherchables dans les deux langues
    // quelle que soit l'interface : « updates » retrouve
    // la section Mises à jour, « mises a jour » aussi.
    let mut haystack = format!(
        "{} {} {} {} {} {} {}",
        page_title,
        page_title_lang(page_id, page_title, true),
        section_title,
        section_title_lang(section_title, true),
        field.label,
        field.help.unwrap_or_default(),
        field.id.replace(['.', '_'], " "),
    );
    if let SettingKind::Choice(options) = &field.kind {
        for option in *options {
            haystack.push(' ');
            haystack.push_str(option);
        }
    }
    if browse_folder_field(field.id) {
        // Le bouton est cherchable par son nom, comme
        // dans IINA on retrouve le champ par « Choose ».
        haystack.push_str(" parcourir browse");
    }
    if let Some(reason) = field.scope.reason() {
        haystack.push(' ');
        haystack.push_str(reason);
    }
    let haystack = fold_text(&haystack);
    words.iter().all(|word| haystack.contains(word))
}

/// Champs dossier qui portent un bouton « Parcourir… »
/// façon IINA, et eux seuls : captures d'écran et
/// paquets de mise à jour. Les autres champs texte
/// (langues, police, proxy, raccourcis, dossier
/// d'export, plugins hors périmètre…) gardent
/// l'édition texte seule, sans bouton en doublon.
pub const BROWSE_FOLDER_FIELD_IDS: [&str; 2] = [
    "general.screenshot_folder",
    "general.update_folder",
];

/// Glyphe dessiné de chaque catégorie Réglages, par
/// identifiant stable de page : réordonner ou ajouter
/// une page ne peut pas décaler les icônes des autres.
/// Page inconnue = engrenage général, jamais un symbole
/// texte ni une ligne sans glyphe.
pub fn category_icon_kind(page_id: &str) -> i32 {
    match page_id {
        "interface" => 1,
        "video" => 2,
        "audio" => 3,
        "subtitles" => 4,
        "controls" => 5,
        "shortcuts" => 6,
        "advanced" => 7,
        "utilities" => 8,
        "network" => 9,
        "modules" => 10,
        _ => 0,
    }
}

/// Titre de catégorie Réglages dans la langue de
/// l'interface, par identifiant stable de page comme
/// les glyphes : réordonner les pages ne décale pas les
/// libellés. Page inconnue = titre français d'origine,
/// jamais un libellé inventé ; français inchangé.
pub fn page_title_lang<'a>(
    page_id: &str,
    fr_title: &'a str,
    lang_en: bool,
) -> &'a str {
    if !lang_en {
        return fr_title;
    }
    match page_id {
        "general" => "General",
        "interface" => "Interface",
        "video" => "Video",
        "audio" => "Audio",
        "subtitles" => "Subtitles",
        "network" => "Network",
        "controls" => "Controls",
        "shortcuts" => "Key Bindings",
        "advanced" => "Advanced",
        "modules" => "Plugins",
        "utilities" => "Utilities",
        _ => fr_title,
    }
}

/// Titre de section Réglages en anglais. Les titres de
/// section n'ont pas d'identifiant stable : la table
/// couvre tous les titres du modèle (test de couverture
/// ci-dessous), un titre futur inconnu passe tel quel
/// plutôt que d'être mal traduit. Même titre français
/// sur deux pages (Apparence, Lecture) = même anglais.
pub fn section_title_lang(fr_title: &str, lang_en: bool) -> &str {
    if !lang_en {
        return fr_title;
    }
    match fr_title {
        "Lecture" => "Playback",
        "Liste de lecture" => "Playlist",
        "Fichiers" => "Files",
        "Mises à jour" => "Updates",
        "Apparence" => "Appearance",
        "Contrôles à l'écran" => "On-Screen Controller",
        "Affichage à l'écran (OSD)" => "On-Screen Display (OSD)",
        "Miniatures" => "Thumbnails",
        "Panneau latéral" => "Sidebar",
        "Décodage" => "Decoding",
        "Image par défaut" => "Image Defaults",
        "Captures" => "Screenshots",
        "Volume" => "Volume",
        "Sortie" => "Output",
        "Langues" => "Languages",
        "Chargement" => "Loading",
        "Synchronisation" => "Synchronization",
        "Lecture réseau" => "Network Playback",
        "Proxy" => "Proxy",
        "Souris" => "Mouse",
        "Recherche" => "Seek",
        "Profil" => "Profile",
        "Audio et image" => "Audio and Screenshot",
        "Moteur de lecture" => "Playback Engine",
        "Journaux" => "Logs",
        "Plugins" => "Plugins",
        "Entretien" => "Maintenance",
        "Bibliothèque" => "Library",
        _ => fr_title,
    }
}

/// Note de page hors périmètre (Réseau, Modules) en
/// anglais, par identifiant stable. Page sans note ou
/// inconnue = note d'origine telle quelle.
pub fn page_note_lang<'a>(
    page_id: &str,
    fr_note: Option<&'a str>,
    lang_en: bool,
) -> Option<&'a str> {
    if !lang_en {
        return fr_note;
    }
    match page_id {
        "network" => Some(
            "Page shown as in IINA, but out of scope: \
             Pandia plays local files, with no network \
             playback or proxy.",
        ),
        "modules" => Some(
            "Page shown as in IINA, but out of scope: \
             Pandia has no plugin system.",
        ),
        _ => fr_note,
    }
}

pub fn browse_folder_field(id: &str) -> bool {
    BROWSE_FOLDER_FIELD_IDS.contains(&id)
}

/// Dossier de départ du sélecteur natif : la valeur
/// actuelle seulement si c'est un dossier local qui
/// existe encore. Vide, fichier, chemin disparu ou
/// réseau (UNC, jamais sondé pour ne pas figer
/// l'ouverture) = aucun départ imposé, le sélecteur
/// s'ouvre à son endroit habituel.
pub fn browse_start_dir(current: &str) -> Option<PathBuf> {
    let current = current.trim();
    if current.is_empty()
        || current.starts_with("\\\\")
        || current.starts_with("//")
    {
        return None;
    }
    let path = PathBuf::from(current);
    path.is_dir().then_some(path)
}

/// Résultat d'un « Parcourir… » : le texte à appliquer
/// par le même chemin que l'édition texte validée
/// (persistance et effets de bord partagés), ou
/// `None` si annulation du sélecteur ou champ sans
/// bouton — dans les deux cas rien ne change.
pub fn browse_outcome(
    id: &str,
    chosen: Option<PathBuf>,
) -> Option<String> {
    if !browse_folder_field(id) {
        return None;
    }
    chosen.map(|path| path.to_string_lossy().into_owned())
}

/// Lignes de la fenêtre Réglages.
///
/// Sans recherche : la page choisie seule, sections dans
/// l'ordre du modèle. Avec recherche : toutes les pages,
/// en-tête « Page · Section » seulement quand un champ du
/// groupe correspond, ordre IINA conservé. Aucun résultat
/// = liste vide, l'interface dit honnêtement qu'aucun
/// réglage ne correspond.
pub fn settings_display_rows(
    prefs: &Preferences,
    selected_page: usize,
    query: &str,
) -> Vec<SettingsDisplayRow> {
    settings_display_rows_lang(prefs, selected_page, query, false)
}

/// Même modèle, en-têtes et titres de page/section dans
/// la langue de l'interface. La recherche reste
/// bilingue (page et section cherchables en français et
/// en anglais), les identifiants de champs et l'ordre
/// ne changent jamais avec la langue.
pub fn settings_display_rows_lang(
    prefs: &Preferences,
    selected_page: usize,
    query: &str,
    lang_en: bool,
) -> Vec<SettingsDisplayRow> {
    let words: Vec<String> = fold_text(query)
        .split_whitespace()
        .map(str::to_string)
        .collect();
    let mut rows = Vec::new();
    if words.is_empty() {
        let Some(page_index) = (!prefs.pages.is_empty())
            .then(|| selected_page.min(prefs.pages.len() - 1))
        else {
            return rows;
        };
        let page = &prefs.pages[page_index];
        let page_title = page_title_lang(page.id, page.title, lang_en);
        for section in &page.sections {
            let section_title =
                section_title_lang(section.title, lang_en);
            rows.push(SettingsDisplayRow::header(
                section_title.to_string(),
                page_index,
                page_title,
                section_title,
            ));
            for field in &section.fields {
                rows.push(SettingsDisplayRow::field(
                    field.id,
                    page_index,
                    page_title,
                    section_title,
                ));
            }
        }
        return rows;
    }

    for (page_index, page) in prefs.pages.iter().enumerate() {
        let page_title = page_title_lang(page.id, page.title, lang_en);
        for section in &page.sections {
            let section_title =
                section_title_lang(section.title, lang_en);
            let matching: Vec<_> = section
                .fields
                .iter()
                .filter(|field| {
                    field_matches(
                        page.id,
                        page.title,
                        section.title,
                        field,
                        &words,
                    )
                })
                .collect();
            if matching.is_empty() {
                continue;
            }
            rows.push(SettingsDisplayRow::header(
                format!("{page_title} · {section_title}"),
                page_index,
                page_title,
                section_title,
            ));
            for field in matching {
                rows.push(SettingsDisplayRow::field(
                    field.id,
                    page_index,
                    page_title,
                    section_title,
                ));
            }
        }
    }
    rows
}

/// Nombre de champs correspondant à une recherche, sans
/// compter les en-têtes. Sert au pied de fenêtre honnête.
pub fn settings_result_count(rows: &[SettingsDisplayRow]) -> usize {
    rows.iter().filter(|row| row.field_id.is_some()).count()
}

/// Géométrie gardée de la fenêtre Réglages, même contrat
/// que la fenêtre historique : taille bornée, position
/// seulement si les deux coordonnées sont plausibles,
/// réouverture entièrement visible sur l'écran le plus
/// proche choisi par l'appelant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SettingsWindowGeometry {
    pub w: f32,
    pub h: f32,
    pub x: Option<f32>,
    pub y: Option<f32>,
}

impl Default for SettingsWindowGeometry {
    fn default() -> Self {
        Self {
            w: SETTINGS_WINDOW_W,
            h: SETTINGS_WINDOW_H,
            x: None,
            y: None,
        }
    }
}

impl SettingsWindowGeometry {
    pub fn clamped(
        w: f32,
        h: f32,
        x: Option<f32>,
        y: Option<f32>,
    ) -> Self {
        let bound = |v: f32, min: f32, max: f32, fallback: f32| {
            if v.is_finite() {
                v.clamp(min, max)
            } else {
                fallback
            }
        };
        let sane = |v: Option<f32>| {
            v.filter(|v| v.is_finite() && v.abs() <= 32_768.0)
        };
        let (x, y) = match (sane(x), sane(y)) {
            (Some(x), Some(y)) => (Some(x), Some(y)),
            _ => (None, None),
        };
        Self {
            w: bound(
                w,
                SETTINGS_WINDOW_MIN_W,
                1600.0,
                SETTINGS_WINDOW_W,
            ),
            h: bound(
                h,
                SETTINGS_WINDOW_MIN_H,
                1200.0,
                SETTINGS_WINDOW_H,
            ),
            x,
            y,
        }
    }

    pub fn restore_position(
        &self,
        work_x: f32,
        work_y: f32,
        work_w: f32,
        work_h: f32,
    ) -> Option<(f32, f32)> {
        let (x, y) = (self.x?, self.y?);
        if ![work_x, work_y, work_w, work_h]
            .iter()
            .all(|v| v.is_finite())
            || work_w <= 0.0
            || work_h <= 0.0
        {
            return None;
        }
        Some(crate::layout::clamp_window_position(
            x, y, self.w, self.h, work_x, work_y, work_w, work_h,
        ))
    }

    pub fn file() -> PathBuf {
        crate::settings::Settings::data_dir()
            .join("settings-window.txt")
    }

    fn serialize(&self) -> String {
        match (self.x, self.y) {
            (Some(x), Some(y)) => {
                format!("schema=1\n{}\t{}\t{}\t{}\n", self.w, self.h, x, y)
            }
            _ => format!("schema=1\n{}\t{}\n", self.w, self.h),
        }
    }

    fn parse(text: &str) -> Self {
        for line in text.lines() {
            if line.starts_with("schema=") {
                continue;
            }
            let fields: Vec<&str> = line.split('\t').collect();
            if fields.len() < 2 {
                continue;
            }
            let (Ok(w), Ok(h)) = (
                fields[0].trim().parse::<f32>(),
                fields[1].trim().parse::<f32>(),
            ) else {
                continue;
            };
            let pos = |i: usize| {
                fields
                    .get(i)
                    .and_then(|v| v.trim().parse::<f32>().ok())
            };
            return Self::clamped(w, h, pos(2), pos(3));
        }
        Self::default()
    }

    pub fn load_from(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .map(|t| Self::parse(&t))
            .unwrap_or_default()
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        crate::atomic_write::write_atomic(
            path,
            self.serialize().as_bytes(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field_ids(rows: &[SettingsDisplayRow]) -> Vec<&str> {
        rows.iter()
            .filter_map(|row| row.field_id.as_deref())
            .collect()
    }

    #[test]
    fn glyphes_categories_par_id_stable() {
        let prefs = Preferences::new();
        let kinds: Vec<i32> = prefs.pages.iter()
            .map(|page| category_icon_kind(page.id))
            .collect();
        assert_eq!(kinds, [0, 1, 2, 3, 4, 9, 5, 6, 7, 10, 8]);
        assert_eq!(category_icon_kind("page-future"), 0);
        assert_eq!(category_icon_kind(""), 0);
    }

    #[test]
    fn categories_et_sections_en_anglais_couverture_complete() {
        let prefs = Preferences::new();
        let labels: Vec<&str> = prefs.pages.iter()
            .map(|page| page_title_lang(page.id, page.title, true))
            .collect();
        assert_eq!(
            labels,
            [
                "General", "Interface", "Video", "Audio",
                "Subtitles", "Network", "Controls",
                "Key Bindings", "Advanced", "Plugins",
                "Utilities",
            ]
        );
        // Français strictement inchangé, page inconnue
        // jamais renommée.
        for page in &prefs.pages {
            assert_eq!(
                page_title_lang(page.id, page.title, false),
                page.title
            );
        }
        assert_eq!(page_title_lang("page-future", "Future", true), "Future");
        // Chaque section du modèle a sa traduction :
        // aucun en-tête français ne fuit en anglais,
        // sauf les titres identiques dans les deux
        // langues (Volume, Proxy, Plugins).
        for page in &prefs.pages {
            for section in &page.sections {
                let en = section_title_lang(section.title, true);
                assert!(
                    en != section.title
                        || ["Volume", "Proxy", "Plugins"]
                            .contains(&section.title),
                    "section sans traduction : {}",
                    section.title
                );
                assert_eq!(
                    section_title_lang(section.title, false),
                    section.title
                );
            }
        }
        assert_eq!(section_title_lang("Section future", true), "Section future");
        // Notes hors périmètre traduites, autres pages
        // sans note inventée.
        assert!(page_note_lang("network", Some("fr"), true)
            .unwrap()
            .contains("out of scope"));
        assert!(page_note_lang("modules", Some("fr"), true)
            .unwrap()
            .contains("no plugin system"));
        assert_eq!(page_note_lang("general", None, true), None);
        assert_eq!(page_note_lang("network", Some("fr"), false), Some("fr"));
        // En-têtes de page et de recherche en anglais,
        // mêmes champs dans le même ordre qu'en français.
        let rows_en =
            settings_display_rows_lang(&prefs, 0, "", true);
        assert_eq!(rows_en[0].header.as_deref(), Some("Playback"));
        assert!(rows_en.iter().all(|row| row.page_title == "General"));
        let rows_fr = settings_display_rows(&prefs, 0, "");
        assert_eq!(field_ids(&rows_en), field_ids(&rows_fr));
        // Recherche bilingue : l'anglais retrouve la
        // section, le français aussi, en-tête anglais.
        for query in ["general updates", "general mises a jour"] {
            let rows =
                settings_display_rows_lang(&prefs, 0, query, true);
            assert!(
                rows.iter().any(|row| {
                    row.header.as_deref() == Some("General · Updates")
                }),
                "{query} -> en-tête anglais"
            );
        }
        let rows =
            settings_display_rows_lang(&prefs, 0, "subtitles synchronization", true);
        assert!(field_ids(&rows).contains(&"subtitles.default_delay"));
    }

    #[test]
    fn page_choisie_sections_et_champs_dans_l_ordre() {
        let prefs = Preferences::new();
        let rows = settings_display_rows(&prefs, 1, "");
        assert_eq!(rows.first().unwrap().header.as_deref(), Some("Apparence"));
        assert!(field_ids(&rows).contains(&"interface.compact_interface"));
        assert!(rows.iter().all(|row| row.page_index == 1));
        assert_eq!(
            settings_result_count(&rows),
            prefs.pages[1].field_count()
        );
        // Page hors limites : dernière page, jamais panic.
        let rows = settings_display_rows(&prefs, 999, "  ");
        assert!(rows.iter().all(|row| row.page_index == 10));
    }

    #[test]
    fn recherche_toutes_pages_accents_et_mots() {
        let prefs = Preferences::new();
        let rows = settings_display_rows(&prefs, 0, "REPRENDRE lecture");
        assert_eq!(
            field_ids(&rows),
            vec!["general.resume_playback"],
            "accents/casse pliés, tous les mots exigés"
        );
        assert_eq!(
            rows[0].header.as_deref(),
            Some("Général · Lecture")
        );

        let rows = settings_display_rows(&prefs, 0, "sous titres delai");
        assert!(field_ids(&rows).contains(&"subtitles.default_delay"));
        assert!(rows
            .iter()
            .filter(|row| row.field_id.is_some())
            .all(|row| row.page_title == "Sous-titres"));

        // Barre d'outils OSC personnalisable : les
        // quatre interrupteurs trouvables par leur
        // libellé commun, chacun par son outil, accents
        // pliés comme le reste de la recherche.
        let rows = settings_display_rows(&prefs, 0, "barre outils afficher");
        assert_eq!(
            field_ids(&rows),
            crate::layout::OSC_TOOL_PREF_IDS,
            "quatre outils, ordre de la barre"
        );
        for (query, id) in [
            ("outils pip", "interface.osc_tool_pip"),
            ("outils playlist chapitres", "interface.osc_tool_playlist"),
            ("outils reglages rapides", "interface.osc_tool_quick_settings"),
            ("outils plein ecran", "interface.osc_tool_fullscreen"),
        ] {
            let rows = settings_display_rows(&prefs, 0, query);
            assert!(field_ids(&rows).contains(&id), "{query} -> {id}");
        }

        // Choix proposé cherchable, valeur texte privée non.
        let rows = settings_display_rows(&prefs, 0, "english");
        assert!(field_ids(&rows).contains(&"general.language"));
        let mut prefs = Preferences::new();
        prefs
            .field_mut("general.screenshot_folder")
            .unwrap()
            .set_text(r"D:\DossierPriveXYZ");
        let rows =
            settings_display_rows(&prefs, 0, "DossierPriveXYZ");
        assert!(rows.is_empty(), "valeur texte jamais cherchée");
    }

    #[test]
    fn recherche_sans_resultat_vide_et_ids_uniques() {
        let prefs = Preferences::new();
        assert!(settings_display_rows(&prefs, 0, "mot-inexistant-xyz")
            .is_empty());
        let rows = settings_display_rows(&prefs, 0, "a");
        let mut ids = field_ids(&rows);
        let count = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), count, "aucun champ en double");
        assert!(count > 20, "recherche large réelle : {count}");
    }


    #[test]
    fn parcourir_deux_champs_dossier_seulement() {
        let prefs = Preferences::new();
        let browse: Vec<_> = prefs
            .pages
            .iter()
            .flat_map(|page| page.fields())
            .filter(|field| browse_folder_field(field.id))
            .map(|field| field.id)
            .collect();
        assert_eq!(browse, BROWSE_FOLDER_FIELD_IDS);
        // Aucun autre champ texte n'a le bouton, y
        // compris les autres dossiers du modèle.
        for id in [
            "utilities.export_folder",
            "modules.plugins_folder",
            "general.ignored_update_version",
            "subtitles.font",
            "network.proxy_host",
            "shortcuts.screenshot",
            "",
        ] {
            assert!(!browse_folder_field(id), "{id} sans Parcourir");
            assert_eq!(
                browse_outcome(id, Some(PathBuf::from("D:\\x"))),
                None,
                "{id} refusé même avec un dossier choisi"
            );
        }
        // La recherche retrouve les deux champs par le
        // nom du bouton, et eux seuls.
        let rows = settings_display_rows(&prefs, 0, "parcourir");
        assert_eq!(field_ids(&rows), BROWSE_FOLDER_FIELD_IDS);
        let rows = settings_display_rows(&prefs, 0, "dossier captures");
        assert!(field_ids(&rows).contains(&"general.screenshot_folder"));
    }

    #[test]
    fn parcourir_annulation_rien_ne_change_choix_persiste() {
        let mut prefs = Preferences::new();
        for id in BROWSE_FOLDER_FIELD_IDS {
            prefs.field_mut(id).unwrap().set_text(r"D:\Avant");
        }
        let before = prefs.serialize();
        // Annulation du sélecteur : aucun texte à
        // appliquer, modèle et persistance intacts.
        for id in BROWSE_FOLDER_FIELD_IDS {
            assert_eq!(browse_outcome(id, None), None);
        }
        assert_eq!(prefs.serialize(), before);
        // Choix : le texte rendu passe par l'édition
        // texte existante (set_text + serialize), le
        // chemin choisi survit à un rechargement.
        for id in BROWSE_FOLDER_FIELD_IDS {
            let text = browse_outcome(
                id,
                Some(PathBuf::from(r"D:\Mes dossiers\été")),
            )
            .unwrap();
            assert!(prefs.field_mut(id).unwrap().set_text(text));
        }
        let mut reloaded = Preferences::new();
        reloaded.deserialize(&prefs.serialize());
        for id in BROWSE_FOLDER_FIELD_IDS {
            assert_eq!(
                reloaded.field(id).unwrap().as_text(),
                Some(r"D:\Mes dossiers\été"),
                "{id} persisté"
            );
        }
    }

    #[test]
    fn parcourir_depart_valeur_actuelle_si_elle_existe() {
        let dir = std::env::temp_dir();
        assert_eq!(
            browse_start_dir(&format!("  {}  ", dir.display())),
            Some(dir.clone()),
            "dossier existant, espaces tolérés"
        );
        assert_eq!(browse_start_dir(""), None);
        assert_eq!(browse_start_dir("   "), None);
        assert_eq!(
            browse_start_dir("/dossier/inexistant/pandia-xyz"),
            None,
            "chemin disparu : pas de départ imposé"
        );
        let file = dir.join("pandia-browse-start-test.txt");
        std::fs::write(&file, b"x").unwrap();
        assert_eq!(
            browse_start_dir(&file.to_string_lossy()),
            None,
            "un fichier n'est pas un dossier de départ"
        );
        let _ = std::fs::remove_file(&file);
        assert_eq!(
            browse_start_dir(r"\\serveur\partage"),
            None,
            "UNC jamais sondé"
        );
        assert_eq!(browse_start_dir("//serveur/partage"), None);
    }

    #[test]
    fn geometrie_bornee_parsee_et_restauree() {
        let kept =
            SettingsWindowGeometry::clamped(10.0, 9999.0, Some(50.0), Some(60.0));
        assert_eq!(kept.w, SETTINGS_WINDOW_MIN_W);
        assert_eq!(kept.h, 1200.0);
        assert_eq!(kept.x, Some(50.0));
        let parsed = SettingsWindowGeometry::parse(
            "schema=1\n700\t520\t-100\t900\n",
        );
        assert_eq!((parsed.w, parsed.h), (700.0, 520.0));
        assert_eq!(
            parsed.restore_position(0.0, 0.0, 1920.0, 1040.0),
            Some((0.0, 520.0)),
            "fenêtre ramenée entièrement visible"
        );
        assert_eq!(
            SettingsWindowGeometry::parse("n'importe quoi"),
            SettingsWindowGeometry::default()
        );
        assert_eq!(
            SettingsWindowGeometry::clamped(
                f32::NAN,
                f32::INFINITY,
                Some(f32::NAN),
                Some(10.0),
            ),
            SettingsWindowGeometry::default()
        );
    }

    #[test]
    fn fenetre_reglages_separee_source() {
        let ui = include_str!("../ui/app.slint");
        for requis in [
            "export component SettingsWindow inherits Window",
            "preferred-width: 600px;",
            "preferred-height: 480px;",
            "callback query-changed(string);",
            "callback page-clicked(int);",
            "callback row-clicked(int);",
            "callback text-edit-accepted(string);",
            "accessible-label: root.lang-en ? \"Search settings\"",
            "accessible-live-region: polite;",
            "item.kind == 2 ? 76px : 136px",
            "callback browse-clicked(int);",
            "browse: bool,",
            "browse-label: string,",
            "accessible-label: item.browse-label;",
            "root.browse-clicked(i);",
        ] {
            assert!(ui.contains(requis), "fenêtre Réglages incomplète : {requis}");
        }
        assert!(
            !ui.contains("root.panel == 4"),
            "ancien panneau Réglages revenu en doublon"
        );
    }
}
