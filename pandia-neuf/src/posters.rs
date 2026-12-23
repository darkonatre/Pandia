//! Affiches automatiques de l'accueil, sans compte ni
//! clé (demande Redouane 23 déc. 2026) : seuls le
//! titre propre et l'année quittent la machine, jamais
//! le chemin, jamais le nom de release brut.
//!
//! Cascade, dans l'ordre, une seule recherche par
//! titre puis cache local persistant :
//! 1. affiche locale à côté du média (même nom,
//!    `poster`, `cover`, `folder`) ;
//! 2. pochette intégrée du fichier (`cover_art`) ;
//! 3. TVmaze sans clé si série détectée (SxxEyy) ;
//! 4. AniList sans clé (anime, Hunter x Hunter) ;
//! 5. Wikipedia pageimages, appariement titre strict
//!    et année exigée quand elle est connue ;
//! 6. rien : l'accueil garde son monogramme, jamais
//!    une mauvaise affiche devinée.
//!
//! Aucun scraping IMDb/Allociné, aucune clé TMDB
//! embarquée : sources publiques sans clé seulement,
//! réponses bornées, image validée par signature et
//! dimensions (`cover_art::CoverArt::from_bytes`),
//! écriture cache atomique, échec mémorisé 7 jours
//! pour ne pas marteler les sources à chaque accueil.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Requête d'affiche : titre propre, année si le nom
/// la donne, série si un marqueur SxxEyy est présent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PosterQuery {
    pub title: String,
    pub year: Option<u16>,
    pub series: bool,
}

const MAX_JSON_BYTES: u64 = 512 * 1024;
const MAX_IMAGE_BYTES: u64 = 4 * 1024 * 1024;
const NEGATIVE_CACHE_DAYS: u64 = 7;
const USER_AGENT: &str =
    "Pandia/0.1 (lecteur multimedia personnel; affiches titre+annee)";

/// Requête depuis le titre propre de l'accueil
/// (« Clayface 2026 », « Hunter x Hunter 2011 S01E03
/// Rivals x In x Survival ») : le titre de recherche
/// s'arrête avant l'année ou le marqueur d'épisode,
/// jamais la queue d'épisode ni le détail technique.
/// `None` si le titre est trop court pour être sûr.
pub fn query_from_label(label: &str) -> Option<PosterQuery> {
    let mut title_words: Vec<&str> = Vec::new();
    let mut year = None;
    let mut series = false;
    for token in label.split_whitespace() {
        if is_episode_marker(token) {
            series = true;
            break;
        }
        if year.is_some() {
            // Titre et année déjà lus : on continue
            // seulement pour détecter un épisode plus
            // loin (« Hunter x Hunter 2011 S01E03 … »).
            continue;
        }
        if year.is_none() {
            if let Some(y) = parse_year(token) {
                if title_words.is_empty() {
                    // Année en tête (« 2012 », le film) :
                    // elle fait partie du titre.
                    title_words.push(token);
                    continue;
                }
                year = Some(y);
                continue;
            }
        }
        title_words.push(token);
    }
    let title = title_words.join(" ");
    let title = title.trim().trim_matches(|c| c == '-' || c == ':');
    if title.chars().count() < 2 {
        return None;
    }
    Some(PosterQuery {
        title: title.to_string(),
        year,
        series,
    })
}

fn parse_year(token: &str) -> Option<u16> {
    let token = token.trim_matches(|c: char| !c.is_ascii_digit());
    if token.len() != 4 || !token.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let year: u16 = token.parse().ok()?;
    (1900..=2099).contains(&year).then_some(year)
}

fn is_episode_marker(token: &str) -> bool {
    let t = token.to_ascii_uppercase();
    let bytes = t.as_bytes();
    // S01E03, S1E3, S01E03E04 : forme stricte.
    if bytes.len() < 4 || bytes[0] != b'S' {
        return false;
    }
    let rest = &t[1..];
    let Some((season, episode)) = rest.split_once('E') else {
        return false;
    };
    !season.is_empty()
        && season.len() <= 2
        && season.chars().all(|c| c.is_ascii_digit())
        && !episode.is_empty()
        && episode
            .chars()
            .all(|c| c.is_ascii_digit() || c == 'E')
}

/// Clé de cache stable : titre plié + année + nature,
/// empreinte FNV-1a (pas un usage cryptographique).
pub fn cache_key(query: &PosterQuery) -> String {
    let folded = fold(&query.title);
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in format!(
        "{folded}|{}|{}",
        query.year.map(|y| y.to_string()).unwrap_or_default(),
        query.series
    )
    .bytes()
    {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// Pliage casse/accents/ponctuation pour comparer un
/// titre de source au titre cherché sans être dupé
/// par « Spider-Man » contre « Spider Man ».
pub fn fold(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        let mapped = match ch {
            'à' | 'á' | 'â' | 'ä' | 'ã' | 'å' => 'a',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ò' | 'ó' | 'ô' | 'ö' | 'õ' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            'ÿ' => 'y',
            c if c.is_alphanumeric() => c.to_ascii_lowercase(),
            _ => ' ',
        };
        out.push(mapped);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Le titre de la source correspond-il au titre
/// cherché ? Égalité pliée, ou titre cherché en
/// préfixe de mots (« Hunter x Hunter » dans
/// « Hunter x Hunter (2011) »). Jamais l'inverse :
/// une source plus courte serait un autre média.
pub fn title_matches(query_title: &str, source_title: &str) -> bool {
    let q = fold(query_title);
    let s = fold(source_title);
    if q.is_empty() || s.is_empty() {
        return false;
    }
    s == q || s.starts_with(&format!("{q} "))
}

/// Affiche locale à côté du média : même nom que le
/// fichier, puis `poster`, `cover`, `folder`.
/// Fichier local seulement, jamais une adresse.
pub fn local_poster(media_path: &str) -> Option<PathBuf> {
    if crate::launch::is_http_url(media_path) {
        return None;
    }
    let path = Path::new(media_path);
    let dir = path.parent()?;
    let stem = path.file_stem()?.to_str()?;
    for name in [stem, "poster", "cover"] {
        for ext in ["jpg", "jpeg", "png", "webp"] {
            let candidate = dir.join(format!("{name}.{ext}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    // `folder` seulement si le dossier ne contient
    // qu'une vidéo : dans un dossier partagé, ce
    // serait la même fausse affiche pour tous.
    if sole_video_in(dir) {
        for ext in ["jpg", "jpeg", "png", "webp"] {
            let candidate = dir.join(format!("folder.{ext}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn sole_video_in(dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    let mut videos = 0usize;
    for entry in entries.flatten().take(512) {
        let path = entry.path();
        let is_video = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| {
                matches!(
                    e.to_ascii_lowercase().as_str(),
                    "mkv" | "mp4" | "avi" | "mov" | "webm" | "m4v" | "ts"
                )
            })
            .unwrap_or(false);
        if is_video {
            videos += 1;
            if videos > 1 {
                return false;
            }
        }
    }
    videos == 1
}

fn cache_dir() -> PathBuf {
    crate::settings::Settings::data_dir().join("posters")
}

fn cached(cache: &Path, key: &str) -> Option<PathBuf> {
    for ext in ["jpg", "png", "webp", "gif"] {
        let candidate = cache.join(format!("{key}.{ext}"));
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn negative_cached(cache: &Path, key: &str) -> bool {
    let marker = cache.join(format!("{key}.none"));
    let Ok(meta) = std::fs::metadata(&marker) else {
        return false;
    };
    let Ok(modified) = meta.modified() else {
        return false;
    };
    SystemTime::now()
        .duration_since(modified)
        .map(|age| age < Duration::from_secs(NEGATIVE_CACHE_DAYS * 86_400))
        .unwrap_or(false)
}

/// Écriture cache atomique : fichier temporaire dans
/// le même dossier puis renommage, jamais une affiche
/// tronquée servie à l'accueil.
fn store(cache: &Path, key: &str, bytes: &[u8], portrait_only: bool) -> Option<PathBuf> {
    let cover = crate::cover_art::CoverArt::from_bytes(bytes.to_vec())?;
    if portrait_only && !poster_ratio_ok(bytes) {
        return None;
    }
    let ext = match cover.mime {
        "image/png" => "png",
        "image/webp" => "webp",
        "image/gif" => "gif",
        _ => "jpg",
    };
    std::fs::create_dir_all(cache).ok()?;
    let tmp = cache.join(format!("{key}.tmp"));
    std::fs::write(&tmp, &cover.bytes).ok()?;
    let dest = cache.join(format!("{key}.{ext}"));
    std::fs::rename(&tmp, &dest).ok()?;
    Some(dest)
}

/// Affiche d'un média de l'accueil, cascade complète.
/// Appelé hors fil d'interface seulement : disque et
/// réseau bornés, aucun état d'interface touché.
/// `None` = monogramme, jamais d'image devinée.
pub fn fetch_poster(query: &PosterQuery, media_path: &str, online: bool) -> Option<PathBuf> {
    let cache = cache_dir();
    let key = cache_key(query);
    if let Some(hit) = cached(&cache, &key) {
        return Some(hit);
    }
    if let Some(local) = local_poster(media_path) {
        return Some(local);
    }
    if !crate::launch::is_http_url(media_path) {
        if let Some(cover) =
            crate::cover_art::extract_cover(Path::new(media_path))
        {
            if let Some(stored) = store(&cache, &key, &cover.bytes, online) {
                return Some(stored);
            }
        }
    }
    if !online || negative_cached(&cache, &key) {
        return None;
    }
    let found = online_poster(query).and_then(|bytes| store(&cache, &key, &bytes, true));
    if found.is_none() {
        let _ = std::fs::create_dir_all(&cache);
        let _ = std::fs::write(cache.join(format!("{key}.none")), b"");
    }
    found
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(5))
        .timeout_read(Duration::from_secs(8))
        .timeout_write(Duration::from_secs(5))
        .user_agent(USER_AGENT)
        .build()
}

fn get_text(url: &str) -> Option<String> {
    let response = agent().get(url).call().ok()?;
    let mut buf = Vec::new();
    response
        .into_reader()
        .take(MAX_JSON_BYTES)
        .read_to_end(&mut buf)
        .ok()?;
    String::from_utf8(buf).ok()
}

/// Ratio d'affiche plausible : portrait ou presque
/// carré, jamais un logo paysage ni une bannière.
pub fn poster_ratio_ok(bytes: &[u8]) -> bool {
    let Some(cover) = crate::cover_art::CoverArt::from_bytes(bytes.to_vec())
    else {
        return false;
    };
    let _ = cover;
    // Dimensions relues par l'en-tête via cover_art :
    // on réutilise la validation, puis le ratio.
    match image_size(bytes) {
        Some((w, h)) => h > 0 && (w as f64) / (h as f64) <= 1.05,
        None => false,
    }
}

fn image_size(bytes: &[u8]) -> Option<(u32, u32)> {
    // PNG IHDR et JPEG SOF, formats des sources.
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) && bytes.len() >= 24 {
        let w = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
        let h = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
        return Some((w, h));
    }
    if bytes.starts_with(&[0xFF, 0xD8]) {
        let mut i = 2usize;
        while i + 9 < bytes.len() {
            if bytes[i] != 0xFF {
                return None;
            }
            let marker = bytes[i + 1];
            if (0xC0..=0xCF).contains(&marker)
                && !matches!(marker, 0xC4 | 0xC8 | 0xCC)
            {
                let h = u32::from(u16::from_be_bytes(
                    bytes[i + 5..i + 7].try_into().ok()?,
                ));
                let w = u32::from(u16::from_be_bytes(
                    bytes[i + 7..i + 9].try_into().ok()?,
                ));
                return Some((w, h));
            }
            let len = usize::from(u16::from_be_bytes(
                bytes[i + 2..i + 4].try_into().ok()?,
            ));
            if len < 2 {
                return None;
            }
            i += 2 + len;
        }
    }
    None
}

/// Hôtes d'images autorisés : ceux des trois sources,
/// jamais une adresse arbitraire renvoyée par une
/// réponse compromise ou détournée.
pub fn image_host_allowed(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split('/').next().unwrap_or("");
    matches!(
        host,
        "static.tvmaze.com"
            | "s4.anilist.co"
            | "upload.wikimedia.org"
            | "thumb.wikimedia.org"
    )
}

fn get_image(url: &str) -> Option<Vec<u8>> {
    if !image_host_allowed(url) {
        return None;
    }
    let response = agent().get(url).call().ok()?;
    let mut buf = Vec::new();
    response
        .into_reader()
        .take(MAX_IMAGE_BYTES + 1)
        .read_to_end(&mut buf)
        .ok()?;
    if buf.len() as u64 > MAX_IMAGE_BYTES {
        return None;
    }
    // Validation signature + dimensions avant cache.
    crate::cover_art::CoverArt::from_bytes(buf.clone())?;
    Some(buf)
}

fn online_poster(query: &PosterQuery) -> Option<Vec<u8>> {
    if query.series {
        if let Some(bytes) = tvmaze_poster(query) {
            return Some(bytes);
        }
        if let Some(bytes) = anilist_poster(query) {
            return Some(bytes);
        }
    }
    wikipedia_poster(query)
}

/// TVmaze, séries, sans clé : recherche unique,
/// titre vérifié, année de première diffusion
/// vérifiée quand elle est connue.
fn tvmaze_poster(query: &PosterQuery) -> Option<Vec<u8>> {
    let url = format!(
        "https://api.tvmaze.com/singlesearch/shows?q={}",
        url_encode(&query.title)
    );
    let json = get_text(&url)?;
    let name = json_string(&json, "name")?;
    if !title_matches(&query.title, &name) {
        return None;
    }
    if let Some(year) = query.year {
        let premiered = json_string(&json, "premiered")?;
        if parse_year(&premiered[..4.min(premiered.len())]) != Some(year) {
            return None;
        }
    }
    let image = json_string(&json, "original")
        .or_else(|| json_string(&json, "medium"))?;
    get_image(&image)
}

/// AniList, anime, sans clé : GraphQL public, titre
/// romaji/anglais vérifié, année vérifiée si connue.
fn anilist_poster(query: &PosterQuery) -> Option<Vec<u8>> {
    let body = format!(
        "{{\"query\":\"query($s:String){{Media(search:$s,type:ANIME){{title{{romaji english}} startDate{{year}} coverImage{{extraLarge large}}}}}}\",\"variables\":{{\"s\":{}}}}}",
        json_quote(&query.title)
    );
    let response = agent()
        .post("https://graphql.anilist.co")
        .set("Content-Type", "application/json")
        .send_string(&body)
        .ok()?;
    let mut buf = Vec::new();
    response
        .into_reader()
        .take(MAX_JSON_BYTES)
        .read_to_end(&mut buf)
        .ok()?;
    let json = String::from_utf8(buf).ok()?;
    let romaji = json_string(&json, "romaji").unwrap_or_default();
    let english = json_string(&json, "english").unwrap_or_default();
    if !title_matches(&query.title, &romaji)
        && !title_matches(&query.title, &english)
    {
        return None;
    }
    if let Some(year) = query.year {
        let found = json_number(&json, "year")?;
        if found != i64::from(year) {
            return None;
        }
    }
    let image = json_string(&json, "extraLarge")
        .or_else(|| json_string(&json, "large"))?;
    get_image(&image)
}

/// Wikipedia, films, sans clé : recherche titre +
/// année + film, pageimages, titre de page vérifié.
/// Sans année connue, pas de recherche : trop de
/// homonymes pour risquer une mauvaise affiche.
fn wikipedia_poster(query: &PosterQuery) -> Option<Vec<u8>> {
    let year = query.year?;
    for lang in ["fr", "en"] {
        let search = format!("{} {} film", query.title, year);
        let url = format!(
            "https://{lang}.wikipedia.org/w/api.php?action=query&format=json&generator=search&gsrlimit=5&gsrsearch={}&prop=pageimages|extracts&exintro=1&explaintext=1&exchars=400&piprop=thumbnail&pithumbsize=500",
            url_encode(&search)
        );
        let Some(json) = get_text(&url) else { continue };
        for page in json_pages(&json) {
            let Some(title) = json_string(&page, "title") else {
                continue;
            };
            if !title_matches(&query.title, &title) {
                continue;
            }
            // L'année doit apparaître dans l'intro de la
            // page : appariement strict, remake écarté.
            let extract = json_string(&page, "extract").unwrap_or_default();
            if !extract.contains(&year.to_string()) {
                continue;
            }
            if let Some(image) = json_string(&page, "source") {
                if let Some(bytes) = get_image(&image) {
                    return Some(bytes);
                }
            }
        }
    }
    None
}

/// Pages d'une réponse Wikipedia : découpe grossière
/// sur les objets page, suffisante pour lire titre,
/// extrait et miniature de chaque candidat.
fn json_pages(json: &str) -> Vec<String> {
    let mut pages = Vec::new();
    let mut rest = json;
    while let Some(pos) = rest.find("\"pageid\"") {
        let start = rest[..pos].rfind('{').unwrap_or(pos);
        let tail = &rest[start..];
        let end = tail[1..]
            .find("\"pageid\"")
            .map(|p| p + 1)
            .unwrap_or(tail.len());
        pages.push(tail[..end].to_string());
        rest = &tail[end.min(tail.len())..];
        if pages.len() >= 5 {
            break;
        }
    }
    pages
}

/// Valeur chaîne d'une clé JSON, déséchappée
/// (`\"`, `\\`, `\/`, `\n`, `\uXXXX` paires incluses).
/// Première occurrence : nos réponses sont bornées et
/// les clés cherchées sont celles de l'objet racine
/// ou de la page découpée.
pub fn json_string(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let mut rest = json;
    loop {
        let pos = rest.find(&needle)?;
        let after = rest[pos + needle.len()..].trim_start();
        let Some(after) = after.strip_prefix(':') else {
            rest = &rest[pos + needle.len()..];
            continue;
        };
        let after = after.trim_start();
        if !after.starts_with('"') {
            return None;
        }
        return parse_json_string(after);
    }
}

fn parse_json_string(text: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = text[1..].chars();
    loop {
        match chars.next()? {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                '/' => out.push('/'),
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => out.push('\r'),
                'b' => out.push('\u{0008}'),
                'f' => out.push('\u{000C}'),
                'u' => {
                    let hex: String = chars.by_ref().take(4).collect();
                    let code = u32::from_str_radix(&hex, 16).ok()?;
                    if (0xD800..0xDC00).contains(&code) {
                        // Paire de substitution.
                        let tail = chars.by_ref();
                        if tail.next() == Some('\\') && tail.next() == Some('u') {
                            let hex2: String = tail.take(4).collect();
                            let low =
                                u32::from_str_radix(&hex2, 16).ok()?;
                            let combined = 0x10000
                                + ((code - 0xD800) << 10)
                                + low.checked_sub(0xDC00)?;
                            out.push(char::from_u32(combined)?);
                        } else {
                            return None;
                        }
                    } else {
                        out.push(char::from_u32(code)?);
                    }
                }
                _ => return None,
            },
            c => out.push(c),
        }
    }
}

fn json_number(json: &str, key: &str) -> Option<i64> {
    let needle = format!("\"{key}\"");
    let pos = json.find(&needle)?;
    let after = json[pos + needle.len()..].trim_start().strip_prefix(':')?;
    let after = after.trim_start();
    let digits: String = after
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '-')
        .collect();
    digits.parse().ok()
}

fn json_quote(text: &str) -> String {
    let mut out = String::from("\"");
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32))
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn url_encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.'
            | b'~' => out.push(byte as char),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_film_titre_et_annee() {
        let q = query_from_label("Clayface 2026").unwrap();
        assert_eq!(q.title, "Clayface");
        assert_eq!(q.year, Some(2026));
        assert!(!q.series);
        let q = query_from_label("Spider-Man Brand New Day 2026").unwrap();
        assert_eq!(q.title, "Spider-Man Brand New Day");
        assert_eq!(q.year, Some(2026));
    }

    #[test]
    fn query_serie_coupe_a_episode() {
        let q = query_from_label(
            "Hunter x Hunter 2011 S01E03 Rivals x In x Survival",
        )
        .unwrap();
        assert_eq!(q.title, "Hunter x Hunter");
        assert_eq!(q.year, Some(2011));
        assert!(q.series);
    }

    #[test]
    fn query_annee_en_tete_reste_titre() {
        let q = query_from_label("2012").unwrap();
        assert_eq!(q.title, "2012");
        assert_eq!(q.year, None);
        assert!(query_from_label("A").is_none());
        assert!(query_from_label("").is_none());
    }

    #[test]
    fn appariement_strict() {
        assert!(title_matches("Spider-Man", "Spider-Man: Brand New Day"));
        assert!(title_matches("Hunter x Hunter", "Hunter x Hunter (2011)"));
        assert!(title_matches("Amélie", "Amelie"));
        assert!(!title_matches("Clayface", "Clay"));
        assert!(!title_matches("Dune", "Duneau"));
        assert!(!title_matches("", "Dune"));
    }

    #[test]
    fn json_chaine_desechappee() {
        let json = r#"{"name":"Hunter \u00d7 Hunter","image":{"medium":"https:\/\/x.test\/a.jpg","original":"https://x.test/b.jpg"}}"#;
        assert_eq!(json_string(json, "name").unwrap(), "Hunter × Hunter");
        assert_eq!(
            json_string(json, "original").unwrap(),
            "https://x.test/b.jpg"
        );
        assert_eq!(json_string(json, "absent"), None);
        assert_eq!(json_number(r#"{"year":2011}"#, "year"), Some(2011));
    }

    #[test]
    fn cle_cache_stable_et_distincte() {
        let a = query_from_label("Clayface 2026").unwrap();
        let b = query_from_label("clayface 2026").unwrap();
        let c = query_from_label("Clayface 2025").unwrap();
        assert_eq!(cache_key(&a), cache_key(&b));
        assert_ne!(cache_key(&a), cache_key(&c));
    }

    #[test]
    fn hotes_images_bornes() {
        assert!(image_host_allowed("https://static.tvmaze.com/a.jpg"));
        assert!(image_host_allowed("https://thumb.wikimedia.org/a.jpg"));
        assert!(!image_host_allowed("https://exemple.test/a.jpg"));
        assert!(!image_host_allowed("http://static.tvmaze.com/a.jpg"));
    }

    #[test]
    fn locale_jamais_adresse() {
        assert!(local_poster("https://exemple.test/film.mkv").is_none());
        assert!(local_poster("/dossier/inexistant/film.mkv").is_none());
    }
}
