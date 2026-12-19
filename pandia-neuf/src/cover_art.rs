//! Pochette intégrée du fichier média, extraite en
//! octets pour l'overlay SMTC (`smtc.rs`) : libmpv
//! rend la piste `albumart` à l'écran mais n'expose
//! pas ses octets, donc on lit l'image là où elle est
//! stockée — ID3v2 `APIC`/`PIC` (MP3), bloc PICTURE
//! FLAC, atome `covr` MP4/M4A — en Rust pur, sans
//! dépendance, lecture bornée par en-têtes (jamais le
//! film entier en mémoire, `moov` en fin de fichier
//! compris). Aucune image inventée : format inconnu,
//! image absente ou invalide = `None`, l'overlay
//! montre titre/artiste seuls. Rien ne quitte la
//! machine : les octets vont au flux mémoire WinRT
//! de l'overlay système, pas sur le réseau.

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Arc;

/// Taille maximale d'une pochette acceptée : au-delà,
/// ce n'est plus une vignette d'overlay, on refuse
/// plutôt que de gonfler la mémoire à chaque morceau.
pub const MAX_COVER_BYTES: usize = 8 * 1024 * 1024;
/// En-tête de métadonnées maximal parcouru (tag ID3,
/// blocs FLAC) : borne le travail sur fichier hostile.
const MAX_HEADER_BYTES: u64 = 32 * 1024 * 1024;

/// Pochette validée : octets d'image reconnus par
/// signature, partagés en `Arc` (l'instantané SMTC est
/// recomposé à chaque cycle d'interface, la pochette
/// ne doit pas être recopiée).
#[derive(Debug, PartialEq, Eq)]
pub struct CoverArt {
    pub bytes: Vec<u8>,
    /// Type MIME déduit de la signature réelle, jamais
    /// du libellé du tag (un tag peut mentir).
    pub mime: &'static str,
    /// Empreinte stable du contenu : clé de
    /// republication SMTC (même titre, pochette
    /// différente = overlay republié).
    pub id: u64,
}

impl CoverArt {
    /// Valide et enveloppe des octets candidats :
    /// signature JPEG/PNG/GIF/BMP/WebP exigée, taille
    /// bornée. `None` sinon, jamais d'image devinée.
    pub fn from_bytes(bytes: Vec<u8>) -> Option<Arc<CoverArt>> {
        let mime = image_mime(&bytes)?;
        if bytes.len() > MAX_COVER_BYTES {
            return None;
        }
        // Dimensions bornées aussi : 8 Mio compressés
        // peuvent décrire une image géante à décoder
        // pour l'overlay. En-tête illisible = refus.
        let (w, h) = image_dimensions(mime, &bytes)?;
        if w == 0 || h == 0 || w > 8192 || h > 8192
            || u64::from(w) * u64::from(h) > 32_000_000
        {
            return None;
        }
        // FNV-1a 64 : empreinte de contenu suffisante
        // pour une clé de changement, pas un usage
        // cryptographique.
        let mut id: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in &bytes {
            id ^= u64::from(*byte);
            id = id.wrapping_mul(0x0000_0100_0000_01b3);
        }
        Some(Arc::new(CoverArt { bytes, mime, id }))
    }
}

fn image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() < 12 {
        return None;
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some("image/png")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.starts_with(b"BM") {
        Some("image/bmp")
    } else if bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

/// Dimensions lues dans l'en-tête d'image (PNG IHDR,
/// GIF, BMP DIB, WebP VP8/VP8L/VP8X, JPEG SOF) :
/// `None` si l'en-tête ne les donne pas proprement.
fn image_dimensions(mime: &str, b: &[u8]) -> Option<(u32, u32)> {
    let be32 = |i: usize| -> Option<u32> {
        Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?))
    };
    let le16 = |i: usize| -> Option<u32> {
        Some(u32::from(u16::from_le_bytes(
            b.get(i..i + 2)?.try_into().ok()?,
        )))
    };
    let le32 = |i: usize| -> Option<u32> {
        Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
    };
    match mime {
        "image/png" => Some((be32(16)?, be32(20)?)),
        "image/gif" => Some((le16(6)?, le16(8)?)),
        "image/bmp" => {
            let w = le32(18)? as i32;
            let h = le32(22)? as i32;
            Some((u32::try_from(w).ok()?, h.unsigned_abs()))
        }
        "image/webp" => match b.get(12..16)? {
            b"VP8X" => {
                let w = 1 + u32::from_le_bytes([b[24], b[25], b[26], 0]);
                let h = 1 + u32::from_le_bytes([b[27], b[28], b[29], 0]);
                Some((w, h))
            }
            b"VP8L" => {
                let bits = le32(21)?;
                Some(((bits & 0x3FFF) + 1, ((bits >> 14) & 0x3FFF) + 1))
            }
            b"VP8 " => Some((le16(26)? & 0x3FFF, le16(28)? & 0x3FFF)),
            _ => None,
        },
        "image/jpeg" => {
            let mut i = 2usize;
            loop {
                if b.get(i)? != &0xFF {
                    return None;
                }
                let marker = *b.get(i + 1)?;
                if (0xC0..=0xCF).contains(&marker)
                    && !matches!(marker, 0xC4 | 0xC8 | 0xCC)
                {
                    let h = u32::from(u16::from_be_bytes(
                        b.get(i + 5..i + 7)?.try_into().ok()?,
                    ));
                    let w = u32::from(u16::from_be_bytes(
                        b.get(i + 7..i + 9)?.try_into().ok()?,
                    ));
                    return Some((w, h));
                }
                if marker == 0xD9 || marker == 0xDA {
                    return None;
                }
                let len = usize::from(u16::from_be_bytes(
                    b.get(i + 2..i + 4)?.try_into().ok()?,
                ));
                if len < 2 {
                    return None;
                }
                i += 2 + len;
                if i > b.len() {
                    return None;
                }
            }
        }
        _ => None,
    }
}

/// Extrait la pochette d'un fichier local. Chemin
/// absent, URL, fichier illisible ou sans pochette :
/// `None` honnête. L'appelant met en cache par chemin
/// (extraction au changement de morceau seulement).
pub fn extract_cover(path: &Path) -> Option<Arc<CoverArt>> {
    let mut file = std::fs::File::open(path).ok()?;
    extract_from(&mut file)
}

fn read_at(file: &mut std::fs::File, offset: u64, len: usize) -> Option<Vec<u8>> {
    if len > MAX_HEADER_BYTES as usize {
        return None;
    }
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut buf = vec![0u8; len];
    file.read_exact(&mut buf).ok()?;
    Some(buf)
}

fn extract_from(file: &mut std::fs::File) -> Option<Arc<CoverArt>> {
    let head = read_at(file, 0, 16)?;
    if head.starts_with(b"ID3") {
        if let Some(cover) = id3_cover(file, 0) {
            return Some(cover);
        }
        // FLAC/MP4 précédés d'un tag ID3 : continuer
        // après le tag plutôt qu'abandonner.
        let tag_len = id3_tag_len(&head)?;
        let after = read_at(file, tag_len, 16)?;
        if after.starts_with(b"fLaC") {
            return flac_cover(file, tag_len);
        }
        return None;
    }
    if head.starts_with(b"fLaC") {
        return flac_cover(file, 0);
    }
    // MP4/M4A/MOV : `ftyp` en deuxième atome.
    if &head[4..8] == b"ftyp" {
        return mp4_cover(file);
    }
    None
}

/// Longueur totale du tag ID3v2 (en-tête 10 + taille
/// syncsafe + pied éventuel), bornée.
fn id3_tag_len(head: &[u8]) -> Option<u64> {
    if head.len() < 10 || !head.starts_with(b"ID3") {
        return None;
    }
    let size = syncsafe(&head[6..10])?;
    let footer = if head[5] & 0x10 != 0 { 10 } else { 0 };
    let total = 10 + u64::from(size) + footer;
    (total <= MAX_HEADER_BYTES).then_some(total)
}

fn syncsafe(bytes: &[u8]) -> Option<u32> {
    if bytes.len() < 4 || bytes.iter().any(|b| b & 0x80 != 0) {
        return None;
    }
    Some(
        (u32::from(bytes[0]) << 21)
            | (u32::from(bytes[1]) << 14)
            | (u32::from(bytes[2]) << 7)
            | u32::from(bytes[3]),
    )
}

/// Cadre APIC (v2.3/v2.4) ou PIC (v2.2) d'un tag ID3v2.
/// La première image valide gagne ; les cadres sont
/// parcourus par en-têtes, seuls les octets APIC sont
/// lus en entier (bornés par [`MAX_COVER_BYTES`]).
fn id3_cover(file: &mut std::fs::File, base: u64) -> Option<Arc<CoverArt>> {
    let head = read_at(file, base, 10)?;
    let major = head[3];
    if !(2..=4).contains(&major) {
        return None;
    }
    let tag_len = id3_tag_len(&head)?;
    let mut pos = base + 10;
    // En-tête étendu v2.3/v2.4 : sauté proprement.
    if head[5] & 0x40 != 0 && major >= 3 {
        let ext = read_at(file, pos, 4)?;
        let ext_len = if major == 4 {
            u64::from(syncsafe(&ext)?)
        } else {
            u64::from(u32::from_be_bytes(ext.try_into().ok()?)) + 4
        };
        pos = pos.checked_add(ext_len)?;
    }
    let end = base + tag_len;
    // Nombre de cadres borné : un tag hostile ne fait
    // pas boucler l'extraction.
    for _ in 0..512 {
        if pos >= end {
            return None;
        }
        let (id, size, header_len) = if major == 2 {
            let h = read_at(file, pos, 6)?;
            let size = (u32::from(h[3]) << 16) | (u32::from(h[4]) << 8) | u32::from(h[5]);
            (h[..3].to_vec(), size, 6u64)
        } else {
            let h = read_at(file, pos, 10)?;
            let size = if major == 4 {
                syncsafe(&h[4..8])?
            } else {
                u32::from_be_bytes(h[4..8].try_into().ok()?)
            };
            (h[..4].to_vec(), size, 10u64)
        };
        if id.iter().all(|b| *b == 0) {
            return None; // bourrage, fin des cadres
        }
        let data_at = pos + header_len;
        let size = u64::from(size);
        if data_at.checked_add(size)? > end {
            return None;
        }
        let is_picture = id == b"APIC" || id == b"PIC";
        if is_picture && size > 0 && size <= MAX_COVER_BYTES as u64 + 4096 {
            let frame = read_at(file, data_at, size as usize)?;
            if let Some(cover) = apic_image(&frame, major == 2) {
                return Some(cover);
            }
        }
        pos = data_at + size;
    }
    None
}

/// Image dans un cadre APIC/PIC : encodage (1 octet),
/// type MIME terminé par zéro (ou format 3 lettres en
/// v2.2), type d'image (1 octet), description terminée
/// selon l'encodage, puis les octets d'image.
fn apic_image(frame: &[u8], v22: bool) -> Option<Arc<CoverArt>> {
    let encoding = *frame.first()?;
    let mut pos = 1usize;
    if v22 {
        pos += 3; // format d'image, 3 lettres
    } else {
        let mime_end = frame[pos..].iter().position(|b| *b == 0)? + pos;
        pos = mime_end + 1;
    }
    pos += 1; // type d'image (couverture, etc.)
    // Description : terminée par 00 (Latin-1/UTF-8) ou
    // 0000 aligné (UTF-16 avec/sans BOM).
    match encoding {
        0 | 3 => {
            let end = frame[pos..].iter().position(|b| *b == 0)? + pos;
            pos = end + 1;
        }
        1 | 2 => {
            let mut i = pos;
            loop {
                if i + 1 >= frame.len() {
                    return None;
                }
                if frame[i] == 0 && frame[i + 1] == 0 {
                    pos = i + 2;
                    break;
                }
                i += 2;
            }
        }
        _ => return None,
    }
    CoverArt::from_bytes(frame.get(pos..)?.to_vec())
}

/// Bloc PICTURE (type 6) d'un FLAC : en-têtes de blocs
/// de métadonnées parcourus, seul le bloc image lu.
fn flac_cover(file: &mut std::fs::File, base: u64) -> Option<Arc<CoverArt>> {
    let mut pos = base + 4;
    for _ in 0..64 {
        let header = read_at(file, pos, 4)?;
        let last = header[0] & 0x80 != 0;
        let kind = header[0] & 0x7F;
        let len = (u32::from(header[1]) << 16)
            | (u32::from(header[2]) << 8)
            | u32::from(header[3]);
        let data_at = pos + 4;
        if kind == 6 && len > 0 && u64::from(len) <= MAX_COVER_BYTES as u64 + 4096 {
            let block = read_at(file, data_at, len as usize)?;
            if let Some(cover) = flac_picture_image(&block) {
                return Some(cover);
            }
        }
        // Certains encodeurs mettent la pochette en
        // base64 dans le commentaire Vorbis (bloc 4,
        // `METADATA_BLOCK_PICTURE`) au lieu du bloc 6.
        if kind == 4 && len > 0 && u64::from(len) <= (MAX_COVER_BYTES as u64) * 2 {
            let block = read_at(file, data_at, len as usize)?;
            if let Some(cover) = vorbis_picture_image(&block) {
                return Some(cover);
            }
        }
        if last || u64::from(len) > MAX_HEADER_BYTES {
            return None;
        }
        pos = data_at + u64::from(len);
        if pos > base + MAX_HEADER_BYTES {
            return None;
        }
    }
    None
}

/// Structure PICTURE FLAC (même que le bloc Vorbis) :
/// type, MIME, description, dimensions, puis image,
/// chaque champ préfixé de sa longueur BE 32 bits.
fn flac_picture_image(block: &[u8]) -> Option<Arc<CoverArt>> {
    let mut pos = 0usize;
    fn field<'a>(block: &'a [u8], pos: &mut usize) -> Option<&'a [u8]> {
        let len_bytes: [u8; 4] = block.get(*pos..*pos + 4)?.try_into().ok()?;
        let len = u32::from_be_bytes(len_bytes) as usize;
        *pos += 4;
        let data = block.get(*pos..pos.checked_add(len)?)?;
        *pos += len;
        Some(data)
    }
    pos += 4; // type d'image
    field(block, &mut pos)?; // MIME
    field(block, &mut pos)?; // description
    pos += 16; // largeur, hauteur, profondeur, couleurs
    let image = field(block, &mut pos)?;
    CoverArt::from_bytes(image.to_vec())
}

/// Pochette base64 d'un bloc commentaire Vorbis FLAC :
/// vendeur, nombre de commentaires, commentaires
/// `CLÉ=valeur` (longueurs petit-boutistes), bornés.
fn vorbis_picture_image(block: &[u8]) -> Option<Arc<CoverArt>> {
    fn field<'a>(block: &'a [u8], pos: &mut usize) -> Option<&'a [u8]> {
        let len_bytes: [u8; 4] = block.get(*pos..*pos + 4)?.try_into().ok()?;
        let len = u32::from_le_bytes(len_bytes) as usize;
        *pos += 4;
        let data = block.get(*pos..pos.checked_add(len)?)?;
        *pos += len;
        Some(data)
    }
    let mut pos = 0usize;
    field(block, &mut pos)?; // vendeur
    let count_bytes: [u8; 4] = block.get(pos..pos + 4)?.try_into().ok()?;
    pos += 4;
    let count = u32::from_le_bytes(count_bytes).min(1024);
    for _ in 0..count {
        let comment = field(block, &mut pos)?;
        if let Some(value) = comment.strip_prefix(b"METADATA_BLOCK_PICTURE=") {
            let decoded = base64_decode(value)?;
            if let Some(cover) = flac_picture_image(&decoded) {
                return Some(cover);
            }
        }
    }
    None
}

/// Base64 standard borné (bourrage `=` optionnel,
/// espaces ignorés) : `None` au moindre caractère
/// invalide, jamais de décodage deviné.
fn base64_decode(input: &[u8]) -> Option<Vec<u8>> {
    if input.len() > MAX_COVER_BYTES * 2 {
        return None;
    }
    let value = |b: u8| -> Option<u32> {
        match b {
            b'A'..=b'Z' => Some(u32::from(b - b'A')),
            b'a'..=b'z' => Some(u32::from(b - b'a') + 26),
            b'0'..=b'9' => Some(u32::from(b - b'0') + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut acc: u32 = 0;
    let mut bits = 0u32;
    for &b in input {
        if b == b'=' || b.is_ascii_whitespace() {
            continue;
        }
        acc = (acc << 6) | value(b)?;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            if out.len() > MAX_COVER_BYTES + 4096 {
                return None;
            }
        }
    }
    Some(out)
}

/// Atome `covr` MP4/M4A : parcours récursif borné des
/// atomes conteneurs (`moov/udta/meta/ilst/covr`),
/// `meta` a 4 octets de version/drapeaux. Seuls les
/// octets `data` de la pochette sont lus.
fn mp4_cover(file: &mut std::fs::File) -> Option<Arc<CoverArt>> {
    let file_len = file.metadata().ok()?.len();
    mp4_scan(file, 0, file_len, 0)
}

fn mp4_scan(
    file: &mut std::fs::File,
    start: u64,
    end: u64,
    depth: u32,
) -> Option<Arc<CoverArt>> {
    if depth > 8 {
        return None;
    }
    let mut pos = start;
    for _ in 0..1024 {
        if pos + 8 > end {
            return None;
        }
        let header = read_at(file, pos, 8)?;
        let size32 = u32::from_be_bytes(header[..4].try_into().ok()?);
        let kind: [u8; 4] = header[4..8].try_into().ok()?;
        let (size, header_len) = match size32 {
            1 => {
                let ext = read_at(file, pos + 8, 8)?;
                (u64::from_be_bytes(ext.try_into().ok()?), 16u64)
            }
            0 => (end - pos, 8u64), // jusqu'à la fin du parent
            n => (u64::from(n), 8u64),
        };
        if size < header_len || pos.checked_add(size)? > end {
            return None;
        }
        let data_at = pos + header_len;
        let data_len = size - header_len;
        match &kind {
            b"moov" | b"udta" | b"ilst" | b"covr" => {
                if let Some(cover) = mp4_scan(file, data_at, pos + size, depth + 1) {
                    return Some(cover);
                }
            }
            b"meta" if data_len >= 4 => {
                if let Some(cover) =
                    mp4_scan(file, data_at + 4, pos + size, depth + 1)
                {
                    return Some(cover);
                }
            }
            b"data" if depth >= 3 && data_len > 8 => {
                // `data` : type (4) + locale (4) + image.
                // Le type déclaré (13 JPEG, 14 PNG) est
                // ignoré : la signature réelle décide.
                if data_len - 8 <= MAX_COVER_BYTES as u64 {
                    let raw = read_at(file, data_at + 8, (data_len - 8) as usize)?;
                    if let Some(cover) = CoverArt::from_bytes(raw) {
                        return Some(cover);
                    }
                }
            }
            _ => {}
        }
        pos += size;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn jpeg() -> Vec<u8> {
        // SOI + SOF0 300x300 + EOI, en-tête minimal réel.
        let mut v = vec![0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x11, 0x08];
        v.extend_from_slice(&300u16.to_be_bytes());
        v.extend_from_slice(&300u16.to_be_bytes());
        v.extend_from_slice(&[0x42; 32]);
        v.extend_from_slice(&[0xFF, 0xD9]);
        v
    }

    fn png() -> Vec<u8> {
        let mut v = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        v.extend_from_slice(&13u32.to_be_bytes());
        v.extend_from_slice(b"IHDR");
        v.extend_from_slice(&300u32.to_be_bytes());
        v.extend_from_slice(&300u32.to_be_bytes());
        v.extend_from_slice(&[0x24; 32]);
        v
    }

    fn temp_file(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let path = std::env::temp_dir()
            .join(format!("pandia-cover-test-{}-{name}", std::process::id()));
        let mut f = std::fs::File::create(&path).unwrap();
        f.write_all(bytes).unwrap();
        path
    }

    fn id3v23_apic(image: &[u8], encoding: u8) -> Vec<u8> {
        let mut frame = vec![encoding];
        frame.extend_from_slice(b"image/jpeg\0");
        frame.push(3); // couverture avant
        match encoding {
            1 => frame.extend_from_slice(&[0xFF, 0xFE, b'a', 0, 0, 0]),
            _ => frame.extend_from_slice(b"desc\0"),
        }
        frame.extend_from_slice(image);
        let mut tag = Vec::new();
        tag.extend_from_slice(b"APIC");
        tag.extend_from_slice(&(frame.len() as u32).to_be_bytes());
        tag.extend_from_slice(&[0, 0]);
        tag.extend_from_slice(&frame);
        let size = tag.len() as u32;
        let mut out = Vec::new();
        out.extend_from_slice(b"ID3");
        out.extend_from_slice(&[3, 0, 0]);
        out.extend_from_slice(&[
            ((size >> 21) & 0x7F) as u8,
            ((size >> 14) & 0x7F) as u8,
            ((size >> 7) & 0x7F) as u8,
            (size & 0x7F) as u8,
        ]);
        out.extend_from_slice(&tag);
        out.extend_from_slice(&[0xFF, 0xFB]); // début audio factice
        out
    }

    #[test]
    fn mp3_apic_extrait_et_mime_reel() {
        for encoding in [0u8, 1, 3] {
            let path = temp_file(&format!("apic{encoding}.mp3"), &id3v23_apic(&jpeg(), encoding));
            let cover = extract_cover(&path).expect("pochette APIC");
            assert_eq!(cover.mime, "image/jpeg");
            assert_eq!(cover.bytes, jpeg());
            let _ = std::fs::remove_file(path);
        }
        // MIME du tag mensonger : la signature PNG gagne.
        let path = temp_file("apic-png.mp3", &id3v23_apic(&png(), 3));
        assert_eq!(extract_cover(&path).unwrap().mime, "image/png");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn flac_picture_extrait() {
        let image = png();
        let mut block = Vec::new();
        block.extend_from_slice(&3u32.to_be_bytes());
        block.extend_from_slice(&(b"image/png".len() as u32).to_be_bytes());
        block.extend_from_slice(b"image/png");
        block.extend_from_slice(&0u32.to_be_bytes());
        block.extend_from_slice(&[0u8; 16]);
        block.extend_from_slice(&(image.len() as u32).to_be_bytes());
        block.extend_from_slice(&image);
        let mut out = Vec::new();
        out.extend_from_slice(b"fLaC");
        // Bloc STREAMINFO factice (type 0, 34 octets).
        out.push(0x00);
        out.extend_from_slice(&[0, 0, 34]);
        out.extend_from_slice(&[0u8; 34]);
        // Bloc PICTURE dernier (type 6).
        out.push(0x86);
        let len = block.len() as u32;
        out.extend_from_slice(&[(len >> 16) as u8, (len >> 8) as u8, len as u8]);
        out.extend_from_slice(&block);
        let path = temp_file("cover.flac", &out);
        let cover = extract_cover(&path).expect("pochette FLAC");
        assert_eq!(cover.bytes, image);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn flac_vorbis_picture_base64_extrait() {
        // Bloc PICTURE encodé base64 dans le commentaire
        // Vorbis (bloc 4), sans bloc 6.
        let image = jpeg();
        let mut picture = Vec::new();
        picture.extend_from_slice(&3u32.to_be_bytes());
        picture.extend_from_slice(&10u32.to_be_bytes());
        picture.extend_from_slice(b"image/jpeg");
        picture.extend_from_slice(&0u32.to_be_bytes());
        picture.extend_from_slice(&[0u8; 16]);
        picture.extend_from_slice(&(image.len() as u32).to_be_bytes());
        picture.extend_from_slice(&image);
        // Base64 de test (encodeur minimal).
        let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut b64 = Vec::new();
        for chunk in picture.chunks(3) {
            let n = chunk.iter().fold(0u32, |a, b| (a << 8) | u32::from(*b))
                << (8 * (3 - chunk.len()));
            for i in 0..4 {
                if i <= chunk.len() {
                    b64.push(alphabet[((n >> (18 - 6 * i)) & 63) as usize]);
                } else {
                    b64.push(b'=');
                }
            }
        }
        let mut comment = b"METADATA_BLOCK_PICTURE=".to_vec();
        comment.extend_from_slice(&b64);
        let mut block = Vec::new();
        block.extend_from_slice(&6u32.to_le_bytes());
        block.extend_from_slice(b"vendor");
        block.extend_from_slice(&1u32.to_le_bytes());
        block.extend_from_slice(&(comment.len() as u32).to_le_bytes());
        block.extend_from_slice(&comment);
        let mut out = Vec::new();
        out.extend_from_slice(b"fLaC");
        out.push(0x84);
        let len = block.len() as u32;
        out.extend_from_slice(&[(len >> 16) as u8, (len >> 8) as u8, len as u8]);
        out.extend_from_slice(&block);
        let path = temp_file("vorbis.flac", &out);
        assert_eq!(extract_cover(&path).unwrap().bytes, image);
        let _ = std::fs::remove_file(path);
        // Base64 invalide : None, pas de panique.
        assert!(base64_decode(b"!!!pas-base64!!!").is_none());
    }

    fn atom(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&((payload.len() + 8) as u32).to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(payload);
        out
    }

    #[test]
    fn m4a_covr_extrait_moov_en_fin() {
        let image = jpeg();
        let mut data_payload = Vec::new();
        data_payload.extend_from_slice(&13u32.to_be_bytes());
        data_payload.extend_from_slice(&0u32.to_be_bytes());
        data_payload.extend_from_slice(&image);
        let covr = atom(b"covr", &atom(b"data", &data_payload));
        let ilst = atom(b"ilst", &covr);
        let mut meta_payload = vec![0u8; 4];
        meta_payload.extend_from_slice(&ilst);
        let meta = atom(b"meta", &meta_payload);
        let udta = atom(b"udta", &meta);
        let moov = atom(b"moov", &udta);
        let mut out = atom(b"ftyp", b"M4A \0\0\0\0M4A ");
        // Gros `mdat` avant `moov` : pas de lecture du
        // fichier entier, saut par en-têtes.
        out.extend_from_slice(&atom(b"mdat", &[0u8; 4096]));
        out.extend_from_slice(&moov);
        let path = temp_file("cover.m4a", &out);
        let cover = extract_cover(&path).expect("pochette covr");
        assert_eq!(cover.bytes, image);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn absente_invalide_ou_hostile_aucune_image_inventee() {
        // Sans pochette, format inconnu, fichier absent.
        let path = temp_file("sans.mp3", &[0xFF, 0xFB, 0x90, 0x00]);
        assert!(extract_cover(&path).is_none());
        let _ = std::fs::remove_file(path);
        assert!(extract_cover(Path::new("/definitivement/absent.mp3")).is_none());
        // APIC avec des octets non-image : refusé.
        let path = temp_file("faux.mp3", &id3v23_apic(b"pas une image du tout......", 3));
        assert!(extract_cover(&path).is_none());
        let _ = std::fs::remove_file(path);
        // Tag tronqué / tailles absurdes : None, pas de panique.
        let path = temp_file("tronque.mp3", b"ID3\x04\x00\x00\x7f\x7f\x7f\x7fAPIC");
        assert!(extract_cover(&path).is_none());
        let _ = std::fs::remove_file(path);
        let path = temp_file("flac-tronque.flac", b"fLaC\x86\xff\xff\xff");
        assert!(extract_cover(&path).is_none());
        let _ = std::fs::remove_file(path);
        // Dimensions géantes refusées malgré petit poids.
        let mut giant = png();
        giant[16..20].copy_from_slice(&60000u32.to_be_bytes());
        assert!(CoverArt::from_bytes(giant).is_none());
        // Image trop grosse refusée.
        let mut huge = jpeg();
        huge.resize(MAX_COVER_BYTES + 1, 0x42);
        assert!(CoverArt::from_bytes(huge).is_none());
    }

    #[test]
    fn empreinte_stable_et_distincte() {
        let a = CoverArt::from_bytes(jpeg()).unwrap();
        let b = CoverArt::from_bytes(jpeg()).unwrap();
        let c = CoverArt::from_bytes(png()).unwrap();
        assert_eq!(a.id, b.id);
        assert_ne!(a.id, c.id);
    }
}
