//! Coller façon IINA : l'état vide (et la fenêtre de
//! lecture) accepte le presse-papiers — fichiers copiés
//! dans l'Explorateur, chemins copiés en texte, adresse
//! de flux. Le contenu collé suit exactement le même
//! chemin qu'un dépôt de fichiers (premier média en
//! lecture, reste en file, dossier étendu, sous-titres
//! ajoutés, listes dépliées) : aucune voie d'ouverture
//! parallèle à maintenir.
//!
//! Deux couches : l'analyse du texte collé, pure et
//! testée sans fenêtre, et la lecture du presse-papiers
//! système (Windows : `CF_HDROP` puis `CF_UNICODETEXT`
//! en FFI direct, aucune dépendance ; Unix : outils
//! usuels bornés en taille et en temps).

use crate::launch::{
    is_media_path, is_playlist_path, is_stream_url, is_subtitle_path,
    resolve_playlist_entry,
};

/// Bornes du collage : un presse-papiers géant (roman,
/// journal) ne doit ni figer l'interface ni noyer la
/// playlist. Au-delà, les éléments en surplus sont
/// comptés ignorés et dits, jamais avalés en silence.
pub const MAX_PASTED_ITEMS: usize = 500;
pub const MAX_PASTED_TEXT_BYTES: usize = 256 * 1024;
const MAX_PASTED_LINE_CHARS: usize = 4096;

/// Résultat de l'analyse d'un texte collé : chemins et
/// adresses ouvrables dans l'ordre collé, et nombre
/// d'éléments écartés (prose, schéma étranger, fichier
/// non média, surplus des bornes).
#[derive(Debug, Default, PartialEq)]
pub struct PastedText {
    pub items: Vec<String>,
    pub ignored: usize,
}

/// Découpe une ligne collée en jetons : les segments
/// entre guillemets doubles sont des jetons entiers
/// (« Copier en tant que chemin » de l'Explorateur, un
/// ou plusieurs chemins sur la même ligne) ; sans
/// guillemets, la ligne entière est un jeton (un chemin
/// avec espaces reste un seul chemin). Le texte hors
/// guillemets sur une ligne à guillemets est rendu à
/// part pour être compté ignoré s'il n'est pas vide.
fn line_tokens(line: &str) -> (Vec<String>, bool) {
    if !line.contains('"') {
        let token = line.trim();
        return if token.is_empty() {
            (Vec::new(), false)
        } else {
            (vec![token.to_string()], false)
        };
    }
    let mut tokens = Vec::new();
    let mut outside = String::new();
    let mut rest = line;
    loop {
        match rest.find('"') {
            None => {
                outside.push_str(rest);
                break;
            }
            Some(open) => {
                outside.push_str(&rest[..open]);
                let after = &rest[open + 1..];
                match after.find('"') {
                    Some(close) => {
                        let token = after[..close].trim();
                        if !token.is_empty() {
                            tokens.push(token.to_string());
                        }
                        rest = &after[close + 1..];
                    }
                    None => {
                        // Guillemet jamais fermé : le reste
                        // est un jeton quand même (copie
                        // tronquée), l'analyse tranchera.
                        let token = after.trim();
                        if !token.is_empty() {
                            tokens.push(token.to_string());
                        }
                        break;
                    }
                }
            }
        }
    }
    (tokens, !outside.trim().is_empty())
}

/// Un jeton collé est ouvrable si c'est une adresse de
/// flux, un média/liste/sous-titre (présent ou absent :
/// un film disparu collé devient une ligne grisée façon
/// IINA, comme une entrée de liste), ou un dossier
/// existant (étendu comme un dossier déposé). La prose
/// ordinaire, les schémas étrangers et les fichiers non
/// médias sont écartés : coller un paragraphe ne doit
/// jamais tenter un `loadfile` voué à échouer.
fn pasted_item(
    token: &str,
    base_dir: &std::path::Path,
    exists: &impl Fn(&str) -> bool,
    is_dir: &impl Fn(&str) -> bool,
) -> Option<String> {
    let token = token.trim().trim_matches('\'').trim();
    if token.is_empty() || token.chars().count() > MAX_PASTED_LINE_CHARS {
        return None;
    }
    let resolved = resolve_playlist_entry(token, base_dir)?;
    if is_stream_url(&resolved) {
        return Some(resolved);
    }
    let path = std::path::Path::new(&resolved);
    if is_media_path(path) || is_playlist_path(path) || is_subtitle_path(path) {
        return Some(resolved);
    }
    if is_dir(&resolved) && exists(&resolved) {
        return Some(resolved);
    }
    None
}

/// Analyse un texte collé, une entrée par ligne (les
/// chemins entre guillemets peuvent partager une ligne).
/// `exists`/`is_dir` sont injectés pour rester testable
/// sans disque ; en vrai, ce sont les sondes du système
/// de fichiers, bornées par le nombre de lignes retenues.
pub fn parse_pasted_text(
    text: &str,
    base_dir: &std::path::Path,
    exists: impl Fn(&str) -> bool,
    is_dir: impl Fn(&str) -> bool,
) -> PastedText {
    let mut out = PastedText::default();
    let bounded = if text.len() > MAX_PASTED_TEXT_BYTES {
        // Coupe sur une frontière de caractère : la fin
        // en surplus compte pour un élément ignoré dit.
        let mut end = MAX_PASTED_TEXT_BYTES;
        while end > 0 && !text.is_char_boundary(end) {
            end -= 1;
        }
        out.ignored += 1;
        &text[..end]
    } else {
        text
    };
    for line in bounded.lines() {
        let (tokens, stray_text) = line_tokens(line);
        if stray_text {
            out.ignored += 1;
        }
        for token in tokens {
            if out.items.len() >= MAX_PASTED_ITEMS {
                out.ignored += 1;
                continue;
            }
            match pasted_item(&token, base_dir, &exists, &is_dir) {
                Some(item) => out.items.push(item),
                None => out.ignored += 1,
            }
        }
    }
    out
}

/// Contenu utile du presse-papiers système.
#[derive(Debug, PartialEq)]
pub enum ClipboardContent {
    /// Fichiers copiés dans l'Explorateur (`CF_HDROP`) :
    /// chemins tels quels, dossiers et sous-titres
    /// compris, comme un dépôt, plus le nombre écarté
    /// par les bornes (annoncé, jamais silencieux).
    Files(Vec<String>, usize),
    /// Texte copié : chemins, adresses, ou prose à écarter.
    Text(String),
    /// Presse-papiers vide ou sans format utile.
    Empty,
    /// Lecture impossible (occupé, aucun outil) : dit à
    /// l'utilisateur, jamais confondu avec « vide ».
    Unavailable,
}

/// Analyse un bloc `CF_HDROP` (structure `DROPFILES`
/// suivie de chemins terminés par un double zéro, en
/// UTF-16 si `fWide`, sinon en octets ANSI relus en
/// perte). Pure et bornée : un bloc forgé ou tronqué
/// rend ce qui est lisible, jamais de panique.
pub fn parse_hdrop(bytes: &[u8]) -> (Vec<String>, usize) {
    // DROPFILES : pFiles u32, pt (2×i32), fNC i32, fWide i32.
    if bytes.len() < 20 {
        return (Vec::new(), 0);
    }
    let offset = u32::from_le_bytes(bytes[0..4].try_into().unwrap()) as usize;
    let wide = i32::from_le_bytes(bytes[16..20].try_into().unwrap()) != 0;
    if offset < 20 || offset >= bytes.len() {
        return (Vec::new(), 0);
    }
    let data = &bytes[offset..];
    let mut out: Vec<String> = Vec::new();
    let mut ignored = 0usize;
    if wide {
        let units: Vec<u16> = data
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        for chunk in units.split(|u| *u == 0) {
            if chunk.is_empty() {
                break;
            }
            if out.len() >= MAX_PASTED_ITEMS
                || chunk.len() > MAX_PASTED_LINE_CHARS
            {
                ignored += 1;
                continue;
            }
            let path: String = char::decode_utf16(
                chunk.iter().copied(),
            )
            .map(|r| r.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect();
            let path = path.trim().to_string();
            if !path.is_empty() {
                out.push(path);
            }
        }
    } else {
        for chunk in data.split(|b| *b == 0) {
            if chunk.is_empty() {
                break;
            }
            if out.len() >= MAX_PASTED_ITEMS
                || chunk.len() > MAX_PASTED_LINE_CHARS
            {
                ignored += 1;
                continue;
            }
            let path = String::from_utf8_lossy(chunk)
            .trim()
            .to_string();
            if !path.is_empty() {
                out.push(path);
            }
        }
    }
    (out, ignored)
}

/// Lit le presse-papiers système. À appeler hors thread
/// interface : un autre programme peut le tenir occupé,
/// et les outils Unix peuvent traîner.
pub fn read_clipboard() -> ClipboardContent {
    #[cfg(target_os = "windows")]
    {
        windows::read()
    }
    #[cfg(not(target_os = "windows"))]
    {
        unix::read()
    }
}

#[cfg(target_os = "windows")]
mod windows {
    use super::{parse_hdrop, ClipboardContent, MAX_PASTED_TEXT_BYTES};
    use std::ffi::c_void;

    const CF_UNICODETEXT: u32 = 13;
    const CF_HDROP: u32 = 15;

    #[link(name = "user32")]
    extern "system" {
        fn OpenClipboard(owner: *mut c_void) -> i32;
        fn CloseClipboard() -> i32;
        fn IsClipboardFormatAvailable(format: u32) -> i32;
        fn GetClipboardData(format: u32) -> *mut c_void;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalLock(handle: *mut c_void) -> *mut c_void;
        fn GlobalUnlock(handle: *mut c_void) -> i32;
        fn GlobalSize(handle: *mut c_void) -> usize;
    }

    /// Ferme le presse-papiers à la sortie du scope, quoi
    /// qu'il arrive : le tenir ouvert bloquerait les
    /// autres programmes.
    struct OpenGuard;
    impl Drop for OpenGuard {
        fn drop(&mut self) {
            // SAFETY : OpenClipboard a réussi avant la
            // création de la garde, même thread.
            unsafe { CloseClipboard() };
        }
    }

    /// Copie bornée du bloc mémoire d'un format, ou `None`
    /// si le format est absent ou illisible. Le bloc
    /// appartient au système : on copie sous verrou, on
    /// ne le libère jamais.
    fn format_bytes(format: u32, max_bytes: usize) -> Option<Vec<u8>> {
        // SAFETY : appels Win32 documentés, poignée relue
        // seulement entre GlobalLock et GlobalUnlock, copie
        // bornée par GlobalSize et par max_bytes.
        unsafe {
            if IsClipboardFormatAvailable(format) == 0 {
                return None;
            }
            let handle = GetClipboardData(format);
            if handle.is_null() {
                return None;
            }
            let size = GlobalSize(handle);
            if size == 0 {
                return None;
            }
            let ptr = GlobalLock(handle) as *const u8;
            if ptr.is_null() {
                return None;
            }
            let len = size.min(max_bytes);
            let bytes = std::slice::from_raw_parts(ptr, len).to_vec();
            GlobalUnlock(handle);
            Some(bytes)
        }
    }

    pub fn read() -> ClipboardContent {
        // Occupé un instant par un autre programme :
        // quelques réessais courts, puis refus dit.
        let mut opened = false;
        for _ in 0..5 {
            // SAFETY : owner nul = tâche courante, forme
            // documentée pour une lecture ponctuelle.
            if unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 {
                opened = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        if !opened {
            return ClipboardContent::Unavailable;
        }
        let _guard = OpenGuard;
        // Fichiers copiés d'abord : l'Explorateur peut
        // aussi exposer un texte, les chemins HDROP sont
        // la forme fidèle (dossiers compris).
        if let Some(bytes) = format_bytes(CF_HDROP, 1024 * 1024) {
            let (files, ignored) = parse_hdrop(&bytes);
            if !files.is_empty() {
                return ClipboardContent::Files(files, ignored);
            }
        }
        if let Some(bytes) =
            format_bytes(CF_UNICODETEXT, MAX_PASTED_TEXT_BYTES * 2 + 2)
        {
            let units: Vec<u16> = bytes
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .take_while(|u| *u != 0)
                .collect();
            let text = String::from_utf16_lossy(&units);
            if !text.trim().is_empty() {
                return ClipboardContent::Text(text);
            }
            return ClipboardContent::Empty;
        }
        ClipboardContent::Empty
    }
}

#[cfg(not(target_os = "windows"))]
mod unix {
    use super::{ClipboardContent, MAX_PASTED_TEXT_BYTES};
    use std::io::Read;

    /// Outil presse-papiers borné : sortie plafonnée lue
    /// sur un thread (un tube plein ne doit pas bloquer
    /// l'outil pendant qu'on attend sa fin), attente
    /// plafonnée, tué au-delà.
    fn run_bounded(argv: &[&str]) -> Option<String> {
        let mut child = std::process::Command::new(argv[0])
            .args(&argv[1..])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .ok()?;
        let mut stdout = child.stdout.take()?;
        let reader = std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = stdout
                .by_ref()
                .take((MAX_PASTED_TEXT_BYTES + 1) as u64)
                .read_to_end(&mut buf);
            buf
        });
        let deadline = std::time::Instant::now()
            + std::time::Duration::from_secs(2);
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) if std::time::Instant::now() < deadline => {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
            }
        };
        let bytes = reader.join().ok()?;
        if !status.is_some_and(|s| s.success()) {
            return None;
        }
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }

    pub fn read() -> ClipboardContent {
        #[cfg(target_os = "macos")]
        let candidates: &[&[&str]] = &[&["pbpaste"]];
        #[cfg(not(target_os = "macos"))]
        let candidates: &[&[&str]] = &[
            &["wl-paste", "--no-newline"],
            &["xclip", "-selection", "clipboard", "-o"],
            &["xsel", "--clipboard", "--output"],
        ];
        for candidate in candidates {
            if let Some(text) = run_bounded(candidate) {
                return if text.trim().is_empty() {
                    ClipboardContent::Empty
                } else {
                    ClipboardContent::Text(text)
                };
            }
        }
        ClipboardContent::Unavailable
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> PastedText {
        parse_pasted_text(
            text,
            std::path::Path::new("D:\\films"),
            |p| p.ends_with("dossier") || p.ends_with("existe.mkv"),
            |p| p.ends_with("dossier"),
        )
    }

    #[test]
    fn chemins_adresses_et_prose() {
        let out = parse(
            "\"D:\\films\\Mon Film.mkv\"\n\
             https://exemple.test/live.m3u8\n\
             Bonjour tout le monde\n\
             D:\\films\\notes.txt\n\
             javascript:alert(1)\n",
        );
        assert_eq!(
            out.items,
            vec![
                "D:\\films\\Mon Film.mkv".to_string(),
                "https://exemple.test/live.m3u8".to_string(),
            ]
        );
        assert_eq!(out.ignored, 3);
    }

    #[test]
    fn plusieurs_chemins_guillemets_une_ligne() {
        let out = parse(
            "\"D:\\films\\ep1.mkv\" \"D:\\films\\ep2.mkv\" reste",
        );
        assert_eq!(out.items.len(), 2);
        assert_eq!(out.ignored, 1);
    }

    #[test]
    fn relatif_file_uri_et_dossier() {
        let out = parse(
            "ep3.mkv\nfile:///D:/films/ep%204.mkv\ndossier\nabsent.mkv",
        );
        let base = std::path::Path::new("D:\\films");
        assert_eq!(
            out.items,
            vec![
                base.join("ep3.mkv").to_string_lossy().into_owned(),
                "D:/films/ep 4.mkv".to_string(),
                base.join("dossier").to_string_lossy().into_owned(),
                base.join("absent.mkv").to_string_lossy().into_owned(),
            ]
        );
        assert_eq!(out.ignored, 0);
    }

    #[test]
    fn bornes_items_et_texte() {
        let many = (0..600)
            .map(|i| format!("D:\\films\\f{i}.mkv"))
            .collect::<Vec<_>>()
            .join("\n");
        let out = parse(&many);
        assert_eq!(out.items.len(), MAX_PASTED_ITEMS);
        assert_eq!(out.ignored, 100);
        let huge = "x".repeat(MAX_PASTED_TEXT_BYTES + 10);
        let out = parse(&huge);
        assert!(out.items.is_empty());
        assert!(out.ignored >= 1);
    }

    fn hdrop(paths: &[&str], wide: bool) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&20u32.to_le_bytes());
        bytes.extend_from_slice(&[0u8; 12]);
        bytes.extend_from_slice(&(wide as i32).to_le_bytes());
        if wide {
            for path in paths {
                for unit in path.encode_utf16() {
                    bytes.extend_from_slice(&unit.to_le_bytes());
                }
                bytes.extend_from_slice(&[0, 0]);
            }
            bytes.extend_from_slice(&[0, 0]);
        } else {
            for path in paths {
                bytes.extend_from_slice(path.as_bytes());
                bytes.push(0);
            }
            bytes.push(0);
        }
        bytes
    }

    #[test]
    fn hdrop_large_et_ansi() {
        assert_eq!(
            parse_hdrop(&hdrop(&["D:\\films\\a.mkv", "D:\\films\\b.mp3"], true)),
            (vec!["D:\\films\\a.mkv".to_string(), "D:\\films\\b.mp3".to_string()], 0)
        );
        assert_eq!(
            parse_hdrop(&hdrop(&["D:\\films\\a.mkv"], false)),
            (vec!["D:\\films\\a.mkv".to_string()], 0)
        );
        // Surplus des bornes compté, jamais silencieux.
        let many: Vec<String> = (0..505)
            .map(|i| format!("D:\\films\\f{i}.mkv")).collect();
        let refs: Vec<&str> = many.iter().map(|s| s.as_str()).collect();
        let (files, ignored) = parse_hdrop(&hdrop(&refs, true));
        assert_eq!(files.len(), MAX_PASTED_ITEMS);
        assert_eq!(ignored, 5);
        // Blocs forgés/tronqués : rien, jamais de panique.
        assert!(parse_hdrop(&[]).0.is_empty());
        assert!(parse_hdrop(&[0u8; 20]).0.is_empty());
        let mut forged = hdrop(&["D:\\films\\a.mkv"], true);
        forged[0..4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(parse_hdrop(&forged).0.is_empty());
    }
}
