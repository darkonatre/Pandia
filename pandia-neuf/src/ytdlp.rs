//! Vidéo en ligne façon Nami : bouton « Télécharger /
//! mettre à jour yt-dlp » de la page Vidéo en ligne,
//! statut version/chemin et progression 160. Valeurs et
//! comportement seuls repris de la référence, code
//! refait en Rust, aucun asset GPL copié.
//!
//! Sécurité du téléchargement d'exécutable, plus stricte
//! que la référence : source officielle unique
//! (release `yt-dlp/yt-dlp` sur GitHub), HTTPS seulement,
//! redirections manuelles bornées vers des hôtes GitHub
//! connus, taille plafonnée, empreinte SHA-256 comparée
//! au `SHA2-256SUMS` de la même release avant tout
//! remplacement, en-tête MZ vérifié, écriture en fichier
//! temporaire puis renommage. Échec = ancienne copie
//! intacte, temporaire retiré, raison dite. Aucun
//! téléchargement sans clic explicite.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// Source officielle unique (release stable yt-dlp).
pub const DOWNLOAD_URL: &str =
    "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";
/// Empreintes officielles de la même release.
pub const SUMS_URL: &str =
    "https://github.com/yt-dlp/yt-dlp/releases/latest/download/SHA2-256SUMS";
/// Plafond de taille : l'exécutable officiel fait
/// quelques dizaines de Mio ; au-delà, ce n'est pas lui.
pub const MAX_EXE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_SUMS_BYTES: u64 = 1024 * 1024;

/// Emplacement de notre copie : dossier de configuration
/// mpv Pandia, là où vivent `mpv.conf`/`input.conf`.
/// mpv est pointé dessus explicitement
/// (`ytdl_hook-ytdl_path`), jamais le PATH système.
pub fn exe_path() -> PathBuf {
    crate::mpv_config::config_dir().join("yt-dlp.exe")
}

pub fn is_installed() -> bool {
    exe_path().is_file()
}

/// Valeur `script-opts` pointant le hook mpv sur notre
/// copie, et elle seule. Virgule et barre oblique
/// inverse du chemin échappées pour le parseur d'options
/// mpv (séparateur de liste).
pub fn script_opts_value(path: &Path) -> String {
    let mut escaped = String::new();
    for c in path.to_string_lossy().chars() {
        if c == '\\' || c == ',' {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    format!("ytdl_hook-ytdl_path={escaped}")
}

/// Adresse de site de streaming façon Nami : http/https
/// dont le chemin ne désigne pas un fichier média direct
/// (extension absente, `.html`, `.htm`, `.php` ou
/// `.aspx`) — ce que mpv confierait à yt-dlp. Un flux
/// direct (`.mp4`, `.m3u8`…), un schéma rtsp/rtmp, un
/// fichier local ou une adresse illisible ne demandent
/// pas yt-dlp. Pur et testé, valeurs seules reprises.
pub fn looks_like_streaming_site(url: &str) -> bool {
    let clean = url.trim();
    if clean.is_empty()
        || clean.chars().any(|c| c.is_control() || c == ' ')
    {
        return false;
    }
    let lower = clean.to_ascii_lowercase();
    let rest = match lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
    {
        Some(rest) => rest,
        None => return false,
    };
    // Hôte obligatoire avant le premier séparateur.
    let host_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    if host_end == 0 {
        return false;
    }
    let path = &rest[host_end..];
    let path = path.split(['?', '#']).next().unwrap_or("");
    let segment = path.rsplit('/').next().unwrap_or("");
    let extension = match segment.rfind('.') {
        Some(dot) if dot + 1 < segment.len() => &segment[dot..],
        _ => "",
    };
    matches!(extension, "" | ".html" | ".htm" | ".php" | ".aspx")
}

/// Invite à proposer : site de streaming et copie
/// yt-dlp absente. Installée, l'ouverture part
/// directement, sans invite.
pub fn needs_ytdlp(url: &str, installed: bool) -> bool {
    !installed && looks_like_streaming_site(url)
}

/// Version affichable : sortie `--version` bornée et
/// filtrée (chiffres, points, tirets), jamais du texte
/// arbitraire venu de l'exécutable.
pub fn sanitize_version(raw: &str) -> Option<String> {
    let v = raw.trim();
    if v.is_empty()
        || v.len() > 32
        || !v.chars().all(|c| c.is_ascii_digit() || c == '.' || c == '-')
        || !v.chars().next().is_some_and(|c| c.is_ascii_digit())
    {
        return None;
    }
    Some(v.to_string())
}

/// Sonde `--version` bornée en temps : un exécutable
/// pendu ne fige pas l'interface (thread + délai, enfant
/// tué au dépassement). Absent ou illisible = `None`.
pub fn installed_version() -> Option<String> {
    let path = exe_path();
    if !path.is_file() {
        return None;
    }
    let mut child = std::process::Command::new(&path)
        .arg("--version")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let deadline =
        std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return None;
                }
                let mut out = String::new();
                child.stdout.take()?.read_to_string(&mut out).ok()?;
                return sanitize_version(&out);
            }
            Ok(None) => {
                if std::time::Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            Err(_) => return None,
        }
    }
}

/// Empreinte attendue de `yt-dlp.exe` dans un fichier
/// `SHA2-256SUMS` (format GNU : hash, espaces, nom,
/// étoile binaire optionnelle). Pur et testé.
pub fn expected_hash(sums: &str) -> Option<String> {
    for line in sums.lines() {
        let mut parts = line.split_whitespace();
        let (Some(hash), Some(name)) = (parts.next(), parts.next())
        else {
            continue;
        };
        if name.trim_start_matches('*') == "yt-dlp.exe"
            && hash.len() == 64
            && hash.chars().all(|c| c.is_ascii_hexdigit())
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn hex_lower(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex_lower(&Sha256::digest(bytes))
}

/// Hôte de redirection admis : GitHub et ses CDN de
/// release, HTTPS seulement. Pur et testé.
pub fn redirect_allowed(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit('@').next().unwrap_or("");
    let host = host.split(':').next().unwrap_or("");
    matches!(
        host,
        "github.com"
            | "objects.githubusercontent.com"
            | "release-assets.githubusercontent.com"
    )
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .https_only(true)
        .redirects(0)
        .timeout_connect(std::time::Duration::from_secs(15))
        .timeout_read(std::time::Duration::from_secs(30))
        .timeout_write(std::time::Duration::from_secs(15))
        .user_agent("Pandia")
        .build()
}

/// GET borné avec redirections manuelles validées.
/// `sink` reçoit les morceaux (progression), le total
/// annoncé est rendu quand le serveur le donne.
fn fetch(
    url: &str,
    max_bytes: u64,
    lang_en: bool,
    sink: &mut dyn FnMut(&[u8], Option<u64>) -> Result<(), String>,
) -> Result<u64, String> {
    let fail = |fr: &str, en: &str| -> String {
        if lang_en { en.to_string() } else { fr.to_string() }
    };
    let mut current = url.to_string();
    for hop in 0..=5 {
        if !redirect_allowed(&current) {
            return Err(fail(
                "Téléchargement refusé : adresse hors GitHub officiel, rien installé.",
                "Download refused: address outside official GitHub, nothing installed.",
            ));
        }
        let response = match agent().get(&current).call() {
            Ok(r) => r,
            Err(ureq::Error::Status(status, r)) => {
                if (300..400).contains(&status) && hop < 5 {
                    match r.header("location") {
                        Some(loc) => {
                            current = loc.to_string();
                            continue;
                        }
                        None => {
                            return Err(fail(
                                "Téléchargement impossible : redirection sans adresse, rien installé.",
                                "Download failed: redirect without address, nothing installed.",
                            ));
                        }
                    }
                }
                return Err(if lang_en {
                    format!("Download failed: server answered {status}, nothing installed.")
                } else {
                    format!("Téléchargement impossible : le serveur a répondu {status}, rien installé.")
                });
            }
            Err(ureq::Error::Transport(e)) => {
                return Err(if lang_en {
                    format!("Download failed: network unreachable ({}), nothing installed.", e.kind())
                } else {
                    format!("Téléchargement impossible : réseau injoignable ({}), rien installé.", e.kind())
                });
            }
        };
        let total = response
            .header("content-length")
            .and_then(|v| v.parse::<u64>().ok());
        if total.is_some_and(|t| t > max_bytes) {
            return Err(fail(
                "Téléchargement refusé : fichier plus gros que le plafond prévu, rien installé.",
                "Download refused: file larger than the expected cap, nothing installed.",
            ));
        }
        let mut reader = response.into_reader();
        let mut buffer = [0u8; 64 * 1024];
        let mut done: u64 = 0;
        loop {
            let n = reader.read(&mut buffer).map_err(|_| {
                fail(
                    "Téléchargement interrompu : rien installé, réessaie plus tard.",
                    "Download interrupted: nothing installed, try again later.",
                )
            })?;
            if n == 0 {
                break;
            }
            done += n as u64;
            if done > max_bytes {
                return Err(fail(
                    "Téléchargement refusé : fichier plus gros que le plafond prévu, rien installé.",
                    "Download refused: file larger than the expected cap, nothing installed.",
                ));
            }
            sink(&buffer[..n], total)?;
        }
        return Ok(done);
    }
    Err(fail(
        "Téléchargement impossible : trop de redirections, rien installé.",
        "Download failed: too many redirects, nothing installed.",
    ))
}

/// Télécharge ou met à jour notre copie. Progression
/// 0..1 rapportée au fil de l'eau. Une seule reprise
/// complète si l'empreinte ne colle pas : la release a
/// pu changer entre les empreintes et l'exécutable.
/// Succès = version relue de la copie installée.
pub fn install_or_update(
    lang_en: bool,
    progress: &mut dyn FnMut(f32),
) -> Result<String, String> {
    let mut last_error = String::new();
    for attempt in 0..2 {
        match install_once(lang_en, progress) {
            Ok(version) => return Ok(version),
            Err(e) => {
                last_error = e;
                if attempt == 0 {
                    progress(0.0);
                }
            }
        }
    }
    Err(last_error)
}

fn install_once(
    lang_en: bool,
    progress: &mut dyn FnMut(f32),
) -> Result<String, String> {
    let fail = |fr: &str, en: &str| -> String {
        if lang_en { en.to_string() } else { fr.to_string() }
    };
    // Empreintes d'abord, de la même release officielle.
    let mut sums = Vec::new();
    fetch(SUMS_URL, MAX_SUMS_BYTES, lang_en, &mut |chunk, _| {
        sums.extend_from_slice(chunk);
        Ok(())
    })?;
    let sums = String::from_utf8(sums).map_err(|_| {
        fail(
            "Téléchargement refusé : empreintes officielles illisibles, rien installé.",
            "Download refused: official checksums unreadable, nothing installed.",
        )
    })?;
    let expected = expected_hash(&sums).ok_or_else(|| {
        fail(
            "Téléchargement refusé : empreinte de yt-dlp.exe absente des empreintes officielles, rien installé.",
            "Download refused: yt-dlp.exe checksum missing from the official list, nothing installed.",
        )
    })?;

    let dir = crate::mpv_config::config_dir();
    std::fs::create_dir_all(&dir).map_err(|_| {
        fail(
            "Installation impossible : dossier de configuration inaccessible, rien installé.",
            "Install failed: configuration folder unreachable, nothing installed.",
        )
    })?;
    let tmp = dir.join("yt-dlp.exe.download");
    let outcome = (|| -> Result<String, String> {
        let mut file = std::fs::File::create(&tmp).map_err(|_| {
            fail(
                "Installation impossible : écriture refusée, rien installé.",
                "Install failed: write refused, nothing installed.",
            )
        })?;
        let mut hasher = Sha256::new();
        let mut head = [0u8; 2];
        let mut head_len = 0usize;
        let mut done: u64 = 0;
        fetch(DOWNLOAD_URL, MAX_EXE_BYTES, lang_en, &mut |chunk, total| {
            if head_len < 2 {
                let take = (2 - head_len).min(chunk.len());
                head[head_len..head_len + take]
                    .copy_from_slice(&chunk[..take]);
                head_len += take;
            }
            hasher.update(chunk);
            file.write_all(chunk).map_err(|_| {
                fail(
                    "Installation impossible : écriture interrompue, rien installé.",
                    "Install failed: write interrupted, nothing installed.",
                )
            })?;
            done += chunk.len() as u64;
            if let Some(total) = total.filter(|t| *t > 0) {
                progress((done as f32 / total as f32).clamp(0.0, 1.0));
            }
            Ok(())
        })?;
        file.sync_all().ok();
        drop(file);
        if head != *b"MZ" {
            return Err(fail(
                "Téléchargement refusé : ce n'est pas un exécutable Windows, rien installé.",
                "Download refused: this is not a Windows executable, nothing installed.",
            ));
        }
        let actual = hex_lower(&hasher.finalize());
        if actual != expected {
            return Err(fail(
                "Téléchargement refusé : empreinte différente de l'officielle, rien installé.",
                "Download refused: checksum differs from the official one, nothing installed.",
            ));
        }
        // Remplacement atomique même dossier ; une copie
        // en cours d'exécution peut le refuser sous
        // Windows : l'ancienne reste alors intacte.
        std::fs::rename(&tmp, exe_path()).map_err(|_| {
            fail(
                "Installation impossible : remplacement refusé (yt-dlp peut-être en cours d'utilisation), ancienne copie gardée.",
                "Install failed: replacement refused (yt-dlp may be in use), previous copy kept.",
            )
        })?;
        // Relecture après remplacement : l'empreinte du
        // fichier en place doit encore être l'officielle,
        // sinon la copie est retirée plutôt que gardée.
        let placed = std::fs::read(exe_path())
            .map(|bytes| sha256_hex(&bytes))
            .unwrap_or_default();
        if placed != expected {
            let _ = std::fs::remove_file(exe_path());
            return Err(fail(
                "Installation refusée : empreinte relue différente de l'officielle, copie retirée.",
                "Install refused: re-read checksum differs from the official one, copy removed.",
            ));
        }
        progress(1.0);
        Ok(installed_version().unwrap_or_default())
    })();
    if outcome.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empreinte_officielle_extraite() {
        let sums = "aaaa  yt-dlp\n\
                    ABCDEF0123456789ABCDEF0123456789ABCDEF0123456789ABCDEF0123456789 *yt-dlp.exe\n\
                    bbbb  yt-dlp_macos\n";
        assert_eq!(
            expected_hash(sums).as_deref(),
            Some("abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789")
        );
        assert_eq!(expected_hash(""), None);
        assert_eq!(expected_hash("xyz  yt-dlp.exe\n"), None);
        // Le hash d'un autre fichier ne passe jamais.
        assert_eq!(
            expected_hash(&format!("{}  autre.exe\n", "a".repeat(64))),
            None
        );
    }

    #[test]
    fn redirections_github_seulement() {
        assert!(redirect_allowed(DOWNLOAD_URL));
        assert!(redirect_allowed(
            "https://objects.githubusercontent.com/github-production-release-asset/x?sig=1"
        ));
        assert!(redirect_allowed(
            "https://release-assets.githubusercontent.com/x"
        ));
        for bad in [
            "http://github.com/x",
            "https://github.com.evil.test/x",
            "https://evil.test/github.com",
            "https://user@evil.test/x",
            "ftp://github.com/x",
            "",
        ] {
            assert!(!redirect_allowed(bad), "{bad}");
        }
    }

    #[test]
    fn version_filtree_bornee() {
        assert_eq!(sanitize_version("2026.12.06\n").as_deref(),
                   Some("2026.12.06"));
        assert_eq!(sanitize_version(""), None);
        assert_eq!(sanitize_version("bonjour"), None);
        assert_eq!(sanitize_version("2026.12.06; rm -rf"), None);
        assert_eq!(sanitize_version(&"1".repeat(64)), None);
    }

    #[test]
    fn script_opts_notre_copie_seule() {
        let v = script_opts_value(Path::new(
            r"C:\Users\a,b\AppData\Pandia\mpv\yt-dlp.exe",
        ));
        assert_eq!(
            v,
            r"ytdl_hook-ytdl_path=C:\\Users\\a\,b\\AppData\\Pandia\\mpv\\yt-dlp.exe"
        );
        assert!(exe_path().ends_with("yt-dlp.exe"));
        assert!(exe_path().parent().is_some_and(|p| p.ends_with("mpv")));
    }

    #[test]
    fn site_streaming_facon_nami() {
        for oui in [
            "https://www.youtube.com/watch?v=abc",
            "https://youtu.be/abc123",
            "http://exemple.test/video",
            "https://exemple.test/",
            "https://exemple.test",
            "https://exemple.test/page.html?x=1",
            "https://EXEMPLE.test/PAGE.PHP",
            "https://exemple.test/a/b.aspx#frag",
            "  https://exemple.test/watch  ",
        ] {
            assert!(looks_like_streaming_site(oui), "{oui}");
        }
        for non in [
            "https://exemple.test/film.mp4",
            "https://exemple.test/flux.m3u8",
            "https://exemple.test/son.mp3?token=1",
            "rtsp://exemple.test/flux",
            "rtmp://exemple.test/flux",
            "file:///D:/film.mkv",
            "D:\\films\\film.mkv",
            "https://",
            "https:///sans-hote",
            "pas une adresse",
            "",
            "https://exemple.test/espace ici",
        ] {
            assert!(!looks_like_streaming_site(non), "{non}");
        }
        // Installé : plus d'invite, ouverture directe.
        assert!(needs_ytdlp("https://youtu.be/abc", false));
        assert!(!needs_ytdlp("https://youtu.be/abc", true));
        assert!(!needs_ytdlp("https://exemple.test/f.mp4", false));
    }

    #[test]
    fn sha256_connu() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}

/// État d'interface partagé entre le thread de
/// téléchargement et la fenêtre Réglages : statut en
/// cache (aucune sonde `--version` par rafraîchissement),
/// progression, erreur dite, drapeaux consommés par la
/// minuterie d'interface.
#[derive(Default)]
pub struct YtdlpUiState {
    pub downloading: bool,
    pub progress: f32,
    pub version: Option<String>,
    pub probed: bool,
    pub error: Option<String>,
    pub error_lang_en: bool,
    pub dirty: bool,
    pub just_installed: bool,
}

impl YtdlpUiState {
    pub fn status(&self, lang_en: bool) -> String {
        if self.downloading {
            let percent = (self.progress * 100.0).round() as i32;
            return if lang_en {
                format!("Downloading yt-dlp… {percent} %")
            } else {
                format!("Téléchargement de yt-dlp… {percent} %")
            };
        }
        if let Some(error) = &self.error {
            if self.error_lang_en == lang_en {
                return error.clone();
            }
        }
        match &self.version {
            Some(v) => format!("yt-dlp {v} ({})", exe_path().display()),
            None if is_installed() => {
                if lang_en {
                    format!(
                        "yt-dlp installed, version unreadable ({})",
                        exe_path().display()
                    )
                } else {
                    format!(
                        "yt-dlp installé, version illisible ({})",
                        exe_path().display()
                    )
                }
            }
            None => {
                if lang_en {
                    "yt-dlp is not installed (needed for YouTube and similar sites)"
                        .to_string()
                } else {
                    "yt-dlp n'est pas installé (nécessaire pour YouTube et les sites similaires)"
                        .to_string()
                }
            }
        }
    }
}
