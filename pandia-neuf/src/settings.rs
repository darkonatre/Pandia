//! Persistance atomique (temp + rename), schéma versionné,
//! identité de données séparée de l'ancien Pandia.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub schema: u32,
    pub volume: f64,
    pub animations: bool,
    pub sidebar_w: f32,
    pub osc_docked: bool,
    pub last_folder: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema: 1,
            volume: 100.0,
            animations: true,
            sidebar_w: crate::layout::SIDEBAR_W,
            osc_docked: false,
            last_folder: String::new(),
        }
    }
}

fn unesc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some(other) => out.push(other),
                None => out.push('\\'),
            }
        } else { out.push(c); }
    }
    out
}

/// Origine du dossier de données, pour le diagnostic support
/// (jamais le chemin lui-même dans un rapport copiable).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataMode {
    /// `PANDIA_NEUF_DATA` explicite (tests/support).
    Override,
    /// Marqueur `portable.txt` valide à côté de l'exécutable :
    /// données dans `PandiaNeufData` à côté de l'exécutable
    /// (clé USB / autre PC, rien dans le profil Windows).
    Portable,
    /// Profil utilisateur habituel.
    Profile,
}

pub const PORTABLE_MARKER: &str = "portable.txt";
pub const PORTABLE_DATA_DIR: &str = "PandiaNeufData";
/// Contenu exigé du marqueur (première ligne, casse libre) :
/// un fichier vide ou accidentel ne bascule jamais les données.
pub const PORTABLE_MARKER_TEXT: &str = "Pandia portable";

/// Valide le contenu du marqueur portable (pur, testable).
pub fn portable_marker_valid(content: &str) -> bool {
    content
        .lines()
        .next()
        .map(|l| l.trim().eq_ignore_ascii_case(PORTABLE_MARKER_TEXT))
        .unwrap_or(false)
}

/// Résolution pure du dossier de données. Priorité :
/// surcharge explicite non vide > portable > profil.
/// Une surcharge vide/blanche est ignorée (jamais un chemin
/// relatif accidentel dans le dossier courant).
pub fn resolve_data_dir(
    override_dir: Option<&str>,
    exe_dir: Option<&Path>,
    portable_marker_ok: bool,
    appdata: Option<&str>,
    home: Option<&str>,
) -> (PathBuf, DataMode) {
    if let Some(x) = override_dir.map(str::trim).filter(|x| !x.is_empty()) {
        return (PathBuf::from(x), DataMode::Override);
    }
    if portable_marker_ok {
        if let Some(dir) = exe_dir {
            return (dir.join(PORTABLE_DATA_DIR), DataMode::Portable);
        }
    }
    #[cfg(windows)]
    {
        if let Some(appdata) = appdata.map(str::trim).filter(|x| !x.is_empty()) {
            return (PathBuf::from(appdata).join("PandiaNeuf"), DataMode::Profile);
        }
    }
    #[cfg(not(windows))]
    let _ = appdata;
    let home = home.map(str::trim).filter(|x| !x.is_empty()).unwrap_or(".");
    (
        PathBuf::from(home).join(".local/share/pandia-neuf"),
        DataMode::Profile,
    )
}

impl Settings {
    /// Dossier de données + origine. Le marqueur portable est
    /// relu à chaque appel (fichier régulier seulement, lecture
    /// bornée) : créer/retirer `portable.txt` puis relancer
    /// suffit, aucune migration silencieuse des anciennes
    /// données n'est faite.
    pub fn data_dir_and_mode() -> (PathBuf, DataMode) {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf));
        let marker_ok = exe_dir.as_deref().is_some_and(|dir| {
            let marker = dir.join(PORTABLE_MARKER);
            // Fichier régulier, jamais un lien (reparse refusé
            // comme dans le packaging), lecture bornée à
            // 256 octets : un marqueur géant ne charge rien.
            std::fs::symlink_metadata(&marker)
                .is_ok_and(|m| m.is_file() && !m.file_type().is_symlink())
                && std::fs::File::open(&marker)
                    .and_then(|f| {
                        use std::io::Read;
                        let mut bytes = Vec::new();
                        f.take(256).read_to_end(&mut bytes).map(|_| bytes)
                    })
                    .map(|bytes| {
                        portable_marker_valid(&String::from_utf8_lossy(&bytes))
                    })
                    .unwrap_or(false)
        });
        resolve_data_dir(
            std::env::var("PANDIA_NEUF_DATA").ok().as_deref(),
            exe_dir.as_deref(),
            marker_ok,
            std::env::var("APPDATA").ok().as_deref(),
            std::env::var("HOME").ok().as_deref(),
        )
    }

    /// Le dossier de données est-il créable et inscriptible ?
    /// Sonde bornée par processus, retirée aussitôt. Sert à
    /// annoncer un mode portable non inscriptible au lieu de
    /// perdre les réglages en silence (jamais de repli profil
    /// silencieux après un choix portable explicite).
    pub fn data_dir_writable(dir: &Path) -> bool {
        if std::fs::create_dir_all(dir).is_err() {
            return false;
        }
        let probe = dir.join(format!(".pandia-write-probe-{}", std::process::id()));
        let ok = std::fs::write(&probe, b"ok").is_ok();
        let _ = std::fs::remove_file(&probe);
        ok
    }

    pub fn data_dir() -> PathBuf {
        // Identité séparée : jamais le dossier de l'ancien.
        Self::data_dir_and_mode().0
    }

    fn serialize(&self) -> String {
        format!(
            "schema={}\nvolume={}\nanimations={}\nsidebar_w={}\nosc_docked={}\nlast_folder={}\n",
            self.schema, self.volume, self.animations as u8,
            self.sidebar_w, self.osc_docked as u8, self.last_folder.replace('\\', "\\\\").replace('\n', "\\n").replace('\r', "\\r")
        )
    }

    fn parse(text: &str) -> Settings {
        let mut s = Settings::default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            match k.trim() {
                "schema" => s.schema = v.trim().parse().unwrap_or(1),
                "volume" => s.volume = v.trim().parse().unwrap_or(100.0),
                "animations" => s.animations = v.trim() != "0",
                "sidebar_w" => {
                    s.sidebar_w = crate::layout::sidebar_width(v.trim().parse().unwrap_or(360.0))
                }
                "osc_docked" => s.osc_docked = v.trim() == "1",
                "last_folder" => s.last_folder = unesc(v),
                _ => {}
            }
        }
        if !s.volume.is_finite() { s.volume = 100.0; }
        s.volume = s.volume.clamp(0.0, 130.0);
        if !s.sidebar_w.is_finite() { s.sidebar_w = crate::layout::SIDEBAR_W; }
        s
    }

    pub fn load_from(path: &Path) -> Settings {
        // Corruption ou absence -> défauts, jamais de crash.
        std::fs::read_to_string(path).map(|t| Self::parse(&t)).unwrap_or_default()
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, self.serialize())?;
        std::fs::rename(&tmp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aller_retour_atomique() {
        let dir = std::env::temp_dir().join("pandia-neuf-test-settings");
        let path = dir.join("settings.txt");
        let s = Settings { volume: 85.0, animations: false, ..Default::default() };
        s.save_to(&path).unwrap();
        assert_eq!(Settings::load_from(&path), s);
        assert!(!path.with_extension("tmp").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn portable_prioritaire_sur_profil_mais_pas_sur_surcharge() {
        let exe = Path::new("/cle/Pandia");
        let (dir, mode) = resolve_data_dir(None, Some(exe), true, Some("/appdata"), Some("/home/u"));
        assert_eq!(mode, DataMode::Portable);
        assert_eq!(dir, exe.join(PORTABLE_DATA_DIR));
        let (dir, mode) =
            resolve_data_dir(Some(" /tmp/x "), Some(exe), true, None, None);
        assert_eq!((dir, mode), (PathBuf::from("/tmp/x"), DataMode::Override));
    }

    #[test]
    fn surcharge_vide_et_marqueur_invalide_retombent_profil() {
        let exe = Path::new("/cle/Pandia");
        let (_, mode) = resolve_data_dir(Some("  "), Some(exe), false, None, Some("/home/u"));
        assert_eq!(mode, DataMode::Profile);
        assert!(portable_marker_valid("Pandia portable\n"));
        assert!(portable_marker_valid("  pandia PORTABLE  \r\nsuite"));
        assert!(!portable_marker_valid(""));
        assert!(!portable_marker_valid("portable"));
        assert!(!portable_marker_valid("\nPandia portable"));
    }

    #[test]
    fn sonde_ecriture_dossier_donnees() {
        let dir = std::env::temp_dir().join("pandia-neuf-test-writable");
        assert!(Settings::data_dir_writable(&dir));
        assert!(!dir.join(format!(".pandia-write-probe-{}", std::process::id())).exists());
        let file = dir.join("pas-un-dossier");
        std::fs::write(&file, b"x").unwrap();
        assert!(!Settings::data_dir_writable(&file.join("sous")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn corruption_recuperee() {
        let s = Settings::parse("nimporte quoi\nvolume=9999\n");
        assert_eq!(s.volume, 130.0);
        assert_eq!(Settings::load_from(Path::new("/inexistant/x.txt")), Settings::default());
    }
}
