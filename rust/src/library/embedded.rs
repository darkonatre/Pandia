//! Affiche/pochette intégrée au fichier : attachment MKV (EBML),
//! `covr` MP4/M4A, APIC ID3 (MP3) ou bloc PICTURE FLAC, extraite
//! dans le cache affiches. Parseurs maison bornés, aucune
//! dépendance. Déplacé depuis `library.rs` en 0.4.4.

use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use super::{modified_nanos, path_key, write_atomically, POSTER_EXTENSIONS};

const MAX_EMBEDDED_POSTER: u64 = 8 * 1024 * 1024;

fn embedded_image_extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

/// Affiche/pochette intégrée au fichier, extraite dans le cache
/// affiches. Parseurs maison bornés :
/// on saute les gros éléments par seek, on ne lit que l'image
/// retenue (8 Mo max, magic bytes vérifiés). Aucune dépendance.
pub fn embedded_poster(video: &Path, cache_dir: Option<&Path>) -> Option<PathBuf> {
    let cache_dir = cache_dir?;
    let metadata = std::fs::metadata(video).ok()?;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    path_key(&video.to_string_lossy()).hash(&mut hasher);
    metadata.len().hash(&mut hasher);
    modified_nanos(&metadata).hash(&mut hasher);
    let key = format!("{:016x}-embedded", hasher.finish());
    for ext in POSTER_EXTENSIONS {
        let cached = cache_dir.join(format!("{key}.{ext}"));
        if cached.is_file() {
            if std::fs::metadata(&cached).map(|m| m.len()).unwrap_or(0) > 0 {
                return Some(cached);
            }
            let _ = std::fs::remove_file(&cached);
        }
    }
    // Cache négatif : ne pas reparser à chaque scan un film sans affiche.
    let none_marker = cache_dir.join(format!("{key}.none"));
    if none_marker.is_file() {
        return None;
    }
    let ext = video
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let found = match ext.as_str() {
        "mkv" | "webm" => mkv_attachment_poster(video),
        "mp4" | "m4v" | "mov" | "m4a" | "alac" => mp4_covr_poster(video),
        "mp3" => id3_apic_poster(video),
        "flac" => flac_picture_poster(video),
        _ => return None,
    };
    let bytes = found.and_then(|bytes| {
        embedded_image_extension(&bytes).map(|image_ext| (bytes, image_ext))
    });
    let Some((bytes, image_ext)) = bytes else {
        // Pas d'affiche, ou attachment qui n'est pas une image
        // reconnue : cache négatif dans les deux cas.
        if std::fs::create_dir_all(cache_dir).is_ok() {
            let _ = write_atomically(&none_marker, b"");
        }
        return None;
    };
    std::fs::create_dir_all(cache_dir).ok()?;
    let cached = cache_dir.join(format!("{key}.{image_ext}"));
    write_atomically(&cached, &bytes).then_some(cached)
}

// -- EBML minimal (Matroska) --
struct EbmlReader {
    file: std::fs::File,
    len: u64,
}

impl EbmlReader {
    fn read_exact_at(&mut self, offset: u64, buf: &mut [u8]) -> Option<()> {
        use std::io::{Read, Seek, SeekFrom};
        if offset.checked_add(buf.len() as u64)? > self.len {
            return None;
        }
        self.file.seek(SeekFrom::Start(offset)).ok()?;
        self.file.read_exact(buf).ok()
    }

    /// En-tête d'élément à `offset` : (id, taille données, début données).
    /// Taille inconnue (tous bits à 1) = jusqu'à la fin du parent.
    fn element(&mut self, offset: u64, parent_end: u64) -> Option<(u32, u64, u64)> {
        let parent_end = parent_end.min(self.len);
        if offset >= parent_end {
            return None;
        }
        let mut first = [0u8; 1];
        self.read_exact_at(offset, &mut first)?;
        let id_len = first[0].leading_zeros() as usize + 1;
        if id_len > 4 {
            return None;
        }
        let mut id_bytes = [0u8; 4];
        self.read_exact_at(offset, &mut id_bytes[..id_len])?;
        let mut id: u32 = 0;
        for b in &id_bytes[..id_len] {
            id = (id << 8) | *b as u32;
        }
        let size_offset = offset.checked_add(id_len as u64)?;
        let mut size_first = [0u8; 1];
        self.read_exact_at(size_offset, &mut size_first)?;
        let size_len = size_first[0].leading_zeros() as usize + 1;
        if size_len > 8 {
            return None;
        }
        let mut size_bytes = [0u8; 8];
        self.read_exact_at(size_offset, &mut size_bytes[..size_len])?;
        // Retirer le bit marqueur du premier octet.
        size_bytes[0] &= 0xFF >> size_len;
        let mut size: u64 = 0;
        for b in &size_bytes[..size_len] {
            size = (size << 8) | *b as u64;
        }
        let data_start = size_offset.checked_add(size_len as u64)?;
        if data_start > parent_end {
            return None;
        }
        let unknown = size == (1u64 << (7 * size_len)) - 1;
        let size = if unknown {
            parent_end - data_start
        } else {
            size
        };
        // Borne parent stricte : un enfant qui dépasse son parent
        // est incohérent, même s'il reste dans le fichier.
        if data_start.checked_add(size)? > parent_end {
            return None;
        }
        Some((id, size, data_start))
    }

    fn read_string(&mut self, offset: u64, size: u64) -> Option<String> {
        if size > 4096 {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        self.read_exact_at(offset, &mut buf)?;
        Some(String::from_utf8_lossy(&buf).trim_end_matches('\0').to_string())
    }
}

fn mkv_attachment_poster(video: &Path) -> Option<Vec<u8>> {
    const SEGMENT: u32 = 0x1853_8067;
    const ATTACHMENTS: u32 = 0x1941_A469;
    const ATTACHED_FILE: u32 = 0x61A7;
    const FILE_NAME: u32 = 0x466E;
    const FILE_MIME: u32 = 0x4660;
    const FILE_DATA: u32 = 0x465C;
    let file = std::fs::File::open(video).ok()?;
    let len = file.metadata().ok()?.len();
    let mut reader = EbmlReader { file, len };
    // Trouver le Segment (après l'en-tête EBML).
    let mut offset = 0u64;
    let (segment_start, segment_end) = loop {
        let (id, size, data) = reader.element(offset, len)?;
        if id == SEGMENT {
            break (data, data + size);
        }
        offset = data.checked_add(size)?;
        if offset >= len || offset > 1024 * 1024 {
            return None;
        }
    };
    // Enfants directs du Segment : sauter Cluster et le reste par seek.
    let mut offset = segment_start;
    let mut best: Option<(u32, u64, u64)> = None; // (priorité, début, taille)
    while offset < segment_end {
        // Élément incohérent : on garde ce qui a déjà été trouvé
        // plutôt que d'abandonner toute la recherche.
        let Some((id, size, data)) = reader.element(offset, segment_end) else {
            break;
        };
        if id == ATTACHMENTS {
            let attachments_end = data + size;
            let mut child = data;
            while child < attachments_end {
                let Some((cid, csize, cdata)) = reader.element(child, attachments_end)
                else {
                    break;
                };
                if cid == ATTACHED_FILE {
                    let file_end = cdata + csize;
                    let mut inner = cdata;
                    let (mut name, mut mime, mut payload) = (String::new(), String::new(), None);
                    while inner < file_end {
                        let Some((iid, isize, idata)) = reader.element(inner, file_end)
                        else {
                            break;
                        };
                        match iid {
                            FILE_NAME => name = reader.read_string(idata, isize).unwrap_or_default(),
                            FILE_MIME => mime = reader.read_string(idata, isize).unwrap_or_default(),
                            FILE_DATA => payload = Some((idata, isize)),
                            _ => {}
                        }
                        inner = idata + isize;
                    }
                    if let Some((start, payload_size)) = payload {
                        let lower = name.to_lowercase();
                        let is_image = mime.starts_with("image/")
                            || [".jpg", ".jpeg", ".png", ".webp"]
                                .iter()
                                .any(|e| lower.ends_with(e));
                        if is_image && payload_size <= MAX_EMBEDDED_POSTER {
                            let priority = if lower.starts_with("cover.") || lower == "cover" {
                                100
                            } else if lower.contains("cover") || lower.contains("poster") {
                                80
                            } else if lower.contains("folder") {
                                60
                            } else {
                                10
                            };
                            if best.is_none_or(|(p, _, _)| priority > p) {
                                best = Some((priority, start, payload_size));
                            }
                        }
                    }
                }
                child = cdata + csize;
            }
            break;
        }
        offset = data + size;
    }
    let (_, start, size) = best?;
    let mut bytes = vec![0u8; size as usize];
    reader.read_exact_at(start, &mut bytes)?;
    Some(bytes)
}

// -- MP4 covr minimal --
fn mp4_covr_poster(video: &Path) -> Option<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(video).ok()?;
    let len = file.metadata().ok()?.len();
    // Parcours récursif borné des boîtes conteneurs jusqu'à covr/data.
    fn find(
        file: &mut std::fs::File,
        start: u64,
        end: u64,
        depth: usize,
    ) -> Option<(u64, u64)> {
        use std::io::{Read, Seek, SeekFrom};
        if depth > 8 {
            return None;
        }
        let mut offset = start;
        while offset + 8 <= end {
            file.seek(SeekFrom::Start(offset)).ok()?;
            let mut header = [0u8; 8];
            file.read_exact(&mut header).ok()?;
            let mut size = u32::from_be_bytes(header[0..4].try_into().ok()?) as u64;
            let kind = &header[4..8];
            let mut data = offset + 8;
            if size == 1 {
                let mut large = [0u8; 8];
                file.read_exact(&mut large).ok()?;
                size = u64::from_be_bytes(large);
                data += 8;
            } else if size == 0 {
                size = end - offset;
            }
            if size < 8 || data > end {
                return None;
            }
            let Some(box_end) = offset.checked_add(size).filter(|end_of_box| *end_of_box <= end)
            else {
                return None;
            };
            match kind {
                b"moov" | b"udta" | b"ilst" => {
                    if let Some(found) = find(file, data, box_end, depth + 1) {
                        return Some(found);
                    }
                }
                b"meta" => {
                    // meta : 4 octets version/flags avant les enfants.
                    if let Some(found) = find(file, data + 4, box_end, depth + 1) {
                        return Some(found);
                    }
                }
                b"covr" => {
                    // Enfant data : 8 octets type + 4 locale, puis image.
                    let mut inner = data;
                    while inner + 8 <= box_end {
                        file.seek(SeekFrom::Start(inner)).ok()?;
                        let mut inner_header = [0u8; 8];
                        file.read_exact(&mut inner_header).ok()?;
                        let inner_size =
                            u32::from_be_bytes(inner_header[0..4].try_into().ok()?) as u64;
                        if inner_size < 16 || inner + inner_size > box_end {
                            break;
                        }
                        if &inner_header[4..8] == b"data" {
                            return Some((inner + 16, inner_size - 16));
                        }
                        inner += inner_size;
                    }
                }
                _ => {}
            }
            offset = box_end;
        }
        None
    }
    let (start, size) = find(&mut file, 0, len, 0)?;
    if size > MAX_EMBEDDED_POSTER {
        return None;
    }
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut bytes = vec![0u8; size as usize];
    file.read_exact(&mut bytes).ok()?;
    Some(bytes)
}

// -- Pochette musique : ID3 APIC (MP3) et PICTURE (FLAC) --
// Même borne que les affiches : on ne lit que l'image retenue
// (8 Mo max), les autres cadres/blocs sont sautés par seek.

fn read_at(file: &mut std::fs::File, offset: u64, buf: &mut [u8]) -> Option<()> {
    use std::io::{Read, Seek, SeekFrom};
    file.seek(SeekFrom::Start(offset)).ok()?;
    file.read_exact(buf).ok()
}

/// Image dans un payload APIC : encodage, MIME terminé par zéro,
/// type d'image, description terminée selon l'encodage, image.
fn apic_image(payload: &[u8]) -> Option<Vec<u8>> {
    let encoding = *payload.first()?;
    let mime_end = payload.iter().skip(1).position(|b| *b == 0)? + 1;
    let mut pos = mime_end + 2; // zéro MIME + type d'image
    if pos > payload.len() {
        return None;
    }
    if encoding == 1 || encoding == 2 {
        // UTF-16 : terminateur double zéro aligné sur 2 octets.
        while pos + 1 < payload.len() && !(payload[pos] == 0 && payload[pos + 1] == 0) {
            pos += 2;
        }
        pos += 2;
    } else {
        pos += payload[pos..].iter().position(|b| *b == 0)? + 1;
    }
    let image = payload.get(pos..)?;
    (!image.is_empty() && image.len() as u64 <= MAX_EMBEDDED_POSTER)
        .then(|| image.to_vec())
}

fn id3_apic_poster(path: &Path) -> Option<Vec<u8>> {
    let mut file = std::fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let mut header = [0u8; 10];
    read_at(&mut file, 0, &mut header)?;
    if &header[0..3] != b"ID3" || !(2..=4).contains(&header[3]) {
        return None;
    }
    let tag_size = ((header[6] as u64 & 0x7F) << 21)
        | ((header[7] as u64 & 0x7F) << 14)
        | ((header[8] as u64 & 0x7F) << 7)
        | (header[9] as u64 & 0x7F);
    // Tag absurde ou tronqué : rien, sans lire le fichier entier.
    if tag_size > 64 * 1024 * 1024 || 10 + tag_size > len {
        return None;
    }
    let tag_end = 10 + tag_size;
    let mut offset = 10u64;
    // En-tête étendu v2.3/v2.4 : le sauter proprement.
    if header[5] & 0x40 != 0 && header[3] >= 3 {
        let mut ext = [0u8; 4];
        read_at(&mut file, offset, &mut ext)?;
        let ext_size = if header[3] == 4 {
            ((ext[0] as u64 & 0x7F) << 21)
                | ((ext[1] as u64 & 0x7F) << 14)
                | ((ext[2] as u64 & 0x7F) << 7)
                | (ext[3] as u64 & 0x7F)
        } else {
            u32::from_be_bytes(ext) as u64 + 4
        };
        offset = offset.checked_add(ext_size)?;
    }
    for _ in 0..256 {
        let (id_len, head_len) = if header[3] == 2 { (3usize, 6u64) } else { (4, 10) };
        if offset + head_len > tag_end {
            return None;
        }
        let mut frame = [0u8; 10];
        read_at(&mut file, offset, &mut frame[..head_len as usize])?;
        if frame[0] == 0 {
            return None; // padding
        }
        let size = if header[3] == 2 {
            ((frame[3] as u64) << 16) | ((frame[4] as u64) << 8) | frame[5] as u64
        } else if header[3] == 4 {
            ((frame[4] as u64 & 0x7F) << 21)
                | ((frame[5] as u64 & 0x7F) << 14)
                | ((frame[6] as u64 & 0x7F) << 7)
                | (frame[7] as u64 & 0x7F)
        } else {
            u32::from_be_bytes(frame[4..8].try_into().ok()?) as u64
        };
        let data = offset + head_len;
        if data.checked_add(size)? > tag_end {
            return None;
        }
        let is_apic = if header[3] == 2 {
            &frame[0..id_len] == b"PIC"
        } else {
            &frame[0..id_len] == b"APIC"
        };
        if is_apic && size <= MAX_EMBEDDED_POSTER + 4096 {
            let mut payload = vec![0u8; size as usize];
            read_at(&mut file, data, &mut payload)?;
            // PIC v2.2 : format 3 lettres au lieu du MIME.
            if header[3] == 2 && payload.len() > 5 {
                let mut normalized = vec![payload[0]];
                normalized.extend_from_slice(b"image/jpeg\0");
                normalized.extend_from_slice(&payload[5..]);
                return apic_image(&normalized);
            }
            return apic_image(&payload);
        }
        offset = data + size;
    }
    None
}

fn flac_picture_poster(path: &Path) -> Option<Vec<u8>> {
    let mut file = std::fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let mut magic = [0u8; 4];
    read_at(&mut file, 0, &mut magic)?;
    if &magic != b"fLaC" {
        return None;
    }
    let mut offset = 4u64;
    for _ in 0..64 {
        if offset + 4 > len || offset > 64 * 1024 * 1024 {
            return None;
        }
        let mut head = [0u8; 4];
        read_at(&mut file, offset, &mut head)?;
        let last = head[0] & 0x80 != 0;
        let kind = head[0] & 0x7F;
        let size = ((head[1] as u64) << 16) | ((head[2] as u64) << 8) | head[3] as u64;
        let data = offset + 4;
        if data.checked_add(size)? > len {
            return None;
        }
        if kind == 6 && size <= MAX_EMBEDDED_POSTER + 4096 {
            let mut payload = vec![0u8; size as usize];
            read_at(&mut file, data, &mut payload)?;
            // PICTURE : type, MIME, description, géométrie, image.
            let mut pos = 4usize;
            for _ in 0..2 {
                let field_len = u32::from_be_bytes(
                    payload.get(pos..pos + 4)?.try_into().ok()?,
                ) as usize;
                pos = pos.checked_add(4 + field_len)?;
            }
            pos = pos.checked_add(16)?; // largeur/hauteur/profondeur/couleurs
            let image_len = u32::from_be_bytes(
                payload.get(pos..pos + 4)?.try_into().ok()?,
            ) as usize;
            let image = payload.get(pos + 4..pos + 4 + image_len)?;
            return (!image.is_empty() && image.len() as u64 <= MAX_EMBEDDED_POSTER)
                .then(|| image.to_vec());
        }
        if last {
            return None;
        }
        offset = data + size;
    }
    None
}
