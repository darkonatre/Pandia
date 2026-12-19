//! Carte « À propos de Pandia » façon IINA (menu Pandia >
//! À propos de Pandia) : panda détouré, nom, version réelle,
//! mention de la référence et crédits honnêtes, dans une
//! carte modale centrée (pas une fenêtre système séparée).
//!
//! Ce module est pur : il ne connaît ni Slint ni libmpv.
//! La version vient de `CARGO_PKG_VERSION` (le `Cargo.toml`
//! du lecteur neuf), source unique : ni l'accueil, ni la
//! carte, ni le diagnostic ne recopient un numéro en dur.
//! Les crédits disent exactement ce qui fait tourner
//! Pandia — Rust, Slint, libmpv (mpv) — et ce que la
//! référence IINA 1.5.2 est : un modèle de design
//! réimplémenté, aucun code ni asset Apple/IINA repris,
//! seuls le bleu Pandia et le panda détouré gardés.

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

/// Contenu textuel de la carte, dans la langue courante.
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
                   or asset reused, glyphs redrawn. Only the Pandia \
                   blue and the cut-out panda are kept."
                .into(),
            notes_title: format!("Release notes — {} (in progress)", version()),
            notes: vec![
                "Playlist bottom bar: loop, sort by name/path, add files, total duration.".into(),
                "Current-time OSD (O key) and clickable total/remaining duration.".into(),
                "Drag to reorder the playlist, with edge auto-scroll.".into(),
                "Right-click menus on video, playlist and history.".into(),
                "About card, resizable sidebar and music mode.".into(),
                "File inspector (Ctrl+I) and docked control bar.".into(),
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
                   Apple/IINA repris, glyphes redessinés. Seuls le bleu \
                   Pandia et le panda détouré sont gardés."
                .into(),
            notes_title: format!("Notes de version — {} (en construction)", version()),
            notes: vec![
                "Barre du bas playlist : boucle, tri par nom/chemin, ajouter, durée totale.".into(),
                "Heure actuelle en OSD (touche O) et durée totale/restante cliquable.".into(),
                "Glisser pour réordonner la playlist, défilement aux bords.".into(),
                "Menus clic droit vidéo, playlist et historique.".into(),
                "Carte À propos, sidebar redimensionnable et mode musique.".into(),
                "Inspecteur fichier (Ctrl+I) et barre de contrôle dockée.".into(),
            ],
        }
    }
}

/// Les autres modales du lecteur. La carte À propos ne
/// s'ouvre jamais par-dessus l'une d'elles (même règle que
/// l'inspecteur, le rognage et le delogo) ; ouverte, elle
/// bloque clics et clavier, donc aucune ne s'ouvre sous
/// elle non plus.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OtherModals {
    pub crop: bool,
    pub delogo: bool,
    pub inspector: bool,
    pub delete: bool,
    pub text_edit: bool,
    pub url: bool,
}

impl OtherModals {
    pub fn can_open_about(&self) -> bool {
        !self.crop
            && !self.delogo
            && !self.inspector
            && !self.delete
            && !self.text_edit
            && !self.url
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
        assert!(content(false).notes[0].contains("Barre du bas playlist"));
        assert!(content(true).notes[0].contains("Playlist bottom bar"));
        assert!(content(false).notes_title.contains("en construction"));
        assert!(content(true).notes_title.contains("in progress"));
        assert_ne!(content(false).notes, content(true).notes);
    }

    #[test]
    fn jamais_par_dessus_une_autre_modale() {
        assert!(OtherModals::default().can_open_about());
        // Chaque modale, seule, suffit à bloquer l'ouverture.
        for bloque in [
            OtherModals { crop: true, ..Default::default() },
            OtherModals { delogo: true, ..Default::default() },
            OtherModals { inspector: true, ..Default::default() },
            OtherModals { delete: true, ..Default::default() },
            OtherModals { text_edit: true, ..Default::default() },
            OtherModals { url: true, ..Default::default() },
        ] {
            assert!(!bloque.can_open_about(), "{bloque:?} devrait bloquer");
        }
    }
}
