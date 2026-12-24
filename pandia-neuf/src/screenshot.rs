//! Capture d'écran actionnable façon IINA (cahier §9) :
//! l'OSD de capture porte RÉVÉLER / ÉDITER / SUPPRIMER.
//!
//! Le fichier est réservé en `create_new` avant la commande
//! libmpv : `screenshot-to-file` écrase le chemin donné, mais
//! ce chemin est un placeholder vide unique créé par Pandia,
//! jamais une capture existante ni un lien pré-planté. La
//! fin d'écriture est prouvée (taille stable, en-tête image
//! du format réglé, identité capturée) avant que les actions
//! n'apparaissent ; chaque action revérifie l'identité, et
//! SUPPRIMER passe par la corbeille récupérable existante.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::trash::{capture_identity, verify_identity, FileIdentity};

/// Format réglé des captures (Réglages > Vidéo).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenshotFormat {
    Png,
    Jpeg,
    Webp,
    Jxl,
}

impl ScreenshotFormat {
    pub fn from_choice(choice: usize) -> Self {
        // Ordre des choix Réglages, valeurs Nami :
        // png, jpg, webp, jxl.
        match choice {
            1 => ScreenshotFormat::Jpeg,
            2 => ScreenshotFormat::Webp,
            3 => ScreenshotFormat::Jxl,
            _ => ScreenshotFormat::Png,
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            ScreenshotFormat::Png => "png",
            ScreenshotFormat::Jpeg => "jpg",
            ScreenshotFormat::Webp => "webp",
            ScreenshotFormat::Jxl => "jxl",
        }
    }

    /// En-tête réel du format : un fichier non vide mais
    /// tronqué ou d'un autre type ne doit jamais porter les
    /// actions Révéler/Éditer/Supprimer.
    pub fn header_matches(self, bytes: &[u8]) -> bool {
        match self {
            ScreenshotFormat::Png => {
                bytes.starts_with(b"\x89PNG\r\n\x1a\n")
            }
            ScreenshotFormat::Jpeg => {
                bytes.len() >= 3 && bytes[0] == 0xff && bytes[1] == 0xd8 && bytes[2] == 0xff
            }
            ScreenshotFormat::Webp => {
                bytes.len() >= 12
                    && &bytes[0..4] == b"RIFF"
                    && &bytes[8..12] == b"WEBP"
            }
            ScreenshotFormat::Jxl => {
                // Flux codé brut ou boîte signature JXL.
                bytes.starts_with(&[0xff, 0x0a])
                    || bytes.starts_with(
                        b"\x00\x00\x00\x0cJXL \r\n\x87\n")
            }
        }
    }
}

/// Nom de base sûr depuis le titre du média : aucun
/// séparateur, aucun caractère interdit Windows, aucun nom
/// réservé, borné. Le titre ne peut jamais sortir du dossier
/// de captures choisi.
pub fn sanitize_stem(title: &str) -> String {
    let mut out = String::new();
    let mut last_space = true;
    for c in title.chars() {
        let c = if c.is_control()
            || matches!(
                c,
                '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'
                    | '\u{200e}' | '\u{200f}'
                    | '\u{202a}'..='\u{202e}'
                    | '\u{2066}'..='\u{2069}'
            ) {
            ' '
        } else {
            c
        };
        if c.is_whitespace() {
            if !last_space {
                out.push(' ');
                last_space = true;
            }
        } else {
            out.push(c);
            last_space = false;
        }
        if out.chars().count() >= 80 {
            break;
        }
    }
    let mut stem = out
        .trim()
        .trim_start_matches(['.', ' '])
        .trim_end_matches(['.', ' '])
        .to_string();
    if stem.is_empty() {
        stem = "Pandia".to_string();
    }
    // Noms réservés Windows, avec ou sans extension ensuite :
    // le suffixe « — capture … » les rend déjà inoffensifs,
    // mais un titre « CON » seul ne doit pas devenir le nom.
    let upper = stem.to_ascii_uppercase();
    if matches!(
        upper.as_str(),
        "CON" | "PRN" | "AUX" | "NUL"
            | "COM1" | "COM2" | "COM3" | "COM4" | "COM5"
            | "COM6" | "COM7" | "COM8" | "COM9"
            | "LPT1" | "LPT2" | "LPT3" | "LPT4" | "LPT5"
            | "LPT6" | "LPT7" | "LPT8" | "LPT9"
    ) {
        stem.push_str(" (film)");
    }
    stem
}

/// Dossier Images de l'utilisateur, défaut des captures
/// façon Nami (règle n°1, valeur relevée seule) : dossier
/// connu Windows `FOLDERID_Pictures` (redirections
/// OneDrive comprises), repli profil `Pictures` si l'appel
/// système échoue ; hors Windows, `~/Pictures`.
pub fn pictures_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        if let Some(dir) = known_pictures_dir() {
            return Some(dir);
        }
        let profile = std::env::var_os("USERPROFILE")?;
        let profile = PathBuf::from(profile);
        if profile.as_os_str().is_empty() {
            return None;
        }
        Some(profile.join("Pictures"))
    }
    #[cfg(not(windows))]
    {
        let home = std::env::var_os("HOME")?;
        let home = PathBuf::from(home);
        if home.as_os_str().is_empty() {
            return None;
        }
        Some(home.join("Pictures"))
    }
}

#[cfg(windows)]
fn known_pictures_dir() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    #[repr(C)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }
    // FOLDERID_Pictures, identifiant public Windows.
    const FOLDERID_PICTURES: Guid = Guid {
        data1: 0x33E2_8130,
        data2: 0x4E1E,
        data3: 0x4676,
        data4: [0x83, 0x5A, 0x98, 0x39, 0x5C, 0x3D, 0xBB, 0x3B],
    };
    #[link(name = "shell32")]
    extern "system" {
        fn SHGetKnownFolderPath(
            rfid: *const Guid,
            flags: u32,
            token: *mut std::ffi::c_void,
            path: *mut *mut u16,
        ) -> i32;
    }
    #[link(name = "ole32")]
    extern "system" {
        fn CoTaskMemFree(mem: *mut std::ffi::c_void);
    }
    let mut raw: *mut u16 = std::ptr::null_mut();
    // Sûr : GUID statique, pointeur de sortie valide,
    // aucun jeton ; la chaîne rendue est copiée puis
    // libérée par CoTaskMemFree dans tous les cas où
    // elle est non nulle, succès ou échec.
    let hr = unsafe {
        SHGetKnownFolderPath(&FOLDERID_PICTURES, 0, std::ptr::null_mut(), &mut raw)
    };
    if raw.is_null() {
        return None;
    }
    let mut len = 0usize;
    // Bornée : un chemin Windows réel reste très en
    // dessous ; au-delà, on refuse plutôt que lire sans fin.
    while len < 32_768 && unsafe { *raw.add(len) } != 0 {
        len += 1;
    }
    let path = if hr >= 0 && len > 0 && len < 32_768 {
        let wide = unsafe { std::slice::from_raw_parts(raw, len) };
        Some(PathBuf::from(std::ffi::OsString::from_wide(wide)))
    } else {
        None
    };
    unsafe { CoTaskMemFree(raw.cast()) };
    path.filter(|p| !p.as_os_str().is_empty())
}

/// Le réglage désigne-t-il le défaut Images ? Vide, ou
/// chemin égal au dossier Images (séparateurs finaux et
/// casse ignorés, comme la comparaison Windows de la
/// référence) : le bouton « Utiliser Images » est alors
/// grisé, jamais un geste sans effet.
pub fn is_default_screenshot_dir(
    setting: &str,
    pictures: Option<&Path>,
) -> bool {
    let setting = setting.trim();
    if setting.is_empty() {
        return true;
    }
    let Some(pictures) = pictures else {
        return false;
    };
    let norm = |text: &str| {
        text.trim()
            .trim_end_matches(['\\', '/'])
            .replace('/', "\\")
            .to_lowercase()
    };
    norm(setting) == norm(&pictures.to_string_lossy())
}

/// Dossier de captures effectif façon Nami : réglage
/// explicite (relatif résolu depuis le dossier courant,
/// comme libmpv), sinon dossier Images, sinon dossier
/// courant seulement si Images est introuvable.
pub fn screenshot_dir(
    setting: &str,
    pictures: Option<&Path>,
    current_dir: &Path,
) -> PathBuf {
    let setting = setting.trim();
    if setting.is_empty() {
        return pictures
            .map(Path::to_path_buf)
            .unwrap_or_else(|| current_dir.to_path_buf());
    }
    let path = PathBuf::from(setting);
    if path.is_absolute() {
        path
    } else {
        current_dir.join(path)
    }
}

/// Valeur `screenshot-directory` pour libmpv : même
/// défaut Images que la capture Pandia, pour que la
/// commande native et le geste Pandia écrivent au même
/// endroit ; réglage explicite inchangé.
pub fn screenshot_directory_property(
    setting: &str,
    pictures: Option<&Path>,
) -> String {
    let setting = setting.trim();
    if setting.is_empty() {
        pictures
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default()
    } else {
        setting.to_string()
    }
}

/// Réserve un chemin de capture unique sans rien écraser :
/// crée le dossier, puis un placeholder vide en `create_new`
/// (échoue si le nom existe, lien compris, et on passe au
/// suivant). `unique` est fourni par l'appelant (pid +
/// séquence + horloge) et nettoyé ici en chiffres/lettres.
pub fn reserve_screenshot_path(
    dir: &Path,
    title: &str,
    format: ScreenshotFormat,
    unique: &str,
) -> std::io::Result<PathBuf> {
    reserve_screenshot_path_with_identity(dir, title, format, unique)
        .map(|(path, _identity)| path)
}

/// Même réservation, identité du placeholder capturée
/// immédiatement : si elle est illisible, le placeholder
/// vide créé à l'instant est retiré au lieu d'être oublié.
pub fn reserve_screenshot_path_with_identity(
    dir: &Path,
    title: &str,
    format: ScreenshotFormat,
    unique: &str,
) -> std::io::Result<(PathBuf, FileIdentity)> {
    std::fs::create_dir_all(dir)?;
    let mut stem = sanitize_stem(title);
    let unique: String = unique
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(40)
        .collect();
    let unique = if unique.is_empty() {
        "capture".to_string()
    } else {
        unique
    };
    // Chemin complet borné quand le dossier le permet :
    // un titre long dans un dossier profond ne doit pas
    // heurter MAX_PATH chez libmpv/Windows. Le suffixe
    // unique et la séquence de collision restent entiers.
    let overhead = dir.to_string_lossy().chars().count()
        + " — capture ".chars().count()
        + unique.chars().count()
        + " (999)".chars().count()
        + 1
        + format.extension().len()
        + 1;
    let max_stem = 240usize.saturating_sub(overhead).clamp(12, 80);
    if stem.chars().count() > max_stem {
        stem = stem
            .chars()
            .take(max_stem)
            .collect::<String>()
            .trim_end_matches(['.', ' '])
            .to_string();
        if stem.is_empty() {
            stem = "Pandia".to_string();
        }
    }
    for sequence in 0..1000u32 {
        let suffix = if sequence == 0 {
            String::new()
        } else {
            format!(" ({sequence})")
        };
        let path = dir.join(format!(
            "{stem} — capture {unique}{suffix}.{}",
            format.extension()
        ));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(file) => {
                drop(file);
                return match capture_identity(&path) {
                    Ok(identity) => Ok((path, identity)),
                    Err(e) => {
                        if let Ok(meta) =
                            std::fs::symlink_metadata(&path)
                        {
                            if meta.is_file()
                                && !meta.file_type().is_symlink()
                                && meta.len() == 0
                            {
                                let _ = std::fs::remove_file(&path);
                            }
                        }
                        Err(std::io::Error::other(
                            e.message().to_string(),
                        ))
                    }
                };
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                continue;
            }
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "trop de captures au même nom",
    ))
}

/// Retire le placeholder réservé resté vide et identique
/// (commande refusée ou écriture jamais venue). Un fichier
/// rempli, remplacé ou devenu lien n'est jamais touché.
pub fn remove_reserved_placeholder(
    path: &Path,
    reserved: &FileIdentity,
) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return false;
    };
    if !meta.is_file() || meta.file_type().is_symlink() || meta.len() != 0 {
        return false;
    }
    if verify_identity(path, reserved).is_err() {
        return false;
    }
    std::fs::remove_file(path).is_ok()
}

/// Attend la fin réelle d'écriture libmpv, bornée : taille
/// non nulle stable sur trois sondes, en-tête du format,
/// identité capturée. Le placeholder réservé doit rester le
/// même fichier (volume/index quand connus) : un remplacement
/// pendant l'écriture refuse les actions.
pub fn wait_for_screenshot(
    path: &Path,
    format: ScreenshotFormat,
    reserved: &FileIdentity,
    timeout: Duration,
) -> Result<FileIdentity, String> {
    let deadline = Instant::now() + timeout;
    let mut stable: Option<(u64, std::time::SystemTime)> = None;
    let mut stable_count = 0u32;
    loop {
        if let Ok(meta) = std::fs::symlink_metadata(path) {
            if meta.is_file()
                && !meta.file_type().is_symlink()
                && meta.len() > 0
            {
                if let Ok(modified) = meta.modified() {
                    let sample = (meta.len(), modified);
                    if stable == Some(sample) {
                        stable_count += 1;
                    } else {
                        stable = Some(sample);
                        stable_count = 1;
                    }
                    if stable_count >= 3 {
                        return finish_screenshot(path, format, reserved);
                    }
                }
            }
        }
        if Instant::now() >= deadline {
            return Err(
                "Capture non terminée à temps : fichier conservé tel quel, actions indisponibles"
                    .into(),
            );
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn finish_screenshot(
    path: &Path,
    format: ScreenshotFormat,
    reserved: &FileIdentity,
) -> Result<FileIdentity, String> {
    let mut head = [0u8; 16];
    let read = std::fs::File::open(path)
        .and_then(|mut f| f.read(&mut head))
        .map_err(|e| format!("Capture illisible : {e}"))?;
    if !format.header_matches(&head[..read]) {
        return Err(
            "Capture au format inattendu : fichier conservé, actions indisponibles"
                .into(),
        );
    }
    let identity = capture_identity(path)
        .map_err(|e| e.message().to_string())?;
    // Même fichier que le placeholder réservé : le chemin
    // canonique et le couple volume/index (quand connus des
    // deux côtés) ne doivent pas avoir changé pendant que
    // libmpv écrivait. Taille et date, elles, ont légitimement
    // changé.
    if identity.canonical_path != reserved.canonical_path {
        return Err(
            "Capture remplacée pendant l'écriture : actions refusées, rien n'a été supprimé"
                .into(),
        );
    }
    if let (Some(before), Some(after)) =
        (reserved.volume_and_index, identity.volume_and_index)
    {
        if before != after {
            return Err(
                "Capture remplacée pendant l'écriture : actions refusées, rien n'a été supprimé"
                    .into(),
            );
        }
    }
    Ok(identity)
}

/// État de l'OSD capture affichée : génération (une capture
/// plus récente remplace l'ancienne), libellé exact de la
/// notice (toute autre notice retire les actions), fichier
/// et identité revérifiée à chaque action.
#[derive(Clone, Debug)]
pub struct ScreenshotActions {
    pub generation: u64,
    pub label: String,
    pub path: PathBuf,
    pub identity: FileIdentity,
}

impl ScreenshotActions {
    /// Les actions ne vivent que sous leur propre libellé :
    /// une notice ordinaire qui remplace le message les
    /// retire, jamais d'actions périmées sous un autre texte.
    pub fn lives_under(&self, notice: &str) -> bool {
        !notice.is_empty() && notice == self.label
    }

    /// Revérifie que le fichier est toujours la capture
    /// annoncée avant Révéler/Éditer/Supprimer.
    pub fn verify(&self) -> Result<(), String> {
        verify_identity(&self.path, &self.identity)
            .map_err(|e| e.message().to_string())
    }
}

/// Libellés OSD capture, FR/EN, source unique.
pub fn saved_label(lang_en: bool) -> &'static str {
    if lang_en {
        "Screenshot saved"
    } else {
        "Capture enregistrée"
    }
}

pub fn action_label(action: &str, lang_en: bool) -> Option<&'static str> {
    match (action, lang_en) {
        ("reveal", false) => Some("Révéler"),
        ("reveal", true) => Some("Reveal"),
        ("edit", false) => Some("Éditer"),
        ("edit", true) => Some("Edit"),
        ("delete", false) => Some("Supprimer"),
        ("delete", true) => Some("Delete"),
        _ => None,
    }
}

/// Ouvre la capture dans l'éditeur d'image du système.
/// Windows : verbe Shell `edit`, repli `open` (visionneuse
/// par défaut) si aucun éditeur n'est enregistré — le retour
/// dit lequel a servi, jamais un « édité » inventé.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditOutcome {
    Editor,
    DefaultApp,
}

pub fn open_for_edit(path: &Path) -> Result<EditOutcome, String> {
    #[cfg(windows)]
    {
        let text = path.to_string_lossy();
        if crate::default_apps::shell_execute_verb("edit", &text).is_ok() {
            return Ok(EditOutcome::Editor);
        }
        crate::default_apps::shell_execute_verb("open", &text)
            .map(|_| EditOutcome::DefaultApp)
            .map_err(|code| {
                format!("Ouverture de la capture impossible (erreur Windows {code})")
            })
    }
    #[cfg(not(windows))]
    {
        #[cfg(target_os = "macos")]
        let program = "open";
        #[cfg(not(target_os = "macos"))]
        let program = "xdg-open";
        std::process::Command::new(program)
            .arg(path)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map(|_| EditOutcome::DefaultApp)
            .map_err(|e| format!("Ouverture de la capture impossible : {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "pandia-screenshot-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn titre_hostile_ne_sort_pas_du_dossier() {
        assert_eq!(sanitize_stem("../../etc/passwd"), "etc passwd");
        assert_eq!(sanitize_stem("a/b\\c:d*e?f\"g<h>i|j"), "a b c d e f g h i j");
        assert_eq!(sanitize_stem("  ...  "), "Pandia");
        assert_eq!(sanitize_stem("CON"), "CON (film)");
        assert!(sanitize_stem(&"x".repeat(200)).chars().count() <= 80);
    }

    #[test]
    fn formats_captures_nami() {
        assert_eq!(ScreenshotFormat::from_choice(0).extension(), "png");
        assert_eq!(ScreenshotFormat::from_choice(1).extension(), "jpg");
        assert_eq!(ScreenshotFormat::from_choice(2).extension(), "webp");
        assert_eq!(ScreenshotFormat::from_choice(3).extension(), "jxl");
        assert_eq!(ScreenshotFormat::from_choice(9).extension(), "png");
        assert!(ScreenshotFormat::Webp
            .header_matches(b"RIFF\x24\x00\x00\x00WEBPVP8 "));
        assert!(!ScreenshotFormat::Webp
            .header_matches(b"RIFF\x24\x00\x00\x00WAVEfmt "));
        assert!(ScreenshotFormat::Jxl
            .header_matches(&[0xff, 0x0a, 0x00]));
        assert!(ScreenshotFormat::Jxl.header_matches(
            b"\x00\x00\x00\x0cJXL \r\n\x87\n\x00"));
        assert!(!ScreenshotFormat::Jxl
            .header_matches(b"\x89PNG\r\n\x1a\n"));
    }

    #[test]
    fn dossier_relatif_resolu_depuis_courant() {
        let cwd = Path::new("/films");
        let pictures = Path::new("/home/u/Pictures");
        // Défaut Nami : vide = Images, jamais le dossier
        // courant quand Images existe.
        assert_eq!(
            screenshot_dir("", Some(pictures), cwd),
            PathBuf::from("/home/u/Pictures")
        );
        assert_eq!(
            screenshot_dir("  ", None, cwd),
            PathBuf::from("/films")
        );
        assert_eq!(
            screenshot_dir("captures", Some(pictures), cwd),
            PathBuf::from("/films/captures")
        );
        assert_eq!(
            screenshot_dir("/ailleurs", Some(pictures), cwd),
            PathBuf::from("/ailleurs")
        );
        assert!(is_default_screenshot_dir("", Some(pictures)));
        assert!(is_default_screenshot_dir(
            "/home/u/pictures/",
            Some(pictures)
        ));
        assert!(!is_default_screenshot_dir(
            "/ailleurs",
            Some(pictures)
        ));
        assert!(!is_default_screenshot_dir("/ailleurs", None));
        assert_eq!(
            screenshot_directory_property("", Some(pictures)),
            "/home/u/Pictures"
        );
        assert_eq!(
            screenshot_directory_property(" D:/caps ", Some(pictures)),
            "D:/caps"
        );
        assert_eq!(screenshot_directory_property("", None), "");
    }

    #[test]
    fn reservation_sans_ecrasement_ni_lien() {
        let dir = temp_dir("reserve");
        let first = reserve_screenshot_path(
            &dir,
            "Film",
            ScreenshotFormat::Png,
            "u1",
        )
        .unwrap();
        std::fs::write(&first, b"ancienne capture").unwrap();
        let second = reserve_screenshot_path(
            &dir,
            "Film",
            ScreenshotFormat::Png,
            "u1",
        )
        .unwrap();
        assert_ne!(first, second);
        assert_eq!(
            std::fs::read(&first).unwrap(),
            b"ancienne capture",
            "la capture existante n'est jamais écrasée"
        );
        assert_eq!(std::fs::metadata(&second).unwrap().len(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn chemin_complet_borne_dans_dossier_profond() {
        let base = temp_dir("deep");
        let dir = base.join("d".repeat(120));
        let (path, _identity) =
            reserve_screenshot_path_with_identity(
                &dir,
                &"Titre très long ".repeat(10),
                ScreenshotFormat::Png,
                "1-123456",
            )
            .unwrap();
        assert!(
            path.to_string_lossy().chars().count() <= 240,
            "chemin trop long : {}",
            path.display()
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn attente_prouve_en_tete_et_identite() {
        let dir = temp_dir("wait");
        let path = reserve_screenshot_path(
            &dir,
            "Film",
            ScreenshotFormat::Png,
            "u2",
        )
        .unwrap();
        let reserved = capture_identity(&path).unwrap();
        let writer = path.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(80));
            std::fs::write(
                &writer,
                b"\x89PNG\r\n\x1a\ncontenu",
            )
            .unwrap();
        });
        let identity = wait_for_screenshot(
            &path,
            ScreenshotFormat::Png,
            &reserved,
            Duration::from_secs(5),
        )
        .unwrap();
        assert!(identity.size > 8);
        // Placeholder rempli : plus jamais retiré comme vide.
        assert!(!remove_reserved_placeholder(&path, &reserved));
        assert!(path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn attente_refuse_mauvais_format_et_timeout() {
        let dir = temp_dir("bad");
        let path = reserve_screenshot_path(
            &dir,
            "Film",
            ScreenshotFormat::Jpeg,
            "u3",
        )
        .unwrap();
        let reserved = capture_identity(&path).unwrap();
        std::fs::write(&path, b"pas une image").unwrap();
        assert!(wait_for_screenshot(
            &path,
            ScreenshotFormat::Jpeg,
            &reserved,
            Duration::from_secs(5),
        )
        .is_err());
        let empty = reserve_screenshot_path(
            &dir,
            "Film",
            ScreenshotFormat::Png,
            "u4",
        )
        .unwrap();
        let reserved_empty = capture_identity(&empty).unwrap();
        assert!(wait_for_screenshot(
            &empty,
            ScreenshotFormat::Png,
            &reserved_empty,
            Duration::from_millis(150),
        )
        .is_err());
        assert!(remove_reserved_placeholder(
            &empty,
            &reserved_empty
        ));
        assert!(!empty.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn actions_meurent_avec_leur_libelle() {
        let dir = temp_dir("label");
        let path = reserve_screenshot_path(
            &dir,
            "Film",
            ScreenshotFormat::Png,
            "u5",
        )
        .unwrap();
        std::fs::write(&path, b"\x89PNG\r\n\x1a\nx").unwrap();
        let actions = ScreenshotActions {
            generation: 1,
            label: saved_label(false).into(),
            identity: capture_identity(&path).unwrap(),
            path: path.clone(),
        };
        assert!(actions.lives_under("Capture enregistrée"));
        assert!(!actions.lives_under("Volume : 50 %"));
        assert!(!actions.lives_under(""));
        assert!(actions.verify().is_ok());
        std::fs::write(&path, b"\x89PNG\r\n\x1a\nautre contenu").unwrap();
        assert!(actions.verify().is_err(), "fichier modifié = actions refusées");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cablage_osd_capture_sans_ancienne_commande_aveugle() {
        let ui = include_str!("../ui/app.slint")
            .replace("\r\n", "\n");
        let main = include_str!("main.rs").replace("\r\n", "\n");
        for requis in [
            "component OsdActionButton",
            "callback screenshot-action(string);",
            "root.screenshot-action(\"reveal\")",
            "root.screenshot-action(\"edit\")",
            "root.screenshot-action(\"delete\")",
            "root.screenshot-action(\"dismiss\")",
            "screenshot-actions-hover",
            "screenshot-hover-bg",
            "screenshot-hover-button",
            "changed hovered",
            "parent.width - 32px * root.k",
            "(parent.width - 24px * root.k) / 3",
            "!event.modifiers.control",
            "screenshot-focus",
            "accessible-action-default",
        ] {
            assert!(ui.contains(requis), "UI capture absente : {requis}");
        }
        assert_eq!(main.matches("take_screenshot(").count(), 3);
        assert!(main.contains("\"screenshot-to-file\""));
        assert!(main.contains("move_to_trash_verified"));
        assert!(
            !main.contains("cmd(&[\"screenshot\"])")
                && !main.contains("m.command(&[\"screenshot\"])"),
            "ancienne capture aveugle encore branchée"
        );
    }

    #[test]
    fn libelles_fr_en() {
        assert_eq!(action_label("reveal", false), Some("Révéler"));
        assert_eq!(action_label("edit", true), Some("Edit"));
        assert_eq!(action_label("delete", false), Some("Supprimer"));
        assert_eq!(action_label("autre", false), None);
    }
}
