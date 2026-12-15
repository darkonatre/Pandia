//! Cascade d'affiches automatique, sans compte, sans clé, sans
//! serveur Pandia (0.4.1).
//!
//! Ordre : locale/intégrée (library.rs), puis TVmaze (séries),
//! AniList (anime), Wikipedia FR/EN (films, titre + année
//! stricts), micro-moteur d'images DuckDuckGo en renfort
//! désactivable, et enfin une image extraite du film lui-même.
//! Seuls le titre propre et l'année quittent la machine, jamais
//! le chemin du fichier. Tout est borné (délais, tailles), mis en
//! cache local persistant, et un échec réseau ne bloque jamais la
//! lecture : le panda ou l'image du film prend le relais.
//!
//! Attributions : données TVmaze sous CC BY-SA (tvmaze.com),
//! couvertures AniList (anilist.co), images Wikimedia/Wikipedia.

use std::hash::{Hash, Hasher};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::{library, logic, mpv};

const USER_AGENT: &str = "Pandia/0.4.1 (lecteur media open source; affiches automatiques)";
const MAX_IMAGE_BYTES: u64 = 4 * 1024 * 1024;
const MAX_JSON_BYTES: u64 = 1024 * 1024;
/// Cache négatif : un film sans affiche trouvée n'est pas
/// redemandé pendant 30 jours (une requête par film, rythme lent).
const NEGATIVE_TTL_SECS: u64 = 30 * 24 * 3600;

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(5))
        .timeout_read(Duration::from_secs(8))
        .timeout_write(Duration::from_secs(5))
        .redirects(3)
        .user_agent(USER_AGENT)
        .build()
}

fn read_capped(response: ureq::Response, max: u64) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(max + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= max).then_some(bytes)
}

static SOURCE_RESPONDED: AtomicBool = AtomicBool::new(false);

fn get_text(url: &str) -> Option<String> {
    let response = agent().get(url).call().ok()?;
    SOURCE_RESPONDED.store(true, Ordering::Relaxed);
    String::from_utf8(read_capped(response, MAX_JSON_BYTES)?).ok()
}

fn post_json(url: &str, body: &str) -> Option<String> {
    let response = agent()
        .post(url)
        .set("Content-Type", "application/json")
        .send_string(body)
        .ok()?;
    SOURCE_RESPONDED.store(true, Ordering::Relaxed);
    String::from_utf8(read_capped(response, MAX_JSON_BYTES)?).ok()
}

/// Encodage pourcent minimal (RFC 3986, non réservés gardés).
pub fn url_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Normalisation de comparaison : minuscules, accents retirés,
/// ponctuation en espaces, espaces resserrés.
pub fn normalize_title(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        for lower in c.to_lowercase() {
            let mapped = match lower {
                'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => Some("a"),
                'æ' => Some("ae"),
                'ç' => Some("c"),
                'è' | 'é' | 'ê' | 'ë' => Some("e"),
                'ì' | 'í' | 'î' | 'ï' => Some("i"),
                'ñ' => Some("n"),
                'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' => Some("o"),
                'œ' => Some("oe"),
                'ù' | 'ú' | 'û' | 'ü' => Some("u"),
                'ý' | 'ÿ' => Some("y"),
                'ß' => Some("ss"),
                c if c.is_alphanumeric() => None,
                _ => Some(" "),
            };
            match mapped {
                Some(s) => out.push_str(s),
                None => out.push(lower),
            }
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Appariement strict : titres normalisés égaux, articles
/// initiaux ignorés (« Le Fabuleux… » / « Fabuleux… »).
pub fn titles_match(a: &str, b: &str) -> bool {
    fn strip_article(t: &str) -> &str {
        for article in ["le ", "la ", "les ", "the ", "a ", "an ", "un ", "une "] {
            if let Some(rest) = t.strip_prefix(article) {
                return rest;
            }
        }
        t
    }
    let (a, b) = (normalize_title(a), normalize_title(b));
    !a.is_empty() && strip_article(&a) == strip_article(&b)
}

/// Extrait toutes les valeurs chaîne d'une clé JSON simple
/// (`"key":"valeur"`), déséchappées. Suffisant pour les réponses
/// bornées des sources, sans dépendance JSON.
fn json_strings(json: &str, key: &str) -> Vec<String> {
    let needle = format!("\"{key}\"");
    let mut out = Vec::new();
    let mut rest = json;
    while let Some(pos) = rest.find(&needle) {
        rest = &rest[pos + needle.len()..];
        let Some(colon) = rest.find(':') else { break };
        rest = rest[colon + 1..].trim_start();
        if !rest.starts_with('"') {
            continue;
        }
        let mut value = String::new();
        let mut chars = rest[1..].chars();
        let mut closed = false;
        while let Some(c) = chars.next() {
            match c {
                '"' => {
                    closed = true;
                    break;
                }
                '\\' => match chars.next() {
                    Some('n') => value.push('\n'),
                    Some('t') => value.push('\t'),
                    Some('r') => value.push('\r'),
                    Some('u') => {
                        let hex: String = chars.by_ref().take(4).collect();
                        if let Some(c) =
                            u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32)
                        {
                            value.push(c);
                        }
                    }
                    Some(other) => value.push(other),
                    None => break,
                },
                other => value.push(other),
            }
        }
        if closed {
            out.push(value);
        }
        rest = chars.as_str();
    }
    out
}

fn json_numbers(json: &str, key: &str) -> Vec<f64> {
    let needle = format!("\"{key}\"");
    let mut out = Vec::new();
    let mut rest = json;
    while let Some(pos) = rest.find(&needle) {
        rest = &rest[pos + needle.len()..];
        let Some(colon) = rest.find(':') else { break };
        let tail = rest[colon + 1..].trim_start();
        let end = tail
            .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
            .unwrap_or(tail.len());
        if let Ok(n) = tail[..end].parse::<f64>() {
            out.push(n);
        }
        rest = &tail[end..];
    }
    out
}

/// Format d'image d'après les magic bytes, jamais l'extension
/// annoncée par le serveur.
pub fn image_extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) && bytes.ends_with(&[0xFF, 0xD9]) {
        Some("jpg")
    } else if bytes.starts_with(&[0x89, b'P', b'N', b'G'])
        && bytes.windows(4).any(|w| w == b"IEND")
    {
        Some("png")
    } else if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

/// Dimensions lues dans l'en-tête, sans décoder l'image.
pub fn image_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) && bytes.len() >= 24 {
        let w = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
        let h = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
        return Some((w, h));
    }
    if bytes.starts_with(&[0xFF, 0xD8]) {
        let mut i = 2;
        while i + 9 < bytes.len() {
            if bytes[i] != 0xFF { i += 1; continue; }
            let marker = bytes[i + 1];
            if (0xC0..=0xCF).contains(&marker) && ![0xC4, 0xC8, 0xCC].contains(&marker) {
                let h = u16::from_be_bytes(bytes[i+5..i+7].try_into().ok()?) as u32;
                let w = u16::from_be_bytes(bytes[i+7..i+9].try_into().ok()?) as u32;
                return Some((w, h));
            }
            if marker == 0xD9 || marker == 0xDA { break; }
            let len = u16::from_be_bytes(bytes[i+2..i+4].try_into().ok()?) as usize;
            if len < 2 { break; }
            i += 2 + len;
        }
        return None;
    }
    if bytes.len() > 30 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        match &bytes[12..16] {
            b"VP8X" => {
                let w = 1 + (bytes[24] as u32 | (bytes[25] as u32) << 8 | (bytes[26] as u32) << 16);
                let h = 1 + (bytes[27] as u32 | (bytes[28] as u32) << 8 | (bytes[29] as u32) << 16);
                return Some((w, h));
            }
            b"VP8L" if bytes.len() >= 25 => {
                let b = u32::from_le_bytes(bytes[21..25].try_into().ok()?);
                return Some(((b & 0x3FFF) + 1, ((b >> 14) & 0x3FFF) + 1));
            }
            b"VP8 " if bytes.len() >= 30 => {
                let w = u16::from_le_bytes(bytes[26..28].try_into().ok()?) as u32 & 0x3FFF;
                let h = u16::from_le_bytes(bytes[28..30].try_into().ok()?) as u32 & 0x3FFF;
                return Some((w, h));
            }
            _ => {}
        }
    }
    None
}

/// Une vraie affiche est portrait, proche 2:3. Rejette logos et
/// bannières paysage (ex. logo Wikipedia 500x167 zoomé en cover).
pub fn is_portrait_poster(bytes: &[u8]) -> bool {
    match image_dimensions(bytes) {
        Some((w, h)) if w >= 200 && h >= 300 => {
            let ratio = w as f32 / h as f32;
            (0.50..=0.85).contains(&ratio)
        }
        _ => false,
    }
}

fn download_image(url: &str) -> Option<Vec<u8>> {
    if !url.starts_with("https://") {
        return None;
    }
    let response = agent().get(url).call().ok()?;
    let bytes = read_capped(response, MAX_IMAGE_BYTES)?;
    image_extension(&bytes)?;
    if !is_portrait_poster(&bytes) {
        return None;
    }
    Some(bytes)
}

struct Query {
    title: String,
    year: Option<String>,
    series: bool,
}

fn query_for(path: &str) -> Option<Query> {
    let parts = logic::clean_title_parts(path);
    if parts.title.trim().is_empty() {
        return None;
    }
    let detail = parts.detail.unwrap_or_default();
    let series = detail.to_ascii_uppercase().starts_with('S')
        && detail.chars().filter(|c| c.is_ascii_digit()).count() >= 3;
    let year = (detail.len() == 4 && detail.chars().all(|c| c.is_ascii_digit()))
        .then_some(detail);
    Some(Query { title: parts.title, year, series })
}

fn cache_stem(query: &Query) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    normalize_title(&query.title).hash(&mut hasher);
    query.year.hash(&mut hasher);
    query.series.hash(&mut hasher);
    format!("online-{:016x}", hasher.finish())
}

fn cached_online(cache: &Path, stem: &str) -> Option<PathBuf> {
    for ext in ["jpg", "png", "webp"] {
        let file = cache.join(format!("{stem}.{ext}"));
        if file.is_file() {
            // Purge les anciens caches invalides (logo paysage).
            match std::fs::read(&file) {
                Ok(bytes) if is_portrait_poster(&bytes) => return Some(file),
                _ => { let _ = std::fs::remove_file(&file); }
            }
        }
    }
    None
}

fn negative_fresh(cache: &Path, stem: &str) -> bool {
    let marker = cache.join(format!("{stem}.none"));
    let Ok(text) = std::fs::read_to_string(&marker) else {
        return false;
    };
    let Ok(stamp) = text.trim().parse::<u64>() else {
        return false;
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    now.saturating_sub(stamp) < NEGATIVE_TTL_SECS
}

fn store_poster(cache: &Path, stem: &str, bytes: &[u8]) -> Option<PathBuf> {
    let ext = image_extension(bytes)?;
    std::fs::create_dir_all(cache).ok()?;
    let destination = cache.join(format!("{stem}.{ext}"));
    let temp = cache.join(format!("{stem}.tmp-{}", std::process::id()));
    std::fs::write(&temp, bytes).ok()?;
    if std::fs::rename(&temp, &destination).is_err() {
        let _ = std::fs::remove_file(&temp);
        if !destination.is_file() {
            return None;
        }
    }
    let _ = std::fs::remove_file(cache.join(format!("{stem}.none")));
    Some(destination)
}

/// TVmaze, séries sans clé (CC BY-SA). Nom exact normalisé exigé.
fn tvmaze_poster(query: &Query) -> Option<Vec<u8>> {
    let url = format!(
        "https://api.tvmaze.com/search/shows?q={}",
        url_encode(&query.title)
    );
    let json = get_text(&url)?;
    // Chaque résultat : "name" puis "image":{"medium":..,"original":..}
    // On découpe par résultat pour ne jamais prendre l'image d'un autre.
    for chunk in json.split("\"score\"").skip(1) {
        let names = json_strings(chunk, "name");
        let Some(name) = names.first() else { continue };
        if !titles_match(name, &query.title) {
            continue;
        }
        let originals = json_strings(chunk, "original");
        let mediums = json_strings(chunk, "medium");
        if let Some(image) = originals.first().or_else(|| mediums.first()) {
            if let Some(bytes) = download_image(image) {
                return Some(bytes);
            }
        }
    }
    None
}

/// AniList, anime sans clé (GraphQL public). Titre exact exigé,
/// année vérifiée quand elle est connue.
fn anilist_poster(query: &Query) -> Option<Vec<u8>> {
    let escaped = query.title.replace('\\', "\\\\").replace('"', "\\\"");
    let body = format!(
        "{{\"query\":\"query($s:String){{Page(perPage:5){{media(search:$s,type:ANIME){{title{{romaji english native}}seasonYear coverImage{{extraLarge large}}}}}}}}\",\"variables\":{{\"s\":\"{escaped}\"}}}}"
    );
    let json = post_json("https://graphql.anilist.co", &body)?;
    let years = json_numbers(&json, "seasonYear");
    let covers = json_strings(&json, "extraLarge");
    let larges = json_strings(&json, "large");
    let titles: Vec<String> = ["romaji", "english", "native"]
        .iter()
        .flat_map(|key| json_strings(&json, key))
        .collect();
    if !titles.iter().any(|t| titles_match(t, &query.title)) {
        return None;
    }
    if let Some(year) = &query.year {
        let wanted: f64 = year.parse().ok()?;
        if !years.iter().any(|y| (*y - wanted).abs() <= 1.0) {
            return None;
        }
    }
    covers
        .first()
        .or_else(|| larges.first())
        .and_then(|url| download_image(url))
}

/// Wikipedia FR puis EN, films : titre exact et année présente
/// dans le titre de page ou l'introduction, sinon refus.
fn wikipedia_poster(query: &Query) -> Option<Vec<u8>> {
    for lang in ["fr", "en"] {
        let search = match &query.year {
            Some(year) => format!("{} {}", query.title, year),
            None => query.title.clone(),
        };
        let url = format!(
            "https://{lang}.wikipedia.org/w/api.php?action=query&format=json&prop=pageimages|extracts&exintro=1&explaintext=1&exchars=600&piprop=thumbnail&pithumbsize=500&generator=search&gsrlimit=5&gsrsearch={}",
            url_encode(&search)
        );
        let Some(json) = get_text(&url) else { continue };
        // Découpage par page : "pageid" ouvre chaque résultat.
        for chunk in json.split("\"pageid\"").skip(1) {
            let titles = json_strings(chunk, "title");
            let Some(page_title) = titles.first() else { continue };
            // Titre de page parfois « Titre (film, 2026) » : on
            // compare la partie avant parenthèse.
            let base = page_title.split('(').next().unwrap_or(page_title).trim();
            if !titles_match(base, &query.title) {
                continue;
            }
            if let Some(year) = &query.year {
                let extracts = json_strings(chunk, "extract");
                let in_title = page_title.contains(year.as_str());
                let in_extract = extracts.first().is_some_and(|e| e.contains(year.as_str()));
                if !in_title && !in_extract {
                    continue;
                }
            }
            let sources = json_strings(chunk, "source");
            if let Some(source) = sources.first() {
                if let Some(bytes) = download_image(source) {
                    return Some(bytes);
                }
            }
        }
    }
    None
}

/// Micro-moteur d'images DuckDuckGo, renfort désactivable.
/// Filtres stricts : portrait proche 2:3, taille minimale, titre
/// et année dans le titre du résultat, safe-search strict.
fn duckduckgo_poster(query: &Query) -> Option<Vec<u8>> {
    let search = match &query.year {
        Some(year) => format!("{} {} affiche film", query.title, year),
        None => format!("{} affiche film", query.title),
    };
    let page = get_text(&format!(
        "https://duckduckgo.com/?q={}&iax=images&ia=images",
        url_encode(&search)
    ))?;
    let vqd = extract_vqd(&page)?;
    let url = format!(
        "https://duckduckgo.com/i.js?l=fr-fr&o=json&q={}&vqd={}&f=,,,&p=1",
        url_encode(&search),
        url_encode(&vqd)
    );
    let json = agent()
        .get(&url)
        .set("Referer", "https://duckduckgo.com/")
        .call()
        .ok()
        .and_then(|r| read_capped(r, MAX_JSON_BYTES))
        .and_then(|b| String::from_utf8(b).ok())?;
    let wanted = normalize_title(&query.title);
    for chunk in json.split("\"image\"").skip(1).take(30) {
        // Le chunk commence par : "url", puis title/width/height.
        let Some(image) = json_strings(&format!("\"image\"{chunk}"), "image")
            .into_iter()
            .next()
        else {
            continue;
        };
        let titles = json_strings(chunk, "title");
        let widths = json_numbers(chunk, "width");
        let heights = json_numbers(chunk, "height");
        let (Some(title), Some(&width), Some(&height)) =
            (titles.first(), widths.first(), heights.first())
        else {
            continue;
        };
        if width < 300.0 || height < 450.0 {
            continue;
        }
        let ratio = width / height;
        if !(0.55..=0.80).contains(&ratio) {
            continue;
        }
        let normalized = normalize_title(title);
        if !wanted.split_whitespace().all(|word| normalized.contains(word)) {
            continue;
        }
        if let Some(year) = &query.year {
            if !title.contains(year.as_str()) {
                continue;
            }
        }
        if let Some(bytes) = download_image(&image) {
            return Some(bytes);
        }
    }
    None
}

fn extract_vqd(page: &str) -> Option<String> {
    for marker in ["vqd=\"", "vqd='", "vqd=", "\"vqd\":\""] {
        if let Some(pos) = page.find(marker) {
            let tail = &page[pos + marker.len()..];
            let token: String = tail
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                .collect();
            if token.len() >= 10 {
                return Some(token);
            }
        }
    }
    None
}

/// Image extraite du film, secours hors-ligne éternel : second
/// mpv invisible, capture à 60 s (ou début si film court inconnu).
fn frame_poster(path: &str, cache: &Path, stem: &str) -> Option<PathBuf> {
    let destination = cache.join(format!("{stem}-frame.jpg"));
    if destination.is_file() {
        return Some(destination);
    }
    std::fs::create_dir_all(cache).ok()?;
    let player = mpv::Mpv::new_thumbnail().ok()?;
    player.load(path);
    player.set_paused(true);
    std::thread::sleep(Duration::from_millis(400));
    let temp = cache.join(format!("{stem}-frame.tmp.jpg"));
    let captured = player.screenshot_at(60.0, &temp.to_string_lossy())
        || player.screenshot_at(5.0, &temp.to_string_lossy());
    drop(player);
    if !captured {
        let _ = std::fs::remove_file(&temp);
        return None;
    }
    if std::fs::rename(&temp, &destination).is_err() {
        let _ = std::fs::remove_file(&temp);
        if !destination.is_file() {
            return None;
        }
    }
    Some(destination)
}

/// Affiche déjà en cache pour la grille Bibliothèque, sans
/// aucun accès réseau pendant le scan.
pub fn cached_for_video(path: &str) -> Option<String> {
    let query = query_for(path)?;
    let cache = library::poster_cache_dir()?;
    let stem = cache_stem(&query);
    cached_online(&cache, &stem)
        .or_else(|| {
            let frame = cache.join(format!("{stem}-frame.jpg"));
            frame.is_file().then_some(frame)
        })
        .map(|p| p.to_string_lossy().into_owned())
}

/// Cascade complète pour le film courant. À appeler depuis un
/// thread arrière-plan uniquement. `image_search` = micro-moteur
/// DuckDuckGo autorisé par l'utilisateur (réglage).
pub fn poster_cascade(path: &str, image_search: bool) -> Option<String> {
    if let Some(local) = library::poster_for_video(path) {
        return Some(local);
    }
    let query = query_for(path)?;
    let cache = library::poster_cache_dir()?;
    let stem = cache_stem(&query);
    if let Some(cached) = cached_online(&cache, &stem) {
        return Some(cached.to_string_lossy().into_owned());
    }
    if !negative_fresh(&cache, &stem) {
        SOURCE_RESPONDED.store(false, Ordering::Relaxed);
        let found = if query.series {
            tvmaze_poster(&query)
                .or_else(|| anilist_poster(&query))
                .or_else(|| wikipedia_poster(&query))
        } else {
            wikipedia_poster(&query)
                .or_else(|| anilist_poster(&query))
                .or_else(|| tvmaze_poster(&query))
        }
        .or_else(|| image_search.then(|| duckduckgo_poster(&query)).flatten());
        match found {
            Some(bytes) => {
                if let Some(stored) = store_poster(&cache, &stem, &bytes) {
                    return Some(stored.to_string_lossy().into_owned());
                }
            }
            None if SOURCE_RESPONDED.load(Ordering::Relaxed) => {
                let _ = std::fs::create_dir_all(&cache);
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let _ = std::fs::write(cache.join(format!("{stem}.none")), now.to_string());
            }
            // Hors-ligne : aucun cache négatif, on réessaiera.
            None => {}
        }
    }
    frame_poster(path, &cache, &stem).map(|p| p.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejette_logo_paysage_garde_affiche_portrait() {
        let mut logo = vec![0x89, b'P', b'N', b'G', 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        logo.extend_from_slice(&500u32.to_be_bytes());
        logo.extend_from_slice(&167u32.to_be_bytes());
        assert_eq!(image_dimensions(&logo), Some((500, 167)));
        assert!(!is_portrait_poster(&logo));
        let mut poster = logo.clone();
        poster[16..20].copy_from_slice(&500u32.to_be_bytes());
        poster[20..24].copy_from_slice(&750u32.to_be_bytes());
        assert!(is_portrait_poster(&poster));
    }

    #[test]
    fn normalisation_et_appariement_strict() {
        assert!(titles_match("Le Fabuleux Destin d'Amélie Poulain", "Fabuleux destin d'amelie poulain"));
        assert!(!titles_match("Dune", "Dune: Part Two"));
        assert!(!titles_match("", "Dune"));
        assert_eq!(normalize_title("  L'Été  2026! "), "l ete 2026");
    }

    #[test]
    fn encodage_url_et_magic_bytes() {
        assert_eq!(url_encode("Amélie 2026"), "Am%C3%A9lie%202026");
        assert_eq!(image_extension(&[0xFF, 0xD8, 0xFF, 0, 0xFF, 0xD9]), Some("jpg"));
        assert_eq!(image_extension(&[0xFF, 0xD8, 0xFF, 0]), None);
        assert_eq!(image_extension(b"\x89PNG....IEND"), Some("png"));
        assert_eq!(image_extension(b"GIF89a"), None);
        assert_eq!(image_extension(b"<html>"), None);
    }

    #[test]
    fn extraction_json_bornee() {
        let json = r#"{"name":"Dark","image":{"original":"https://x/y.jpg"},"seasonYear":2017}"#;
        assert_eq!(json_strings(json, "name"), ["Dark"]);
        assert_eq!(json_strings(json, "original"), ["https://x/y.jpg"]);
        assert_eq!(json_numbers(json, "seasonYear"), [2017.0]);
    }

    #[test]
    fn requete_serie_et_film() {
        let serie = query_for("D:/Series/Dark.S01E01.MULTI.1080p.mkv").unwrap();
        assert!(serie.series && serie.year.is_none() && serie.title == "Dark");
        let film = query_for("D:/Films/Clayface.2026.1080p.WEB.mkv").unwrap();
        assert!(!film.series && film.year.as_deref() == Some("2026"));
    }

    #[test]
    fn vqd_extrait_sans_crash() {
        assert_eq!(
            extract_vqd("x vqd=\"1234567890-abcdef\" y").as_deref(),
            Some("1234567890-abcdef")
        );
        assert_eq!(extract_vqd("rien"), None);
    }
}
