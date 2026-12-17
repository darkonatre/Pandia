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

impl Settings {
    pub fn data_dir() -> PathBuf {
        // Identité séparée : jamais le dossier de l'ancien.
        if let Ok(x) = std::env::var("PANDIA_NEUF_DATA") {
            return PathBuf::from(x);
        }
        #[cfg(windows)]
        {
            if let Ok(appdata) = std::env::var("APPDATA") {
                return PathBuf::from(appdata).join("PandiaNeuf");
            }
        }
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
        PathBuf::from(home).join(".local/share/pandia-neuf")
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
    fn corruption_recuperee() {
        let s = Settings::parse("nimporte quoi\nvolume=9999\n");
        assert_eq!(s.volume, 130.0);
        assert_eq!(Settings::load_from(Path::new("/inexistant/x.txt")), Settings::default());
    }
}
