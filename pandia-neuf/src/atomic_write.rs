//! Écriture atomique partagée : temporaire unique, fsync,
//! rename. Deux fenêtres, deux processus ou deux threads ne
//! partagent jamais le fichier intermédiaire ; un crash ne
//! laisse pas un fichier tronqué à la place de l'ancien.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_path(path: &Path) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    path.with_extension(format!("tmp-{}-{n}-{nanos}", std::process::id()))
}

/// Écrit `bytes` dans `path` de façon atomique : le contenu
/// n'apparaît qu'entier, ou l'ancien fichier reste intact.
/// Le temporaire est créé en exclusif (jamais un fichier
/// d'autrui écrasé), synchronisé avant le rename, et retiré
/// si une étape échoue.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    // create_new : si le nom unique est déjà pris (collision
    // théorique), on régénère plutôt que d'écraser.
    let mut last_err = None;
    for _ in 0..16 {
        let tmp = temp_path(path);
        let mut file = match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
        {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                last_err = Some(e);
                continue;
            }
            Err(e) => return Err(e),
        };
        let result = file
            .write_all(bytes)
            .and_then(|()| file.sync_all())
            .and_then(|()| {
                drop(file);
                rename_retry(&tmp, path)
            });
        match result {
            Ok(()) => return Ok(()),
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                return Err(e);
            }
        }
    }
    Err(last_err.unwrap_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::AlreadyExists, "temporaire indisponible")
    }))
}

/// Rename avec réessais bornés : sous Windows, un antivirus
/// ou un indexeur tenant brièvement la destination ouverte
/// fait échouer MoveFileEx en PermissionDenied transitoire.
/// On réessaie quelques fois avant d'abandonner franchement.
fn rename_retry(tmp: &Path, path: &Path) -> std::io::Result<()> {
    let mut attempt = 0;
    loop {
        match std::fs::rename(tmp, path) {
            Ok(()) => return Ok(()),
            Err(e)
                if attempt < 4
                    && matches!(
                        e.kind(),
                        std::io::ErrorKind::PermissionDenied
                            | std::io::ErrorKind::AlreadyExists
                    ) =>
            {
                attempt += 1;
                std::thread::sleep(std::time::Duration::from_millis(10 * attempt));
            }
            Err(e) => return Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pandia-neuf-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn aller_retour_sans_temporaire() {
        let d = dir("atomic-simple");
        let path = d.join("settings.txt");
        write_atomic(&path, b"un").unwrap();
        write_atomic(&path, b"deux").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"deux");
        let restes: Vec<_> = std::fs::read_dir(&d).unwrap().collect();
        assert_eq!(restes.len(), 1, "aucun temporaire restant");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn ecritures_concurrentes_contenu_entier() {
        // Deux fenêtres/threads qui sauvegardent en même temps :
        // le fichier final est l'un des contenus, entier, jamais
        // un mélange ni un tronqué, et sans temporaire orphelin.
        let d = dir("atomic-concurrent");
        let path = d.join("history.txt");
        let contenus: Vec<Vec<u8>> = (0..8).map(|i| vec![b'a' + i; 4096]).collect();
        let handles: Vec<_> = contenus
            .iter()
            .map(|c| {
                let (p, c) = (path.clone(), c.clone());
                std::thread::spawn(move || write_atomic(&p, &c))
            })
            .collect();
        for h in handles {
            h.join().unwrap().unwrap();
        }
        let final_bytes = std::fs::read(&path).unwrap();
        assert!(contenus.contains(&final_bytes), "contenu final entier");
        let restes: Vec<_> = std::fs::read_dir(&d).unwrap().collect();
        assert_eq!(restes.len(), 1, "aucun temporaire restant");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn noms_temporaires_uniques() {
        let path = Path::new("/x/history.txt");
        let a = temp_path(path);
        let b = temp_path(path);
        assert_ne!(a, b);
        assert!(a.to_string_lossy().contains(&std::process::id().to_string()));
    }
}
