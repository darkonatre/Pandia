//! Canal de mise à jour réseau façon Sparkle/IINA, côté
//! client : aucun serveur ni URL inventés, désactivé tant
//! que la distribution n'a pas configuré une adresse HTTPS
//! et une clé publique Ed25519 (constantes embarquées
//! `install::UPDATE_MANIFEST_URL` /
//! `install::UPDATE_PUBLIC_KEY_HEX`, vides aujourd'hui, ou
//! réglages Général > Mises à jour). Le manifeste est un
//! texte ligne-par-ligne signé Ed25519, vérifié AVANT tout
//! téléchargement ; il liste chaque fichier du paquet avec
//! taille et SHA-256, les fichiers sont téléchargés un par
//! un (reprise par `Range`, annulation, bornes strictes)
//! dans un staging, revérifiés, puis le flux éprouvé
//! existant prend le relais (`update.ps1` : sauvegarde,
//! SHA256, rollback, relance). Vie privée : une seule
//! requête GET sans identifiant, `User-Agent: Pandia`
//! constant sans version, aucun en-tête personnel, aucune
//! donnée de lecture ou de machine envoyée. Erreurs
//! honnêtes, jamais de boucle de réessai : une tentative
//! par action (démarrage ou menu), reprise seulement sur
//! nouvelle action explicite ou au prochain démarrage.
//!
//! Politique de redirection assumée : l'adresse configurée
//! et les fichiers du manifeste signé n'ont jamais de
//! requête (`?`) ; seule une cible de redirection HTTPS
//! peut en porter une (URL signée de CDN, par exemple
//! GitHub Releases ou S3), y compris vers une autre
//! origine que l'hébergeur du manifeste. L'hôte configuré
//! est montré dans la confirmation et l'aide des réglages
//! dit que les fichiers peuvent venir d'un CDN ; le
//! contenu reste jugé par la signature et les empreintes,
//! jamais par l'hôte. Hôtes littéraux privés, de boucle
//! locale, link-local ou réservés refusés partout (hors
//! serveur de test de boucle locale, inaccessible depuis
//! l'interface) : une redirection ne peut pas viser le
//! réseau local. Limite honnête : un nom public qui
//! résoudrait vers une adresse privée (DNS rebinding)
//! n'est pas épinglé, le client TLS du système exigeant
//! de toute façon un certificat valide pour ce nom.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use ed25519_dalek::{Signature, VerifyingKey};
use sha2::{Digest, Sha256};

use crate::install::{UpdateChannel, Version, UPDATE_MANIFEST_URL, UPDATE_PUBLIC_KEY_HEX};
use crate::update_trigger::{parse_package_version, parse_release_notes, REQUIRED_PACKAGE_FILES};

/// Manifeste minuscule : au-delà, ce n'est pas un manifeste.
pub const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
/// libmpv fait ~123 Mo : borne par fichier large mais finie.
pub const MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;
pub const MAX_TOTAL_BYTES: u64 = 512 * 1024 * 1024;
/// Redirections HTTPS suivies à la main, jamais vers HTTP.
pub const MAX_REDIRECTS: usize = 3;
/// User-agent neutre et constant : ni version, ni machine.
pub const USER_AGENT: &str = "Pandia";
/// Vérification automatique au démarrage au plus une fois
/// par intervalle (façon Sparkle) : relancer Pandia dix
/// fois ne produit pas dix requêtes. Le menu vérifie
/// toujours immédiatement, sur action explicite.
pub const STARTUP_CHECK_MIN_INTERVAL_SECS: u64 = 24 * 3600;
/// Délai global du manifeste (redirections comprises) :
/// un serveur qui goutte ne bloque jamais indéfiniment.
pub const MANIFEST_DEADLINE_SECS: u64 = 60;
/// Requête de redirection (URL signée CDN) bornée.
const MAX_QUERY_BYTES: usize = 2048;
/// Fichier optionnel du paquet, seul ajout toléré à la
/// liste blanche obligatoire (notes de version signées
/// aussi dans le manifeste, le fichier reste celui que
/// `update.ps1` connaît).
pub const OPTIONAL_PACKAGE_FILE: &str = "NOTES-VERSION.txt";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetworkConfig {
    pub manifest_url: String,
    pub channel: UpdateChannel,
    pub public_key_hex: String,
    /// HTTP accepté uniquement vers la boucle locale, pour
    /// le serveur de test fabriqué. Champ privé : aucun
    /// code hors de ce module (interface comprise) ne peut
    /// le poser ; `resolve` le laisse toujours faux et
    /// seul le constructeur de test ci-dessous l'active.
    allow_loopback_http: bool,
}

impl NetworkConfig {
    /// Résolution distribution > réglages pour la clé (une
    /// clé embarquée ne peut pas être remplacée par un
    /// réglage), réglage > embarqué pour l'URL (la signature
    /// protège le contenu, un miroir reste possible).
    pub fn resolve(url_setting: &str, channel: UpdateChannel, key_setting: &str) -> Self {
        let manifest_url = if url_setting.trim().is_empty() {
            UPDATE_MANIFEST_URL.to_string()
        } else {
            url_setting.trim().to_string()
        };
        let public_key_hex = if UPDATE_PUBLIC_KEY_HEX.trim().is_empty() {
            key_setting.trim().to_string()
        } else {
            UPDATE_PUBLIC_KEY_HEX.trim().to_string()
        };
        Self {
            manifest_url,
            channel,
            public_key_hex,
            allow_loopback_http: false,
        }
    }

    /// `Ok(false)` = non configuré (désactivé proprement,
    /// le dossier local reste la voie), `Err` = configuré
    /// mais invalide, dit honnêtement sans rien tenter.
    pub fn validate(&self) -> Result<bool, String> {
        if self.manifest_url.trim().is_empty() && self.public_key_hex.trim().is_empty() {
            return Ok(false);
        }
        if self.manifest_url.trim().is_empty() {
            return Err(
                "Clé de mise à jour renseignée mais adresse du manifeste vide : canal réseau désactivé, rien téléchargé."
                    .into(),
            );
        }
        if self.public_key_hex.trim().is_empty() {
            return Err(
                "Adresse de mise à jour renseignée mais clé publique vide : refus de télécharger un manifeste non signé, rien téléchargé."
                    .into(),
            );
        }
        parse_url(&self.manifest_url, self.allow_loopback_http, false)?;
        self.verifying_keys()?;
        Ok(true)
    }

    /// Constructeur de la preuve locale uniquement :
    /// compilé seulement pour les tests de ce module, donc
    /// impossible à appeler depuis le binaire livré.
    #[cfg(test)]
    fn loopback_for_test(
        manifest_url: String,
        channel: UpdateChannel,
        public_key_hex: String,
    ) -> Self {
        Self {
            manifest_url,
            channel,
            public_key_hex,
            allow_loopback_http: true,
        }
    }

    /// Clés publiques acceptées : une, ou plusieurs
    /// séparées par des virgules pendant une rotation
    /// (ancienne + nouvelle embarquées le temps que tout
    /// le monde soit à jour, puis l'ancienne retirée).
    pub fn verifying_keys(&self) -> Result<Vec<VerifyingKey>, String> {
        let parts: Vec<&str> = self
            .public_key_hex
            .split(',')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .collect();
        if parts.is_empty() || parts.len() > 4 {
            return Err(
                "Clé publique de mise à jour illisible (64 caractères hexadécimaux attendus) : canal réseau désactivé, rien téléchargé."
                    .into(),
            );
        }
        parts
            .iter()
            .map(|part| {
                let bytes = decode_hex(part)
                    .filter(|b| b.len() == 32)
                    .ok_or_else(|| {
                        "Clé publique de mise à jour illisible (64 caractères hexadécimaux attendus) : canal réseau désactivé, rien téléchargé."
                            .to_string()
                    })?;
                let array: [u8; 32] = bytes.try_into().expect("longueur vérifiée");
                VerifyingKey::from_bytes(&array).map_err(|_| {
                    "Clé publique de mise à jour invalide : canal réseau désactivé, rien téléchargé."
                        .to_string()
                })
            })
            .collect()
    }
}

pub fn decode_hex(text: &str) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    if bytes.len() % 2 != 0 {
        return None;
    }
    let nibble = |b: u8| -> Option<u8> {
        match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            b'A'..=b'F' => Some(b - b'A' + 10),
            _ => None,
        }
    };
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks_exact(2) {
        out.push((nibble(pair[0])? << 4) | nibble(pair[1])?);
    }
    Some(out)
}

pub fn encode_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    encode_hex(&Sha256::digest(bytes))
}

fn sha256_file(path: &Path) -> Result<[u8; 32], String> {
    let mut file = std::fs::File::open(path)
        .map_err(|e| format!("Fichier de mise à jour illisible ({e}) : rien installé."))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|e| format!("Lecture du paquet téléchargé impossible ({e}) : rien installé."))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher.finalize().into())
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ParsedUrl {
    scheme: String,
    host: String,
    port: Option<u16>,
    path: String,
    query: Option<String>,
}

impl ParsedUrl {
    fn is_loopback(&self) -> bool {
        is_loopback_host(&self.host)
    }
    /// Hôte tel qu'il s'écrit dans une URL : crochets
    /// obligatoires autour d'une adresse IPv6, sinon
    /// l'origine reconstruite est illisible.
    fn host_display(&self) -> String {
        if self.host.contains(':') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        }
    }
    fn origin(&self) -> String {
        match self.port {
            Some(port) => format!("{}://{}:{}", self.scheme, self.host_display(), port),
            None => format!("{}://{}", self.scheme, self.host_display()),
        }
    }
}

fn is_loopback_host(host: &str) -> bool {
    host == "localhost"
        || host.ends_with(".localhost")
        || host
            .parse::<std::net::Ipv4Addr>()
            .map(|ip| ip.is_loopback())
            .unwrap_or(false)
        || host
            .parse::<std::net::Ipv6Addr>()
            .map(|ip| ip.is_loopback())
            .unwrap_or(false)
}

/// Hôte littéral non public : boucle locale, privé,
/// link-local, CGNAT, documentation, benchmarking,
/// réservé, multicast, non spécifié, et formes IPv6
/// équivalentes (dont IPv4 mappée). Refusé partout sauf
/// serveur de test de boucle locale : ni l'adresse
/// configurée ni une redirection ne visent le réseau
/// local. Les formes numériques déguisées (`0x7f000001`,
/// `2130706433`, `127.1`, zéros de tête) sont refusées
/// par la validation d'hôte avant d'arriver ici.
fn is_non_public_host(host: &str) -> bool {
    if host == "localhost" || host.ends_with(".localhost") {
        return true;
    }
    if let Ok(ip) = host.parse::<std::net::Ipv4Addr>() {
        let [a, b, ..] = ip.octets();
        return ip.is_loopback()
            || ip.is_private()
            || ip.is_link_local()
            || ip.is_multicast()
            || ip.is_unspecified()
            || ip.is_broadcast()
            || ip.is_documentation()
            || a == 0
            || (a == 100 && (64..=127).contains(&b)) // CGNAT 100.64/10
            || (a == 192 && b == 0) // 192.0.0/24 + TEST-NET-1 voisin
            || (a == 198 && (b == 18 || b == 19)) // benchmarking
            || a >= 240; // réservé
    }
    if let Ok(ip) = host.parse::<std::net::Ipv6Addr>() {
        if let Some(mapped) = ip.to_ipv4_mapped() {
            return is_non_public_host(&mapped.to_string());
        }
        let first = ip.segments()[0];
        return ip.is_loopback()
            || ip.is_unspecified()
            || ip.is_multicast()
            || (first & 0xfe00) == 0xfc00 // unique-local fc00::/7
            || (first & 0xffc0) == 0xfe80 // link-local fe80::/10
            || (first & 0xffc0) == 0xfec0; // site-local déprécié
    }
    false
}

/// Nom d'hôte strict : étiquettes ASCII (punycode si
/// besoin), aucun libellé numérique déguisé en adresse,
/// au moins un point hors adresse IP canonique (un nom
/// d'une seule étiquette ne se résout qu'en réseau local
/// ou par suffixe de recherche, jamais voulu ici).
fn valid_hostname(host: &str) -> bool {
    if host.parse::<std::net::Ipv4Addr>().is_ok()
        || host.parse::<std::net::Ipv6Addr>().is_ok()
    {
        return true;
    }
    if host.len() > 253 || !host.contains('.') {
        return false;
    }
    let labels: Vec<&str> = host.split('.').collect();
    // Dernier libellé tout numérique ou hexadécimal :
    // forme d'adresse déguisée, refusée.
    if let Some(last) = labels.last() {
        if last.bytes().all(|b| b.is_ascii_digit())
            || last.to_ascii_lowercase().starts_with("0x")
        {
            return false;
        }
    }
    labels.iter().all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    })
}

/// URL de mise à jour stricte : HTTPS seulement (HTTP
/// boucle locale uniquement pour la preuve), aucun
/// identifiant embarqué, aucun fragment, hôte public
/// seulement. La requête (`?`) n'est acceptée que si
/// `allow_query` : cible de redirection uniquement (URL
/// signée CDN), jamais l'adresse configurée ni un
/// fichier du manifeste.
fn parse_url(
    url: &str,
    allow_loopback_http: bool,
    allow_query: bool,
) -> Result<ParsedUrl, String> {
    let refuse = |why: &str| -> String {
        format!("Adresse de mise à jour refusée ({why}) : canal réseau désactivé, rien téléchargé.")
    };
    let url = url.trim();
    if url.is_empty()
        || url.chars().any(|c| c.is_control() || c.is_whitespace() || c == '\\')
        || url.contains('#')
    {
        return Err(refuse("forme invalide"));
    }
    let (without_query, query) = match url.split_once('?') {
        Some((head, query)) => {
            if !allow_query {
                return Err(refuse("requête interdite hors redirection"));
            }
            if query.is_empty()
                || query.len() > MAX_QUERY_BYTES
                || query.contains('?')
                || !query.bytes().all(|b| {
                    b.is_ascii_alphanumeric()
                        || matches!(
                            b,
                            b'-' | b'.' | b'_' | b'~' | b'!' | b'$' | b'&' | b'\''
                                | b'(' | b')' | b'*' | b'+' | b',' | b';' | b'='
                                | b':' | b'@' | b'%' | b'/'
                        )
                })
            {
                return Err(refuse("requête de redirection illisible"));
            }
            (head, Some(query.to_string()))
        }
        None => (url, None),
    };
    let (scheme, rest) = without_query
        .split_once("://")
        .ok_or_else(|| refuse("schéma absent"))?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "https" && scheme != "http" {
        return Err(refuse("HTTPS seulement"));
    }
    let (authority, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, "/"),
    };
    if authority.contains('@') {
        return Err(refuse("identifiant embarqué interdit"));
    }
    let (host, port) = if let Some(stripped) = authority.strip_prefix('[') {
        let (host, tail) = stripped
            .split_once(']')
            .ok_or_else(|| refuse("hôte IPv6 illisible"))?;
        // Entre crochets : une vraie adresse IPv6, rien
        // d'autre (pas un nom, pas une IPv4).
        if host.parse::<std::net::Ipv6Addr>().is_err() {
            return Err(refuse("hôte IPv6 illisible"));
        }
        let port = if tail.is_empty() {
            None
        } else {
            Some(
                tail.strip_prefix(':')
                    .and_then(|p| p.parse::<u16>().ok())
                    .filter(|p| *p != 0)
                    .ok_or_else(|| refuse("port illisible"))?,
            )
        };
        (host.to_ascii_lowercase(), port)
    } else {
        if authority.contains('[') || authority.contains(']') {
            return Err(refuse("hôte illisible"));
        }
        match authority.rsplit_once(':') {
            Some((host, port)) => (
                host.to_ascii_lowercase(),
                Some(
                    port.parse::<u16>()
                        .ok()
                        .filter(|p| *p != 0)
                        .ok_or_else(|| refuse("port illisible"))?,
                ),
            ),
            None => (authority.to_ascii_lowercase(), None),
        }
    };
    if host.is_empty() || !host.is_ascii() || !valid_hostname(&host) {
        return Err(refuse("hôte illisible"));
    }
    if path.is_empty() || !path.starts_with('/') || path.contains("//") {
        return Err(refuse("chemin illisible"));
    }
    let parsed = ParsedUrl {
        scheme,
        host,
        port,
        path: path.to_string(),
        query,
    };
    if parsed.scheme == "http" && !(allow_loopback_http && parsed.is_loopback()) {
        return Err(refuse("HTTPS seulement"));
    }
    // Hôte non public refusé même en HTTPS, sauf le
    // serveur de test de boucle locale (HTTP local).
    if is_non_public_host(&parsed.host)
        && !(allow_loopback_http && parsed.is_loopback())
    {
        return Err(refuse("hôte privé ou local interdit"));
    }
    Ok(parsed)
}

/// Résout une redirection ou un chemin relatif contre
/// l'URL courante, puis revalide tout (jamais de
/// déclassement HTTPS vers HTTP, jamais de schéma
/// exotique, jamais d'hôte privé). `allow_query` n'est
/// vrai que pour une cible de redirection : l'URL signée
/// d'un CDN, autre origine assumée (voir en-tête du
/// module), est alors acceptée telle quelle.
fn resolve_relative(
    current: &str,
    location: &str,
    allow_loopback_http: bool,
    allow_query: bool,
) -> Result<String, String> {
    let base = parse_url(current, allow_loopback_http, true)?;
    let location = location.trim();
    if location.is_empty()
        || location
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || c == '\\')
    {
        return Err("Redirection de mise à jour illisible : refusée.".into());
    }
    let candidate = if location.contains("://") {
        location.to_string()
    } else if let Some(rest) = location.strip_prefix("//") {
        format!("{}://{}", base.scheme, rest)
    } else if location.starts_with('/') {
        format!("{}{}", base.origin(), location)
    } else {
        let dir = match base.path.rfind('/') {
            Some(index) => &base.path[..=index],
            None => "/",
        };
        format!("{}{}{}", base.origin(), dir, location)
    };
    let parsed = parse_url(&candidate, allow_loopback_http, allow_query)?;
    if base.scheme == "https" && parsed.scheme != "https" {
        return Err(
            "Redirection de mise à jour vers HTTP refusée : rien téléchargé.".into(),
        );
    }
    Ok(candidate)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestFile {
    pub name: String,
    pub size: u64,
    pub sha256: [u8; 32],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    pub version: Version,
    pub channel: UpdateChannel,
    pub issued: u64,
    pub expires: u64,
    /// Préfixe relatif des fichiers, relatif au dossier du
    /// manifeste (jamais d'URL absolue dans le manifeste :
    /// un manifeste signé ne peut pas envoyer télécharger
    /// ailleurs que chez l'hébergeur configuré).
    pub base: String,
    pub notes: Vec<String>,
    pub files: Vec<ManifestFile>,
    pub manifest_url: String,
    /// Recopié de la configuration qui a vérifié la
    /// signature ; privé, jamais posé par l'interface.
    allow_loopback_http: bool,
}

impl Manifest {
    pub fn total_size(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }
    fn file_url(&self, name: &str) -> Result<String, String> {
        resolve_relative(
            &self.manifest_url,
            &format!("{}{}", self.base, name),
            self.allow_loopback_http,
            false,
        )
    }
    /// Hôte de l'adresse configurée, montré dans la
    /// confirmation (jamais l'URL complète ni une
    /// éventuelle requête de redirection). Les fichiers
    /// peuvent ensuite être redirigés vers un CDN HTTPS :
    /// dit dans la confirmation et l'aide des réglages.
    pub fn host_display(&self) -> String {
        parse_url(&self.manifest_url, self.allow_loopback_http, false)
            .map(|url| match url.port {
                Some(port) => format!("{}:{port}", url.host_display()),
                None => url.host_display(),
            })
            .unwrap_or_else(|_| "adresse configurée".to_string())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckOutcome {
    /// Rien de plus récent : silence au démarrage,
    /// « Pandia est à jour » en vérification manuelle.
    UpToDate,
    Available(Box<Manifest>),
    /// Manifeste authentique mais non proposable (canal,
    /// préversion en stable) : raison dite en manuel,
    /// silence au démarrage, jamais de boucle.
    Refused(String),
}

/// Préfixe de fichiers accepté par le client ; l'outil
/// de distribution valide avec exactement la même règle
/// avant de signer, jamais un manifeste né refusé.
pub fn valid_base(base: &str) -> bool {
    base.is_empty()
        || (base.ends_with('/')
            && !base.starts_with('/')
            && !base.contains("//")
            && !base.split('/').any(|part| part == ".." || part == ".")
            && base
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b'/')))
}

/// Texte du manifeste avant signature, forme canonique
/// produite par l'outil de distribution
/// (`examples/update_manifest.rs`) et relue strictement
/// ici. Toute ligne inconnue ou doublon = refus : un
/// champ futur exige un nouveau numéro de format.
pub fn build_manifest_text(
    version: &Version,
    channel: UpdateChannel,
    issued: u64,
    expires: u64,
    base: &str,
    notes: &[String],
    files: &[ManifestFile],
) -> String {
    let mut out = String::new();
    out.push_str("pandia-update-manifest 1\n");
    out.push_str(&format!("version: {version}\n"));
    out.push_str(&format!(
        "channel: {}\n",
        match channel {
            UpdateChannel::Stable => "stable",
            UpdateChannel::Beta => "beta",
        }
    ));
    out.push_str(&format!("issued: {issued}\n"));
    out.push_str(&format!("expires: {expires}\n"));
    if !base.is_empty() {
        out.push_str(&format!("base: {base}\n"));
    }
    for note in notes {
        out.push_str(&format!("note: {note}\n"));
    }
    for file in files {
        out.push_str(&format!(
            "file: {} {} {}\n",
            file.name,
            file.size,
            encode_hex(&file.sha256)
        ));
    }
    out
}

/// Vérifie la signature Ed25519 sur les octets exacts
/// avant le moindre champ, puis parse strictement et
/// juge version/canal/expiration. Un manifeste rejoué
/// ancien est borné par l'expiration signée et par la
/// version strictement supérieure exigée.
pub fn parse_and_verify(
    bytes: &[u8],
    config: &NetworkConfig,
    current: &Version,
    now_unix: u64,
) -> Result<CheckOutcome, String> {
    if bytes.len() as u64 > MAX_MANIFEST_BYTES {
        return Err("Manifeste de mise à jour trop gros : refusé, rien téléchargé.".into());
    }
    let text = std::str::from_utf8(bytes).map_err(|_| {
        "Manifeste de mise à jour illisible : refusé, rien téléchargé.".to_string()
    })?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let signature_at = text.rfind("\nsignature: ").ok_or_else(|| {
        "Manifeste de mise à jour sans signature : refusé, rien téléchargé.".to_string()
    })?;
    let signed = &text[..signature_at + 1];
    let signature_hex = text[signature_at + 1 + "signature: ".len()..].trim();
    let signature_bytes = decode_hex(signature_hex)
        .filter(|b| b.len() == 64)
        .ok_or_else(|| {
            "Signature du manifeste illisible : refusé, rien téléchargé.".to_string()
        })?;
    let signature = Signature::from_slice(&signature_bytes).map_err(|_| {
        "Signature du manifeste illisible : refusé, rien téléchargé.".to_string()
    })?;
    if !config
        .verifying_keys()?
        .iter()
        .any(|key| key.verify_strict(signed.as_bytes(), &signature).is_ok())
    {
        return Err(
            "Signature du manifeste invalide : refusé, rien téléchargé ni installé."
                .into(),
        );
    }

    let mut lines = signed.lines();
    if lines.next() != Some("pandia-update-manifest 1") {
        return Err("Format de manifeste inconnu : refusé, rien téléchargé.".into());
    }
    let mut version: Option<Version> = None;
    let mut channel: Option<UpdateChannel> = None;
    let mut issued: Option<u64> = None;
    let mut expires: Option<u64> = None;
    let mut base = String::new();
    let mut base_seen = false;
    let mut raw_notes: Vec<String> = Vec::new();
    let mut files: Vec<ManifestFile> = Vec::new();
    for line in lines {
        let (key, value) = line
            .split_once(": ")
            .ok_or_else(|| "Manifeste mal formé : refusé, rien téléchargé.".to_string())?;
        match key {
            "version" if version.is_none() => {
                version = Some(
                    parse_package_version(&format!("PandiaNeuf {value}")).ok_or_else(|| {
                        "Version du manifeste illisible : refusé, rien téléchargé."
                            .to_string()
                    })?,
                );
            }
            "channel" if channel.is_none() => {
                channel = Some(match value {
                    "stable" => UpdateChannel::Stable,
                    "beta" => UpdateChannel::Beta,
                    _ => {
                        return Err(
                            "Canal du manifeste inconnu : refusé, rien téléchargé.".into(),
                        )
                    }
                });
            }
            "issued" if issued.is_none() => {
                issued = Some(value.parse().map_err(|_| {
                    "Date du manifeste illisible : refusé, rien téléchargé.".to_string()
                })?);
            }
            "expires" if expires.is_none() => {
                expires = Some(value.parse().map_err(|_| {
                    "Expiration du manifeste illisible : refusé, rien téléchargé."
                        .to_string()
                })?);
            }
            "base" if !base_seen => {
                base_seen = true;
                if !valid_base(value) {
                    return Err(
                        "Préfixe de fichiers du manifeste refusé : rien téléchargé.".into(),
                    );
                }
                base = value.to_string();
            }
            "note" => {
                if raw_notes.len() >= 8 {
                    return Err("Trop de notes dans le manifeste : refusé.".into());
                }
                raw_notes.push(value.to_string());
            }
            "file" => {
                let parts: Vec<&str> = value.split(' ').collect();
                if parts.len() != 3 {
                    return Err("Ligne de fichier du manifeste mal formée : refusé.".into());
                }
                let (name, size, hash) = (parts[0], parts[1], parts[2]);
                if !REQUIRED_PACKAGE_FILES.contains(&name) && name != OPTIONAL_PACKAGE_FILE {
                    return Err(format!(
                        "Fichier « {name} » hors liste blanche dans le manifeste : refusé, rien téléchargé."
                    ));
                }
                if files.iter().any(|f: &ManifestFile| f.name == name) {
                    return Err("Fichier en double dans le manifeste : refusé.".into());
                }
                let size: u64 = size.parse().map_err(|_| {
                    "Taille de fichier du manifeste illisible : refusé.".to_string()
                })?;
                if size == 0 || size > MAX_FILE_BYTES {
                    return Err("Taille de fichier du manifeste hors bornes : refusé.".into());
                }
                let sha256: [u8; 32] = decode_hex(hash)
                    .filter(|b| b.len() == 32)
                    .and_then(|b| b.try_into().ok())
                    .ok_or_else(|| {
                        "Empreinte de fichier du manifeste illisible : refusé.".to_string()
                    })?;
                files.push(ManifestFile {
                    name: name.to_string(),
                    size,
                    sha256,
                });
            }
            _ => {
                return Err(format!(
                    "Champ « {key} » inconnu ou en double dans le manifeste : refusé, rien téléchargé."
                ));
            }
        }
    }
    let (Some(version), Some(channel), Some(issued), Some(expires)) =
        (version, channel, issued, expires)
    else {
        return Err("Manifeste incomplet : refusé, rien téléchargé.".into());
    };
    for required in REQUIRED_PACKAGE_FILES {
        if !files.iter().any(|f| f.name == *required) {
            return Err(format!(
                "Manifeste sans « {required} » : paquet incomplet refusé, rien téléchargé."
            ));
        }
    }
    if files.iter().map(|f| f.size).sum::<u64>() > MAX_TOTAL_BYTES {
        return Err("Paquet du manifeste trop gros : refusé, rien téléchargé.".into());
    }
    if issued > now_unix.saturating_add(86_400)
        || expires <= now_unix
        || expires <= issued
        || expires - issued > 400 * 86_400
    {
        return Err(
            "Manifeste expiré ou daté anormalement : refusé, rien téléchargé. La distribution doit en publier un frais."
                .into(),
        );
    }
    if channel != config.channel {
        return Ok(CheckOutcome::Refused(format!(
            "Manifeste du canal {} alors que Pandia suit le canal {} : rien téléchargé.",
            match channel {
                UpdateChannel::Stable => "stable",
                UpdateChannel::Beta => "bêta",
            },
            match config.channel {
                UpdateChannel::Stable => "stable",
                UpdateChannel::Beta => "bêta",
            }
        )));
    }
    if version <= *current {
        return Ok(CheckOutcome::UpToDate);
    }
    if !config.channel.accepts(&version) {
        return Ok(CheckOutcome::Refused(format!(
            "Version {version} en préversion : refusée en canal stable, rien téléchargé."
        )));
    }
    // Notes assainies par le même chemin que les notes du
    // paquet local (contrôles et marques bidi retirés,
    // bornes, déduplication), jamais rendues cliquables.
    let notes_text = format!(
        "PandiaNeuf {version}\n{}",
        raw_notes
            .iter()
            .map(|note| format!("- {note}"))
            .collect::<Vec<_>>()
            .join("\n")
    );
    let notes = parse_release_notes(&notes_text, &version);
    Ok(CheckOutcome::Available(Box::new(Manifest {
        version,
        channel,
        issued,
        expires,
        base,
        notes,
        files,
        manifest_url: config.manifest_url.clone(),
        allow_loopback_http: config.allow_loopback_http,
    })))
}

/// Re-jugement complet d'un manifeste déjà vérifié, au
/// moment de télécharger puis au moment d'installer : un
/// bandeau peut rester affiché des jours, les réglages
/// peuvent changer entre-temps. Expiration, version
/// strictement supérieure à l'actuelle, canal, adresse
/// et clé encore identiques à la configuration fraîche,
/// liste blanche et bornes revérifiées. Tout écart =
/// refus dit, l'appelant jette le manifeste en attente.
pub fn revalidate_pending(
    fresh_config: &NetworkConfig,
    manifest: &Manifest,
    current: &Version,
    now_unix: u64,
) -> Result<(), String> {
    let refuse = |why: String| -> String {
        format!("Mise à jour réseau en attente refusée ({why}) : relance la vérification, rien téléchargé ni installé.")
    };
    match fresh_config.validate() {
        Ok(true) => {}
        Ok(false) => return Err(refuse("canal réseau désactivé depuis".into())),
        Err(reason) => return Err(refuse(reason)),
    }
    if manifest.manifest_url != fresh_config.manifest_url
        || manifest.allow_loopback_http != fresh_config.allow_loopback_http
    {
        return Err(refuse("adresse de mise à jour changée depuis".into()));
    }
    if manifest.channel != fresh_config.channel
        || !fresh_config.channel.accepts(&manifest.version)
    {
        return Err(refuse("canal de mise à jour changé depuis".into()));
    }
    if manifest.version <= *current {
        return Err(refuse(format!(
            "version {} pas plus récente que l'actuelle {current}",
            manifest.version
        )));
    }
    if manifest.issued > now_unix.saturating_add(86_400)
        || manifest.expires <= now_unix
        || manifest.expires <= manifest.issued
        || manifest.expires - manifest.issued > 400 * 86_400
    {
        return Err(refuse("manifeste expiré depuis la vérification".into()));
    }
    if !valid_base(&manifest.base) {
        return Err(refuse("préfixe de fichiers invalide".into()));
    }
    let mut seen: Vec<&str> = Vec::new();
    for file in &manifest.files {
        if !REQUIRED_PACKAGE_FILES.contains(&file.name.as_str())
            && file.name != OPTIONAL_PACKAGE_FILE
        {
            return Err(refuse(format!("fichier « {} » hors liste blanche", file.name)));
        }
        if seen.contains(&file.name.as_str()) {
            return Err(refuse("fichier en double".into()));
        }
        seen.push(&file.name);
        if file.size == 0 || file.size > MAX_FILE_BYTES {
            return Err(refuse("taille de fichier hors bornes".into()));
        }
    }
    for required in REQUIRED_PACKAGE_FILES {
        if !seen.contains(required) {
            return Err(refuse(format!("paquet sans « {required} »")));
        }
    }
    if manifest.total_size() > MAX_TOTAL_BYTES {
        return Err(refuse("paquet trop gros".into()));
    }
    Ok(())
}

/// Vrai si la vérification automatique de démarrage est
/// due : jamais faite, intervalle écoulé, ou horloge
/// revenue en arrière de plus d'un intervalle (on
/// revérifie et on réécrit la trace, jamais bloqué par
/// une date future).
pub fn startup_check_due(last_check_unix: Option<u64>, now_unix: u64) -> bool {
    match last_check_unix {
        None => true,
        Some(last) if last > now_unix => {
            last - now_unix > STARTUP_CHECK_MIN_INTERVAL_SECS
        }
        Some(last) => now_unix - last >= STARTUP_CHECK_MIN_INTERVAL_SECS,
    }
}

/// Verrou « une seule opération réseau à la fois » à
/// libération garantie : le garde libère en tombant,
/// y compris pendant un déroulement de panique ou si la
/// fermeture envoyée à la boucle d'événements est jetée
/// sans être exécutée. Un booléen posé à la main, lui,
/// restait coincé à vrai pour toute la session.
pub struct BusyFlag(AtomicBool);

pub struct BusyGuard<'a>(&'a BusyFlag);

impl BusyFlag {
    pub const fn new() -> Self {
        Self(AtomicBool::new(false))
    }
    pub fn try_acquire(&self) -> Option<BusyGuard<'_>> {
        if self.0.swap(true, Ordering::AcqRel) {
            None
        } else {
            Some(BusyGuard(self))
        }
    }
    pub fn is_busy(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

impl Drop for BusyGuard<'_> {
    fn drop(&mut self) {
        self.0 .0.store(false, Ordering::Release);
    }
}

/// Délai global d'un fichier, redirections comprises :
/// plancher généreux plus un débit minimal supposé très
/// bas, plafonné. Un serveur qui goutte un octet par
/// lecture finit par dépasser ce délai et être coupé,
/// au lieu de bloquer le téléchargement sans fin.
pub fn file_deadline_secs(size: u64) -> u64 {
    (120 + size / 32_768).min(2 * 3600)
}

/// Empreintes signées transmises au relais
/// d'installation par variable d'environnement
/// (`nom=hex;…`, noms de la liste blanche et
/// hexadécimal seulement : rien à échapper).
pub fn expected_hashes_env(manifest: &Manifest) -> String {
    manifest
        .files
        .iter()
        .map(|file| format!("{}={}", file.name, encode_hex(&file.sha256)))
        .collect::<Vec<_>>()
        .join(";")
}

/// Préfixe PowerShell du relais pour un paquet réseau :
/// attend la fermeture de Pandia (même borne que le
/// relais éprouvé), puis revérifie CHAQUE fichier du
/// staging contre les empreintes du manifeste signé
/// reçues par l'environnement, avant que `update.ps1`
/// ne touche à l'installation. Ferme ainsi la fenêtre
/// entre la dernière vérification dans Pandia et
/// l'application du paquet. Limite honnête : entre cette
/// revérification et la copie par `update.ps1` il reste
/// un instant, couvert par la revérification SHA256
/// interne de `update.ps1` ; un attaquant déjà capable
/// d'écrire dans le dossier de données de l'utilisateur
/// pendant cet instant est hors du modèle (même compte).
/// Chemins et empreintes par variables d'environnement
/// uniquement, jamais interpolés.
pub const RELAY_VERIFY_SCRIPT: &str = "\
try {\n\
  $deadline = (Get-Date).AddSeconds(120)\n\
  while ((Get-Date) -lt $deadline) {\n\
    $p = Get-Process -Id ([int]$env:PANDIA_UPDATE_PID) -ErrorAction SilentlyContinue\n\
    if (-not $p) { break }\n\
    $path = $null\n\
    try { $path = $p.Path } catch { $path = $null }\n\
    if ($path -and $path -ne $env:PANDIA_UPDATE_EXE) { break }\n\
    Start-Sleep -Milliseconds 250\n\
  }\n\
  foreach ($pair in ($env:PANDIA_UPDATE_EXPECTED_SHA256 -split ';')) {\n\
    if (-not $pair) { continue }\n\
    $name, $expected = $pair -split '=', 2\n\
    $file = Join-Path $env:PANDIA_UPDATE_PACKAGE $name\n\
    $item = Get-Item -LiteralPath $file -Force -ErrorAction Stop\n\
    if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw \"Fichier de mise a jour detourne par un lien : $name. Rien modifie.\" }\n\
    $actual = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLowerInvariant()\n\
    if ($actual -ne $expected) { throw \"Empreinte du manifeste signe differente pour $name : rien modifie.\" }\n\
  }\n\
} catch {\n\
  Write-Host ''\n\
  Write-Host \"Mise a jour Pandia : $($_.Exception.Message)\" -ForegroundColor Red\n\
  Write-Host 'Rien n''a ete modifie. Appuie sur Entree pour fermer.'\n\
  [void](Read-Host)\n\
  Remove-Item -LiteralPath $env:PANDIA_UPDATE_SCRIPT -Force -ErrorAction SilentlyContinue\n\
  exit 1\n\
}\n";

/// Nettoie les stagings des versions plus anciennes
/// sous `update-download/` : seuls les dossiers dont le
/// nom est une version strictement inférieure à celle à
/// garder (un paquet plus récent déjà téléchargé n'est
/// jamais jeté), jamais un lien (on ne suit pas, on ne
/// supprime pas la cible), jamais autre chose. Échecs
/// ignorés : le ménage ne bloque jamais une mise à jour.
pub fn clean_old_staging(parent: &Path, keep_version: &Version) {
    let Ok(entries) = std::fs::read_dir(parent) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let Ok(meta) = std::fs::symlink_metadata(entry.path()) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_dir() {
            continue;
        }
        match Version::parse(&name) {
            Some(version) if version < *keep_version => {
                let _ = std::fs::remove_dir_all(entry.path());
            }
            _ => {}
        }
    }
}

/// Espace libre du volume portant `dir` (ou son premier
/// ancêtre existant), `None` si le système ne répond
/// pas : l'appelant continue alors sans ce contrôle, le
/// téléchargement échouera honnêtement à l'écriture.
fn free_space_bytes(dir: &Path) -> Option<u64> {
    let mut probe = dir;
    while !probe.exists() {
        probe = probe.parent()?;
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "kernel32")]
        extern "system" {
            fn GetDiskFreeSpaceExW(
                directory: *const u16,
                free_to_caller: *mut u64,
                total: *mut u64,
                total_free: *mut u64,
            ) -> i32;
        }
        let wide: Vec<u16> = probe
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut free: u64 = 0;
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                wide.as_ptr(),
                &mut free,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        (ok != 0).then_some(free)
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let c_path = std::ffi::CString::new(probe.as_os_str().as_bytes()).ok()?;
        let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statvfs(c_path.as_ptr(), &mut stat) } != 0 {
            return None;
        }
        Some((stat.f_bavail as u64).saturating_mul(stat.f_frsize as u64))
    }
    #[cfg(not(any(windows, unix)))]
    {
        let _ = probe;
        None
    }
}

/// Refuse avant de télécharger si l'espace libre connu
/// ne couvre pas les octets restants plus une marge :
/// mieux vaut le dire tout de suite qu'échouer au
/// milieu du paquet.
pub fn ensure_disk_space(dir: &Path, needed: u64) -> Result<(), String> {
    if let Some(free) = free_space_bytes(dir) {
        let margin = 64 * 1024 * 1024;
        if free < needed.saturating_add(margin) {
            return Err(format!(
                "Espace disque insuffisant pour la mise à jour : environ {} Mo nécessaires, {} Mo libres. Rien téléchargé ni installé.",
                needed / (1024 * 1024) + 64,
                free / (1024 * 1024)
            ));
        }
    }
    Ok(())
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FetchMeta {
    pub status: u16,
    /// (début, fin incluse, total) de `Content-Range`.
    pub content_range: Option<(u64, u64, u64)>,
    pub location: Option<String>,
}

/// Transport injectable : la preuve locale branche un vrai
/// serveur HTTP de boucle locale, la production le client
/// HTTPS. Contrat : `sink` n'est appelé que pour 200/206,
/// jamais pour une redirection ou une erreur, et
/// l'annulation est honorée entre les morceaux, et
/// `deadline` borne la requête entière (connexion,
/// en-têtes et corps) : dépassée, erreur honnête.
pub trait Transport {
    fn fetch(
        &self,
        url: &str,
        range_from: Option<u64>,
        cancel: &AtomicBool,
        deadline: std::time::Instant,
        sink: &mut dyn FnMut(&[u8]) -> Result<(), String>,
    ) -> Result<FetchMeta, String>;
}

/// Client HTTPS de production : TLS du système (Schannel
/// sous Windows, validation de certificat par l'OS),
/// redirections manuelles bornées, délais finis, aucun
/// cookie, aucun en-tête personnel.
pub struct UreqTransport {
    agent: ureq::Agent,
}

impl UreqTransport {
    /// Production : HTTPS seulement, sans exception
    /// accessible depuis le binaire livré.
    pub fn new() -> Self {
        Self::build(false)
    }

    /// Preuve locale de boucle uniquement, compilée
    /// seulement pour les tests de ce module.
    #[cfg(test)]
    fn loopback_for_test() -> Self {
        Self::build(true)
    }

    fn build(allow_loopback_http: bool) -> Self {
        let agent = ureq::AgentBuilder::new()
            .https_only(!allow_loopback_http)
            .redirects(0)
            .timeout_connect(std::time::Duration::from_secs(10))
            .timeout_read(std::time::Duration::from_secs(15))
            .timeout_write(std::time::Duration::from_secs(10))
            .user_agent(USER_AGENT)
            .build();
        Self { agent }
    }
}

impl Transport for UreqTransport {
    fn fetch(
        &self,
        url: &str,
        range_from: Option<u64>,
        cancel: &AtomicBool,
        deadline: std::time::Instant,
        sink: &mut dyn FnMut(&[u8]) -> Result<(), String>,
    ) -> Result<FetchMeta, String> {
        if cancel.load(Ordering::Acquire) {
            return Err("Téléchargement annulé : rien installé.".into());
        }
        let remaining = deadline
            .checked_duration_since(std::time::Instant::now())
            .filter(|left| !left.is_zero())
            .ok_or_else(|| {
                "Délai de mise à jour dépassé : rien installé, la reprise repartira des morceaux déjà reçus."
                    .to_string()
            })?;
        // Délai global ureq : connexion, en-têtes et corps
        // entiers, pas seulement chaque lecture. Un serveur
        // qui goutte est coupé à l'échéance du fichier.
        let mut request = self
            .agent
            .get(url)
            .timeout(remaining)
            .set("Accept", "*/*");
        if let Some(from) = range_from {
            request = request.set("Range", &format!("bytes={from}-"));
        }
        let response = match request.call() {
            Ok(response) => response,
            Err(ureq::Error::Status(status, response)) => {
                return Ok(FetchMeta {
                    status,
                    content_range: parse_content_range(response.header("content-range")),
                    location: response.header("location").map(str::to_string),
                });
            }
            Err(ureq::Error::Transport(error)) => {
                return Err(format!(
                    "Réseau de mise à jour injoignable ({}) : rien téléchargé, réessaie plus tard.",
                    error.kind()
                ));
            }
        };
        let meta = FetchMeta {
            status: response.status(),
            content_range: parse_content_range(response.header("content-range")),
            location: response.header("location").map(str::to_string),
        };
        if meta.status != 200 && meta.status != 206 {
            return Ok(meta);
        }
        let mut reader = response.into_reader();
        let mut buffer = [0u8; 64 * 1024];
        loop {
            if cancel.load(Ordering::Acquire) {
                return Err("Téléchargement annulé : rien installé.".into());
            }
            if std::time::Instant::now() >= deadline {
                return Err(
                    "Délai de mise à jour dépassé : rien installé, la reprise repartira des morceaux déjà reçus."
                        .into(),
                );
            }
            let read = reader.read(&mut buffer).map_err(|_| {
                "Téléchargement interrompu en cours de route : rien installé, la reprise repartira du morceau déjà reçu."
                    .to_string()
            })?;
            if read == 0 {
                break;
            }
            sink(&buffer[..read])?;
        }
        Ok(meta)
    }
}

/// `Content-Range: bytes début-fin/total` strict :
/// nombres canoniques sans signe ni espace, début ≤ fin
/// < total, total non nul. Toute forme tordue (dont
/// `fin = u64::MAX`, qui déborderait un `fin + 1`) vaut
/// absence d'en-tête, donc refus de la reprise.
fn parse_content_range(header: Option<&str>) -> Option<(u64, u64, u64)> {
    let rest = header?.strip_prefix("bytes ")?;
    let (range, total) = rest.split_once('/')?;
    let (start, end) = range.split_once('-')?;
    let number = |text: &str| -> Option<u64> {
        if text.is_empty()
            || !text.bytes().all(|b| b.is_ascii_digit())
            || (text.len() > 1 && text.starts_with('0'))
        {
            return None;
        }
        text.parse().ok()
    };
    let (start, end, total) = (number(start)?, number(end)?, number(total)?);
    if total == 0 || start > end || end >= total {
        return None;
    }
    Some((start, end, total))
}

/// Suit les redirections à la main : HTTPS seulement,
/// bornées, `Range` conservé, délai global partagé par
/// toutes les étapes. L'URL de départ n'a jamais de
/// requête ; seule une cible de redirection peut en
/// porter une (URL signée CDN, autre origine assumée),
/// jamais vers un hôte privé ou local. Le corps d'une
/// redirection n'atteint jamais `sink` (contrat du
/// transport).
fn fetch_following(
    transport: &dyn Transport,
    url: &str,
    range_from: Option<u64>,
    allow_loopback_http: bool,
    cancel: &AtomicBool,
    deadline: std::time::Instant,
    sink: &mut dyn FnMut(&[u8]) -> Result<(), String>,
) -> Result<FetchMeta, String> {
    let mut current = url.to_string();
    let mut redirected = false;
    for _ in 0..=MAX_REDIRECTS {
        parse_url(&current, allow_loopback_http, redirected)?;
        if std::time::Instant::now() >= deadline {
            return Err(
                "Délai de mise à jour dépassé : rien installé, la reprise repartira des morceaux déjà reçus."
                    .into(),
            );
        }
        let meta = transport.fetch(&current, range_from, cancel, deadline, sink)?;
        if matches!(meta.status, 301 | 302 | 303 | 307 | 308) {
            let Some(location) = &meta.location else {
                return Err("Redirection de mise à jour sans destination : refusée.".into());
            };
            current = resolve_relative(&current, location, allow_loopback_http, true)?;
            redirected = true;
            continue;
        }
        return Ok(meta);
    }
    Err("Trop de redirections de mise à jour : refusé, rien téléchargé.".into())
}

/// Vérification complète : manifeste borné, signature
/// vérifiée avant tout champ, verdict honnête. Une seule
/// tentative, aucun réessai automatique.
pub fn check(
    config: &NetworkConfig,
    current: &Version,
    now_unix: u64,
    transport: &dyn Transport,
    cancel: &AtomicBool,
) -> Result<CheckOutcome, String> {
    if !config.validate()? {
        return Err("Canal de mise à jour réseau non configuré.".into());
    }
    let mut bytes: Vec<u8> = Vec::new();
    let meta = fetch_following(
        transport,
        &config.manifest_url,
        None,
        config.allow_loopback_http,
        cancel,
        std::time::Instant::now()
            + std::time::Duration::from_secs(MANIFEST_DEADLINE_SECS),
        &mut |chunk| {
            if bytes.len() as u64 + chunk.len() as u64 > MAX_MANIFEST_BYTES {
                return Err(
                    "Manifeste de mise à jour trop gros : refusé, rien téléchargé.".into(),
                );
            }
            bytes.extend_from_slice(chunk);
            Ok(())
        },
    )?;
    if meta.status != 200 {
        return Err(format!(
            "Serveur de mise à jour : réponse {} pour le manifeste, rien téléchargé.",
            meta.status
        ));
    }
    parse_and_verify(&bytes, config, current, now_unix)
}

fn refuse_symlink(path: &Path) -> Result<(), String> {
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            return Err(
                "Dossier de téléchargement de mise à jour détourné par un lien : refusé, rien installé."
                    .into(),
            );
        }
    }
    Ok(())
}

/// Télécharge le paquet signé dans le staging (reprenable
/// entre sessions : `<nom>.part` conservé après coupure
/// ou annulation, jamais réutilisé sans re-vérification
/// complète du fichier fini), puis revérifie chaque
/// empreinte et la cohérence VERSION/SHA256SUMS avant de
/// rendre la main au flux `update.ps1` existant, qui
/// revérifiera encore avant de toucher à l'installation.
/// Le manifeste en attente est re-jugé ici même
/// (expiration, version, canal, configuration fraîche)
/// et l'espace disque contrôlé avant le premier octet.
#[allow(clippy::too_many_arguments)]
pub fn download(
    config: &NetworkConfig,
    manifest: &Manifest,
    current: &Version,
    now_unix: u64,
    staging_dir: &Path,
    transport: &dyn Transport,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<PathBuf, String> {
    revalidate_pending(config, manifest, current, now_unix)?;
    let already_present: u64 = manifest
        .files
        .iter()
        .map(|file| {
            let final_len = std::fs::metadata(staging_dir.join(&file.name))
                .map(|m| m.len())
                .unwrap_or(0);
            let part_len =
                std::fs::metadata(staging_dir.join(format!("{}.part", file.name)))
                    .map(|m| m.len())
                    .unwrap_or(0);
            final_len.max(part_len).min(file.size)
        })
        .sum();
    // Octets restants à télécharger, plus la taille du
    // paquet pour la sauvegarde que le relais fera de
    // l'installation actuelle avant de remplacer.
    ensure_disk_space(
        staging_dir,
        manifest
            .total_size()
            .saturating_sub(already_present)
            .saturating_add(manifest.total_size()),
    )?;
    download_inner(config, manifest, staging_dir, transport, cancel, progress, true)
}

#[allow(clippy::too_many_arguments)]
fn download_inner(
    config: &NetworkConfig,
    manifest: &Manifest,
    staging_dir: &Path,
    transport: &dyn Transport,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64, u64),
    verify_final: bool,
) -> Result<PathBuf, String> {
    refuse_symlink(staging_dir)?;
    std::fs::create_dir_all(staging_dir).map_err(|e| {
        format!("Dossier de téléchargement impossible à créer ({e}) : rien installé.")
    })?;
    refuse_symlink(staging_dir)?;
    let total = manifest.total_size();
    // Progression honnête dès l'entrée : les fichiers déjà
    // finis et vérifiés (reprise de session) comptent, la
    // barre ne repart jamais en arrière.
    let mut done: u64 = manifest
        .files
        .iter()
        .filter(|file| {
            let path = staging_dir.join(&file.name);
            path.is_file()
                && std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0) == file.size
                && sha256_file(&path).map(|h| h == file.sha256).unwrap_or(false)
        })
        .map(|file| file.size)
        .sum();
    progress(done, total);
    for file in &manifest.files {
        if cancel.load(Ordering::Acquire) {
            return Err(
                "Téléchargement annulé : rien installé, la reprise repartira des morceaux déjà reçus."
                    .into(),
            );
        }
        let final_path = staging_dir.join(&file.name);
        let part_path = staging_dir.join(format!("{}.part", file.name));
        refuse_symlink(&final_path)?;
        refuse_symlink(&part_path)?;
        if final_path.is_file()
            && std::fs::metadata(&final_path).map(|m| m.len()).unwrap_or(0) == file.size
            && sha256_file(&final_path)? == file.sha256
        {
            progress(done, total);
            continue;
        }
        if final_path.exists() {
            std::fs::remove_file(&final_path).map_err(|e| {
                format!("Ancien morceau de mise à jour impossible à retirer ({e}).")
            })?;
        }
        let mut offset = std::fs::metadata(&part_path).map(|m| m.len()).unwrap_or(0);
        if offset > file.size {
            offset = 0;
        }
        if offset == file.size && offset > 0 {
            if sha256_file(&part_path)? == file.sha256 {
                std::fs::rename(&part_path, &final_path).map_err(|e| {
                    format!("Paquet téléchargé impossible à finaliser ({e}).")
                })?;
                done += file.size;
                progress(done, total);
                continue;
            }
            offset = 0;
        }
        let url = manifest.file_url(&file.name)?;
        let mut handle = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .open(&part_path)
            .map_err(|e| format!("Morceau de mise à jour impossible à écrire ({e})."))?;
        if offset == 0 {
            handle.set_len(0).map_err(|e| e.to_string())?;
        }
        use std::io::{Seek, SeekFrom};
        handle
            .seek(SeekFrom::Start(offset))
            .map_err(|e| e.to_string())?;
        let mut written = offset;
        let base_done = done;
        let mut overflow = false;
        // Borne d'écriture : taille signée, plus l'offset
        // en reprise — un serveur qui refuse Range renvoie
        // le fichier entier (200) avant qu'on connaisse le
        // statut ; ce corps sera jeté, pas installé.
        let write_cap = file.size + offset;
        let meta = {
            let mut sink = |chunk: &[u8]| -> Result<(), String> {
                if written + chunk.len() as u64 > write_cap {
                    overflow = true;
                    return Err(
                        "Serveur de mise à jour : fichier plus gros que le manifeste signé, refusé."
                            .into(),
                    );
                }
                handle
                    .write_all(chunk)
                    .map_err(|e| format!("Écriture du paquet impossible ({e}) : rien installé."))?;
                written += chunk.len() as u64;
                progress((base_done + written).min(total), total);
                Ok(())
            };
            fetch_following(
                transport,
                &url,
                (offset > 0).then_some(offset),
                config.allow_loopback_http,
                cancel,
                std::time::Instant::now()
                    + std::time::Duration::from_secs(file_deadline_secs(file.size)),
                &mut sink,
            )
        };
        let meta = match meta {
            Ok(meta) => meta,
            Err(error) => {
                drop(handle);
                if overflow {
                    let _ = std::fs::remove_file(&part_path);
                }
                return Err(error);
            }
        };
        // Reprise refusée par le serveur (200 au lieu de
        // 206) : le corps reçu à la mauvaise position est
        // jeté avec le partiel, le fichier repart de zéro
        // proprement, une seule fois (offset nul ensuite).
        if offset > 0 && meta.status == 200 {
            drop(handle);
            let _ = std::fs::remove_file(&part_path);
            return download_restart_file(
                config, manifest, staging_dir, transport, cancel, progress, file, done, total,
            )
            .and_then(|()| {
                // Fichiers restants par le chemin ordinaire :
                // ceux déjà finis et vérifiés sont sautés,
                // aucune logique dupliquée.
                download_inner(
                    config, manifest, staging_dir, transport, cancel, progress, true,
                )
            });
        }
        if meta.status != 200 && meta.status != 206 {
            drop(handle);
            return Err(format!(
                "Serveur de mise à jour : réponse {} pour « {} », rien installé.",
                meta.status, file.name
            ));
        }
        // 206 toujours jugé, reprise ou non : la plage
        // annoncée doit être exactement [offset, taille).
        // `checked_add` : un `fin` à u64::MAX est refusé
        // par le parseur, jamais débordé ici.
        if meta.status == 206 {
            match meta.content_range {
                Some((start, end, range_total))
                    if start == offset
                        && end.checked_add(1) == Some(file.size)
                        && range_total == file.size => {}
                _ => {
                    drop(handle);
                    return Err(
                        "Reprise de téléchargement incohérente avec le manifeste signé : refusée, rien installé."
                            .into(),
                    );
                }
            }
        }
        handle
            .sync_all()
            .map_err(|e| format!("Paquet téléchargé impossible à consolider ({e})."))?;
        drop(handle);
        if written != file.size {
            if written > file.size {
                let _ = std::fs::remove_file(&part_path);
                return Err(format!(
                    "Serveur de mise à jour : « {} » plus gros que le manifeste signé, morceau jeté, rien installé.",
                    file.name
                ));
            }
            return Err(format!(
                "Téléchargement incomplet de « {} » ({written} octets sur {}) : rien installé, la reprise repartira de là.",
                file.name, file.size
            ));
        }
        if sha256_file(&part_path)? != file.sha256 {
            let _ = std::fs::remove_file(&part_path);
            return Err(format!(
                "Empreinte SHA-256 de « {} » différente du manifeste signé : morceau jeté, rien installé.",
                file.name
            ));
        }
        std::fs::rename(&part_path, &final_path)
            .map_err(|e| format!("Paquet téléchargé impossible à finaliser ({e})."))?;
        done += file.size;
        progress(done, total);
    }
    if verify_final {
        verify_staging(manifest, staging_dir)?;
    }
    progress(total, total);
    Ok(staging_dir.to_path_buf())
}

/// Reprise refusée : retélécharge ce fichier depuis zéro
/// (partiel déjà retiré), sans boucle — un second 200
/// avec reprise serait traité comme un téléchargement
/// complet ordinaire puisque l'offset vaut alors zéro.
#[allow(clippy::too_many_arguments)]
fn download_restart_file(
    config: &NetworkConfig,
    manifest: &Manifest,
    staging_dir: &Path,
    transport: &dyn Transport,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64, u64),
    file: &ManifestFile,
    done_before: u64,
    total: u64,
) -> Result<(), String> {
    let single = Manifest {
        files: vec![file.clone()],
        ..manifest.clone()
    };
    let mut shifted = |done: u64, _total: u64| progress(done_before + done, total);
    download_inner(
        config, &single, staging_dir, transport, cancel, &mut shifted, false,
    )?;
    Ok(())
}

/// Re-vérification finale du staging complet, juste avant
/// confirmation : empreintes du manifeste signé, version
/// du paquet et sommes internes cohérentes entre elles.
pub fn verify_staging(manifest: &Manifest, staging_dir: &Path) -> Result<(), String> {
    refuse_symlink(staging_dir)?;
    // Rien d'autre que les fichiers signés dans le
    // staging : un fichier étranger ou un partiel
    // oublié fait refuser plutôt qu'installer un paquet
    // différent de celui qui a été vérifié.
    let entries = std::fs::read_dir(staging_dir).map_err(|_| {
        "Dossier du paquet téléchargé illisible : rien installé.".to_string()
    })?;
    for entry in entries {
        let entry = entry.map_err(|_| {
            "Dossier du paquet téléchargé illisible : rien installé.".to_string()
        })?;
        let name = entry.file_name().to_string_lossy().to_string();
        if !manifest.files.iter().any(|file| file.name == name) {
            return Err(format!(
                "Fichier étranger « {name} » dans le paquet téléchargé : rien installé."
            ));
        }
    }
    for file in &manifest.files {
        let path = staging_dir.join(&file.name);
        refuse_symlink(&path)?;
        if !path.is_file()
            || std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0) != file.size
            || sha256_file(&path)? != file.sha256
        {
            return Err(format!(
                "Paquet téléchargé incohérent (« {} ») : rien installé.",
                file.name
            ));
        }
    }
    let version_text = std::fs::read_to_string(staging_dir.join("VERSION.txt"))
        .map_err(|_| "VERSION.txt du paquet téléchargé illisible : rien installé.".to_string())?;
    if parse_package_version(&version_text) != Some(manifest.version.clone()) {
        return Err(
            "Version du paquet téléchargé différente du manifeste signé : rien installé."
                .into(),
        );
    }
    let sums = std::fs::read_to_string(staging_dir.join("SHA256SUMS.txt")).map_err(|_| {
        "SHA256SUMS.txt du paquet téléchargé illisible : rien installé.".to_string()
    })?;
    // Sommes internes exactement concordantes : chaque
    // fichier signé hors SHA256SUMS lui-même, une fois,
    // aucune ligne en trop ni en double.
    let mut expected: Vec<String> = manifest
        .files
        .iter()
        .filter(|file| file.name != "SHA256SUMS.txt")
        .map(|file| format!("{}  {}", encode_hex(&file.sha256), file.name))
        .collect();
    let mut actual: Vec<String> = sums
        .lines()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .collect();
    expected.sort();
    actual.sort();
    if actual != expected {
        return Err(
            "Sommes internes du paquet incohérentes avec le manifeste signé : rien installé."
                .into(),
        );
    }
    Ok(())
}

pub fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use std::collections::HashMap;
    use std::sync::Mutex;

    const NOW: u64 = 1_800_000_000;

    fn v(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    /// Clé de test jetable générée en mémoire à chaque
    /// test (aléa système), jamais écrite ni commitée.
    fn test_key() -> SigningKey {
        let mut seed = [0u8; 32];
        getrandom::fill(&mut seed).expect("aléa système");
        SigningKey::from_bytes(&seed)
    }

    fn package_files(version: &str) -> Vec<(String, Vec<u8>)> {
        let mut files: Vec<(String, Vec<u8>)> = REQUIRED_PACKAGE_FILES
            .iter()
            .map(|name| {
                let content = if *name == "VERSION.txt" {
                    format!("PandiaNeuf {version}\n").into_bytes()
                } else if *name == "SHA256SUMS.txt" {
                    Vec::new() // rempli ci-dessous
                } else {
                    format!("contenu de preuve {name} {version}").into_bytes()
                };
                (name.to_string(), content)
            })
            .collect();
        files.push((
            OPTIONAL_PACKAGE_FILE.to_string(),
            format!("PandiaNeuf {version}\n- Nouveauté de preuve\n").into_bytes(),
        ));
        let sums = files
            .iter()
            .filter(|(name, _)| name != "SHA256SUMS.txt")
            .map(|(name, content)| format!("{}  {}", sha256_hex(content), name))
            .collect::<Vec<_>>()
            .join("\n")
            + "\n";
        for (name, content) in &mut files {
            if name == "SHA256SUMS.txt" {
                *content = sums.clone().into_bytes();
            }
        }
        files
    }

    fn signed_manifest(
        key: &SigningKey,
        version: &str,
        channel: UpdateChannel,
        files: &[(String, Vec<u8>)],
    ) -> Vec<u8> {
        let manifest_files: Vec<ManifestFile> = files
            .iter()
            .map(|(name, content)| ManifestFile {
                name: name.clone(),
                size: content.len() as u64,
                sha256: Sha256::digest(content).into(),
            })
            .collect();
        let text = build_manifest_text(
            &v(version),
            channel,
            NOW - 3600,
            NOW + 30 * 86_400,
            "files/",
            &["Nouveauté de preuve".to_string()],
            &manifest_files,
        );
        let signature = key.sign(text.as_bytes());
        format!("{text}signature: {}\n", encode_hex(&signature.to_bytes())).into_bytes()
    }

    fn config_for(key: &SigningKey) -> NetworkConfig {
        NetworkConfig {
            manifest_url: "https://mises-a-jour.exemple.invalid/pandia/stable.txt".into(),
            channel: UpdateChannel::Stable,
            public_key_hex: encode_hex(key.verifying_key().as_bytes()),
            allow_loopback_http: false,
        }
    }

    #[test]
    fn manifeste_signe_verifie_et_juge() {
        let key = test_key();
        let files = package_files("0.2.0");
        let bytes = signed_manifest(&key, "0.2.0", UpdateChannel::Stable, &files);
        let config = config_for(&key);
        match parse_and_verify(&bytes, &config, &v("0.1.0"), NOW).unwrap() {
            CheckOutcome::Available(manifest) => {
                assert_eq!(manifest.version, v("0.2.0"));
                assert_eq!(manifest.notes, vec!["Nouveauté de preuve".to_string()]);
                assert_eq!(
                    manifest.file_url("PandiaNeuf.exe").unwrap(),
                    "https://mises-a-jour.exemple.invalid/pandia/files/PandiaNeuf.exe"
                );
            }
            other => panic!("attendu Available, reçu {other:?}"),
        }
        // Même version / plus ancien : à jour, jamais de
        // retour en arrière proposé.
        assert_eq!(
            parse_and_verify(&bytes, &config, &v("0.2.0"), NOW).unwrap(),
            CheckOutcome::UpToDate
        );
        assert_eq!(
            parse_and_verify(&bytes, &config, &v("0.3.0"), NOW).unwrap(),
            CheckOutcome::UpToDate
        );
        // Altération d'un octet signé : refus avant tout.
        let mut tampered = bytes.clone();
        let at = tampered.windows(5).position(|w| w == b"0.2.0").unwrap();
        tampered[at] = b'9';
        assert!(parse_and_verify(&tampered, &config, &v("0.1.0"), NOW)
            .unwrap_err()
            .contains("Signature"));
        // Autre clé : refus.
        let other = config_for(&test_key());
        assert!(parse_and_verify(&bytes, &other, &v("0.1.0"), NOW).is_err());
        // Rotation : ancienne + nouvelle clés acceptées.
        let mut rotation = config.clone();
        rotation.public_key_hex = format!(
            "{},{}",
            encode_hex(test_key().verifying_key().as_bytes()),
            config.public_key_hex
        );
        assert!(matches!(
            parse_and_verify(&bytes, &rotation, &v("0.1.0"), NOW).unwrap(),
            CheckOutcome::Available(_)
        ));
        // Expiré : refus dit, rejeu borné.
        assert!(parse_and_verify(&bytes, &config, &v("0.1.0"), NOW + 31 * 86_400)
            .unwrap_err()
            .contains("expiré"));
        // Sans signature : refus.
        let unsigned = String::from_utf8(bytes.clone()).unwrap();
        let unsigned = unsigned.split("signature:").next().unwrap().as_bytes();
        assert!(parse_and_verify(unsigned, &config, &v("0.1.0"), NOW).is_err());
    }

    #[test]
    fn canal_et_preversion_juges() {
        let key = test_key();
        let config = config_for(&key);
        // Préversion en canal stable : refusée proprement.
        let beta_files = package_files("0.2.0-beta.1");
        let beta = signed_manifest(&key, "0.2.0-beta.1", UpdateChannel::Stable, &beta_files);
        assert!(matches!(
            parse_and_verify(&beta, &config, &v("0.1.0"), NOW).unwrap(),
            CheckOutcome::Refused(_)
        ));
        // Manifeste bêta lu en stable : refus de canal.
        let beta_channel =
            signed_manifest(&key, "0.2.0-beta.1", UpdateChannel::Beta, &beta_files);
        assert!(matches!(
            parse_and_verify(&beta_channel, &config, &v("0.1.0"), NOW).unwrap(),
            CheckOutcome::Refused(_)
        ));
        // Canal bêta configuré : la préversion est proposée.
        let mut beta_config = config.clone();
        beta_config.channel = UpdateChannel::Beta;
        assert!(matches!(
            parse_and_verify(&beta_channel, &beta_config, &v("0.1.0"), NOW).unwrap(),
            CheckOutcome::Available(_)
        ));
    }

    #[test]
    fn configuration_desactivee_ou_refusee_honnetement() {
        // Rien configuré : désactivé, pas une erreur.
        let empty = NetworkConfig::resolve("", UpdateChannel::Stable, "");
        assert_eq!(empty.validate(), Ok(false));
        // URL sans clé : refus de non-signé, dit.
        let no_key = NetworkConfig::resolve(
            "https://exemple.invalid/m.txt",
            UpdateChannel::Stable,
            "",
        );
        assert!(no_key.validate().unwrap_err().contains("non signé"));
        // HTTP public : refusé même avec clé.
        let key = test_key();
        let http = NetworkConfig::resolve(
            "http://exemple.invalid/m.txt",
            UpdateChannel::Stable,
            &encode_hex(key.verifying_key().as_bytes()),
        );
        assert!(http.validate().is_err());
        // Identifiant embarqué, requête, fragment : refusés.
        for url in [
            "https://user:secret@exemple.invalid/m.txt",
            "https://exemple.invalid/m.txt?suivi=1",
            "https://exemple.invalid/m.txt#frag",
            "https://exemple.invalid\\@autre.invalid/m.txt",
            "ftp://exemple.invalid/m.txt",
        ] {
            assert!(parse_url(url, false, false).is_err(), "{url}");
        }
        // Redirection HTTPS vers HTTP : refusée.
        assert!(resolve_relative(
            "https://exemple.invalid/m.txt",
            "http://exemple.invalid/m.txt",
            false,
            true
        )
        .is_err());
        // Relative propre : résolue dans le même dossier.
        assert_eq!(
            resolve_relative("https://exemple.invalid/a/m.txt", "files/x.bin", false, false)
                .unwrap(),
            "https://exemple.invalid/a/files/x.bin"
        );
    }

    /// Transport mémoire fidèle au contrat : Range honoré
    /// ou refusé selon le scénario, coupure simulable.
    struct FakeTransport {
        files: HashMap<String, Vec<u8>>,
        honor_range: bool,
        cut_after: Mutex<Option<u64>>,
        requests: Mutex<Vec<(String, Option<u64>)>>,
    }

    impl Transport for FakeTransport {
        fn fetch(
            &self,
            url: &str,
            range_from: Option<u64>,
            cancel: &AtomicBool,
            _deadline: std::time::Instant,
            sink: &mut dyn FnMut(&[u8]) -> Result<(), String>,
        ) -> Result<FetchMeta, String> {
            self.requests
                .lock()
                .unwrap()
                .push((url.to_string(), range_from));
            let name = url.rsplit('/').next().unwrap_or(url);
            let Some(content) = self.files.get(name) else {
                return Ok(FetchMeta {
                    status: 404,
                    ..Default::default()
                });
            };
            if cancel.load(Ordering::Acquire) {
                return Err("Téléchargement annulé : rien installé.".into());
            }
            let (status, start) = match range_from {
                Some(from) if self.honor_range => (206, from as usize),
                _ => (200, 0),
            };
            let body = &content[start..];
            let cut = self.cut_after.lock().unwrap().take();
            let served = match cut {
                Some(limit) => &body[..(limit as usize).min(body.len())],
                None => body,
            };
            for chunk in served.chunks(7) {
                sink(chunk)?;
            }
            if cut.is_some() {
                return Err("coupure simulée".into());
            }
            Ok(FetchMeta {
                status,
                content_range: (status == 206).then_some((
                    start as u64,
                    content.len() as u64 - 1,
                    content.len() as u64,
                )),
                location: None,
            })
        }
    }

    fn staging_temp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "pandia-update-test-{}-{}-{tag}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn available_manifest(key: &SigningKey, files: &[(String, Vec<u8>)]) -> Manifest {
        let bytes = signed_manifest(key, "0.2.0", UpdateChannel::Stable, files);
        match parse_and_verify(&bytes, &config_for(key), &v("0.1.0"), NOW).unwrap() {
            CheckOutcome::Available(manifest) => *manifest,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn telechargement_complet_verifie_et_progression() {
        let key = test_key();
        let files = package_files("0.2.0");
        let manifest = available_manifest(&key, &files);
        let transport = FakeTransport {
            files: files.iter().cloned().collect(),
            honor_range: true,
            cut_after: Mutex::new(None),
            requests: Mutex::new(Vec::new()),
        };
        let staging = staging_temp("complet");
        let cancel = AtomicBool::new(false);
        let mut percents: Vec<u64> = Vec::new();
        let total = manifest.total_size();
        download(
            &config_for(&key),
            &manifest,
            &v("0.1.0"),
            NOW,
            &staging,
            &transport,
            &cancel,
            &mut |done, _| percents.push(done),
        )
        .unwrap();
        assert_eq!(percents.last(), Some(&total));
        assert!(percents.windows(2).all(|w| w[1] >= w[0]), "progression monotone");
        for (name, content) in &files {
            assert_eq!(std::fs::read(staging.join(name)).unwrap(), *content);
        }
        verify_staging(&manifest, &staging).unwrap();
        std::fs::remove_dir_all(&staging).ok();
    }

    #[test]
    fn reprise_apres_coupure_et_annulation() {
        let key = test_key();
        let files = package_files("0.2.0");
        let manifest = available_manifest(&key, &files);
        let staging = staging_temp("reprise");
        // Coupure pendant le premier fichier : partiel gardé.
        let transport = FakeTransport {
            files: files.iter().cloned().collect(),
            honor_range: true,
            cut_after: Mutex::new(Some(5)),
            requests: Mutex::new(Vec::new()),
        };
        let cancel = AtomicBool::new(false);
        assert!(download(
            &config_for(&key),
            &manifest,
            &v("0.1.0"),
            NOW,
            &staging,
            &transport,
            &cancel,
            &mut |_, _| {}
        )
        .is_err());
        let first = &manifest.files[0].name;
        assert_eq!(
            std::fs::metadata(staging.join(format!("{first}.part")))
                .unwrap()
                .len(),
            5
        );
        // Reprise : Range demandé à 5, paquet complet vérifié.
        let transport2 = FakeTransport {
            files: files.iter().cloned().collect(),
            honor_range: true,
            cut_after: Mutex::new(None),
            requests: Mutex::new(Vec::new()),
        };
        download(
            &config_for(&key),
            &manifest,
            &v("0.1.0"),
            NOW,
            &staging,
            &transport2,
            &cancel,
            &mut |_, _| {},
        )
        .unwrap();
        assert!(transport2
            .requests
            .lock()
            .unwrap()
            .iter()
            .any(|(_, range)| *range == Some(5)));
        verify_staging(&manifest, &staging).unwrap();
        // Annulation avant départ : rien téléchargé, dit.
        let staging2 = staging_temp("annule");
        let cancelled = AtomicBool::new(true);
        assert!(download(
            &config_for(&key),
            &manifest,
            &v("0.1.0"),
            NOW,
            &staging2,
            &transport2,
            &cancelled,
            &mut |_, _| {}
        )
        .unwrap_err()
        .contains("annulé"));
        std::fs::remove_dir_all(&staging).ok();
        std::fs::remove_dir_all(&staging2).ok();
    }

    #[test]
    fn reprise_refusee_200_repart_proprement() {
        let key = test_key();
        let files = package_files("0.2.0");
        let manifest = available_manifest(&key, &files);
        let staging = staging_temp("range200");
        // Partiel empoisonné préexistant, serveur sans Range.
        let first = &manifest.files[0];
        std::fs::write(staging.join(format!("{}.part", first.name)), b"XXXXX").unwrap();
        let transport = FakeTransport {
            files: files.iter().cloned().collect(),
            honor_range: false,
            cut_after: Mutex::new(None),
            requests: Mutex::new(Vec::new()),
        };
        download(
            &config_for(&key),
            &manifest,
            &v("0.1.0"),
            NOW,
            &staging,
            &transport,
            &AtomicBool::new(false),
            &mut |_, _| {},
        )
        .unwrap();
        verify_staging(&manifest, &staging).unwrap();
        std::fs::remove_dir_all(&staging).ok();
    }

    #[test]
    fn serveur_menteur_refuse() {
        let key = test_key();
        let files = package_files("0.2.0");
        let manifest = available_manifest(&key, &files);
        // Contenu différent de l'empreinte signée : jeté.
        let mut lying: HashMap<String, Vec<u8>> = files.iter().cloned().collect();
        let first = manifest.files[0].name.clone();
        let size = lying[&first].len();
        lying.insert(first.clone(), vec![b'Z'; size]);
        let transport = FakeTransport {
            files: lying,
            honor_range: true,
            cut_after: Mutex::new(None),
            requests: Mutex::new(Vec::new()),
        };
        let staging = staging_temp("menteur");
        let error = download(
            &config_for(&key),
            &manifest,
            &v("0.1.0"),
            NOW,
            &staging,
            &transport,
            &AtomicBool::new(false),
            &mut |_, _| {},
        )
        .unwrap_err();
        assert!(error.contains("SHA-256"), "{error}");
        assert!(!staging.join(format!("{first}.part")).exists(), "morceau jeté");
        // Plus gros que le manifeste : refusé en cours.
        let mut bigger: HashMap<String, Vec<u8>> = files.iter().cloned().collect();
        bigger.get_mut(&first).unwrap().extend_from_slice(b"extra");
        let transport = FakeTransport {
            files: bigger,
            honor_range: true,
            cut_after: Mutex::new(None),
            requests: Mutex::new(Vec::new()),
        };
        assert!(download(
            &config_for(&key),
            &manifest,
            &v("0.1.0"),
            NOW,
            &staging,
            &transport,
            &AtomicBool::new(false),
            &mut |_, _| {}
        )
        .unwrap_err()
        .contains("plus gros"));
        std::fs::remove_dir_all(&staging).ok();
    }

    /// Preuve serveur local fabriqué : vrai HTTP/1.1 sur
    /// boucle locale, vrai client ureq, manifeste signé
    /// par une clé jetable en mémoire, Range réel.
    #[test]
    fn serveur_local_boucle_complete() {
        use std::io::{BufRead, BufReader};
        let key = test_key();
        let files = package_files("0.2.0");
        let manifest_bytes = signed_manifest(&key, "0.2.0", UpdateChannel::Stable, &files);
        let mut served: HashMap<String, Vec<u8>> = files.iter().cloned().collect();
        served.insert("stable.txt".into(), manifest_bytes);
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen: std::sync::Arc<Mutex<Vec<String>>> =
            std::sync::Arc::new(Mutex::new(Vec::new()));
        let seen_thread = seen.clone();
        let server = std::thread::spawn(move || {
            // Manifeste + fichiers, puis reprise éventuelle :
            // on sert jusqu'à ce que le client ait fini
            // (connexions fermées par ureq entre requêtes).
            listener
                .set_nonblocking(true)
                .expect("listener non bloquant");
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
            loop {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let mut reader = BufReader::new(stream.try_clone().unwrap());
                        let mut request = String::new();
                        let mut range_from: Option<u64> = None;
                        loop {
                            let mut line = String::new();
                            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                                break;
                            }
                            if line == "\r\n" {
                                break;
                            }
                            if let Some(value) = line
                                .to_ascii_lowercase()
                                .strip_prefix("range: bytes=")
                            {
                                range_from = value
                                    .trim()
                                    .trim_end_matches('-')
                                    .parse()
                                    .ok();
                            }
                            request.push_str(&line);
                        }
                        seen_thread.lock().unwrap().push(request.clone());
                        let path = request
                            .split_whitespace()
                            .nth(1)
                            .unwrap_or("/")
                            .to_string();
                        let name = path.rsplit('/').next().unwrap_or("").to_string();
                        let mut stream = stream;
                        match served.get(&name) {
                            Some(content) => {
                                let (status, body, extra) = match range_from {
                                    Some(from) if (from as usize) < content.len() => (
                                        "206 Partial Content",
                                        &content[from as usize..],
                                        format!(
                                            "Content-Range: bytes {}-{}/{}\r\n",
                                            from,
                                            content.len() - 1,
                                            content.len()
                                        ),
                                    ),
                                    _ => ("200 OK", &content[..], String::new()),
                                };
                                let head = format!(
                                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\n{extra}Connection: close\r\n\r\n",
                                    body.len()
                                );
                                let _ = stream.write_all(head.as_bytes());
                                let _ = stream.write_all(body);
                            }
                            None => {
                                let _ = stream.write_all(
                                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                                );
                            }
                        }
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        if std::time::Instant::now() > deadline {
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(20));
                    }
                    Err(_) => break,
                }
                // Arrêt propre dès que manifeste + tous les
                // fichiers ont été demandés au moins une fois.
                let count = seen_thread.lock().unwrap().len();
                if count >= 1 + 12 {
                    break;
                }
            }
        });
        let config = NetworkConfig::loopback_for_test(
            format!("http://127.0.0.1:{port}/pandia/stable.txt"),
            UpdateChannel::Stable,
            encode_hex(key.verifying_key().as_bytes()),
        );
        let transport = UreqTransport::loopback_for_test();
        let cancel = AtomicBool::new(false);
        let manifest = match check(&config, &v("0.1.0"), NOW, &transport, &cancel).unwrap() {
            CheckOutcome::Available(manifest) => *manifest,
            other => panic!("{other:?}"),
        };
        let staging = staging_temp("serveur-local");
        download(
            &config,
            &manifest,
            &v("0.1.0"),
            NOW,
            &staging,
            &transport,
            &cancel,
            &mut |_, _| {},
        )
        .unwrap();
        verify_staging(&manifest, &staging).unwrap();
        server.join().unwrap();
        // Vie privée : user-agent neutre constant, aucun
        // en-tête d'identité, aucune requête.
        let requests = seen.lock().unwrap();
        assert!(requests.len() >= 13, "{} requêtes", requests.len());
        for request in requests.iter() {
            assert!(
                request
                    .to_ascii_lowercase()
                    .contains("user-agent: pandia\r\n"),
                "{request}"
            );
            assert!(!request.contains('?'), "{request}");
            assert!(!request.to_ascii_lowercase().contains("cookie"), "{request}");
        }
        std::fs::remove_dir_all(&staging).ok();
    }

    #[test]
    fn https_vers_serveur_en_clair_refuse() {
        // Hôte de boucle locale en HTTPS de production :
        // refusé avant toute connexion (hôte privé), le
        // serveur en clair ne voit jamais de requête.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok",
                );
            }
        });
        let key = test_key();
        let config = NetworkConfig {
            manifest_url: format!("https://127.0.0.1:{port}/stable.txt"),
            channel: UpdateChannel::Stable,
            public_key_hex: encode_hex(key.verifying_key().as_bytes()),
            allow_loopback_http: false,
        };
        let transport = UreqTransport::new();
        let error = check(
            &config,
            &v("0.1.0"),
            NOW,
            &transport,
            &AtomicBool::new(false),
        )
        .unwrap_err();
        assert!(error.contains("privé"), "{error}");
        // Réveille le serveur de test pour le joindre.
        let _ = std::net::TcpStream::connect(("127.0.0.1", port));
        server.join().ok();
    }
    /// Transport de redirection scripté : chaque URL
    /// répond le statut/Location/corps prévu, requêtes
    /// enregistrées avec leur Range.
    struct RedirectTransport {
        routes: HashMap<String, (u16, Option<String>, Vec<u8>)>,
        requests: Mutex<Vec<(String, Option<u64>)>>,
    }

    impl Transport for RedirectTransport {
        fn fetch(
            &self,
            url: &str,
            range_from: Option<u64>,
            _cancel: &AtomicBool,
            _deadline: std::time::Instant,
            sink: &mut dyn FnMut(&[u8]) -> Result<(), String>,
        ) -> Result<FetchMeta, String> {
            self.requests
                .lock()
                .unwrap()
                .push((url.to_string(), range_from));
            let Some((status, location, body)) = self.routes.get(url) else {
                return Ok(FetchMeta {
                    status: 404,
                    ..Default::default()
                });
            };
            if *status == 200 || *status == 206 {
                sink(body)?;
            }
            Ok(FetchMeta {
                status: *status,
                content_range: None,
                location: location.clone(),
            })
        }
    }

    fn redirect_transport(
        routes: Vec<(&str, u16, Option<&str>, &[u8])>,
    ) -> RedirectTransport {
        RedirectTransport {
            routes: routes
                .into_iter()
                .map(|(url, status, location, body)| {
                    (
                        url.to_string(),
                        (status, location.map(str::to_string), body.to_vec()),
                    )
                })
                .collect(),
            requests: Mutex::new(Vec::new()),
        }
    }

    fn far_deadline() -> std::time::Instant {
        std::time::Instant::now() + std::time::Duration::from_secs(60)
    }

    #[test]
    fn redirections_cdn_requete_et_origine() {
        // CDN autre origine + URL signée avec requête :
        // acceptée en cible de redirection seulement,
        // Range conservé, corps de redirection jamais livré.
        let transport = redirect_transport(vec![
            (
                "https://mises-a-jour.exemple.invalid/pandia/files/PandiaNeuf.exe",
                302,
                Some("https://cdn.exemple.invalid/signe/PandiaNeuf.exe?sig=abc123&exp=999"),
                b"corps redirection",
            ),
            (
                "https://cdn.exemple.invalid/signe/PandiaNeuf.exe?sig=abc123&exp=999",
                206,
                None,
                b"contenu",
            ),
        ]);
        let mut received: Vec<u8> = Vec::new();
        let meta = fetch_following(
            &transport,
            "https://mises-a-jour.exemple.invalid/pandia/files/PandiaNeuf.exe",
            Some(5),
            false,
            &AtomicBool::new(false),
            far_deadline(),
            &mut |chunk| {
                received.extend_from_slice(chunk);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(meta.status, 206);
        assert_eq!(received, b"contenu");
        let requests = transport.requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        assert!(requests.iter().all(|(_, range)| *range == Some(5)));
        // Requête dans l'URL de départ : refusée avant réseau.
        let transport = redirect_transport(vec![]);
        assert!(fetch_following(
            &transport,
            "https://cdn.exemple.invalid/x.exe?sig=abc",
            None,
            false,
            &AtomicBool::new(false),
            far_deadline(),
            &mut |_| Ok(()),
        )
        .is_err());
        assert!(transport.requests.lock().unwrap().is_empty());
        // Redirection relative avec requête : cible de
        // redirection, acceptée ; relative simple aussi.
        let transport = redirect_transport(vec![
            (
                "https://exemple.invalid/a/m.txt",
                301,
                Some("/b/m.txt?jeton=1"),
                b"",
            ),
            ("https://exemple.invalid/b/m.txt?jeton=1", 200, None, b"ok"),
        ]);
        let mut received: Vec<u8> = Vec::new();
        fetch_following(
            &transport,
            "https://exemple.invalid/a/m.txt",
            None,
            false,
            &AtomicBool::new(false),
            far_deadline(),
            &mut |chunk| {
                received.extend_from_slice(chunk);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(received, b"ok");
    }

    #[test]
    fn redirections_privees_et_dangereuses_refusees() {
        for location in [
            "https://127.0.0.1/admin",
            "https://10.0.0.5/x",
            "https://192.168.1.1/x",
            "https://172.16.0.9/x",
            "https://169.254.169.254/latest/meta-data/",
            "https://[::1]/x",
            "https://[fe80::1]/x",
            "https://[fd00::1]/x",
            "https://[::ffff:127.0.0.1]/x",
            "https://localhost/x",
            "https://service.localhost/x",
            "http://cdn.exemple.invalid/x",
            "https://user:secret@cdn.exemple.invalid/x",
            "https://cdn.exemple.invalid/x#fragment",
            "ftp://cdn.exemple.invalid/x",
            "//127.0.0.1/x",
        ] {
            let transport = redirect_transport(vec![(
                "https://exemple.invalid/m.txt",
                302,
                Some(location),
                b"",
            )]);
            let result = fetch_following(
                &transport,
                "https://exemple.invalid/m.txt",
                None,
                false,
                &AtomicBool::new(false),
                far_deadline(),
                &mut |_| Ok(()),
            );
            assert!(result.is_err(), "{location} acceptée à tort");
            assert_eq!(
                transport.requests.lock().unwrap().len(),
                1,
                "{location} : la cible ne doit jamais être demandée"
            );
        }
        // Boucle de redirections bornée.
        let transport = redirect_transport(vec![
            ("https://exemple.invalid/a", 302, Some("https://exemple.invalid/b"), b""),
            ("https://exemple.invalid/b", 302, Some("https://exemple.invalid/a"), b""),
        ]);
        assert!(fetch_following(
            &transport,
            "https://exemple.invalid/a",
            None,
            false,
            &AtomicBool::new(false),
            far_deadline(),
            &mut |_| Ok(()),
        )
        .unwrap_err()
        .contains("Trop de redirections"));
        // Redirection sans destination.
        let transport = redirect_transport(vec![(
            "https://exemple.invalid/a",
            302,
            None,
            b"",
        )]);
        assert!(fetch_following(
            &transport,
            "https://exemple.invalid/a",
            None,
            false,
            &AtomicBool::new(false),
            far_deadline(),
            &mut |_| Ok(()),
        )
        .is_err());
        // Délai global déjà dépassé : rien demandé.
        let transport = redirect_transport(vec![(
            "https://exemple.invalid/a",
            200,
            None,
            b"ok",
        )]);
        assert!(fetch_following(
            &transport,
            "https://exemple.invalid/a",
            None,
            false,
            &AtomicBool::new(false),
            std::time::Instant::now() - std::time::Duration::from_secs(1),
            &mut |_| Ok(()),
        )
        .unwrap_err()
        .contains("Délai"));
        assert!(transport.requests.lock().unwrap().is_empty());
    }

    #[test]
    fn hotes_prives_et_deguises_refuses_a_la_configuration() {
        for url in [
            "https://127.0.0.1/m.txt",
            "https://10.1.2.3/m.txt",
            "https://192.168.0.1/m.txt",
            "https://100.64.0.1/m.txt",
            "https://0.0.0.0/m.txt",
            "https://[::1]/m.txt",
            "https://localhost/m.txt",
            "https://nas/m.txt",
            "https://2130706433/m.txt",
            "https://0x7f000001/m.txt",
            "https://127.1/m.txt",
            "https://0177.0.0.1/m.txt",
            "https://exemple.invalid/m.txt?suivi=1",
        ] {
            assert!(parse_url(url, false, false).is_err(), "{url}");
        }
        // IPv6 public entre crochets : origine reconstruite
        // avec crochets, redirection relative correcte.
        let parsed =
            parse_url("https://[2606:4700:4700::1111]:8443/a/m.txt", false, false)
                .unwrap();
        assert_eq!(parsed.origin(), "https://[2606:4700:4700::1111]:8443");
        assert_eq!(
            resolve_relative(
                "https://[2606:4700:4700::1111]:8443/a/m.txt",
                "files/x.bin",
                false,
                false,
            )
            .unwrap(),
            "https://[2606:4700:4700::1111]:8443/a/files/x.bin"
        );
        // Nom public ordinaire accepté.
        assert!(parse_url("https://mises-a-jour.exemple.invalid/m.txt", false, false).is_ok());
    }

    #[test]
    fn content_range_strict_sans_debordement() {
        assert_eq!(
            parse_content_range(Some("bytes 5-9/10")),
            Some((5, 9, 10))
        );
        for header in [
            "bytes 5-18446744073709551615/18446744073709551615",
            "bytes 9-5/10",
            "bytes 0-10/10",
            "bytes 0-9/0",
            "bytes 05-9/10",
            "bytes 5 -9/10",
            "bytes -9/10",
            "bytes 5-/10",
            "bytes 5-9/*",
            "items 5-9/10",
        ] {
            assert_eq!(parse_content_range(Some(header)), None, "{header}");
        }
        assert_eq!(parse_content_range(None), None);
    }

    #[test]
    fn revalidation_avant_telechargement_et_installation() {
        let key = test_key();
        let files = package_files("0.2.0");
        let manifest = available_manifest(&key, &files);
        let config = config_for(&key);
        assert!(revalidate_pending(&config, &manifest, &v("0.1.0"), NOW).is_ok());
        // Expiré depuis la vérification.
        assert!(revalidate_pending(
            &config,
            &manifest,
            &v("0.1.0"),
            NOW + 31 * 86_400
        )
        .is_err());
        // Version actuelle rattrapée.
        assert!(revalidate_pending(&config, &manifest, &v("0.2.0"), NOW).is_err());
        // Canal changé dans les réglages.
        let mut beta = config.clone();
        beta.channel = UpdateChannel::Beta;
        assert!(revalidate_pending(&beta, &manifest, &v("0.1.0"), NOW).is_err());
        // Adresse changée dans les réglages.
        let mut moved = config.clone();
        moved.manifest_url = "https://autre.exemple.invalid/stable.txt".into();
        assert!(revalidate_pending(&moved, &manifest, &v("0.1.0"), NOW).is_err());
        // Canal désactivé depuis.
        let empty = NetworkConfig::resolve("", UpdateChannel::Stable, "");
        assert!(revalidate_pending(&empty, &manifest, &v("0.1.0"), NOW).is_err());
        // Hôte montré : celui de l'adresse configurée.
        assert_eq!(manifest.host_display(), "mises-a-jour.exemple.invalid");
        // download() re-juge lui-même : expiré = aucun octet demandé.
        let transport = FakeTransport {
            files: files.iter().cloned().collect(),
            honor_range: true,
            cut_after: Mutex::new(None),
            requests: Mutex::new(Vec::new()),
        };
        let staging = staging_temp("revalidation");
        assert!(download(
            &config,
            &manifest,
            &v("0.1.0"),
            NOW + 31 * 86_400,
            &staging,
            &transport,
            &AtomicBool::new(false),
            &mut |_, _| {},
        )
        .is_err());
        assert!(transport.requests.lock().unwrap().is_empty());
        std::fs::remove_dir_all(&staging).ok();
    }

    #[test]
    fn garde_occupation_survit_a_la_panique() {
        let flag = BusyFlag::new();
        {
            let guard = flag.try_acquire().expect("premier garde");
            assert!(flag.is_busy());
            assert!(flag.try_acquire().is_none());
            drop(guard);
        }
        assert!(!flag.is_busy());
        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = flag.try_acquire().expect("garde avant panique");
            panic!("panique simulée");
        }));
        assert!(panicked.is_err());
        assert!(!flag.is_busy(), "garde libéré malgré la panique");
        assert!(flag.try_acquire().is_some());
    }

    #[test]
    fn intervalle_demarrage_et_delais() {
        assert!(startup_check_due(None, NOW));
        assert!(!startup_check_due(Some(NOW - 3600), NOW));
        assert!(startup_check_due(
            Some(NOW - STARTUP_CHECK_MIN_INTERVAL_SECS),
            NOW
        ));
        // Horloge revenue en arrière : pas bloqué pour toujours.
        assert!(startup_check_due(
            Some(NOW + STARTUP_CHECK_MIN_INTERVAL_SECS + 1),
            NOW
        ));
        assert!(!startup_check_due(Some(NOW + 3600), NOW));
        // Délai par fichier croissant et plafonné.
        assert!(file_deadline_secs(0) >= 120);
        assert!(file_deadline_secs(123 * 1024 * 1024) > file_deadline_secs(0));
        assert_eq!(file_deadline_secs(u64::MAX), 2 * 3600);
    }

    #[test]
    fn staging_etranger_refuse_et_menage_anciennes_versions() {
        let key = test_key();
        let files = package_files("0.2.0");
        let manifest = available_manifest(&key, &files);
        let staging = staging_temp("etranger");
        for (name, content) in &files {
            std::fs::write(staging.join(name), content).unwrap();
        }
        verify_staging(&manifest, &staging).unwrap();
        std::fs::write(staging.join("intrus.exe"), b"x").unwrap();
        assert!(verify_staging(&manifest, &staging)
            .unwrap_err()
            .contains("étranger"));
        std::fs::remove_file(staging.join("intrus.exe")).unwrap();
        // Somme interne en trop : refusée aussi.
        let sums_path = staging.join("SHA256SUMS.txt");
        let sums = std::fs::read_to_string(&sums_path).unwrap();
        std::fs::write(
            &sums_path,
            format!("{sums}{}  intrus.exe\n", sha256_hex(b"x")),
        )
        .unwrap();
        // L'empreinte de SHA256SUMS ne correspond plus au
        // manifeste signé : refus, quelle que soit la raison.
        assert!(verify_staging(&manifest, &staging).is_err());
        std::fs::remove_dir_all(&staging).ok();

        // Ménage : anciennes versions retirées, version
        // gardée et dossiers non-version intacts.
        let parent = staging_temp("menage");
        for name in ["0.1.0", "0.2.0", "0.3.0-beta.1", "pas-une-version"] {
            std::fs::create_dir_all(parent.join(name)).unwrap();
            std::fs::write(parent.join(name).join("x"), b"x").unwrap();
        }
        clean_old_staging(&parent, &v("0.2.0"));
        assert!(!parent.join("0.1.0").exists());
        assert!(parent.join("0.2.0").exists());
        // Plus récent déjà téléchargé : jamais jeté.
        assert!(parent.join("0.3.0-beta.1").exists());
        assert!(parent.join("pas-une-version").exists());
        std::fs::remove_dir_all(&parent).ok();
    }

    #[test]
    fn espace_disque_et_empreintes_relais() {
        let dir = staging_temp("disque");
        assert!(ensure_disk_space(&dir, 1).is_ok());
        assert!(ensure_disk_space(&dir, u64::MAX / 2)
            .unwrap_err()
            .contains("Espace disque"));
        std::fs::remove_dir_all(&dir).ok();

        let key = test_key();
        let files = package_files("0.2.0");
        let manifest = available_manifest(&key, &files);
        let env = expected_hashes_env(&manifest);
        for file in &manifest.files {
            assert!(env.contains(&format!(
                "{}={}",
                file.name,
                encode_hex(&file.sha256)
            )));
        }
        assert!(!env.contains(' ') && !env.contains('"'));
        // Le script du relais revérifie par l'environnement,
        // sans interpolation de chemin ni d'empreinte.
        assert!(RELAY_VERIFY_SCRIPT.contains("PANDIA_UPDATE_EXPECTED_SHA256"));
        assert!(RELAY_VERIFY_SCRIPT.contains("Get-FileHash"));
        assert!(RELAY_VERIFY_SCRIPT.contains("ReparsePoint"));
    }

}
