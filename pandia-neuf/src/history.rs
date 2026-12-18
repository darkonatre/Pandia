//! Historique / récents / reprise façon IINA (morceau 1).
//! Persistance atomique séparée de l'ancien Pandia, format
//! texte échappé, corruption récupérée sans crash.

use std::path::{Path, PathBuf};

pub const MAX_RECENTS: usize = 50;

#[derive(Clone, Debug, PartialEq)]
pub struct Recent {
    pub path: String,
    pub title: String,
    pub position_s: f64,
    pub duration_s: f64,
    pub audio_only: bool,
}

impl Recent {
    pub fn progress(&self) -> f32 {
        if self.duration_s > 0.0 && self.position_s.is_finite() {
            (self.position_s / self.duration_s).clamp(0.0, 1.0) as f32
        } else {
            0.0
        }
    }
    /// Reprise seulement si on est vraiment au milieu :
    /// ni début, ni générique de fin (règle IINA reprise).
    pub fn resume_at(&self) -> Option<f64> {
        if self.position_s > 10.0
            && self.duration_s > 0.0
            && self.position_s < self.duration_s - 15.0
        {
            Some(self.position_s)
        } else {
            None
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct History {
    pub recents: Vec<Recent>,
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n").replace('\r', "\\r")
}
fn unesc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some(other) => out.push(other),
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

impl History {
    pub fn file() -> PathBuf {
        crate::settings::Settings::data_dir().join("history.txt")
    }

    /// Ajoute/remonte un média en tête, dédoublonné par chemin.
    pub fn touch(&mut self, path: &str, title: &str, audio_only: bool) {
        let old = self.recents.iter().find(|r| r.path == path).cloned();
        self.recents.retain(|r| r.path != path);
        self.recents.insert(
            0,
            Recent {
                path: path.to_string(),
                title: if title.is_empty() {
                    old.as_ref().map(|r| r.title.clone()).unwrap_or_default()
                } else {
                    title.to_string()
                },
                position_s: old.as_ref().map(|r| r.position_s).unwrap_or(0.0),
                duration_s: old.as_ref().map(|r| r.duration_s).unwrap_or(0.0),
                audio_only,
            },
        );
        self.recents.truncate(MAX_RECENTS);
    }

    pub fn update_progress(&mut self, path: &str, position_s: f64, duration_s: f64) {
        if let Some(r) = self.recents.iter_mut().find(|r| r.path == path) {
            if position_s.is_finite() && position_s >= 0.0 {
                r.position_s = position_s;
            }
            if duration_s.is_finite() && duration_s > 0.0 {
                r.duration_s = duration_s;
            }
        }
    }

    pub fn find(&self, path: &str) -> Option<&Recent> {
        self.recents.iter().find(|r| r.path == path)
    }

    /// Retire un chemin des récents (fichier mis à la
    /// corbeille) : comparaison façon Windows (casse et
    /// séparateurs ignorés), doublons compris. Renvoie le
    /// nombre d'entrées retirées.
    pub fn remove_path(&mut self, path: &str) -> usize {
        let key = crate::launch::dedup_key(path);
        let before = self.recents.len();
        self.recents.retain(|r| crate::launch::dedup_key(&r.path) != key);
        before - self.recents.len()
    }

    fn serialize(&self) -> String {
        let mut out = String::from("schema=1\n");
        for r in &self.recents {
            out.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\n",
                esc(&r.path),
                esc(&r.title),
                r.position_s,
                r.duration_s,
                r.audio_only as u8
            ));
        }
        out
    }

    fn parse(text: &str) -> History {
        let mut h = History::default();
        for line in text.lines().skip(1) {
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() < 5 || f[0].is_empty() {
                continue;
            }
            let position_s: f64 = f[2].parse().unwrap_or(0.0);
            let duration_s: f64 = f[3].parse().unwrap_or(0.0);
            h.recents.push(Recent {
                path: unesc(f[0]),
                title: unesc(f[1]),
                position_s: if position_s.is_finite() { position_s.max(0.0) } else { 0.0 },
                duration_s: if duration_s.is_finite() { duration_s.max(0.0) } else { 0.0 },
                audio_only: f[4].trim() == "1",
            });
            if h.recents.len() >= MAX_RECENTS {
                break;
            }
        }
        h
    }

    pub fn load_from(path: &Path) -> History {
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
    fn dedup_et_plafond() {
        let mut h = History::default();
        for i in 0..80 {
            h.touch(&format!("C:\\films\\f{i}.mkv"), "T", false);
        }
        assert_eq!(h.recents.len(), MAX_RECENTS);
        h.touch("C:\\films\\f79.mkv", "Nouveau", false);
        assert_eq!(h.recents[0].title, "Nouveau");
        assert_eq!(h.recents.iter().filter(|r| r.path.ends_with("f79.mkv")).count(), 1);
    }
    #[test]
    fn retrait_chemin_casse_et_separateurs() {
        let mut h = History::default();
        h.touch(r"D:\Films\A.mkv", "A", false);
        h.touch(r"D:\Films\B.mkv", "B", false);
        assert_eq!(h.remove_path(r"d:/films/a.MKV"), 1);
        assert_eq!(h.recents.len(), 1);
        assert_eq!(h.recents[0].title, "B");
        assert_eq!(h.remove_path(r"D:\Films\absent.mkv"), 0);
    }
    #[test]
    fn reprise_milieu_seulement() {
        let mut r = Recent { path: "x".into(), title: "x".into(), position_s: 5.0, duration_s: 3600.0, audio_only: false };
        assert_eq!(r.resume_at(), None);
        r.position_s = 1800.0;
        assert_eq!(r.resume_at(), Some(1800.0));
        r.position_s = 3595.0;
        assert_eq!(r.resume_at(), None);
    }
    #[test]
    fn aller_retour_echappe() {
        let dir = std::env::temp_dir().join("pandia-neuf-test-history");
        let path = dir.join("history.txt");
        let mut h = History::default();
        h.touch("C:\\a\tb\nc.mkv", "Titre \\ test", true);
        h.update_progress("C:\\a\tb\nc.mkv", 42.0, 100.0);
        h.save_to(&path).unwrap();
        assert_eq!(History::load_from(&path), h);
        assert_eq!(History::load_from(Path::new("/inexistant/h.txt")), History::default());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
