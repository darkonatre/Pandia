//! Fenêtre « À propos de Pandia » façon IINA (menu Pandia >
//! À propos de Pandia, Aide > Points forts de cette
//! version) : panda détouré, nom, version réelle, mention
//! de la référence, crédits honnêtes et nouveautés, dans
//! une vraie fenêtre séparée non modale.
//!
//! Ce module est pur : il ne connaît ni Slint ni libmpv.
//! La version vient de `CARGO_PKG_VERSION` (le `Cargo.toml`
//! du lecteur neuf), source unique : ni l'accueil, ni la
//! carte, ni le diagnostic ne recopient un numéro en dur.
//! Les crédits disent exactement ce qui fait tourner
//! Pandia — Rust, Slint, libmpv (mpv) — et ce que la
//! référence IINA 1.5.2 est : un modèle de design
//! réimplémenté, aucun code ni asset Apple/IINA repris,
//! coloris IINA monochromes, aucun bleu, seul le panda détouré gardé.

/// Nom affiché partout (accueil, carte, diagnostic).
pub const APP_NAME: &str = "Pandia";

/// Référence de design copiée au maximum, jamais un asset.
pub const REFERENCE: &str = "IINA 1.5.2";

/// Version réelle du lecteur neuf, lue dans `Cargo.toml`
/// à la compilation. Toute autre mention de version dans
/// l'interface passe par ici.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// Ligne de version de l'accueil, composée depuis la
/// version réelle : « Neuf X.Y.Z — façon IINA 1.5.2 ».
pub fn home_line(lang_en: bool) -> String {
    if lang_en {
        format!("New {} — {} style", version(), REFERENCE)
    } else {
        format!("Neuf {} — façon {}", version(), REFERENCE)
    }
}

/// Contenu textuel de la fenêtre, dans la langue courante.
/// Les lignes de crédits nomment les briques réelles du
/// lecteur ; la note dit la part de la référence sans
/// laisser croire à un portage du code ou des assets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AboutContent {
    pub tagline: String,
    pub lines: Vec<String>,
    pub note: String,
    /// Notes de version façon IINA : titre composé depuis
    /// la version réelle (jamais recopiée) et nouveautés
    /// récentes, de la plus récente à la plus ancienne.
    /// Le lecteur neuf est en construction : les notes
    /// disent les morceaux présents dans cette version,
    /// sans promettre une version publiée ni un test PC
    /// qui n'a pas eu lieu.
    pub notes_title: String,
    pub notes: Vec<String>,
}

pub fn content(lang_en: bool) -> AboutContent {
    if lang_en {
        AboutContent {
            tagline: "The IINA-style media player for Windows".into(),
            lines: vec![
                "Playback engine: libmpv (mpv)".into(),
                "Interface: Slint".into(),
                "Language: Rust".into(),
                format!("Design reference: {REFERENCE}"),
            ],
            note: "Independent reimplementation: no Apple/IINA code \
                   or asset reused, glyphs redrawn. IINA monochrome colours, no blue; only the \
                   cut-out panda is kept."
                .into(),
            notes_title: format!("Release notes — {} (in progress)", version()),
            notes: vec![
                "Signed network update channel (disabled until distribution configures it).".into(),
                "Package release notes in the update banner and confirmation.".into(),
                "Actionable update banner at startup: Install, Later or Skip this version.".into(),
                "Home recents: keyboard selection, resume progress and hover removal.".into(),
                "Title path menu: parent folders, copy path and new window.".into(),
                "Separate Inspector, Log, Settings and History windows.".into(),
                "Actionable screenshot OSD: Reveal, Edit and Delete.".into(),
                "Complete playlist menu: play next, associated subtitles and trash.".into(),
                "Paste files or an address with Ctrl+V, including on the home screen.".into(),
                "Thin title bar with pin, movable floating bar and compact interface.".into(),
            ],
        }
    } else {
        AboutContent {
            tagline: "Le lecteur multimédia façon IINA pour Windows".into(),
            lines: vec![
                "Moteur de lecture : libmpv (mpv)".into(),
                "Interface : Slint".into(),
                "Langage : Rust".into(),
                format!("Référence de design : {REFERENCE}"),
            ],
            note: "Réimplémentation indépendante : aucun code ni asset \
                   Apple/IINA repris, glyphes redessinés. Coloris IINA monochromes, aucun bleu ; seul \
                   le panda détouré est gardé."
                .into(),
            notes_title: format!("Notes de version — {} (en construction)", version()),
            notes: vec![
                "Canal de mise à jour réseau signé (désactivé tant que la distribution ne le configure pas).".into(),
                "Notes de version du paquet dans le bandeau de mise à jour et la confirmation.".into(),
                "Bandeau de mise à jour actionnable au démarrage : Installer, Plus tard ou Ignorer cette version.".into(),
                "Récents de l’accueil : sélection clavier, progression de reprise et retrait au survol.".into(),
                "Menu chemin du titre : dossiers parents, copie du chemin et nouvelle fenêtre.".into(),
                "Fenêtres séparées Inspecteur, Journal, Réglages et Historique.".into(),
                "OSD capture actionnable : Révéler, Éditer et Supprimer.".into(),
                "Menu playlist complet : jouer ensuite, sous-titres associés et corbeille.".into(),
                "Coller des fichiers ou une adresse avec Ctrl+V, accueil compris.".into(),
                "Barre de titre fine avec épingle, barre flottante déplaçable et interface compacte.".into(),
            ],
        }
    }
}

/// Section affichée à l'ouverture de la fenêtre :
/// À propos depuis le menu Pandia, Points forts depuis
/// le menu Aide. Même fenêtre, aucun doublon.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AboutSection {
    #[default]
    About,
    Highlights,
}

impl AboutSection {
    pub fn index(self) -> i32 {
        match self {
            Self::About => 0,
            Self::Highlights => 1,
        }
    }

    pub fn from_index(index: i32) -> Self {
        if index == 1 {
            Self::Highlights
        } else {
            Self::About
        }
    }
}

pub const ABOUT_WINDOW_W: f32 = 480.0;
pub const ABOUT_WINDOW_H: f32 = 620.0;
pub const ABOUT_WINDOW_MIN_W: f32 = 380.0;
pub const ABOUT_WINDOW_MIN_H: f32 = 420.0;

/// Géométrie gardée de la fenêtre À propos, même contrat
/// que les autres fenêtres séparées : taille bornée,
/// position seulement si les deux coordonnées sont
/// plausibles, réouverture entièrement visible sur
/// l'écran le plus proche choisi par l'appelant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AboutWindowGeometry {
    pub w: f32,
    pub h: f32,
    pub x: Option<f32>,
    pub y: Option<f32>,
}

impl Default for AboutWindowGeometry {
    fn default() -> Self {
        Self {
            w: ABOUT_WINDOW_W,
            h: ABOUT_WINDOW_H,
            x: None,
            y: None,
        }
    }
}

impl AboutWindowGeometry {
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
            w: bound(w, ABOUT_WINDOW_MIN_W, 1200.0, ABOUT_WINDOW_W),
            h: bound(h, ABOUT_WINDOW_MIN_H, 1200.0, ABOUT_WINDOW_H),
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

    pub fn file() -> std::path::PathBuf {
        crate::settings::Settings::data_dir().join("about-window.txt")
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

    pub fn load_from(path: &std::path::Path) -> Self {
        std::fs::read_to_string(path)
            .map(|t| Self::parse(&t))
            .unwrap_or_default()
    }

    pub fn save_to(&self, path: &std::path::Path) -> std::io::Result<()> {
        crate::atomic_write::write_atomic(path, self.serialize().as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_reelle_du_cargo_pas_une_copie() {
        // La version affichée est celle du Cargo.toml du
        // paquet, relue ici dans le fichier : si quelqu'un
        // recopie un numéro en dur ailleurs, ce test ne le
        // voit pas, mais la source unique, elle, est prouvée.
        let cargo = include_str!("../Cargo.toml");
        let declaree = cargo
            .lines()
            .find_map(|l| l.trim().strip_prefix("version = \""))
            .and_then(|r| r.strip_suffix('"'))
            .expect("version dans Cargo.toml");
        assert_eq!(version(), declaree);
        assert!(!version().is_empty());
        assert!(version()
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.'));
    }

    #[test]
    fn ligne_accueil_composee_depuis_la_version() {
        assert_eq!(
            home_line(false),
            format!("Neuf {} — façon IINA 1.5.2", version())
        );
        assert_eq!(
            home_line(true),
            format!("New {} — IINA 1.5.2 style", version())
        );
    }

    #[test]
    fn credits_honnetes_dans_les_deux_langues() {
        for lang_en in [false, true] {
            let c = content(lang_en);
            let tout = format!("{} {} {}", c.tagline, c.lines.join(" "), c.note);
            // Les briques réelles et la référence, nommées.
            for requis in ["libmpv (mpv)", "Slint", "Rust", "IINA 1.5.2"] {
                assert!(tout.contains(requis), "crédit absent : {requis}");
            }
            // Aucune promesse d'asset repris, panda et bleu dits.
            assert!(tout.contains("Apple/IINA"), "note honnêteté absente");
            assert!(c.lines.len() == 4, "crédits incomplets");
            assert!(!c.tagline.is_empty() && !c.note.is_empty());
        }
        // Les deux langues disent la même chose, pas un texte
        // français servi tel quel en anglais.
        assert_ne!(content(false).tagline, content(true).tagline);
        assert_ne!(content(false).note, content(true).note);
    }

    #[test]
    fn notes_de_version_recentes_honnetes_deux_langues() {
        for lang_en in [false, true] {
            let c = content(lang_en);
            // Titre composé depuis la version réelle, état
            // de construction dit, jamais un numéro recopié.
            assert!(c.notes_title.contains(version()), "{}", c.notes_title);
            assert!(c.notes.len() >= 5, "notes trop courtes");
            assert!(c.notes.iter().all(|n| !n.trim().is_empty()
                && n.len() <= 120), "note vide ou trop longue");
            // Aucun doublon, ordre récent d'abord gardé par
            // construction : la première note est ce morceau.
            let mut vues = std::collections::HashSet::new();
            assert!(c.notes.iter().all(|n| vues.insert(n.clone())));
        }
        assert!(content(false).notes[0].contains("Canal de mise à jour réseau signé"));
        assert!(content(true).notes[0].contains("Signed network update channel"));
        assert!(content(false).notes_title.contains("en construction"));
        assert!(content(true).notes_title.contains("in progress"));
        assert_ne!(content(false).notes, content(true).notes);
    }

    #[test]
    fn sections_et_geometrie_fenetre() {
        assert_eq!(AboutSection::default(), AboutSection::About);
        assert_eq!(AboutSection::About.index(), 0);
        assert_eq!(AboutSection::Highlights.index(), 1);
        assert_eq!(AboutSection::from_index(1), AboutSection::Highlights);
        for index in [-1, 0, 2, 99] {
            assert_eq!(AboutSection::from_index(index), AboutSection::About);
        }
        let kept = AboutWindowGeometry::clamped(
            10.0, 9999.0, Some(50.0), Some(60.0));
        assert_eq!(kept.w, ABOUT_WINDOW_MIN_W);
        assert_eq!(kept.h, 1200.0);
        assert_eq!(AboutWindowGeometry::parse(&kept.serialize()), kept);
        assert_eq!(
            AboutWindowGeometry::parse("n'importe quoi"),
            AboutWindowGeometry::default());
        assert_eq!(
            AboutWindowGeometry::clamped(
                ABOUT_WINDOW_W, ABOUT_WINDOW_H, Some(9999.0), Some(0.0))
                .restore_position(0.0, 0.0, 1920.0, 1040.0),
            Some((1440.0, 0.0)));
        assert_eq!(
            AboutWindowGeometry::clamped(
                f32::NAN, f32::INFINITY, Some(f32::NAN), Some(0.0)),
            AboutWindowGeometry::default());
    }
}
